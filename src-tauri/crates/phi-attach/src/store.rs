use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::{DateTime, Duration, SecondsFormat, Utc};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use phi_i18n as i18n;
use phi_kernel::fs_atomic::write_atomic;

use crate::identity::{KEY_LEN, constant_time_eq, secret_hash, short_fingerprint};
use crate::protocol::{
    COMMAND_LOG_LIMIT, COMMAND_RETENTION_SECS, DeviceInfo, PROTOCOL_VERSION, PairingInfo, PeerRole,
};

const STORE_VERSION: u32 = 1;
const PAIRING_HISTORY_SECS: i64 = 60 * 60;

pub(crate) fn attach_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("attach")
}

pub(crate) fn now_rfc3339() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

pub(crate) fn parse_time(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|time| time.with_timezone(&Utc))
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let raw = std::fs::read(path).map_err(|error| {
        i18n::t_args(
            "Failed to read {path}: {error}",
            &[
                ("path", path.display().to_string()),
                ("error", error.to_string()),
            ],
        )
    })?;
    let value = serde_json::from_slice(&raw).map_err(|error| {
        i18n::t_args(
            "The attach state file {path} is damaged: {error}",
            &[
                ("path", path.display().to_string()),
                ("error", error.to_string()),
            ],
        )
    })?;
    Ok(Some(value))
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|error| error.to_string())?;
    write_atomic(path, &bytes)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceRecord {
    pub id: String,
    pub name: String,
    pub platform: String,
    #[serde(default)]
    pub app_version: Option<String>,
    pub public_key: String,
    pub role: PeerRole,
    pub created_at: String,
    #[serde(default)]
    pub last_seen_at: Option<String>,
}

impl DeviceRecord {
    pub fn fingerprint(&self) -> String {
        crate::identity::decode_fixed::<KEY_LEN>(&self.public_key)
            .map(|key| short_fingerprint(&key))
            .unwrap_or_else(|_| short_fingerprint(self.public_key.as_bytes()))
    }

    pub fn view(&self, online: bool) -> DeviceInfo {
        DeviceInfo {
            id: self.id.clone(),
            name: self.name.clone(),
            platform: self.platform.clone(),
            app_version: self.app_version.clone(),
            role: self.role,
            fingerprint: self.fingerprint(),
            created_at: self.created_at.clone(),
            last_seen_at: self.last_seen_at.clone(),
            online,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DevicesFile {
    version: u32,
    devices: Vec<DeviceRecord>,
}

pub struct DeviceStore {
    path: PathBuf,
    inner: Mutex<DevicesFile>,
}

impl DeviceStore {
    pub fn load(path: PathBuf) -> Result<Self, String> {
        let file = match read_json::<DevicesFile>(&path)? {
            Some(file) => {
                if file.version != STORE_VERSION {
                    return Err(i18n::t_args(
                        "The device store uses version {version}; this build supports version {supported}",
                        &[
                            ("version", file.version.to_string()),
                            ("supported", STORE_VERSION.to_string()),
                        ],
                    ));
                }
                file
            }
            None => DevicesFile {
                version: STORE_VERSION,
                devices: Vec::new(),
            },
        };
        Ok(Self {
            path,
            inner: Mutex::new(file),
        })
    }

    pub fn list(&self) -> Vec<DeviceRecord> {
        self.inner.lock().unwrap().devices.clone()
    }

    pub fn find_by_public_key(&self, public_key: &str) -> Option<DeviceRecord> {
        self.inner
            .lock()
            .unwrap()
            .devices
            .iter()
            .find(|device| constant_time_eq(device.public_key.as_bytes(), public_key.as_bytes()))
            .cloned()
    }

    pub fn register(&self, record: DeviceRecord) -> Result<(), String> {
        let mut file = self.inner.lock().unwrap();
        file.devices.retain(|device| device.id != record.id);
        file.devices.push(record);
        write_json(&self.path, &*file)
    }

    pub fn update(
        &self,
        id: &str,
        name: Option<&str>,
        role: Option<PeerRole>,
        touch: bool,
    ) -> Result<bool, String> {
        let mut file = self.inner.lock().unwrap();
        let Some(device) = file.devices.iter_mut().find(|device| device.id == id) else {
            return Ok(false);
        };
        if let Some(name) = name.filter(|name| !name.trim().is_empty()) {
            device.name = name.trim().to_string();
        }
        if let Some(role) = role {
            device.role = role;
        }
        if touch {
            device.last_seen_at = Some(now_rfc3339());
        }
        write_json(&self.path, &*file)?;
        Ok(true)
    }

    pub fn revoke(&self, id: &str) -> Result<bool, String> {
        let mut file = self.inner.lock().unwrap();
        let before = file.devices.len();
        file.devices.retain(|device| device.id != id);
        let removed = file.devices.len() != before;
        if removed {
            write_json(&self.path, &*file)?;
        }
        Ok(removed)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingSession {
    pub id: String,
    pub secret_hash: String,
    #[serde(default)]
    pub label: Option<String>,
    pub role: PeerRole,
    #[serde(default)]
    pub fingerprint: String,
    pub created_at: String,
    pub expires_at: String,
    #[serde(default)]
    pub used_at: Option<String>,
    #[serde(default)]
    pub cancelled_at: Option<String>,
    #[serde(default)]
    pub device_id: Option<String>,
}

impl PairingSession {
    pub fn is_pending(&self) -> bool {
        self.used_at.is_none()
            && self.cancelled_at.is_none()
            && parse_time(&self.expires_at).is_some_and(|expires| expires > Utc::now())
    }

    pub fn info(&self) -> PairingInfo {
        PairingInfo {
            id: self.id.clone(),
            label: self
                .label
                .clone()
                .unwrap_or_else(|| i18n::t("Pair new device")),
            role: self.role,
            fingerprint: self.fingerprint.clone(),
            created_at: self.created_at.clone(),
            expires_at: self.expires_at.clone(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PairingsFile {
    version: u32,
    sessions: Vec<PairingSession>,
}

pub struct PairingStore {
    path: PathBuf,
    inner: Mutex<PairingsFile>,
}

impl PairingStore {
    pub fn load(path: PathBuf) -> Result<Self, String> {
        let mut file = match read_json::<PairingsFile>(&path)? {
            Some(file) => {
                if file.version != STORE_VERSION {
                    return Err(i18n::t_args(
                        "The pairing store uses version {version}; this build supports version {supported}",
                        &[
                            ("version", file.version.to_string()),
                            ("supported", STORE_VERSION.to_string()),
                        ],
                    ));
                }
                file
            }
            None => PairingsFile {
                version: STORE_VERSION,
                sessions: Vec::new(),
            },
        };
        sweep(&mut file);
        Ok(Self {
            path,
            inner: Mutex::new(file),
        })
    }

    pub fn create(&self, session: PairingSession) -> Result<(), String> {
        let mut file = self.inner.lock().unwrap();
        sweep(&mut file);
        file.sessions.retain(|entry| entry.id != session.id);
        file.sessions.push(session);
        write_json(&self.path, &*file)
    }

    pub fn reserve(
        &self,
        pairing_id: &str,
        secret: &str,
    ) -> Result<Option<PairingSession>, String> {
        let mut file = self.inner.lock().unwrap();
        sweep(&mut file);
        let Some(session) = file
            .sessions
            .iter_mut()
            .find(|session| session.id == pairing_id)
        else {
            return Ok(None);
        };
        if !session.is_pending() {
            return Ok(None);
        }
        if !constant_time_eq(
            session.secret_hash.as_bytes(),
            secret_hash(secret).as_bytes(),
        ) {
            return Ok(None);
        }
        session.used_at = Some(now_rfc3339());
        let reserved = session.clone();
        write_json(&self.path, &*file)?;
        Ok(Some(reserved))
    }

    pub fn attach_device(&self, pairing_id: &str, device_id: &str) -> Result<(), String> {
        let mut file = self.inner.lock().unwrap();
        if let Some(session) = file
            .sessions
            .iter_mut()
            .find(|session| session.id == pairing_id)
        {
            session.device_id = Some(device_id.to_string());
            write_json(&self.path, &*file)?;
        }
        Ok(())
    }

    pub fn release(&self, pairing_id: &str) {
        let mut file = self.inner.lock().unwrap();
        if let Some(session) = file
            .sessions
            .iter_mut()
            .find(|session| session.id == pairing_id)
        {
            session.used_at = None;
            let _ = write_json(&self.path, &*file);
        }
    }

    pub fn cancel(&self, pairing_id: &str) -> Result<bool, String> {
        let mut file = self.inner.lock().unwrap();
        let Some(session) = file
            .sessions
            .iter_mut()
            .find(|session| session.id == pairing_id)
        else {
            return Ok(false);
        };
        if session.cancelled_at.is_some() {
            return Ok(true);
        }
        session.cancelled_at = Some(now_rfc3339());
        write_json(&self.path, &*file)?;
        Ok(true)
    }

    pub fn list_pending(&self) -> Vec<PairingInfo> {
        let mut file = self.inner.lock().unwrap();
        sweep(&mut file);
        file.sessions
            .iter()
            .filter(|session| session.is_pending())
            .map(PairingSession::info)
            .collect()
    }
}

fn sweep(file: &mut PairingsFile) {
    let now = Utc::now();
    let history_cutoff = now - Duration::seconds(PAIRING_HISTORY_SECS);
    file.sessions.retain(|session| {
        let inactive_at = session
            .used_at
            .as_deref()
            .and_then(parse_time)
            .or_else(|| session.cancelled_at.as_deref().and_then(parse_time));
        match inactive_at {
            Some(time) => time >= history_cutoff,
            None => parse_time(&session.expires_at).is_none_or(|expires| expires > now),
        }
    });
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredCommand {
    pub command_id: String,
    pub device_id: String,
    pub expires_at: String,
    pub at: String,
    pub ok: bool,
    #[serde(default)]
    pub outcome: Option<Value>,
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CommandsFile {
    version: u32,
    commands: Vec<StoredCommand>,
}

pub struct CommandStore {
    path: PathBuf,
    inner: Mutex<CommandsFile>,
}

impl CommandStore {
    pub fn load(path: PathBuf) -> Result<Self, String> {
        let mut file = match read_json::<CommandsFile>(&path)? {
            Some(file) => {
                if file.version != STORE_VERSION {
                    return Err(i18n::t_args(
                        "The command log uses version {version}; this build supports version {supported}",
                        &[
                            ("version", file.version.to_string()),
                            ("supported", STORE_VERSION.to_string()),
                        ],
                    ));
                }
                file
            }
            None => CommandsFile {
                version: STORE_VERSION,
                commands: Vec::new(),
            },
        };
        prune_commands(&mut file);
        Ok(Self {
            path,
            inner: Mutex::new(file),
        })
    }

    pub fn lookup(&self, command_id: &str) -> Option<StoredCommand> {
        self.inner
            .lock()
            .unwrap()
            .commands
            .iter()
            .find(|command| command.command_id == command_id)
            .cloned()
    }

    pub fn record(&self, command: StoredCommand) -> Result<(), String> {
        let mut file = self.inner.lock().unwrap();
        prune_commands(&mut file);
        file.commands
            .retain(|entry| entry.command_id != command.command_id);
        file.commands.push(command);
        write_json(&self.path, &*file)
    }
}

fn prune_commands(file: &mut CommandsFile) {
    let cutoff = Utc::now() - Duration::seconds(COMMAND_RETENTION_SECS);
    file.commands
        .retain(|command| parse_time(&command.at).is_none_or(|at| at >= cutoff));
    if file.commands.len() > COMMAND_LOG_LIMIT {
        let excess = file.commands.len() - COMMAND_LOG_LIMIT;
        file.commands.drain(0..excess);
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    pub version: u32,
    pub protocol_version: u32,
    pub node_id: String,
    pub public_key: String,
    pub tls_fingerprint: String,
    pub fingerprint: String,
    pub urls: Vec<String>,
    pub lan_reachable: bool,
    pub updated_at: String,
}

pub(crate) fn server_info_path(attach_dir: &Path) -> PathBuf {
    attach_dir.join("server.json")
}

pub fn write_server_info(path: &Path, info: &ServerInfo) -> Result<(), String> {
    write_json(path, info)
}

pub fn read_server_info(path: &Path) -> Result<ServerInfo, String> {
    read_json(path)?.ok_or_else(|| {
        i18n::t_args(
            "No attach server is running for {path}; start `phi-headless serve` first",
            &[("path", path.display().to_string())],
        )
    })
}

pub fn invites_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("control").join("attach").join("invites")
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InviteRequest {
    pub version: u32,
    pub pairing_id: String,
    pub secret_hash: String,
    #[serde(default)]
    pub label: Option<String>,
    pub role: PeerRole,
    pub expires_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InviteAck {
    pub pairing_id: String,
    pub ok: bool,
    #[serde(default)]
    pub error: Option<String>,
}

pub fn invite_ack_path(dir: &Path, pairing_id: &str) -> PathBuf {
    dir.join(format!("{pairing_id}.ack.json"))
}

impl ServerInfo {
    pub fn new(
        node_id: String,
        public_key: String,
        tls_fingerprint: String,
        fingerprint: String,
        urls: Vec<String>,
        lan_reachable: bool,
    ) -> Self {
        Self {
            version: STORE_VERSION,
            protocol_version: PROTOCOL_VERSION,
            node_id,
            public_key,
            tls_fingerprint,
            fingerprint,
            urls,
            lan_reachable,
            updated_at: now_rfc3339(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::{encode, random_bytes};

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("phi-attach-store-{name}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn session(secret: &str) -> PairingSession {
        PairingSession {
            id: "pair_test".to_string(),
            secret_hash: secret_hash(secret),
            label: Some("Phone".to_string()),
            role: PeerRole::Control,
            fingerprint: "ABCD-EF12".to_string(),
            created_at: now_rfc3339(),
            expires_at: (Utc::now() + Duration::minutes(10))
                .to_rfc3339_opts(SecondsFormat::Secs, true),
            used_at: None,
            cancelled_at: None,
            device_id: None,
        }
    }

    #[test]
    fn pairing_secrets_are_single_use() {
        let dir = temp_dir("pairing");
        let store = PairingStore::load(dir.join("pairings.json")).unwrap();
        store.create(session("s3cret")).unwrap();

        assert!(store.reserve("pair_test", "wrong").unwrap().is_none());
        let reserved = store
            .reserve("pair_test", "s3cret")
            .unwrap()
            .expect("first redemption succeeds");
        assert_eq!(reserved.label.as_deref(), Some("Phone"));
        assert!(
            store.reserve("pair_test", "s3cret").unwrap().is_none(),
            "second redemption is rejected"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn commands_are_kept_for_later_resends() {
        let dir = temp_dir("commands");
        let store = CommandStore::load(dir.join("commands.json")).unwrap();
        store
            .record(StoredCommand {
                command_id: "cmd_1".to_string(),
                device_id: "dev_1".to_string(),
                expires_at: now_rfc3339(),
                at: now_rfc3339(),
                ok: true,
                outcome: Some(serde_json::json!({"kind": "pong"})),
                code: None,
                error: None,
            })
            .unwrap();
        let stored = store.lookup("cmd_1").expect("stored command is found");
        assert!(stored.ok);
        let reloaded = CommandStore::load(dir.join("commands.json")).unwrap();
        assert!(reloaded.lookup("cmd_1").is_some());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn devices_round_trip_and_revoke() {
        let dir = temp_dir("devices");
        let store = DeviceStore::load(dir.join("devices.json")).unwrap();
        let key = encode(&random_bytes::<32>().unwrap());
        store
            .register(DeviceRecord {
                id: "dev_1".to_string(),
                name: "Laptop".to_string(),
                platform: "windows".to_string(),
                app_version: None,
                public_key: key.clone(),
                role: PeerRole::View,
                created_at: now_rfc3339(),
                last_seen_at: None,
            })
            .unwrap();
        assert!(store.find_by_public_key(&key).is_some());
        assert!(
            store
                .update("dev_1", Some("Work laptop"), None, true)
                .unwrap()
        );
        assert_eq!(store.list()[0].name, "Work laptop");
        assert!(store.revoke("dev_1").unwrap());
        assert!(store.find_by_public_key(&key).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }
}

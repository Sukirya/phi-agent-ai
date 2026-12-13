use std::collections::VecDeque;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::{
    Connector, MaybeTlsStream, WebSocketStream, connect_async_tls_with_config,
};

use phi_i18n as i18n;

use crate::identity::Identity;
use crate::protocol::{
    ClientFrame, Command, CommandOutcome, DEFAULT_COMMAND_TTL_SECS, PROTOCOL_VERSION, PairingProof,
    PeerRole, ServerFrame, hello_signing_message, welcome_signing_message,
};
use crate::tls::client_config;
use crate::token::PairingLink;

const SERVERS_VERSION: u32 = 1;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const COMMAND_TIMEOUT: Duration = Duration::from_secs(60);

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachError {
    pub code: String,
    pub message: String,
}

impl AttachError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
        }
    }

    fn connection(message: impl Into<String>) -> Self {
        Self::new("connection", message)
    }
}

impl fmt::Display for AttachError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for AttachError {}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairedServer {
    pub name: String,
    pub node_id: String,
    pub url: String,
    pub urls: Vec<String>,
    pub server_public_key: String,
    pub tls_fingerprint: String,
    pub fingerprint: String,
    pub device_id: String,
    pub role: PeerRole,
    pub paired_at: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ServersFile {
    version: u32,
    servers: Vec<PairedServer>,
}

pub struct ClientStore {
    dir: PathBuf,
}

impl ClientStore {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            dir: data_dir.join("attach"),
        }
    }

    fn servers_path(&self) -> PathBuf {
        self.dir.join("servers.json")
    }

    pub fn identity(&self) -> Result<Identity, String> {
        Identity::load_or_create(&self.dir.join("client-key.json"))
    }

    pub fn servers(&self) -> Result<Vec<PairedServer>, String> {
        let path = self.servers_path();
        if !path.exists() {
            return Ok(Vec::new());
        }
        let raw = std::fs::read(&path).map_err(|error| {
            i18n::t_args(
                "Failed to read the paired server list: {error}",
                &[("error", error.to_string())],
            )
        })?;
        let file: ServersFile = serde_json::from_slice(&raw).map_err(|error| {
            i18n::t_args(
                "The paired server list is damaged: {error}",
                &[("error", error.to_string())],
            )
        })?;
        if file.version != SERVERS_VERSION {
            return Err(i18n::t_args(
                "The paired server list uses version {version}; this build supports version {supported}",
                &[
                    ("version", file.version.to_string()),
                    ("supported", SERVERS_VERSION.to_string()),
                ],
            ));
        }
        Ok(file.servers)
    }

    pub fn server(&self, name: Option<&str>) -> Result<PairedServer, String> {
        let servers = self.servers()?;
        match name.map(str::trim).filter(|name| !name.is_empty()) {
            Some(name) => servers
                .into_iter()
                .find(|server| server.name == name)
                .ok_or_else(|| {
                    i18n::t_args(
                        "No paired server is named {name}; run `attach servers` to list them",
                        &[("name", name.to_string())],
                    )
                }),
            None => match servers.len() {
                1 => Ok(servers.into_iter().next().expect("one server")),
                0 => Err(i18n::t(
                    "No server is paired with this client; run `attach pair --link <link>` first",
                )),
                _ => Err(i18n::t(
                    "More than one server is paired; choose one with --server",
                )),
            },
        }
    }

    pub fn save_server(&self, server: PairedServer) -> Result<(), String> {
        let mut servers = self.servers()?;
        servers.retain(|existing| existing.name != server.name);
        servers.push(server);
        let file = ServersFile {
            version: SERVERS_VERSION,
            servers,
        };
        let bytes = serde_json::to_vec_pretty(&file).map_err(|error| error.to_string())?;
        phi_kernel::fs_atomic::write_atomic(&self.servers_path(), &bytes)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(
                self.servers_path(),
                std::fs::Permissions::from_mode(0o600),
            );
        }
        Ok(())
    }
}

struct Opened {
    socket: Socket,
    welcome: ServerFrame,
    nonce: String,
}

pub async fn pair(
    data_dir: &Path,
    link: &str,
    name: Option<&str>,
) -> Result<PairedServer, AttachError> {
    let link = PairingLink::parse(link).map_err(AttachError::connection)?;
    let store = ClientStore::new(data_dir);
    let identity = store.identity().map_err(AttachError::connection)?;
    let proof = PairingProof {
        pairing_id: link.pairing_id.clone(),
        secret: link.secret.clone(),
    };
    let client_name = local_client_name();

    let mut last_error: Option<AttachError> = None;
    for url in &link.urls {
        let mut opened = match open(
            url,
            &link.tls_fingerprint,
            &identity,
            Some(proof.clone()),
            Some(&link.node_id),
            &client_name,
        )
        .await
        {
            Ok(opened) => opened,
            Err(error) => {
                last_error = Some(error);
                continue;
            }
        };
        let welcome = match opened.welcome {
            ServerFrame::Welcome {
                protocol_version,
                node_id,
                server_public_key,
                device_id,
                role,
                signature,
            } => {
                if protocol_version != PROTOCOL_VERSION {
                    last_error = Some(AttachError::new(
                        "protocol_version",
                        i18n::t("The node answered with a different attach protocol"),
                    ));
                    continue;
                }
                if node_id != link.node_id || server_public_key != link.server_public_key {
                    last_error = Some(AttachError::new(
                        "identity",
                        i18n::t("The node did not prove the identity in the connection link"),
                    ));
                    continue;
                }
                if let Err(error) = crate::identity::verify(
                    &server_public_key,
                    &welcome_signing_message(
                        protocol_version,
                        &opened.nonce,
                        &identity.public_key_b64(),
                    ),
                    &signature,
                ) {
                    last_error = Some(AttachError::new("identity", error));
                    continue;
                }
                (device_id, role)
            }
            ServerFrame::Error { code, message } => {
                last_error = Some(AttachError::new(&code, message));
                continue;
            }
            _ => {
                last_error = Some(AttachError::new(
                    "protocol",
                    i18n::t("The node answered with an unexpected frame"),
                ));
                continue;
            }
        };
        let (device_id, role) = welcome;
        let server = PairedServer {
            name: name
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| link.node_id.clone()),
            node_id: link.node_id.clone(),
            url: url.clone(),
            urls: link.urls.clone(),
            server_public_key: link.server_public_key.clone(),
            tls_fingerprint: link.tls_fingerprint.clone(),
            fingerprint: link.fingerprint.clone(),
            device_id,
            role,
            paired_at: crate::store::now_rfc3339(),
        };
        store
            .save_server(server.clone())
            .map_err(AttachError::connection)?;
        let _ = opened.socket.close(None).await;
        return Ok(server);
    }

    Err(last_error.unwrap_or_else(|| {
        AttachError::connection(i18n::t("The connection link has no reachable address"))
    }))
}

pub async fn connect(
    data_dir: &Path,
    server: &PairedServer,
) -> Result<AttachConnection, AttachError> {
    let store = ClientStore::new(data_dir);
    let identity = store.identity().map_err(AttachError::connection)?;
    let client_name = local_client_name();

    let mut candidates = vec![server.url.clone()];
    for url in &server.urls {
        if !candidates.contains(url) {
            candidates.push(url.clone());
        }
    }
    let mut last_error = None;
    for url in candidates {
        match open(
            &url,
            &server.tls_fingerprint,
            &identity,
            None,
            Some(&server.node_id),
            &client_name,
        )
        .await
        {
            Ok(opened) => {
                let Opened {
                    socket,
                    welcome,
                    nonce,
                } = opened;
                match welcome {
                    ServerFrame::Welcome {
                        node_id,
                        server_public_key,
                        role,
                        signature,
                        protocol_version,
                        device_id: _,
                    } => {
                        if node_id != server.node_id
                            || server_public_key != server.server_public_key
                        {
                            last_error = Some(AttachError::new(
                                "identity",
                                i18n::t("The node did not prove the identity that was paired"),
                            ));
                            continue;
                        }
                        if let Err(error) = crate::identity::verify(
                            &server_public_key,
                            &welcome_signing_message(
                                protocol_version,
                                &nonce,
                                &identity.public_key_b64(),
                            ),
                            &signature,
                        ) {
                            last_error = Some(AttachError::new("identity", error));
                            continue;
                        }
                        if role != server.role {
                            let mut updated = server.clone();
                            updated.role = role;
                            let _ = store.save_server(updated);
                        }
                    }
                    ServerFrame::Error { code, message } => {
                        last_error = Some(AttachError::new(&code, message));
                        continue;
                    }
                    _ => {
                        last_error = Some(AttachError::new(
                            "protocol",
                            i18n::t("The node answered with an unexpected frame"),
                        ));
                        continue;
                    }
                };
                let mut connected = server.clone();
                if connected.url != url {
                    connected.url = url.clone();
                    let _ = store.save_server(connected.clone());
                }
                return Ok(AttachConnection {
                    socket,
                    pending: VecDeque::new(),
                    server: connected,
                });
            }
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error.unwrap_or_else(|| {
        AttachError::connection(i18n::t("The paired server has no reachable address"))
    }))
}

async fn open(
    url: &str,
    tls_fingerprint: &str,
    identity: &Identity,
    pairing: Option<PairingProof>,
    expected_node_id: Option<&str>,
    client_name: &str,
) -> Result<Opened, AttachError> {
    let config = client_config(tls_fingerprint).map_err(AttachError::connection)?;
    let request = url
        .to_string()
        .into_client_request()
        .map_err(|error| AttachError::connection(error.to_string()))?;
    let (mut socket, _) = tokio::time::timeout(
        HANDSHAKE_TIMEOUT,
        connect_async_tls_with_config(request, None, true, Some(Connector::Rustls(config))),
    )
    .await
    .map_err(|_| AttachError::connection(i18n::t("The connection timed out")))?
    .map_err(|error| AttachError::connection(error.to_string()))?;

    let challenge = read_frame(&mut socket, HANDSHAKE_TIMEOUT).await?;
    let nonce = match challenge {
        ServerFrame::Challenge {
            protocol_version,
            node_id,
            nonce,
        } => {
            if protocol_version != PROTOCOL_VERSION {
                return Err(AttachError::new(
                    "protocol_version",
                    i18n::t_args(
                        "The node speaks attach protocol {version}; this client speaks {supported}",
                        &[
                            ("version", protocol_version.to_string()),
                            ("supported", PROTOCOL_VERSION.to_string()),
                        ],
                    ),
                ));
            }
            if let Some(expected) = expected_node_id
                && node_id != expected
            {
                return Err(AttachError::new(
                    "unknown_node",
                    i18n::t_args(
                        "The address answered as node {node}, expected {expected}",
                        &[("node", node_id), ("expected", expected.to_string())],
                    ),
                ));
            }
            nonce
        }
        ServerFrame::Error { code, message } => return Err(AttachError::new(&code, message)),
        _ => {
            return Err(AttachError::new(
                "protocol",
                i18n::t("The node answered with an unexpected frame"),
            ));
        }
    };

    let public_key = identity.public_key_b64();
    let signature = identity.sign(&hello_signing_message(
        PROTOCOL_VERSION,
        &nonce,
        &public_key,
    ));
    let hello = ClientFrame::Hello {
        protocol_version: PROTOCOL_VERSION,
        client_name: client_name.to_string(),
        platform: std::env::consts::OS.to_string(),
        app_version: Some(env!("CARGO_PKG_VERSION").to_string()),
        public_key,
        pairing,
        signature,
    };
    send_frame(&mut socket, &hello).await?;

    let welcome = read_frame(&mut socket, HANDSHAKE_TIMEOUT).await?;
    if let ServerFrame::Error { code, message } = &welcome {
        return Err(AttachError::new(code, message.clone()));
    }
    Ok(Opened {
        socket,
        welcome,
        nonce,
    })
}

async fn send_frame(socket: &mut Socket, frame: &ClientFrame) -> Result<(), AttachError> {
    let text =
        serde_json::to_string(frame).map_err(|error| AttachError::connection(error.to_string()))?;
    socket
        .send(Message::text(text))
        .await
        .map_err(|error| AttachError::connection(error.to_string()))
}

async fn read_frame(socket: &mut Socket, timeout: Duration) -> Result<ServerFrame, AttachError> {
    loop {
        let message = tokio::time::timeout(timeout, socket.next())
            .await
            .map_err(|_| AttachError::new("timeout", i18n::t("The node did not answer in time")))?
            .ok_or_else(|| AttachError::connection(i18n::t("The node closed the connection")))?
            .map_err(|error| AttachError::connection(error.to_string()))?;
        match message {
            Message::Text(text) => {
                return serde_json::from_str(text.as_str()).map_err(|error| {
                    AttachError::new(
                        "protocol",
                        i18n::t_args(
                            "The node sent a frame this client does not understand: {error}",
                            &[("error", error.to_string())],
                        ),
                    )
                });
            }
            Message::Ping(payload) => {
                let _ = socket.send(Message::Pong(payload)).await;
            }
            Message::Close(_) => {
                return Err(AttachError::connection(i18n::t(
                    "The node closed the connection",
                )));
            }
            _ => {}
        }
    }
}

pub struct AttachConnection {
    socket: Socket,
    pending: VecDeque<ServerFrame>,
    pub server: PairedServer,
}

impl fmt::Debug for AttachConnection {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AttachConnection")
            .field("server", &self.server.name)
            .field("node_id", &self.server.node_id)
            .field("pending", &self.pending.len())
            .finish()
    }
}

impl AttachConnection {
    pub async fn command(&mut self, command: Command) -> Result<CommandOutcome, AttachError> {
        let command_id = format!("cmd_{}", uuid::Uuid::new_v4().simple());
        let expires_at = (chrono::Utc::now() + chrono::Duration::seconds(DEFAULT_COMMAND_TTL_SECS))
            .to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        self.command_with_id(&command_id, &expires_at, command)
            .await
    }

    pub async fn command_with_id(
        &mut self,
        command_id: &str,
        expires_at: &str,
        command: Command,
    ) -> Result<CommandOutcome, AttachError> {
        send_frame(
            &mut self.socket,
            &ClientFrame::Command {
                command_id: command_id.to_string(),
                expires_at: expires_at.to_string(),
                command,
            },
        )
        .await?;

        let deadline = tokio::time::Instant::now() + COMMAND_TIMEOUT;
        loop {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                return Err(AttachError::new(
                    "timeout",
                    i18n::t("The node did not answer the command in time"),
                ));
            }
            let frame = self.read_next(remaining).await?;
            match frame {
                ServerFrame::CommandResult {
                    command_id: id,
                    ok,
                    outcome,
                    code,
                    error,
                } if id == command_id => {
                    return if ok {
                        outcome.ok_or_else(|| {
                            AttachError::new(
                                "protocol",
                                i18n::t("The node returned an empty command result"),
                            )
                        })
                    } else {
                        Err(AttachError::new(
                            code.as_deref().unwrap_or("command_failed"),
                            error.unwrap_or_else(|| i18n::t("The command failed")),
                        ))
                    };
                }
                other => self.pending.push_back(other),
            }
        }
    }

    pub async fn next_frame(&mut self, timeout: Duration) -> Result<ServerFrame, AttachError> {
        if let Some(frame) = self.pending.pop_front() {
            return Ok(frame);
        }
        self.read_next(timeout).await
    }

    async fn read_next(&mut self, timeout: Duration) -> Result<ServerFrame, AttachError> {
        let frame = read_frame(&mut self.socket, timeout).await?;
        if let ServerFrame::Error { code, message } = &frame {
            return Err(AttachError::new(code, message.clone()));
        }
        Ok(frame)
    }

    pub async fn close(mut self) {
        let _ = self.socket.close(None).await;
    }
}

fn local_client_name() -> String {
    std::env::var("PHI_DEVICE_NAME")
        .ok()
        .filter(|name| !name.trim().is_empty())
        .or_else(|| std::env::var("COMPUTERNAME").ok())
        .or_else(|| std::env::var("HOSTNAME").ok())
        .unwrap_or_else(|| "Device".to_string())
}

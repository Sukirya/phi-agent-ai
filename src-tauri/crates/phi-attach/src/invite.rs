use std::path::Path;
use std::time::Duration;

use phi_i18n as i18n;
use phi_kernel::fs_atomic::write_atomic;

use crate::protocol::{PROTOCOL_VERSION, PeerRole};
use crate::store::{
    InviteAck, InviteRequest, attach_dir, invite_ack_path, invites_dir, read_server_info,
    server_info_path,
};
use crate::token::{PairingLink, new_pairing_secret};

const ACK_TIMEOUT: Duration = Duration::from_secs(10);
const ACK_POLL: Duration = Duration::from_millis(100);
const DEFAULT_TTL: Duration = Duration::from_secs(10 * 60);
const MAX_TTL: Duration = Duration::from_secs(24 * 60 * 60);

pub struct InviteLink {
    pub link: String,
    pub lan_reachable: bool,
}

pub async fn request_invite(
    data_dir: &Path,
    label: Option<&str>,
    role: PeerRole,
    ttl: Option<Duration>,
) -> Result<InviteLink, String> {
    let info = read_server_info(&server_info_path(&attach_dir(data_dir)))?;
    if info.protocol_version != PROTOCOL_VERSION {
        return Err(i18n::t_args(
            "The node speaks attach protocol {version}; this build speaks {supported}",
            &[
                ("version", info.protocol_version.to_string()),
                ("supported", PROTOCOL_VERSION.to_string()),
            ],
        ));
    }
    let ttl = ttl.unwrap_or(DEFAULT_TTL).min(MAX_TTL);
    let secret = new_pairing_secret()?;
    let pairing_id = format!("pair_{}", uuid::Uuid::new_v4().simple());
    let expires_at = chrono::Utc::now()
        + chrono::Duration::from_std(ttl).unwrap_or_else(|_| chrono::Duration::minutes(10));
    let request = InviteRequest {
        version: 1,
        pairing_id: pairing_id.clone(),
        secret_hash: crate::identity::secret_hash(&secret),
        label: label
            .map(str::trim)
            .filter(|label| !label.is_empty())
            .map(str::to_string),
        role,
        expires_at: expires_at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
    };

    let dir = invites_dir(data_dir);
    std::fs::create_dir_all(&dir).map_err(|error| {
        i18n::t_args(
            "Failed to create the invite directory: {error}",
            &[("error", error.to_string())],
        )
    })?;
    let request_path = dir.join(format!("{pairing_id}.json"));
    let ack_path = invite_ack_path(&dir, &pairing_id);
    let bytes = serde_json::to_vec_pretty(&request).map_err(|error| error.to_string())?;
    write_atomic(&request_path, &bytes)?;

    let deadline = tokio::time::Instant::now() + ACK_TIMEOUT;
    loop {
        if ack_path.exists() {
            let ack = std::fs::read(&ack_path)
                .ok()
                .and_then(|raw| serde_json::from_slice::<InviteAck>(&raw).ok());
            let _ = std::fs::remove_file(&ack_path);
            let _ = std::fs::remove_file(&request_path);
            let Some(ack) = ack else {
                return Err(i18n::t("The node sent a damaged pairing acknowledgement"));
            };
            if !ack.ok {
                return Err(ack
                    .error
                    .unwrap_or_else(|| i18n::t("The node rejected the pairing request")));
            }
            let link = PairingLink {
                version: 1,
                pairing_id,
                secret,
                urls: info.urls,
                server_public_key: info.public_key,
                tls_fingerprint: info.tls_fingerprint,
                node_id: info.node_id,
                fingerprint: info.fingerprint,
            };
            return Ok(InviteLink {
                link: link.encode(),
                lan_reachable: info.lan_reachable,
            });
        }
        if tokio::time::Instant::now() >= deadline {
            let _ = std::fs::remove_file(&request_path);
            return Err(i18n::t(
                "The node did not answer the pairing request; start `phi-headless serve` first",
            ));
        }
        tokio::time::sleep(ACK_POLL).await;
    }
}

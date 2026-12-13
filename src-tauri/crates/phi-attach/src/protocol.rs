use serde::{Deserialize, Serialize};

use phi_domain::contracts::stream::ModelStreamEvent;
use phi_domain::view::SessionSummary;
use phi_kernel::event_bus::EventRecord;
use phi_node::{Bootstrap, SessionDetail};

pub const PROTOCOL_VERSION: u32 = 1;

pub const DEFAULT_COMMAND_TTL_SECS: i64 = 120;

pub const COMMAND_RETENTION_SECS: i64 = 7 * 24 * 60 * 60;

pub const COMMAND_LOG_LIMIT: usize = 2000;

pub mod error_code {
    pub const UNAUTHORIZED: &str = "unauthorized";
    pub const PROTOCOL_VERSION: &str = "protocol_version";
    pub const BAD_REQUEST: &str = "bad_request";
    pub const VIEW_ONLY: &str = "view_only";
    pub const COMMAND_EXPIRED: &str = "command_expired";
    pub const COMMAND_CONFLICT: &str = "command_conflict";
    pub const UNKNOWN_SESSION: &str = "unknown_session";
    pub const COMMAND_FAILED: &str = "command_failed";
    pub const INTERNAL: &str = "internal";
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PeerRole {
    Control,
    View,
}

impl PeerRole {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "control" => Some(Self::Control),
            "view" => Some(Self::View),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Control => "control",
            Self::View => "view",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ServerFrame {
    Challenge {
        protocol_version: u32,
        node_id: String,
        nonce: String,
    },
    Welcome {
        protocol_version: u32,
        node_id: String,
        server_public_key: String,
        device_id: String,
        role: PeerRole,
        signature: String,
    },
    CommandResult {
        command_id: String,
        ok: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outcome: Option<CommandOutcome>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        code: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    Event {
        record: EventRecord,
    },
    Stream {
        event: ModelStreamEvent,
    },
    Pong,
    Error {
        code: String,
        message: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ClientFrame {
    Hello {
        protocol_version: u32,
        client_name: String,
        platform: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        app_version: Option<String>,
        public_key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pairing: Option<PairingProof>,
        signature: String,
    },
    Command {
        command_id: String,
        expires_at: String,
        command: Command,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingProof {
    pub pairing_id: String,
    pub secret: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Command {
    Ping,
    Bootstrap,
    SessionList,
    SessionGet {
        session_id: String,
    },
    SessionCreate {
        #[serde(default)]
        title: Option<String>,
    },
    SessionRename {
        session_id: String,
        title: String,
    },
    SessionDelete {
        session_id: String,
    },
    SessionSubscribe {
        session_id: String,
        #[serde(default)]
        cursor: u64,
    },
    SessionUnsubscribe {
        session_id: String,
    },
    MessageSend {
        session_id: String,
        text: String,
        #[serde(default)]
        provider_id: Option<String>,
        #[serde(default)]
        model: Option<String>,
        #[serde(default)]
        thinking: Option<String>,
        #[serde(default)]
        attachment_ids: Vec<String>,
    },
    RunCancel {
        run_id: String,
    },
    ApprovalResolve {
        approval_id: String,
        approved: bool,
        #[serde(default)]
        note: Option<String>,
    },
    DevicesList,
    DeviceRevoke {
        device_id: String,
    },
    PairingsList,
    PairingCancel {
        pairing_id: String,
    },
}

impl Command {
    pub fn is_mutation(&self) -> bool {
        match self {
            Self::Ping
            | Self::Bootstrap
            | Self::SessionList
            | Self::SessionGet { .. }
            | Self::SessionSubscribe { .. }
            | Self::SessionUnsubscribe { .. }
            | Self::DevicesList
            | Self::PairingsList => false,
            Self::SessionCreate { .. }
            | Self::SessionRename { .. }
            | Self::SessionDelete { .. }
            | Self::MessageSend { .. }
            | Self::RunCancel { .. }
            | Self::ApprovalResolve { .. }
            | Self::DeviceRevoke { .. }
            | Self::PairingCancel { .. } => true,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Ping => "ping",
            Self::Bootstrap => "bootstrap",
            Self::SessionList => "session.list",
            Self::SessionGet { .. } => "session.get",
            Self::SessionCreate { .. } => "session.create",
            Self::SessionRename { .. } => "session.rename",
            Self::SessionDelete { .. } => "session.delete",
            Self::SessionSubscribe { .. } => "session.subscribe",
            Self::SessionUnsubscribe { .. } => "session.unsubscribe",
            Self::MessageSend { .. } => "message.send",
            Self::RunCancel { .. } => "run.cancel",
            Self::ApprovalResolve { .. } => "approval.resolve",
            Self::DevicesList => "device.list",
            Self::DeviceRevoke { .. } => "device.revoke",
            Self::PairingsList => "pairing.list",
            Self::PairingCancel { .. } => "pairing.cancel",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum CommandOutcome {
    Pong,
    Bootstrap { bootstrap: Bootstrap },
    SessionList { sessions: Vec<SessionSummary> },
    SessionGet { detail: SessionDetail },
    SessionCreated { session: SessionSummary },
    SessionRenamed,
    SessionDeleted { deleted: bool },
    Subscribed { session_id: String, cursor: u64 },
    Unsubscribed { session_id: String },
    MessageSent { run_id: String },
    RunCancelled { cancelled: bool },
    ApprovalResolved,
    Devices { devices: Vec<DeviceInfo> },
    DeviceRevoked { revoked: bool },
    Pairings { pairings: Vec<PairingInfo> },
    PairingCancelled { cancelled: bool },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub platform: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_version: Option<String>,
    pub role: PeerRole,
    pub fingerprint: String,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_seen_at: Option<String>,
    pub online: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingInfo {
    pub id: String,
    pub label: String,
    pub role: PeerRole,
    pub fingerprint: String,
    pub created_at: String,
    pub expires_at: String,
}

pub fn hello_signing_message(protocol_version: u32, nonce: &str, public_key: &str) -> Vec<u8> {
    format!("phi-attach/hello/{protocol_version}\n{nonce}\n{public_key}").into_bytes()
}

pub fn welcome_signing_message(
    protocol_version: u32,
    nonce: &str,
    client_public_key: &str,
) -> Vec<u8> {
    format!("phi-attach/welcome/{protocol_version}\n{nonce}\n{client_public_key}").into_bytes()
}

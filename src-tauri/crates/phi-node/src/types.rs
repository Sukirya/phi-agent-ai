use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use phi_domain::contracts::plugin::{ConnectorView, PluginSummaryView, SkillSummary};
use phi_domain::contracts::ports::ModelStatus;
use phi_domain::contracts::provider::ProviderView;
use phi_domain::contracts::stream::StreamPort;
use phi_domain::view::{PendingApprovalView, SessionSummary, SessionView};
use phi_kernel::event_bus::EventSink;
use phi_plugins::extensions::PluginUiContribution;

#[derive(Clone)]
pub struct NodeConfig {
    pub data_dir: PathBuf,
    pub workspace: Option<PathBuf>,
    pub fallback_workspace: Option<PathBuf>,
    pub event_sinks: Vec<Arc<dyn EventSink>>,
    pub stream_sink: Option<Arc<dyn StreamPort>>,
    pub language: Option<String>,
    pub writable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunMode {
    Normal,
    Degraded,
    Maintenance,
}

impl RunMode {
    pub fn as_str(self) -> &'static str {
        match self {
            RunMode::Normal => "Normal",
            RunMode::Degraded => "Degraded",
            RunMode::Maintenance => "Maintenance",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UiPreferences {
    pub theme: String,
    pub send_key: String,
    pub approval_mode: String,
    pub android_background_enabled: bool,
}

impl Default for UiPreferences {
    fn default() -> Self {
        Self {
            theme: "system".to_string(),
            send_key: "enter".to_string(),
            approval_mode: "standard".to_string(),
            android_background_enabled: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub node_id: String,
    pub mode: String,
    pub mode_reason: String,
    pub model: ModelStatus,
    pub workspace: Option<String>,
    pub sessions: Vec<SessionSummary>,
    pub last_session_id: Option<String>,
    pub providers: Vec<ProviderView>,
    pub active_provider_id: Option<String>,
    pub language: String,
    pub plugins: Vec<PluginSummaryView>,
    pub connectors: Vec<ConnectorView>,
    pub plugin_ui: Vec<PluginUiContribution>,
    pub skills: Vec<SkillSummary>,
    pub preferences: UiPreferences,
    pub data_dir: String,
    pub version: String,
    pub platform: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionDetail {
    pub session: SessionView,
    pub pending_approvals: Vec<PendingApprovalView>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SendResult {
    pub run_id: String,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SendOptions<'a> {
    pub provider_id: Option<&'a str>,
    pub model: Option<&'a str>,
    pub thinking: Option<&'a str>,
    pub attachment_ids: &'a [String],
    pub fusion: bool,
    pub skill: Option<&'a str>,
}

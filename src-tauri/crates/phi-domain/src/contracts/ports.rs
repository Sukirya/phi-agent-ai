use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use crate::governance::{ApprovalStatus, PolicyEffect, RiskLevel};

use crate::agent::WorkMode;
use crate::view::RunState;

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ModelStatus {
    pub provider: String,
    pub model: String,
    pub configured: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
    #[serde(default)]
    pub protocol: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(default)]
    pub has_key: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ThinkingEffort {
    Off,
    Low,
    Medium,
    High,
    #[serde(rename = "xhigh")]
    XHigh,
    Max,
}

impl ThinkingEffort {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "off" | "none" | "auto" | "default" | "disabled" | "false" | "0" => {
                Some(ThinkingEffort::Off)
            }
            "low" | "minimal" => Some(ThinkingEffort::Low),
            "medium" | "med" => Some(ThinkingEffort::Medium),
            "high" => Some(ThinkingEffort::High),
            "xhigh" | "x-high" | "extra-high" | "extra_high" | "extra high" => {
                Some(ThinkingEffort::XHigh)
            }
            "max" | "maximum" | "highest" => Some(ThinkingEffort::Max),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            ThinkingEffort::Off => "off",
            ThinkingEffort::Low => "low",
            ThinkingEffort::Medium => "medium",
            ThinkingEffort::High => "high",
            ThinkingEffort::XHigh => "xhigh",
            ThinkingEffort::Max => "max",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnInfo {
    pub turn_id: String,
    pub index: u64,
}

#[derive(Clone, Debug)]
pub struct StartRunRequest {
    pub fusion: bool,
    pub session_id: String,
    pub turn_id: String,
    pub workspace: PathBuf,
    pub model: Option<String>,
    pub thinking: Option<ThinkingEffort>,
    pub parent_run_id: Option<String>,
    pub agent_id: Option<String>,
    pub thread_id: Option<String>,
    pub root_agent_id: Option<String>,
    pub report_to: Option<String>,
    pub work_mode: WorkMode,
    pub lead_scale: Option<u8>,
    pub invoked_skill: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunStatus {
    pub run_id: String,
    pub session_id: String,
    pub state: RunState,
    pub steps: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_run_id: Option<String>,
}

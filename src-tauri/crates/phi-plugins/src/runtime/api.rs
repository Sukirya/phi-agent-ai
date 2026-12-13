use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use phi_domain::contracts::ports::{ApprovalStatus, PolicyEffect, RiskLevel};
use phi_domain::message::ChatMessage;

use crate::tools::api::{SideEffect, ToolCapability};

#[derive(Clone, Debug)]
pub struct PolicyInput {
    pub tool_id: String,
    pub args: Value,
    pub workspace: PathBuf,
    pub capabilities: Vec<ToolCapability>,
    pub side_effect: SideEffect,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PolicyDecision {
    pub effect: PolicyEffect,
    pub rationale: String,
}

#[derive(Clone, Debug)]
pub struct ApprovalSpec {
    pub session_id: String,
    pub run_id: String,
    pub invocation_id: String,
    pub tool_id: String,
    pub args_preview: Value,
    pub action_digest: String,
    pub risk: String,
    pub risk_level: RiskLevel,
    pub expires_in_secs: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalOutcome {
    pub status: ApprovalStatus,
    pub by: String,
    pub note: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ExecOutput {
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
}

#[derive(Clone, Debug)]
pub struct BackgroundOutput {
    pub running: bool,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Clone, Debug)]
pub struct AssembledContext {
    pub system: String,
    pub messages: Vec<ChatMessage>,
}

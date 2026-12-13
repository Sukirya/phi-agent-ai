use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

pub use phi_domain::governance::{ApprovalStatus, PolicyEffect, RiskLevel};

use phi_domain::agent::{AgentRole, AgentView, MessageKind, WorkMode};
use phi_domain::message::{ChatMessage, ContentBlock, Role};
use phi_domain::view::{PendingApprovalView, RunState, RunView, SessionSummary, SessionView};

use super::provider::ModelSpec;
use crate::auxiliary::ImagePort;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SideEffect {
    None,
    Reversible,
    Irreversible,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolCapability {
    WorkspaceRead,
    WorkspaceWrite,
    Shell,
    ShellManage,
    ToolDiscovery,
    MemoryRead,
    MemoryWrite,
    AgentControl,
    AgentMessaging,
    ExternalEgress,
    ImageGeneration,
    PluginExecution,
    SkillRead,
    PluginTool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolDefinition {
    pub id: String,
    pub name: String,
    pub description: String,
    pub input_schema: Value,
    pub side_effect: SideEffect,
    #[serde(default)]
    pub capabilities: Vec<ToolCapability>,
    #[serde(default)]
    pub deferred: bool,
}

impl ToolDefinition {
    pub fn new(
        id: &str,
        description: &str,
        properties: Value,
        required: Vec<&str>,
        side_effect: SideEffect,
        capabilities: Vec<ToolCapability>,
    ) -> Self {
        Self {
            id: id.to_string(),
            name: id.to_string(),
            description: description.to_string(),
            input_schema: serde_json::json!({
                "type": "object",
                "properties": properties,
                "required": required,
            }),
            side_effect,
            capabilities,
            deferred: false,
        }
    }

    pub fn deferred(mut self) -> Self {
        self.deferred = true;
        self
    }
}

#[derive(Clone, Debug)]
pub struct ToolCall {
    pub id: String,
    pub tool_id: String,
    pub input: Value,
}

#[derive(Clone, Debug)]
pub struct ToolProgress {
    pub message: Option<String>,
    pub fraction: Option<f64>,
    pub data: Option<Value>,
}

pub type ProgressSink = Arc<dyn Fn(ToolProgress) + Send + Sync>;

#[derive(Clone)]
pub struct ToolContext {
    pub workspace: PathBuf,
    pub session_id: String,
    pub turn_id: String,
    pub run_id: String,
    pub agent_id: String,
    pub root_agent_id: String,
    pub thread_id: String,
    pub role: AgentRole,
    pub parent_run_id: Option<String>,
    pub work_mode: WorkMode,
    pub lead_scale: u8,
    pub image: Option<Arc<dyn ImagePort>>,
    pub progress: Option<ProgressSink>,
}

impl std::fmt::Debug for ToolContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolContext")
            .field("workspace", &self.workspace)
            .field("session_id", &self.session_id)
            .field("turn_id", &self.turn_id)
            .field("run_id", &self.run_id)
            .field("agent_id", &self.agent_id)
            .field("root_agent_id", &self.root_agent_id)
            .field("thread_id", &self.thread_id)
            .field("role", &self.role)
            .field("parent_run_id", &self.parent_run_id)
            .field("work_mode", &self.work_mode)
            .field("lead_scale", &self.lead_scale)
            .field("image", &if self.image.is_some() { "Some" } else { "None" })
            .field(
                "progress",
                &if self.progress.is_some() {
                    "Some"
                } else {
                    "None"
                },
            )
            .finish()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolOutput {
    pub content: String,
    pub is_error: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<ContentBlock>,
}

#[async_trait]
pub trait ToolPort: Send + Sync {
    fn definitions(&self) -> Vec<ToolDefinition>;

    fn supports(&self, tool_id: &str) -> bool {
        self.definitions().iter().any(|d| d.id == tool_id)
    }

    async fn invoke(
        &self,
        call: &ToolCall,
        ctx: &ToolContext,
        cancel: CancellationToken,
    ) -> Result<ToolOutput, String>;
}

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
pub struct InvalidToolCall {
    pub id: String,
    pub name: String,
    pub block_index: usize,
    pub raw_arguments: String,
    pub error: String,
}

#[derive(Clone, Debug)]
pub struct ModelRequest {
    pub model: String,
    pub system: String,
    pub messages: Vec<ChatMessage>,
    pub tools: Vec<ToolDefinition>,
    pub max_output_tokens: u32,
    pub thinking: Option<ThinkingEffort>,
    pub call_id: String,
    pub run_id: String,
    pub stream: bool,
    pub images: Arc<HashMap<String, Vec<u8>>>,
}

#[derive(Clone, Debug)]
pub struct ModelResponse {
    pub blocks: Vec<ContentBlock>,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    pub invalid_tool_calls: Vec<InvalidToolCall>,
    pub finish_reason: String,
    pub estimated_usage: bool,
}

#[derive(Clone, Debug)]
pub struct ModelError {
    pub message: String,
    pub retryable: bool,
    pub partial_text: Option<String>,
}

impl ModelError {
    pub fn new(message: impl Into<String>, retryable: bool) -> Self {
        Self {
            message: message.into(),
            retryable,
            partial_text: None,
        }
    }

    pub fn with_partial_text(mut self, text: Option<String>) -> Self {
        self.partial_text = text;
        self
    }
}

#[async_trait]
pub trait ModelPort: Send + Sync {
    fn status(&self) -> ModelStatus;
    fn roster(&self) -> Vec<ModelSpec> {
        Vec::new()
    }
    fn resolve_model(&self, requested: &str) -> String {
        requested.trim().to_string()
    }
    fn resolve_model_on(&self, _provider_id: Option<&str>, requested: &str) -> String {
        self.resolve_model(requested)
    }
    fn set_api_key(&self, key: &str) -> Result<ModelStatus, String>;
    async fn invoke(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> Result<ModelResponse, ModelError>;
    async fn invoke_on(
        &self,
        _provider_id: Option<&str>,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> Result<ModelResponse, ModelError> {
        self.invoke(req, cancel).await
    }
}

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

pub trait PolicyPort: Send + Sync {
    fn evaluate(&self, input: &PolicyInput) -> PolicyDecision;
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

#[async_trait]
pub trait ApproverPort: Send + Sync {
    fn request(&self, spec: ApprovalSpec) -> Result<PendingApprovalView, String>;
    async fn wait(&self, approval_id: &str, cancel: CancellationToken) -> ApprovalOutcome;
    fn resolve(&self, approval_id: &str, approved: bool, note: Option<String>) -> bool;
    fn pending_for_session(&self, session_id: &str) -> Vec<PendingApprovalView>;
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

#[async_trait]
pub trait SandboxPort: Send + Sync {
    fn resolve_path(&self, workspace: &Path, requested: &str) -> Result<PathBuf, String>;
    async fn exec(
        &self,
        workspace: &Path,
        command: &str,
        timeout: Duration,
        cancel: CancellationToken,
    ) -> Result<ExecOutput, String>;
    async fn spawn_background(
        &self,
        _workspace: &Path,
        _command: &str,
        _owner: &str,
    ) -> Result<String, String> {
        Err("Background execution is not supported by this sandbox".to_string())
    }
    async fn background_output(
        &self,
        _shell_id: &str,
        _owner: &str,
    ) -> Result<BackgroundOutput, String> {
        Err("Background execution is not supported by this sandbox".to_string())
    }
    async fn kill_background(&self, _shell_id: &str, _owner: &str) -> Result<bool, String> {
        Err("Background execution is not supported by this sandbox".to_string())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnInfo {
    pub turn_id: String,
    pub index: u64,
}

pub trait SessionPort: Send + Sync {
    fn node_id(&self) -> String;
    fn create_session(&self, title: &str) -> Result<SessionSummary, String>;
    fn list_sessions(&self) -> Vec<SessionSummary>;
    fn get_session(&self, session_id: &str) -> Option<SessionView>;
    fn rename_session(&self, _session_id: &str, _title: &str, _source: &str) -> Result<(), String> {
        Err("session rename is not supported".to_string())
    }
    fn delete_session(&self, _session_id: &str) -> Result<bool, String> {
        Err("session delete is not supported".to_string())
    }
    fn start_turn(&self, session_id: &str) -> Result<TurnInfo, String>;
    fn append_message(
        &self,
        session_id: &str,
        turn_id: Option<&str>,
        role: Role,
        blocks: Vec<ContentBlock>,
    ) -> Result<String, String>;
    fn messages_for_thread(&self, session_id: &str, thread_id: &str) -> Vec<ChatMessage>;
    fn active_run(&self, session_id: &str) -> Option<String>;
    fn find_run(&self, run_id: &str) -> Option<(String, RunView)>;

    fn agents(&self, _session_id: &str) -> Vec<AgentView> {
        Vec::new()
    }
    fn agent(&self, _agent_id: &str) -> Option<AgentView> {
        None
    }
    fn lead_agent(&self, session_id: &str) -> Option<AgentView> {
        self.agents(session_id)
            .into_iter()
            .find(|agent| agent.role == AgentRole::Lead)
    }
    fn append_message_in_thread(
        &self,
        session_id: &str,
        turn_id: Option<&str>,
        _thread_id: &str,
        _agent_id: Option<&str>,
        _to_agent_id: Option<&str>,
        _kind: Option<MessageKind>,
        role: Role,
        blocks: Vec<ContentBlock>,
    ) -> Result<String, String> {
        self.append_message(session_id, turn_id, role, blocks)
    }
    fn active_root_run(&self, session_id: &str) -> Option<String> {
        self.active_run(session_id)
    }
    fn active_run_for_agent(&self, _agent_id: &str) -> Option<String> {
        None
    }
    fn write_lease_holder(&self, _session_id: &str) -> Option<String> {
        None
    }
}

#[derive(Clone, Debug)]
pub struct AssembledContext {
    pub system: String,
    pub messages: Vec<ChatMessage>,
}

pub trait ContextPort: Send + Sync {
    fn assemble(
        &self,
        history: Vec<ChatMessage>,
        workspace: &Path,
        max_history_units: usize,
    ) -> AssembledContext;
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

pub trait RuntimePort: Send + Sync {
    fn start_run(&self, req: StartRunRequest) -> Result<String, String>;
    fn cancel(&self, run_id: &str, reason: &str) -> bool;
    fn status(&self, run_id: &str) -> Option<RunStatus>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thinking_effort_parses_aliases_and_budgets() {
        assert_eq!(ThinkingEffort::parse("OFF"), Some(ThinkingEffort::Off));
        assert_eq!(ThinkingEffort::parse("none"), Some(ThinkingEffort::Off));
        assert_eq!(ThinkingEffort::parse("auto"), Some(ThinkingEffort::Off));
        assert_eq!(
            ThinkingEffort::parse(" default "),
            Some(ThinkingEffort::Off)
        );
        assert_eq!(ThinkingEffort::parse("Low"), Some(ThinkingEffort::Low));
        assert_eq!(
            ThinkingEffort::parse("MEDIUM"),
            Some(ThinkingEffort::Medium)
        );
        assert_eq!(ThinkingEffort::parse("high"), Some(ThinkingEffort::High));
        assert_eq!(ThinkingEffort::parse("XHIGH"), Some(ThinkingEffort::XHigh));
        assert_eq!(
            ThinkingEffort::parse("extra-high"),
            Some(ThinkingEffort::XHigh)
        );
        assert_eq!(ThinkingEffort::parse("maximum"), Some(ThinkingEffort::Max));
        assert_eq!(ThinkingEffort::parse("extreme"), None);
        assert_eq!(ThinkingEffort::High.as_str(), "high");
        assert_eq!(ThinkingEffort::XHigh.as_str(), "xhigh");
        assert_eq!(ThinkingEffort::Max.as_str(), "max");
        assert_eq!(
            serde_json::to_string(&ThinkingEffort::Medium).unwrap(),
            "\"medium\""
        );
        assert_eq!(
            serde_json::to_string(&ThinkingEffort::XHigh).unwrap(),
            "\"xhigh\""
        );
        assert_eq!(
            serde_json::to_string(&ThinkingEffort::Max).unwrap(),
            "\"max\""
        );
    }
}

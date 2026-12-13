use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use phi_domain::agent::{AgentRole, AgentView, MessageKind, WorkMode};
use phi_domain::message::{ChatMessage, ContentBlock, Role};
use phi_domain::view::{PendingApprovalView, RunState, RunView, SessionSummary, SessionView};

use super::provider::ModelSpec;
use crate::auxiliary::ImagePort;

// ─────────────────────────── tools ───────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SideEffect {
    None,
    Reversible,
    Irreversible,
}

/// What a tool can do, independent of its concrete id. Policy, workspace
/// leases, risk display and tool filtering consume this metadata so adding a
/// tool does not require editing every subsystem.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolCapability {
    WorkspaceRead,
    WorkspaceWrite,
    Shell,
    /// Read output from / stop a background shell started by `Bash`.
    ShellManage,
    /// Discover and load deferred tools.
    ToolDiscovery,
    MemoryRead,
    MemoryWrite,
    AgentControl,
    AgentMessaging,
    ExternalEgress,
    ImageGeneration,
    /// Third-party plugin code runs outside the host's sandbox and inherits
    /// the user's OS permissions. Untrusted plugin tools always carry this
    /// capability so policy asks before the first invocation.
    PluginExecution,
    /// Load and read a skill's instructions. Read-only and lives outside the
    /// workspace, so it has its own capability instead of borrowing file read.
    SkillRead,
    /// A trusted plugin tool with no declared dangerous capabilities. It is
    /// allowed only when it declares `side_effect: none`; unknown tool ids are
    /// still denied, so this is not a default-allow path.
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
    /// Deferred tools are not sent to the model by default. `ToolSearch`
    /// matches them and the loop adds the matches to later requests, keeping
    /// rarely used schemas out of the context until they are needed.
    #[serde(default)]
    pub deferred: bool,
}

#[derive(Clone, Debug)]
pub struct ToolCall {
    pub id: String,
    pub tool_id: String,
    pub input: Value,
}

/// Incremental progress reported by a tool implementation (plugins, long
/// running local tools). The run loop throttles it before it reaches the UI.
#[derive(Clone, Debug)]
pub struct ToolProgress {
    pub message: Option<String>,
    /// Completion in `0.0..=1.0`, when the tool knows it.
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
    /// Optional image asset store. Tools that return image content (for
    /// example `Read`) store the bytes here and attach an asset reference so
    /// the model request can resolve it later.
    pub image: Option<Arc<dyn ImagePort>>,
    /// Optional progress channel for long-running work.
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
    /// Extra content blocks appended right after the tool_result block in the
    /// same user message. Currently only `ContentBlock::Image` blocks are
    /// honored by the run loop.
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

// ─────────────────────────── model ───────────────────────────

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ModelStatus {
    /// Human-facing provider name (`none` when no provider is configured).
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
    /// Advertised context window of the active model, when known. The runtime
    /// uses it to size conversation history; it is not a spend limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u64>,
}

/// How much extended reasoning the model should spend on a single call.
///
/// The wire representation differs per protocol: Anthropic takes a token
/// budget, while the OpenAI protocols take a named effort. `Off` and `None`
/// both mean "do not ask for reasoning".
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
    /// Accepts case-insensitive names plus the aliases users are likely to
    /// type. `none` and `auto` both mean "off" (the provider default).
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
    /// The tool_use id. The loop still emits a matching tool_result so the
    /// conversation stays valid.
    pub id: String,
    pub name: String,
    /// Index into the response's block list. Used to align generated ids when
    /// the parser produced an id-less block.
    pub block_index: usize,
    /// The raw argument text exactly as the model produced it.
    pub raw_arguments: String,
    /// The parser error that made the call unusable.
    pub error: String,
}

#[derive(Clone, Debug)]
pub struct ModelRequest {
    pub model: String,
    pub system: String,
    pub messages: Vec<ChatMessage>,
    pub tools: Vec<ToolDefinition>,
    pub max_output_tokens: u32,
    /// Extended reasoning effort for this call. `None` leaves the provider
    /// default untouched.
    pub thinking: Option<ThinkingEffort>,
    /// Correlation ids used for transient stream events.
    pub call_id: String,
    pub run_id: String,
    /// Whether the shell can consume incremental output. The gateway only
    /// streams when a sink is registered.
    pub stream: bool,
    /// Resolved bytes for `ContentBlock::Image` blocks, keyed by asset id.
    /// Session snapshots keep only the asset id; this map is built per run.
    pub images: Arc<HashMap<String, Vec<u8>>>,
}

#[derive(Clone, Debug)]
pub struct ModelResponse {
    pub blocks: Vec<ContentBlock>,
    /// Non-cached input tokens.
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    /// Tool calls whose streamed arguments were not valid JSON. They stay in
    /// `blocks` (so the history is valid) but must not be executed.
    pub invalid_tool_calls: Vec<InvalidToolCall>,
    pub finish_reason: String,
    pub estimated_usage: bool,
}

#[derive(Clone, Debug)]
pub struct ModelError {
    pub message: String,
    pub retryable: bool,
    /// Text the model had already streamed when the call failed. The loop
    /// keeps it in the transcript instead of dropping visible output.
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
    /// Models available for delegation. Empty when no provider is configured.
    fn roster(&self) -> Vec<ModelSpec> {
        Vec::new()
    }
    /// Resolve a requested model id (`default` selects the primary model).
    fn resolve_model(&self, requested: &str) -> String {
        requested.trim().to_string()
    }
    /// Resolve a model id against a specific provider. `None` uses the active
    /// provider. Used by auxiliary roles that bind their own provider.
    fn resolve_model_on(&self, _provider_id: Option<&str>, requested: &str) -> String {
        self.resolve_model(requested)
    }
    /// Empty string clears the key. Returns the new status.
    fn set_api_key(&self, key: &str) -> Result<ModelStatus, String>;
    async fn invoke(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> Result<ModelResponse, ModelError>;
    /// Invoke on a specific provider when `provider_id` is set. Defaults to
    /// the active provider.
    async fn invoke_on(
        &self,
        _provider_id: Option<&str>,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> Result<ModelResponse, ModelError> {
        self.invoke(req, cancel).await
    }
}

// ─────────────────────────── policy ───────────────────────────

#[derive(Clone, Debug)]
pub struct PolicyInput {
    pub tool_id: String,
    pub args: Value,
    pub workspace: PathBuf,
    pub capabilities: Vec<ToolCapability>,
    pub side_effect: SideEffect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PolicyEffect {
    Allow,
    Deny,
    Ask,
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

// ─────────────────────────── approval ───────────────────────────

#[derive(Clone, Debug)]
pub struct ApprovalSpec {
    pub session_id: String,
    pub run_id: String,
    pub invocation_id: String,
    pub tool_id: String,
    pub args_preview: Value,
    pub action_digest: String,
    /// Localized human-readable risk sentence.
    pub risk: String,
    /// Structured risk tier (`low`, `medium`, `high`).
    pub risk_level: String,
    pub expires_in_secs: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum ApprovalStatus {
    Approved,
    Rejected,
    Expired,
}

impl ApprovalStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            ApprovalStatus::Approved => "Approved",
            ApprovalStatus::Rejected => "Rejected",
            ApprovalStatus::Expired => "Expired",
        }
    }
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
    /// Register an approval request and emit `ApprovalRequested`.
    fn request(&self, spec: ApprovalSpec) -> Result<PendingApprovalView, String>;
    /// Wait for a resolution. Timeout / cancellation resolves as `Expired`.
    async fn wait(&self, approval_id: &str, cancel: CancellationToken) -> ApprovalOutcome;
    /// Human (or auxiliary) resolution coming from the shell.
    fn resolve(&self, approval_id: &str, approved: bool, note: Option<String>) -> bool;
    fn pending_for_session(&self, session_id: &str) -> Vec<PendingApprovalView>;
}

// ─────────────────────────── sandbox ───────────────────────────

#[derive(Clone, Debug)]
pub struct ExecOutput {
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    /// True when the process produced more output than the retained buffer.
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
}

/// Output of a background shell started by `Bash` with `run_in_background`.
#[derive(Clone, Debug)]
pub struct BackgroundOutput {
    pub running: bool,
    pub exit_code: Option<i32>,
    /// Output produced since the previous `BashOutput` call.
    pub stdout: String,
    pub stderr: String,
}

#[async_trait]
pub trait SandboxPort: Send + Sync {
    /// Resolve a workspace-relative path and reject escapes.
    fn resolve_path(&self, workspace: &Path, requested: &str) -> Result<PathBuf, String>;
    async fn exec(
        &self,
        workspace: &Path,
        command: &str,
        timeout: Duration,
        cancel: CancellationToken,
    ) -> Result<ExecOutput, String>;
    /// Start a command and return a shell id without waiting for it. `owner`
    /// is the session id; other sessions must not see or control this shell.
    async fn spawn_background(
        &self,
        _workspace: &Path,
        _command: &str,
        _owner: &str,
    ) -> Result<String, String> {
        Err("Background execution is not supported by this sandbox".to_string())
    }
    /// New output since the previous call, plus whether the shell is running.
    /// Returns the same unknown-shell error when `owner` does not own it.
    async fn background_output(
        &self,
        _shell_id: &str,
        _owner: &str,
    ) -> Result<BackgroundOutput, String> {
        Err("Background execution is not supported by this sandbox".to_string())
    }
    /// Terminate a background shell. Returns false when the id is unknown or
    /// belongs to another `owner` session.
    async fn kill_background(&self, _shell_id: &str, _owner: &str) -> Result<bool, String> {
        Err("Background execution is not supported by this sandbox".to_string())
    }
}

// ─────────────────────────── session ───────────────────────────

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
    /// Rename a session and record where the title came from.
    fn rename_session(&self, _session_id: &str, _title: &str, _source: &str) -> Result<(), String> {
        Err("session rename is not supported".to_string())
    }
    /// Archive a session so it leaves the session list. The journal keeps the
    /// historical events; replay folds the archive and hides the session.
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
    /// Find a run by id across all sessions. Shells use this after the run has
    /// left the in-memory runtime map (or when they are a different process).
    fn find_run(&self, run_id: &str) -> Option<(String, RunView)>;

    // ── agent / thread read model (defaults keep older implementations valid) ──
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

// ─────────────────────────── context ───────────────────────────

#[derive(Clone, Debug)]
pub struct AssembledContext {
    pub system: String,
    pub messages: Vec<ChatMessage>,
}

pub trait ContextPort: Send + Sync {
    /// Assemble the model context. `max_history_units` bounds the conversation
    /// history in estimated tokens (ASCII is roughly four characters per token,
    /// CJK roughly one character per token); the first user task message is
    /// always retained.
    fn assemble(
        &self,
        history: Vec<ChatMessage>,
        workspace: &Path,
        max_history_units: usize,
    ) -> AssembledContext;
}

// ─────────────────────────── runtime ───────────────────────────

#[derive(Clone, Debug)]
pub struct StartRunRequest {
    /// Whether the lead may delegate to sidekicks for this run.
    pub fusion: bool,
    pub session_id: String,
    pub turn_id: String,
    pub workspace: PathBuf,
    /// Per-message model override. `None` means the provider's primary model.
    pub model: Option<String>,
    /// Per-message extended reasoning effort.
    pub thinking: Option<ThinkingEffort>,
    /// Set for a child run created by a subagent delegation.
    pub parent_run_id: Option<String>,
    pub agent_id: Option<String>,
    pub thread_id: Option<String>,
    pub root_agent_id: Option<String>,
    pub report_to: Option<String>,
    pub work_mode: WorkMode,
    /// The lead model's capability scale, used to enforce the delegation cap.
    pub lead_scale: Option<u8>,
    /// A skill the user explicitly invoked for this run. Its body is injected
    /// once, before the first model call, without entering the transcript.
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

//! Plugin system contracts.
//!
//! A plugin is a directory with a `plugin.json` manifest. It may contribute
//! skills, prompt guidance, tools, lifecycle hooks, connectors and UI, in any
//! combination. Built-in and third-party plugins use the same manifest and the
//! same sidecar protocol; the only difference is where the package lives.
//!
//! This module holds the *shared shape*: manifest types, wire protocol
//! payloads, host-facing views and the `PluginPort` used by the run loop.
//! The runtime that discovers packages, supervises sidecars and enforces trust
//! lives in `phi-plugins`.

use std::collections::BTreeMap;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

/// Manifest API version understood by this host. A plugin declares the single
/// API version it targets; incompatible packages are rejected at load time.
pub const PLUGIN_API_VERSION: u32 = 1;

/// Sidecar JSONL protocol version. Sent in the `initialize` handshake.
pub const PLUGIN_PROTOCOL_VERSION: u32 = 1;

/// Largest prompt fragment a plugin may inject, in characters. Bounds the
/// context cost of a misbehaving package.
pub const MAX_PROMPT_CHARS: usize = 24_000;

/// Largest skill body returned by the `Skill` tool, in characters.
pub const MAX_SKILL_CHARS: usize = 120_000;

/// Largest single skill resource returned by the `Skill` tool.
pub const MAX_SKILL_RESOURCE_BYTES: usize = 512 * 1024;

// ─────────────────────────── manifest ───────────────────────────

fn default_api_version() -> u32 {
    PLUGIN_API_VERSION
}

fn default_prompt_scope() -> String {
    "lead".to_string()
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginManifest {
    /// Globally unique id (`phi.inline-ui`, `com.example.git-tools`).
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default = "default_api_version")]
    pub api_version: u32,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub homepage: Option<String>,
    /// `desktop`, `server`, `headless`, `android`, `ios`. Empty means all.
    #[serde(default)]
    pub platforms: Vec<String>,
    /// System-prompt fragment contributed while the plugin is enabled.
    #[serde(default)]
    pub prompt: Option<String>,
    /// `lead` (default) appends the prompt only to the lead agent; `all`
    /// also appends it to subagent runs.
    #[serde(default = "default_prompt_scope")]
    pub prompt_scope: String,
    /// `SKILL.md` files (relative paths) contributed by this plugin.
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default)]
    pub runtime: Option<PluginRuntime>,
    #[serde(default)]
    pub tools: Vec<PluginToolManifest>,
    /// Lifecycle events this plugin wants to observe or intercept.
    #[serde(default)]
    pub hooks: Vec<String>,
    #[serde(default)]
    pub connectors: Vec<ConnectorManifest>,
    #[serde(default)]
    pub ui: PluginUiManifest,
    #[serde(default)]
    pub config: Vec<PluginConfigField>,
    /// Declared capabilities, shown to the user before enabling.
    #[serde(default)]
    pub permissions: Vec<String>,
    /// Whether the plugin is enabled on first discovery. Built-in plugins opt
    /// in; installed third-party plugins are enabled by the install action.
    #[serde(default)]
    pub default_enabled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginRuntime {
    /// Only `sidecar` is defined in API version 1.
    #[serde(default = "default_sidecar")]
    pub kind: String,
    /// Either a relative executable inside the package (`./bin/host`) or an
    /// interpreter on `PATH` (`node`, `bun`, `python3`) whose first argument is
    /// a relative script inside the package.
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Per-call timeout. Tools may override it in their own descriptor.
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

fn default_sidecar() -> String {
    "sidecar".to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginToolManifest {
    /// Claude-Code-style tool name (`search_issues`, `parsePdf`).
    pub name: String,
    pub description: String,
    /// JSON Schema for the tool input, matching Claude Code's tool contract.
    #[serde(default)]
    pub input_schema: Value,
    #[serde(default)]
    pub side_effect: PluginSideEffect,
    /// Explicit capability declarations. The host adds the approval-gating
    /// `plugin_execution` capability while the plugin is untrusted.
    #[serde(default)]
    pub capabilities: Vec<String>,
    /// Plugin tools are deferred by default so their schemas stay out of the
    /// model context until `ToolSearch` finds them.
    #[serde(default = "default_true")]
    pub deferred: bool,
    /// Set for a tool that should always be sent with the catalog.
    #[serde(default)]
    pub always_load: bool,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    /// Tools that need a connector stay hidden until at least one connection
    /// for that connector is active.
    #[serde(default)]
    pub connector: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginSideEffect {
    #[default]
    None,
    Reversible,
    Irreversible,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginUiManifest {
    #[serde(default)]
    pub message_renderers: Vec<MessageRendererManifest>,
    #[serde(default)]
    pub message_actions: Vec<MessageActionManifest>,
    #[serde(default)]
    pub composer_actions: Vec<ComposerActionManifest>,
    #[serde(default)]
    pub panels: Vec<PanelManifest>,
    #[serde(default)]
    pub status_items: Vec<StatusItemManifest>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum RendererKind {
    /// Host-rendered declarative HTML; the plugin supplies CSS and claims a
    /// fenced-code tag (and optionally raw HTML blocks).
    Declarative,
    /// Isolated, script-enabled iframe. The plugin ships a self-contained HTML
    /// entry and talks to the host over `postMessage`.
    Iframe,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MessageRendererManifest {
    pub id: String,
    #[serde(default)]
    pub label: String,
    pub kind: RendererKind,
    /// Fenced-code info string handled by this renderer (for example `html`).
    #[serde(default)]
    pub fence: Option<String>,
    /// Claim top-level raw HTML blocks as well as the fence.
    #[serde(default)]
    pub raw_html: bool,
    /// Iframe entry (`ui.html`). Required for `iframe`.
    #[serde(default)]
    pub entry: Option<String>,
    /// Declarative stylesheet (`ui.css`). Required for `declarative`.
    #[serde(default)]
    pub style: Option<String>,
    /// Wrapper class used by the declarative renderer (`.inline-ui`).
    #[serde(default)]
    pub root_class: Option<String>,
    /// Table class that renders as a chart in the declarative renderer.
    #[serde(default)]
    pub chart_class: Option<String>,
    /// Template attribute that switches to the isolated rich-HTML frame.
    #[serde(default)]
    pub rich_attribute: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MessageActionManifest {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub icon: Option<String>,
    /// Message inserted into the composer when the action is chosen. `{text}`
    /// expands to the assistant message text.
    pub prompt: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ComposerActionManifest {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub icon: Option<String>,
    pub insert: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PanelManifest {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub icon: Option<String>,
    /// Self-contained HTML entry, rendered in an isolated iframe.
    pub entry: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StatusItemManifest {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub panel: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PluginConfigField {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub description: String,
    /// `string`, `text`, `secret`, `number`, `boolean` or `select`.
    #[serde(default = "default_field_type")]
    pub field_type: String,
    #[serde(default)]
    pub default: Value,
    #[serde(default)]
    pub options: Vec<PluginConfigOption>,
    #[serde(default)]
    pub placeholder: String,
}

fn default_field_type() -> String {
    "string".to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PluginConfigOption {
    pub value: String,
    pub label: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectorManifest {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub icon: Option<String>,
    pub auth: ConnectorAuth,
    /// Names of this plugin's tools that require a connection.
    #[serde(default)]
    pub tools: Vec<String>,
    /// Scopes the user is granting, shown before authorization.
    #[serde(default)]
    pub scopes: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectorAuth {
    /// `api_key`, `oauth2` or `custom`.
    pub kind: String,
    #[serde(default)]
    pub fields: Vec<ConnectorField>,
    #[serde(default)]
    pub oauth: Option<OAuthSpec>,
    #[serde(default)]
    pub instructions: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ConnectorField {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub placeholder: String,
    #[serde(default)]
    pub secret: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthSpec {
    pub authorization_url: String,
    pub token_url: String,
    pub client_id: String,
    #[serde(default)]
    pub client_secret: Option<String>,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub extra_authorize_params: BTreeMap<String, String>,
    #[serde(default)]
    pub extra_token_params: BTreeMap<String, String>,
    /// PKCE is on unless explicitly disabled. Public clients should keep it on.
    #[serde(default = "default_true")]
    pub pkce: bool,
}

// ─────────────────────────── host views ───────────────────────────

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PluginSummaryView {
    pub id: String,
    pub name: String,
    pub version: String,
    pub api_version: u32,
    pub description: String,
    pub author: Option<String>,
    pub homepage: Option<String>,
    pub builtin: bool,
    pub enabled: bool,
    pub trusted: bool,
    /// True when the package ships executable code (a sidecar or a UI iframe).
    pub has_code: bool,
    /// `stopped`, `running`, `error` or `invalid`.
    pub status: String,
    pub error: Option<String>,
    /// Human capability summary: `skills`, `prompt`, `tools`, `hooks`,
    /// `connectors`, `ui`.
    pub capabilities: Vec<String>,
    pub permissions: Vec<String>,
    pub default_enabled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PluginDetailView {
    #[ts(flatten)]
    pub summary: PluginSummaryView,
    pub prompt_chars: usize,
    pub skills: Vec<SkillSummary>,
    pub tools: Vec<PluginToolView>,
    pub hooks: Vec<String>,
    pub connectors: Vec<ConnectorView>,
    pub ui: PluginUiView,
    pub config: Vec<PluginConfigField>,
    pub config_values: BTreeMap<String, Value>,
    pub errors: Vec<String>,
    pub install_dir: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PluginToolView {
    /// Namespaced model-facing tool id (`plugin__github__search_issues`).
    pub id: String,
    pub name: String,
    pub description: String,
    pub side_effect: String,
    pub deferred: bool,
    pub connector: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PluginUiView {
    pub renderers: Vec<MessageRendererManifest>,
    pub message_actions: Vec<MessageActionManifest>,
    pub composer_actions: Vec<ComposerActionManifest>,
    pub panels: Vec<PanelManifest>,
    pub status_items: Vec<StatusItemManifest>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SkillSummary {
    pub name: String,
    pub description: String,
    pub plugin_id: String,
    pub plugin_name: String,
    /// `model`, `user` or `both`.
    pub invocation: String,
    pub path: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SkillContent {
    pub name: String,
    pub body: String,
    pub resources: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ConnectorView {
    pub id: String,
    pub plugin_id: String,
    pub plugin_name: String,
    pub name: String,
    pub description: String,
    pub icon: Option<String>,
    pub auth_kind: String,
    pub scopes: Vec<String>,
    pub fields: Vec<ConnectorField>,
    pub instructions: String,
    /// Connected instances, oldest first.
    pub connections: Vec<ConnectionView>,
    pub tools: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionView {
    pub id: String,
    pub account: String,
    pub label: String,
    /// `connected`, `expired` or `error`.
    pub status: String,
    pub connected_at: String,
    pub expires_at: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ConnectorConnectView {
    /// For OAuth: the URL the user opens. For custom auth: a plugin-supplied
    /// URL, when any.
    pub url: Option<String>,
    /// Instructions shown next to the URL.
    pub instructions: String,
    /// Fields the plugin wants the user to fill in for a custom flow.
    pub fields: Vec<ConnectorField>,
    /// Opaque handle for `connector_connect_complete` (OAuth state / custom
    /// handshake id).
    pub attempt_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ConnectorCompleteInput {
    pub plugin_id: String,
    pub connector_id: String,
    pub attempt_id: String,
    /// Pasted authorization code or full redirect URL (OAuth), or field values
    /// for an API-key/custom flow.
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub fields: BTreeMap<String, String>,
    /// Optional display label for a new connection instance.
    #[serde(default)]
    pub label: Option<String>,
}

// ─────────────────────────── runtime port ───────────────────────────

#[derive(Clone, Debug)]
pub struct PluginContextInput {
    pub session_id: String,
    pub run_id: String,
    pub agent_id: String,
    pub workspace: std::path::PathBuf,
    pub system: String,
    /// True for the lead agent; subagent runs get skill guidance but plugin
    /// prompts default to the lead only.
    pub is_lead: bool,
    /// Set when the user explicitly invoked a skill for this run.
    pub invoked_skill: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct PluginContextOutput {
    /// Ordered fragments appended to the system prompt.
    pub append: Vec<String>,
    /// Skill body the user explicitly invoked; injected for this run only.
    pub invoked_skill_body: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ToolHookInput {
    pub session_id: String,
    pub run_id: String,
    pub tool_id: String,
    pub input: Value,
}

#[derive(Clone, Debug)]
pub enum ToolHookDecision {
    Allow,
    /// Plugin supplied replacement arguments.
    Modify(Value),
    Deny(String),
}

#[derive(Clone, Debug)]
pub struct ToolAfterHookInput {
    pub session_id: String,
    pub run_id: String,
    pub tool_id: String,
    pub input: Value,
    pub content: String,
    pub is_error: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ToolAfterHookResult {
    pub content: Option<String>,
    pub is_error: Option<bool>,
}

/// Host-facing view of the plugin runtime, consumed by the run loop.
///
/// The runtime is assembled once per node; enabling or disabling a plugin
/// changes the answers immediately without rebuilding the node.
#[async_trait]
pub trait PluginPort: Send + Sync {
    fn skill_summaries(&self) -> Vec<SkillSummary>;

    /// Load a skill body or a text resource inside the skill directory.
    fn read_skill(&self, name: &str, resource: Option<&str>) -> Result<SkillContent, String>;

    /// Append plugin prompt guidance, the skill index and plugin hooks to the
    /// system prompt. Cheap and allocation-free when no plugin contributes.
    async fn augment_context(
        &self,
        input: PluginContextInput,
        cancel: CancellationToken,
    ) -> PluginContextOutput;

    /// Let hooks inspect or rewrite a tool call before policy evaluation.
    async fn before_tool(
        &self,
        input: ToolHookInput,
        cancel: CancellationToken,
    ) -> ToolHookDecision;

    /// Let hooks rewrite a tool result before it enters the model context.
    async fn after_tool(
        &self,
        input: ToolAfterHookInput,
        cancel: CancellationToken,
    ) -> Option<ToolAfterHookResult>;
}

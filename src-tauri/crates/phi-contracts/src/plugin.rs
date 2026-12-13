use std::collections::BTreeMap;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

pub const PLUGIN_API_VERSION: u32 = 1;

pub const PLUGIN_PROTOCOL_VERSION: u32 = 1;

pub const MAX_PROMPT_CHARS: usize = 24_000;

pub const MAX_SKILL_CHARS: usize = 120_000;

pub const MAX_SKILL_RESOURCE_BYTES: usize = 512 * 1024;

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
    #[serde(default)]
    pub platforms: Vec<String>,
    #[serde(default)]
    pub prompt: Option<String>,
    #[serde(default = "default_prompt_scope")]
    pub prompt_scope: String,
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default)]
    pub runtime: Option<PluginRuntime>,
    #[serde(default)]
    pub tools: Vec<PluginToolManifest>,
    #[serde(default)]
    pub hooks: Vec<String>,
    #[serde(default)]
    pub connectors: Vec<ConnectorManifest>,
    #[serde(default)]
    pub ui: PluginUiManifest,
    #[serde(default)]
    pub config: Vec<PluginConfigField>,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub default_enabled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginRuntime {
    #[serde(default = "default_sidecar")]
    pub kind: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

fn default_sidecar() -> String {
    "sidecar".to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginToolManifest {
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub input_schema: Value,
    #[serde(default)]
    pub side_effect: PluginSideEffect,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default = "default_true")]
    pub deferred: bool,
    #[serde(default)]
    pub always_load: bool,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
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
    Declarative,
    Iframe,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MessageRendererManifest {
    pub id: String,
    #[serde(default)]
    pub label: String,
    pub kind: RendererKind,
    #[serde(default)]
    pub fence: Option<String>,
    #[serde(default)]
    pub raw_html: bool,
    #[serde(default)]
    pub entry: Option<String>,
    #[serde(default)]
    pub style: Option<String>,
    #[serde(default)]
    pub root_class: Option<String>,
    #[serde(default)]
    pub chart_class: Option<String>,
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
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default)]
    pub scopes: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectorAuth {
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
    #[serde(default = "default_true")]
    pub pkce: bool,
}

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
    pub has_code: bool,
    pub status: String,
    pub error: Option<String>,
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
    pub connections: Vec<ConnectionView>,
    pub tools: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionView {
    pub id: String,
    pub account: String,
    pub label: String,
    pub status: String,
    pub connected_at: String,
    pub expires_at: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ConnectorConnectView {
    pub url: Option<String>,
    pub instructions: String,
    pub fields: Vec<ConnectorField>,
    pub attempt_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ConnectorCompleteInput {
    pub plugin_id: String,
    pub connector_id: String,
    pub attempt_id: String,
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub fields: BTreeMap<String, String>,
    #[serde(default)]
    pub label: Option<String>,
}

#[derive(Clone, Debug)]
pub struct PluginContextInput {
    pub session_id: String,
    pub run_id: String,
    pub agent_id: String,
    pub workspace: std::path::PathBuf,
    pub system: String,
    pub is_lead: bool,
    pub invoked_skill: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct PluginContextOutput {
    pub append: Vec<String>,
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

#[async_trait]
pub trait PluginPort: Send + Sync {
    fn skill_summaries(&self) -> Vec<SkillSummary>;

    fn read_skill(&self, name: &str, resource: Option<&str>) -> Result<SkillContent, String>;

    async fn augment_context(
        &self,
        input: PluginContextInput,
        cancel: CancellationToken,
    ) -> PluginContextOutput;

    async fn before_tool(
        &self,
        input: ToolHookInput,
        cancel: CancellationToken,
    ) -> ToolHookDecision;

    async fn after_tool(
        &self,
        input: ToolAfterHookInput,
        cancel: CancellationToken,
    ) -> Option<ToolAfterHookResult>;
}

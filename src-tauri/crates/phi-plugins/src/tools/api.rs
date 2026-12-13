use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use phi_domain::agent::{AgentRole, WorkMode};
use phi_domain::message::ContentBlock;

use crate::auxiliary::image::ImagePlugin;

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
    WebAccess,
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
    pub image: Option<Arc<ImagePlugin>>,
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
            .field("image", &self.image.as_ref().map(|_| "ImagePlugin"))
            .field("progress", &self.progress.as_ref().map(|_| "ProgressSink"))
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

pub struct ToolRegistry {
    providers: std::sync::RwLock<Vec<Arc<dyn ToolPort>>>,
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self {
            providers: std::sync::RwLock::new(Vec::new()),
        }
    }
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&self, provider: Arc<dyn ToolPort>) {
        self.providers.write().unwrap().push(provider);
    }

    pub fn definitions(&self) -> Vec<ToolDefinition> {
        self.providers
            .read()
            .unwrap()
            .iter()
            .flat_map(|provider| provider.definitions())
            .collect()
    }

    pub fn definition(&self, tool_id: &str) -> Option<ToolDefinition> {
        self.providers
            .read()
            .unwrap()
            .iter()
            .flat_map(|provider| provider.definitions())
            .find(|definition| definition.id == tool_id)
    }

    pub fn find(&self, tool_id: &str) -> Option<Arc<dyn ToolPort>> {
        self.providers
            .read()
            .unwrap()
            .iter()
            .find(|provider| provider.supports(tool_id))
            .cloned()
    }
}

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use crate::auxiliary::{AuxiliaryPort, DecisionPort, ImagePort};
use crate::memory::MemoryPort;
use crate::plugin::PluginPort;
use crate::ports::{
    ApproverPort, ContextPort, ModelPort, PolicyPort, SandboxPort, SessionPort, ToolDefinition,
    ToolPort,
};

#[derive(Default)]
pub struct ToolRegistry {
    providers: RwLock<Vec<Arc<dyn ToolPort>>>,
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

pub struct ApprovalMode {
    full_access: AtomicBool,
}

impl ApprovalMode {
    pub fn new(full_access: bool) -> Self {
        Self {
            full_access: AtomicBool::new(full_access),
        }
    }

    pub fn full_access(&self) -> bool {
        self.full_access.load(Ordering::Relaxed)
    }

    pub fn set_full_access(&self, enabled: bool) {
        self.full_access.store(enabled, Ordering::Relaxed);
    }
}

#[derive(Clone)]
pub struct RuntimeDeps {
    pub session: Arc<dyn SessionPort>,
    pub model: Arc<dyn ModelPort>,
    pub policy: Arc<dyn PolicyPort>,
    pub sandbox: Arc<dyn SandboxPort>,
    pub approver: Arc<dyn ApproverPort>,
    pub context: Arc<dyn ContextPort>,
    pub tools: Arc<ToolRegistry>,
    pub approval_mode: Arc<ApprovalMode>,
    pub plugins: Option<Arc<dyn PluginPort>>,
    pub memory: Option<Arc<dyn MemoryPort>>,
    pub image: Option<Arc<dyn ImagePort>>,
    pub decision: Option<Arc<dyn DecisionPort>>,
    pub auxiliary: Option<Arc<dyn AuxiliaryPort>>,
}

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::auxiliary::AuxiliaryPlugin;
use crate::auxiliary::decision::DecisionPlugin;
use crate::auxiliary::image::ImagePlugin;
use crate::extensions::PluginManager;
use crate::gateway::model_gateway::ModelGateway;
use crate::memory::MemoryPlugin;
use crate::runtime::approver::HumanApprover;
use crate::runtime::context::DefaultContextPlugin;
use crate::runtime::policy::DefaultPolicyPlugin;
use crate::session::SessionPlugin;
use crate::tools::api::ToolRegistry;
use crate::tools::sandbox::FsSandboxPlugin;
use crate::web::WebPlugin;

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
    pub session: Arc<SessionPlugin>,
    pub model: Arc<ModelGateway>,
    pub policy: Arc<DefaultPolicyPlugin>,
    pub sandbox: Arc<FsSandboxPlugin>,
    pub approver: Arc<HumanApprover>,
    pub context: Arc<DefaultContextPlugin>,
    pub tools: Arc<ToolRegistry>,
    pub approval_mode: Arc<ApprovalMode>,
    pub plugins: Option<Arc<PluginManager>>,
    pub memory: Option<Arc<MemoryPlugin>>,
    pub image: Option<Arc<ImagePlugin>>,
    pub web: Option<Arc<WebPlugin>>,
    pub decision: Option<Arc<DecisionPlugin>>,
    pub auxiliary: Option<Arc<AuxiliaryPlugin>>,
}

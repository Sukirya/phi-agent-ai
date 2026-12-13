mod dream;
mod maintenance;
mod roles;

use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use tokio_util::sync::CancellationToken;

use crate::json_store::JsonStore;
use phi_contracts::auxiliary::{
    AUX_MEMORY_MAINTENANCE, AUX_ROLES, AUX_SESSION_TITLE, AUX_SUMMARIZER, AuxiliaryPort,
    AuxiliaryRoleInput, AuxiliaryRoleView, DreamReport, DreamStatusView, MaintenanceReport,
};
use phi_contracts::memory::MemoryPort;
use phi_contracts::ports::{ModelPort, SessionPort};
use phi_kernel::event_bus::EventBus;
use phi_kernel::ports::{ClockPort, IdPort, LogPort};

use dream::DreamState;
use maintenance::MaintenanceState;
use roles::AuxiliaryConfig;

pub struct AuxiliaryDeps {
    pub model: Arc<dyn ModelPort>,
    pub session: Arc<dyn SessionPort>,
    pub memory: Option<Arc<dyn MemoryPort>>,
}

pub struct AuxiliaryPlugin {
    deps: AuxiliaryDeps,
    config: JsonStore<AuxiliaryConfig>,
    maintenance: JsonStore<MaintenanceState>,
    memory_root: PathBuf,
    dream_state: JsonStore<DreamState>,
    bus: Arc<EventBus>,
    ids: Arc<dyn IdPort>,
    clock: Arc<dyn ClockPort>,
    log: Arc<dyn LogPort>,
}

impl AuxiliaryPlugin {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        deps: AuxiliaryDeps,
        config_path: std::path::PathBuf,
        maintenance_path: std::path::PathBuf,
        memory_root: std::path::PathBuf,
        bus: Arc<EventBus>,
        ids: Arc<dyn IdPort>,
        clock: Arc<dyn ClockPort>,
        log: Arc<dyn LogPort>,
    ) -> Self {
        let dream_state = JsonStore::load(memory_root.join("dream.json"));
        Self {
            deps,
            config: JsonStore::load(config_path),
            maintenance: JsonStore::load(maintenance_path),
            memory_root,
            dream_state,
            bus,
            ids,
            clock,
            log,
        }
    }
}

#[async_trait]
impl AuxiliaryPort for AuxiliaryPlugin {
    fn roles(&self) -> Vec<AuxiliaryRoleView> {
        AUX_ROLES.iter().map(|role| self.role_view(role)).collect()
    }

    fn set_role(&self, role: &str, input: AuxiliaryRoleInput) -> Result<AuxiliaryRoleView, String> {
        self.configure_role(role, input)
    }

    fn clear_role(&self, role: &str) -> Result<bool, String> {
        self.remove_role(role)
    }

    fn title_ready(&self) -> bool {
        self.role_ready(AUX_SESSION_TITLE)
    }

    fn maintenance_ready(&self) -> bool {
        self.role_ready(AUX_MEMORY_MAINTENANCE)
    }

    fn summarizer_ready(&self) -> bool {
        self.role_ready(AUX_SUMMARIZER)
    }

    async fn suggest_title(
        &self,
        session_id: &str,
        cancel: CancellationToken,
    ) -> Result<Option<String>, String> {
        self.suggest_session_title(session_id, cancel).await
    }

    async fn summarize(
        &self,
        text: &str,
        max_chars: usize,
        cancel: CancellationToken,
    ) -> Result<Option<String>, String> {
        self.summarize_text(text, max_chars, cancel).await
    }

    fn maintenance_due(&self, project_id: Option<&str>) -> bool {
        self.is_maintenance_due(project_id)
    }

    async fn maintain_memory(
        &self,
        project_id: Option<String>,
        dry_run: bool,
        trigger: &str,
        cancel: CancellationToken,
    ) -> Result<MaintenanceReport, String> {
        self.run_maintenance(project_id, dry_run, trigger, cancel).await
    }

    fn dream_ready(&self) -> bool {
        self.is_dream_ready()
    }

    fn dream_status(&self) -> DreamStatusView {
        self.dream_status_view()
    }

    fn dream_due(&self) -> bool {
        self.is_dream_due()
    }

    async fn dream_memory(
        &self,
        project_id: Option<String>,
        instructions: Option<String>,
        apply: bool,
        trigger: &str,
        max_transcripts: usize,
        cancel: CancellationToken,
    ) -> Result<DreamReport, String> {
        self.run_dream(
            project_id,
            instructions,
            apply,
            trigger,
            max_transcripts,
            cancel,
        )
        .await
    }
}

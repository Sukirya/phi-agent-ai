use std::path::{Path, PathBuf};
use std::sync::Arc;

use phi_domain::contracts::provider::Gateway;
use phi_domain::view::SessionSummary;
use phi_i18n as i18n;
use phi_kernel::event_bus::EventBus;
use phi_plugins::adapters::config::ConfigStore;
use phi_plugins::adapters::lock::DataDirLock;
use phi_plugins::auxiliary::AuxiliaryPlugin;
use phi_plugins::auxiliary::decision::DecisionPlugin;
use phi_plugins::auxiliary::image::ImagePlugin;
use phi_plugins::extensions::PluginManager;
use phi_plugins::gateway::model_gateway::ModelGateway;
use phi_plugins::gateway::provider_store::ProviderStore;
use phi_plugins::runtime::approver::HumanApprover;
use phi_plugins::runtime::deps::ApprovalMode;
use phi_plugins::runtime::loop_plugin::LoopPlugin;
use phi_plugins::session::SessionPlugin;
use phi_plugins::tools::sandbox::FsSandboxPlugin;

use crate::compose::ControlWatcher;
use crate::types::{Bootstrap, RunMode, UiPreferences};

pub struct Node {
    pub(crate) node_id: String,
    pub(crate) bus: Arc<EventBus>,
    pub(crate) mode: RunMode,
    pub(crate) mode_reason: String,
    pub(crate) config: Arc<ConfigStore>,
    pub(crate) providers: Arc<ProviderStore>,
    pub(crate) image_providers: Arc<ProviderStore>,
    pub(crate) decision_providers: Arc<ProviderStore>,
    pub(crate) model_gateway: Arc<ModelGateway>,
    pub(crate) plugins: Arc<PluginManager>,
    pub(crate) session: Arc<SessionPlugin>,
    pub(crate) runtime: Arc<LoopPlugin>,
    pub(crate) approver: Arc<HumanApprover>,
    pub(crate) sandbox: Arc<FsSandboxPlugin>,
    pub(crate) approval_mode: Arc<ApprovalMode>,
    pub(crate) memory: Option<Arc<phi_plugins::memory::MemoryPlugin>>,
    pub(crate) image: Option<Arc<ImagePlugin>>,
    pub(crate) decision: Option<Arc<DecisionPlugin>>,
    pub(crate) auxiliary: Option<Arc<AuxiliaryPlugin>>,
    pub(crate) data_dir: PathBuf,
    pub(crate) workspace: PathBuf,
    pub(crate) explicit_workspace: Option<PathBuf>,
    pub(crate) writable: bool,
    pub(crate) _control_watcher: Option<ControlWatcher>,
    pub(crate) _data_lock: Option<DataDirLock>,
}

impl Node {
    pub fn node_id(&self) -> &str {
        &self.node_id
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn writable(&self) -> bool {
        self.writable
    }

    pub fn bus(&self) -> &Arc<EventBus> {
        &self.bus
    }

    pub(crate) fn require_writable(&self) -> Result<(), String> {
        if self.writable {
            Ok(())
        } else {
            Err(i18n::t("The node is read-only"))
        }
    }

    pub(crate) fn current_workspace(&self) -> Result<PathBuf, String> {
        if let Some(explicit) = &self.explicit_workspace {
            return Ok(explicit.clone());
        }
        let workspace = self
            .config
            .snapshot()
            .workspace
            .ok_or_else(|| i18n::t("Set a workspace first"))?;
        let path = PathBuf::from(workspace);
        if !path.is_dir() {
            return Err(i18n::t("Workspace does not exist; set it again"));
        }
        Ok(path)
    }

    pub fn mode(&self) -> RunMode {
        self.mode
    }

    pub fn mode_reason(&self) -> String {
        self.mode_reason.clone()
    }

    pub fn bootstrap(&self) -> Result<Bootstrap, String> {
        let mut sessions = self.list_sessions();
        if sessions.is_empty() && self.writable {
            self.create_session(Some(&i18n::t("New session")))?;
            sessions = self.list_sessions();
        }
        Ok(self.bootstrap_from(sessions))
    }

    pub fn snapshot(&self) -> Bootstrap {
        self.bootstrap_from(self.list_sessions())
    }

    fn bootstrap_from(&self, sessions: Vec<SessionSummary>) -> Bootstrap {
        Bootstrap {
            node_id: self.node_id.clone(),
            mode: self.mode.as_str().to_string(),
            mode_reason: self.mode_reason.clone(),
            model: self.model_status(),
            workspace: self.config.snapshot().workspace,
            last_session_id: sessions.first().map(|session| session.id.clone()),
            sessions,
            providers: self.provider_views(Gateway::Main),
            active_provider_id: self.active_provider_id(Gateway::Main),
            language: i18n::current().code().to_string(),
            plugins: self.plugins.summaries(),
            connectors: self.plugins.connector_views(),
            plugin_ui: self.plugins.ui_contributions(),
            skills: self.plugins.skill_summaries(),
            preferences: self.preferences(),
            data_dir: self.data_dir.to_string_lossy().to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            platform: std::env::consts::OS.to_string(),
        }
    }

    pub fn set_language(&self, code: &str) -> Result<String, String> {
        self.require_writable()?;
        let lang = i18n::Lang::parse(code).ok_or_else(|| {
            i18n::t_args(
                "Unknown language {lang}; expected en or zh-CN",
                &[("lang", code.to_string())],
            )
        })?;
        i18n::set_lang(lang);
        let code = lang.code().to_string();
        self.config
            .update(|config| config.language = Some(code.clone()))?;
        Ok(code)
    }

    pub fn preferences(&self) -> UiPreferences {
        let config = self.config.snapshot();
        UiPreferences {
            theme: match config.theme.as_deref() {
                Some("light") => "light",
                Some("dark") => "dark",
                _ => "system",
            }
            .to_string(),
            send_key: match config.send_key.as_deref() {
                Some("mod_enter") => "mod_enter",
                _ => "enter",
            }
            .to_string(),
            approval_mode: match config.approval_mode.as_deref() {
                Some("full_access") => "full_access",
                _ => "standard",
            }
            .to_string(),
            android_background_enabled: config.android_background_enabled,
        }
    }

    pub fn set_android_background_enabled(&self, enabled: bool) -> Result<UiPreferences, String> {
        self.require_writable()?;
        self.config
            .update(|config| config.android_background_enabled = enabled)?;
        Ok(self.preferences())
    }

    pub fn set_theme(&self, theme: &str) -> Result<UiPreferences, String> {
        self.require_writable()?;
        let theme = match theme.trim() {
            "system" => "system",
            "light" => "light",
            "dark" => "dark",
            other => {
                return Err(i18n::t_args(
                    "Unknown theme {theme}; expected system, light or dark",
                    &[("theme", other.to_string())],
                ));
            }
        };
        self.config
            .update(|config| config.theme = Some(theme.to_string()))?;
        Ok(self.preferences())
    }

    pub fn set_send_key(&self, send_key: &str) -> Result<UiPreferences, String> {
        self.require_writable()?;
        let send_key = match send_key.trim() {
            "enter" => "enter",
            "mod_enter" => "mod_enter",
            other => {
                return Err(i18n::t_args(
                    "Unknown send key {key}; expected enter or mod_enter",
                    &[("key", other.to_string())],
                ));
            }
        };
        self.config
            .update(|config| config.send_key = Some(send_key.to_string()))?;
        Ok(self.preferences())
    }

    pub fn set_approval_mode(&self, mode: &str) -> Result<UiPreferences, String> {
        self.require_writable()?;
        let mode = match mode.trim() {
            "standard" => "standard",
            "full_access" => "full_access",
            other => {
                return Err(i18n::t_args(
                    "Unknown approval mode {mode}; expected standard or full_access",
                    &[("mode", other.to_string())],
                ));
            }
        };
        self.config
            .update(|config| config.approval_mode = Some(mode.to_string()))?;
        self.approval_mode.set_full_access(mode == "full_access");
        Ok(self.preferences())
    }

    pub fn set_workspace(&self, path: &str) -> Result<String, String> {
        self.require_writable()?;
        let canonical = PathBuf::from(path.trim()).canonicalize().map_err(|error| {
            i18n::t_args(
                "Path is not available: {error}",
                &[("error", error.to_string())],
            )
        })?;
        if !canonical.is_dir() {
            return Err(i18n::t("Workspace must be a directory"));
        }
        let display = canonical.to_string_lossy().to_string();
        self.config
            .update(|config| config.workspace = Some(display.clone()))?;
        Ok(display)
    }
}

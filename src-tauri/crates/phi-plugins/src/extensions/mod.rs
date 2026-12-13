pub mod assets;
mod connectors;
mod ports;
mod sidecar;
mod skills;
mod validation;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock, Weak};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Mutex as AsyncMutex;

use crate::tools::api::{
    ProgressSink, SideEffect, ToolCapability, ToolContext, ToolDefinition, ToolOutput, ToolProgress,
};
use phi_domain::contracts::plugin::{
    ConnectorCompleteInput, ConnectorConnectView, ConnectorManifest, ConnectorView,
    MAX_PROMPT_CHARS, MessageRendererManifest, PluginDetailView, PluginManifest, PluginSummaryView,
    PluginToolManifest, PluginToolView, PluginUiView, RendererKind,
};
use phi_domain::contracts::util::truncate_chars;
use phi_domain::events::DomainEvent;
use phi_domain::message::ContentBlock;
use phi_i18n as i18n;
use phi_kernel::event_bus::EventBus;
use phi_kernel::fs_atomic::write_atomic;
use phi_kernel::ports::{ClockPort, IdPort, LogPort};

use connectors::ConnectorStore;
use sidecar::{NotificationSink, Sidecar};
use validation::{
    parse_capability, safe_dir_name, side_effect_name, tool_id_of, validate_config_value,
    validate_manifest,
};

const CONTEXT_HOOK_TIMEOUT: Duration = Duration::from_secs(3);
const HOOK_TIMEOUT: Duration = Duration::from_secs(3);
const TOOL_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_TOOL_TIMEOUT: Duration = Duration::from_secs(600);
const MAX_TOTAL_PROMPT_CHARS: usize = 64_000;
const MAX_ERRORS: usize = 20;
const MAX_SKILL_INDEX_CHARS: usize = 6_000;

#[derive(Clone, Debug)]
pub enum PluginSource {
    Builtin(usize),
    User(PathBuf),
}

impl PluginSource {
    pub fn package_dir(&self) -> Option<&Path> {
        match self {
            PluginSource::Builtin(_) => None,
            PluginSource::User(path) => Some(path),
        }
    }

    pub fn is_builtin(&self) -> bool {
        matches!(self, PluginSource::Builtin(_))
    }
}

pub struct PluginEntry {
    pub manifest: PluginManifest,
    pub source: PluginSource,
    pub enabled: AtomicBool,
    pub trusted: AtomicBool,
    pub config: RwLock<BTreeMap<String, Value>>,
    pub skills: Vec<skills::SkillMeta>,
    pub prompt: Option<String>,
    pub errors: Mutex<Vec<String>>,
    pub status: RwLock<String>,
    pub installed_at: String,
}

impl PluginEntry {
    pub fn id(&self) -> &str {
        &self.manifest.id
    }

    pub fn is_builtin(&self) -> bool {
        self.source.is_builtin()
    }

    pub fn has_code(&self) -> bool {
        self.manifest.runtime.is_some()
            || self
                .manifest
                .ui
                .message_renderers
                .iter()
                .any(|renderer| renderer.kind == RendererKind::Iframe)
            || !self.manifest.ui.panels.is_empty()
    }

    pub fn config_snapshot(&self) -> BTreeMap<String, Value> {
        self.config.read().unwrap().clone()
    }

    pub fn config_json(&self) -> Value {
        Value::Object(
            self.config
                .read()
                .unwrap()
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
        )
    }

    fn note_error(&self, log: &Arc<dyn LogPort>, message: String) {
        log.warn(&format!("[plugin {}] {message}", self.manifest.id));
        let mut errors = self.errors.lock().unwrap();
        if errors.len() >= MAX_ERRORS {
            errors.remove(0);
        }
        errors.push(message);
    }

    fn set_status(&self, status: &str) {
        *self.status.write().unwrap() = status.to_string();
    }
}

struct InvalidPlugin {
    dir_name: String,
    path: PathBuf,
    error: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PluginPreferences {
    #[serde(default)]
    enabled: BTreeMap<String, bool>,
    #[serde(default)]
    trusted: BTreeMap<String, bool>,
    #[serde(default)]
    config: BTreeMap<String, BTreeMap<String, Value>>,
}

pub struct PluginManager {
    bus: Arc<EventBus>,
    log: Arc<dyn LogPort>,
    data_dir: PathBuf,
    plugins_dir: PathBuf,
    writable: bool,
    entries: RwLock<BTreeMap<String, Arc<PluginEntry>>>,
    invalid: RwLock<BTreeMap<String, InvalidPlugin>>,
    prefs: Mutex<PluginPreferences>,
    prefs_path: PathBuf,
    sidecars: AsyncMutex<HashMap<String, Arc<Sidecar>>>,
    start_locks: AsyncMutex<HashMap<String, Arc<AsyncMutex<()>>>>,
    connectors: Arc<ConnectorStore>,
    progress: Arc<Mutex<HashMap<String, ProgressSink>>>,
    self_weak: OnceLock<Weak<PluginManager>>,
    handle: Option<tokio::runtime::Handle>,
}

impl PluginManager {
    pub fn load(
        data_dir: &Path,
        writable: bool,
        bus: Arc<EventBus>,
        _ids: Arc<dyn IdPort>,
        _clock: Arc<dyn ClockPort>,
        log: Arc<dyn LogPort>,
    ) -> Result<Arc<Self>, String> {
        let plugins_dir = data_dir.join("plugins");
        if writable {
            std::fs::create_dir_all(&plugins_dir).map_err(|error| {
                format!(
                    "Failed to create the plugin directory {}: {error}",
                    plugins_dir.display()
                )
            })?;
        }
        let prefs_path = data_dir.join("plugins.json");
        let prefs: PluginPreferences = std::fs::read_to_string(&prefs_path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let connectors = ConnectorStore::load(data_dir, log.clone())?;

        let manager = Arc::new(Self {
            bus,
            log,
            data_dir: data_dir.to_path_buf(),
            plugins_dir: plugins_dir.clone(),
            writable,
            entries: RwLock::new(BTreeMap::new()),
            invalid: RwLock::new(BTreeMap::new()),
            prefs: Mutex::new(prefs.clone()),
            prefs_path,
            sidecars: AsyncMutex::new(HashMap::new()),
            start_locks: AsyncMutex::new(HashMap::new()),
            connectors: connectors.clone(),
            progress: Arc::new(Mutex::new(HashMap::new())),
            self_weak: OnceLock::new(),
            handle: tokio::runtime::Handle::try_current().ok(),
        });
        let _ = manager.self_weak.set(Arc::downgrade(&manager));
        connectors.set_runtime(manager.clone());

        let mut entries: BTreeMap<String, Arc<PluginEntry>> = BTreeMap::new();
        let mut invalid: BTreeMap<String, InvalidPlugin> = BTreeMap::new();

        for (index, builtin) in assets::BUILTIN_PLUGINS.iter().enumerate() {
            match serde_json::from_str::<PluginManifest>(builtin.manifest)
                .map_err(|error| format!("Invalid built-in manifest: {error}"))
                .and_then(|manifest| {
                    validate_manifest(&manifest, None)?;
                    Ok(manifest)
                }) {
                Ok(manifest) => {
                    let entry = manager.build_entry(manifest, PluginSource::Builtin(index), &prefs);
                    entries.insert(entry.id().to_string(), entry);
                }
                Err(error) => {
                    manager
                        .log
                        .error(&format!("built-in plugin rejected: {error}"));
                }
            }
        }

        let mut user_dirs: Vec<PathBuf> = std::fs::read_dir(&plugins_dir)
            .map(|entries| {
                entries
                    .flatten()
                    .filter(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
                    .map(|entry| entry.path())
                    .collect()
            })
            .unwrap_or_default();
        user_dirs.sort();
        for dir in user_dirs {
            let dir_name = dir
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| "plugin".to_string());
            let manifest_path = dir.join("plugin.json");
            let parsed = std::fs::read_to_string(&manifest_path)
                .map_err(|error| format!("plugin.json is missing or unreadable: {error}"))
                .and_then(|text| {
                    serde_json::from_str::<PluginManifest>(&text)
                        .map_err(|error| format!("plugin.json is invalid: {error}"))
                })
                .and_then(|manifest| {
                    validate_manifest(&manifest, Some(&dir))?;
                    Ok(manifest)
                });
            match parsed {
                Ok(manifest) => {
                    if assets::BUILTIN_PLUGINS.iter().any(|builtin| {
                        serde_json::from_str::<PluginManifest>(builtin.manifest)
                            .map(|built| built.id == manifest.id)
                            .unwrap_or(false)
                    }) {
                        let error =
                            format!("Plugin id {} is reserved by a built-in plugin", manifest.id);
                        manager.log.error(&format!("{dir_name}: {error}"));
                        invalid.insert(
                            dir_name.clone(),
                            InvalidPlugin {
                                dir_name,
                                path: dir,
                                error,
                            },
                        );
                        continue;
                    }
                    let entry = manager.build_entry(manifest, PluginSource::User(dir), &prefs);
                    entries.insert(entry.id().to_string(), entry);
                }
                Err(error) => {
                    manager.log.error(&format!("{dir_name}: {error}"));
                    invalid.insert(
                        dir_name.clone(),
                        InvalidPlugin {
                            dir_name,
                            path: dir,
                            error,
                        },
                    );
                }
            }
        }

        let mut seen: HashSet<String> = HashSet::new();
        let ids: Vec<String> = entries.keys().cloned().collect();
        for id in ids {
            let Some(entry) = entries.get(&id).cloned() else {
                continue;
            };
            let mut kept = Vec::new();
            for meta in &entry.skills {
                if seen.insert(meta.summary.name.clone()) {
                    kept.push(meta.clone());
                } else {
                    entry.note_error(
                        &manager.log,
                        format!(
                            "Skill `{}` is also provided by another plugin; this copy is ignored",
                            meta.summary.name
                        ),
                    );
                }
            }
            if kept.len() != entry.skills.len() {
                entries.insert(id, rebuild_with_skills(&entry, kept));
            }
        }

        *manager.entries.write().unwrap() = entries;
        *manager.invalid.write().unwrap() = invalid;
        if writable {
            manager.persist()?;
        }
        Ok(manager)
    }

    fn build_entry(
        &self,
        manifest: PluginManifest,
        source: PluginSource,
        prefs: &PluginPreferences,
    ) -> Arc<PluginEntry> {
        let mut config = BTreeMap::new();
        for field in &manifest.config {
            config.insert(field.key.clone(), field.default.clone());
        }
        if let Some(saved) = prefs.config.get(&manifest.id) {
            for (key, value) in saved {
                if manifest.config.iter().any(|field| field.key == *key) {
                    config.insert(key.clone(), value.clone());
                }
            }
        }
        let mut errors = Vec::new();
        let mut prompt = None;
        if let Some(path) = &manifest.prompt {
            match assets::read_source_text(&source, path) {
                Ok(text) => prompt = Some(truncate_chars(&text, MAX_PROMPT_CHARS)),
                Err(error) => errors.push(error),
            }
        }
        let mut skill_metas = Vec::new();
        for rel in &manifest.skills {
            match skills::load_for(&source, &manifest.id, &manifest.name, rel) {
                Ok(meta) => skill_metas.push(meta),
                Err(error) => {
                    self.log.warn(&format!(
                        "[plugin {}] skill `{rel}` rejected: {error}",
                        manifest.id
                    ));
                    errors.push(format!("{rel}: {error}"));
                }
            }
        }
        let enabled = prefs
            .enabled
            .get(&manifest.id)
            .copied()
            .unwrap_or_else(|| source.is_builtin() && manifest.default_enabled);
        let trusted = prefs
            .trusted
            .get(&manifest.id)
            .copied()
            .unwrap_or_else(|| source.is_builtin());
        let builtin = source.is_builtin();
        Arc::new(PluginEntry {
            manifest,
            source,
            enabled: AtomicBool::new(enabled),
            trusted: AtomicBool::new(trusted),
            config: RwLock::new(config),
            skills: skill_metas,
            prompt,
            errors: Mutex::new(errors),
            status: RwLock::new("stopped".to_string()),
            installed_at: if builtin {
                String::new()
            } else {
                now_rfc3339()
            },
        })
    }

    pub fn handle(&self) -> Option<tokio::runtime::Handle> {
        self.handle.clone()
    }

    fn persist(&self) -> Result<(), String> {
        if !self.writable {
            return Ok(());
        }
        let prefs = self.prefs.lock().unwrap();
        let bytes = serde_json::to_vec_pretty(&*prefs)
            .map_err(|error| format!("Failed to encode plugin preferences: {error}"))?;
        write_atomic(&self.prefs_path, &bytes)
    }

    fn publish(&self, event: DomainEvent) {
        let _ = self.bus.publish("node", "plugin-manager", &event);
    }

    pub fn summaries(&self) -> Vec<PluginSummaryView> {
        let mut out: Vec<PluginSummaryView> = self
            .entries
            .read()
            .unwrap()
            .values()
            .map(|entry| self.summary(entry))
            .collect();
        for plugin in self.invalid.read().unwrap().values() {
            out.push(PluginSummaryView {
                id: plugin.dir_name.clone(),
                name: plugin.dir_name.clone(),
                version: String::new(),
                api_version: 0,
                description: String::new(),
                author: None,
                homepage: None,
                builtin: false,
                enabled: false,
                trusted: false,
                has_code: false,
                status: "invalid".to_string(),
                error: Some(plugin.error.clone()),
                capabilities: Vec::new(),
                permissions: Vec::new(),
                default_enabled: false,
            });
        }
        out.sort_by_key(|a| a.name.to_lowercase());
        out
    }

    fn summary(&self, entry: &PluginEntry) -> PluginSummaryView {
        let manifest = &entry.manifest;
        let mut capabilities = Vec::new();
        if entry.prompt.is_some() {
            capabilities.push("prompt".to_string());
        }
        if !entry.skills.is_empty() {
            capabilities.push("skills".to_string());
        }
        if !manifest.tools.is_empty() {
            capabilities.push("tools".to_string());
        }
        if !manifest.hooks.is_empty() {
            capabilities.push("hooks".to_string());
        }
        if !manifest.connectors.is_empty() {
            capabilities.push("connectors".to_string());
        }
        if has_ui(&manifest.ui) {
            capabilities.push("ui".to_string());
        }
        let errors = entry.errors.lock().unwrap();
        PluginSummaryView {
            id: manifest.id.clone(),
            name: manifest.name.clone(),
            version: manifest.version.clone(),
            api_version: manifest.api_version,
            description: manifest.description.clone(),
            author: manifest.author.clone(),
            homepage: manifest.homepage.clone(),
            builtin: entry.is_builtin(),
            enabled: entry.enabled.load(Ordering::Relaxed),
            trusted: entry.trusted.load(Ordering::Relaxed),
            has_code: entry.has_code(),
            status: entry.status.read().unwrap().clone(),
            error: errors.last().cloned(),
            capabilities,
            permissions: manifest.permissions.clone(),
            default_enabled: manifest.default_enabled,
        }
    }

    pub fn detail(&self, id: &str) -> Option<PluginDetailView> {
        if let Some(plugin) = self.invalid.read().unwrap().get(id) {
            return Some(PluginDetailView {
                summary: PluginSummaryView {
                    id: plugin.dir_name.clone(),
                    name: plugin.dir_name.clone(),
                    version: String::new(),
                    api_version: 0,
                    description: String::new(),
                    author: None,
                    homepage: None,
                    builtin: false,
                    enabled: false,
                    trusted: false,
                    has_code: false,
                    status: "invalid".to_string(),
                    error: Some(plugin.error.clone()),
                    capabilities: Vec::new(),
                    permissions: Vec::new(),
                    default_enabled: false,
                },
                prompt_chars: 0,
                skills: Vec::new(),
                tools: Vec::new(),
                hooks: Vec::new(),
                connectors: Vec::new(),
                ui: PlatformUiView::empty().into(),
                config: Vec::new(),
                config_values: BTreeMap::new(),
                errors: vec![plugin.error.clone()],
                install_dir: Some(plugin.path.to_string_lossy().to_string()),
            });
        }
        let entry = self.entries.read().unwrap().get(id).cloned()?;
        let connectors = self.connector_views_for(&entry);
        let manifest = &entry.manifest;
        Some(PluginDetailView {
            summary: self.summary(&entry),
            prompt_chars: entry
                .prompt
                .as_ref()
                .map(|text| text.chars().count())
                .unwrap_or(0),
            skills: entry
                .skills
                .iter()
                .map(|meta| meta.summary.clone())
                .collect(),
            tools: manifest
                .tools
                .iter()
                .map(|tool| PluginToolView {
                    id: tool_id_of(&manifest.id, &tool.name),
                    name: tool.name.clone(),
                    description: tool.description.clone(),
                    side_effect: side_effect_name(tool.side_effect).to_string(),
                    deferred: tool.deferred && !tool.always_load,
                    connector: tool.connector.clone(),
                })
                .collect(),
            hooks: manifest.hooks.clone(),
            connectors,
            ui: PlatformUiView {
                renderers: manifest.ui.message_renderers.clone(),
                message_actions: manifest.ui.message_actions.clone(),
                composer_actions: manifest.ui.composer_actions.clone(),
                panels: manifest.ui.panels.clone(),
                status_items: manifest.ui.status_items.clone(),
            }
            .into(),
            config: manifest.config.clone(),
            config_values: entry.config_snapshot(),
            errors: entry.errors.lock().unwrap().clone(),
            install_dir: entry
                .source
                .package_dir()
                .map(|path| path.to_string_lossy().to_string()),
        })
    }

    pub fn ui_contributions(&self) -> Vec<PluginUiContribution> {
        self.entries
            .read()
            .unwrap()
            .values()
            .filter(|entry| entry.enabled.load(Ordering::Relaxed))
            .map(|entry| {
                let trusted = entry.is_builtin() || entry.trusted.load(Ordering::Relaxed);
                let renderers: Vec<MessageRendererManifest> = entry
                    .manifest
                    .ui
                    .message_renderers
                    .iter()
                    .filter(|renderer| trusted || renderer.kind == RendererKind::Iframe)
                    .cloned()
                    .collect();
                PluginUiContribution {
                    plugin_id: entry.manifest.id.clone(),
                    plugin_name: entry.manifest.name.clone(),
                    renderers,
                    message_actions: entry.manifest.ui.message_actions.clone(),
                    composer_actions: entry.manifest.ui.composer_actions.clone(),
                    panels: entry.manifest.ui.panels.clone(),
                    status_items: entry.manifest.ui.status_items.clone(),
                }
            })
            .collect()
    }

    pub fn set_enabled(&self, id: &str, enabled: bool) -> Result<PluginSummaryView, String> {
        if !self.writable {
            return Err(i18n::t("The node is read-only"));
        }
        let Some(entry) = self.entries.read().unwrap().get(id).cloned() else {
            return Err(i18n::t_args(
                "Unknown plugin: {id}",
                &[("id", id.to_string())],
            ));
        };
        entry.enabled.store(enabled, Ordering::Relaxed);
        if !enabled {
            self.stop_in_background(id);
            entry.set_status("stopped");
        }
        {
            let mut prefs = self.prefs.lock().unwrap();
            prefs.enabled.insert(id.to_string(), enabled);
        }
        self.persist()?;
        self.publish(DomainEvent::PluginStateChanged {
            plugin_id: id.to_string(),
            enabled,
            trusted: entry.trusted.load(Ordering::Relaxed),
            reason: if enabled {
                "enabled".to_string()
            } else {
                "disabled".to_string()
            },
        });
        self.dispatch_event(
            if enabled {
                "plugin.enabled"
            } else {
                "plugin.disabled"
            },
            json!({ "pluginId": id }),
        );
        Ok(self.summary(&entry))
    }

    pub fn set_trusted(&self, id: &str, trusted: bool) -> Result<PluginSummaryView, String> {
        if !self.writable {
            return Err(i18n::t("The node is read-only"));
        }
        let Some(entry) = self.entries.read().unwrap().get(id).cloned() else {
            return Err(i18n::t_args(
                "Unknown plugin: {id}",
                &[("id", id.to_string())],
            ));
        };
        entry.trusted.store(trusted, Ordering::Relaxed);
        {
            let mut prefs = self.prefs.lock().unwrap();
            prefs.trusted.insert(id.to_string(), trusted);
        }
        self.persist()?;
        if !trusted {
            self.stop_in_background(id);
        }
        self.publish(DomainEvent::PluginStateChanged {
            plugin_id: id.to_string(),
            enabled: entry.enabled.load(Ordering::Relaxed),
            trusted,
            reason: "trust".to_string(),
        });
        Ok(self.summary(&entry))
    }

    pub fn set_config(
        &self,
        id: &str,
        values: BTreeMap<String, Value>,
    ) -> Result<PluginSummaryView, String> {
        let Some(entry) = self.entries.read().unwrap().get(id).cloned() else {
            return Err(i18n::t_args(
                "Unknown plugin: {id}",
                &[("id", id.to_string())],
            ));
        };
        let mut next = BTreeMap::new();
        for field in &entry.manifest.config {
            let value = values
                .get(&field.key)
                .cloned()
                .unwrap_or_else(|| field.default.clone());
            validate_config_value(field, &value)?;
            next.insert(field.key.clone(), value);
        }
        for key in values.keys() {
            if !entry.manifest.config.iter().any(|field| field.key == *key) {
                return Err(format!("Unknown setting `{key}` for this plugin"));
            }
        }
        *entry.config.write().unwrap() = next;
        {
            let mut prefs = self.prefs.lock().unwrap();
            prefs.config.insert(id.to_string(), entry.config_snapshot());
        }
        self.persist()?;
        self.notify_config(id);
        Ok(self.summary(&entry))
    }

    pub async fn install(&self, path: &Path) -> Result<PluginSummaryView, String> {
        if !self.writable {
            return Err(i18n::t("The node is read-only"));
        }
        let source_dir = if path.is_dir() {
            path.to_path_buf()
        } else if path.is_file() {
            path.parent()
                .map(Path::to_path_buf)
                .ok_or_else(|| "Invalid plugin path".to_string())?
        } else {
            return Err(i18n::t("The selected plugin path does not exist"));
        };
        let manifest_path = source_dir.join("plugin.json");
        let text = std::fs::read_to_string(&manifest_path).map_err(|error| {
            i18n::t_args(
                "plugin.json is unreadable: {error}",
                &[("error", error.to_string())],
            )
        })?;
        let manifest: PluginManifest = serde_json::from_str(&text).map_err(|error| {
            i18n::t_args(
                "plugin.json is invalid: {error}",
                &[("error", error.to_string())],
            )
        })?;
        validate_manifest(&manifest, Some(&source_dir))?;
        if assets::BUILTIN_PLUGINS.iter().any(|builtin| {
            serde_json::from_str::<PluginManifest>(builtin.manifest)
                .map(|built| built.id == manifest.id)
                .unwrap_or(false)
        }) {
            return Err(i18n::t_args(
                "Plugin id {id} is reserved by a built-in plugin",
                &[("id", manifest.id.clone())],
            ));
        }
        let destination = self.plugins_dir.join(safe_dir_name(&manifest.id));
        if destination.exists() {
            self.stop_sidecar(&manifest.id).await;
            assets::remove_dir(&destination)?;
        }
        assets::copy_dir(&source_dir, &destination)?;
        let installed_text = std::fs::read_to_string(destination.join("plugin.json"))
            .map_err(|error| format!("Installed plugin is unreadable: {error}"))?;
        let installed: PluginManifest = serde_json::from_str(&installed_text)
            .map_err(|error| format!("Installed plugin is invalid: {error}"))?;
        validate_manifest(&installed, Some(&destination))?;

        let prefs = {
            let mut prefs = self.prefs.lock().unwrap();
            prefs.enabled.insert(installed.id.clone(), true);
            prefs.trusted.insert(installed.id.clone(), false);
            prefs.config.remove(&installed.id);
            prefs.clone()
        };
        self.persist()?;
        let entry = self.build_entry(installed.clone(), PluginSource::User(destination), &prefs);
        let summary = self.summary(&entry);
        self.entries
            .write()
            .unwrap()
            .insert(installed.id.clone(), entry);
        self.invalid
            .write()
            .unwrap()
            .remove(&safe_dir_name(&installed.id));
        self.publish(DomainEvent::PluginStateChanged {
            plugin_id: installed.id.clone(),
            enabled: true,
            trusted: false,
            reason: "installed".to_string(),
        });
        self.dispatch_event("plugin.installed", json!({ "pluginId": installed.id }));
        Ok(summary)
    }

    pub async fn uninstall(&self, id: &str) -> Result<bool, String> {
        if !self.writable {
            return Err(i18n::t("The node is read-only"));
        }
        let entry = self.entries.read().unwrap().get(id).cloned();
        let invalid_path = self
            .invalid
            .read()
            .unwrap()
            .get(id)
            .map(|plugin| plugin.path.clone());
        let Some(source_dir) = entry
            .as_ref()
            .and_then(|entry| entry.source.package_dir().map(Path::to_path_buf))
            .or(invalid_path)
        else {
            return Err(i18n::t("Built-in plugins cannot be removed"));
        };
        self.stop_sidecar(id).await;
        self.entries.write().unwrap().remove(id);
        self.invalid.write().unwrap().remove(id);
        {
            let mut prefs = self.prefs.lock().unwrap();
            prefs.enabled.remove(id);
            prefs.trusted.remove(id);
            prefs.config.remove(id);
        }
        self.persist()?;
        assets::remove_dir(&source_dir)?;
        self.publish(DomainEvent::PluginStateChanged {
            plugin_id: id.to_string(),
            enabled: false,
            trusted: false,
            reason: "uninstalled".to_string(),
        });
        self.dispatch_event("plugin.uninstalled", json!({ "pluginId": id }));
        Ok(true)
    }

    pub fn asset_text(&self, id: &str, path: &str) -> Result<String, String> {
        let entry = self
            .entries
            .read()
            .unwrap()
            .get(id)
            .cloned()
            .ok_or_else(|| i18n::t_args("Unknown plugin: {id}", &[("id", id.to_string())]))?;
        assets::read_text(&entry, path)
    }

    fn stop_in_background(&self, id: &str) {
        let Some(handle) = self.handle.clone() else {
            self.log.warn(&format!(
                "plugin {id}: no runtime available to stop its sidecar immediately"
            ));
            return;
        };
        let Some(manager) = self.self_weak.get().and_then(Weak::upgrade) else {
            return;
        };
        let id = id.to_string();
        handle.spawn(async move {
            manager.stop_sidecar(&id).await;
        });
    }

    pub async fn shutdown_all(&self) {
        let ids: Vec<String> = self.sidecars.lock().await.keys().cloned().collect();
        for id in ids {
            self.stop_sidecar(&id).await;
        }
    }

    async fn stop_sidecar(&self, id: &str) {
        if let Some(sidecar) = self.sidecars.lock().await.remove(id) {
            sidecar.shutdown().await;
        }
    }

    async fn sidecar_for(&self, entry: &Arc<PluginEntry>) -> Result<Arc<Sidecar>, String> {
        let id = entry.id().to_string();
        if let Some(sidecar) = self.sidecars.lock().await.get(&id).cloned() {
            if sidecar.alive() {
                return Ok(sidecar);
            }
            self.sidecars.lock().await.remove(&id);
        }
        let lock = {
            let mut locks = self.start_locks.lock().await;
            locks
                .entry(id.clone())
                .or_insert_with(|| Arc::new(AsyncMutex::new(())))
                .clone()
        };
        let _guard = lock.lock().await;
        if let Some(sidecar) = self.sidecars.lock().await.get(&id).cloned()
            && sidecar.alive()
        {
            return Ok(sidecar);
        }
        let runtime = entry
            .manifest
            .runtime
            .as_ref()
            .ok_or_else(|| i18n::t("This plugin does not provide an executable runtime"))?;
        let plugin_id = entry.id().to_string();
        let log = self.log.clone();
        let progress = self.progress.clone();
        let notifications: NotificationSink = Arc::new(move |method: &str, params: Value| {
            if method == "tool.progress" {
                let call_id = params
                    .get("callId")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let sink = progress.lock().unwrap().get(&call_id).cloned();
                if let Some(sink) = sink {
                    sink(ToolProgress {
                        message: params
                            .get("message")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                        fraction: params.get("fraction").and_then(Value::as_f64),
                        data: params.get("data").cloned(),
                    });
                }
            } else if method == "log" {
                log.info(&format!(
                    "[plugin {plugin_id}] {}",
                    params.get("message").and_then(Value::as_str).unwrap_or("")
                ));
            }
        });
        let sidecar = Sidecar::start(
            &entry.manifest,
            runtime,
            entry.source.package_dir(),
            &self.data_dir,
            entry.config_json(),
            self.log.clone(),
            notifications,
        )
        .await
        .inspect_err(|error| {
            entry.note_error(&self.log, error.clone());
            entry.set_status("error");
        })?;
        entry.set_status("running");
        self.sidecars.lock().await.insert(id, sidecar.clone());
        Ok(sidecar)
    }

    async fn call_plugin(
        &self,
        plugin_id: &str,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        let entry = self
            .entries
            .read()
            .unwrap()
            .get(plugin_id)
            .cloned()
            .ok_or_else(|| {
                i18n::t_args("Unknown plugin: {id}", &[("id", plugin_id.to_string())])
            })?;
        if !entry.enabled.load(Ordering::Relaxed) {
            return Err(i18n::t("The plugin is disabled"));
        }
        let sidecar = self.sidecar_for(&entry).await?;
        let mut params = params;
        if let Some(object) = params.as_object_mut() {
            object.insert("config".to_string(), entry.config_json());
        }
        sidecar
            .request(method, params, timeout)
            .await
            .inspect_err(|error| {
                if error.contains("timed out") || error.contains("not running") {
                    entry.set_status("error");
                }
            })
    }

    fn notify_config(&self, id: &str) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let Some(manager) = self.self_weak.get().and_then(Weak::upgrade) else {
            return;
        };
        let id = id.to_string();
        handle.spawn(async move {
            let entry = manager.entries.read().unwrap().get(&id).cloned();
            let Some(entry) = entry else { return };
            let sidecar = manager.sidecars.lock().await.get(&id).cloned();
            if let Some(sidecar) = sidecar {
                sidecar
                    .notify("config.changed", json!({ "config": entry.config_json() }))
                    .await;
            }
        });
    }

    fn tool_entries(&self) -> Vec<Arc<PluginEntry>> {
        self.entries
            .read()
            .unwrap()
            .values()
            .filter(|entry| entry.enabled.load(Ordering::Relaxed))
            .cloned()
            .collect()
    }

    fn has_model_skills(&self) -> bool {
        self.entries.read().unwrap().values().any(|entry| {
            entry.enabled.load(Ordering::Relaxed)
                && entry
                    .skills
                    .iter()
                    .any(|meta| meta.summary.invocation != skills::Invocation::User.as_str())
        })
    }

    fn tool_visible(&self, entry: &PluginEntry, tool: &PluginToolManifest) -> bool {
        match &tool.connector {
            None => true,
            Some(connector) => self.connectors.is_connected(entry.id(), connector),
        }
    }

    fn build_tool_definition(
        &self,
        entry: &PluginEntry,
        tool: &PluginToolManifest,
    ) -> ToolDefinition {
        let trusted = entry.is_builtin() || entry.trusted.load(Ordering::Relaxed);
        let mut capabilities: Vec<ToolCapability> = tool
            .capabilities
            .iter()
            .filter_map(|name| parse_capability(name))
            .collect();
        capabilities.sort_by_key(|capability| format!("{capability:?}"));
        capabilities.dedup();
        if !trusted {
            capabilities.push(ToolCapability::PluginExecution);
        } else if capabilities.is_empty() {
            capabilities.push(ToolCapability::PluginTool);
        }
        let connector_note = tool
            .connector
            .as_ref()
            .map(|connector| format!(" Requires the `{connector}` connection."))
            .unwrap_or_default();
        let description = format!(
            "{}\n\nProvided by the \"{}\" plugin.{connector_note}",
            tool.description, entry.manifest.name
        );
        ToolDefinition {
            id: tool_id_of(entry.id(), &tool.name),
            name: tool_id_of(entry.id(), &tool.name),
            description,
            input_schema: if tool.input_schema.is_object() {
                tool.input_schema.clone()
            } else {
                json!({ "type": "object", "properties": {} })
            },
            side_effect: match tool.side_effect {
                phi_domain::contracts::plugin::PluginSideEffect::None => SideEffect::None,
                phi_domain::contracts::plugin::PluginSideEffect::Reversible => {
                    SideEffect::Reversible
                }
                phi_domain::contracts::plugin::PluginSideEffect::Irreversible => {
                    SideEffect::Irreversible
                }
            },
            capabilities,
            deferred: tool.deferred && !tool.always_load,
        }
    }

    fn skill_tool_definition() -> ToolDefinition {
        ToolDefinition {
            id: "Skill".to_string(),
            name: "Skill".to_string(),
            description: "Load a skill's instructions or one of its resources. Skills are installed by plugins and listed in the system prompt. Call with no name to list every available skill. Read a skill before following its workflow.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Skill name, as listed in the system prompt" },
                    "resource": { "type": "string", "description": "Optional resource path inside the skill directory" }
                },
                "required": []
            }),
            side_effect: SideEffect::None,
            capabilities: vec![ToolCapability::SkillRead],
            deferred: false,
        }
    }

    fn find_skill(&self, name: &str) -> Option<(Arc<PluginEntry>, skills::SkillMeta)> {
        let name = name.trim();
        for entry in self.tool_entries() {
            if let Some(meta) = entry
                .skills
                .iter()
                .find(|meta| meta.summary.name == name)
                .cloned()
            {
                return Some((entry, meta));
            }
        }
        None
    }

    fn invoke_skill(&self, input: &Value) -> Result<ToolOutput, String> {
        let name = input
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if name.is_empty() {
            let index = self.skill_index(true);
            let content = if index.is_empty() {
                "No skills are installed.".to_string()
            } else {
                index
            };
            return Ok(ToolOutput {
                content,
                is_error: false,
                images: Vec::new(),
            });
        }
        let (entry, meta) = self.find_skill(name).ok_or_else(|| {
            format!("Unknown skill `{name}`. Call Skill with no name to list installed skills.")
        })?;
        if meta.summary.invocation == skills::Invocation::User.as_str() {
            return Err(format!(
                "Skill `{name}` is user-invoked only; ask the user to run it from the composer."
            ));
        }
        if let Some(resource) = input.get("resource").and_then(Value::as_str) {
            let text = skills::read_resource(&entry, &meta, resource)?;
            return Ok(ToolOutput {
                content: format!("# {name}: {resource}\n\n{text}"),
                is_error: false,
                images: Vec::new(),
            });
        }
        let content = skills::read(&entry, &meta)?;
        let resources = if content.resources.is_empty() {
            "No resources.".to_string()
        } else {
            format!(
                "Resources (read one with Skill name=\"{name}\" resource=\"…\"):\n{}",
                content
                    .resources
                    .iter()
                    .map(|resource| format!("- {resource}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            )
        };
        Ok(ToolOutput {
            content: format!("# Skill: {name}\n\n{}\n\n{resources}", content.body),
            is_error: false,
            images: Vec::new(),
        })
    }

    fn tool_output(&self, value: Value, ctx: &ToolContext) -> Result<ToolOutput, String> {
        let content = value
            .get("content")
            .and_then(Value::as_str)
            .ok_or_else(|| "Plugin tool returned no content".to_string())?
            .to_string();
        let is_error = value
            .get("isError")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mut images = Vec::new();
        if let Some(list) = value.get("images").and_then(Value::as_array) {
            for image in list {
                let Some(mime) = image.get("mime").and_then(Value::as_str) else {
                    continue;
                };
                let Some(data) = image.get("data").and_then(Value::as_str) else {
                    continue;
                };
                use base64::Engine;
                let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data) else {
                    continue;
                };
                if let Some(port) = &ctx.image
                    && let Ok(asset) =
                        port.store_upload_bytes(bytes, "plugin-image", Some(&ctx.session_id))
                {
                    images.push(ContentBlock::image(asset.asset_id, mime));
                }
            }
        }
        Ok(ToolOutput {
            content,
            is_error,
            images,
        })
    }

    fn skill_index(&self, include_user_only: bool) -> String {
        let mut lines = Vec::new();
        let mut total = 0usize;
        let mut total_count = 0usize;
        let entries: Vec<Arc<PluginEntry>> = self.tool_entries();
        for entry in entries {
            for meta in &entry.skills {
                let model_invocable = meta.summary.invocation != skills::Invocation::User.as_str();
                if !include_user_only && !model_invocable {
                    continue;
                }
                total_count += 1;
                let description: String = meta.summary.description.chars().take(200).collect();
                let line = format!(
                    "- {}: {}{} (plugin: {})",
                    meta.summary.name,
                    if description.is_empty() {
                        "no description"
                    } else {
                        description.as_str()
                    },
                    if model_invocable {
                        ""
                    } else {
                        " [user-invoked]"
                    },
                    meta.summary.plugin_name
                );
                total += line.chars().count();
                if total > MAX_SKILL_INDEX_CHARS {
                    break;
                }
                lines.push(line);
            }
        }
        if lines.is_empty() {
            return String::new();
        }
        let mut out = String::from(
            "## Skills\nLoad a skill with the `Skill` tool before following its instructions. Only descriptions are loaded now; the body is read on demand.\n",
        );
        out.push_str(&lines.join("\n"));
        if total > MAX_SKILL_INDEX_CHARS {
            out.push_str("\n(more skills are installed; call Skill with no name to list them)");
        }
        out.push_str(&format!("\n({total_count} installed)"));
        out
    }

    fn invoked_skill_body(&self, name: &str) -> Result<Option<String>, String> {
        let Some((entry, meta)) = self.find_skill(name) else {
            return Err(format!("Unknown skill `{name}`"));
        };
        let content = skills::read(&entry, &meta)?;
        Ok(Some(format!(
            "# Skill: {}\n\n{}",
            content.name, content.body
        )))
    }

    fn connector_manifests(&self) -> Vec<(String, String, ConnectorManifest)> {
        let mut out = Vec::new();
        for entry in self.tool_entries() {
            for connector in &entry.manifest.connectors {
                out.push((
                    entry.id().to_string(),
                    entry.manifest.name.clone(),
                    connector.clone(),
                ));
            }
        }
        out
    }

    fn connector_views_for(&self, entry: &PluginEntry) -> Vec<ConnectorView> {
        let connectors: Vec<(String, String, ConnectorManifest)> = entry
            .manifest
            .connectors
            .iter()
            .cloned()
            .map(|connector| {
                (
                    entry.id().to_string(),
                    entry.manifest.name.clone(),
                    connector,
                )
            })
            .collect();
        self.connectors.views(&connectors)
    }

    pub fn connector_views(&self) -> Vec<ConnectorView> {
        self.connectors.views(&self.connector_manifests())
    }

    fn connector(
        &self,
        plugin_id: &str,
        connector_id: &str,
    ) -> Result<(Arc<PluginEntry>, ConnectorManifest), String> {
        let entry = self
            .entries
            .read()
            .unwrap()
            .get(plugin_id)
            .cloned()
            .ok_or_else(|| {
                i18n::t_args("Unknown plugin: {id}", &[("id", plugin_id.to_string())])
            })?;
        if !entry.enabled.load(Ordering::Relaxed) {
            return Err(i18n::t("The plugin is disabled"));
        }
        if !(entry.is_builtin() || entry.trusted.load(Ordering::Relaxed)) {
            return Err(i18n::t(
                "Trust this plugin before connecting an external account",
            ));
        }
        let connector = entry
            .manifest
            .connectors
            .iter()
            .find(|connector| connector.id == connector_id)
            .cloned()
            .ok_or_else(|| {
                i18n::t_args(
                    "Unknown connector: {id}",
                    &[("id", connector_id.to_string())],
                )
            })?;
        Ok((entry, connector))
    }

    pub async fn connector_begin(
        &self,
        plugin_id: &str,
        connector_id: &str,
        label: Option<&str>,
    ) -> Result<ConnectorConnectView, String> {
        let (_entry, connector) = self.connector(plugin_id, connector_id)?;
        self.connectors.begin(plugin_id, &connector, label).await
    }

    pub async fn connector_complete(&self, input: ConnectorCompleteInput) -> Result<(), String> {
        let (entry, connector) = self.connector(&input.plugin_id, &input.connector_id)?;
        self.connectors
            .complete(entry.id(), &connector, &input)
            .await?;
        self.publish(DomainEvent::ConnectorStateChanged {
            plugin_id: input.plugin_id.clone(),
            connector_id: input.connector_id.clone(),
            connection_id: String::new(),
            status: "connected".to_string(),
        });
        Ok(())
    }

    pub fn connector_status(&self, attempt_id: &str) -> String {
        match self.connectors.status(attempt_id) {
            Some(connectors::ConnectStatus::Pending) => "pending".to_string(),
            Some(connectors::ConnectStatus::Connected) => "connected".to_string(),
            Some(connectors::ConnectStatus::Failed(error)) => format!("error:{error}"),
            None => "expired".to_string(),
        }
    }

    pub async fn connector_disconnect(
        &self,
        plugin_id: &str,
        connection_id: &str,
    ) -> Result<bool, String> {
        let removed = self.connectors.disconnect(plugin_id, connection_id).await?;
        if removed {
            self.publish(DomainEvent::ConnectorStateChanged {
                plugin_id: plugin_id.to_string(),
                connector_id: String::new(),
                connection_id: connection_id.to_string(),
                status: "disconnected".to_string(),
            });
        }
        Ok(removed)
    }

    pub async fn connector_test(
        &self,
        plugin_id: &str,
        connector_id: &str,
        connection_id: &str,
    ) -> Result<Option<String>, String> {
        let (_entry, connector) = self.connector(plugin_id, connector_id)?;
        self.connectors
            .test(plugin_id, &connector, connection_id)
            .await
    }

    fn hook_subscribers(&self, event: &str) -> Vec<Arc<PluginEntry>> {
        self.entries
            .read()
            .unwrap()
            .values()
            .filter(|entry| entry.enabled.load(Ordering::Relaxed))
            .filter(|entry| entry.is_builtin() || entry.trusted.load(Ordering::Relaxed))
            .filter(|entry| entry.manifest.hooks.iter().any(|hook| hook == event))
            .cloned()
            .collect()
    }

    fn dispatch_event(&self, event: &str, payload: Value) {
        let subscribers = self.hook_subscribers(event);
        if subscribers.is_empty() {
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let Some(manager) = self.self_weak.get().and_then(Weak::upgrade) else {
            return;
        };
        let event = event.to_string();
        handle.spawn(async move {
            for entry in subscribers {
                let params = json!({
                    "event": event,
                    "payload": payload.clone(),
                    "config": entry.config_json(),
                });
                if let Err(error) = manager
                    .call_plugin(entry.id(), "hook", params, HOOK_TIMEOUT)
                    .await
                {
                    entry.note_error(&manager.log, format!("{event} hook failed: {error}"));
                }
            }
        });
    }

    async fn run_hook_chain(
        &self,
        event: &str,
        payload: Value,
        timeout: Duration,
    ) -> Vec<(Arc<PluginEntry>, Value)> {
        let mut out = Vec::new();
        for entry in self.hook_subscribers(event) {
            let params = json!({
                "event": event,
                "payload": payload.clone(),
                "config": entry.config_json(),
            });
            match self.call_plugin(entry.id(), "hook", params, timeout).await {
                Ok(value) => out.push((entry, value)),
                Err(error) => entry.note_error(&self.log, format!("{event} hook failed: {error}")),
            }
        }
        out
    }
}

fn has_ui(ui: &phi_domain::contracts::plugin::PluginUiManifest) -> bool {
    !ui.message_renderers.is_empty()
        || !ui.message_actions.is_empty()
        || !ui.composer_actions.is_empty()
        || !ui.panels.is_empty()
        || !ui.status_items.is_empty()
}

struct PlatformUiView {
    renderers: Vec<MessageRendererManifest>,
    message_actions: Vec<phi_domain::contracts::plugin::MessageActionManifest>,
    composer_actions: Vec<phi_domain::contracts::plugin::ComposerActionManifest>,
    panels: Vec<phi_domain::contracts::plugin::PanelManifest>,
    status_items: Vec<phi_domain::contracts::plugin::StatusItemManifest>,
}

impl PlatformUiView {
    fn empty() -> Self {
        Self {
            renderers: Vec::new(),
            message_actions: Vec::new(),
            composer_actions: Vec::new(),
            panels: Vec::new(),
            status_items: Vec::new(),
        }
    }
}

impl From<PlatformUiView> for PluginUiView {
    fn from(value: PlatformUiView) -> Self {
        Self {
            renderers: value.renderers,
            message_actions: value.message_actions,
            composer_actions: value.composer_actions,
            panels: value.panels,
            status_items: value.status_items,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct PluginUiContribution {
    pub plugin_id: String,
    pub plugin_name: String,
    pub renderers: Vec<MessageRendererManifest>,
    pub message_actions: Vec<phi_domain::contracts::plugin::MessageActionManifest>,
    pub composer_actions: Vec<phi_domain::contracts::plugin::ComposerActionManifest>,
    pub panels: Vec<phi_domain::contracts::plugin::PanelManifest>,
    pub status_items: Vec<phi_domain::contracts::plugin::StatusItemManifest>,
}

fn rebuild_with_skills(
    entry: &Arc<PluginEntry>,
    skills: Vec<skills::SkillMeta>,
) -> Arc<PluginEntry> {
    Arc::new(PluginEntry {
        manifest: entry.manifest.clone(),
        source: entry.source.clone(),
        enabled: AtomicBool::new(entry.enabled.load(Ordering::Relaxed)),
        trusted: AtomicBool::new(entry.trusted.load(Ordering::Relaxed)),
        config: RwLock::new(entry.config_snapshot()),
        skills,
        prompt: entry.prompt.clone(),
        errors: Mutex::new(entry.errors.lock().unwrap().clone()),
        status: RwLock::new(entry.status.read().unwrap().clone()),
        installed_at: entry.installed_at.clone(),
    })
}

fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339()
}

pub use connectors::ConnectStatus;
pub use skills::SkillMeta;

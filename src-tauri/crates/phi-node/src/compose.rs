use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use phi_adapters::config::ConfigStore;
use phi_adapters::control;
use phi_adapters::fs_blob::FsBlobStore;
use phi_adapters::fs_journal::JsonlJournal;
use phi_adapters::lock::DataDirLock;
use phi_adapters::memory_sqlite::SqliteMemoryStore;
use phi_adapters::system::{StderrLog, SystemClock, UuidIds};
use phi_auxiliary::auxiliary::{AuxiliaryDeps, AuxiliaryPlugin};
use phi_auxiliary::decision::DecisionPlugin;
use phi_auxiliary::image::ImagePlugin;
use phi_contracts::auxiliary::{AuxiliaryPort, DecisionPort, ImagePort};
use phi_contracts::capabilities::{ApprovalMode, RuntimeDeps, ToolRegistry};
use phi_contracts::memory::{MemoryPort, MemoryStore};
use phi_contracts::ports::{ApproverPort, RuntimePort};
use phi_contracts::stream::StreamHub;
use phi_extensions::PluginManager;
use phi_gateway::model_gateway::ModelGateway;
use phi_gateway::provider_store::ProviderStore;
use phi_i18n as i18n;
use phi_kernel::event_bus::EventBus;
use phi_kernel::ports::LogPort;
use phi_memory::MemoryPlugin;
use phi_runtime::approver::HumanApprover;
use phi_runtime::context::DefaultContextPlugin;
use phi_runtime::loop_plugin::LoopPlugin;
use phi_runtime::policy::DefaultPolicyPlugin;
use phi_runtime::subagent::SubagentToolsPlugin;
use phi_session::SessionPlugin;
use phi_tools::BuiltinToolsPlugin;
use phi_tools::sandbox::FsSandboxPlugin;

use crate::node::Node;
use crate::types::{NodeConfig, RunMode};

pub(crate) struct ControlWatcher {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Drop for ControlWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

pub fn compose(config: NodeConfig) -> Result<Arc<Node>, String> {
    let data_lock = if config.writable {
        Some(DataDirLock::acquire(&config.data_dir)?)
    } else {
        None
    };

    let journal = Arc::new(JsonlJournal::new(
        config.data_dir.join("journal").join("events.jsonl"),
    ));
    let blob = Arc::new(FsBlobStore::new(config.data_dir.join("blobs")));
    let clock = Arc::new(SystemClock::new());
    let ids = Arc::new(UuidIds);
    let log = Arc::new(StderrLog);
    let app_config = Arc::new(ConfigStore::load(
        config.data_dir.join("config.json"),
        log.clone(),
    ));

    let configured_language = app_config.snapshot().language;
    let language = i18n::resolve(config.language.as_deref(), configured_language.as_deref());
    i18n::set_lang(language);
    if config.writable
        && configured_language.is_none()
        && config.language.is_none()
        && std::env::var("PHI_LANG").is_err()
    {
        let code = language.code().to_string();
        app_config.update(|config| config.language = Some(code))?;
    }

    let node_id = if config.writable {
        app_config.update(|config| {
            if config.node_id.is_none() {
                config.node_id = Some(format!("node_{}", uuid::Uuid::new_v4().simple()));
            }
            config.node_id.clone().unwrap_or_default()
        })?
    } else {
        app_config
            .snapshot()
            .node_id
            .unwrap_or_else(|| "node_readonly".to_string())
    };

    let workspace = resolve_workspace(&config, &app_config, &log)?;
    log.info(&format!("workspace: {}", workspace.display()));

    let providers = Arc::new(ProviderStore::load(
        config.data_dir.join("providers.json"),
        log.clone(),
    ));
    if config.writable {
        if let Err(error) = providers.seed_from_env() {
            log.warn(&i18n::t_args(
                "Failed to import provider environment variables: {error}",
                &[("error", error)],
            ));
        }
    }
    let image_providers = Arc::new(ProviderStore::load(
        config.data_dir.join("image-providers.json"),
        log.clone(),
    ));
    let decision_providers = Arc::new(ProviderStore::load(
        config.data_dir.join("decision-providers.json"),
        log.clone(),
    ));

    let bus = Arc::new(EventBus::new(
        journal.clone(),
        clock.clone(),
        ids.clone(),
        log.clone(),
    ));
    if !config.writable {
        bus.set_read_only();
    }
    let records = bus.restore()?;

    let session = Arc::new(SessionPlugin::new(
        bus.clone(),
        ids.clone(),
        blob.clone(),
        node_id.clone(),
    ));
    session.load(&records);

    bus.subscribe(session.clone());
    for sink in config.event_sinks {
        bus.subscribe(sink);
    }

    let streams = Arc::new(StreamHub::new(config.stream_sink));
    let sandbox = Arc::new(FsSandboxPlugin);
    let model_gateway = Arc::new(ModelGateway::new(providers.clone(), streams));
    let policy = Arc::new(DefaultPolicyPlugin::new(sandbox.clone()));
    let approver = Arc::new(HumanApprover::new(bus.clone(), ids.clone(), clock.clone()));
    let tools = Arc::new(BuiltinToolsPlugin::new(
        sandbox.clone(),
        config.data_dir.join("backups"),
    ));
    let context = Arc::new(DefaultContextPlugin::new(sandbox.clone()));

    let memory_path = memory_database_path(&config.data_dir);
    let memory_store: Option<Arc<dyn MemoryStore>> = if config.writable || memory_path.exists() {
        match SqliteMemoryStore::open(&memory_path, config.writable) {
            Ok(store) => Some(Arc::new(store)),
            Err(error) => {
                log.warn(&format!("memory is unavailable: {error}"));
                None
            }
        }
    } else {
        None
    };
    let memory = memory_store.map(|store| {
        Arc::new(MemoryPlugin::new(
            store,
            clock.clone(),
            ids.clone(),
            bus.clone(),
            log.clone(),
            node_id.clone(),
        ))
    });

    let plugins = PluginManager::load(
        &config.data_dir,
        config.writable,
        bus.clone(),
        ids.clone(),
        clock.clone(),
        log.clone(),
    )?;
    bus.subscribe(plugins.clone());

    let approval_mode = Arc::new(ApprovalMode::new(
        app_config.snapshot().approval_mode.as_deref() == Some("full_access"),
    ));

    let image = Arc::new(ImagePlugin::new(
        config.data_dir.join("image.json"),
        image_providers.clone(),
        config.data_dir.join("assets"),
        bus.clone(),
        clock.clone(),
        log.clone(),
    ));

    let decision = Arc::new(DecisionPlugin::new(
        config.data_dir.join("decision.json"),
        decision_providers.clone(),
        bus.clone(),
        ids.clone(),
        log.clone(),
    ));

    let auxiliary = Arc::new(AuxiliaryPlugin::new(
        AuxiliaryDeps {
            model: model_gateway.clone(),
            session: session.clone(),
            memory: memory
                .as_ref()
                .map(|memory| memory.clone() as Arc<dyn MemoryPort>),
        },
        config.data_dir.join("auxiliary.json"),
        config.data_dir.join("memory").join("maintenance.json"),
        config.data_dir.join("memory"),
        bus.clone(),
        ids.clone(),
        clock.clone(),
        log.clone(),
    ));

    let tools_registry = Arc::new(ToolRegistry::new());
    let deps = RuntimeDeps {
        session: session.clone(),
        model: model_gateway.clone(),
        policy: policy.clone(),
        sandbox: sandbox.clone(),
        approver: approver.clone(),
        context: context.clone(),
        tools: tools_registry.clone(),
        approval_mode: approval_mode.clone(),
        plugins: Some(plugins.clone()),
        memory: memory
            .as_ref()
            .map(|memory| memory.clone() as Arc<dyn MemoryPort>),
        image: Some(image.clone() as Arc<dyn ImagePort>),
        decision: Some(decision.clone() as Arc<dyn DecisionPort>),
        auxiliary: Some(auxiliary.clone() as Arc<dyn AuxiliaryPort>),
    };
    let runtime = Arc::new(LoopPlugin::new(
        bus.clone(),
        ids.clone(),
        log.clone(),
        blob.clone(),
        deps,
    ));

    let subagent = Arc::new(SubagentToolsPlugin::new(
        session.clone(),
        model_gateway.clone(),
        runtime.clone(),
        bus.clone(),
        ids.clone(),
        log.clone(),
    ));

    tools_registry.register(tools.clone());
    tools_registry.register(plugins.clone());
    if let Some(memory) = &memory {
        tools_registry.register(memory.clone());
    }
    tools_registry.register(image.clone());
    tools_registry.register(subagent.clone());

    if config.writable {
        let interrupted = session.recover_interrupted();
        if interrupted > 0 {
            log.warn(&format!(
                "{interrupted} interrupted run(s) marked AwaitingReconciliation"
            ));
        }
        control::clean_stale(&config.data_dir, Duration::from_secs(24 * 60 * 60));
    }

    let control_watcher = if config.writable {
        Some(spawn_control_watcher(
            runtime.clone(),
            approver.clone(),
            config.data_dir.clone(),
        ))
    } else {
        None
    };

    let mode = RunMode::Normal;
    let mode_reason = if config.writable {
        i18n::t("All required services are available")
    } else {
        i18n::t("Read-only shell")
    };

    Ok(Arc::new(Node {
        node_id,
        bus,
        mode,
        mode_reason,
        config: app_config,
        providers,
        image_providers,
        decision_providers,
        model_gateway,
        plugins,
        session,
        runtime,
        approver,
        sandbox,
        approval_mode,
        memory: memory
            .as_ref()
            .map(|memory| memory.clone() as Arc<dyn MemoryPort>),
        image: Some(image as Arc<dyn ImagePort>),
        decision: Some(decision as Arc<dyn DecisionPort>),
        auxiliary: Some(auxiliary as Arc<dyn AuxiliaryPort>),
        data_dir: config.data_dir,
        workspace,
        explicit_workspace: config.workspace,
        writable: config.writable,
        _data_lock: data_lock,
        _control_watcher: control_watcher,
    }))
}

fn spawn_control_watcher(
    runtime: Arc<dyn RuntimePort>,
    approver: Arc<dyn ApproverPort>,
    data_dir: PathBuf,
) -> ControlWatcher {
    let stop = Arc::new(AtomicBool::new(false));
    let stop_for_thread = stop.clone();
    let handle = std::thread::spawn(move || {
        while !stop_for_thread.load(Ordering::Relaxed) {
            for command in control::take_cancels(&data_dir) {
                runtime.cancel(&command.run_id, &i18n::t("Cancelled by user"));
            }
            for command in control::take_approvals(&data_dir) {
                approver.resolve(&command.approval_id, command.approved, command.note);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    });
    ControlWatcher {
        stop,
        handle: Some(handle),
    }
}

fn resolve_workspace(
    config: &NodeConfig,
    app_config: &ConfigStore,
    log: &Arc<StderrLog>,
) -> Result<PathBuf, String> {
    if let Some(path) = &config.workspace {
        let workspace = path.clone();
        persist_workspace(config, app_config, &workspace)?;
        log.info(&format!("workspace (explicit): {}", workspace.display()));
        return Ok(workspace);
    }
    if let Some(path) = app_config.snapshot().workspace {
        let candidate = PathBuf::from(&path);
        if candidate.is_dir() {
            return Ok(candidate);
        }
    }
    let workspace = match &config.fallback_workspace {
        Some(path) => path.clone(),
        None => config.data_dir.join("workspace"),
    };
    persist_workspace(config, app_config, &workspace)?;
    if config.writable {
        log.info(&format!(
            "default workspace created: {}",
            workspace.display()
        ));
    }
    Ok(workspace)
}

fn persist_workspace(
    config: &NodeConfig,
    app_config: &ConfigStore,
    workspace: &Path,
) -> Result<(), String> {
    if !config.writable {
        return Ok(());
    }
    std::fs::create_dir_all(workspace).map_err(|error| {
        i18n::t_args(
            "Failed to create workspace: {error}",
            &[("error", error.to_string())],
        )
    })?;
    let display = workspace.to_string_lossy().to_string();
    app_config.update(|config| config.workspace = Some(display))?;
    Ok(())
}

pub(crate) fn memory_database_path(data_dir: &Path) -> PathBuf {
    data_dir.join("memory").join("memory.db")
}

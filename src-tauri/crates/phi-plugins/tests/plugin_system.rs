//! Plugin system integration tests.
//!
//! These tests compose the real `PluginManager` with an in-memory event bus and
//! install packages under a temporary data directory. The test sidecar binary
//! (`phi-plugin-test-host`) is copied into the package, so command resolution,
//! the initialize handshake, tools, hooks and connector calls all run through
//! the production code path.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use phi_contracts::plugin::{
    ConnectorCompleteInput, PluginContextInput, PluginPort, ToolAfterHookInput, ToolHookDecision,
    ToolHookInput,
};
use phi_contracts::ports::{ProgressSink, ToolCall, ToolCapability, ToolContext, ToolPort};
use phi_domain::agent::{AgentRole, WorkMode};
use phi_kernel::event_bus::EventBus;
use phi_kernel::ports::{ClockPort, IdPort, JournalPort, LogPort};
use phi_plugins::plugin_system::PluginManager;

// ─────────────────────────── test ports ───────────────────────────

#[derive(Default)]
struct TestJournal(Mutex<Vec<String>>);

impl JournalPort for TestJournal {
    fn append(&self, line: &str) -> Result<(), String> {
        self.0.lock().unwrap().push(line.to_string());
        Ok(())
    }
    fn read_all(&self) -> Result<Vec<String>, String> {
        Ok(self.0.lock().unwrap().clone())
    }
}

struct TestClock;
impl ClockPort for TestClock {
    fn now_rfc3339(&self) -> String {
        "2026-12-13T00:00:00Z".to_string()
    }
}

struct TestIds(AtomicU64);
impl IdPort for TestIds {
    fn new_id(&self, prefix: &str) -> String {
        format!("{prefix}_{}", self.0.fetch_add(1, Ordering::Relaxed))
    }
}

struct TestLog;
impl LogPort for TestLog {
    fn info(&self, _msg: &str) {}
    fn warn(&self, _msg: &str) {}
    fn error(&self, _msg: &str) {}
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("phi-plugin-test-{name}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn manager(data_dir: &Path) -> Arc<PluginManager> {
    let bus = Arc::new(EventBus::new(
        Arc::new(TestJournal::default()),
        Arc::new(TestClock),
        Arc::new(TestIds(AtomicU64::new(1))),
        Arc::new(TestLog),
    ));
    let _ = bus.restore();
    PluginManager::load(
        data_dir,
        true,
        bus,
        Arc::new(TestIds(AtomicU64::new(100))),
        Arc::new(TestClock),
        Arc::new(TestLog),
    )
    .expect("plugin manager should load")
}

fn write(file: &Path, content: &str) {
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let mut handle = std::fs::File::create(file).unwrap();
    handle.write_all(content.as_bytes()).unwrap();
}

fn copy_test_host(package: &Path) {
    let source = PathBuf::from(env!("CARGO_BIN_EXE_phi-plugin-test-host"));
    let name = if cfg!(windows) { "host.exe" } else { "host" };
    let target = package.join("bin").join(name);
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::copy(source, &target).expect("test host binary should copy");
}

fn host_command() -> &'static str {
    if cfg!(windows) {
        "./bin/host.exe"
    } else {
        "./bin/host"
    }
}

fn tool_context() -> ToolContext {
    ToolContext {
        workspace: std::env::temp_dir(),
        session_id: "sess_test".to_string(),
        turn_id: "turn_test".to_string(),
        run_id: "run_test".to_string(),
        agent_id: "agent_test".to_string(),
        root_agent_id: "agent_test".to_string(),
        thread_id: "main".to_string(),
        role: AgentRole::Lead,
        parent_run_id: None,
        work_mode: WorkMode::Shared,
        lead_scale: 3,
        image: None,
        progress: None::<ProgressSink>,
    }
}

fn context_input(system: &str) -> PluginContextInput {
    PluginContextInput {
        session_id: "sess_test".to_string(),
        run_id: "run_test".to_string(),
        agent_id: "agent_test".to_string(),
        workspace: std::env::temp_dir(),
        system: system.to_string(),
        is_lead: true,
        invoked_skill: None,
    }
}

fn echo_package(root: &Path) -> PathBuf {
    let package = root.join("echo-package");
    let manifest = json!({
        "id": "test.echo",
        "name": "Test Echo",
        "version": "1.0.0",
        "apiVersion": 1,
        "description": "Integration test plugin",
        "platforms": ["desktop", "server", "headless"],
        "prompt": "prompt.md",
        "skills": ["skills/hello/SKILL.md"],
        "permissions": ["tool", "hook", "prompt.inject", "skills"],
        "runtime": { "kind": "sidecar", "command": host_command() },
        "tools": [{
            "name": "echo",
            "description": "Echo text",
            "inputSchema": {
                "type": "object",
                "properties": { "text": { "type": "string" } }
            },
            "sideEffect": "none",
            "deferred": true
        }],
        "hooks": ["context.assemble", "tool.beforeInvoke", "tool.afterInvoke", "run.finished"]
    });
    write(
        &package.join("plugin.json"),
        &serde_json::to_string_pretty(&manifest).unwrap(),
    );
    write(
        &package.join("prompt.md"),
        "TEST-PROMPT: use the test plugin.",
    );
    write(
        &package.join("skills/hello/SKILL.md"),
        "---\nname: hello\ndescription: Say hello.\ninvocation: model\n---\n\n# Hello\n\nReply with a greeting.\n",
    );
    copy_test_host(&package);
    package
}

fn connector_package(root: &Path) -> PathBuf {
    let package = root.join("connector-package");
    let manifest = json!({
        "id": "test.connector",
        "name": "Test Connector",
        "version": "1.0.0",
        "apiVersion": 1,
        "platforms": ["desktop", "server", "headless"],
        "runtime": { "kind": "sidecar", "command": host_command() },
        "connectors": [{
            "id": "demo",
            "name": "Demo",
            "auth": {
                "kind": "api_key",
                "fields": [{ "key": "token", "label": "Token", "secret": true }]
            },
            "tools": ["connected_echo"],
            "scopes": ["read"]
        }],
        "tools": [{
            "name": "connected_echo",
            "description": "Requires the demo connection",
            "inputSchema": { "type": "object", "properties": {} },
            "sideEffect": "none",
            "connector": "demo"
        }]
    });
    write(
        &package.join("plugin.json"),
        &serde_json::to_string_pretty(&manifest).unwrap(),
    );
    copy_test_host(&package);
    package
}

// ─────────────────────────── built-in plugin ───────────────────────────

#[tokio::test]
async fn builtin_inline_ui_is_enabled_and_contributes_prompt_skill_and_renderer() {
    let data = temp_dir("builtin");
    let plugins = manager(&data);
    let summary = plugins
        .summaries()
        .into_iter()
        .find(|plugin| plugin.id == "phi.inline-ui")
        .expect("inline UI is built in");
    assert!(summary.builtin);
    assert!(summary.enabled);
    assert!(summary.trusted);
    assert!(summary.capabilities.contains(&"prompt".to_string()));
    assert!(summary.capabilities.contains(&"skills".to_string()));
    assert!(summary.capabilities.contains(&"ui".to_string()));

    let contributions = plugins.ui_contributions();
    let renderer = contributions
        .iter()
        .flat_map(|contribution| contribution.renderers.iter())
        .find(|renderer| renderer.fence.as_deref() == Some("html"))
        .expect("the html fence is claimed");
    assert!(renderer.raw_html);
    assert!(renderer.style.as_deref() == Some("ui.css"));

    let output = plugins
        .augment_context(context_input("base"), CancellationToken::new())
        .await;
    assert!(
        output
            .append
            .iter()
            .any(|text| text.contains("Inline interface blocks")),
        "the plugin prompt is injected: {:?}",
        output.append
    );
    assert!(
        output.append.iter().any(|text| text.contains("inline-ui")),
        "the skill index mentions the skill"
    );

    let skill = plugins
        .read_skill("inline-ui", None)
        .expect("skill should load");
    assert!(skill.body.contains("Inline UI — full reference"));
    let resource = plugins
        .read_skill("inline-ui", Some("SKILL.md"))
        .expect("resources are readable inside the skill");
    assert!(resource.body.contains("# Inline UI"));

    // Disabling removes every contribution immediately.
    plugins.set_enabled("phi.inline-ui", false).unwrap();
    assert!(plugins.ui_contributions().is_empty());
    let output = plugins
        .augment_context(context_input("base"), CancellationToken::new())
        .await;
    assert!(output.append.is_empty(), "no prompt or skill index remains");
    let definitions = plugins.definitions();
    assert!(!definitions.iter().any(|tool| tool.id == "Skill"));
}

// ─────────────────────────── sidecar plugin ───────────────────────────

#[tokio::test]
async fn sidecar_tool_hooks_and_disable_work_end_to_end() {
    let data = temp_dir("sidecar");
    let plugins = manager(&data);
    let installed = plugins
        .install(&echo_package(&data))
        .await
        .expect("plugin installs");
    assert_eq!(installed.id, "test.echo");
    assert!(installed.enabled);
    assert!(!installed.trusted);

    // Untrusted plugin tools carry the approval-gating capability.
    let untrusted = plugins
        .definitions()
        .into_iter()
        .find(|tool| tool.id.ends_with("__echo"))
        .expect("tool is registered");
    assert!(untrusted.deferred);
    assert!(
        untrusted
            .capabilities
            .contains(&ToolCapability::PluginExecution)
    );

    plugins.set_trusted("test.echo", true).unwrap();
    let trusted = plugins
        .definitions()
        .into_iter()
        .find(|tool| tool.id.ends_with("__echo"))
        .expect("tool stays registered");
    assert!(
        !trusted
            .capabilities
            .contains(&ToolCapability::PluginExecution)
    );

    // A tool call starts the sidecar lazily and returns its structured result.
    let call = ToolCall {
        id: "call_echo".to_string(),
        tool_id: "plugin__test_echo__echo".to_string(),
        input: json!({ "text": "hello" }),
    };
    let output = plugins
        .invoke(&call, &tool_context(), CancellationToken::new())
        .await
        .expect("tool call succeeds");
    assert!(!output.is_error, "{}", output.content);
    let value: Value = serde_json::from_str(&output.content).unwrap();
    assert_eq!(value["echo"], "hello");
    assert_eq!(value["sessionId"], "sess_test");

    // Before-tool hooks can deny or rewrite, deterministically.
    let deny = plugins
        .before_tool(
            ToolHookInput {
                session_id: "sess_test".to_string(),
                run_id: "run_test".to_string(),
                tool_id: call.tool_id.clone(),
                input: json!({ "text": "deny" }),
            },
            CancellationToken::new(),
        )
        .await;
    match deny {
        ToolHookDecision::Deny(reason) => assert!(reason.contains("test hook")),
        _ => panic!("expected a deny decision"),
    }
    let rewrite = plugins
        .before_tool(
            ToolHookInput {
                session_id: "sess_test".to_string(),
                run_id: "run_test".to_string(),
                tool_id: call.tool_id.clone(),
                input: json!({ "text": "rewrite" }),
            },
            CancellationToken::new(),
        )
        .await;
    match rewrite {
        ToolHookDecision::Modify(input) => assert_eq!(input["text"], "rewritten"),
        _ => panic!("expected modified input"),
    }

    let after = plugins
        .after_tool(
            ToolAfterHookInput {
                session_id: "sess_test".to_string(),
                run_id: "run_test".to_string(),
                tool_id: call.tool_id.clone(),
                input: json!({ "text": "hello" }),
                content: "original".to_string(),
                is_error: false,
            },
            CancellationToken::new(),
        )
        .await
        .expect("after hook rewrites the result");
    assert_eq!(after.content.as_deref(), Some("redacted by test hook"));

    let context = plugins
        .augment_context(context_input("base"), CancellationToken::new())
        .await;
    assert!(
        context
            .append
            .iter()
            .any(|text| text.contains("TEST-PROMPT"))
    );
    assert!(
        context
            .append
            .iter()
            .any(|text| text.contains("TEST-HOOK-CONTEXT"))
    );

    // A skill from a third-party plugin is discoverable and readable.
    let skill = plugins.read_skill("hello", None).unwrap();
    assert!(skill.body.contains("Reply with a greeting"));

    // Disabling unregisters the tool and stops contributing context.
    plugins.set_enabled("test.echo", false).unwrap();
    assert!(
        !plugins
            .definitions()
            .iter()
            .any(|tool| tool.id.ends_with("__echo"))
    );
    let context = plugins
        .augment_context(context_input("base"), CancellationToken::new())
        .await;
    assert!(
        !context
            .append
            .iter()
            .any(|text| text.contains("TEST-PROMPT"))
    );
    assert!(!context.append.iter().any(|text| text.contains("hello")));
    plugins.shutdown_all().await;
}

#[tokio::test]
async fn sidecar_rejects_unknown_tools_and_returns_plugin_errors() {
    let data = temp_dir("sidecar-unknown");
    let plugins = manager(&data);
    plugins.install(&echo_package(&data)).await.unwrap();
    plugins.set_trusted("test.echo", true).unwrap();
    let call = ToolCall {
        id: "call_unknown".to_string(),
        tool_id: "plugin__test_echo__missing".to_string(),
        input: json!({}),
    };
    let output = plugins
        .invoke(&call, &tool_context(), CancellationToken::new())
        .await
        .unwrap();
    assert!(output.is_error);
    assert!(output.content.contains("Unknown tool"));
    plugins.shutdown_all().await;
}

// ─────────────────────────── connectors ───────────────────────────

#[tokio::test]
async fn connector_api_key_flow_stores_scopes_and_credentials() {
    let data = temp_dir("connector");
    let plugins = manager(&data);
    plugins.install(&connector_package(&data)).await.unwrap();
    plugins.set_trusted("test.connector", true).unwrap();

    let views = plugins.connector_views();
    let connector = views
        .iter()
        .find(|connector| connector.id == "demo")
        .expect("connector is listed");
    assert_eq!(connector.fields.len(), 1);
    assert!(connector.connections.is_empty());

    let begin = plugins
        .connector_begin("test.connector", "demo", Some("work"))
        .await
        .unwrap();
    assert!(begin.url.is_none());
    assert_eq!(begin.fields.len(), 1);

    plugins
        .connector_complete(ConnectorCompleteInput {
            plugin_id: "test.connector".to_string(),
            connector_id: "demo".to_string(),
            attempt_id: begin.attempt_id.clone(),
            code: None,
            fields: [("token".to_string(), "secret-token".to_string())]
                .into_iter()
                .collect(),
            label: Some("work".to_string()),
        })
        .await
        .expect("connection completes");

    let connector = plugins
        .connector_views()
        .into_iter()
        .find(|connector| connector.id == "demo")
        .unwrap();
    assert_eq!(connector.connections.len(), 1);
    assert_eq!(connector.connections[0].status, "connected");
    assert_eq!(connector.connections[0].label, "work");
    assert!(!connector.connections[0].account.contains("secret-token"));

    // A tool that needs the connector becomes visible only after connecting.
    assert!(
        plugins
            .definitions()
            .iter()
            .any(|tool| tool.id == "plugin__test_connector__connected_echo")
    );

    let connection_id = connector.connections[0].id.clone();
    plugins
        .connector_test("test.connector", "demo", &connection_id)
        .await
        .expect("test call succeeds");
    assert!(
        plugins
            .connector_disconnect("test.connector", &connection_id)
            .await
            .unwrap()
    );
    assert!(
        !plugins
            .definitions()
            .iter()
            .any(|tool| tool.id == "plugin__test_connector__connected_echo")
    );
    plugins.shutdown_all().await;
}

// ─────────────────────────── validation ───────────────────────────

#[tokio::test]
async fn invalid_manifest_is_rejected_without_poisoning_the_node() {
    let data = temp_dir("invalid");
    let package = data.join("bad-package");
    write(
        &package.join("plugin.json"),
        &serde_json::to_string(&json!({
            "id": "test.bad",
            "name": "Bad",
            "version": "1.0.0",
            "apiVersion": 1,
            "hooks": ["not.a.real.hook"]
        }))
        .unwrap(),
    );
    let plugins = manager(&data);
    let error = plugins.install(&package).await.unwrap_err();
    assert!(error.contains("Unknown hook"));
    // The manager is still usable.
    assert!(
        plugins
            .summaries()
            .iter()
            .any(|plugin| plugin.id == "phi.inline-ui" && plugin.enabled)
    );
}

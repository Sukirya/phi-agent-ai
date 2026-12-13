//! Reproducible plugin-system performance measurements.
//!
//! Run with:
//!
//! ```bash
//! cargo test -p phi-plugins --test plugin_perf -- --ignored --nocapture
//! ```
//!
//! The test prints one JSON object with:
//! - discovery of 200 packages (manifest + skill frontmatter only),
//! - catalog build time and deferred schema bytes,
//! - sidecar first-call latency (process start + initialize + call),
//! - warm call p50/p95 and concurrent throughput,
//! - a process-spawn baseline that mirrors what an MCP client must do before
//!   it can list tools (spawn + initialize), for comparison.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;
use tokio_util::sync::CancellationToken;

use phi_contracts::plugin::PluginPort;
use phi_contracts::ports::{ToolCall, ToolContext, ToolPort};
use phi_domain::agent::{AgentRole, WorkMode};
use phi_kernel::event_bus::EventBus;
use phi_kernel::ports::{ClockPort, IdPort, JournalPort, LogPort};
use phi_plugins::plugin_system::PluginManager;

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
struct Clock;
impl ClockPort for Clock {
    fn now_rfc3339(&self) -> String {
        "2026-12-13T00:00:00Z".to_string()
    }
}
struct Ids(AtomicU64);
impl IdPort for Ids {
    fn new_id(&self, prefix: &str) -> String {
        format!("{prefix}_{}", self.0.fetch_add(1, Ordering::Relaxed))
    }
}
struct Log;
impl LogPort for Log {
    fn info(&self, _: &str) {}
    fn warn(&self, _: &str) {}
    fn error(&self, _: &str) {}
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("phi-perf-{name}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn manager(data_dir: &Path) -> Arc<PluginManager> {
    let bus = Arc::new(EventBus::new(
        Arc::new(TestJournal(Mutex::new(Vec::new()))),
        Arc::new(Clock),
        Arc::new(Ids(AtomicU64::new(1))),
        Arc::new(Log),
    ));
    let _ = bus.restore();
    PluginManager::load(
        data_dir,
        true,
        bus,
        Arc::new(Ids(AtomicU64::new(1_000))),
        Arc::new(Clock),
        Arc::new(Log),
    )
    .unwrap()
}

fn write(file: &Path, content: &str) {
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, content).unwrap();
}

fn context() -> ToolContext {
    ToolContext {
        workspace: std::env::temp_dir(),
        session_id: "s_perf".to_string(),
        turn_id: "t_perf".to_string(),
        run_id: "r_perf".to_string(),
        agent_id: "a_perf".to_string(),
        root_agent_id: "a_perf".to_string(),
        thread_id: "main".to_string(),
        role: AgentRole::Lead,
        parent_run_id: None,
        work_mode: WorkMode::Shared,
        lead_scale: 3,
        image: None,
        progress: None,
    }
}

/// 200 packages, each with three deferred tools and one skill.
fn seed_catalog(data: &Path, count: usize) {
    let plugins = data.join("plugins");
    let mut enabled = serde_json::Map::new();
    for index in 0..count {
        enabled.insert(
            format!("perf.catalog{index}"),
            serde_json::Value::Bool(true),
        );
    }
    write(
        &data.join("plugins.json"),
        &serde_json::to_string(&json!({ "enabled": enabled })).unwrap(),
    );
    for index in 0..count {
        let dir = plugins.join(format!("perf.catalog{index}"));
        let tools: Vec<_> = (0..3)
            .map(|tool| {
                json!({
                    "name": format!("tool_{index}_{tool}"),
                    "description": "A measurement tool that is discovered on demand.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "text": { "type": "string", "description": "Input text" },
                            "limit": { "type": "integer" }
                        },
                        "required": ["text"]
                    },
                    "sideEffect": "none",
                    "deferred": true
                })
            })
            .collect();
        let manifest = json!({
            "id": format!("perf.catalog{index}"),
            "name": format!("Catalog {index}"),
            "version": "1.0.0",
            "apiVersion": 1,
            "platforms": [],
            "skills": [format!("skills/catalog-{index}/SKILL.md")],
            "tools": tools
        });
        write(
            &dir.join("plugin.json"),
            &serde_json::to_string(&manifest).unwrap(),
        );
        write(
            &dir.join(format!("skills/catalog-{index}/SKILL.md")),
            &format!(
                "---\nname: catalog-{index}\ndescription: Skill number {index} for the catalog benchmark.\ninvocation: model\n---\n\n# Catalog {index}\n"
            ),
        );
    }
}

fn first_call_package(root: &Path) -> PathBuf {
    let package = root.join("perf-call");
    let host = if cfg!(windows) { "host.exe" } else { "host" };
    let source = PathBuf::from(env!("CARGO_BIN_EXE_phi-plugin-test-host"));
    write(&package.join("bin").join(host), "");
    std::fs::copy(source, package.join("bin").join(host)).unwrap();
    let manifest = json!({
        "id": "perf.call",
        "name": "Perf Call",
        "version": "1.0.0",
        "apiVersion": 1,
        "platforms": ["desktop", "server", "headless"],
        "runtime": { "kind": "sidecar", "command": if cfg!(windows) { "./bin/host.exe" } else { "./bin/host" } },
        "tools": [{
            "name": "echo",
            "description": "Echo",
            "inputSchema": { "type": "object", "properties": { "text": { "type": "string" } } },
            "sideEffect": "none"
        }]
    });
    write(
        &package.join("plugin.json"),
        &serde_json::to_string(&manifest).unwrap(),
    );
    package
}

fn percentile(sorted: &[Duration], fraction: f64) -> Duration {
    if sorted.is_empty() {
        return Duration::ZERO;
    }
    let index = ((sorted.len() - 1) as f64 * fraction).round() as usize;
    sorted[index.min(sorted.len() - 1)]
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "performance measurement; run explicitly with --ignored --nocapture"]
async fn plugin_system_performance() {
    // ── discovery ────────────────────────────────────────────────────
    let catalog = temp_dir("catalog");
    seed_catalog(&catalog, 200);
    let started = Instant::now();
    let catalog_manager = manager(&catalog);
    let discovery = started.elapsed();
    let catalog_tools = catalog_manager
        .definitions()
        .into_iter()
        .filter(|tool| tool.id.starts_with("plugin__perf_catalog"))
        .count();
    let schema_bytes: usize = catalog_manager
        .definitions()
        .iter()
        .map(|tool| tool.input_schema.to_string().len() + tool.description.len())
        .sum();
    let skills = catalog_manager
        .skill_summaries()
        .into_iter()
        .filter(|skill| skill.name.starts_with("catalog-"))
        .count();

    // ── single sidecar: first call, warm calls, concurrency ─────────
    let call_dir = temp_dir("calls");
    let calls = manager(&call_dir);
    calls.install(&first_call_package(&call_dir)).await.unwrap();
    calls.set_trusted("perf.call", true).unwrap();
    let tool_id = "plugin__perf_call__echo";
    let call = ToolCall {
        id: "c0".to_string(),
        tool_id: tool_id.to_string(),
        input: json!({ "text": "hello" }),
    };
    let started = Instant::now();
    calls
        .invoke(&call, &context(), CancellationToken::new())
        .await
        .unwrap();
    let first_call = started.elapsed();

    let mut warm = Vec::with_capacity(200);
    for index in 0..200 {
        let call = ToolCall {
            id: format!("w{index}"),
            tool_id: tool_id.to_string(),
            input: json!({ "text": "hello" }),
        };
        let started = Instant::now();
        calls
            .invoke(&call, &context(), CancellationToken::new())
            .await
            .unwrap();
        warm.push(started.elapsed());
    }
    warm.sort();

    let concurrency = 32;
    let started = Instant::now();
    let mut tasks = tokio::task::JoinSet::new();
    for index in 0..concurrency {
        let manager = calls.clone();
        tasks.spawn(async move {
            let call = ToolCall {
                id: format!("p{index}"),
                tool_id: "plugin__perf_call__echo".to_string(),
                input: json!({ "text": "parallel" }),
            };
            manager
                .invoke(&call, &context(), CancellationToken::new())
                .await
                .unwrap();
        });
    }
    while tasks.join_next().await.is_some() {}
    let concurrent = started.elapsed();
    calls.shutdown_all().await;
    catalog_manager.shutdown_all().await;

    // ── MCP-style mandatory startup baseline ────────────────────────
    // An MCP client must spawn a server and complete initialize before
    // tools/list. Measure 50 spawn+initialize cycles as the comparable floor.
    let mut spawns = Vec::with_capacity(50);
    let host = PathBuf::from(env!("CARGO_BIN_EXE_phi-plugin-test-host"));
    for _ in 0..50 {
        let started = Instant::now();
        let mut child = tokio::process::Command::new(&host)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let mut stdin = child.stdin.take().unwrap();
        let mut stdout = BufReader::new(child.stdout.take().unwrap()).lines();
        stdin
            .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}\n")
            .await
            .unwrap();
        stdin.flush().await.unwrap();
        let _ = stdout.next_line().await.unwrap();
        spawns.push(started.elapsed());
        let _ = child.kill().await;
    }
    spawns.sort();

    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "discovery": {
                "packages": 200,
                "tools": catalog_tools,
                "skills": skills,
                "elapsedMs": discovery.as_secs_f64() * 1000.0,
                "deferredCatalogBytes": schema_bytes,
            },
            "sidecar": {
                "firstCallMs": first_call.as_secs_f64() * 1000.0,
                "warmP50Ms": percentile(&warm, 0.50).as_secs_f64() * 1000.0,
                "warmP95Ms": percentile(&warm, 0.95).as_secs_f64() * 1000.0,
                "warmCalls": warm.len(),
                "concurrentCalls": concurrency,
                "concurrentElapsedMs": concurrent.as_secs_f64() * 1000.0,
                "concurrentPerCallMs": (concurrent.as_secs_f64() * 1000.0) / concurrency as f64,
            },
            "mcpStyleStartupBaseline": {
                "note": "spawn + initialize per server; real MCP also performs tools/list",
                "samples": spawns.len(),
                "p50Ms": percentile(&spawns, 0.50).as_secs_f64() * 1000.0,
                "p95Ms": percentile(&spawns, 0.95).as_secs_f64() * 1000.0,
            }
        }))
        .unwrap()
    );
}

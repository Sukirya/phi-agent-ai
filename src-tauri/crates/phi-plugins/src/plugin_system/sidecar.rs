//! Sidecar runtime: one long-lived child process per plugin, speaking
//! newline-delimited JSON-RPC 2.0 over stdin/stdout.
//!
//! Why a process boundary:
//! - native performance in any language, with no JS engine in the hot path;
//! - a plugin crash cannot take the node down;
//! - enabling/disabling is start/stop, so hot plugging needs no host restart;
//! - the process can later be wrapped in an OS sandbox without changing the
//!   protocol.
//!
//! Requests are correlated by id and may run concurrently; the reader task
//! dispatches responses to waiting callers and forwards notifications
//! (`tool.progress`, `log`). A request timeout cancels the call and terminates
//! the process so a hung plugin cannot pin resources forever.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{Mutex, oneshot};

use phi_contracts::plugin::{PLUGIN_PROTOCOL_VERSION, PluginManifest, PluginRuntime};
use phi_kernel::ports::LogPort;

const INIT_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_LINE_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct RpcError {
    pub message: String,
}

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, RpcError>>>>>;

/// Called for every sidecar notification. The manager decides what becomes an
/// event, a log line or a progress report.
pub type NotificationSink = Arc<dyn Fn(&str, Value) + Send + Sync>;

pub struct Sidecar {
    plugin_id: String,
    stdin: Mutex<ChildStdin>,
    child: Mutex<Option<Child>>,
    pending: Pending,
    next_id: AtomicU64,
    alive: Arc<AtomicBool>,
    log: Arc<dyn LogPort>,
}

impl Drop for Sidecar {
    fn drop(&mut self) {
        // Tokio's runtime shutdown does not always run `kill_on_drop` for a
        // process still owned by a task, and a live plugin process would keep
        // the test/app shutdown waiting. Kill synchronously on drop.
        if let Ok(mut guard) = self.child.try_lock() {
            if let Some(child) = guard.as_mut() {
                let pid = child.id();
                let _ = child.start_kill();
                kill_process_tree_sync(pid);
            }
        }
        self.alive.store(false, Ordering::Relaxed);
    }
}

impl Sidecar {
    pub async fn start(
        manifest: &PluginManifest,
        runtime: &PluginRuntime,
        package_dir: Option<&Path>,
        data_dir: &Path,
        config: Value,
        log: Arc<dyn LogPort>,
        notifications: NotificationSink,
    ) -> Result<Arc<Self>, String> {
        let command = resolve_command(runtime, package_dir)?;
        let plugin_data = data_dir
            .join("plugin-data")
            .join(safe_component(&manifest.id));
        std::fs::create_dir_all(&plugin_data).map_err(|error| {
            format!(
                "Failed to create plugin data directory {}: {error}",
                plugin_data.display()
            )
        })?;

        let mut cmd = Command::new(&command.program);
        cmd.args(&command.args)
            .current_dir(&plugin_data)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env("PHI_PLUGIN_ID", &manifest.id)
            .env("PHI_PLUGIN_DATA_DIR", &plugin_data)
            .env("PHI_PROTOCOL_VERSION", PLUGIN_PROTOCOL_VERSION.to_string())
            .kill_on_drop(true);
        for (key, value) in &runtime.env {
            if valid_env_name(key) {
                cmd.env(key, value);
            }
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        #[cfg(windows)]
        {
            // Stop a console window from flashing when a desktop plugin starts.
            #[allow(unused_imports)]
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }

        let mut child = cmd
            .spawn()
            .map_err(|error| format!("Failed to start plugin runtime: {error}"))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Plugin runtime has no stdin".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Plugin runtime has no stdout".to_string())?;
        let stderr = child.stderr.take();

        let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
        let alive = Arc::new(AtomicBool::new(true));
        let plugin_id = manifest.id.clone();

        {
            let plugin_id = plugin_id.clone();
            let log = log.clone();
            let pending = pending.clone();
            let alive = alive.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stdout).lines();
                loop {
                    match lines.next_line().await {
                        Ok(Some(line)) => {
                            if line.len() > MAX_LINE_BYTES {
                                log.warn(&format!(
                                    "[plugin {plugin_id}] dropped overlong protocol line ({} bytes)",
                                    line.len()
                                ));
                                continue;
                            }
                            let Ok(message) = serde_json::from_str::<Value>(&line) else {
                                log.warn(&format!(
                                    "[plugin {plugin_id}] invalid JSON on stdout: {}",
                                    truncate(&line, 400)
                                ));
                                continue;
                            };
                            if let Some(id) = message.get("id").and_then(Value::as_u64) {
                                let sender = pending.lock().await.remove(&id);
                                if let Some(sender) = sender {
                                    let result = match message.get("error") {
                                        Some(error) => Err(RpcError {
                                            message: error
                                                .get("message")
                                                .and_then(Value::as_str)
                                                .unwrap_or("Plugin call failed")
                                                .to_string(),
                                        }),
                                        None => Ok(message
                                            .get("result")
                                            .cloned()
                                            .unwrap_or(Value::Null)),
                                    };
                                    let _ = sender.send(result);
                                }
                                continue;
                            }
                            if let (Some(method), Some(params)) = (
                                message.get("method").and_then(Value::as_str),
                                message.get("params"),
                            ) {
                                notifications(method, params.clone());
                            }
                        }
                        Ok(None) => break,
                        Err(error) => {
                            log.warn(&format!("[plugin {plugin_id}] stdout read failed: {error}"));
                            break;
                        }
                    }
                }
                alive.store(false, Ordering::Relaxed);
                let mut pending = pending.lock().await;
                for (_, sender) in pending.drain() {
                    let _ = sender.send(Err(RpcError {
                        message: "Plugin runtime exited".to_string(),
                    }));
                }
                log.warn(&format!("[plugin {plugin_id}] runtime exited"));
            });
        }

        if let Some(stderr) = stderr {
            let plugin_id = plugin_id.clone();
            let log = log.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    log.info(&format!("[plugin {plugin_id}] {line}"));
                }
            });
        }

        let sidecar = Arc::new(Self {
            plugin_id,
            stdin: Mutex::new(stdin),
            child: Mutex::new(Some(child)),
            pending,
            next_id: AtomicU64::new(1),
            alive,
            log,
        });

        let init = sidecar
            .request(
                "initialize",
                json!({
                    "protocolVersion": PLUGIN_PROTOCOL_VERSION,
                    "pluginId": manifest.id,
                    "hostVersion": env!("CARGO_PKG_VERSION"),
                    "locale": phi_i18n::current().code(),
                    "dataDir": plugin_data.to_string_lossy(),
                    "config": config,
                }),
                INIT_TIMEOUT,
            )
            .await?;
        if let Some(version) = init.get("protocolVersion").and_then(Value::as_u64) {
            if version != PLUGIN_PROTOCOL_VERSION as u64 {
                let _ = sidecar.shutdown().await;
                return Err(format!(
                    "Plugin protocol version {version} is not compatible with {PLUGIN_PROTOCOL_VERSION}"
                ));
            }
        }
        Ok(sidecar)
    }

    pub fn alive(&self) -> bool {
        self.alive.load(Ordering::Relaxed)
    }

    pub async fn request(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        if !self.alive() {
            return Err("Plugin runtime is not running".to_string());
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (sender, receiver) = oneshot::channel();
        self.pending.lock().await.insert(id, sender);
        let line = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        })
        .to_string();
        {
            let mut stdin = self.stdin.lock().await;
            if let Err(error) = stdin.write_all(line.as_bytes()).await {
                self.pending.lock().await.remove(&id);
                self.alive.store(false, Ordering::Relaxed);
                return Err(format!("Failed to write to plugin runtime: {error}"));
            }
            if let Err(error) = stdin.write_all(b"\n").await {
                self.pending.lock().await.remove(&id);
                self.alive.store(false, Ordering::Relaxed);
                return Err(format!("Failed to write to plugin runtime: {error}"));
            }
            if let Err(error) = stdin.flush().await {
                self.pending.lock().await.remove(&id);
                self.alive.store(false, Ordering::Relaxed);
                return Err(format!("Failed to flush plugin runtime: {error}"));
            }
        }
        match tokio::time::timeout(timeout, receiver).await {
            Ok(Ok(Ok(result))) => Ok(result),
            Ok(Ok(Err(error))) => Err(error.message),
            Ok(Err(_)) => Err("Plugin runtime dropped the request".to_string()),
            Err(_) => {
                self.pending.lock().await.remove(&id);
                self.log.warn(&format!(
                    "[plugin {}] {} timed out after {} ms; stopping the runtime",
                    self.plugin_id,
                    method,
                    timeout.as_millis()
                ));
                self.shutdown().await;
                Err(format!(
                    "Plugin call `{method}` timed out after {} seconds",
                    timeout.as_secs()
                ))
            }
        }
    }

    pub async fn notify(&self, method: &str, params: Value) {
        let line = json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params,
        })
        .to_string();
        let mut stdin = self.stdin.lock().await;
        let _ = stdin.write_all(line.as_bytes()).await;
        let _ = stdin.write_all(b"\n").await;
        let _ = stdin.flush().await;
    }

    pub async fn shutdown(&self) {
        if self.alive.load(Ordering::Relaxed) {
            // A notification, not a request: shutting down must never recurse
            // through the request timeout path.
            self.notify("shutdown", json!({})).await;
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        self.alive.store(false, Ordering::Relaxed);
        let mut guard = self.child.lock().await;
        if let Some(mut child) = guard.take() {
            let pid = child.id();
            let _ = child.kill().await;
            kill_process_tree(pid).await;
        }
    }
}

struct ResolvedCommand {
    program: PathBuf,
    args: Vec<String>,
}

fn resolve_command(
    runtime: &PluginRuntime,
    package_dir: Option<&Path>,
) -> Result<ResolvedCommand, String> {
    if cfg!(any(target_os = "android", target_os = "ios")) {
        return Err("Sidecar plugins are not supported on mobile".to_string());
    }
    let command = runtime.command.trim();
    if command.is_empty() {
        return Err("Plugin runtime command is empty".to_string());
    }
    let relative = command.starts_with("./")
        || command.starts_with(".\\")
        || command.contains('/')
        || command.contains('\\');
    if relative {
        let Some(dir) = package_dir else {
            return Err("Built-in plugins cannot use a relative runtime path".to_string());
        };
        let path = dir.join(command.trim_start_matches("./"));
        let canonical = path
            .canonicalize()
            .map_err(|error| format!("Plugin executable not found: {error}"))?;
        let root = dir
            .canonicalize()
            .map_err(|error| format!("Plugin directory is unavailable: {error}"))?;
        if !canonical.starts_with(&root) {
            return Err("Plugin executable escapes the package directory".to_string());
        }
        if !canonical.is_file() {
            return Err("Plugin executable is not a file".to_string());
        }
        let mut args = Vec::new();
        for arg in &runtime.args {
            if arg.starts_with('-') {
                args.push(arg.clone());
            } else if arg.starts_with("./") || arg.starts_with(".\\") || arg.contains('/') {
                let resolved = dir.join(arg.trim_start_matches("./"));
                if !resolved.starts_with(dir) {
                    return Err("Plugin argument escapes the package directory".to_string());
                }
                args.push(resolved.to_string_lossy().to_string());
            } else {
                args.push(arg.clone());
            }
        }
        return Ok(ResolvedCommand {
            program: canonical,
            args,
        });
    }
    // Host interpreters are allowed only with a script inside the package.
    const INTERPRETERS: &[&str] = &["node", "bun", "deno", "python3", "python", "deno.exe"];
    if !INTERPRETERS.contains(&command) {
        return Err(format!(
            "Unsupported plugin runtime `{command}`; use a packaged executable or a supported interpreter"
        ));
    }
    let Some(script) = runtime.args.first() else {
        return Err("Interpreter runtimes need a script path as the first argument".to_string());
    };
    let Some(dir) = package_dir else {
        return Err("Built-in plugins cannot spawn interpreters".to_string());
    };
    let path = dir.join(script.trim_start_matches("./"));
    let canonical = path
        .canonicalize()
        .map_err(|error| format!("Plugin script not found: {error}"))?;
    let root = dir
        .canonicalize()
        .map_err(|error| format!("Plugin directory is unavailable: {error}"))?;
    if !canonical.starts_with(&root) {
        return Err("Plugin script escapes the package directory".to_string());
    }
    let mut args = vec![canonical.to_string_lossy().to_string()];
    args.extend(runtime.args.iter().skip(1).cloned());
    Ok(ResolvedCommand {
        program: PathBuf::from(command),
        args,
    })
}

fn kill_process_tree_sync(pid: Option<u32>) {
    let Some(pid) = pid else {
        return;
    };
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    #[cfg(unix)]
    {
        unsafe {
            libc::kill(-(pid as i32), libc::SIGKILL);
        }
    }
}

async fn kill_process_tree(pid: Option<u32>) {
    let Some(pid) = pid else {
        return;
    };
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;
    }
    #[cfg(unix)]
    {
        unsafe {
            libc::kill(-(pid as i32), libc::SIGKILL);
        }
    }
}

fn safe_component(id: &str) -> String {
    id.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

fn valid_env_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn truncate(value: &str, max: usize) -> String {
    value.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_names_are_restricted() {
        assert!(valid_env_name("PHI_TEST"));
        assert!(!valid_env_name("PATH;rm"));
        assert!(!valid_env_name(""));
    }

    #[test]
    fn plugin_data_component_is_path_safe() {
        assert_eq!(safe_component("phi.inline-ui"), "phi.inline-ui");
        assert_eq!(safe_component("../../x"), ".._.._x");
    }
}

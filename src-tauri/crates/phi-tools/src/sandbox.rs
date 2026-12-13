use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use async_trait::async_trait;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

use phi_contracts::ports::{BackgroundOutput, ExecOutput, SandboxPort};
use phi_i18n as i18n;

pub struct FsSandboxPlugin;

#[async_trait]
impl SandboxPort for FsSandboxPlugin {
    fn resolve_path(&self, workspace: &Path, requested: &str) -> Result<PathBuf, String> {
        let workspace = workspace.canonicalize().map_err(|e| {
            i18n::t_args(
                "Workspace is not available: {error}",
                &[("error", e.to_string())],
            )
        })?;
        let requested = requested.trim();
        let requested = if requested.is_empty() { "." } else { requested };
        let relative = Path::new(requested);

        for component in relative.components() {
            match component {
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    return Err(i18n::t("Access outside the workspace is denied"));
                }
                _ => {}
            }
        }

        let joined = workspace.join(relative);
        let mut ancestor = joined.as_path();
        while !ancestor.exists() {
            ancestor = ancestor.parent().ok_or_else(|| i18n::t("Invalid path"))?;
            if ancestor.as_os_str().is_empty() {
                return Err(i18n::t("Invalid path"));
            }
        }
        let canonical_ancestor = ancestor.canonicalize().map_err(|e| {
            i18n::t_args(
                "Path is not available: {error}",
                &[("error", e.to_string())],
            )
        })?;
        if !canonical_ancestor.starts_with(&workspace) {
            return Err(i18n::t("Access outside the workspace is denied"));
        }
        let suffix = joined
            .strip_prefix(ancestor)
            .map_err(|_| i18n::t("Failed to resolve path"))?;
        let mut resolved = canonical_ancestor;
        for component in suffix.components() {
            resolved.push(component);
            if let Ok(metadata) = std::fs::symlink_metadata(&resolved) {
                if metadata.file_type().is_symlink() {
                    let target = std::fs::canonicalize(&resolved)
                        .map_err(|_| i18n::t("Access outside the workspace is denied"))?;
                    if !target.starts_with(&workspace) {
                        return Err(i18n::t("Access outside the workspace is denied"));
                    }
                    resolved = target;
                }
            }
        }
        Ok(resolved)
    }

    async fn exec(
        &self,
        workspace: &Path,
        command: &str,
        timeout: Duration,
        cancel: CancellationToken,
    ) -> Result<ExecOutput, String> {
        let mut cmd = workspace_command(workspace, command, &cancel).await?;
        cmd.current_dir(workspace);
        pipe_stdio(&mut cmd);

        let mut child = cmd.spawn().map_err(|e| {
            i18n::t_args(
                "Failed to start command: {error}",
                &[("error", e.to_string())],
            )
        })?;
        let pid = child.id();

        let mut stdout_pipe = child.stdout.take();
        let mut stderr_pipe = child.stderr.take();
        let stdout_task = tokio::spawn(async move {
            match stdout_pipe.take() {
                Some(pipe) => drain_pipe(pipe, MAX_PIPE_BYTES).await,
                None => (Vec::new(), false),
            }
        });
        let stderr_task = tokio::spawn(async move {
            match stderr_pipe.take() {
                Some(pipe) => drain_pipe(pipe, MAX_PIPE_BYTES).await,
                None => (Vec::new(), false),
            }
        });

        let deadline = tokio::time::Instant::now() + timeout;
        let mut timed_out = false;
        let mut cancelled = false;
        let mut status = None;

        loop {
            if cancel.is_cancelled() {
                cancelled = true;
                kill_process_tree(pid, &mut child).await;
                break;
            }
            match child.try_wait() {
                Ok(Some(exit)) => {
                    status = Some(exit);
                    break;
                }
                Ok(None) => {}
                Err(e) => {
                    return Err(i18n::t_args(
                        "Failed to wait for command: {error}",
                        &[("error", e.to_string())],
                    ));
                }
            }
            if tokio::time::Instant::now() >= deadline {
                timed_out = true;
                kill_process_tree(pid, &mut child).await;
                break;
            }
            tokio::time::sleep(Duration::from_millis(40)).await;
        }

        if status.is_none() {
            status = child.wait().await.ok();
        }

        let collect = |task: tokio::task::JoinHandle<(Vec<u8>, bool)>| async move {
            match tokio::time::timeout(Duration::from_secs(2), task).await {
                Ok(Ok(result)) => result,
                _ => (Vec::new(), false),
            }
        };
        let (stdout, stdout_truncated) = collect(stdout_task).await;
        let (stderr, stderr_truncated) = collect(stderr_task).await;

        if cancelled {
            return Err("cancelled".to_string());
        }

        Ok(ExecOutput {
            exit_code: status.and_then(|s| s.code()),
            stdout: String::from_utf8_lossy(&stdout).to_string(),
            stderr: String::from_utf8_lossy(&stderr).to_string(),
            timed_out,
            stdout_truncated,
            stderr_truncated,
        })
    }

    async fn spawn_background(
        &self,
        workspace: &Path,
        command: &str,
        owner: &str,
    ) -> Result<String, String> {
        let mut cmd = workspace_command(workspace, command, &CancellationToken::new()).await?;
        let mut shells = background_shells().lock().unwrap();
        if shells.len() >= MAX_BACKGROUND_SHELLS {
            for shell in shells.values_mut() {
                if !shell.exited {
                    if let Ok(Some(status)) = shell.child.try_wait() {
                        shell.exited = true;
                        shell.exit_code = status.code();
                    }
                }
            }
            shells.retain(|_, shell| !shell.exited);
        }
        if shells.len() >= MAX_BACKGROUND_SHELLS {
            return Err(format!(
                "Too many background shells ({MAX_BACKGROUND_SHELLS}); stop one with KillShell first"
            ));
        }
        cmd.current_dir(workspace);
        pipe_stdio(&mut cmd);
        let mut child = cmd
            .spawn()
            .map_err(|error| format!("Failed to start command: {error}"))?;
        let stdout = Arc::new(Mutex::new(Vec::new()));
        let stderr = Arc::new(Mutex::new(Vec::new()));
        let stdout_done = Arc::new(AtomicBool::new(false));
        let stderr_done = Arc::new(AtomicBool::new(false));
        if let Some(pipe) = child.stdout.take() {
            spawn_background_reader(pipe, stdout.clone(), stdout_done.clone());
        } else {
            stdout_done.store(true, Ordering::Relaxed);
        }
        if let Some(pipe) = child.stderr.take() {
            spawn_background_reader(pipe, stderr.clone(), stderr_done.clone());
        } else {
            stderr_done.store(true, Ordering::Relaxed);
        }
        let id = format!(
            "bash_{}",
            NEXT_BACKGROUND_ID.fetch_add(1, Ordering::Relaxed)
        );
        shells.insert(
            id.clone(),
            BackgroundShell {
                owner: owner.to_string(),
                child,
                stdout,
                stderr,
                stdout_done,
                stderr_done,
                stdout_read: 0,
                stderr_read: 0,
                exited: false,
                exit_code: None,
            },
        );
        Ok(id)
    }

    async fn background_output(
        &self,
        shell_id: &str,
        owner: &str,
    ) -> Result<BackgroundOutput, String> {
        let deadline = tokio::time::Instant::now() + Duration::from_millis(500);
        loop {
            {
                let mut shells = background_shells().lock().unwrap();
                let Some(shell) = shells.get_mut(shell_id) else {
                    return Err(format!("Unknown shell: {shell_id}"));
                };
                if shell.owner != owner {
                    return Err(format!("Unknown shell: {shell_id}"));
                }
                if !shell.exited {
                    if let Ok(Some(status)) = shell.child.try_wait() {
                        shell.exited = true;
                        shell.exit_code = status.code();
                    }
                }
                let drained = shell.stdout_done.load(Ordering::Relaxed)
                    && shell.stderr_done.load(Ordering::Relaxed);
                if !shell.exited || drained || tokio::time::Instant::now() >= deadline {
                    let stdout = take_new_output(&shell.stdout, &mut shell.stdout_read);
                    let stderr = take_new_output(&shell.stderr, &mut shell.stderr_read);
                    return Ok(BackgroundOutput {
                        running: !shell.exited,
                        exit_code: shell.exit_code,
                        stdout,
                        stderr,
                    });
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    async fn kill_background(&self, shell_id: &str, owner: &str) -> Result<bool, String> {
        let pid = {
            let mut shells = background_shells().lock().unwrap();
            let Some(shell) = shells.get(shell_id) else {
                return Ok(false);
            };
            if shell.owner != owner {
                return Ok(false);
            }
            let exited = shell.exited;
            let pid = shell.child.id();
            if exited {
                shells.remove(shell_id);
                return Ok(true);
            }
            pid
        };
        kill_pid(pid).await;
        let mut shells = background_shells().lock().unwrap();
        if let Some(shell) = shells.get_mut(shell_id) {
            if let Ok(Some(status)) = shell.child.try_wait() {
                shell.exit_code = status.code();
            }
            shell.exited = true;
        }
        Ok(true)
    }
}

const MAX_BACKGROUND_BYTES: usize = 1_000_000;
const MAX_BACKGROUND_SHELLS: usize = 32;

struct BackgroundShell {
    owner: String,
    child: tokio::process::Child,
    stdout: Arc<Mutex<Vec<u8>>>,
    stderr: Arc<Mutex<Vec<u8>>>,
    stdout_done: Arc<AtomicBool>,
    stderr_done: Arc<AtomicBool>,
    stdout_read: usize,
    stderr_read: usize,
    exited: bool,
    exit_code: Option<i32>,
}

fn background_shells() -> &'static Mutex<HashMap<String, BackgroundShell>> {
    static SHELLS: OnceLock<Mutex<HashMap<String, BackgroundShell>>> = OnceLock::new();
    SHELLS.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_BACKGROUND_ID: AtomicU64 = AtomicU64::new(1);

fn pipe_stdio(cmd: &mut Command) {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

fn spawn_background_reader<R>(mut pipe: R, buffer: Arc<Mutex<Vec<u8>>>, done: Arc<AtomicBool>)
where
    R: AsyncRead + Unpin + Send + 'static,
{
    tokio::spawn(async move {
        let mut chunk = vec![0u8; 16 * 1024];
        loop {
            match pipe.read(&mut chunk).await {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let mut buffer = buffer.lock().unwrap();
                    buffer.extend_from_slice(&chunk[..n]);
                    if buffer.len() > MAX_BACKGROUND_BYTES {
                        let excess = buffer.len() - MAX_BACKGROUND_BYTES;
                        buffer.drain(..excess);
                    }
                }
            }
        }
        done.store(true, Ordering::Relaxed);
    });
}

fn take_new_output(buffer: &Arc<Mutex<Vec<u8>>>, cursor: &mut usize) -> String {
    let buffer = buffer.lock().unwrap();
    let start = (*cursor).min(buffer.len());
    let bytes = &buffer[start..];
    *cursor = buffer.len();
    String::from_utf8_lossy(bytes).to_string()
}

const MAX_PIPE_BYTES: usize = 1_000_000;

async fn drain_pipe<R>(mut pipe: R, keep: usize) -> (Vec<u8>, bool)
where
    R: AsyncRead + Unpin,
{
    let mut kept = Vec::with_capacity(keep.min(64 * 1024));
    let mut buf = vec![0u8; 16 * 1024];
    let mut truncated = false;
    loop {
        match pipe.read(&mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let room = keep.saturating_sub(kept.len());
                let take = n.min(room);
                kept.extend_from_slice(&buf[..take]);
                if take < n {
                    truncated = true;
                }
            }
        }
    }
    (kept, truncated)
}

async fn workspace_command(
    workspace: &Path,
    command: &str,
    cancel: &CancellationToken,
) -> Result<Command, String> {
    #[cfg(target_os = "android")]
    {
        crate::android_runtime::command(workspace, command, cancel).await
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (workspace, cancel);
        Ok(build_command(command))
    }
}

#[cfg(not(target_os = "android"))]
fn build_command(command: &str) -> Command {
    #[cfg(windows)]
    {
        if let Some(bash) = git_bash() {
            let mut cmd = Command::new(bash);
            cmd.arg("-c").arg(command);
            return cmd;
        }
        let mut cmd = Command::new("cmd");
        cmd.arg("/C").arg(command);
        cmd
    }
    #[cfg(not(windows))]
    {
        let mut cmd = Command::new("sh");
        cmd.arg("-c").arg(command);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.as_std_mut().process_group(0);
        }
        cmd
    }
}

#[cfg(windows)]
fn git_bash() -> Option<&'static std::path::Path> {
    static GIT_BASH: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    GIT_BASH.get_or_init(detect_git_bash).as_deref()
}

#[cfg(windows)]
fn detect_git_bash() -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("PHI_GIT_BASH") {
        let path = PathBuf::from(explicit.trim());
        if path.is_file() {
            return Some(path);
        }
    }
    let mut candidates = Vec::new();
    for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Ok(root) = std::env::var(variable) {
            candidates.push(PathBuf::from(root).join("Git").join("bin").join("bash.exe"));
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(
            PathBuf::from(local)
                .join("Programs")
                .join("Git")
                .join("bin")
                .join("bash.exe"),
        );
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        candidates.push(
            PathBuf::from(profile)
                .join("scoop")
                .join("apps")
                .join("git")
                .join("current")
                .join("bin")
                .join("bash.exe"),
        );
    }
    candidates.into_iter().find(|path| path.is_file())
}

async fn kill_process_tree(pid: Option<u32>, child: &mut tokio::process::Child) {
    kill_pid(pid).await;
    let _ = child.start_kill();
}

async fn kill_pid(pid: Option<u32>) {
    #[cfg(windows)]
    if let Some(pid) = pid {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;
    }
    #[cfg(unix)]
    if let Some(pid) = pid {
        unsafe {
            libc::kill(-(pid as i32), libc::SIGKILL);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const OWNER: &str = "test-session";

    static BG_TESTS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    fn temp_ws(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("phi-ws-{name}-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn rejects_parent_escape() {
        let ws = temp_ws("escape");
        let sandbox = FsSandboxPlugin;
        assert!(sandbox.resolve_path(&ws, "../secret.txt").is_err());
        assert!(sandbox.resolve_path(&ws, "a/../../secret.txt").is_err());
        #[cfg(windows)]
        assert!(sandbox.resolve_path(&ws, "C:/Windows/win.ini").is_err());
    }

    #[test]
    fn allows_workspace_relative() {
        let ws = temp_ws("inside");
        let sandbox = FsSandboxPlugin;
        let resolved = sandbox.resolve_path(&ws, "src/main.rs").unwrap();
        assert!(resolved.starts_with(ws.canonicalize().unwrap()));
    }

    #[test]
    fn existing_file_keeps_its_name_without_a_trailing_separator() {
        let ws = temp_ws("existing");
        fs::write(ws.join("large.txt"), "x").unwrap();
        let sandbox = FsSandboxPlugin;
        let resolved = sandbox.resolve_path(&ws, "large.txt").unwrap();
        assert!(resolved.is_file(), "resolved path must point at the file");
        assert_eq!(resolved.file_name().unwrap(), "large.txt");
    }

    #[tokio::test]
    async fn drains_output_past_the_retained_limit() {
        let (mut writer, reader) = tokio::io::duplex(64);
        let writer_task = tokio::spawn(async move {
            let payload = vec![b'x'; 4_096];
            tokio::io::AsyncWriteExt::write_all(&mut writer, &payload)
                .await
                .unwrap();
        });
        let (kept, truncated) = drain_pipe(reader, 1_024).await;
        writer_task.await.unwrap();
        assert_eq!(kept.len(), 1_024);
        assert!(
            truncated,
            "output beyond the retained limit must be flagged"
        );
    }

    #[tokio::test]
    async fn executes_command_in_workspace() {
        let ws = temp_ws("exec");
        let sandbox = FsSandboxPlugin;
        let out = sandbox
            .exec(
                &ws,
                "echo phi-sandbox-ok",
                Duration::from_secs(10),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(out.stdout.contains("phi-sandbox-ok"));
    }

    #[cfg(windows)]
    #[test]
    fn detects_git_bash_when_installed() {
        if let Some(path) = git_bash() {
            assert!(path.is_file());
            assert_eq!(
                path.file_name().unwrap().to_string_lossy().to_lowercase(),
                "bash.exe"
            );
        }
    }

    #[tokio::test]
    async fn background_shell_reports_output_and_exit() {
        let _guard = BG_TESTS.lock().await;
        let ws = temp_ws("bg");
        let sandbox = FsSandboxPlugin;
        let id = sandbox
            .spawn_background(&ws, "echo phi-bg-ok", OWNER)
            .await
            .unwrap();
        let mut stdout = String::new();
        let mut stderr = String::new();
        let mut output = None;
        for _ in 0..100 {
            let next = sandbox.background_output(&id, OWNER).await.unwrap();
            stdout.push_str(&next.stdout);
            stderr.push_str(&next.stderr);
            let done = !next.running;
            output = Some(next);
            if done {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let output = output.expect("background output");
        assert_eq!(stdout.matches("phi-bg-ok").count(), 1, "{stdout:?}");
        assert!(stderr.is_empty(), "{stderr:?}");
        assert!(!output.running);
        assert_eq!(output.exit_code, Some(0));
        let drained = sandbox.background_output(&id, OWNER).await.unwrap();
        assert!(!drained.running);
        assert_eq!(drained.exit_code, Some(0));
        assert!(drained.stdout.is_empty(), "{:?}", drained.stdout);
        assert!(drained.stderr.is_empty(), "{:?}", drained.stderr);
        assert!(sandbox.kill_background(&id, OWNER).await.unwrap());
    }

    #[tokio::test]
    async fn background_shell_can_be_killed() {
        let _guard = BG_TESTS.lock().await;
        let ws = temp_ws("bgkill");
        let sandbox = FsSandboxPlugin;
        let command = if cfg!(windows) {
            "ping -n 30 127.0.0.1"
        } else {
            "sleep 30"
        };
        let id = sandbox.spawn_background(&ws, command, OWNER).await.unwrap();
        assert!(sandbox.kill_background(&id, OWNER).await.unwrap());
        for _ in 0..100 {
            let output = sandbox.background_output(&id, OWNER).await.unwrap();
            if !output.running {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("background shell did not stop after kill");
    }

    #[tokio::test]
    async fn background_shells_are_scoped_to_their_owner() {
        let _guard = BG_TESTS.lock().await;
        let ws = temp_ws("bgowner");
        let sandbox = FsSandboxPlugin;
        let command = if cfg!(windows) {
            "ping -n 30 127.0.0.1"
        } else {
            "sleep 30"
        };
        let id = sandbox
            .spawn_background(&ws, command, "session-a")
            .await
            .unwrap();

        assert!(sandbox.background_output(&id, "session-b").await.is_err());
        assert!(!sandbox.kill_background(&id, "session-b").await.unwrap());

        assert!(sandbox.kill_background(&id, "session-a").await.unwrap());
        for _ in 0..100 {
            let output = sandbox.background_output(&id, "session-a").await.unwrap();
            if !output.running {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        assert!(sandbox.kill_background(&id, "session-a").await.unwrap());
        assert!(sandbox.background_output(&id, "session-a").await.is_err());
        assert!(!sandbox.kill_background(&id, "session-a").await.unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_dangling_symlink_escape() {
        use std::os::unix::fs::symlink;

        let ws = temp_ws("dangling-link");
        let outside = std::env::temp_dir().join(format!("phi-dangling-{}", uuid::Uuid::new_v4()));
        symlink(&outside, ws.join("link")).unwrap();

        let sandbox = FsSandboxPlugin;
        assert!(
            sandbox.resolve_path(&ws, "link").is_err(),
            "a dangling symlink can point outside the workspace"
        );
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlink_to_existing_file_outside_workspace() {
        use std::os::unix::fs::symlink;

        let ws = temp_ws("outside-link");
        let outside = std::env::temp_dir().join(format!("phi-outside-{}", uuid::Uuid::new_v4()));
        fs::write(&outside, "secret").unwrap();
        symlink(&outside, ws.join("leak")).unwrap();

        let sandbox = FsSandboxPlugin;
        assert!(sandbox.resolve_path(&ws, "leak").is_err());

        let _ = fs::remove_file(&outside);
    }

    #[cfg(unix)]
    #[test]
    fn allows_symlink_to_file_inside_workspace() {
        use std::os::unix::fs::symlink;

        let ws = temp_ws("inside-link");
        fs::write(ws.join("real.txt"), "ok").unwrap();
        symlink(ws.join("real.txt"), ws.join("alias.txt")).unwrap();

        let sandbox = FsSandboxPlugin;
        let resolved = sandbox.resolve_path(&ws, "alias.txt").unwrap();
        assert_eq!(resolved, ws.canonicalize().unwrap().join("real.txt"));
    }

    #[cfg(windows)]
    #[test]
    fn rejects_dangling_symlink_escape_on_windows() {
        use std::os::windows::fs::symlink_file;

        let ws = temp_ws("win-dangling-link");
        let outside =
            std::env::temp_dir().join(format!("phi-win-dangling-{}", uuid::Uuid::new_v4()));
        let link = ws.join("link.txt");
        if symlink_file(&outside, &link).is_err() {
            return;
        }

        let sandbox = FsSandboxPlugin;
        assert!(
            sandbox.resolve_path(&ws, "link.txt").is_err(),
            "a dangling symlink can point outside the workspace"
        );
    }
}

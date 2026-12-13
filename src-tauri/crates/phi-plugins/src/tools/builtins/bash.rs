use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::tool_definition::{optional_u64, tool};
use crate::tools::api::{SideEffect, ToolCapability, ToolDefinition, ToolOutput};
use crate::tools::sandbox::FsSandboxPlugin;

const DEFAULT_TIMEOUT_MS: u64 = 120_000;
const MAX_TIMEOUT_MS: u64 = 600_000;

pub(crate) fn definition() -> ToolDefinition {
    let mut definition = tool(
        "Bash",
        "Run a shell command with the workspace as the working directory. On Windows commands run through Git Bash. Read-only and project verification commands run without approval; other commands require human approval, so state why you need them. Set run_in_background=true for long-running processes (dev servers, watchers) and read output with BashOutput. Returns stdout, stderr and the exit code for foreground commands.",
        json!({
            "command": { "type": "string", "description": "The command to execute" },
            "description": { "type": "string", "description": "Clear, short description of what the command does" },
            "timeout": { "type": "integer", "description": "Timeout in milliseconds for foreground commands; default 120000, min 1000, max 600000" },
            "run_in_background": { "type": "boolean", "description": "Start the command without waiting; returns a shell id for BashOutput/KillShell" }
        }),
        vec!["command"],
        SideEffect::Irreversible,
        vec![ToolCapability::Shell],
    );
    if cfg!(target_os = "android") {
        definition.description.push_str(
            " On Android this runs in the app's private Alpine Linux runtime using BusyBox sh. Install missing tools with apk add --no-cache (for example bash, git, python3, nodejs, npm, build-base). Packages and workspace files persist between calls; shell variables and cd do not. The workspace is also mounted at /workspace. This is a non-interactive shell; use flags that avoid prompts.",
        );
    }
    definition
}

pub(crate) async fn run(
    sandbox: &FsSandboxPlugin,
    args: &Value,
    workspace: &Path,
    owner: &str,
    cancel: CancellationToken,
) -> Result<ToolOutput, String> {
    let command = args
        .get("command")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    if command.trim().is_empty() {
        return Ok(ToolOutput {
            content: "Command is empty".to_string(),
            is_error: true,
            images: Vec::new(),
        });
    }
    if args
        .get("run_in_background")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return match sandbox.spawn_background(workspace, &command, owner).await {
            Ok(shell_id) => Ok(ToolOutput {
                content: format!(
                    "Command running in background with ID: {shell_id}. Use BashOutput to read its output, or KillShell to stop it."
                ),
                is_error: false,
                images: Vec::new(),
            }),
            Err(error) => Ok(ToolOutput {
                content: format!("Failed to start background command: {error}"),
                is_error: true,
                images: Vec::new(),
            }),
        };
    }
    let timeout_ms = optional_u64(args, "timeout")?
        .unwrap_or(DEFAULT_TIMEOUT_MS)
        .clamp(1_000, MAX_TIMEOUT_MS);
    let timeout_secs = timeout_ms.div_ceil(1_000);

    match sandbox
        .exec(
            workspace,
            &command,
            Duration::from_millis(timeout_ms),
            cancel,
        )
        .await
    {
        Ok(output) => {
            let mut header = String::new();
            if output.timed_out {
                header.push_str(&format!(
                    "(command timed out after {timeout_secs}s; terminated)\n"
                ));
            }
            if output.stdout_truncated {
                header.push_str("(stdout truncated at 1 MB; the rest was discarded)\n");
            }
            if output.stderr_truncated {
                header.push_str("(stderr truncated at 1 MB; the rest was discarded)\n");
            }
            header.push_str(&match output.exit_code {
                Some(code) => format!("exit code: {code}\n"),
                None => "exit code: unknown (terminated by signal)\n".to_string(),
            });

            let cap = super::output_cap("Bash");
            let stdout_budget = cap * 6 / 10;
            let stdout = clip_stream("stdout", output.stdout.trim_end(), stdout_budget);
            let used = header.chars().count()
                + "--- stdout ---\n".chars().count()
                + stdout.chars().count()
                + "\n--- stderr ---\n".chars().count();
            let stderr = clip_stream("stderr", output.stderr.trim_end(), cap.saturating_sub(used));

            let text = format!("{header}--- stdout ---\n{stdout}\n--- stderr ---\n{stderr}");
            Ok(ToolOutput {
                content: text,
                is_error: output.exit_code != Some(0),
                images: Vec::new(),
            })
        }
        Err(error) if error == "cancelled" => Err(error),
        Err(error) => Ok(ToolOutput {
            content: format!("Command execution failed: {error}"),
            is_error: true,
            images: Vec::new(),
        }),
    }
}

fn clip_stream(label: &str, text: &str, budget: usize) -> String {
    let total = text.chars().count();
    if total <= budget {
        return text.to_string();
    }
    let mut keep = budget;
    loop {
        let omitted = total - keep;
        let marker_chars = format!("\n({label} truncated; {omitted} chars omitted)")
            .chars()
            .count();
        let next = budget.saturating_sub(marker_chars);
        if next == keep {
            break;
        }
        keep = next;
    }
    let mut out: String = text.chars().take(keep).collect();
    out.push_str(&format!(
        "\n({label} truncated; {} chars omitted)",
        total - keep
    ));
    out
}

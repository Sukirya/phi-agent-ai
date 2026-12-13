use std::time::Duration;

use regex::Regex;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use phi_contracts::ports::{SandboxPort, SideEffect, ToolCapability, ToolDefinition};

use super::tool_definition::{optional_bool, optional_u64, tool};

const INITIAL_GRACE_MS: u64 = 200;
const BLOCK_POLL_INTERVAL_MS: u64 = 100;
const DEFAULT_BLOCK_TIMEOUT_MS: u64 = 30_000;
const MIN_BLOCK_TIMEOUT_MS: u64 = 1_000;
const MAX_BLOCK_TIMEOUT_MS: u64 = 600_000;

pub(crate) fn bash_output_definition() -> ToolDefinition {
    tool(
        "BashOutput",
        "Read new output from a background shell started by Bash with run_in_background=true. Returns the output produced since the previous call and whether the shell is still running. Poll repeatedly while a long-running command produces output, or set block=true to wait for new output or shell exit. A filter consumes unmatched lines: they are not returned and will not reappear in later unfiltered polls.",
        json!({
            "bash_id": { "type": "string", "description": "Shell id returned by Bash" },
            "filter": { "type": "string", "description": "Optional regular expression; only matching output lines are returned. Applied to each poll, so unmatched lines are consumed and will not reappear in later unfiltered polls" },
            "block": { "type": "boolean", "description": "Wait until new output is available or the shell exits, instead of returning immediately; default false" },
            "timeout": { "type": "integer", "description": "When block is true, the maximum wait in milliseconds; default 30000, max 600000" }
        }),
        vec!["bash_id"],
        SideEffect::None,
        vec![ToolCapability::ShellManage],
    )
}

pub(crate) fn kill_shell_definition() -> ToolDefinition {
    tool(
        "KillShell",
        "Stop a background shell started by Bash with run_in_background=true, terminating its process tree.",
        json!({
            "shell_id": { "type": "string", "description": "Shell id returned by Bash" }
        }),
        vec!["shell_id"],
        SideEffect::Reversible,
        vec![ToolCapability::ShellManage],
    )
}

pub(crate) async fn bash_output(
    sandbox: &dyn SandboxPort,
    args: &Value,
    owner: &str,
    cancel: &CancellationToken,
) -> Result<String, String> {
    let shell_id = args
        .get("bash_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "Missing bash_id argument".to_string())?;
    let filter = match args
        .get("filter")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(pattern) => {
            Some(Regex::new(pattern).map_err(|error| format!("Invalid filter regex: {error}"))?)
        }
        None => None,
    };
    let block = optional_bool(args, "block")?.unwrap_or(false);
    let timeout_ms = block_timeout_ms(optional_u64(args, "timeout")?);

    let mut output = sandbox.background_output(shell_id, owner).await?;
    let mut wait_cancelled = false;
    if output.running && output.stdout.is_empty() && output.stderr.is_empty() {
        if block {
            let deadline = tokio::time::Instant::now() + Duration::from_millis(timeout_ms);
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => {
                        wait_cancelled = true;
                        break;
                    }
                    _ = tokio::time::sleep(Duration::from_millis(BLOCK_POLL_INTERVAL_MS)) => {}
                }
                let next = sandbox.background_output(shell_id, owner).await?;
                output.stdout.push_str(&next.stdout);
                output.stderr.push_str(&next.stderr);
                output.running = next.running;
                output.exit_code = next.exit_code;
                let has_output = !output.stdout.is_empty() || !output.stderr.is_empty();
                if has_output || !output.running || tokio::time::Instant::now() >= deadline {
                    break;
                }
            }
        } else {
            tokio::time::sleep(Duration::from_millis(INITIAL_GRACE_MS)).await;
            let next = sandbox.background_output(shell_id, owner).await?;
            output.stdout.push_str(&next.stdout);
            output.stderr.push_str(&next.stderr);
            output.running = next.running;
            output.exit_code = next.exit_code;
        }
    }
    let stdout = filter_output(&output.stdout, filter.as_ref());
    let stderr = filter_output(&output.stderr, filter.as_ref());
    let status = if output.running {
        "running".to_string()
    } else {
        match output.exit_code {
            Some(code) => format!("exited (exit code {code})"),
            None => "exited (terminated by signal)".to_string(),
        }
    };
    let mut rendered = format!(
        "shell {shell_id}: {status}\n--- stdout ---\n{}\n--- stderr ---\n{}",
        stdout.trim_end(),
        stderr.trim_end()
    );
    if wait_cancelled {
        rendered.push_str("\n(wait cancelled)");
    }
    Ok(rendered)
}

fn block_timeout_ms(requested: Option<u64>) -> u64 {
    requested
        .unwrap_or(DEFAULT_BLOCK_TIMEOUT_MS)
        .clamp(MIN_BLOCK_TIMEOUT_MS, MAX_BLOCK_TIMEOUT_MS)
}

pub(crate) async fn kill_shell(
    sandbox: &dyn SandboxPort,
    args: &Value,
    owner: &str,
) -> Result<String, String> {
    let shell_id = args
        .get("shell_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "Missing shell_id argument".to_string())?;
    if sandbox.kill_background(shell_id, owner).await? {
        Ok(format!("Killed shell {shell_id}."))
    } else {
        Err(format!("Unknown or already exited shell: {shell_id}"))
    }
}

fn filter_output(text: &str, filter: Option<&Regex>) -> String {
    match filter {
        Some(regex) => text
            .lines()
            .filter(|line| regex.is_match(line))
            .collect::<Vec<_>>()
            .join("\n"),
        None => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_timeout_defaults_and_clamps() {
        assert_eq!(block_timeout_ms(None), DEFAULT_BLOCK_TIMEOUT_MS);
        assert_eq!(block_timeout_ms(Some(500)), MIN_BLOCK_TIMEOUT_MS);
        assert_eq!(block_timeout_ms(Some(60_000)), 60_000);
        assert_eq!(block_timeout_ms(Some(900_000)), MAX_BLOCK_TIMEOUT_MS);
    }
}

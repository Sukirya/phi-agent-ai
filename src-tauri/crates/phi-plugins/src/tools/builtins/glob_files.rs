use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::tools::api::{SideEffect, ToolCapability, ToolDefinition};
use phi_domain::contracts::util::workspace_relative;

use super::pattern;
use super::tool_definition::tool;
use super::walk;
use crate::tools::sandbox::FsSandboxPlugin;

const MAX_RESULTS: usize = 100;

pub(crate) fn definition() -> ToolDefinition {
    tool(
        "Glob",
        "Fast file pattern matching. Provide a glob pattern such as \"**/*.rs\" or \"src/**/*.{ts,tsx}\". Returns matching file paths sorted by modification time (newest first), capped at 100. Skips VCS, dependency and build directories.",
        json!({
            "pattern": { "type": "string", "description": "Glob pattern to match against file paths, e.g. \"**/*.js\", \"src/**/*.ts\", \"**/*.{json,yaml}\"" },
            "path": { "type": "string", "description": "Directory to search in, relative to the workspace root; default \".\"" }
        }),
        vec!["pattern"],
        SideEffect::None,
        vec![ToolCapability::WorkspaceRead],
    )
}

pub(crate) fn run(
    args: &Value,
    workspace: &Path,
    sandbox: &FsSandboxPlugin,
    cancel: &CancellationToken,
) -> Result<String, String> {
    let pattern_text = args
        .get("pattern")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "Missing pattern argument".to_string())?;
    let requested = args.get("path").and_then(Value::as_str).unwrap_or(".");
    let requested = workspace_relative(workspace, requested);
    let base = sandbox.resolve_path(workspace, &requested)?;
    if !base.is_dir() {
        return Err(format!("Not a directory: {requested}"));
    }
    let root = sandbox.resolve_path(workspace, ".")?;

    let patterns = pattern::compile(pattern_text);
    if patterns.is_empty() {
        return Err(format!("Invalid glob pattern: {pattern_text}"));
    }

    let (files, walk_truncated) = walk::walk_files(&base, cancel)?;
    let mut matches: Vec<(SystemTime, String)> = Vec::new();
    for file in files {
        let Ok(matching_path) = file.strip_prefix(&base) else {
            continue;
        };
        if !pattern::matches_any(&patterns, &pattern::slash_path(matching_path)) {
            continue;
        }
        let display = file.strip_prefix(&root).unwrap_or(&file);
        let modified = fs::metadata(&file)
            .and_then(|meta| meta.modified())
            .unwrap_or(UNIX_EPOCH);
        matches.push((modified, pattern::slash_path(display)));
    }

    if matches.is_empty() {
        return Ok("No files found".to_string());
    }
    matches.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let total = matches.len();
    let mut out = matches
        .into_iter()
        .take(MAX_RESULTS)
        .map(|(_, path)| path)
        .collect::<Vec<_>>()
        .join("\n");
    if total > MAX_RESULTS {
        out.push('\n');
        out.push_str(&format!(
            "… ({total} matches; showing the {MAX_RESULTS} most recently modified)"
        ));
    }
    if walk_truncated {
        out.push('\n');
        out.push_str(&format!(
            "… (stopped scanning after {} entries)",
            walk::MAX_ENTRIES
        ));
    }
    Ok(out)
}

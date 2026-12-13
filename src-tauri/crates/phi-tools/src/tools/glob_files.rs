use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use phi_contracts::ports::{SandboxPort, SideEffect, ToolCapability, ToolDefinition};
use phi_contracts::util::workspace_relative;

use super::pattern;
use super::tool_definition::tool;
use super::walk;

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
    sandbox: &dyn SandboxPort,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sandbox::FsSandboxPlugin;
    use std::path::PathBuf;

    fn workspace(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("phi-glob-{name}-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(dir.join("src/nested")).unwrap();
        fs::create_dir_all(dir.join("docs")).unwrap();
        fs::create_dir_all(dir.join("node_modules/pkg")).unwrap();
        fs::write(dir.join("src/main.rs"), "").unwrap();
        fs::write(dir.join("src/nested/lib.rs"), "").unwrap();
        fs::write(dir.join("src/app.tsx"), "").unwrap();
        fs::write(dir.join("docs/readme.md"), "").unwrap();
        fs::write(dir.join("node_modules/pkg/index.js"), "").unwrap();
        dir
    }

    fn run_glob(ws: &Path, args: Value) -> String {
        run(&args, ws, &FsSandboxPlugin, &CancellationToken::new()).unwrap()
    }

    #[test]
    fn matches_nested_rust_files() {
        let ws = workspace("rust");
        let out = run_glob(&ws, json!({ "pattern": "**/*.rs" }));
        let lines: Vec<&str> = out.lines().collect();
        assert!(lines.contains(&"src/main.rs"), "{out}");
        assert!(lines.contains(&"src/nested/lib.rs"), "{out}");
        assert!(!out.contains("node_modules"));
        fs::remove_dir_all(ws).unwrap();
    }

    #[test]
    fn brace_patterns_and_search_root() {
        let ws = workspace("braces");
        let out = run_glob(&ws, json!({ "pattern": "**/*.{ts,tsx}", "path": "src" }));
        assert!(out.contains("src/app.tsx"), "{out}");
        assert!(!out.contains("readme.md"), "{out}");
        fs::remove_dir_all(ws).unwrap();
    }

    #[test]
    fn no_matches_reports_honestly() {
        let ws = workspace("none");
        let out = run_glob(&ws, json!({ "pattern": "**/*.go" }));
        assert_eq!(out, "No files found");
        fs::remove_dir_all(ws).unwrap();
    }
}

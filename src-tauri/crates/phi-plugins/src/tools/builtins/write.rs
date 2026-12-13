use std::fs;
use std::path::Path;

use serde_json::{Value, json};

use crate::tools::api::{SideEffect, ToolCapability, ToolDefinition};
use phi_domain::contracts::util::workspace_relative;

use super::backup;
use super::read;
use super::tool_definition::tool;
use crate::tools::sandbox::FsSandboxPlugin;

pub(crate) fn definition() -> ToolDefinition {
    tool(
        "Write",
        "Write a file inside the workspace, creating parent directories as needed. Writing over an existing file replaces it; the previous content is backed up automatically. Prefer Edit for targeted changes to an existing file.",
        json!({
            "file_path": { "type": "string", "description": "Path to the file, relative to the workspace root (an absolute path inside the workspace is also accepted)" },
            "content": { "type": "string", "description": "Full new file content" }
        }),
        vec!["file_path", "content"],
        SideEffect::Reversible,
        vec![ToolCapability::WorkspaceWrite],
    )
}

pub(crate) fn run(
    args: &Value,
    workspace: &Path,
    sandbox: &FsSandboxPlugin,
    backup_dir: &Path,
) -> Result<String, String> {
    let requested = args
        .get("file_path")
        .and_then(Value::as_str)
        .ok_or_else(|| "Missing file_path argument".to_string())?;
    let content = args
        .get("content")
        .and_then(Value::as_str)
        .ok_or_else(|| "Missing content argument".to_string())?;
    if content.len() as u64 > read::MAX_FILE_BYTES {
        return Err("Content is too large (>2 MB)".to_string());
    }

    let requested = workspace_relative(workspace, requested);
    let path = sandbox.resolve_path(workspace, &requested)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("Failed to create directory: {error}"))?;
    }

    let previous = if path.exists() {
        let bytes =
            fs::read(&path).map_err(|error| format!("Failed to read previous content: {error}"))?;
        Some(backup::save(backup_dir, &requested, &bytes)?)
    } else {
        None
    };

    fs::write(&path, content.as_bytes()).map_err(|error| format!("Write failed: {error}"))?;

    let mut message = if previous.is_some() {
        format!("The file {requested} has been updated.")
    } else {
        format!("File created successfully at: {requested}")
    };
    if let Some(backup_path) = previous {
        message.push(' ');
        message.push_str(&format!(
            "Previous content backed up to {}",
            backup_path.display()
        ));
    }
    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::sandbox::FsSandboxPlugin;
    use std::path::PathBuf;

    fn root(name: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("phi-write-{name}-{}", uuid::Uuid::new_v4()));
        let backups = dir.join("backups");
        fs::create_dir_all(dir.join("workspace")).unwrap();
        fs::create_dir_all(&backups).unwrap();
        (dir, backups)
    }

    #[test]
    fn creates_parent_directories_and_new_files() {
        let (dir, backups) = root("create");
        let ws = dir.join("workspace");
        let out = run(
            &json!({ "file_path": "docs/notes/readme.md", "content": "# hi\n" }),
            &ws,
            &FsSandboxPlugin,
            &backups,
        )
        .unwrap();
        assert!(out.contains("File created successfully"));
        assert_eq!(
            fs::read_to_string(ws.join("docs/notes/readme.md")).unwrap(),
            "# hi\n"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn overwrites_back_up_previous_content() {
        let (dir, backups) = root("overwrite");
        let ws = dir.join("workspace");
        fs::write(ws.join("a.txt"), "old").unwrap();
        let out = run(
            &json!({ "file_path": "a.txt", "content": "new" }),
            &ws,
            &FsSandboxPlugin,
            &backups,
        )
        .unwrap();
        assert!(out.contains("has been updated"));
        assert!(out.contains("Previous content backed up"));
        assert_eq!(fs::read_to_string(ws.join("a.txt")).unwrap(), "new");
        let backups: Vec<_> = fs::read_dir(&backups).unwrap().flatten().collect();
        assert_eq!(backups.len(), 1);
        assert_eq!(fs::read_to_string(backups[0].path()).unwrap(), "old");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rejects_paths_outside_the_workspace() {
        let (dir, backups) = root("escape");
        let ws = dir.join("workspace");
        let error = run(
            &json!({ "file_path": "../outside.txt", "content": "x" }),
            &ws,
            &FsSandboxPlugin,
            &backups,
        )
        .unwrap_err();
        assert!(error.contains("Access outside the workspace is denied"));
        fs::remove_dir_all(dir).unwrap();
    }
}

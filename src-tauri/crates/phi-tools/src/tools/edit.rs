use std::fs;
use std::path::Path;

use serde_json::{Value, json};

use phi_contracts::ports::{SandboxPort, SideEffect, ToolCapability, ToolDefinition};
use phi_contracts::util::workspace_relative;

use super::backup;
use super::read;
use super::tool_definition::tool;

const SNIPPET_CONTEXT_LINES: usize = 3;

pub(crate) fn definition() -> ToolDefinition {
    tool(
        "Edit",
        "Perform an exact string replacement in a file. old_string must match the file content exactly and must be unique in the file unless replace_all is true; include enough surrounding context to identify the intended spot. The previous content is backed up automatically. Use Write to create new files or rewrite an entire file.",
        json!({
            "file_path": { "type": "string", "description": "Path to the file, relative to the workspace root (an absolute path inside the workspace is also accepted)" },
            "old_string": { "type": "string", "description": "Exact text to replace; must appear exactly once unless replace_all is set" },
            "new_string": { "type": "string", "description": "Replacement text; must differ from old_string" },
            "replace_all": { "type": "boolean", "description": "Replace every occurrence, default false" }
        }),
        vec!["file_path", "old_string", "new_string"],
        SideEffect::Reversible,
        vec![ToolCapability::WorkspaceWrite],
    )
}

pub(crate) fn run(
    args: &Value,
    workspace: &Path,
    sandbox: &dyn SandboxPort,
    backup_dir: &Path,
) -> Result<String, String> {
    let requested = args
        .get("file_path")
        .and_then(Value::as_str)
        .ok_or_else(|| "Missing file_path argument".to_string())?;
    let old_string = args
        .get("old_string")
        .and_then(Value::as_str)
        .ok_or_else(|| "Missing old_string argument".to_string())?;
    let new_string = args
        .get("new_string")
        .and_then(Value::as_str)
        .ok_or_else(|| "Missing new_string argument".to_string())?;
    let replace_all = args
        .get("replace_all")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    if old_string.is_empty() {
        return Err("old_string must not be empty".to_string());
    }
    if old_string == new_string {
        return Err("old_string and new_string are identical".to_string());
    }

    let requested = workspace_relative(workspace, requested);
    let path = sandbox.resolve_path(workspace, &requested)?;
    if !path.is_file() {
        return Err(format!("File not found: {requested}"));
    }
    let bytes = read::load(&path)?;
    let content = String::from_utf8(bytes).map_err(|_| {
        "File is not valid UTF-8; refusing to edit it as text. Convert the file to UTF-8 first."
            .to_string()
    })?;

    let occurrences = content.matches(old_string).count();
    if occurrences == 0 {
        return Err(format!("old_string was not found in {requested}"));
    }
    if occurrences > 1 && !replace_all {
        return Err(format!(
            "old_string appears {occurrences} times in {requested}; provide more context to make it unique, or set replace_all=true"
        ));
    }

    let first_match = content.find(old_string).unwrap_or(0);
    let first_line = content[..first_match].matches('\n').count() + 1;
    let updated = if replace_all {
        content.replace(old_string, new_string)
    } else {
        content.replacen(old_string, new_string, 1)
    };

    backup::save(backup_dir, &requested, content.as_bytes())?;
    fs::write(&path, updated.as_bytes()).map_err(|error| format!("Write failed: {error}"))?;

    let mut message = if replace_all {
        format!(
            "The file {requested} has been updated; all {occurrences} occurrences were replaced.\n"
        )
    } else {
        format!("The file {requested} has been updated.\n")
    };
    message.push_str("Here's the result of running `cat -n` on a snippet of the edited file:\n");
    message.push_str(&snippet(&updated, first_line));
    Ok(message)
}

fn snippet(content: &str, line: usize) -> String {
    let lines: Vec<&str> = content.lines().collect();
    let start = line.saturating_sub(SNIPPET_CONTEXT_LINES + 1);
    let end = (line + SNIPPET_CONTEXT_LINES).min(lines.len());
    let mut out = String::new();
    for (index, text) in lines[start..end].iter().enumerate() {
        out.push_str(&format!("{:>6}\t{}\n", start + index + 1, text));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sandbox::FsSandboxPlugin;
    use std::path::PathBuf;

    fn root(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("phi-edit-{name}-{}", uuid::Uuid::new_v4()));
        let ws = dir.join("workspace");
        let backups = dir.join("backups");
        fs::create_dir_all(&ws).unwrap();
        fs::create_dir_all(&backups).unwrap();
        (dir, ws, backups)
    }

    #[test]
    fn replaces_a_unique_string() {
        let (dir, ws, backups) = root("unique");
        fs::write(ws.join("a.txt"), "alpha\nbeta\ngamma\n").unwrap();
        let out = run(
            &json!({ "file_path": "a.txt", "old_string": "beta", "new_string": "BETA" }),
            &ws,
            &FsSandboxPlugin,
            &backups,
        )
        .unwrap();
        assert!(out.contains("The file a.txt has been updated."));
        assert!(out.contains("     2\tBETA"));
        assert_eq!(
            fs::read_to_string(ws.join("a.txt")).unwrap(),
            "alpha\nBETA\ngamma\n"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn requires_a_unique_match_without_replace_all() {
        let (dir, ws, backups) = root("ambiguous");
        fs::write(ws.join("a.txt"), "x x").unwrap();
        let error = run(
            &json!({ "file_path": "a.txt", "old_string": "x", "new_string": "y" }),
            &ws,
            &FsSandboxPlugin,
            &backups,
        )
        .unwrap_err();
        assert!(error.contains("appears 2 times"));
        assert_eq!(fs::read_to_string(ws.join("a.txt")).unwrap(), "x x");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn replace_all_updates_every_occurrence() {
        let (dir, ws, backups) = root("all");
        fs::write(ws.join("a.txt"), "x x x").unwrap();
        let out = run(
            &json!({
                "file_path": "a.txt",
                "old_string": "x",
                "new_string": "y",
                "replace_all": true
            }),
            &ws,
            &FsSandboxPlugin,
            &backups,
        )
        .unwrap();
        assert!(out.contains("all 3 occurrences were replaced"));
        assert_eq!(fs::read_to_string(ws.join("a.txt")).unwrap(), "y y y");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn missing_old_string_fails_without_writing() {
        let (dir, ws, backups) = root("missing");
        fs::write(ws.join("a.txt"), "alpha").unwrap();
        let error = run(
            &json!({ "file_path": "a.txt", "old_string": "nope", "new_string": "y" }),
            &ws,
            &FsSandboxPlugin,
            &backups,
        )
        .unwrap_err();
        assert!(error.contains("was not found"));
        assert_eq!(fs::read_to_string(ws.join("a.txt")).unwrap(), "alpha");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn refuses_non_utf8_files_without_writing() {
        let (dir, ws, backups) = root("non-utf8");
        let original: &[u8] = b"\xd6\xd0\xce\xc4\nASCII\n";
        fs::write(ws.join("gbk.txt"), original).unwrap();
        let error = run(
            &json!({ "file_path": "gbk.txt", "old_string": "ASCII", "new_string": "X" }),
            &ws,
            &FsSandboxPlugin,
            &backups,
        )
        .unwrap_err();
        assert!(error.contains("not valid UTF-8"), "{error}");
        assert_eq!(fs::read(ws.join("gbk.txt")).unwrap(), original);
        assert_eq!(
            fs::read_dir(&backups).unwrap().count(),
            0,
            "a refused edit must not write a backup"
        );
        fs::remove_dir_all(dir).unwrap();
    }
}

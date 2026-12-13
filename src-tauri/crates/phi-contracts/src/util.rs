use std::path::Path;

use serde_json::Value;
use sha2::{Digest, Sha256};

fn canonical_json(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (i, key) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&serde_json::to_string(key).unwrap_or_default());
                out.push(':');
                canonical_json(&map[*key], out);
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                canonical_json(item, out);
            }
            out.push(']');
        }
        _ => out.push_str(&serde_json::to_string(value).unwrap_or_default()),
    }
}

#[derive(Clone, Debug)]
pub struct ResourceIdentity {
    pub requested: String,
    pub resolved: String,
    pub kind: &'static str,
    pub content_hash: Option<String>,
}

pub fn resource_kind(path: &Path) -> &'static str {
    if path.is_file() {
        "file"
    } else if path.is_dir() {
        "dir"
    } else {
        "missing"
    }
}

pub fn resource_fingerprint(path: &Path) -> (&'static str, Option<String>) {
    if path.is_file() {
        match std::fs::read(path) {
            Ok(bytes) => ("file", Some(hex::encode(Sha256::digest(&bytes)))),
            Err(_) => ("unreadable", None),
        }
    } else if path.is_dir() {
        ("dir", None)
    } else {
        ("missing", None)
    }
}

pub fn resource_identity(path: &Path, hash_contents: bool) -> (&'static str, Option<String>) {
    if hash_contents {
        resource_fingerprint(path)
    } else {
        (resource_kind(path), None)
    }
}

pub fn action_digest(
    tool_id: &str,
    args: &Value,
    workspace: &Path,
    resources: &[ResourceIdentity],
) -> String {
    let mut canonical = String::new();
    canonical_json(args, &mut canonical);
    let workspace = workspace
        .canonicalize()
        .unwrap_or_else(|_| workspace.to_path_buf());
    let mut resource_text = String::new();
    for resource in resources {
        resource_text.push_str(&format!(
            "{}|{}|{}|{}\n",
            resource.requested,
            resource.resolved,
            resource.kind,
            resource.content_hash.as_deref().unwrap_or("-")
        ));
    }
    let payload = format!(
        "tool={tool_id}|workspace={}|args={canonical}|resources={resource_text}",
        workspace.to_string_lossy()
    );
    let hash = Sha256::digest(payload.as_bytes());
    hex::encode(hash)
}

pub fn workspace_relative(workspace: &Path, requested: &str) -> String {
    let requested = requested.trim();
    let path = Path::new(requested);
    if !path.is_absolute() {
        return requested.to_string();
    }
    let Ok(workspace) = workspace.canonicalize() else {
        return requested.to_string();
    };
    if let Ok(relative) = path.strip_prefix(&workspace) {
        return relative.to_string_lossy().to_string();
    }
    if let Ok(canonical) = path.canonicalize() {
        if let Ok(relative) = canonical.strip_prefix(&workspace) {
            return relative.to_string_lossy().to_string();
        }
    }
    requested.to_string()
}

pub fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars).collect();
    out.push('\n');
    out.push_str("… (truncated)");
    out
}

pub fn args_preview(tool_id: &str, args: &Value) -> Value {
    if tool_id == "Bash" {
        return args.clone();
    }
    let text = serde_json::to_string(args).unwrap_or_default();
    if text.chars().count() <= 2000 {
        args.clone()
    } else {
        Value::String(truncate_chars(&text, 2000))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;

    #[test]
    fn shell_command_preview_is_never_truncated() {
        let command = "x".repeat(4000);
        let preview = args_preview("Bash", &json!({ "command": command }));
        assert_eq!(preview["command"].as_str().unwrap().chars().count(), 4000);
    }

    #[test]
    fn file_content_preview_is_truncated() {
        let content = "x".repeat(4000);
        let preview = args_preview(
            "Write",
            &json!({ "file_path": "a.txt", "content": content }),
        );
        assert!(preview.is_string());
    }

    #[test]
    fn workspace_relative_passes_relative_paths_through() {
        let ws = PathBuf::from("C:/workspace");
        assert_eq!(workspace_relative(&ws, "src/main.rs"), "src/main.rs");
        assert_eq!(workspace_relative(&ws, " ../a.txt "), "../a.txt");
    }

    #[test]
    fn workspace_relative_strips_an_absolute_path_inside_the_workspace() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("phi-util-{unique}"));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/main.rs"), "").unwrap();
        let absolute = dir.join("src/main.rs");
        let relative = workspace_relative(&dir, &absolute.to_string_lossy());
        assert_eq!(relative.replace('\\', "/"), "src/main.rs");
        let outside = std::env::temp_dir().join("outside.txt");
        assert_eq!(
            workspace_relative(&dir, &outside.to_string_lossy()),
            outside.to_string_lossy()
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn digest_is_stable_for_key_order() {
        let ws = PathBuf::from("C:/workspace");
        let a = action_digest(
            "Write",
            &json!({"file_path":"a.txt","content":"x"}),
            &ws,
            &[],
        );
        let b = action_digest(
            "Write",
            &json!({"content":"x","file_path":"a.txt"}),
            &ws,
            &[],
        );
        assert_eq!(a, b);
    }

    #[test]
    fn digest_changes_with_args() {
        let ws = PathBuf::from("C:/workspace");
        let a = action_digest(
            "Write",
            &json!({"file_path":"a.txt","content":"x"}),
            &ws,
            &[],
        );
        let b = action_digest(
            "Write",
            &json!({"file_path":"a.txt","content":"y"}),
            &ws,
            &[],
        );
        assert_ne!(a, b);
    }

    #[test]
    fn digest_changes_when_resource_content_changes() {
        let ws = PathBuf::from("C:/workspace");
        let args = json!({"file_path":"a.txt","content":"x"});
        let before = action_digest(
            "Write",
            &args,
            &ws,
            &[ResourceIdentity {
                requested: "a.txt".to_string(),
                resolved: "C:/workspace/a.txt".to_string(),
                kind: "file",
                content_hash: Some("aaa".to_string()),
            }],
        );
        let after = action_digest(
            "Write",
            &args,
            &ws,
            &[ResourceIdentity {
                requested: "a.txt".to_string(),
                resolved: "C:/workspace/a.txt".to_string(),
                kind: "file",
                content_hash: Some("bbb".to_string()),
            }],
        );
        assert_ne!(before, after);
    }
}

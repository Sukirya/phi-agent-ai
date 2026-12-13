//! Plugin package assets.
//!
//! Built-in packages are compiled into the binary so desktop, headless and
//! mobile all ship the same official plugins without a resource path lookup.
//! Third-party packages are ordinary directories under `<data-dir>/plugins`.
//! Every read is confined to the package directory; `..`, absolute paths and
//! symlink escapes are rejected.

use std::path::{Component, Path, PathBuf};

use super::PluginEntry;
use super::PluginSource;

pub struct BuiltinPlugin {
    pub manifest: &'static str,
    /// `(relative path, UTF-8 content)`. Binary assets are not defined by the
    /// built-in set yet; a plugin UI can inline data URLs.
    pub files: &'static [(&'static str, &'static str)],
}

/// Official plugins shipped with the application. Each one is a normal
/// package: the host has no privileged path for them.
pub static BUILTIN_PLUGINS: &[BuiltinPlugin] = &[BuiltinPlugin {
    manifest: include_str!("../../../../resources/plugins/phi.inline-ui/plugin.json"),
    files: &[
        (
            "prompt.md",
            include_str!("../../../../resources/plugins/phi.inline-ui/prompt.md"),
        ),
        (
            "skills/inline-ui/SKILL.md",
            include_str!("../../../../resources/plugins/phi.inline-ui/skills/inline-ui/SKILL.md"),
        ),
        (
            "ui.css",
            include_str!("../../../../resources/plugins/phi.inline-ui/ui.css"),
        ),
    ],
}];

/// Reject a relative path that could escape the package directory.
pub fn safe_relative(path: &str) -> Result<PathBuf, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Path is empty".to_string());
    }
    if trimmed.contains('\0') {
        return Err("Path contains a NUL byte".to_string());
    }
    let candidate = Path::new(trimmed);
    if candidate.is_absolute() {
        return Err("Path must be relative to the plugin package".to_string());
    }
    let mut safe = PathBuf::new();
    for component in candidate.components() {
        match component {
            Component::Normal(part) => safe.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err("Path must stay inside the plugin package".to_string());
            }
        }
    }
    if safe.as_os_str().is_empty() {
        return Err("Path is empty".to_string());
    }
    Ok(safe)
}

/// Read a UTF-8 asset from the package.
pub fn read_text(entry: &PluginEntry, relative: &str) -> Result<String, String> {
    let bytes = read_bytes(entry, relative)?;
    String::from_utf8(bytes).map_err(|_| format!("{relative} is not valid UTF-8"))
}

pub fn read_bytes(entry: &PluginEntry, relative: &str) -> Result<Vec<u8>, String> {
    let safe = safe_relative(relative)?;
    match &entry.source {
        PluginSource::Builtin(index) => {
            let builtin = BUILTIN_PLUGINS
                .get(*index)
                .ok_or_else(|| "Built-in plugin is not registered".to_string())?;
            let key = safe.to_string_lossy().replace('\\', "/");
            builtin
                .files
                .iter()
                .find(|(path, _)| *path == key)
                .map(|(_, content)| content.as_bytes().to_vec())
                .ok_or_else(|| format!("Plugin asset not found: {key}"))
        }
        PluginSource::User(base) => {
            let candidate = base.join(&safe);
            let canonical = candidate
                .canonicalize()
                .map_err(|error| format!("Plugin asset not found: {error}"))?;
            let root = base
                .canonicalize()
                .map_err(|error| format!("Plugin directory is unavailable: {error}"))?;
            if !canonical.starts_with(&root) {
                return Err("Plugin asset escapes the package directory".to_string());
            }
            std::fs::read(&canonical)
                .map_err(|error| format!("Failed to read plugin asset: {error}"))
        }
    }
}

/// Read a UTF-8 asset from a package before a `PluginEntry` exists (manifest
/// load). Same confinement rules as [`read_text`].
pub fn read_source_text(source: &PluginSource, relative: &str) -> Result<String, String> {
    let safe = safe_relative(relative)?;
    match source {
        PluginSource::Builtin(index) => {
            let builtin = BUILTIN_PLUGINS
                .get(*index)
                .ok_or_else(|| "Built-in plugin is not registered".to_string())?;
            let key = safe.to_string_lossy().replace('\\', "/");
            builtin
                .files
                .iter()
                .find(|(path, _)| *path == key)
                .map(|(_, content)| content.to_string())
                .ok_or_else(|| format!("Plugin asset not found: {key}"))
        }
        PluginSource::User(base) => {
            let candidate = base.join(&safe);
            let canonical = candidate
                .canonicalize()
                .map_err(|error| format!("Plugin asset not found: {error}"))?;
            let root = base
                .canonicalize()
                .map_err(|error| format!("Plugin directory is unavailable: {error}"))?;
            if !canonical.starts_with(&root) {
                return Err("Plugin asset escapes the package directory".to_string());
            }
            std::fs::read_to_string(&canonical)
                .map_err(|error| format!("Failed to read plugin asset: {error}"))
        }
    }
}

/// True when the package contains the asset (without reading its bytes).
pub fn exists(entry: &PluginEntry, relative: &str) -> bool {
    read_bytes(entry, relative).is_ok()
}

/// Recursively copy a package directory. Used by install and update.
pub fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to)
        .map_err(|error| format!("Failed to create {}: {error}", to.display()))?;
    for entry in std::fs::read_dir(from)
        .map_err(|error| format!("Failed to read {}: {error}", from.display()))?
    {
        let entry = entry.map_err(|error| format!("Failed to read plugin package: {error}"))?;
        let file_type = entry
            .file_type()
            .map_err(|error| format!("Failed to inspect plugin package: {error}"))?;
        if file_type.is_symlink() {
            return Err("Plugin packages must not contain symlinks".to_string());
        }
        let target = to.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else if file_type.is_file() {
            std::fs::copy(entry.path(), &target).map_err(|error| {
                format!(
                    "Failed to copy {} to {}: {error}",
                    entry.path().display(),
                    target.display()
                )
            })?;
        }
    }
    Ok(())
}

pub fn remove_dir(path: &Path) -> Result<(), String> {
    std::fs::remove_dir_all(path)
        .map_err(|error| format!("Failed to remove {}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_relative_rejects_escapes() {
        assert!(safe_relative("ui.css").is_ok());
        assert!(safe_relative("skills/x/SKILL.md").is_ok());
        assert!(safe_relative("../secret").is_err());
        assert!(safe_relative("a/../../b").is_err());
        assert!(safe_relative("/etc/passwd").is_err());
        assert!(safe_relative("").is_err());
    }
}

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use phi_domain::contracts::artifacts::ArtifactKind;

use crate::tools::sandbox::FsSandboxPlugin;
use phi_i18n as i18n;

pub const MAX_PREVIEW_BYTES: usize = 1024 * 1024;

const SNIFF_BYTES: usize = 8 * 1024;

const MARKDOWN_EXTENSIONS: &[&str] = &["md", "markdown", "mdown", "mkd", "mkdn", "mdx"];

const HTML_EXTENSIONS: &[&str] = &["html", "htm", "xhtml"];

const TEXT_EXTENSIONS: &[&str] = &[
    "txt",
    "text",
    "log",
    "csv",
    "tsv",
    "json",
    "jsonl",
    "ndjson",
    "yaml",
    "yml",
    "toml",
    "ini",
    "cfg",
    "conf",
    "env",
    "properties",
    "xml",
    "svg",
    "css",
    "scss",
    "sass",
    "less",
    "rs",
    "ts",
    "tsx",
    "js",
    "jsx",
    "mjs",
    "cjs",
    "py",
    "rb",
    "go",
    "java",
    "kt",
    "kts",
    "c",
    "h",
    "cc",
    "cpp",
    "cxx",
    "hpp",
    "cs",
    "swift",
    "php",
    "lua",
    "sql",
    "sh",
    "bash",
    "zsh",
    "fish",
    "ps1",
    "bat",
    "cmd",
    "vue",
    "svelte",
    "astro",
    "graphql",
    "gql",
    "proto",
    "tex",
    "bib",
    "r",
    "pl",
    "pm",
    "ex",
    "exs",
    "erl",
    "hrl",
    "hs",
    "clj",
    "cljs",
    "zig",
    "nim",
    "dart",
    "gradle",
    "diff",
    "patch",
];

#[derive(Clone, Debug)]
pub struct ResolvedArtifact {
    pub absolute: PathBuf,
    pub name: String,
    pub bytes: u64,
    pub mime: String,
    pub kind: ArtifactKind,
}

#[derive(Clone, Debug)]
pub struct ArtifactText {
    pub content: String,
    pub truncated: bool,
}

pub fn resolve(
    sandbox: &FsSandboxPlugin,
    workspace: &Path,
    requested: &str,
) -> Result<ResolvedArtifact, String> {
    let requested = requested.trim();
    if requested.is_empty() {
        return Err(i18n::t("Missing path argument"));
    }
    let absolute = sandbox.resolve_path(workspace, requested)?;
    let metadata = fs::metadata(&absolute).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            i18n::t_args("File not found: {path}", &[("path", requested.to_string())])
        } else {
            i18n::t_args(
                "Failed to read file: {error}",
                &[("error", error.to_string())],
            )
        }
    })?;
    if !metadata.is_file() {
        return Err(i18n::t_args(
            "Not a file: {path}",
            &[("path", requested.to_string())],
        ));
    }
    let name = absolute
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_string)
        .unwrap_or_else(|| "file".to_string());
    let head = read_head(&absolute)?;
    let kind = classify(&name, &head);
    let mime = mime_for(&name, kind).to_string();
    Ok(ResolvedArtifact {
        absolute,
        name,
        bytes: metadata.len(),
        mime,
        kind,
    })
}

pub fn classify(name: &str, head: &[u8]) -> ArtifactKind {
    if let Some(extension) = extension(name) {
        if MARKDOWN_EXTENSIONS.contains(&extension.as_str()) {
            return ArtifactKind::Markdown;
        }
        if HTML_EXTENSIONS.contains(&extension.as_str()) {
            return ArtifactKind::Html;
        }
        if TEXT_EXTENSIONS.contains(&extension.as_str()) {
            return ArtifactKind::Text;
        }
    }
    if head.iter().take(4096).any(|byte| *byte == 0) {
        return ArtifactKind::Other;
    }
    if looks_like_utf8(head) {
        ArtifactKind::Text
    } else {
        ArtifactKind::Other
    }
}

pub fn read_preview(path: &Path) -> Result<ArtifactText, String> {
    let mut file = fs::File::open(path).map_err(|error| {
        i18n::t_args(
            "Failed to read file: {error}",
            &[("error", error.to_string())],
        )
    })?;
    let mut buffer = Vec::with_capacity(MAX_PREVIEW_BYTES + 1);
    file.by_ref()
        .take((MAX_PREVIEW_BYTES + 1) as u64)
        .read_to_end(&mut buffer)
        .map_err(|error| {
            i18n::t_args(
                "Failed to read file: {error}",
                &[("error", error.to_string())],
            )
        })?;
    let truncated = buffer.len() > MAX_PREVIEW_BYTES;
    buffer.truncate(MAX_PREVIEW_BYTES);
    if buffer.iter().take(4096).any(|byte| *byte == 0) {
        return Err(i18n::t(
            "This file is not a text artifact and cannot be previewed",
        ));
    }
    let text = decode_text(&buffer, truncated)
        .ok_or_else(|| i18n::t("This file is not a text artifact and cannot be previewed"))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    Ok(ArtifactText {
        content: text.replace("\r\n", "\n"),
        truncated,
    })
}

fn decode_text(bytes: &[u8], truncated: bool) -> Option<String> {
    match std::str::from_utf8(bytes) {
        Ok(text) => Some(text.to_string()),
        Err(error) if truncated && error.error_len().is_none() => {
            let valid = error.valid_up_to();
            std::str::from_utf8(&bytes[..valid])
                .ok()
                .map(str::to_string)
        }
        Err(_) => None,
    }
}

fn read_head(path: &Path) -> Result<Vec<u8>, String> {
    let mut file = fs::File::open(path).map_err(|error| {
        i18n::t_args(
            "Failed to read file: {error}",
            &[("error", error.to_string())],
        )
    })?;
    let mut head = vec![0u8; SNIFF_BYTES];
    let read = file.read(&mut head).map_err(|error| {
        i18n::t_args(
            "Failed to read file: {error}",
            &[("error", error.to_string())],
        )
    })?;
    head.truncate(read);
    Ok(head)
}

fn extension(name: &str) -> Option<String> {
    Path::new(name)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.to_ascii_lowercase())
}

fn looks_like_utf8(bytes: &[u8]) -> bool {
    match std::str::from_utf8(bytes) {
        Ok(_) => true,
        Err(error) => error.error_len().is_none(),
    }
}

fn mime_for(name: &str, kind: ArtifactKind) -> &'static str {
    match extension(name).as_deref() {
        Some("md" | "markdown" | "mdown" | "mkd" | "mkdn" | "mdx") => "text/markdown",
        Some("html" | "htm" | "xhtml") => "text/html",
        Some("txt" | "text" | "log") => "text/plain",
        Some("json") => "application/json",
        Some("jsonl" | "ndjson") => "application/x-ndjson",
        Some("yaml" | "yml") => "application/yaml",
        Some("toml") => "application/toml",
        Some("csv") => "text/csv",
        Some("tsv") => "text/tab-separated-values",
        Some("xml") => "application/xml",
        Some("svg") => "image/svg+xml",
        Some("css") => "text/css",
        Some("js" | "mjs" | "cjs") => "text/javascript",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("pdf") => "application/pdf",
        Some("zip") => "application/zip",
        Some("gz" | "tgz") => "application/gzip",
        Some("tar") => "application/x-tar",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("mp4") => "video/mp4",
        Some("mov") => "video/quicktime",
        _ => match kind {
            ArtifactKind::Text => "text/plain",
            ArtifactKind::Markdown => "text/markdown",
            ArtifactKind::Html => "text/html",
            ArtifactKind::Other => "application/octet-stream",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::sandbox::FsSandboxPlugin;
    use std::fs;

    fn temp_workspace(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("phi-artifact-{name}-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn classifies_by_extension_then_content() {
        assert_eq!(classify("report.md", b"# hi"), ArtifactKind::Markdown);
        assert_eq!(classify("page.HTML", b"<html>"), ArtifactKind::Html);
        assert_eq!(classify("data.csv", b"a,b"), ArtifactKind::Text);
        assert_eq!(classify("README", b"plain words"), ArtifactKind::Text);
        assert_eq!(
            classify("blob", &[0x00, 0x01, 0x02, 0x03]),
            ArtifactKind::Other
        );
        assert_eq!(
            classify("archive.bin", &[0xff, 0xfe, 0x00]),
            ArtifactKind::Other
        );
    }

    #[test]
    fn mime_follows_the_extension_and_kind() {
        assert_eq!(mime_for("a.md", ArtifactKind::Markdown), "text/markdown");
        assert_eq!(mime_for("a.html", ArtifactKind::Html), "text/html");
        assert_eq!(mime_for("a.json", ArtifactKind::Text), "application/json");
        assert_eq!(mime_for("a.png", ArtifactKind::Other), "image/png");
        assert_eq!(
            mime_for("a.weird", ArtifactKind::Other),
            "application/octet-stream"
        );
    }

    #[test]
    fn resolve_rejects_escapes_and_directories() {
        let workspace = temp_workspace("resolve");
        fs::write(workspace.join("notes.md"), "# notes").unwrap();
        fs::create_dir_all(workspace.join("sub")).unwrap();
        let sandbox = FsSandboxPlugin;

        let resolved = resolve(&sandbox, &workspace, "notes.md").unwrap();
        assert_eq!(resolved.name, "notes.md");
        assert_eq!(resolved.kind, ArtifactKind::Markdown);
        assert_eq!(resolved.bytes, 7);

        assert!(resolve(&sandbox, &workspace, "../secret.md").is_err());
        assert!(resolve(&sandbox, &workspace, "sub").is_err());
        assert!(resolve(&sandbox, &workspace, "missing.md").is_err());

        fs::remove_dir_all(&workspace).unwrap();
    }

    #[test]
    fn preview_strips_bom_normalizes_newlines_and_truncates() {
        let workspace = temp_workspace("preview");
        let path = workspace.join("bom.txt");
        fs::write(&path, b"\xef\xbb\xbfline one\r\nline two\r\n").unwrap();
        let preview = read_preview(&path).unwrap();
        assert_eq!(preview.content, "line one\nline two\n");
        assert!(!preview.truncated);

        let large = workspace.join("large.txt");
        fs::write(&large, "a".repeat(MAX_PREVIEW_BYTES + 32)).unwrap();
        let preview = read_preview(&large).unwrap();
        assert!(preview.truncated);
        assert_eq!(preview.content.len(), MAX_PREVIEW_BYTES);

        fs::remove_dir_all(&workspace).unwrap();
    }

    #[test]
    fn preview_rejects_binary_content() {
        let workspace = temp_workspace("binary");
        let path = workspace.join("blob.txt");
        fs::write(&path, [0x61, 0x00, 0x62]).unwrap();
        assert!(read_preview(&path).is_err());
        fs::remove_dir_all(&workspace).unwrap();
    }
}

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use regex::{Regex, RegexBuilder};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::tools::api::{SideEffect, ToolCapability, ToolDefinition};
use phi_domain::contracts::util::workspace_relative;

use super::pattern;
use super::tool_definition::{optional_u64, tool};
use super::walk;
use crate::tools::sandbox::FsSandboxPlugin;

const MAX_FILE_BYTES: u64 = 10_000_000;
const DEFAULT_HEAD_LIMIT: usize = 250;
const MAX_CONTEXT_LINES: usize = 50;
const MAX_OUTPUT_LINE_CHARS: usize = 2_000;

pub(crate) fn definition() -> ToolDefinition {
    tool(
        "Grep",
        "Search file contents with a regular expression. Default output mode is files_with_matches; use output_mode=\"content\" to see matching lines or \"count\" for per-file match counts. Supports path, glob and type filters, case-insensitive search (-i), context lines (-A/-B/-C) and multiline patterns. Skips binary files, dependency and build directories.",
        json!({
            "pattern": { "type": "string", "description": "Regular expression to search for" },
            "path": { "type": "string", "description": "File or directory to search, relative to the workspace root; default \".\"" },
            "glob": { "type": "string", "description": "File name or path filter, e.g. \"*.rs\" or \"src/**/*.ts\"" },
            "type": { "type": "string", "description": "File type filter, e.g. rust, ts, js, py, go, java, c, cpp, cs, rb, php, html, css, json, yaml, toml, md, sh" },
            "output_mode": { "type": "string", "enum": ["files_with_matches", "content", "count"], "description": "Output format; default files_with_matches" },
            "-i": { "type": "boolean", "description": "Case-insensitive search" },
            "-n": { "type": "boolean", "description": "Show line numbers in content mode; default true" },
            "-A": { "type": "integer", "description": "Lines of trailing context in content mode; non-negative integer, values above 50 are capped" },
            "-B": { "type": "integer", "description": "Lines of leading context in content mode; non-negative integer, values above 50 are capped" },
            "-C": { "type": "integer", "description": "Lines of context in content mode; overrides -A and -B; non-negative integer, values above 50 are capped" },
            "multiline": { "type": "boolean", "description": "Allow the pattern to match across line boundaries" },
            "head_limit": { "type": "integer", "description": "Maximum output lines or entries; default 250, 0 means unlimited" },
            "offset": { "type": "integer", "description": "Skip the first N output lines or entries" }
        }),
        vec!["pattern"],
        SideEffect::None,
        vec![ToolCapability::WorkspaceRead],
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OutputMode {
    FilesWithMatches,
    Content,
    Count,
}

struct ContentOptions {
    line_numbers: bool,
    before: usize,
    after: usize,
    multiline: bool,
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
    let mode = match args.get("output_mode").and_then(Value::as_str) {
        Some("content") => OutputMode::Content,
        Some("count") => OutputMode::Count,
        _ => OutputMode::FilesWithMatches,
    };
    let multiline = args
        .get("multiline")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut builder = RegexBuilder::new(pattern_text);
    builder.case_insensitive(args.get("-i").and_then(Value::as_bool).unwrap_or(false));
    if multiline {
        builder.dot_matches_new_line(true);
        builder.multi_line(true);
    }
    let regex = builder
        .build()
        .map_err(|error| format!("Invalid regex: {error}"))?;

    let head_limit =
        optional_u64(args, "head_limit")?.unwrap_or(DEFAULT_HEAD_LIMIT as u64) as usize;
    let offset = optional_u64(args, "offset")?.unwrap_or(0) as usize;

    let requested = args.get("path").and_then(Value::as_str).unwrap_or(".");
    let requested = workspace_relative(workspace, requested);
    let base = sandbox.resolve_path(workspace, &requested)?;
    if !base.exists() {
        return Err(format!("File not found: {requested}"));
    }
    if !base.is_file() && !base.is_dir() {
        return Err(format!("Not a file or directory: {requested}"));
    }
    let root = sandbox.resolve_path(workspace, ".")?;

    let file_glob = args
        .get("glob")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let file_globs = file_glob.as_deref().map(pattern::compile);
    let filter_by_path = file_glob.as_deref().is_some_and(|glob| glob.contains('/'));
    let extensions = match args
        .get("type")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(kind) => {
            Some(type_extensions(kind).ok_or_else(|| format!("Unknown file type: {kind}"))?)
        }
        None => None,
    };

    let (walked, walk_truncated) = if base.is_file() {
        (vec![base.clone()], false)
    } else {
        walk::walk_files(&base, cancel)?
    };
    let mut files: Vec<PathBuf> = walked;
    files.sort();

    let content_options = ContentOptions {
        line_numbers: args.get("-n").and_then(Value::as_bool).unwrap_or(true),
        before: context_argument(args, "-B")?,
        after: context_argument(args, "-A")?,
        multiline,
    };
    let context_all = optional_u64(args, "-C")?
        .unwrap_or(0)
        .min(MAX_CONTEXT_LINES as u64) as usize;
    let content_options = if context_all > 0 {
        ContentOptions {
            before: context_all,
            after: context_all,
            ..content_options
        }
    } else {
        content_options
    };

    let mut entries: Vec<String> = Vec::new();
    let mut skipped = 0usize;
    let mut result_truncated = false;
    'files: for file in files {
        if cancel.is_cancelled() {
            return Err("cancelled".to_string());
        }
        let display = pattern::slash_path(file.strip_prefix(&root).unwrap_or(&file));
        if let Some(globs) = &file_globs {
            let file_name = || {
                file.file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_default()
            };
            let subject = if filter_by_path {
                let relative = file
                    .strip_prefix(&base)
                    .map(pattern::slash_path)
                    .unwrap_or_default();
                if relative.is_empty() {
                    file_name()
                } else {
                    relative
                }
            } else {
                file_name()
            };
            if !pattern::matches_any(globs, &subject) {
                continue;
            }
        }
        if let Some(extensions) = &extensions {
            let extension = file
                .extension()
                .map(|value| value.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            if !extensions.contains(&extension.as_str()) {
                continue;
            }
        }
        let Ok(meta) = fs::metadata(&file) else {
            continue;
        };
        if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
            continue;
        }
        let Ok(bytes) = fs::read(&file) else {
            continue;
        };
        if bytes.iter().take(4096).any(|byte| *byte == 0) {
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);

        let produced = match mode {
            OutputMode::FilesWithMatches => {
                if regex.is_match(&text) {
                    vec![display]
                } else {
                    Vec::new()
                }
            }
            OutputMode::Count => {
                let count = count_matches(&text, &regex, multiline);
                if count > 0 {
                    vec![format!("{display}:{count}")]
                } else {
                    Vec::new()
                }
            }
            OutputMode::Content => content_entries(&display, &text, &regex, &content_options),
        };

        for entry in produced {
            if skipped < offset {
                skipped += 1;
                continue;
            }
            if head_limit > 0 && entries.len() >= head_limit {
                result_truncated = true;
                break 'files;
            }
            entries.push(entry);
        }
    }

    if entries.is_empty() {
        return Ok("No matches found".to_string());
    }
    let mut output = entries.join("\n");
    if result_truncated {
        output.push('\n');
        output.push_str(&format!(
            "… (results truncated at {head_limit}; narrow the search or use offset/head_limit)"
        ));
    }
    if walk_truncated {
        output.push('\n');
        output.push_str(&format!(
            "… (stopped scanning after {} entries)",
            walk::MAX_ENTRIES
        ));
    }
    Ok(output)
}

fn context_argument(args: &Value, name: &str) -> Result<usize, String> {
    Ok(optional_u64(args, name)?
        .unwrap_or(0)
        .min(MAX_CONTEXT_LINES as u64) as usize)
}

fn count_matches(text: &str, regex: &Regex, multiline: bool) -> usize {
    if multiline {
        regex.find_iter(text).count()
    } else {
        text.lines().filter(|line| regex.is_match(line)).count()
    }
}

fn content_entries(
    display: &str,
    text: &str,
    regex: &Regex,
    options: &ContentOptions,
) -> Vec<String> {
    if options.multiline {
        let mut entries = Vec::new();
        for found in regex.find_iter(text) {
            let line = text[..found.start()].matches('\n').count() + 1;
            let snippet: String = found.as_str().chars().take(MAX_OUTPUT_LINE_CHARS).collect();
            entries.push(format!("{display}:{line}:{snippet}"));
        }
        return entries;
    }

    let lines: Vec<&str> = text.lines().collect();
    let hits: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| regex.is_match(line))
        .map(|(index, _)| index)
        .collect();
    if hits.is_empty() {
        return Vec::new();
    }
    let hit_set: HashSet<usize> = hits.iter().copied().collect();
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for &hit in &hits {
        let start = hit.saturating_sub(options.before);
        let end = (hit + options.after).min(lines.len().saturating_sub(1));
        match ranges.last_mut() {
            Some((_, previous_end)) if start <= previous_end.saturating_add(1) => {
                *previous_end = (*previous_end).max(end);
            }
            _ => ranges.push((start, end)),
        }
    }

    let mut entries = Vec::new();
    for (range_index, (start, end)) in ranges.iter().enumerate() {
        if range_index > 0 {
            entries.push("--".to_string());
        }
        for (index, raw_line) in lines.iter().enumerate().take(*end + 1).skip(*start) {
            let line: String = raw_line.chars().take(MAX_OUTPUT_LINE_CHARS).collect();
            let separator = if hit_set.contains(&index) { ':' } else { '-' };
            if options.line_numbers {
                entries.push(format!(
                    "{display}{separator}{}{separator}{line}",
                    index + 1
                ));
            } else {
                entries.push(format!("{display}{separator}{line}"));
            }
        }
    }
    entries
}

fn type_extensions(kind: &str) -> Option<&'static [&'static str]> {
    Some(match kind.to_ascii_lowercase().as_str() {
        "rust" | "rs" => &["rs"],
        "ts" | "typescript" => &["ts", "tsx", "mts", "cts"],
        "js" | "javascript" => &["js", "jsx", "mjs", "cjs"],
        "py" | "python" => &["py", "pyi"],
        "go" => &["go"],
        "java" => &["java"],
        "c" => &["c", "h"],
        "cpp" | "c++" => &["cpp", "cc", "cxx", "hpp", "hh", "hxx"],
        "cs" | "csharp" => &["cs"],
        "rb" | "ruby" => &["rb"],
        "php" => &["php"],
        "swift" => &["swift"],
        "kt" | "kotlin" => &["kt", "kts"],
        "lua" => &["lua"],
        "sql" => &["sql"],
        "html" => &["html", "htm"],
        "css" => &["css", "scss", "sass", "less"],
        "json" => &["json", "jsonc"],
        "yaml" | "yml" => &["yaml", "yml"],
        "toml" => &["toml"],
        "md" | "markdown" => &["md", "mdx", "markdown"],
        "sh" | "bash" | "shell" => &["sh", "bash", "zsh"],
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::sandbox::FsSandboxPlugin;
    use std::path::PathBuf;

    fn workspace(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("phi-grep-{name}-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::create_dir_all(dir.join("node_modules/pkg")).unwrap();
        fs::write(
            dir.join("src/main.rs"),
            "fn main() {\n    // TODO: parse args\n    run();\n}\n",
        )
        .unwrap();
        fs::write(dir.join("src/lib.rs"), "pub fn run() {}\n// todo later\n").unwrap();
        fs::write(dir.join("notes.md"), "TODO write docs\n").unwrap();
        fs::write(dir.join("node_modules/pkg/index.js"), "// TODO vendored\n").unwrap();
        dir
    }

    fn run_grep(ws: &Path, args: Value) -> String {
        run(&args, ws, &FsSandboxPlugin, &CancellationToken::new()).unwrap()
    }

    #[test]
    fn files_with_matches_is_the_default_mode() {
        let ws = workspace("files");
        let out = run_grep(&ws, json!({ "pattern": "TODO" }));
        assert_eq!(out, "notes.md\nsrc/main.rs");
        fs::remove_dir_all(ws).unwrap();
    }

    #[test]
    fn content_mode_reports_line_numbers_and_case_insensitive_matches() {
        let ws = workspace("content");
        let out = run_grep(
            &ws,
            json!({
                "pattern": "todo",
                "-i": true,
                "output_mode": "content",
                "glob": "*.rs"
            }),
        );
        assert!(
            out.contains("src/main.rs:2:    // TODO: parse args"),
            "{out}"
        );
        assert!(out.contains("src/lib.rs:2:// todo later"), "{out}");
        assert!(!out.contains("notes.md"), "{out}");
        fs::remove_dir_all(ws).unwrap();
    }

    #[test]
    fn count_mode_counts_matching_lines() {
        let ws = workspace("count");
        let out = run_grep(&ws, json!({ "pattern": "TODO", "output_mode": "count" }));
        assert!(out.contains("notes.md:1"), "{out}");
        assert!(out.contains("src/main.rs:1"), "{out}");
        fs::remove_dir_all(ws).unwrap();
    }

    #[test]
    fn type_filter_restricts_extensions() {
        let ws = workspace("type");
        let out = run_grep(
            &ws,
            json!({ "pattern": "TODO", "type": "rust", "output_mode": "files_with_matches" }),
        );
        assert_eq!(out, "src/main.rs");
        fs::remove_dir_all(ws).unwrap();
    }

    #[test]
    fn context_lines_are_marked_with_dashes() {
        let ws = workspace("context");
        let out = run_grep(
            &ws,
            json!({
                "pattern": "run\\(\\)",
                "output_mode": "content",
                "path": "src/main.rs",
                "-B": 1,
                "-A": 1
            }),
        );
        assert!(out.contains("src/main.rs:3:    run();"), "{out}");
        assert!(
            out.contains("src/main.rs-2-    // TODO: parse args"),
            "{out}"
        );
        assert!(out.contains("src/main.rs-4-}"), "{out}");
        fs::remove_dir_all(ws).unwrap();
    }

    #[test]
    fn head_limit_and_offset_paginate() {
        let ws = workspace("limit");
        let out = run_grep(
            &ws,
            json!({ "pattern": "TODO", "head_limit": 1, "offset": 1 }),
        );
        assert_eq!(out, "src/main.rs");
        fs::remove_dir_all(ws).unwrap();
    }

    #[test]
    fn invalid_regex_is_reported() {
        let ws = workspace("invalid");
        let error = run(
            &json!({ "pattern": "(" }),
            &ws,
            &FsSandboxPlugin,
            &CancellationToken::new(),
        )
        .unwrap_err();
        assert!(error.contains("Invalid regex"));
        fs::remove_dir_all(ws).unwrap();
    }

    #[test]
    fn multiline_anchors_match_individual_lines() {
        let ws = workspace("multiline-anchor");
        fs::write(ws.join("lines.txt"), "alpha\nbeta\n").unwrap();
        let out = run_grep(
            &ws,
            json!({
                "pattern": "alpha$",
                "path": "lines.txt",
                "multiline": true,
                "output_mode": "content"
            }),
        );
        assert_eq!(out, "lines.txt:1:alpha", "{out}");
        fs::remove_dir_all(ws).unwrap();
    }
}

use std::fs;
use std::path::Path;

use serde_json::{Value, json};

use crate::tools::api::{SideEffect, ToolCapability, ToolDefinition, ToolOutput};
use phi_domain::contracts::util::workspace_relative;
use phi_domain::message::ContentBlock;

use super::tool_definition::{optional_u64, tool};
use crate::auxiliary::image::ImagePlugin;
use crate::tools::sandbox::FsSandboxPlugin;

pub(crate) const MAX_FILE_BYTES: u64 = 2_000_000;
const MAX_PDF_BYTES: u64 = 16 * 1024 * 1024;
const MAX_PDF_PAGES: usize = 20;
const DEFAULT_LIMIT: usize = 2_000;
const MAX_LIMIT: usize = 2_000;
const MAX_LINE_CHARS: usize = 2_000;
const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp"];

pub(crate) fn definition() -> ToolDefinition {
    tool(
        "Read",
        "Read a file inside the workspace. Text files are returned with line numbers; by default it reads up to 2000 lines from the start, and offset (1-based first line) and limit page through long files. Image files (PNG, JPEG, GIF, WebP) are attached to the tool result. PDFs are returned as extracted text from text-based PDFs only (no OCR); up to 20 pages per call, and pages selects a range. Binary files and text files larger than 2 MB are rejected.",
        json!({
            "file_path": { "type": "string", "description": "Path to the file, relative to the workspace root (an absolute path inside the workspace is also accepted)" },
            "offset": { "type": "integer", "description": "1-based line number to start reading from" },
            "limit": { "type": "integer", "description": "Maximum number of lines to read, default 2000" },
            "pages": { "type": "string", "description": "For PDFs, the page selection: \"3\", \"1-5\" or a comma-separated list like \"1-2,5\"; up to 20 pages per call" }
        }),
        vec!["file_path"],
        SideEffect::None,
        vec![ToolCapability::WorkspaceRead],
    )
}

pub(crate) fn run(
    args: &Value,
    workspace: &Path,
    sandbox: &FsSandboxPlugin,
    image: Option<&ImagePlugin>,
    session_id: &str,
) -> Result<ToolOutput, String> {
    let requested = args
        .get("file_path")
        .and_then(Value::as_str)
        .ok_or_else(|| "Missing file_path argument".to_string())?;
    let requested = workspace_relative(workspace, requested);
    let path = sandbox.resolve_path(workspace, &requested)?;
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);

    if let Some(extension) = extension.as_deref() {
        if IMAGE_EXTENSIONS.contains(&extension) {
            return read_image(&path, &requested, image, session_id);
        }
        if extension == "pdf" {
            return read_pdf(&path, &requested, args);
        }
    }

    read_text(args, &path, &requested)
}

fn read_image(
    path: &Path,
    requested: &str,
    image: Option<&ImagePlugin>,
    session_id: &str,
) -> Result<ToolOutput, String> {
    let Some(image) = image else {
        return Err("Image files cannot be read: the image component is not available".to_string());
    };
    let bytes = fs::metadata(path)
        .map_err(|error| format!("Failed to read file: {error}"))?
        .len();
    let asset = image.store_upload(path, Some(session_id))?;
    let content = format!(
        "Image: {requested} ({mime}, {bytes} bytes). The image is attached to this tool result; describe what you see.",
        mime = asset.mime,
    );
    Ok(ToolOutput {
        content,
        is_error: false,
        images: vec![ContentBlock::Image {
            asset_id: asset.asset_id,
            mime: asset.mime,
        }],
    })
}

fn read_pdf(path: &Path, requested: &str, args: &Value) -> Result<ToolOutput, String> {
    let meta = fs::metadata(path).map_err(|error| format!("Failed to read file: {error}"))?;
    if !meta.is_file() {
        return Err(format!("Not a file: {}", path.display()));
    }
    if meta.len() > MAX_PDF_BYTES {
        return Err(format!(
            "PDF is too large ({bytes} bytes; max 16 MB). Read a smaller file or split it.",
            bytes = meta.len()
        ));
    }
    let bytes = fs::read(path).map_err(|error| format!("Failed to read file: {error}"))?;
    let pages = pdf_extract::extract_text_from_mem_by_pages(&bytes)
        .map_err(|error| format!("Failed to extract text from the PDF: {error}"))?;
    if pages.is_empty() {
        return Err("The PDF has no pages.".to_string());
    }
    let total = pages.len();
    let selected = match args.get("pages").and_then(Value::as_str) {
        Some(spec) => parse_pages(spec, total)?,
        None if total > MAX_PDF_PAGES => {
            return Err(format!(
                "This PDF has {pages} pages; specify a page range (for example pages: \"1-20\"). Up to 20 pages per call.",
                pages = total
            ));
        }
        None => (1..=total).collect(),
    };

    let mut text = format!("File: {requested} ({total} pages)\n");
    let mut has_text = false;
    for &page in &selected {
        let page_text = pages[page - 1].trim_end();
        if !page_text.is_empty() {
            has_text = true;
        }
        text.push_str(&format!("--- page {page} ---\n"));
        if !page_text.is_empty() {
            text.push_str(page_text);
            text.push('\n');
        }
    }
    if !has_text {
        return Ok(ToolOutput {
            content: format!(
                "No extractable text was found in {requested}; the PDF may be a scanned document (OCR is not supported)."
            ),
            is_error: false,
            images: Vec::new(),
        });
    }
    Ok(ToolOutput {
        content: text,
        is_error: false,
        images: Vec::new(),
    })
}

fn parse_pages(spec: &str, total: usize) -> Result<Vec<usize>, String> {
    let spec = spec.trim();
    if spec.is_empty() {
        return Err(invalid_pages(spec));
    }
    let mut selected = Vec::new();
    for part in spec.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return Err(invalid_pages(spec));
        }
        let (start, end) = match part.split_once('-') {
            Some((start, end)) => {
                let start = parse_page_number(start, spec)?;
                let end = parse_page_number(end, spec)?;
                if start > end {
                    return Err(invalid_pages(spec));
                }
                if end > total {
                    return Err(page_out_of_range(end, total));
                }
                (start, end)
            }
            None => {
                let page = parse_page_number(part, spec)?;
                if page > total {
                    return Err(page_out_of_range(page, total));
                }
                (page, page)
            }
        };
        selected.extend(start..=end);
    }
    if selected.len() > MAX_PDF_PAGES {
        return Err(format!(
            "Too many pages requested ({pages}); up to 20 pages per call.",
            pages = selected.len()
        ));
    }
    Ok(selected)
}

fn parse_page_number(value: &str, spec: &str) -> Result<usize, String> {
    match value.trim().parse::<usize>() {
        Ok(page) if page > 0 => Ok(page),
        _ => Err(invalid_pages(spec)),
    }
}

fn invalid_pages(value: &str) -> String {
    format!(
        "Invalid pages value \"{value}\"; expected a page (\"3\"), a range (\"1-5\") or a list (\"1-2,5\")."
    )
}

fn page_out_of_range(page: usize, total: usize) -> String {
    format!(
        "Page {page} is out of range; the PDF has {pages} pages.",
        pages = total
    )
}

fn read_text(args: &Value, path: &Path, requested: &str) -> Result<ToolOutput, String> {
    let bytes = load(path)?;
    let (content, lossy) = decode(&bytes);

    let offset = optional_u64(args, "offset")?.unwrap_or(1).max(1) as usize;
    let limit = optional_u64(args, "limit")?
        .unwrap_or(DEFAULT_LIMIT as u64)
        .clamp(1, MAX_LIMIT as u64) as usize;
    let lines: Vec<&str> = content.lines().collect();
    let total = lines.len();
    let start = (offset - 1).min(total);
    let end = (start + limit).min(total);

    let mut text = format!("File: {requested} ({total} lines)\n");
    if lossy {
        text.push_str("(note: file contains invalid UTF-8; shown with replacement characters)\n");
    }
    for (index, line) in lines[start..end].iter().enumerate() {
        text.push_str(&format!("{:>6}\t{}\n", start + index + 1, clip_line(line)));
    }
    if end < total {
        text.push_str(&format!(
            "… (showing lines {}-{end} of {total}; use offset/limit to continue)\n",
            start + 1
        ));
    }
    Ok(ToolOutput {
        content: text,
        is_error: false,
        images: Vec::new(),
    })
}

pub(crate) fn load(path: &Path) -> Result<Vec<u8>, String> {
    let meta = fs::metadata(path).map_err(|error| format!("Failed to read file: {error}"))?;
    if !meta.is_file() {
        return Err(format!("Not a file: {}", path.display()));
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(
            "File is too large (>2 MB); read it in chunks with offset and limit".to_string(),
        );
    }
    let bytes = fs::read(path).map_err(|error| format!("Failed to read file: {error}"))?;
    if bytes.iter().take(4096).any(|byte| *byte == 0) {
        return Err("Binary file detected; refusing to read it as text".to_string());
    }
    Ok(bytes)
}

pub(crate) fn decode(bytes: &[u8]) -> (String, bool) {
    match std::str::from_utf8(bytes) {
        Ok(text) => (text.to_string(), false),
        Err(_) => (String::from_utf8_lossy(bytes).into_owned(), true),
    }
}

fn clip_line(line: &str) -> String {
    if line.chars().count() <= MAX_LINE_CHARS {
        return line.to_string();
    }
    let mut clipped: String = line.chars().take(MAX_LINE_CHARS).collect();
    clipped.push('…');
    clipped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::sandbox::FsSandboxPlugin;
    use std::path::PathBuf;

    const ONE_PIXEL_PNG: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 4,
        0, 0, 0, 181, 28, 12, 2, 0, 0, 0, 11, 73, 68, 65, 84, 120, 218, 99, 100, 248, 15, 0, 1, 5,
        1, 1, 39, 24, 227, 102, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];

    fn workspace(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("phi-read-{name}-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn read(args: Value, ws: &Path) -> Result<ToolOutput, String> {
        run(&args, ws, &FsSandboxPlugin, None, "test-session")
    }

    #[test]
    fn reads_numbered_lines_with_offset_and_limit() {
        let ws = workspace("lines");
        fs::write(ws.join("notes.txt"), "one\ntwo\nthree\nfour\n").unwrap();
        let out = read(
            json!({ "file_path": "notes.txt", "offset": 2, "limit": 2 }),
            &ws,
        )
        .unwrap()
        .content;
        assert!(out.contains("File: notes.txt (4 lines)"));
        assert!(out.contains("     2\ttwo"));
        assert!(out.contains("     3\tthree"));
        assert!(!out.contains("one"));
        assert!(!out.contains("four"));
        assert!(out.contains("showing lines 2-3 of 4"));
        fs::remove_dir_all(ws).unwrap();
    }

    #[test]
    fn accepts_absolute_paths_inside_the_workspace() {
        let ws = workspace("absolute");
        fs::write(ws.join("a.txt"), "hello\n").unwrap();
        let absolute = ws.canonicalize().unwrap().join("a.txt");
        let out = read(json!({ "file_path": absolute.to_string_lossy() }), &ws)
            .unwrap()
            .content;
        assert!(out.contains("hello"));
        fs::remove_dir_all(ws).unwrap();
    }

    #[test]
    fn rejects_paths_outside_the_workspace() {
        let ws = workspace("escape");
        let error = read(json!({ "file_path": "../secret.txt" }), &ws).unwrap_err();
        assert!(error.contains("Access outside the workspace is denied"));
        fs::remove_dir_all(ws).unwrap();
    }

    #[test]
    fn rejects_binary_files() {
        let ws = workspace("binary");
        fs::write(ws.join("blob.bin"), [0u8, 1, 2, 3]).unwrap();
        let error = read(json!({ "file_path": "blob.bin" }), &ws).unwrap_err();
        assert!(error.contains("Binary file detected"));
        fs::remove_dir_all(ws).unwrap();
    }

    #[test]
    fn notes_lossy_decode_of_invalid_utf8() {
        let ws = workspace("lossy");
        fs::write(ws.join("gbk.txt"), b"\xd6\xd0\xce\xc4\nASCII\n").unwrap();
        let out = read(json!({ "file_path": "gbk.txt" }), &ws)
            .unwrap()
            .content;
        assert!(
            out.contains("(note: file contains invalid UTF-8; shown with replacement characters)"),
            "{out}"
        );
        assert!(out.contains("ASCII"), "{out}");
        fs::remove_dir_all(ws).unwrap();
    }

    #[test]
    fn image_without_an_image_component_returns_a_clear_error() {
        let ws = workspace("image-missing");
        fs::write(ws.join("screenshot.png"), ONE_PIXEL_PNG).unwrap();
        let error = read(json!({ "file_path": "screenshot.png" }), &ws).unwrap_err();
        assert_eq!(
            error,
            "Image files cannot be read: the image component is not available"
        );
        fs::remove_dir_all(ws).unwrap();
    }

    #[test]
    fn invalid_pdf_bytes_report_an_extraction_error() {
        let ws = workspace("pdf-invalid");
        fs::write(ws.join("broken.pdf"), b"this is not a PDF file").unwrap();
        let error = read(json!({ "file_path": "broken.pdf" }), &ws).unwrap_err();
        assert!(
            error.contains("Failed to extract text from the PDF"),
            "{error}"
        );
        fs::remove_dir_all(ws).unwrap();
    }

    #[test]
    fn pages_spec_supports_pages_ranges_and_lists() {
        assert_eq!(parse_pages("3", 10).unwrap(), vec![3]);
        assert_eq!(parse_pages("1-3", 10).unwrap(), vec![1, 2, 3]);
        assert_eq!(parse_pages("1-2,5", 10).unwrap(), vec![1, 2, 5]);
        assert!(parse_pages("", 10).is_err());
        assert!(parse_pages("0", 10).is_err());
        assert!(parse_pages("1-", 10).is_err());
        assert!(parse_pages("3-1", 10).is_err());
        assert!(parse_pages("11", 10).is_err());
        assert!(parse_pages("1-11", 10).is_err());
        assert!(parse_pages("1-10,1-10,1-5", 10).is_err());
    }
}

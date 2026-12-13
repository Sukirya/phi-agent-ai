//! Markdown preparation and styling for NSH `TextView`.
//!
//! `nsh_base::TextView` natively renders CommonMark, GitHub tables, task lists,
//! alerts, syntax-highlighted code blocks, `$…$` / `$$…$$`, and `\(…\)` / `\[…\]`
//! formulas via RaTeX. This module bridges the remaining Phi Agent conventions:
//! fenced `math` / `latex` / `tex` blocks are normalized into `$$` display
//! formulas (leaving unclosed fences and ordinary code untouched), and prose
//! typography matches UI v2.

use std::borrow::Cow;

use nsh_base::{MarkdownOptions, TextViewCodeAction, TextViewElement, TextViewLinks, text_view};
use nsh_core::prelude::*;

use crate::theme;

/// Rewrites closed ```` ```math ````, ```` ```latex ````, and ```` ```tex ````
/// fenced blocks into `$$` display math blocks so `TextView` typesets them with
/// RaTeX. Nested or unclosed fences, and fences with other languages, pass
/// through unchanged.
pub fn normalize_markdown(source: &str) -> Cow<'_, str> {
    if !source.contains("```") && !source.contains("~~~") {
        return Cow::Borrowed(source);
    }

    let lines: Vec<&str> = source.split_inclusive('\n').collect();
    let mut out = String::with_capacity(source.len() + 16);
    let mut changed = false;
    let mut i = 0;

    while i < lines.len() {
        let raw_line = lines[i];
        let trimmed = raw_line.trim_end_matches(['\r', '\n']);
        if let Some((fence_ch, fence_len, info)) = parse_fence_open(trimmed) {
            let lang = info.split_whitespace().next().unwrap_or("");
            let is_math_fence = lang.eq_ignore_ascii_case("math")
                || lang.eq_ignore_ascii_case("latex")
                || lang.eq_ignore_ascii_case("tex");

            // Find matching closing fence.
            let mut close_idx = None;
            let mut j = i + 1;
            while j < lines.len() {
                let candidate = lines[j].trim_end_matches(['\r', '\n']);
                if is_fence_close(candidate, fence_ch, fence_len) {
                    close_idx = Some(j);
                    break;
                }
                j += 1;
            }

            if is_math_fence {
                if let Some(end) = close_idx {
                    let body: String = lines[i + 1..end].concat();
                    let body_trimmed = body.trim();
                    if !body_trimmed.is_empty() {
                        changed = true;
                        out.push_str("$$\n");
                        out.push_str(body_trimmed);
                        out.push_str("\n$$\n");
                        i = end + 1;
                        continue;
                    }
                }
            }

            // Copy non-math or unclosed fence verbatim so inner lines aren't misread.
            let stop = close_idx.map_or(lines.len(), |end| end + 1);
            for line in &lines[i..stop] {
                out.push_str(line);
            }
            i = stop;
            continue;
        }

        out.push_str(raw_line);
        i += 1;
    }

    if changed {
        Cow::Owned(out)
    } else {
        Cow::Borrowed(source)
    }
}

fn parse_fence_open(line: &str) -> Option<(u8, usize, &str)> {
    let stripped = line.trim_start();
    let indent = line.len() - stripped.len();
    if indent > 3 {
        return None;
    }
    let first = *stripped.as_bytes().first()?;
    if first != b'`' && first != b'~' {
        return None;
    }
    let count = stripped.bytes().take_while(|&b| b == first).count();
    if count < 3 {
        return None;
    }
    let info = stripped[count..].trim();
    // Backtick fences cannot contain backticks in the info string per CommonMark.
    if first == b'`' && info.contains('`') {
        return None;
    }
    Some((first, count, info))
}

fn is_fence_close(line: &str, ch: u8, min_len: usize) -> bool {
    let stripped = line.trim_start();
    let indent = line.len() - stripped.len();
    if indent > 3 {
        return false;
    }
    let count = stripped.bytes().take_while(|&b| b == ch).count();
    count >= min_len && stripped[count..].trim().is_empty()
}

/// Builds a configured `TextView` for assistant replies, streaming responses,
/// thinking prose, or Markdown artifact previews.
pub fn markdown_view(
    source: impl Fn() -> String + 'static,
    streaming: bool,
    font_size: f32,
    line_height_px: f32,
    text_color: AdaptiveColor,
) -> TextViewElement {
    let options = MarkdownOptions {
        math: true,
        html: false, // Never inject raw model HTML; keep markup visible and safe.
        alerts: true,
        links: true,
        images: true,
        preserve_line_breaks: true,
        streaming,
        ..MarkdownOptions::default()
    };

    text_view()
        .markdown(move || {
            let raw = source();
            Some(SharedString::from(normalize_markdown(&raw).into_owned()))
        })
        .options(options)
        .selectable(true)
        .links(TextViewLinks::Open)
        .code_block_actions(vec![TextViewCodeAction::new("copy")])
        .text_size(px(font_size))
        .line_height(px(line_height_px))
        .text_color(text_color)
}

/// Convenience helper for standard assistant reply prose.
pub fn prose_view(source: impl Fn() -> String + 'static, streaming: bool) -> TextViewElement {
    markdown_view(source, streaming, 15.0, 25.0, theme::text_primary())
}

#[cfg(test)]
mod tests {
    use super::normalize_markdown;

    #[test]
    fn rewrites_closed_math_latex_tex_fences() {
        let input = "Before\n\n```latex\n\\frac{1}{2} + x^2\n```\n\nAfter\n";
        let out = normalize_markdown(input);
        assert_eq!(out, "Before\n\n$$\n\\frac{1}{2} + x^2\n$$\n\nAfter\n");

        let math = "```math\nE = mc^2\n```";
        assert_eq!(normalize_markdown(math), "$$\nE = mc^2\n$$\n");

        let tex = "~~~tex\n\\alpha + \\beta\n~~~";
        assert_eq!(normalize_markdown(tex), "$$\n\\alpha + \\beta\n$$\n");
    }

    #[test]
    fn keeps_unclosed_math_fence_and_code_fences_intact() {
        let unclosed = "```latex\n\\sum_{i=1}^n i";
        assert_eq!(normalize_markdown(unclosed), unclosed);

        let code = "```rust\nlet price = \"$5 + $10\";\n```\n";
        assert_eq!(normalize_markdown(code), code);

        let nested = "````markdown\n```latex\nx^2\n```\n````\n";
        assert_eq!(normalize_markdown(nested), nested);
    }
}

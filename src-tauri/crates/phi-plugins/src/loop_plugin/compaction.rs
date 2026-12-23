//! Layered context compaction.
//!
//! When the assembled conversation approaches the model's context budget, the
//! request history is rewritten in layers instead of failing or blindly
//! truncating:
//!
//! - L1: identical tool calls keep only their latest result;
//! - L2: repeated failures keep one representative error;
//! - L3: long error stacks keep the first line and the root-cause tail;
//! - L4: expired signed thinking blocks are dropped and oversized successful
//!   outputs keep a head and tail;
//! - L5: the original task, the latest user instruction and the newest
//!   messages are pinned, and a Remember/Fix/Forget resume brief is injected
//!   into the system prompt.
//!
//! Only the request context is rewritten. The durable session transcript is
//! never modified, so the resume brief can point at it for the full record.
//! Tool-use blocks are never removed: their results are rewritten in place,
//! which keeps every tool_use/tool_result pair valid for the provider.

use std::collections::{HashMap, HashSet};

use phi_domain::message::{ChatMessage, ContentBlock, Role};

/// Successful outputs above this size keep a head and a tail.
const MAX_OUTPUT_CHARS: usize = 4_000;
const OUTPUT_HEAD_CHARS: usize = 2_400;
const OUTPUT_TAIL_CHARS: usize = 1_200;
/// Error outputs above this size keep the first line and the last lines.
const MAX_ERROR_CHARS: usize = 800;
const ERROR_TAIL_LINES: usize = 5;
/// Signed thinking blocks belong to recent turns only; providers do not need
/// old ones replayed.
const KEEP_THINKING_MESSAGES: usize = 2;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct CompactionReport {
    pub before_chars: usize,
    pub after_chars: usize,
    pub duplicate_results: usize,
    pub repeated_failures: usize,
    pub truncated_errors: usize,
    pub compressed_outputs: usize,
    pub dropped_thinking: usize,
    pub remember: usize,
    pub fix: usize,
    pub forget: usize,
}

impl CompactionReport {
    pub(super) fn changed(&self) -> bool {
        self.duplicate_results > 0
            || self.repeated_failures > 0
            || self.truncated_errors > 0
            || self.compressed_outputs > 0
            || self.dropped_thinking > 0
            || self.after_chars < self.before_chars
    }
}

pub(super) struct CompactedContext {
    pub messages: Vec<ChatMessage>,
    /// Remember/Fix/Forget block for the system prompt.
    pub resume: String,
    pub report: CompactionReport,
}

struct CallMeta {
    name: String,
    key: String,
    /// (message index, block index) of the tool result.
    result: Option<(usize, usize)>,
    is_error: bool,
}

pub(super) fn compact(mut messages: Vec<ChatMessage>, keep_recent: usize) -> CompactedContext {
    let before_chars = serialized_chars(&messages);
    let pinned = pinned_messages(&messages, keep_recent);
    let dropped_thinking = drop_expired_thinking(&mut messages, &pinned);

    let calls = collect_calls(&messages);
    let mut touched: HashSet<String> = HashSet::new();
    let mut duplicate_results = 0usize;
    let mut repeated_failures = 0usize;

    // L1: identical successful tool calls keep the latest result.
    let mut groups: HashMap<(String, String), Vec<String>> = HashMap::new();
    for (call_id, meta) in &calls {
        if meta.is_error || meta.result.is_none() {
            continue;
        }
        groups
            .entry((meta.name.clone(), meta.key.clone()))
            .or_default()
            .push(call_id.clone());
    }
    for group in groups.values_mut() {
        group.sort_by_key(|call_id| result_index(&calls, call_id));
    }
    for group in groups.values() {
        if group.len() < 2 {
            continue;
        }
        let Some(keep_id) = group.last().cloned() else {
            continue;
        };
        for call_id in &group[..group.len() - 1] {
            if call_id == &keep_id {
                continue;
            }
            let Some(meta) = calls.get(call_id) else {
                continue;
            };
            let Some((message_index, block_index)) = meta.result else {
                continue;
            };
            if pinned.contains(&message_index) {
                continue;
            }
            set_result_content(
                &mut messages,
                message_index,
                block_index,
                format!(
                    "(duplicate call: identical {name} input as a later call; output omitted to save context)",
                    name = meta.name
                ),
            );
            touched.insert(call_id.clone());
            duplicate_results += 1;
        }
    }

    // L2: repeated failures keep the first representative error.
    let mut failures: HashMap<(String, String), Vec<String>> = HashMap::new();
    for (call_id, meta) in &calls {
        if !meta.is_error || meta.result.is_none() {
            continue;
        }
        failures
            .entry((meta.name.clone(), meta.key.clone()))
            .or_default()
            .push(call_id.clone());
    }
    for group in failures.values_mut() {
        group.sort_by_key(|call_id| result_index(&calls, call_id));
    }
    for group in failures.values() {
        let Some(first_id) = group.first().cloned() else {
            continue;
        };
        for call_id in group.iter().skip(1) {
            let Some(meta) = calls.get(call_id) else {
                continue;
            };
            let Some((message_index, block_index)) = meta.result else {
                continue;
            };
            if pinned.contains(&message_index) || touched.contains(call_id) {
                continue;
            }
            set_result_content(
                &mut messages,
                message_index,
                block_index,
                format!(
                    "(repeated failure: same {name} input as call {first_id}; full error omitted)",
                    name = meta.name
                ),
            );
            touched.insert(call_id.clone());
            repeated_failures += 1;
        }
    }

    // L3 and L4: bound individual oversized results.
    let mut truncated_errors = 0usize;
    let mut compressed_outputs = 0usize;
    for (call_id, meta) in &calls {
        let Some((message_index, block_index)) = meta.result else {
            continue;
        };
        if pinned.contains(&message_index) || touched.contains(call_id) {
            continue;
        }
        let content = match block_at(&messages, message_index, block_index) {
            Some(ContentBlock::ToolResult { content, .. }) => content.clone(),
            _ => continue,
        };
        if meta.is_error && content.chars().count() > MAX_ERROR_CHARS {
            let next = truncate_error(&content);
            if next != content {
                set_result_content(&mut messages, message_index, block_index, next);
                truncated_errors += 1;
            }
        } else if !meta.is_error && content.chars().count() > MAX_OUTPUT_CHARS {
            set_result_content(
                &mut messages,
                message_index,
                block_index,
                compress_output(&content),
            );
            compressed_outputs += 1;
        }
    }

    let after_chars = serialized_chars(&messages);
    let mut report = CompactionReport {
        before_chars,
        after_chars,
        duplicate_results,
        repeated_failures,
        truncated_errors,
        compressed_outputs,
        dropped_thinking,
        ..Default::default()
    };
    let resume = build_resume(&messages, &calls, &mut report);
    CompactedContext {
        messages,
        resume,
        report,
    }
}

fn serialized_chars(messages: &[ChatMessage]) -> usize {
    serde_json::to_string(messages)
        .map(|raw| raw.chars().count())
        .unwrap_or(0)
}

fn is_user_task(message: &ChatMessage) -> bool {
    message.role == Role::User
        && message
            .blocks
            .iter()
            .any(|block| matches!(block, ContentBlock::Text { text } if !text.trim().is_empty()))
}

fn pinned_messages(messages: &[ChatMessage], keep_recent: usize) -> HashSet<usize> {
    let mut pinned = HashSet::new();
    if let Some(task) = messages.iter().position(is_user_task) {
        pinned.insert(task);
    }
    let start = messages.len().saturating_sub(keep_recent);
    for index in start..messages.len() {
        pinned.insert(index);
    }
    pinned
}

fn drop_expired_thinking(messages: &mut [ChatMessage], pinned: &HashSet<usize>) -> usize {
    let assistant: Vec<usize> = messages
        .iter()
        .enumerate()
        .filter(|(_, message)| message.role == Role::Assistant)
        .map(|(index, _)| index)
        .collect();
    let keep_from = assistant.len().saturating_sub(KEEP_THINKING_MESSAGES);
    let keep: HashSet<usize> = assistant[keep_from..].iter().copied().collect();
    let mut dropped = 0usize;
    for (index, message) in messages.iter_mut().enumerate() {
        if message.role != Role::Assistant || keep.contains(&index) || pinned.contains(&index) {
            continue;
        }
        let has_tool_use = message
            .blocks
            .iter()
            .any(|block| matches!(block, ContentBlock::ToolUse { .. }));
        if has_tool_use {
            // Tool-use blocks stay in the compacted request, so keep their
            // signed thinking blocks too: Anthropic interleaved thinking and
            // Gemini-backed Anthropic proxies require signatures on earlier
            // tool calls.
            continue;
        }
        let has_plain = message.blocks.iter().any(|block| {
            !matches!(
                block,
                ContentBlock::Thinking { .. } | ContentBlock::RedactedThinking { .. }
            )
        });
        if !has_plain {
            // Never leave an empty assistant message behind.
            continue;
        }
        let before = message.blocks.len();
        message.blocks.retain(|block| {
            !matches!(
                block,
                ContentBlock::Thinking { .. } | ContentBlock::RedactedThinking { .. }
            )
        });
        dropped += before - message.blocks.len();
    }
    dropped
}

fn collect_calls(messages: &[ChatMessage]) -> HashMap<String, CallMeta> {
    let mut calls: HashMap<String, CallMeta> = HashMap::new();
    for message in messages {
        for block in &message.blocks {
            if let ContentBlock::ToolUse {
                id, name, input, ..
            } = block
            {
                calls.insert(
                    id.clone(),
                    CallMeta {
                        name: name.clone(),
                        key: canonical_input(input),
                        result: None,
                        is_error: false,
                    },
                );
            }
        }
    }
    for (message_index, message) in messages.iter().enumerate() {
        for (block_index, block) in message.blocks.iter().enumerate() {
            if let ContentBlock::ToolResult {
                tool_use_id,
                is_error,
                ..
            } = block
                && let Some(meta) = calls.get_mut(tool_use_id)
            {
                meta.result = Some((message_index, block_index));
                meta.is_error = *is_error;
            }
        }
    }
    calls
}

fn canonical_input(input: &serde_json::Value) -> String {
    let raw = serde_json::to_string(input).unwrap_or_default();
    raw.chars().take(512).collect()
}

fn result_index(calls: &HashMap<String, CallMeta>, call_id: &str) -> usize {
    calls
        .get(call_id)
        .and_then(|meta| meta.result)
        .map(|(message, _)| message)
        .unwrap_or(0)
}

fn block_at(
    messages: &[ChatMessage],
    message_index: usize,
    block_index: usize,
) -> Option<&ContentBlock> {
    messages
        .get(message_index)
        .and_then(|message| message.blocks.get(block_index))
}

fn set_result_content(
    messages: &mut [ChatMessage],
    message_index: usize,
    block_index: usize,
    content: String,
) {
    if let Some(ContentBlock::ToolResult {
        content: current, ..
    }) = messages
        .get_mut(message_index)
        .and_then(|message| message.blocks.get_mut(block_index))
    {
        *current = content;
    }
}

fn truncate_error(content: &str) -> String {
    let lines: Vec<&str> = content
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    if lines.len() <= ERROR_TAIL_LINES + 1 {
        return content.to_string();
    }
    let head = lines[0];
    let tail = lines[lines.len() - ERROR_TAIL_LINES..].join("\n");
    format!(
        "{head}\n… ({} lines elided; root cause below)\n{tail}",
        lines.len() - ERROR_TAIL_LINES - 1
    )
}

fn compress_output(content: &str) -> String {
    let chars: Vec<char> = content.chars().collect();
    if chars.len() <= OUTPUT_HEAD_CHARS + OUTPUT_TAIL_CHARS {
        return content.to_string();
    }
    let head: String = chars[..OUTPUT_HEAD_CHARS].iter().collect();
    let tail: String = chars[chars.len() - OUTPUT_TAIL_CHARS..].iter().collect();
    format!(
        "{head}\n… ({} characters elided; the full output remains in the session journal)\n{tail}",
        chars.len() - OUTPUT_HEAD_CHARS - OUTPUT_TAIL_CHARS
    )
}

fn message_text(message: &ChatMessage) -> String {
    message
        .blocks
        .iter()
        .filter_map(|block| match block {
            ContentBlock::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Build the post-compaction resume brief. The three buckets are mutually
/// exclusive: what still steers the task, what is still broken, and what was
/// dropped from the request (the journal keeps it).
fn build_resume(
    messages: &[ChatMessage],
    calls: &HashMap<String, CallMeta>,
    report: &mut CompactionReport,
) -> String {
    let task = messages
        .iter()
        .find(|message| is_user_task(message))
        .map(message_text)
        .map(|text| squeeze(&text, 500));
    let latest_user = messages
        .iter()
        .rev()
        .filter(|message| message.role == Role::User)
        .map(message_text)
        .find(|text| !text.trim().is_empty())
        .map(|text| squeeze(&text, 500))
        .filter(|text| Some(text) != task.as_ref());
    let last_assistant = messages
        .iter()
        .rev()
        .filter(|message| message.role == Role::Assistant)
        .map(message_text)
        .find(|text| !text.trim().is_empty())
        .map(|text| squeeze(&text, 400));

    let mut remember = Vec::new();
    if let Some(task) = &task {
        remember.push(format!("- Task: {task}"));
    }
    if let Some(latest) = &latest_user {
        remember.push(format!("- Latest user instruction: {latest}"));
    }
    if let Some(assistant) = &last_assistant {
        remember.push(format!("- Last assistant update: {assistant}"));
    }

    // Unresolved fixes: an error result with no later success for the same
    // tool and input. These are the obligations still open with evidence.
    let mut fix = Vec::new();
    let mut errors: Vec<(&str, &CallMeta)> = calls
        .iter()
        .filter(|(_, meta)| meta.is_error && meta.result.is_some())
        .map(|(call_id, meta)| (call_id.as_str(), meta))
        .collect();
    errors.sort_by_key(|(_, meta)| meta.result.map(|(message, _)| message).unwrap_or(0));
    let mut seen: HashSet<(String, String)> = HashSet::new();
    for (_, meta) in errors.iter().rev() {
        if fix.len() >= 3 {
            break;
        }
        if !seen.insert((meta.name.clone(), meta.key.clone())) {
            continue;
        }
        let result_index = meta.result.map(|(message, _)| message).unwrap_or(0);
        let resolved = calls.values().any(|other| {
            !other.is_error
                && other.name == meta.name
                && other.key == meta.key
                && other.result.map(|(message, _)| message).unwrap_or(0) > result_index
        });
        if resolved {
            continue;
        }
        let Some((message_index, block_index)) = meta.result else {
            continue;
        };
        let Some(ContentBlock::ToolResult { content, .. }) =
            block_at(messages, message_index, block_index)
        else {
            continue;
        };
        let first_line = content.lines().next().unwrap_or("").trim();
        if first_line.is_empty() {
            continue;
        }
        fix.push(format!("- {}: {}", meta.name, squeeze(first_line, 200)));
    }

    report.remember = remember.len();
    report.fix = fix.len();
    report.forget = report.duplicate_results
        + report.repeated_failures
        + report.truncated_errors
        + report.compressed_outputs
        + report.dropped_thinking;
    if remember.is_empty() && fix.is_empty() && report.forget == 0 {
        return String::new();
    }

    let mut out = String::from("## Resume state (compacted context)\n");
    out.push_str(
        "The conversation history was compacted automatically to fit the context window; \
         the full transcript remains in the session journal.\n",
    );
    if !remember.is_empty() {
        out.push_str("Remember:\n");
        for line in &remember {
            out.push_str(line);
            out.push('\n');
        }
    }
    if !fix.is_empty() {
        out.push_str("Fix (unresolved):\n");
        for line in &fix {
            out.push_str(line);
            out.push('\n');
        }
    }
    out.push_str(&format!(
        "Forget: {} duplicate outputs, {} repeated failures, {} long errors truncated, \
         {} large outputs shortened, {} old reasoning blocks dropped, {} characters elided.\n",
        report.duplicate_results,
        report.repeated_failures,
        report.truncated_errors,
        report.compressed_outputs,
        report.dropped_thinking,
        report.before_chars.saturating_sub(report.after_chars)
    ));
    out
}

fn squeeze(text: &str, max_chars: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= max_chars {
        return text;
    }
    let mut out: String = text.chars().take(max_chars).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn call(id: &str, name: &str, input: serde_json::Value) -> ContentBlock {
        ContentBlock::ToolUse {
            id: id.to_string(),
            name: name.to_string(),
            input,
            signature: String::new(),
        }
    }

    fn assistant(blocks: Vec<ContentBlock>) -> ChatMessage {
        ChatMessage {
            role: Role::Assistant,
            blocks,
        }
    }

    fn user(blocks: Vec<ContentBlock>) -> ChatMessage {
        ChatMessage {
            role: Role::User,
            blocks,
        }
    }

    fn result_block(id: &str, content: &str, is_error: bool) -> ContentBlock {
        ContentBlock::tool_result(id, content, is_error)
    }

    fn padding(rounds: usize) -> Vec<ChatMessage> {
        // Newest messages are pinned, so tests add filler rounds to push the
        // interesting messages outside the pinned window.
        let mut messages = Vec::new();
        for index in 0..rounds {
            messages.push(assistant(vec![call(
                &format!("fill_call_{index}"),
                "Glob",
                json!({ "path": format!("fill-{index}") }),
            )]));
            messages.push(user(vec![result_block(
                &format!("fill_call_{index}"),
                "ok",
                false,
            )]));
        }
        messages
    }

    #[test]
    fn dedupes_repeated_reads_and_keeps_pairs() {
        let mut messages = vec![ChatMessage::user_text("inspect the workspace")];
        for index in 0..3 {
            messages.push(assistant(vec![call(
                &format!("read_{index}"),
                "Read",
                json!({ "path": "Cargo.toml" }),
            )]));
            messages.push(user(vec![result_block(
                &format!("read_{index}"),
                &"x".repeat(200),
                false,
            )]));
        }
        messages.extend(padding(4));
        let compacted = compact(messages, 6);
        assert_eq!(compacted.report.duplicate_results, 2);
        let mut results = Vec::new();
        for message in &compacted.messages {
            for block in &message.blocks {
                if let ContentBlock::ToolResult { content, .. } = block {
                    results.push(content.clone());
                }
            }
        }
        assert!(results[0].contains("duplicate call"), "{results:?}");
        assert!(results[1].contains("duplicate call"), "{results:?}");
        assert_eq!(results[2], "x".repeat(200));
        let uses = compacted
            .messages
            .iter()
            .flat_map(|message| &message.blocks)
            .filter(|block| matches!(block, ContentBlock::ToolUse { .. }))
            .count();
        assert_eq!(uses, results.len(), "every tool_use still has a result");
    }

    #[test]
    fn collapses_failures_and_truncates_error_stacks() {
        let stack = (0..200)
            .map(|index| format!("frame {index}"))
            .collect::<Vec<_>>()
            .join("\n");
        let mut messages = vec![ChatMessage::user_text("build the project")];
        for index in 0..3 {
            messages.push(assistant(vec![call(
                &format!("fail_{index}"),
                "Bash",
                json!({ "command": "cargo build" }),
            )]));
            messages.push(user(vec![result_block(
                &format!("fail_{index}"),
                &format!("error: build failed\n{stack}"),
                true,
            )]));
        }
        messages.extend(padding(4));
        let compacted = compact(messages, 6);
        assert_eq!(compacted.report.repeated_failures, 2);
        assert_eq!(compacted.report.truncated_errors, 1);
        let mut contents = Vec::new();
        for message in &compacted.messages {
            for block in &message.blocks {
                if let ContentBlock::ToolResult { content, .. } = block {
                    contents.push(content.clone());
                }
            }
        }
        assert!(contents[0].len() < 400, "first error keeps the tail only");
        assert!(contents[0].contains("frame 199"), "{}", contents[0]);
        assert!(contents[1].contains("repeated failure"));
    }

    #[test]
    fn drops_expired_thinking_and_builds_resume_buckets() {
        let thinking = ContentBlock::Thinking {
            thinking: "secret chain of thought".to_string(),
            signature: "sig".to_string(),
        };
        let mut messages = vec![ChatMessage::user_text("fix the failing test")];
        messages.push(assistant(vec![
            thinking.clone(),
            call("old_call", "Read", json!({ "path": "src/lib.rs" })),
        ]));
        messages.push(user(vec![result_block("old_call", "file body", false)]));
        messages.push(assistant(vec![
            thinking.clone(),
            ContentBlock::text("I will run the test."),
        ]));
        messages.push(assistant(vec![call(
            "new_call",
            "Bash",
            json!({ "command": "cargo test" }),
        )]));
        messages.push(user(vec![result_block(
            "new_call",
            "error: test failed\nassertion failed",
            true,
        )]));
        messages.extend(padding(4));
        let compacted = compact(messages, 6);
        assert_eq!(compacted.report.dropped_thinking, 1);
        assert!(
            compacted.resume.contains("Remember:"),
            "{}",
            compacted.resume
        );
        assert!(compacted.resume.contains("fix the failing test"));
        assert!(
            compacted.resume.contains("Fix (unresolved):"),
            "{}",
            compacted.resume
        );
        assert!(compacted.resume.contains("Bash"));
        assert!(compacted.resume.contains("Forget:"));
        // The tool-calling assistant turn keeps its signed thinking block so
        // its tool_use retains its thought signature.
        assert!(compacted.messages[1].blocks.iter().any(
            |block| matches!(block, ContentBlock::Thinking { signature, .. } if signature == "sig")
        ));
        // The older text-only assistant turn drops its expired thinking block.
        assert!(
            !compacted.messages[3]
                .blocks
                .iter()
                .any(|block| matches!(block, ContentBlock::Thinking { .. }))
        );
    }
}

use std::path::Path;
use std::sync::Arc;

use phi_contracts::SLOT_CONTEXT_CONTRIBUTOR;
use phi_contracts::ports::{AssembledContext, ContextPort, SandboxPort};
use phi_contracts::util::truncate_chars;
use phi_domain::message::{ChatMessage, ContentBlock, Role};
use phi_kernel::lifecycle::{Plugin, PluginContext};
use phi_kernel::registry::Contribution;

pub struct DefaultContextPlugin {
    sandbox: Arc<dyn SandboxPort>,
}

impl DefaultContextPlugin {
    pub fn new(sandbox: Arc<dyn SandboxPort>) -> Self {
        Self { sandbox }
    }
}

impl Plugin for DefaultContextPlugin {
    fn id(&self) -> &'static str {
        "plugin-context"
    }

    fn activate(&self, _ctx: &PluginContext) -> Result<Vec<Contribution>, String> {
        Ok(vec![Contribution {
            plugin_id: self.id().to_string(),
            slot: SLOT_CONTEXT_CONTRIBUTOR.to_string(),
            id: "default".to_string(),
        }])
    }
}

const MAX_PROJECT_INSTRUCTIONS: usize = 8_000;

impl ContextPort for DefaultContextPlugin {
    fn assemble(
        &self,
        history: Vec<ChatMessage>,
        workspace: &Path,
        max_history_units: usize,
    ) -> AssembledContext {
        let mut system = String::new();
        system.push_str(
            "You are phi-agent, a local-first coding agent running on the user's machine.\n",
        );
        system.push_str(&format!(
            "Workspace (all tool paths are relative to it): {}\n\n",
            workspace.display()
        ));
        system.push_str(
            "Rules:\n\
             - Use the provided tools to inspect and modify files. Never claim a file changed without a tool call.\n\
             - Read, Write, Edit, Glob, Grep and read-only or project verification Bash commands run automatically inside the workspace. Other Bash commands, including any command that references a path outside the workspace, require human approval, so state why you need them.\n\
             - Prefer Edit for targeted changes to existing files; use Write only to create a file or rewrite it entirely. Preserve existing project conventions.\n\
             - After modifying code, run a relevant verification command (test/build/lint) and report the actual result.\n\
             - When a deliverable file should reach the user (a report, document, page, table), write it inside the workspace and publish it with ArtifactPublish so it appears in the conversation; summarize it in one sentence instead of pasting its content.\n\
             - Do not attempt to access paths outside the workspace; file tool calls are denied, and Bash commands that reference outside paths are never auto-approved.\n\
             - When the task is complete, reply with a concise summary of changes and verification results.\n\n",
        );

        for name in ["AGENTS.md", "CLAUDE.md", ".phi/AGENTS.md"] {
            // Project instructions are workspace content: resolve them through
            // the sandbox so a junction/symlink cannot smuggle in a file from
            // outside the workspace.
            let path = match self.sandbox.resolve_path(workspace, name) {
                Ok(path) => path,
                Err(_) => continue,
            };
            if let Ok(text) = std::fs::read_to_string(&path) {
                system.push_str(&format!("Project instructions ({name}):\n"));
                system.push_str(&truncate_chars(&text, MAX_PROJECT_INSTRUCTIONS));
                system.push_str("\n\n");
            }
        }

        let messages = trim_history(history, max_history_units);
        AssembledContext { system, messages }
    }
}

/// Estimate the token cost of a string. ASCII text averages roughly four
/// characters per token, while CJK text averages roughly one character per
/// token. Weighing non-ASCII characters ×4 and dividing by four keeps both
/// cases close to the provider tokenizer, instead of assuming one character
/// per token everywhere.
fn text_cost(text: &str) -> usize {
    text.chars()
        .map(|ch| if ch.is_ascii() { 1 } else { 4 })
        .sum::<usize>()
        .div_ceil(4)
}

/// Estimated token cost of a message: the weighted text of every block plus a
/// small per-message overhead for role markers and structural framing. Images
/// count as a flat estimate because their encoded size is unknown here.
fn message_cost(message: &ChatMessage) -> usize {
    let content = message
        .blocks
        .iter()
        .map(|block| match block {
            ContentBlock::Text { text } => text_cost(text),
            ContentBlock::Thinking {
                thinking,
                signature,
            } => text_cost(thinking) + text_cost(signature),
            ContentBlock::RedactedThinking { data } => text_cost(data),
            ContentBlock::ToolUse { name, input, .. } => {
                text_cost(name) + text_cost(&input.to_string())
            }
            ContentBlock::ToolResult { content, .. } => text_cost(content),
            ContentBlock::Image { .. } | ContentBlock::Media { .. } => 1_500,
        })
        .sum::<usize>();
    (content + 8).max(1)
}

/// Estimated token cost of a message list, in the same units as the history
/// budget. The compaction trigger consumes this so it compares like with like
/// against a budget that is no longer counted in raw characters.
pub(crate) fn messages_cost(messages: &[ChatMessage]) -> usize {
    messages.iter().map(message_cost).sum()
}

fn is_user_task(message: &ChatMessage) -> bool {
    message.role == Role::User
        && message
            .blocks
            .iter()
            .any(|block| matches!(block, ContentBlock::Text { text } if !text.trim().is_empty()))
}

fn trim_history(history: Vec<ChatMessage>, max_history_units: usize) -> Vec<ChatMessage> {
    // The first user text message is the task. It is always retained: trimming
    // the oldest messages first would otherwise drop the only description of
    // what the agent is supposed to do in a long run.
    let task_index = history.iter().position(is_user_task);
    let task = task_index.map(|index| history[index].clone());
    let task_size = task.as_ref().map(message_cost).unwrap_or(0);
    let budget = max_history_units.saturating_sub(task_size);

    let mut kept: Vec<ChatMessage> = Vec::new();
    let mut total = 0usize;
    for (index, message) in history.into_iter().enumerate().rev() {
        if Some(index) == task_index {
            continue;
        }
        let size = message_cost(&message);
        if total + size > budget && !kept.is_empty() {
            break;
        }
        total += size;
        kept.push(message);
    }
    kept.reverse();

    // Never start with an orphan tool_result (its tool_use was trimmed away).
    while kept.first().map(|m| {
        m.role == Role::User
            && !m.blocks.is_empty()
            && m.blocks
                .iter()
                .all(|b| matches!(b, ContentBlock::ToolResult { .. }))
    }) == Some(true)
    {
        kept.remove(0);
    }

    if let Some(task) = task {
        kept.insert(0, task);
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn drops_orphan_tool_result_prefix() {
        let history = vec![
            ChatMessage {
                role: Role::User,
                blocks: vec![ContentBlock::tool_result("call-1", "result", false)],
            },
            ChatMessage::user_text("hello"),
        ];
        let trimmed = trim_history(history, 100_000);
        assert_eq!(trimmed.len(), 1);
        assert_eq!(trimmed[0].role, Role::User);
    }

    #[test]
    fn keeps_tool_use_and_result_pairs() {
        let history = vec![ChatMessage {
            role: Role::Assistant,
            blocks: vec![ContentBlock::ToolUse {
                id: "call-1".to_string(),
                name: "Glob".to_string(),
                input: json!({}),
                signature: String::new(),
            }],
        }];
        let trimmed = trim_history(history, 100_000);
        assert_eq!(trimmed.len(), 1);
    }

    #[test]
    fn never_drops_the_original_task() {
        let mut history = vec![ChatMessage::user_text("fix the failing test")];
        for index in 0..40 {
            history.push(ChatMessage::user_text(format!(
                "tool result {index}: {}",
                "x".repeat(400)
            )));
        }
        let trimmed = trim_history(history, 2_000);
        match &trimmed[0].blocks[0] {
            ContentBlock::Text { text } => assert_eq!(text, "fix the failing test"),
            other => panic!("first message must be the task, got {other:?}"),
        }
        let total: usize = trimmed.iter().map(message_cost).sum();
        assert!(
            total <= 2_000,
            "trimmed history should fit the budget, got {total} units"
        );
    }

    #[test]
    fn message_cost_weights_cjk_and_images() {
        // 400 ASCII characters are ~100 tokens; the same count of CJK
        // characters is ~400 tokens. A flat image cost dominates text.
        let ascii = ChatMessage::user_text("x".repeat(400));
        let cjk = ChatMessage::user_text("字".repeat(400));
        assert_eq!(message_cost(&ascii), 108);
        assert_eq!(message_cost(&cjk), 408);

        let image = ChatMessage {
            role: Role::User,
            blocks: vec![ContentBlock::image("asset-1", "image/png")],
        };
        assert_eq!(message_cost(&image), 1_508);
    }
}

//! Pure transcript projection turning a `SessionDetail` into stable flat rows
//! for the virtualized NSH `List`.

use std::collections::{HashMap, HashSet};

use chrono::DateTime;
use phi_domain::{
    message::{ContentBlock, Role},
    view::{MessageView, PendingApprovalView, RunState, RunView},
};
use phi_node::SessionDetail;
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct ToolResultInfo {
    pub content: String,
    pub is_error: bool,
}

#[derive(Clone, Debug)]
pub enum ActivityItem {
    Thinking {
        key: String,
        text: String,
        duration_ms: u64,
    },
    Tool {
        key: String,
        tool_use_id: String,
        name: String,
        input: Value,
    },
    OrphanResult {
        key: String,
        tool_use_id: String,
        content: String,
        is_error: bool,
    },
}

#[derive(Clone, Debug)]
pub enum TranscriptRow {
    User {
        key: String,
        text: String,
        image_ids: Vec<String>,
        ts: String,
    },
    AssistantText {
        key: String,
        text: String,
        ts: String,
    },
    Image {
        key: String,
        asset_id: String,
    },
    RedactedThinking {
        key: String,
    },
    Artifact {
        key: String,
        tool_use_id: String,
        input: Value,
    },
    GeneratedImages {
        key: String,
        tool_use_id: String,
    },
    ActivityGroup {
        key: String,
        items: Vec<ActivityItem>,
    },
    RunNotice {
        key: String,
        run: RunView,
    },
    Stream {
        key: String,
    },
    Approval {
        key: String,
        approval: PendingApprovalView,
    },
    Pending {
        key: String,
    },
}

impl TranscriptRow {
    pub fn key(&self) -> &str {
        match self {
            Self::User { key, .. }
            | Self::AssistantText { key, .. }
            | Self::Image { key, .. }
            | Self::RedactedThinking { key }
            | Self::Artifact { key, .. }
            | Self::GeneratedImages { key, .. }
            | Self::ActivityGroup { key, .. }
            | Self::RunNotice { key, .. }
            | Self::Stream { key }
            | Self::Approval { key, .. }
            | Self::Pending { key } => key,
        }
    }
}

pub struct ProjectedTranscript {
    pub rows: Vec<TranscriptRow>,
    pub tool_results: HashMap<String, ToolResultInfo>,
}

pub fn is_failed_run(run: &RunView) -> bool {
    matches!(
        run.state,
        RunState::Failed | RunState::Aborted | RunState::AwaitingReconciliation
    )
}

pub fn is_active_run(run: &RunView) -> bool {
    matches!(run.state, RunState::Scheduled | RunState::Running)
}

pub fn project_transcript(
    detail: &SessionDetail,
    stream_visible: bool,
    run_active: bool,
) -> ProjectedTranscript {
    let messages = &detail.session.messages;
    let mut tool_use_ids = HashSet::new();
    let mut tool_results: HashMap<String, ToolResultInfo> = HashMap::new();

    for msg in messages {
        for block in &msg.blocks {
            match block {
                ContentBlock::ToolUse { id, .. } => {
                    tool_use_ids.insert(id.clone());
                }
                ContentBlock::ToolResult {
                    tool_use_id,
                    content,
                    is_error,
                } => {
                    tool_results.insert(
                        tool_use_id.clone(),
                        ToolResultInfo {
                            content: content.clone(),
                            is_error: *is_error,
                        },
                    );
                }
                _ => {}
            }
        }
    }

    let running_tool = tool_use_ids.iter().any(|id| !tool_results.contains_key(id));

    // Anchor failed/aborted or retrying main-thread runs right after their turn's last message.
    let notices: Vec<&RunView> = detail
        .session
        .runs
        .iter()
        .filter(|run| {
            run.thread_id.as_deref().unwrap_or("main") == "main"
                && (is_failed_run(run) || (is_active_run(run) && run.retry_error.is_some()))
        })
        .collect();

    let mut last_msg_for_turn: HashMap<&str, usize> = HashMap::new();
    for (idx, msg) in messages.iter().enumerate() {
        if msg.thread_id.as_deref().unwrap_or("main") == "main" {
            if let Some(turn_id) = msg.turn_id.as_deref() {
                last_msg_for_turn.insert(turn_id, idx);
            }
        }
    }

    let mut notices_at: HashMap<usize, Vec<&RunView>> = HashMap::new();
    let mut unmatched_notices: Vec<&RunView> = Vec::new();
    for run in notices {
        if let Some(&idx) = last_msg_for_turn.get(run.turn_id.as_str()) {
            notices_at.entry(idx).or_default().push(run);
        } else {
            unmatched_notices.push(run);
        }
    }

    enum RawRow {
        Normal(TranscriptRow),
        Activity(ActivityItem),
    }

    let mut raw: Vec<RawRow> = Vec::new();
    let mut prev_ts_ms: Option<i64> = None;

    for (msg_idx, msg) in messages.iter().enumerate() {
        if msg.thread_id.as_deref().unwrap_or("main") != "main" {
            continue;
        }
        let msg_ts_ms = DateTime::parse_from_rfc3339(&msg.ts)
            .ok()
            .map(|dt| dt.timestamp_millis());
        let delta_ms = match (prev_ts_ms, msg_ts_ms) {
            (Some(prev), Some(curr)) if curr > prev => (curr - prev) as u64,
            _ => 0,
        };
        if msg_ts_ms.is_some() {
            prev_ts_ms = msg_ts_ms;
        }

        if msg.role == Role::User {
            let text = user_text(msg);
            let image_ids: Vec<String> = msg
                .blocks
                .iter()
                .filter_map(|b| match b {
                    ContentBlock::Image { asset_id, .. } => Some(asset_id.clone()),
                    _ => None,
                })
                .collect();
            if !text.is_empty() || !image_ids.is_empty() {
                raw.push(RawRow::Normal(TranscriptRow::User {
                    key: format!("user:{}", msg.id),
                    text,
                    image_ids,
                    ts: msg.ts.clone(),
                }));
            }
            for (block_idx, block) in msg.blocks.iter().enumerate() {
                if let ContentBlock::ToolResult {
                    tool_use_id,
                    content,
                    is_error,
                } = block
                {
                    if !tool_use_ids.contains(tool_use_id) {
                        raw.push(RawRow::Activity(ActivityItem::OrphanResult {
                            key: format!("result:{}:{block_idx}", msg.id),
                            tool_use_id: tool_use_id.clone(),
                            content: content.clone(),
                            is_error: *is_error,
                        }));
                    }
                }
            }
        } else {
            let mut duration_assigned = false;
            for (block_idx, block) in msg.blocks.iter().enumerate() {
                let bkey = format!("{}:{}:{block_idx}", block_tag(block), msg.id);
                match block {
                    ContentBlock::Text { text } => {
                        if !text.trim().is_empty() {
                            raw.push(RawRow::Normal(TranscriptRow::AssistantText {
                                key: bkey,
                                text: text.clone(),
                                ts: msg.ts.clone(),
                            }));
                        }
                    }
                    ContentBlock::Thinking { thinking, .. } => {
                        if !thinking.trim().is_empty() {
                            let dur = if duration_assigned { 0 } else { delta_ms };
                            duration_assigned = true;
                            raw.push(RawRow::Activity(ActivityItem::Thinking {
                                key: bkey,
                                text: thinking.clone(),
                                duration_ms: dur,
                            }));
                        }
                    }
                    ContentBlock::RedactedThinking { .. } => {
                        raw.push(RawRow::Normal(TranscriptRow::RedactedThinking {
                            key: bkey,
                        }));
                    }
                    ContentBlock::Image { asset_id, .. } => {
                        raw.push(RawRow::Normal(TranscriptRow::Image {
                            key: bkey,
                            asset_id: asset_id.clone(),
                        }));
                    }
                    ContentBlock::ToolUse { id, name, input } => {
                        if name == "ArtifactPublish" || name == "artifact_publish" {
                            raw.push(RawRow::Normal(TranscriptRow::Artifact {
                                key: bkey,
                                tool_use_id: id.clone(),
                                input: input.clone(),
                            }));
                        } else {
                            raw.push(RawRow::Activity(ActivityItem::Tool {
                                key: bkey,
                                tool_use_id: id.clone(),
                                name: name.clone(),
                                input: input.clone(),
                            }));
                            if name == "ImageGenerate" || name == "image_generate" {
                                raw.push(RawRow::Normal(TranscriptRow::GeneratedImages {
                                    key: format!("generated:{id}"),
                                    tool_use_id: id.clone(),
                                }));
                            }
                        }
                    }
                    ContentBlock::ToolResult {
                        tool_use_id,
                        content,
                        is_error,
                    } => {
                        if !tool_use_ids.contains(tool_use_id) {
                            raw.push(RawRow::Activity(ActivityItem::OrphanResult {
                                key: bkey,
                                tool_use_id: tool_use_id.clone(),
                                content: content.clone(),
                                is_error: *is_error,
                            }));
                        }
                    }
                }
            }
        }

        if let Some(runs) = notices_at.get(&msg_idx) {
            for run in runs {
                raw.push(RawRow::Normal(TranscriptRow::RunNotice {
                    key: format!("run:{}", run.id),
                    run: (*run).clone(),
                }));
            }
        }
    }

    for run in unmatched_notices {
        raw.push(RawRow::Normal(TranscriptRow::RunNotice {
            key: format!("run:{}", run.id),
            run: run.clone(),
        }));
    }

    // Group adjacent activity items into a single collapsible ActivityGroup.
    let mut rows: Vec<TranscriptRow> = Vec::with_capacity(raw.len() + 4);
    let mut pending_group: Vec<ActivityItem> = Vec::new();
    let flush_group = |pending: &mut Vec<ActivityItem>, out: &mut Vec<TranscriptRow>| {
        if pending.is_empty() {
            return;
        }
        let first_key = match &pending[0] {
            ActivityItem::Thinking { key, .. }
            | ActivityItem::Tool { key, .. }
            | ActivityItem::OrphanResult { key, .. } => key.clone(),
        };
        let items = std::mem::take(pending);
        out.push(TranscriptRow::ActivityGroup {
            key: format!("group:{first_key}"),
            items,
        });
    };

    for entry in raw {
        match entry {
            RawRow::Activity(item) => pending_group.push(item),
            RawRow::Normal(row) => {
                flush_group(&mut pending_group, &mut rows);
                rows.push(row);
            }
        }
    }
    flush_group(&mut pending_group, &mut rows);

    if stream_visible {
        rows.push(TranscriptRow::Stream {
            key: "stream".to_owned(),
        });
    }

    for approval in &detail.pending_approvals {
        rows.push(TranscriptRow::Approval {
            key: format!("approval:{}", approval.id),
            approval: approval.clone(),
        });
    }

    if run_active && !stream_visible && !running_tool && detail.pending_approvals.is_empty() {
        rows.push(TranscriptRow::Pending {
            key: "pending".to_owned(),
        });
    }

    ProjectedTranscript { rows, tool_results }
}

fn user_text(message: &MessageView) -> String {
    message
        .blocks
        .iter()
        .filter_map(|block| match block {
            ContentBlock::Text { text } if !text.trim().is_empty() => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn block_tag(block: &ContentBlock) -> &'static str {
    match block {
        ContentBlock::Text { .. } => "text",
        ContentBlock::Thinking { .. } => "thinking",
        ContentBlock::RedactedThinking { .. } => "redacted",
        ContentBlock::ToolUse { .. } => "tool",
        ContentBlock::ToolResult { .. } => "result",
        ContentBlock::Image { .. } => "image",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phi_domain::view::SessionView;
    use serde_json::json;

    fn sample_detail(messages: Vec<MessageView>) -> SessionDetail {
        SessionDetail {
            session: SessionView {
                id: "sess_1".into(),
                owner_node_id: "node_1".into(),
                title: "Test".into(),
                created_at: "2026-12-13T10:00:00Z".into(),
                updated_at: "2026-12-13T10:00:05Z".into(),
                messages,
                runs: Vec::new(),
                agents: Vec::new(),
                context_usage: None,
            },
            pending_approvals: Vec::new(),
        }
    }

    #[test]
    fn groups_thinking_and_tool_calls_and_pairs_results() {
        let detail = sample_detail(vec![
            MessageView {
                id: "m1".into(),
                turn_id: Some("t1".into()),
                role: Role::User,
                ts: "2026-12-13T10:00:00Z".into(),
                blocks: vec![ContentBlock::text("Read Cargo.toml")],
                thread_id: None,
                agent_id: None,
                to_agent_id: None,
                kind: None,
            },
            MessageView {
                id: "m2".into(),
                turn_id: Some("t1".into()),
                role: Role::Assistant,
                ts: "2026-12-13T10:00:03Z".into(),
                blocks: vec![
                    ContentBlock::Thinking {
                        thinking: "Let me check the file.".into(),
                        signature: "sig".into(),
                    },
                    ContentBlock::ToolUse {
                        id: "call_1".into(),
                        name: "Read".into(),
                        input: json!({ "file_path": "Cargo.toml" }),
                    },
                ],
                thread_id: None,
                agent_id: None,
                to_agent_id: None,
                kind: None,
            },
            MessageView {
                id: "m3".into(),
                turn_id: Some("t1".into()),
                role: Role::User,
                ts: "2026-12-13T10:00:04Z".into(),
                blocks: vec![ContentBlock::tool_result("call_1", "[package]", false)],
                thread_id: None,
                agent_id: None,
                to_agent_id: None,
                kind: None,
            },
            MessageView {
                id: "m4".into(),
                turn_id: Some("t1".into()),
                role: Role::Assistant,
                ts: "2026-12-13T10:00:05Z".into(),
                blocks: vec![ContentBlock::text("Here is your Cargo.toml.")],
                thread_id: None,
                agent_id: None,
                to_agent_id: None,
                kind: None,
            },
        ]);

        let projected = project_transcript(&detail, false, false);
        assert_eq!(projected.rows.len(), 3);
        assert!(matches!(projected.rows[0], TranscriptRow::User { .. }));
        assert!(matches!(
            &projected.rows[1],
            TranscriptRow::ActivityGroup { items, .. } if items.len() == 2
        ));
        assert!(matches!(
            projected.rows[2],
            TranscriptRow::AssistantText { .. }
        ));
        assert_eq!(
            projected.tool_results.get("call_1").unwrap().content,
            "[package]"
        );
    }

    #[test]
    fn appends_pending_indicator_only_when_idle_and_running() {
        let detail = sample_detail(vec![]);
        let p1 = project_transcript(&detail, false, true);
        assert!(matches!(
            p1.rows.last(),
            Some(TranscriptRow::Pending { .. })
        ));

        let p2 = project_transcript(&detail, true, true);
        assert!(matches!(p2.rows.last(), Some(TranscriptRow::Stream { .. })));
    }
}

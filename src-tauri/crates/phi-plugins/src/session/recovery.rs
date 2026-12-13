use std::collections::{HashMap, HashSet};

use phi_contracts::ports::SessionPort;
use phi_domain::agent::{AgentStatus, MessageKind};
use phi_domain::events::DomainEvent;
use phi_domain::message::{ContentBlock, Role};
use phi_domain::view::RunState;
use phi_i18n as i18n;

use super::SessionPlugin;

impl SessionPlugin {
    pub fn recover_interrupted(&self) -> usize {
        let mut pending: Vec<(String, String, RunState)> = Vec::new();
        {
            let projection = self.state.read().unwrap();
            for session in projection.sessions.values() {
                for run_id in &session.run_order {
                    if let Some(run) = session.runs.get(run_id) {
                        if !run.state.is_terminal() {
                            pending.push((session.id.clone(), run.id.clone(), run.state.clone()));
                        }
                    }
                }
            }
        }

        for (session_id, run_id, state) in &pending {
            let note = if *state == RunState::WaitingApproval {
                i18n::t(
                    "The process restarted while an approval was pending; the action was not executed. Review it and send the request again.",
                )
            } else {
                i18n::t(
                    "The process restarted before the run finished; side effects are unknown. Inspect the workspace before retrying.",
                )
            };
            let _ = self.bus.publish(
                session_id,
                "plugin-session",
                &DomainEvent::RunInterrupted {
                    run_id: run_id.clone(),
                    session_id: session_id.clone(),
                    note: note.to_string(),
                },
            );
        }

        let stranded: Vec<(String, String)> = {
            let projection = self.state.read().unwrap();
            let mut out = Vec::new();
            for session in projection.sessions.values() {
                for agent in session.agents.values() {
                    if agent.status.is_active()
                        && !session.runs.values().any(|run| {
                            run.agent_id.as_deref() == Some(agent.id.as_str())
                                && run.state.is_active()
                        })
                    {
                        out.push((session.id.clone(), agent.id.clone()));
                    }
                }
            }
            out
        };
        for (session_id, agent_id) in stranded {
            let _ = self.bus.publish(
                &session_id,
                "plugin-session",
                &DomainEvent::AgentStatusChanged {
                    agent_id,
                    session_id: session_id.clone(),
                    status: AgentStatus::Interrupted,
                    note: Some(i18n::t(
                        "The process restarted while this agent was active; it was not resumed.",
                    )),
                },
            );
        }

        let all_sessions: Vec<String> = {
            let projection = self.state.read().unwrap();
            projection.sessions.keys().cloned().collect()
        };
        for session_id in &all_sessions {
            let _ = self.repair_unpaired_tool_uses(session_id);
        }
        pending.len()
    }

    pub(super) fn repair_unpaired_tool_uses(&self, session_id: &str) -> Result<usize, String> {
        let stored = {
            let projection = self.state.read().unwrap();
            match projection.sessions.get(session_id) {
                Some(session) => session.messages.clone(),
                None => return Ok(0),
            }
        };

        let mut resolved: HashSet<String> = HashSet::new();
        for message in &stored {
            for block in self.resolve_blocks(&message.content_ref) {
                if let ContentBlock::ToolResult { tool_use_id, .. } = block {
                    resolved.insert(tool_use_id);
                }
            }
        }

        let mut missing: HashMap<String, Vec<String>> = HashMap::new();
        for message in &stored {
            for block in self.resolve_blocks(&message.content_ref) {
                if let ContentBlock::ToolUse { id, .. } = block {
                    if !resolved.contains(&id) {
                        let entries = missing.entry(message.thread_id.clone()).or_default();
                        if !entries.contains(&id) {
                            entries.push(id);
                        }
                    }
                }
            }
        }
        if missing.is_empty() {
            return Ok(0);
        }

        let mut repaired = 0usize;
        for (thread_id, ids) in missing {
            let blocks = ids
                .iter()
                .map(|tool_use_id| {
                    ContentBlock::tool_result(
                        tool_use_id.clone(),
                        i18n::t("Run interrupted before the tool result was recorded; the action may have executed. The run needs manual reconciliation and will not be retried automatically."),
                        true,
                    )
                })
                .collect();
            self.append_message_in_thread(
                session_id,
                None,
                &thread_id,
                None,
                None,
                Some(MessageKind::Tool),
                Role::User,
                blocks,
            )?;
            repaired += ids.len();
        }
        Ok(repaired)
    }
}

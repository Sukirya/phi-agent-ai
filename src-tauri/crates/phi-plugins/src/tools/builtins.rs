use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::tools::api::{
    SideEffect, ToolCall, ToolCapability, ToolContext, ToolDefinition, ToolOutput, ToolPort,
};
use phi_domain::agent::AgentRole;
use phi_domain::contracts::artifacts::ArtifactSummary;

pub(crate) mod background;
pub(crate) mod backup;
pub(crate) mod bash;
pub(crate) mod edit;
pub(crate) mod glob_files;
pub(crate) mod grep_files;
pub(crate) mod pattern;
pub(crate) mod read;
pub mod search;
pub(crate) mod tool_definition;
pub(crate) mod walk;
pub(crate) mod write;

use crate::tools::artifact;
use crate::tools::sandbox::FsSandboxPlugin;
use tool_definition::tool;

const READ_OUTPUT_CAP: usize = 100_000;
const SHELL_OUTPUT_CAP: usize = 30_000;
const DEFAULT_OUTPUT_CAP: usize = 20_000;

pub fn output_cap(tool_id: &str) -> usize {
    match tool_id {
        "Read" => READ_OUTPUT_CAP,
        "Bash" | "BashOutput" => SHELL_OUTPUT_CAP,
        "WebFetch" => 120_000,
        "WebSearch" => 40_000,
        _ => DEFAULT_OUTPUT_CAP,
    }
}

fn clip_chars(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}

fn text_output(content: String) -> ToolOutput {
    ToolOutput {
        content,
        is_error: false,
        images: Vec::new(),
    }
}

pub struct BuiltinToolsPlugin {
    sandbox: Arc<FsSandboxPlugin>,
    backup_dir: PathBuf,
}

impl BuiltinToolsPlugin {
    pub fn new(sandbox: Arc<FsSandboxPlugin>, backup_dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&backup_dir);
        Self {
            sandbox,
            backup_dir,
        }
    }
}

#[async_trait]
impl ToolPort for BuiltinToolsPlugin {
    fn definitions(&self) -> Vec<ToolDefinition> {
        vec![
            read::definition(),
            write::definition(),
            edit::definition(),
            glob_files::definition(),
            grep_files::definition(),
            bash::definition(),
            background::bash_output_definition(),
            background::kill_shell_definition(),
            search::definition(),
            tool(
                "ArtifactPublish",
                "Publish an existing file from the workspace into the conversation so the user can open it. Use it after creating a deliverable with Write (a report, document, page, table or data file), or for a project file the user should see. Text, Markdown and HTML artifacts open in a side panel; other files open in their folder. Mention the artifact in one short sentence instead of pasting its content.",
                json!({
                    "path": { "type": "string", "description": "File path relative to the workspace root" },
                    "title": { "type": "string", "description": "Optional display title; defaults to the file name" },
                    "description": { "type": "string", "description": "Optional one-line summary shown under the title" }
                }),
                vec!["path"],
                SideEffect::None,
                vec![ToolCapability::WorkspaceRead],
            ),
        ]
    }

    async fn invoke(
        &self,
        call: &ToolCall,
        ctx: &ToolContext,
        cancel: CancellationToken,
    ) -> Result<ToolOutput, String> {
        let result = match call.tool_id.as_str() {
            "Read" => read::run(
                &call.input,
                &ctx.workspace,
                self.sandbox.as_ref(),
                ctx.image.as_deref(),
                &ctx.session_id,
            ),
            "BashOutput" => background::bash_output(
                self.sandbox.as_ref(),
                &call.input,
                &ctx.session_id,
                &cancel,
            )
            .await
            .map(text_output),
            "KillShell" => {
                background::kill_shell(self.sandbox.as_ref(), &call.input, &ctx.session_id)
                    .await
                    .map(text_output)
            }
            "Write" => write::run(
                &call.input,
                &ctx.workspace,
                self.sandbox.as_ref(),
                &self.backup_dir,
            )
            .map(text_output),
            "Edit" => edit::run(
                &call.input,
                &ctx.workspace,
                self.sandbox.as_ref(),
                &self.backup_dir,
            )
            .map(text_output),
            "Glob" => glob_files::run(&call.input, &ctx.workspace, self.sandbox.as_ref(), &cancel)
                .map(text_output),
            "Grep" => grep_files::run(&call.input, &ctx.workspace, self.sandbox.as_ref(), &cancel)
                .map(text_output),
            "Bash" => {
                return bash::run(
                    self.sandbox.as_ref(),
                    &call.input,
                    &ctx.workspace,
                    &ctx.session_id,
                    cancel,
                )
                .await;
            }
            "ArtifactPublish" => self.artifact_publish(call, ctx).map(text_output),
            "ToolSearch" => Err(
                "ToolSearch must be executed by the run loop that owns the tool catalog"
                    .to_string(),
            ),
            other => {
                return Ok(ToolOutput {
                    content: format!("Unknown tool: {other}"),
                    is_error: true,
                    images: Vec::new(),
                });
            }
        };

        Ok(match result {
            Ok(output) => output,
            Err(message) => ToolOutput {
                content: message,
                is_error: true,
                images: Vec::new(),
            },
        })
    }
}

impl BuiltinToolsPlugin {
    fn artifact_publish(&self, call: &ToolCall, ctx: &ToolContext) -> Result<String, String> {
        if ctx.role != AgentRole::Lead {
            return Err("Only the lead agent can publish artifacts".to_string());
        }
        let requested = call
            .input
            .get("path")
            .and_then(Value::as_str)
            .ok_or_else(|| "Missing path argument".to_string())?;
        let resolved = artifact::resolve(self.sandbox.as_ref(), &ctx.workspace, requested)?;
        let title = call
            .input
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| clip_chars(value, 120))
            .unwrap_or_else(|| resolved.name.clone());
        let description = call
            .input
            .get("description")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| clip_chars(value, 300));
        let summary = ArtifactSummary {
            title,
            path: requested.trim().to_string(),
            name: resolved.name,
            mime: resolved.mime,
            kind: resolved.kind,
            bytes: resolved.bytes,
            description,
        };
        serde_json::to_string(&summary)
            .map_err(|error| format!("Failed to encode artifact metadata: {error}"))
    }
}

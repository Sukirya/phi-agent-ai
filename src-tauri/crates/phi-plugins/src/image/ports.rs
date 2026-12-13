use async_trait::async_trait;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use phi_contracts::auxiliary::{ImagePort, ImageRequest};
use phi_contracts::ports::{
    SideEffect, ToolCall, ToolCapability, ToolContext, ToolDefinition, ToolOutput, ToolPort,
};
use phi_domain::agent::AgentRole;

use crate::tools::tool_definition::tool;

use super::{prune_session_turn_counts, ImagePlugin};

#[async_trait]
impl ToolPort for ImagePlugin {
    fn definitions(&self) -> Vec<ToolDefinition> {
        vec![tool(
            "ImageGenerate",
            "Generate one or more images with the user-configured image model. The model is fixed by the user; you choose only the prompt and, optionally, a supported size. Returns local asset ids that the host can render.",
            json!({
                "prompt": { "type": "string", "description": "What to draw" },
                "size": { "type": "string", "description": "Optional provider-supported size" },
                "count": { "type": "integer", "minimum": 1, "maximum": 4 }
            }),
            vec!["prompt"],
            SideEffect::None,
            vec![
                ToolCapability::ExternalEgress,
                ToolCapability::ImageGeneration,
            ],
        )]
    }

    async fn invoke(
        &self,
        call: &ToolCall,
        ctx: &ToolContext,
        cancel: CancellationToken,
    ) -> Result<ToolOutput, String> {
        if ctx.role != AgentRole::Lead {
            return Ok(ToolOutput {
                content: "Only the lead agent can generate images".to_string(),
                is_error: true,
                images: Vec::new(),
            });
        }
        let prompt = call
            .input
            .get("prompt")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let Some(prompt) = prompt else {
            return Ok(ToolOutput {
                content: "Missing required argument: prompt".to_string(),
                is_error: true,
                images: Vec::new(),
            });
        };
        let status = self.status();
        if !status.ready {
            return Ok(ToolOutput {
                content: status
                    .reason
                    .unwrap_or_else(|| "Image generation is not ready".to_string()),
                is_error: true,
                images: Vec::new(),
            });
        }
        let config = self.config.snapshot();
        let requested = call
            .input
            .get("count")
            .and_then(Value::as_u64)
            .unwrap_or(1)
            .clamp(1, 4) as u32;
        let turn_key = format!("{}:{}", ctx.session_id, ctx.turn_id);
        {
            let mut counts = self.turn_counts.lock().unwrap();
            prune_session_turn_counts(&mut counts, &ctx.session_id, &turn_key);
            let used = counts.get(&turn_key).copied().unwrap_or(0);
            if used + requested > config.max_per_turn {
                return Ok(ToolOutput {
                    content: format!(
                        "Image generation limit reached for this turn ({used}+{requested} > {max})",
                        max = config.max_per_turn
                    ),
                    is_error: true,
                    images: Vec::new(),
                });
            }
        }
        let request = ImageRequest {
            prompt: prompt.to_string(),
            size: call
                .input
                .get("size")
                .and_then(Value::as_str)
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty()),
            count: requested,
            reference_assets: call
                .input
                .get("reference_assets")
                .and_then(Value::as_array)
                .map(|values| {
                    values
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default(),
        };
        if !request.reference_assets.is_empty() {
            return Ok(ToolOutput {
                content: "Reference images are not supported by this image adapter yet".to_string(),
                is_error: true,
                images: Vec::new(),
            });
        }
        let response = match self
            .generate(request, Some(ctx.session_id.clone()), cancel)
            .await
        {
            Ok(response) => response,
            Err(error) => {
                return Ok(ToolOutput {
                    content: error,
                    is_error: true,
                    images: Vec::new(),
                });
            }
        };
        self.turn_counts
            .lock()
            .unwrap()
            .entry(turn_key)
            .and_modify(|count| *count += response.assets.len() as u32)
            .or_insert(response.assets.len() as u32);
        let model = response
            .assets
            .first()
            .map(|asset| asset.model.clone())
            .unwrap_or_else(|| config.model.clone());
        Ok(ToolOutput {
            content: serde_json::to_string(&json!({
                "model": model,
                "assets": response.assets,
            }))
            .unwrap_or_else(|_| "Image generated".to_string()),
            is_error: false,
            images: Vec::new(),
        })
    }
}

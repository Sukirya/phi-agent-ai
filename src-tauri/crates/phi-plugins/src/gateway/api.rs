use std::collections::HashMap;
use std::sync::Arc;

use phi_domain::contracts::ports::ThinkingEffort;
use phi_domain::message::{ChatMessage, ContentBlock};

use crate::tools::api::ToolDefinition;

#[derive(Clone, Debug)]
pub struct InvalidToolCall {
    pub id: String,
    pub name: String,
    pub block_index: usize,
    pub raw_arguments: String,
    pub error: String,
}

#[derive(Clone, Debug)]
pub struct ModelRequest {
    pub model: String,
    pub system: String,
    pub messages: Vec<ChatMessage>,
    pub tools: Vec<ToolDefinition>,
    pub max_output_tokens: u32,
    pub thinking: Option<ThinkingEffort>,
    pub call_id: String,
    pub run_id: String,
    pub stream: bool,
    pub images: Arc<HashMap<String, Vec<u8>>>,
}

#[derive(Clone, Debug)]
pub struct ModelResponse {
    pub blocks: Vec<ContentBlock>,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    pub invalid_tool_calls: Vec<InvalidToolCall>,
    pub finish_reason: String,
    pub estimated_usage: bool,
}

#[derive(Clone, Debug)]
pub struct ModelError {
    pub message: String,
    pub retryable: bool,
    pub partial_text: Option<String>,
}

impl ModelError {
    pub fn new(message: impl Into<String>, retryable: bool) -> Self {
        Self {
            message: message.into(),
            retryable,
            partial_text: None,
        }
    }

    pub fn with_partial_text(mut self, text: Option<String>) -> Self {
        self.partial_text = text;
        self
    }
}

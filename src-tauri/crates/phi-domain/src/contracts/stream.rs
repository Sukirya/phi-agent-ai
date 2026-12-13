use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum StreamKind {
    Text,
    ToolUseStart,
    ToolUseDelta,
    ToolUseEnd,
    Done,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ModelStreamEvent {
    pub run_id: String,
    pub call_id: String,
    pub index: u32,
    pub kind: StreamKind,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_use_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_name: Option<String>,
}

pub trait StreamPort: Send + Sync {
    fn on_model_event(&self, event: &ModelStreamEvent);
}

#[derive(Default)]
pub struct StreamHub {
    sink: RwLock<Option<Arc<dyn StreamPort>>>,
}

impl StreamHub {
    pub fn new(sink: Option<Arc<dyn StreamPort>>) -> Self {
        Self {
            sink: RwLock::new(sink),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.sink.read().unwrap().is_some()
    }

    pub fn publish(&self, event: &ModelStreamEvent) {
        let sink = self.sink.read().unwrap().clone();
        if let Some(sink) = sink {
            sink.on_model_event(event);
        }
    }
}

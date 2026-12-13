use tauri::{AppHandle, Emitter};

use phi_domain::contracts::stream::{ModelStreamEvent, StreamPort};
use phi_kernel::event_bus::{EventRecord, EventSink};

pub struct TauriEventSink {
    app: AppHandle,
}

impl TauriEventSink {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl EventSink for TauriEventSink {
    fn on_event(&self, record: &EventRecord) {
        #[cfg(target_os = "android")]
        crate::android::on_run_event(record);
        if let Ok(value) = serde_json::to_value(record) {
            let _ = self.app.emit("phi://event", value);
        }
    }
}

pub struct TauriStreamSink {
    app: AppHandle,
}

impl TauriStreamSink {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl StreamPort for TauriStreamSink {
    fn on_model_event(&self, event: &ModelStreamEvent) {
        if let Ok(value) = serde_json::to_value(event) {
            let _ = self.app.emit("phi://model-stream", value);
        }
    }
}

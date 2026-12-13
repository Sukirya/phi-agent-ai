mod config;
mod wire;

use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use tokio_util::sync::CancellationToken;

use phi_contracts::auxiliary::{
    CompactionConfig, DecisionConfigInput, DecisionPort, DecisionRequest, DecisionResponse,
    DecisionStatus, TriageConfig,
};
use phi_domain::events::DomainEvent;
use phi_gateway::provider_store::ProviderStore;
use phi_kernel::event_bus::EventBus;
use phi_kernel::json_store::JsonStore;
use phi_kernel::ports::{IdPort, LogPort};

use config::DecisionConfig;
use wire::DecisionCallError;

pub struct DecisionPlugin {
    config: JsonStore<DecisionConfig>,
    providers: Arc<ProviderStore>,
    client: reqwest::Client,
    bus: Arc<EventBus>,
    ids: Arc<dyn IdPort>,
    log: Arc<dyn LogPort>,
}

impl DecisionPlugin {
    pub fn new(
        config_path: std::path::PathBuf,
        providers: Arc<ProviderStore>,
        bus: Arc<EventBus>,
        ids: Arc<dyn IdPort>,
        log: Arc<dyn LogPort>,
    ) -> Self {
        Self {
            config: JsonStore::load(config_path),
            providers,
            client: reqwest::Client::new(),
            bus,
            ids,
            log,
        }
    }

    fn publish_failure(&self, aggregate: &str, call_id: &str, point: &str, error: &str) {
        let _ = self.bus.publish(
            aggregate,
            "plugin-decision",
            &DomainEvent::DecisionFailed {
                call_id: call_id.to_string(),
                point: point.to_string(),
                error: error.to_string(),
            },
        );
    }
}

#[async_trait]
impl DecisionPort for DecisionPlugin {
    fn status(&self) -> DecisionStatus {
        self.status_of(&self.config.snapshot())
    }

    fn configure(&self, input: DecisionConfigInput) -> Result<DecisionStatus, String> {
        let next = self.apply_input(input)?;
        self.config.update(|current| {
            *current = next;
            Ok::<(), String>(())
        })??;
        Ok(self.status())
    }

    fn triage(&self) -> TriageConfig {
        self.triage_settings()
    }

    fn compaction(&self) -> CompactionConfig {
        self.compaction_settings()
    }

    async fn evaluate(
        &self,
        request: DecisionRequest,
        cancel: CancellationToken,
    ) -> Result<DecisionResponse, String> {
        let config = self.config.snapshot();
        if let Some(reason) = self.reason(&config) {
            return Err(reason);
        }
        let endpoint = self.endpoint(&config)?;
        let call_id = self.ids.new_id("dec");
        let aggregate = request
            .session_id
            .clone()
            .unwrap_or_else(|| "node".to_string());
        let _ = self.bus.publish(
            &aggregate,
            "plugin-decision",
            &DomainEvent::DecisionRequested {
                call_id: call_id.clone(),
                point: request.point.clone(),
                model: endpoint.model.clone(),
                state_chars: request.state.chars().count() as u64,
                session_id: request.session_id.clone(),
                run_id: request.run_id.clone(),
            },
        );
        let started = Instant::now();
        let parsed = match self
            .send_request(
                &endpoint,
                &request,
                config.timeout_ms,
                call_id.clone(),
                cancel,
            )
            .await
        {
            Ok(parsed) => parsed,
            Err(DecisionCallError::Cancelled) => return Err("cancelled".to_string()),
            Err(DecisionCallError::Failed(message)) => {
                self.publish_failure(&aggregate, &call_id, &request.point, &message);
                return Err(message);
            }
        };
        let _ = self.bus.publish(
            &aggregate,
            "plugin-decision",
            &DomainEvent::DecisionReturned {
                call_id,
                point: request.point.clone(),
                latency_ms: started.elapsed().as_millis() as u64,
                input_tokens: parsed.input_tokens,
                output_tokens: parsed.output_tokens,
            },
        );
        self.log.info(&format!(
            "decision {} answered in {:?}",
            request.point,
            started.elapsed()
        ));
        Ok(parsed)
    }
}

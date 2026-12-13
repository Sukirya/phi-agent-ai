use std::sync::Arc;

use phi_domain::contracts::ports::ModelStatus;
use phi_domain::contracts::provider::{
    Gateway, ModelSpec, ProviderInput, ProviderTestView, ProviderView,
};
use phi_plugins::gateway::provider_store::ProviderStore;

use crate::node::Node;

impl Node {
    fn provider_store(&self, gateway: Gateway) -> &Arc<ProviderStore> {
        match gateway {
            Gateway::Main => &self.providers,
            Gateway::Image => &self.image_providers,
            Gateway::Decision => &self.decision_providers,
        }
    }

    pub fn provider_views(&self, gateway: Gateway) -> Vec<ProviderView> {
        self.provider_store(gateway).views()
    }

    pub fn provider_view(&self, gateway: Gateway, id: &str) -> Option<ProviderView> {
        self.provider_store(gateway).view(id)
    }

    pub fn active_provider_id(&self, gateway: Gateway) -> Option<String> {
        self.provider_store(gateway).active_id()
    }

    pub fn model_status(&self) -> ModelStatus {
        self.model_gateway.status()
    }

    pub fn set_api_key(&self, key: &str) -> Result<ModelStatus, String> {
        self.require_writable()?;
        self.model_gateway.set_api_key(key)
    }

    pub fn save_provider(
        &self,
        gateway: Gateway,
        input: ProviderInput,
    ) -> Result<ProviderView, String> {
        self.require_writable()?;
        self.provider_store(gateway).upsert(input)
    }

    pub fn remove_provider(&self, gateway: Gateway, id: &str) -> Result<bool, String> {
        self.require_writable()?;
        self.provider_store(gateway).remove(id)
    }

    pub fn set_active_provider(&self, gateway: Gateway, id: &str) -> Result<(), String> {
        self.require_writable()?;
        self.provider_store(gateway).set_active(id)
    }

    pub fn describe_models(&self, ids: &[String]) -> Vec<ModelSpec> {
        phi_plugins::gateway::model_catalog::describe_many(ids)
    }

    pub async fn test_provider(&self, gateway: Gateway, id: Option<&str>) -> ProviderTestView {
        self.model_gateway
            .test_provider_in(self.provider_store(gateway), id)
            .await
    }

    pub async fn fetch_models(
        &self,
        gateway: Gateway,
        id: Option<&str>,
    ) -> Result<Vec<String>, String> {
        let (_, models) = self
            .model_gateway
            .list_models_in(self.provider_store(gateway), id)
            .await?;
        Ok(models)
    }

    pub async fn preview_models(
        &self,
        gateway: Gateway,
        id: Option<&str>,
    ) -> Result<Vec<String>, String> {
        self.model_gateway
            .preview_models_in(self.provider_store(gateway), id)
            .await
    }
}

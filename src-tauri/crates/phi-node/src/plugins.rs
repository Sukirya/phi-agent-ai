use std::collections::BTreeMap;
use std::path::Path;

use phi_domain::contracts::plugin::{
    ConnectorCompleteInput, ConnectorConnectView, ConnectorView, PluginDetailView,
    PluginSummaryView,
};

use crate::node::Node;

impl Node {
    pub fn plugin_summaries(&self) -> Vec<PluginSummaryView> {
        self.plugins.summaries()
    }

    pub fn plugin_detail(&self, id: &str) -> Option<PluginDetailView> {
        self.plugins.detail(id)
    }

    pub async fn plugin_install(&self, path: &str) -> Result<PluginSummaryView, String> {
        self.require_writable()?;
        self.plugins.install(Path::new(path)).await
    }

    pub async fn plugin_uninstall(&self, id: &str) -> Result<bool, String> {
        self.require_writable()?;
        self.plugins.uninstall(id).await
    }

    pub fn plugin_set_enabled(&self, id: &str, enabled: bool) -> Result<PluginSummaryView, String> {
        self.require_writable()?;
        self.plugins.set_enabled(id, enabled)
    }

    pub fn plugin_set_trusted(&self, id: &str, trusted: bool) -> Result<PluginSummaryView, String> {
        self.require_writable()?;
        self.plugins.set_trusted(id, trusted)
    }

    pub fn plugin_set_config(
        &self,
        id: &str,
        values: BTreeMap<String, serde_json::Value>,
    ) -> Result<PluginSummaryView, String> {
        self.require_writable()?;
        self.plugins.set_config(id, values)
    }

    pub fn plugin_asset_text(&self, id: &str, path: &str) -> Result<String, String> {
        self.plugins.asset_text(id, path)
    }

    pub fn connector_views(&self) -> Vec<ConnectorView> {
        self.plugins.connector_views()
    }

    pub async fn connector_begin(
        &self,
        plugin_id: &str,
        connector_id: &str,
        label: Option<&str>,
    ) -> Result<ConnectorConnectView, String> {
        self.require_writable()?;
        self.plugins
            .connector_begin(plugin_id, connector_id, label)
            .await
    }

    pub async fn connector_complete(&self, input: ConnectorCompleteInput) -> Result<(), String> {
        self.require_writable()?;
        self.plugins.connector_complete(input).await
    }

    pub fn connector_status(&self, attempt_id: &str) -> String {
        self.plugins.connector_status(attempt_id)
    }

    pub async fn connector_disconnect(
        &self,
        plugin_id: &str,
        connection_id: &str,
    ) -> Result<bool, String> {
        self.require_writable()?;
        self.plugins
            .connector_disconnect(plugin_id, connection_id)
            .await
    }

    pub async fn connector_test(
        &self,
        plugin_id: &str,
        connector_id: &str,
        connection_id: &str,
    ) -> Result<Option<String>, String> {
        self.plugins
            .connector_test(plugin_id, connector_id, connection_id)
            .await
    }
}

//! `connectors` commands. OAuth flows keep the process alive so the loopback
//! callback listener can receive the authorization code.

use std::time::{Duration, Instant};

use phi_contracts::plugin::ConnectorCompleteInput;
use phi_i18n as i18n;

use super::support::{open_node, print_json};
use crate::cli::GlobalOptions;

const OAUTH_WAIT: Duration = Duration::from_secs(15 * 60);

pub(super) fn list(global: &GlobalOptions) -> Result<i32, String> {
    let node = open_node(global, true)?;
    print_json(&node.connector_views())?;
    Ok(0)
}

pub(super) async fn begin(
    global: &GlobalOptions,
    plugin_id: String,
    connector_id: String,
    label: Option<String>,
) -> Result<i32, String> {
    let node = open_node(global, true)?;
    let view = node
        .connector_begin(&plugin_id, &connector_id, label.as_deref())
        .await?;
    let is_oauth = view.url.is_some();
    print_json(&view)?;
    if !is_oauth {
        return Ok(0);
    }
    // Keep the listener alive until the browser callback arrives. The user
    // can still complete from another shell by passing --code to `complete`.
    let started = Instant::now();
    loop {
        if started.elapsed() > OAUTH_WAIT {
            return Err(i18n::t("Authorization timed out"));
        }
        let status = node.connector_status(&view.attempt_id);
        if status == "connected" {
            print_json(&serde_json::json!({
                "attemptId": view.attempt_id,
                "status": "connected",
            }))?;
            return Ok(0);
        }
        if let Some(error) = status.strip_prefix("error:") {
            return Err(error.to_string());
        }
        if status == "expired" {
            return Err(i18n::t("The authorization attempt expired"));
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

pub(super) async fn complete(
    global: &GlobalOptions,
    input: ConnectorCompleteInput,
) -> Result<i32, String> {
    let node = open_node(global, true)?;
    let plugin_id = input.plugin_id.clone();
    let connector_id = input.connector_id.clone();
    node.connector_complete(input).await?;
    let connected = node
        .connector_views()
        .into_iter()
        .find(|connector| connector.plugin_id == plugin_id && connector.id == connector_id)
        .map(|connector| connector.connections.len())
        .unwrap_or(0);
    print_json(&serde_json::json!({
        "pluginId": plugin_id,
        "connectorId": connector_id,
        "connected": true,
        "connections": connected,
    }))?;
    Ok(0)
}

pub(super) fn status(global: &GlobalOptions, attempt_id: &str) -> Result<i32, String> {
    let node = open_node(global, true)?;
    let status = node.connector_status(attempt_id);
    print_json(&serde_json::json!({
        "attemptId": attempt_id,
        "status": status,
    }))?;
    Ok(0)
}

pub(super) async fn disconnect(
    global: &GlobalOptions,
    plugin_id: &str,
    connection_id: &str,
) -> Result<i32, String> {
    let node = open_node(global, true)?;
    let removed = node.connector_disconnect(plugin_id, connection_id).await?;
    print_json(&serde_json::json!({
        "pluginId": plugin_id,
        "connectionId": connection_id,
        "disconnected": removed,
    }))?;
    Ok(0)
}

pub(super) async fn test(
    global: &GlobalOptions,
    plugin_id: &str,
    connector_id: &str,
    connection_id: &str,
) -> Result<i32, String> {
    let node = open_node(global, true)?;
    let message = node
        .connector_test(plugin_id, connector_id, connection_id)
        .await?;
    print_json(&serde_json::json!({
        "pluginId": plugin_id,
        "connectorId": connector_id,
        "connectionId": connection_id,
        "ok": true,
        "message": message,
    }))?;
    Ok(0)
}

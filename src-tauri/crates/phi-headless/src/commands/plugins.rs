//! `plugins` commands: inspect, install, enable/disable, trust, remove.

use std::path::PathBuf;

use super::support::{open_node, print_json};
use crate::cli::GlobalOptions;

pub(super) fn list(global: &GlobalOptions) -> Result<i32, String> {
    let node = open_node(global, true)?;
    print_json(&node.plugin_summaries())?;
    Ok(0)
}

pub(super) fn show(global: &GlobalOptions, id: &str) -> Result<i32, String> {
    let node = open_node(global, true)?;
    let detail = node
        .plugin_detail(id)
        .ok_or_else(|| format!("Unknown plugin: {id}"))?;
    print_json(&detail)?;
    Ok(0)
}

pub(super) fn set_enabled(
    global: &GlobalOptions,
    id: String,
    enabled: bool,
) -> Result<i32, String> {
    let node = open_node(global, true)?;
    print_json(&node.plugin_set_enabled(&id, enabled)?)?;
    Ok(0)
}

pub(super) fn set_trusted(
    global: &GlobalOptions,
    id: String,
    trusted: bool,
) -> Result<i32, String> {
    let node = open_node(global, true)?;
    print_json(&node.plugin_set_trusted(&id, trusted)?)?;
    Ok(0)
}

pub(super) async fn install(global: &GlobalOptions, path: PathBuf) -> Result<i32, String> {
    let node = open_node(global, true)?;
    print_json(&node.plugin_install(&path.to_string_lossy()).await?)?;
    Ok(0)
}

pub(super) async fn uninstall(global: &GlobalOptions, id: &str) -> Result<i32, String> {
    let node = open_node(global, true)?;
    let removed = node.plugin_uninstall(id).await?;
    print_json(&serde_json::json!({ "pluginId": id, "uninstalled": removed }))?;
    Ok(0)
}

use std::path::Path;
use std::sync::Arc;

use tauri::{AppHandle, Manager, State};

use crate::app::AppStateHandle;
use phi_contracts::artifacts::ArtifactPreview;
use phi_contracts::auxiliary::{
    AuxiliaryRoleInput, AuxiliaryRoleView, DecisionConfigInput, DecisionResponse, DecisionStatus,
    ImageAsset, ImageConfigInput, ImageStatus,
};
use phi_contracts::memory::{
    ForgetReport, ForgetSelector, MemoryAddOutcome, MemoryAddRequest, MemoryHit, MemoryListFilter,
    MemoryQuery, MemoryStats,
};
use phi_contracts::plugin::{
    ConnectorCompleteInput, ConnectorConnectView, ConnectorView, PluginDetailView,
    PluginSummaryView,
};
use phi_contracts::provider::{Gateway, ModelSpec, ProviderInput, ProviderTestView, ProviderView};
use phi_domain::memory::{MemoryRecord, MemoryScope, SourceTrust};
use phi_domain::view::SessionSummary;
use phi_i18n as i18n;
use phi_node::{Bootstrap, Node, SendResult, SessionDetail, UiPreferences};

/// Run disk- or database-heavy node work on the blocking pool. Tauri executes
/// synchronous commands on the native event loop, so commands that touch the
/// journal, SQLite, file I/O or whole-session serialization go through here.
async fn blocking<T, F>(state: &AppStateHandle, work: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&Node) -> Result<T, String> + Send + 'static,
{
    let node = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || work(&node))
        .await
        .map_err(|error| {
            i18n::t_args(
                "Background task failed: {error}",
                &[("error", error.to_string())],
            )
        })?
}

/// `blocking` for commands whose return type is a plain value. Those commands
/// cannot borrow `State` across the await point (Tauri requires their future to
/// be `'static`), so they inject an `AppHandle` and hand over an owned node.
async fn blocking_value<T, F>(node: Arc<Node>, work: F) -> T
where
    T: Send + 'static,
    F: FnOnce(&Node) -> T + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || work(&node))
        .await
        .expect("blocking command task failed")
}

#[tauri::command]
pub async fn recent_photos(request: bool) -> Result<String, String> {
    #[cfg(target_os = "android")]
    return tauri::async_runtime::spawn_blocking(move || crate::android::recent_photos(request))
        .await
        .map_err(|error| error.to_string())?;
    #[cfg(not(target_os = "android"))]
    {
        let _ = request;
        Ok("{\"authorized\":false,\"photos\":[]}".to_string())
    }
}

#[tauri::command]
pub async fn background_app() -> Result<(), String> {
    #[cfg(target_os = "android")]
    return crate::android::background_app();
    #[cfg(not(target_os = "android"))]
    Ok(())
}

#[tauri::command]
pub async fn get_bootstrap(state: State<'_, AppStateHandle>) -> Result<Bootstrap, String> {
    blocking(&state, |node| node.bootstrap()).await
}

#[tauri::command]
pub async fn set_language(
    state: State<'_, AppStateHandle>,
    language: String,
) -> Result<String, String> {
    blocking(&state, move |node| node.set_language(&language)).await
}

#[tauri::command]
pub async fn set_workspace(
    state: State<'_, AppStateHandle>,
    path: String,
) -> Result<String, String> {
    blocking(&state, move |node| node.set_workspace(&path)).await
}

#[tauri::command]
pub async fn set_theme(
    state: State<'_, AppStateHandle>,
    theme: String,
) -> Result<UiPreferences, String> {
    blocking(&state, move |node| node.set_theme(&theme)).await
}

#[tauri::command]
pub async fn set_send_key(
    state: State<'_, AppStateHandle>,
    send_key: String,
) -> Result<UiPreferences, String> {
    blocking(&state, move |node| node.set_send_key(&send_key)).await
}

#[tauri::command]
pub async fn set_android_background_enabled(
    state: State<'_, AppStateHandle>,
    enabled: bool,
) -> Result<UiPreferences, String> {
    blocking(&state, move |node| {
        node.set_android_background_enabled(enabled)
    })
    .await
}

#[tauri::command]
pub async fn set_approval_mode(
    state: State<'_, AppStateHandle>,
    mode: String,
) -> Result<UiPreferences, String> {
    blocking(&state, move |node| node.set_approval_mode(&mode)).await
}

#[tauri::command]
pub async fn create_session(
    state: State<'_, AppStateHandle>,
    title: Option<String>,
) -> Result<SessionSummary, String> {
    blocking(&state, move |node| node.create_session(title.as_deref())).await
}

#[tauri::command]
pub async fn delete_session(
    state: State<'_, AppStateHandle>,
    session_id: String,
) -> Result<bool, String> {
    blocking(&state, move |node| node.delete_session(&session_id)).await
}

#[tauri::command]
pub async fn rename_session(
    state: State<'_, AppStateHandle>,
    session_id: String,
    title: String,
) -> Result<(), String> {
    blocking(&state, move |node| node.rename_session(&session_id, &title)).await
}

#[tauri::command]
pub async fn get_session(
    state: State<'_, AppStateHandle>,
    session_id: String,
) -> Result<SessionDetail, String> {
    blocking(&state, move |node| node.get_session(&session_id)).await
}

#[tauri::command]
pub async fn send_message(
    state: State<'_, AppStateHandle>,
    session_id: String,
    text: String,
    provider_id: Option<String>,
    model: Option<String>,
    thinking: Option<String>,
    attachment_ids: Option<Vec<String>>,
    fusion: Option<bool>,
    skill: Option<String>,
) -> Result<SendResult, String> {
    let run_id = blocking(&state, move |node| {
        #[cfg(target_os = "android")]
        let _work = if node.preferences().android_background_enabled {
            Some(crate::android::WorkReservation::acquire()?)
        } else {
            None
        };
        node.send_message_with_options(
            &session_id,
            &text,
            phi_node::SendOptions {
                provider_id: provider_id.as_deref(),
                model: model.as_deref(),
                thinking: thinking.as_deref(),
                attachment_ids: attachment_ids.as_deref().unwrap_or(&[]),
                fusion: fusion.unwrap_or(true),
                skill: skill.as_deref(),
            },
        )
    })
    .await?;
    Ok(SendResult { run_id })
}

#[tauri::command]
pub async fn add_image_attachment(
    state: State<'_, AppStateHandle>,
    session_id: Option<String>,
    path: String,
) -> Result<ImageAsset, String> {
    #[cfg(target_os = "android")]
    {
        // Android's document picker returns content:// URIs, not paths; read
        // the bytes through the ContentResolver and hand them to the same
        // image store the desktop path-based upload uses.
        if path.starts_with("content://") {
            let uri = path.clone();
            let (bytes, name) = tauri::async_runtime::spawn_blocking(move || {
                crate::android::read_content_uri(&uri)
            })
            .await
            .map_err(|error| {
                i18n::t_args(
                    "Background task failed: {error}",
                    &[("error", error.to_string())],
                )
            })??;
            return blocking(&state, move |node| {
                node.add_image_attachment_bytes(bytes, &name, session_id.as_deref())
            })
            .await;
        }
    }

    blocking(&state, move |node| {
        node.add_image_attachment(Path::new(&path), session_id.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn import_attachment_bytes(
    state: State<'_, AppStateHandle>,
    session_id: String,
    name: String,
    bytes: Vec<u8>,
    image: bool,
) -> Result<serde_json::Value, String> {
    if bytes.len() > 20 * 1024 * 1024 {
        return Err(i18n::t("Attachment exceeds 20 MB"));
    }
    blocking(&state, move |node| {
        if image {
            node.add_image_attachment_bytes(bytes, &name, Some(&session_id))
                .map(|asset| serde_json::json!({"image": asset}))
        } else {
            node.add_file_attachment_bytes(bytes, &name)
                .map(|path| serde_json::json!({"path": path, "name": name}))
        }
    })
    .await
}

#[tauri::command]
pub async fn image_asset_data_url(
    state: State<'_, AppStateHandle>,
    asset_id: String,
) -> Result<String, String> {
    blocking(&state, move |node| node.image_asset_data_url(&asset_id)).await
}

#[tauri::command]
pub async fn export_image_asset(
    state: State<'_, AppStateHandle>,
    asset_id: String,
    path: String,
) -> Result<(), String> {
    blocking(&state, move |node| {
        let bytes = node.image_asset_bytes(&asset_id)?;
        std::fs::write(path, bytes).map_err(|error| {
            i18n::t_args(
                "Failed to write image: {error}",
                &[("error", error.to_string())],
            )
        })
    })
    .await
}

#[tauri::command]
pub async fn read_artifact(
    state: State<'_, AppStateHandle>,
    path: String,
) -> Result<ArtifactPreview, String> {
    blocking(&state, move |node| node.artifact_read(&path)).await
}

/// Absolute path of an existing workspace file; the shell reveals it in the
/// platform file manager.
#[tauri::command]
pub async fn artifact_absolute_path(
    state: State<'_, AppStateHandle>,
    path: String,
) -> Result<String, String> {
    blocking(&state, move |node| node.artifact_absolute_path(&path)).await
}

#[tauri::command]
pub async fn approve(
    state: State<'_, AppStateHandle>,
    approval_id: String,
    approved: bool,
    note: Option<String>,
) -> Result<(), String> {
    blocking(&state, move |node| {
        node.approve(&approval_id, approved, note)
    })
    .await
}

#[tauri::command]
pub async fn cancel_run(state: State<'_, AppStateHandle>, run_id: String) -> Result<bool, String> {
    blocking(&state, move |node| Ok(node.cancel_run(&run_id))).await
}

// ─────────────────────────── providers (settings surface) ───────────────────

/// Provider commands name their gateway explicitly. The image and decision
/// gateways own separate provider files, so an id from one gateway is not
/// valid in another. Omitting the gateway keeps the main gateway, which is
/// what the chat/auxiliary surface and older shells use.
fn parse_gateway(gateway: Option<String>) -> Result<Gateway, String> {
    match gateway {
        Some(value) => Gateway::parse(&value),
        None => Ok(Gateway::Main),
    }
}

#[tauri::command]
pub async fn list_providers(
    app: AppHandle,
    gateway: Option<String>,
) -> Result<Vec<ProviderView>, String> {
    let gateway = parse_gateway(gateway)?;
    let node = app.state::<AppStateHandle>().0.clone();
    Ok(blocking_value(node, move |node| node.provider_views(gateway)).await)
}

#[tauri::command]
pub async fn save_provider(
    state: State<'_, AppStateHandle>,
    input: ProviderInput,
    gateway: Option<String>,
) -> Result<ProviderView, String> {
    let gateway = parse_gateway(gateway)?;
    blocking(&state, move |node| node.save_provider(gateway, input)).await
}

#[tauri::command]
pub async fn remove_provider(
    state: State<'_, AppStateHandle>,
    provider_id: String,
    gateway: Option<String>,
) -> Result<bool, String> {
    let gateway = parse_gateway(gateway)?;
    blocking(&state, move |node| {
        node.remove_provider(gateway, &provider_id)
    })
    .await
}

#[tauri::command]
pub async fn set_active_provider(
    state: State<'_, AppStateHandle>,
    provider_id: String,
    gateway: Option<String>,
) -> Result<(), String> {
    let gateway = parse_gateway(gateway)?;
    blocking(&state, move |node| {
        node.set_active_provider(gateway, &provider_id)
    })
    .await
}

#[tauri::command]
pub async fn test_provider(
    state: State<'_, AppStateHandle>,
    provider_id: Option<String>,
    gateway: Option<String>,
) -> Result<ProviderTestView, String> {
    let gateway = parse_gateway(gateway)?;
    Ok(state.0.test_provider(gateway, provider_id.as_deref()).await)
}

/// Preview a provider's live model list without persisting it. The settings
/// wizard uses this before the provider is saved.
#[tauri::command]
pub async fn preview_models(
    state: State<'_, AppStateHandle>,
    provider_id: Option<String>,
    gateway: Option<String>,
) -> Result<Vec<String>, String> {
    let gateway = parse_gateway(gateway)?;
    state
        .0
        .preview_models(gateway, provider_id.as_deref())
        .await
}

/// Catalogue suggestions for the settings page. Pure metadata; saving the
/// provider is what persists them.
#[tauri::command]
pub async fn describe_models(app: AppHandle, model_ids: Vec<String>) -> Vec<ModelSpec> {
    let node = app.state::<AppStateHandle>().0.clone();
    blocking_value(node, move |node| node.describe_models(&model_ids)).await
}

// ─────────────────────────── optional model surfaces ────────────────────────

#[tauri::command]
pub async fn get_image_status(
    state: State<'_, AppStateHandle>,
) -> Result<Option<ImageStatus>, String> {
    blocking(&state, |node| Ok(node.image_status())).await
}

#[tauri::command]
pub async fn configure_image(
    state: State<'_, AppStateHandle>,
    input: ImageConfigInput,
) -> Result<ImageStatus, String> {
    blocking(&state, move |node| node.configure_image(input)).await
}

#[tauri::command]
pub async fn get_decision_status(
    state: State<'_, AppStateHandle>,
) -> Result<Option<DecisionStatus>, String> {
    blocking(&state, |node| Ok(node.decision_status())).await
}

#[tauri::command]
pub async fn configure_decision(
    state: State<'_, AppStateHandle>,
    input: DecisionConfigInput,
) -> Result<DecisionStatus, String> {
    blocking(&state, move |node| node.configure_decision(input)).await
}

/// Send a fixed probe question so the settings page can verify endpoint,
/// credential and model before the decision model sees real state.
#[tauri::command]
pub async fn test_decision(
    state: State<'_, AppStateHandle>,
    sample: String,
) -> Result<DecisionResponse, String> {
    state.0.test_decision(&sample).await
}

#[tauri::command]
pub async fn list_auxiliary_roles(
    state: State<'_, AppStateHandle>,
) -> Result<Vec<AuxiliaryRoleView>, String> {
    blocking(&state, |node| Ok(node.auxiliary_roles())).await
}

#[tauri::command]
pub async fn set_auxiliary_role(
    state: State<'_, AppStateHandle>,
    role: String,
    input: AuxiliaryRoleInput,
) -> Result<AuxiliaryRoleView, String> {
    blocking(&state, move |node| node.set_auxiliary_role(&role, input)).await
}

#[tauri::command]
pub async fn clear_auxiliary_role(
    state: State<'_, AppStateHandle>,
    role: String,
) -> Result<bool, String> {
    blocking(&state, move |node| node.clear_auxiliary_role(&role)).await
}

/// Run post-turn auxiliary work (session title, due memory maintenance).
/// Warnings are non-blocking and already journaled; the shell only needs to
/// know the call finished.
#[tauri::command]
pub async fn settle_auxiliary(
    state: State<'_, AppStateHandle>,
    session_id: String,
) -> Result<(), String> {
    state.0.settle_auxiliary(&session_id).await;
    Ok(())
}

// ─────────────────────────── memory (settings surface) ──────────────────────

#[tauri::command]
pub async fn list_memories(
    state: State<'_, AppStateHandle>,
    text: Option<String>,
) -> Result<Vec<MemoryRecord>, String> {
    let filter = MemoryListFilter {
        text: text.filter(|value| !value.trim().is_empty()),
        limit: 200,
        ..Default::default()
    };
    blocking(&state, move |node| node.memory_list(filter)).await
}

#[tauri::command]
pub async fn search_memories(
    state: State<'_, AppStateHandle>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<MemoryHit>, String> {
    let query = MemoryQuery {
        text: query,
        limit: limit.unwrap_or(10).clamp(1, 50),
        ..Default::default()
    };
    blocking(&state, move |node| node.memory_search(query)).await
}

#[tauri::command]
pub async fn get_memory_stats(state: State<'_, AppStateHandle>) -> Result<MemoryStats, String> {
    blocking(&state, |node| node.memory_stats()).await
}

#[tauri::command]
pub async fn add_memory(
    state: State<'_, AppStateHandle>,
    fact: String,
    scope: String,
) -> Result<MemoryAddOutcome, String> {
    let scope = match scope.as_str() {
        "user" => MemoryScope::User,
        "project" => MemoryScope::Project,
        other => {
            return Err(i18n::t_args(
                "Unknown memory scope: {scope}",
                &[("scope", other.to_string())],
            ));
        }
    };
    blocking(&state, move |node| {
        node.memory_add(MemoryAddRequest::new(fact, scope, SourceTrust::User))
    })
    .await
}

#[tauri::command]
pub async fn forget_memories(
    state: State<'_, AppStateHandle>,
    ids: Vec<String>,
) -> Result<ForgetReport, String> {
    if ids.is_empty() {
        return Err(i18n::t("No memory ids were provided"));
    }
    blocking(&state, move |node| {
        node.memory_forget(ForgetSelector::ids(ids), &i18n::t("Deleted from settings"))
    })
    .await
}

// ─────────────────────────── plugins ───────────────────────────

#[tauri::command]
pub async fn plugin_catalog(
    state: State<'_, AppStateHandle>,
) -> Result<Vec<PluginSummaryView>, String> {
    blocking(&state, |node| Ok(node.plugin_summaries())).await
}

#[tauri::command]
pub async fn plugin_detail(
    state: State<'_, AppStateHandle>,
    plugin_id: String,
) -> Result<Option<PluginDetailView>, String> {
    blocking(&state, move |node| Ok(node.plugin_detail(&plugin_id))).await
}

#[tauri::command]
pub async fn plugin_install(
    state: State<'_, AppStateHandle>,
    path: String,
) -> Result<PluginSummaryView, String> {
    state.0.plugin_install(&path).await
}

#[tauri::command]
pub async fn plugin_uninstall(
    state: State<'_, AppStateHandle>,
    plugin_id: String,
) -> Result<bool, String> {
    state.0.plugin_uninstall(&plugin_id).await
}

#[tauri::command]
pub async fn plugin_set_enabled(
    state: State<'_, AppStateHandle>,
    plugin_id: String,
    enabled: bool,
) -> Result<PluginSummaryView, String> {
    blocking(&state, move |node| {
        node.plugin_set_enabled(&plugin_id, enabled)
    })
    .await
}

#[tauri::command]
pub async fn plugin_set_trusted(
    state: State<'_, AppStateHandle>,
    plugin_id: String,
    trusted: bool,
) -> Result<PluginSummaryView, String> {
    blocking(&state, move |node| {
        node.plugin_set_trusted(&plugin_id, trusted)
    })
    .await
}

#[tauri::command]
pub async fn plugin_set_config(
    state: State<'_, AppStateHandle>,
    plugin_id: String,
    values: std::collections::BTreeMap<String, serde_json::Value>,
) -> Result<PluginSummaryView, String> {
    blocking(&state, move |node| {
        node.plugin_set_config(&plugin_id, values)
    })
    .await
}

#[tauri::command]
pub async fn plugin_asset_text(
    state: State<'_, AppStateHandle>,
    plugin_id: String,
    path: String,
) -> Result<String, String> {
    blocking(&state, move |node| {
        node.plugin_asset_text(&plugin_id, &path)
    })
    .await
}

// ─────────────────────────── connectors ───────────────────────────

#[tauri::command]
pub async fn connector_list(
    state: State<'_, AppStateHandle>,
) -> Result<Vec<ConnectorView>, String> {
    blocking(&state, |node| Ok(node.connector_views())).await
}

#[tauri::command]
pub async fn connector_begin(
    state: State<'_, AppStateHandle>,
    plugin_id: String,
    connector_id: String,
    label: Option<String>,
) -> Result<ConnectorConnectView, String> {
    state
        .0
        .connector_begin(&plugin_id, &connector_id, label.as_deref())
        .await
}

#[tauri::command]
pub async fn connector_complete(
    state: State<'_, AppStateHandle>,
    input: ConnectorCompleteInput,
) -> Result<(), String> {
    state.0.connector_complete(input).await
}

#[tauri::command]
pub async fn connector_status(
    state: State<'_, AppStateHandle>,
    attempt_id: String,
) -> Result<String, String> {
    Ok(state.0.connector_status(&attempt_id))
}

#[tauri::command]
pub async fn connector_disconnect(
    state: State<'_, AppStateHandle>,
    plugin_id: String,
    connection_id: String,
) -> Result<bool, String> {
    state
        .0
        .connector_disconnect(&plugin_id, &connection_id)
        .await
}

#[tauri::command]
pub async fn connector_test(
    state: State<'_, AppStateHandle>,
    plugin_id: String,
    connector_id: String,
    connection_id: String,
) -> Result<Option<String>, String> {
    state
        .0
        .connector_test(&plugin_id, &connector_id, &connection_id)
        .await
}

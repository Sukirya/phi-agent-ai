//! Desktop shell: platform paths, Tauri sinks, commands and the application
//! entry point. All domain wiring lives in `phi-node`.

mod api;
mod app;
#[cfg(any(target_os = "android", test))]
mod run_lifetime;
mod tauri_sink;

#[cfg(target_os = "android")]
mod android;

use app::{AppStateHandle, compose};
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // The certificate verifier must be ready before the first HTTPS request;
    // the model gateway can fetch models as soon as the UI is interactive.
    #[cfg(target_os = "android")]
    android::init_platform_certificates();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let state =
                compose(handle).map_err(|error| -> Box<dyn std::error::Error> { error.into() })?;
            #[cfg(target_os = "android")]
            android::register_node(&state);
            app.manage(AppStateHandle(state));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            api::background_app,
            api::recent_photos,
            api::get_bootstrap,
            api::set_language,
            api::set_workspace,
            api::set_theme,
            api::set_send_key,
            api::set_android_background_enabled,
            api::set_approval_mode,
            api::create_session,
            api::delete_session,
            api::rename_session,
            api::get_session,
            api::send_message,
            api::add_image_attachment,
            api::import_attachment_bytes,
            api::image_asset_data_url,
            api::export_image_asset,
            api::read_artifact,
            api::artifact_absolute_path,
            api::approve,
            api::cancel_run,
            api::list_providers,
            api::save_provider,
            api::remove_provider,
            api::set_active_provider,
            api::test_provider,
            api::preview_models,
            api::describe_models,
            api::get_image_status,
            api::configure_image,
            api::get_decision_status,
            api::configure_decision,
            api::test_decision,
            api::list_auxiliary_roles,
            api::set_auxiliary_role,
            api::clear_auxiliary_role,
            api::settle_auxiliary,
            api::list_memories,
            api::search_memories,
            api::get_memory_stats,
            api::add_memory,
            api::forget_memories,
            api::plugin_catalog,
            api::plugin_detail,
            api::plugin_install,
            api::plugin_uninstall,
            api::plugin_set_enabled,
            api::plugin_set_trusted,
            api::plugin_set_config,
            api::plugin_asset_text,
            api::connector_list,
            api::connector_begin,
            api::connector_complete,
            api::connector_status,
            api::connector_disconnect,
            api::connector_test,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

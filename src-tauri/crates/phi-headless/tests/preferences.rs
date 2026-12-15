//! Interface preferences are node-wide: both shells read them from the
//! bootstrap and every write must survive a restart. This test composes the
//! same `Node` the desktop shell uses, without any Tauri surface.

use std::path::PathBuf;

use phi_node::{NodeConfig, compose};

fn temp_root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("phi-prefs-{name}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(root.join("data")).unwrap();
    std::fs::create_dir_all(root.join("workspace")).unwrap();
    root
}

fn config(root: &std::path::Path) -> NodeConfig {
    NodeConfig {
        data_dir: root.join("data"),
        workspace: None,
        fallback_workspace: Some(root.join("workspace")),
        event_sinks: Vec::new(),
        stream_sink: None,
        language: Some("en".to_string()),
        writable: true,
    }
}

#[test]
fn media_import_checks_file_headers_and_rejects_unsupported_sends() {
    let root = temp_root("media");
    let node = compose(config(&root)).expect("compose");
    let session = node.create_session(None).unwrap();
    assert!(
        node.add_media_attachment_bytes(vec![1, 2], "bad.mp4", &session.id)
            .is_err()
    );
    let asset = node
        .add_media_attachment_bytes(b"RIFF0000WAVE".to_vec(), "clip.wav", &session.id)
        .unwrap();
    assert_eq!(asset.mime, "audio/wav");
    let error = node
        .send_message_full(&session.id, "", None, None, None, &[asset.asset_id])
        .unwrap_err();
    assert!(error.contains("Astra"), "{error}");
    drop(node);
    // Windows can retain the node's journal handle after the test ends.
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn settings_can_list_running_plugins() {
    let root = temp_root("plugins");
    let node = compose(config(&root)).expect("compose");
    assert!(!node.active_plugins().is_empty());
    drop(node);
    // Windows can retain the node's journal handle after the test ends.
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn preferences_default_and_persist_across_restarts() {
    let root = temp_root("persist");
    {
        let node = compose(config(&root)).expect("compose");
        let initial = node.bootstrap().expect("bootstrap").preferences;
        assert_eq!(initial.theme, "system");
        assert_eq!(initial.send_key, "enter");
        assert_eq!(initial.approval_mode, "standard");
        assert!(!initial.android_background_enabled);
        node.set_android_background_enabled(true)
            .expect("enable background");

        node.set_theme("dark").expect("set theme");
        node.set_send_key("mod_enter").expect("set send key");
        node.set_approval_mode("full_access")
            .expect("set approval mode");
        let updated = node.bootstrap().expect("bootstrap").preferences;
        assert_eq!(updated.theme, "dark");
        assert_eq!(updated.send_key, "mod_enter");
        assert_eq!(updated.approval_mode, "full_access");
    }

    {
        let node = compose(config(&root)).expect("recompose");
        let restored = node.bootstrap().expect("bootstrap").preferences;
        assert_eq!(restored.theme, "dark");
        assert_eq!(restored.send_key, "mod_enter");
        assert_eq!(restored.approval_mode, "full_access");
        assert!(restored.android_background_enabled);
        node.set_android_background_enabled(false)
            .expect("disable background");
    }
    {
        let node = compose(config(&root)).expect("recompose after disable");
        assert!(!node.preferences().android_background_enabled);
    }

    // The node keeps file handles open on Windows; the OS temp directory
    // cleans the root up, matching the other headless tests.
}

#[test]
fn invalid_preferences_are_rejected_without_changing_state() {
    let root = temp_root("reject");
    let node = compose(config(&root)).expect("compose");
    node.set_theme("light").expect("set theme");

    let error = node.set_theme("sepia").unwrap_err();
    assert!(error.contains("sepia"), "{error}");
    let error = node.set_send_key("tab").unwrap_err();
    assert!(error.contains("tab"), "{error}");
    let error = node.set_approval_mode("always").unwrap_err();
    assert!(error.contains("always"), "{error}");
    assert_eq!(node.preferences().theme, "light");
    assert_eq!(node.preferences().send_key, "enter");
    assert_eq!(node.preferences().approval_mode, "standard");
}

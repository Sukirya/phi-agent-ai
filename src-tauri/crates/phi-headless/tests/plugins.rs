//! Headless plugin and connector surface.
//!
//! These tests run the real `phi-headless` binary against a temporary data
//! directory. They prove the shared plugin manager is exercised without the
//! desktop UI: built-in plugins, install/enable/disable, bootstrap UI
//! contributions, and skill discovery.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

fn temp_data(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("phi-headless-plugins-{name}-{stamp}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn command(data_dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_phi-headless"))
        .arg("--data-dir")
        .arg(data_dir)
        .args(["--quiet", "--lang", "en"])
        .args(args)
        .env("ANTHROPIC_API_KEY", "")
        .env("PHI_API_KEY", "")
        .output()
        .expect("phi-headless should start")
}

fn json_lines(output: &Output) -> Vec<Value> {
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .flat_map(|value| match value {
            Value::Array(items) => items,
            other => vec![other],
        })
        .collect()
}

fn example(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../examples/plugins")
        .join(name)
}

#[test]
fn builtin_plugin_lists_details_and_bootstrap_contributions() {
    let data = temp_data("builtin");
    let output = command(&data, &["plugins", "list"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let plugins = json_lines(&output);
    let inline = plugins
        .iter()
        .find(|plugin| plugin["id"] == "phi.inline-ui")
        .unwrap_or_else(|| {
            panic!(
                "inline UI is listed; stdout={} stderr={}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            )
        });
    assert_eq!(inline["enabled"], true);
    assert_eq!(inline["builtin"], true);
    assert!(
        inline["capabilities"]
            .as_array()
            .unwrap()
            .iter()
            .any(|value| value == "ui")
    );

    let output = command(&data, &["plugins", "show", "phi.inline-ui"]);
    assert!(output.status.success());
    let detail = json_lines(&output).pop().unwrap();
    assert_eq!(detail["ui"]["renderers"][0]["fence"], "html");
    assert!(
        detail["skills"]
            .as_array()
            .unwrap()
            .iter()
            .any(|skill| skill["name"] == "inline-ui")
    );

    let output = command(&data, &["bootstrap"]);
    assert!(output.status.success());
    let bootstrap = json_lines(&output).pop().unwrap();
    assert!(
        bootstrap["pluginUi"]
            .as_array()
            .unwrap()
            .iter()
            .any(|plugin| plugin["pluginId"] == "phi.inline-ui")
    );
    assert!(
        bootstrap["skills"]
            .as_array()
            .unwrap()
            .iter()
            .any(|skill| skill["name"] == "inline-ui")
    );
}

#[test]
fn disabling_the_inline_ui_plugin_removes_prompt_skill_and_renderer() {
    let data = temp_data("disable");
    assert!(
        command(&data, &["plugins", "disable", "phi.inline-ui"])
            .status
            .success()
    );
    let output = command(&data, &["bootstrap"]);
    let bootstrap = json_lines(&output).pop().unwrap();
    assert!(bootstrap["pluginUi"].as_array().unwrap().is_empty());
    assert!(bootstrap["skills"].as_array().unwrap().is_empty());

    // Re-enabling restores every contribution without a restart.
    assert!(
        command(&data, &["plugins", "enable", "phi.inline-ui"])
            .status
            .success()
    );
    let output = command(&data, &["bootstrap"]);
    let bootstrap = json_lines(&output).pop().unwrap();
    assert!(!bootstrap["pluginUi"].as_array().unwrap().is_empty());
    assert!(!bootstrap["skills"].as_array().unwrap().is_empty());
}

#[test]
fn installs_and_removes_a_third_party_skill_plugin() {
    let data = temp_data("install");
    let source = example("meeting-notes");
    let output = command(&data, &["plugins", "install", &source.to_string_lossy()]);
    assert!(
        output.status.success(),
        "install failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let installed = json_lines(&output).pop().unwrap();
    assert_eq!(installed["id"], "example.meeting-notes");
    assert_eq!(installed["enabled"], true);
    assert_eq!(installed["trusted"], false);

    let output = command(&data, &["bootstrap"]);
    let bootstrap = json_lines(&output).pop().unwrap();
    assert!(
        bootstrap["skills"]
            .as_array()
            .unwrap()
            .iter()
            .any(|skill| skill["name"] == "meeting-notes")
    );

    // The skill carries no code, so it is usable without trusting the plugin.
    let output = command(&data, &["plugins", "uninstall", "example.meeting-notes"]);
    assert!(output.status.success());
    let output = command(&data, &["bootstrap"]);
    let bootstrap = json_lines(&output).pop().unwrap();
    assert!(
        !bootstrap["skills"]
            .as_array()
            .unwrap()
            .iter()
            .any(|skill| skill["name"] == "meeting-notes")
    );
    assert!(!data.join("plugins").join("example.meeting-notes").exists());
}

#[test]
fn connector_list_and_unknown_plugin_errors_are_honest() {
    let data = temp_data("connectors");
    let output = command(&data, &["connectors", "list"]);
    assert!(output.status.success());
    assert!(json_lines(&output).is_empty(), "no connectors are declared");

    let output = command(&data, &["plugins", "disable", "missing.plugin"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Unknown plugin"));
}

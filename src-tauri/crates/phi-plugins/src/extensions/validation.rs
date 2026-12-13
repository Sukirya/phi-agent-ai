use std::collections::HashSet;
use std::path::Path;

use serde_json::Value;

use crate::extensions::assets;
use crate::tools::api::ToolCapability;
use phi_domain::contracts::plugin::{PluginConfigField, PluginManifest, RendererKind};

const MAX_CONFIG_VALUE_CHARS: usize = 8_000;

const KNOWN_HOOKS: &[&str] = &[
    "session.created",
    "session.ended",
    "message.submitted",
    "context.assemble",
    "context.compacted",
    "model.beforeRequest",
    "tool.beforeInvoke",
    "tool.afterInvoke",
    "run.started",
    "run.finished",
    "agent.started",
    "agent.finished",
    "plugin.enabled",
    "plugin.disabled",
    "plugin.installed",
    "plugin.uninstalled",
    "app.started",
    "app.stopping",
];

pub(crate) fn tool_id_of(plugin_id: &str, name: &str) -> String {
    let namespace: String = plugin_id
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
        .collect();
    format!("plugin__{namespace}__{name}")
}

pub(crate) fn safe_dir_name(id: &str) -> String {
    id.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

pub(crate) fn parse_capability(name: &str) -> Option<ToolCapability> {
    match name.trim() {
        "workspace_read" | "fs.read" => Some(ToolCapability::WorkspaceRead),
        "workspace_write" | "fs.write" => Some(ToolCapability::WorkspaceWrite),
        "shell" | "process.exec" => Some(ToolCapability::Shell),
        "shell_manage" => Some(ToolCapability::ShellManage),
        "tool_discovery" => Some(ToolCapability::ToolDiscovery),
        "memory_read" => Some(ToolCapability::MemoryRead),
        "memory_write" => Some(ToolCapability::MemoryWrite),
        "agent_control" => Some(ToolCapability::AgentControl),
        "agent_messaging" => Some(ToolCapability::AgentMessaging),
        "external_egress" | "net.http" => Some(ToolCapability::ExternalEgress),
        "image_generation" => Some(ToolCapability::ImageGeneration),
        "skill_read" => Some(ToolCapability::SkillRead),
        _ => None,
    }
}

pub(crate) fn side_effect_name(
    effect: phi_domain::contracts::plugin::PluginSideEffect,
) -> &'static str {
    match effect {
        phi_domain::contracts::plugin::PluginSideEffect::None => "none",
        phi_domain::contracts::plugin::PluginSideEffect::Reversible => "reversible",
        phi_domain::contracts::plugin::PluginSideEffect::Irreversible => "irreversible",
    }
}

pub(crate) fn validate_config_value(
    field: &PluginConfigField,
    value: &Value,
) -> Result<(), String> {
    if value.is_null() {
        return Ok(());
    }
    match field.field_type.as_str() {
        "number" => {
            if !value.is_number() {
                return Err(format!("{} must be a number", field.label));
            }
        }
        "boolean" => {
            if !value.is_boolean() {
                return Err(format!("{} must be true or false", field.label));
            }
        }
        "select" => {
            let Some(text) = value.as_str() else {
                return Err(format!("{} must be one of its options", field.label));
            };
            if !field.options.iter().any(|option| option.value == text) {
                return Err(format!("{} has an unknown option", field.label));
            }
        }
        _ => {
            let Some(text) = value.as_str() else {
                return Err(format!("{} must be text", field.label));
            };
            if text.chars().count() > MAX_CONFIG_VALUE_CHARS {
                return Err(format!("{} is too long", field.label));
            }
        }
    }
    Ok(())
}

pub(crate) fn validate_manifest(
    manifest: &PluginManifest,
    package_dir: Option<&Path>,
) -> Result<(), String> {
    if !valid_plugin_id(&manifest.id) {
        return Err(format!(
            "Plugin id `{}` must be lowercase letters, digits, `.`, `-` or `_`",
            manifest.id
        ));
    }
    if manifest.name.trim().is_empty() {
        return Err("Plugin name is empty".to_string());
    }
    if manifest.version.trim().is_empty() {
        return Err("Plugin version is empty".to_string());
    }
    if manifest.api_version != phi_domain::contracts::plugin::PLUGIN_API_VERSION {
        return Err(format!(
            "Plugin targets API version {}; this host supports {}",
            manifest.api_version,
            phi_domain::contracts::plugin::PLUGIN_API_VERSION
        ));
    }
    if !matches!(manifest.prompt_scope.as_str(), "lead" | "all") {
        return Err("promptScope must be `lead` or `all`".to_string());
    }
    if !platform_allowed(&manifest.platforms) {
        return Err(format!(
            "Plugin does not support this platform ({})",
            current_platform()
        ));
    }
    if let Some(prompt) = &manifest.prompt {
        assets::safe_relative(prompt)?;
    }
    for skill in &manifest.skills {
        assets::safe_relative(skill)?;
        if !skill.ends_with("SKILL.md") {
            return Err(format!(
                "Skill path `{skill}` must point at a SKILL.md file"
            ));
        }
    }
    let mut tool_names = HashSet::new();
    for tool in &manifest.tools {
        if !valid_tool_name(&tool.name) {
            return Err(format!(
                "Tool name `{}` must start with a letter and use letters, digits, - or _",
                tool.name
            ));
        }
        if !tool_names.insert(tool.name.clone()) {
            return Err(format!("Duplicate tool name `{}`", tool.name));
        }
        if tool_id_of(&manifest.id, &tool.name).len() > 64 {
            return Err(format!(
                "Tool `{}` is too long once namespaced; shorten the plugin id or tool name",
                tool.name
            ));
        }
        if !tool.input_schema.is_object() {
            return Err(format!(
                "Tool `{}` needs a JSON object input schema",
                tool.name
            ));
        }
        for capability in &tool.capabilities {
            if parse_capability(capability).is_none() {
                return Err(format!(
                    "Tool `{}` declares unknown capability `{capability}`",
                    tool.name
                ));
            }
        }
        if let Some(connector) = &tool.connector
            && !manifest.connectors.iter().any(|item| item.id == *connector)
        {
            return Err(format!(
                "Tool `{}` references unknown connector `{connector}`",
                tool.name
            ));
        }
    }
    for hook in &manifest.hooks {
        if !KNOWN_HOOKS.contains(&hook.as_str()) {
            return Err(format!("Unknown hook `{hook}`"));
        }
    }
    if !manifest.tools.is_empty() && manifest.runtime.is_none() {
        return Err("Tools require a sidecar runtime (`runtime.command`)".to_string());
    }
    let mut connector_ids = HashSet::new();
    for connector in &manifest.connectors {
        if !valid_plugin_id(&connector.id) {
            return Err(format!("Connector id `{}` is invalid", connector.id));
        }
        if !connector_ids.insert(connector.id.clone()) {
            return Err(format!("Duplicate connector `{}`", connector.id));
        }
        for tool in &connector.tools {
            if !manifest.tools.iter().any(|item| item.name == *tool) {
                return Err(format!(
                    "Connector `{}` references unknown tool `{tool}`",
                    connector.id
                ));
            }
        }
        match connector.auth.kind.as_str() {
            "api_key" => {
                if connector.auth.fields.is_empty() {
                    return Err(format!(
                        "Connector `{}` needs at least one field",
                        connector.id
                    ));
                }
                for field in &connector.auth.fields {
                    if !valid_key(&field.key) {
                        return Err(format!("Connector field `{}` is invalid", field.key));
                    }
                }
            }
            "oauth2" => {
                let oauth = connector.auth.oauth.as_ref().ok_or_else(|| {
                    format!(
                        "Connector `{}` is missing its OAuth configuration",
                        connector.id
                    )
                })?;
                if reqwest::Url::parse(&oauth.authorization_url).is_err() {
                    return Err(format!(
                        "Connector `{}` has an invalid authorization URL",
                        connector.id
                    ));
                }
                if reqwest::Url::parse(&oauth.token_url).is_err() {
                    return Err(format!(
                        "Connector `{}` has an invalid token URL",
                        connector.id
                    ));
                }
                if oauth.client_id.trim().is_empty() {
                    return Err(format!(
                        "Connector `{}` has an empty client id",
                        connector.id
                    ));
                }
            }
            "custom" => {}
            other => {
                return Err(format!(
                    "Connector `{}` uses unknown auth kind `{other}`",
                    connector.id
                ));
            }
        }
    }
    let mut renderer_ids = HashSet::new();
    for renderer in &manifest.ui.message_renderers {
        if !renderer_ids.insert(renderer.id.clone()) {
            return Err(format!("Duplicate UI renderer `{}`", renderer.id));
        }
        match renderer.kind {
            RendererKind::Declarative => {
                let style = renderer.style.as_deref().ok_or_else(|| {
                    format!("Declarative renderer `{}` needs a style file", renderer.id)
                })?;
                assets::safe_relative(style)?;
            }
            RendererKind::Iframe => {
                let entry = renderer
                    .entry
                    .as_deref()
                    .ok_or_else(|| format!("UI renderer `{}` needs an HTML entry", renderer.id))?;
                assets::safe_relative(entry)?;
            }
        }
        if let Some(fence) = &renderer.fence
            && !valid_fence(fence)
        {
            return Err(format!(
                "Renderer `{}` has an invalid fence tag",
                renderer.id
            ));
        }
    }
    for panel in &manifest.ui.panels {
        assets::safe_relative(&panel.entry)?;
    }
    for field in &manifest.config {
        if !valid_key(&field.key) {
            return Err(format!("Setting key `{}` is invalid", field.key));
        }
        if field.field_type == "secret" {
            return Err(format!(
                "Setting `{}` uses a secret field; API v1 stores secrets only in connectors",
                field.key
            ));
        }
        if !matches!(
            field.field_type.as_str(),
            "string" | "text" | "number" | "boolean" | "select"
        ) {
            return Err(format!(
                "Setting `{}` uses unknown type `{}`",
                field.key, field.field_type
            ));
        }
        validate_config_value(field, &field.default)?;
    }
    if let Some(runtime) = &manifest.runtime {
        if runtime.kind != "sidecar" {
            return Err(format!("Unknown runtime kind `{}`", runtime.kind));
        }
        if cfg!(any(target_os = "android", target_os = "ios")) {
            return Err("Plugins with executable runtimes are not supported on mobile".to_string());
        }
        if package_dir.is_none() && !runtime.command.starts_with("./") {
            return Err("Built-in plugins cannot declare an executable runtime".to_string());
        }
    }
    Ok(())
}

fn valid_plugin_id(id: &str) -> bool {
    let mut chars = id.chars();
    matches!(chars.next(), Some(first) if first.is_ascii_lowercase() || first.is_ascii_digit())
        && id.len() <= 64
        && chars.all(|ch| {
            ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '.' | '-' | '_')
        })
}

fn valid_tool_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(first) if first.is_ascii_alphabetic())
        && name.len() <= 48
        && chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-'))
}

fn valid_key(key: &str) -> bool {
    let mut chars = key.chars();
    matches!(chars.next(), Some(first) if first.is_ascii_alphabetic() || first == '_')
        && key.len() <= 64
        && chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-'))
}

fn valid_fence(fence: &str) -> bool {
    !fence.is_empty()
        && fence.len() <= 32
        && fence
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '+'))
}

fn current_platform() -> &'static str {
    if cfg!(target_os = "android") {
        "android"
    } else if cfg!(target_os = "ios") {
        "ios"
    } else {
        "desktop"
    }
}

pub(crate) fn platform_allowed(platforms: &[String]) -> bool {
    if platforms.is_empty() {
        return true;
    }
    if platforms
        .iter()
        .any(|platform| platform == current_platform())
    {
        return true;
    }
    if cfg!(any(target_os = "android", target_os = "ios")) {
        return false;
    }
    platforms.iter().any(|platform| {
        matches!(
            platform.as_str(),
            "desktop" | "server" | "headless" | "linux" | "windows" | "macos"
        )
    })
}

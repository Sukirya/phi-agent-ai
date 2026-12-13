use std::collections::HashMap;

use phi_domain::contracts::provider::{ModelSpec, ProviderProfile, ProviderView, SecretRef};

use crate::gateway::model_catalog;
use phi_i18n as i18n;

#[derive(Clone, Debug)]
pub struct ResolvedProvider {
    pub profile: ProviderProfile,
    pub api_key: Option<String>,
}

pub(super) fn view_of(profile: &ProviderProfile, active: bool) -> ProviderView {
    ProviderView {
        id: profile.id.clone(),
        name: profile.name.clone(),
        protocol: profile.protocol.as_str().to_string(),
        base_url: profile.base_url.clone(),
        model: profile.model.clone(),
        models: profile.models.clone(),
        model_map: profile.model_map.clone(),
        headers: profile.headers.clone(),
        enabled: profile.enabled,
        active,
        has_key: profile.has_key(),
        key_hint: profile.api_key.as_ref().map(SecretRef::hint),
        auth: profile.auth_mode().as_str().to_string(),
        max_output_tokens: profile.max_output_tokens,
        temperature: profile.temperature,
        sort_index: profile.sort_index,
        icon: profile.icon.clone(),
        icon_color: profile.icon_color.clone(),
        website_url: profile.website_url.clone(),
        notes: profile.notes.clone(),
        created_at: profile.created_at.clone(),
        updated_at: profile.updated_at.clone(),
    }
}

pub(super) fn normalize_models(models: Vec<ModelSpec>) -> Vec<ModelSpec> {
    let mut out: Vec<ModelSpec> = Vec::new();
    for mut model in models {
        model.normalize();
        if model.id.is_empty() {
            continue;
        }
        if out
            .iter()
            .any(|existing| existing.id.eq_ignore_ascii_case(&model.id))
        {
            continue;
        }
        out.push(model_catalog::enrich(model));
    }
    out
}

pub(super) fn validate_headers(headers: &HashMap<String, String>) -> Result<(), String> {
    for (key, value) in headers {
        let name = key.trim().to_ascii_lowercase();
        if name.is_empty() {
            return Err(i18n::t("Custom header name cannot be empty"));
        }
        if name == "authorization" || name == "x-api-key" || name == "anthropic-version" {
            return Err(i18n::t_args(
                "Header {key} is managed by the gateway and cannot be overridden in custom headers",
                &[("key", key.clone())],
            ));
        }
        if key.contains('\r') || key.contains('\n') || value.contains('\r') || value.contains('\n')
        {
            return Err(i18n::t_args(
                "Header {key} contains an invalid newline",
                &[("key", key.clone())],
            ));
        }
    }
    Ok(())
}

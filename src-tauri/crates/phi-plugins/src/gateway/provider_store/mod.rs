mod file;
mod seed;
mod view;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use chrono::Utc;
use uuid::Uuid;

use phi_domain::contracts::provider::{
    AuthMode, ModelSpec, Protocol, ProviderFile, ProviderInput, ProviderProfile, ProviderView,
    SecretRef,
};

use crate::gateway::model_catalog;
use phi_i18n as i18n;
use phi_kernel::ports::LogPort;

use self::file::{load_provider_file, repair_active_id, save_provider_file};
use self::seed::{api_key_env, default_base_url, default_model};
use self::view::{normalize_models, validate_headers, view_of};

pub use self::view::ResolvedProvider;

pub struct ProviderStore {
    path: PathBuf,
    inner: RwLock<ProviderFile>,
}

impl ProviderStore {
    pub fn load(path: PathBuf, log: Arc<dyn LogPort>) -> Self {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let file = load_provider_file(&path, log.as_ref());
        Self {
            path,
            inner: RwLock::new(file),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn snapshot(&self) -> ProviderFile {
        self.inner.read().unwrap().clone()
    }

    pub fn views(&self) -> Vec<ProviderView> {
        let file = self.snapshot();
        let active = file.active_id.clone();
        let mut views: Vec<ProviderView> = file
            .providers
            .iter()
            .map(|profile| view_of(profile, active.as_deref() == Some(profile.id.as_str())))
            .collect();
        views.sort_by(|a, b| {
            a.sort_index
                .cmp(&b.sort_index)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        views
    }

    pub fn view(&self, id: &str) -> Option<ProviderView> {
        let file = self.snapshot();
        file.providers
            .iter()
            .find(|provider| provider.id == id)
            .map(|profile| view_of(profile, file.active_id.as_deref() == Some(id)))
    }

    pub fn active_id(&self) -> Option<String> {
        self.inner.read().unwrap().active_id.clone()
    }

    pub fn active(&self) -> Option<ProviderProfile> {
        let file = self.inner.read().unwrap();
        let id = file.active_id.as_deref()?;
        file.providers
            .iter()
            .find(|provider| provider.id == id)
            .cloned()
    }

    pub fn set_active(&self, id: &str) -> Result<(), String> {
        let mut file = self.inner.write().unwrap();
        let profile = file
            .providers
            .iter()
            .find(|provider| provider.id == id)
            .ok_or_else(|| unknown_provider(id))?;
        if !profile.enabled {
            return Err(i18n::t_args(
                "Provider {name} is disabled",
                &[("name", profile.name.clone())],
            ));
        }
        if profile.model.trim().is_empty() {
            return Err(i18n::t_args(
                "Provider {name} has no primary model yet",
                &[("name", profile.name.clone())],
            ));
        }
        file.active_id = Some(id.to_string());
        save_provider_file(&self.path, &file)?;
        Ok(())
    }

    pub fn upsert(&self, input: ProviderInput) -> Result<ProviderView, String> {
        let mut file = self.inner.write().unwrap();
        let existing_index = match input.id.as_deref() {
            Some(id) => {
                let index = file
                    .providers
                    .iter()
                    .position(|provider| provider.id == id)
                    .ok_or_else(|| unknown_provider(id))?;
                Some(index)
            }
            None => None,
        };

        let now = Utc::now().to_rfc3339();
        let mut profile = match existing_index {
            Some(index) => file.providers[index].clone(),
            None => {
                let sort_index = file
                    .providers
                    .iter()
                    .map(|provider| provider.sort_index + 1)
                    .max()
                    .unwrap_or(0);
                ProviderProfile {
                    id: format!("prov_{}", Uuid::new_v4().simple()),
                    name: String::new(),
                    protocol: Protocol::AnthropicMessages,
                    base_url: String::new(),
                    api_key: None,
                    model: String::new(),
                    models: Vec::new(),
                    model_map: HashMap::new(),
                    auth: None,
                    headers: HashMap::new(),
                    max_output_tokens: None,
                    temperature: None,
                    enabled: true,
                    sort_index,
                    icon: None,
                    icon_color: None,
                    website_url: None,
                    notes: None,
                    created_at: now.clone(),
                    updated_at: now.clone(),
                }
            }
        };

        let models_provided = input.models.is_some();
        let model_provided = input.model.is_some();
        if let Some(protocol) = input.protocol.as_deref() {
            profile.protocol = Protocol::parse(protocol)?;
            if input.auth.is_none() {
                profile.auth = None;
            }
        }
        if let Some(name) = input.name {
            profile.name = name.trim().to_string();
        }
        if let Some(base_url) = input.base_url {
            profile.base_url = base_url.trim().trim_end_matches('/').to_string();
        }
        if let Some(model) = input.model {
            profile.model = model.trim().to_string();
        }
        if let Some(models) = input.models {
            profile.models = normalize_models(models);
        }
        if let Some(model_map) = input.model_map {
            profile.model_map = model_map;
        }
        if let Some(auth) = input.auth.as_deref() {
            profile.auth = Some(AuthMode::parse(auth)?);
        }
        if let Some(api_key) = input.api_key.as_deref() {
            let normalized = SecretRef::normalize(api_key);
            if normalized.is_some() && input.auth.is_none() && profile.auth == Some(AuthMode::None)
            {
                profile.auth = None;
            }
            profile.api_key = normalized;
            if profile.api_key.is_none() && input.auth.is_none() {
                profile.auth = Some(AuthMode::None);
            }
        }
        if let Some(headers) = input.headers {
            validate_headers(&headers)?;
            profile.headers = headers;
        }
        if let Some(max_output_tokens) = input.max_output_tokens {
            if max_output_tokens == 0 {
                return Err(i18n::t("maxOutputTokens must be greater than 0"));
            }
            profile.max_output_tokens = Some(max_output_tokens);
        }
        if let Some(temperature) = input.temperature {
            if !(0.0..=2.0).contains(&temperature) {
                return Err(i18n::t("temperature must be between 0 and 2"));
            }
            profile.temperature = Some(temperature);
        }
        if input.clear_max_output_tokens {
            profile.max_output_tokens = None;
        }
        if input.clear_temperature {
            profile.temperature = None;
        }
        if let Some(enabled) = input.enabled {
            profile.enabled = enabled;
        }
        if let Some(sort_index) = input.sort_index {
            profile.sort_index = sort_index;
        }
        if input.icon.is_some() {
            profile.icon = input.icon;
        }
        if input.icon_color.is_some() {
            profile.icon_color = input.icon_color;
        }
        if input.website_url.is_some() {
            profile.website_url = input.website_url;
        }
        if input.notes.is_some() {
            profile.notes = input.notes;
        }

        if profile.model.is_empty()
            || (models_provided
                && !model_provided
                && !profile.models.is_empty()
                && !profile
                    .models
                    .iter()
                    .any(|model| model.id.eq_ignore_ascii_case(&profile.model)))
        {
            profile.model = profile
                .models
                .first()
                .map(|model| model.id.clone())
                .unwrap_or_default();
        }
        if !profile.model.is_empty()
            && !profile
                .models
                .iter()
                .any(|model| model.id.eq_ignore_ascii_case(&profile.model))
        {
            profile
                .models
                .push(model_catalog::enrich(ModelSpec::from_id(
                    profile.model.clone(),
                )));
        }
        profile.models = normalize_models(profile.models);

        if profile.name.is_empty() {
            return Err(i18n::t("Provider name cannot be empty"));
        }
        if profile.base_url.is_empty() {
            return Err(i18n::t("baseUrl cannot be empty"));
        }
        if !(profile.base_url.starts_with("http://") || profile.base_url.starts_with("https://")) {
            return Err(i18n::t("baseUrl must start with http:// or https://"));
        }
        if profile.auth_mode() != AuthMode::None && profile.api_key.is_none() {
            return Err(i18n::t(
                "This auth mode requires an API key (an env:NAME reference works)",
            ));
        }

        profile.updated_at = now;
        match existing_index {
            Some(index) => file.providers[index] = profile.clone(),
            None => file.providers.push(profile.clone()),
        }
        if file.active_id.is_none() && profile.enabled && !profile.model.is_empty() {
            file.active_id = Some(profile.id.clone());
        }
        repair_active_id(&mut file);
        save_provider_file(&self.path, &file)?;
        let active = file.active_id.as_deref() == Some(profile.id.as_str());
        Ok(view_of(&profile, active))
    }

    pub fn remove(&self, id: &str) -> Result<bool, String> {
        let mut file = self.inner.write().unwrap();
        let before = file.providers.len();
        file.providers.retain(|provider| provider.id != id);
        if file.providers.len() == before {
            return Ok(false);
        }
        repair_active_id(&mut file);
        save_provider_file(&self.path, &file)?;
        Ok(true)
    }

    pub fn set_api_key(&self, key: &str) -> Result<ProviderView, String> {
        let active = self.active_id();
        if let Some(id) = active {
            return self.upsert(ProviderInput {
                id: Some(id),
                api_key: Some(key.to_string()),
                ..Default::default()
            });
        }
        if key.trim().is_empty() {
            return Err(i18n::t("No provider is available"));
        }
        self.upsert(ProviderInput {
            name: Some("Anthropic".to_string()),
            protocol: Some("anthropic_messages".to_string()),
            base_url: Some(default_base_url()),
            api_key: Some(key.to_string()),
            model: Some(default_model()),
            auth: Some("x_api_key".to_string()),
            ..Default::default()
        })
    }

    pub fn seed_from_env(&self) -> Result<(), String> {
        {
            let file = self.inner.read().unwrap();
            if !file.providers.is_empty() {
                return Ok(());
            }
        }
        let Some(key_env) = api_key_env() else {
            return Ok(());
        };
        self.upsert(ProviderInput {
            name: Some("Anthropic".to_string()),
            protocol: Some("anthropic_messages".to_string()),
            base_url: Some(default_base_url()),
            api_key: Some(format!("env:{key_env}")),
            model: Some(default_model()),
            auth: Some("x_api_key".to_string()),
            ..Default::default()
        })?;
        Ok(())
    }

    pub fn mark_models(&self, id: &str, models: Vec<String>) -> Result<(), String> {
        let mut file = self.inner.write().unwrap();
        let profile = file
            .providers
            .iter_mut()
            .find(|provider| provider.id == id)
            .ok_or_else(|| unknown_provider(id))?;
        for model_id in models {
            let model_id = model_id.trim();
            if model_id.is_empty() {
                continue;
            }
            if profile
                .models
                .iter()
                .any(|model| model.id.eq_ignore_ascii_case(model_id))
            {
                continue;
            }
            let mut spec = ModelSpec::from_id(model_id.to_string());
            spec.source = "fetched".to_string();
            profile.models.push(model_catalog::enrich(spec));
        }
        profile.models = normalize_models(profile.models.clone());
        if profile.model.is_empty()
            && let Some(first) = profile.models.first()
        {
            profile.model = first.id.clone();
        }
        profile.updated_at = Utc::now().to_rfc3339();
        save_provider_file(&self.path, &file)?;
        Ok(())
    }

    pub fn resolve_active(&self) -> Result<Option<ResolvedProvider>, String> {
        match self.active() {
            Some(profile) => self.resolve_profile_inner(&profile, true).map(Some),
            None => Ok(None),
        }
    }

    pub fn resolve(&self, id: &str) -> Result<ResolvedProvider, String> {
        let file = self.snapshot();
        self.resolve_profile_inner(&profile_by_id(&file, id)?, true)
    }

    pub fn resolve_for_listing(&self, id: &str) -> Result<ResolvedProvider, String> {
        let file = self.snapshot();
        self.resolve_profile_inner(&profile_by_id(&file, id)?, false)
    }

    pub fn resolve_active_for_listing(&self) -> Result<Option<ResolvedProvider>, String> {
        match self.active() {
            Some(profile) => self.resolve_profile_inner(&profile, false).map(Some),
            None => Ok(None),
        }
    }

    fn resolve_profile_inner(
        &self,
        profile: &ProviderProfile,
        require_model: bool,
    ) -> Result<ResolvedProvider, String> {
        if !profile.enabled {
            return Err(i18n::t_args(
                "Provider {name} is disabled",
                &[("name", profile.name.clone())],
            ));
        }
        if profile.base_url.trim().is_empty() {
            return Err(i18n::t_args(
                "Provider {name} is missing baseUrl",
                &[("name", profile.name.clone())],
            ));
        }
        if require_model && profile.model.trim().is_empty() {
            return Err(i18n::t_args(
                "Provider {name} is missing model",
                &[("name", profile.name.clone())],
            ));
        }
        let api_key = match profile.auth_mode() {
            AuthMode::None => None,
            _ => match &profile.api_key {
                Some(secret) => Some(secret.resolve().map_err(|error| {
                    i18n::t_args(
                        "Provider {name}: {error}",
                        &[("name", profile.name.clone()), ("error", error)],
                    )
                })?),
                None => {
                    return Err(i18n::t_args(
                        "Provider {name} has no API key",
                        &[("name", profile.name.clone())],
                    ));
                }
            },
        };
        Ok(ResolvedProvider {
            profile: profile.clone(),
            api_key,
        })
    }
}

fn unknown_provider(id: &str) -> String {
    i18n::t_args("Unknown provider: {id}", &[("id", id.to_string())])
}

fn profile_by_id(file: &ProviderFile, id: &str) -> Result<ProviderProfile, String> {
    file.providers
        .iter()
        .find(|provider| provider.id == id)
        .cloned()
        .ok_or_else(|| unknown_provider(id))
}

use serde::{Deserialize, Serialize};

use phi_domain::contracts::provider::SecretRef;
use phi_domain::contracts::web::{WebConfigInput, WebFetchStatus, WebSearchStatus, WebStatus};
use phi_i18n as i18n;

use super::search::SearchProvider;
use super::url;

const DEFAULT_MAX_RESULTS: u32 = 5;
const DEFAULT_MAX_PER_TURN: u32 = 10;
const DEFAULT_MAX_BYTES: u64 = 5 * 1024 * 1024;
const DEFAULT_TIMEOUT_SECS: u64 = 30;
const DEFAULT_MAX_CHARS: usize = 50_000;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct WebConfig {
    pub(super) search: SearchConfig,
    pub(super) fetch: FetchConfig,
}

impl Default for WebConfig {
    fn default() -> Self {
        Self {
            search: SearchConfig::default(),
            fetch: FetchConfig::default(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct SearchConfig {
    pub(super) enabled: bool,
    pub(super) provider: String,
    pub(super) endpoint: String,
    pub(super) api_key: Option<SecretRef>,
    pub(super) max_results: u32,
    pub(super) max_per_turn: u32,
    pub(super) egress_granted: bool,
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            provider: "tavily".to_string(),
            endpoint: String::new(),
            api_key: None,
            max_results: DEFAULT_MAX_RESULTS,
            max_per_turn: DEFAULT_MAX_PER_TURN,
            egress_granted: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct FetchConfig {
    pub(super) enabled: bool,
    pub(super) egress_granted: bool,
    pub(super) max_bytes: u64,
    pub(super) timeout_secs: u64,
    pub(super) max_chars: usize,
    pub(super) max_per_turn: u32,
}

impl Default for FetchConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            egress_granted: false,
            max_bytes: DEFAULT_MAX_BYTES,
            timeout_secs: DEFAULT_TIMEOUT_SECS,
            max_chars: DEFAULT_MAX_CHARS,
            max_per_turn: DEFAULT_MAX_PER_TURN,
        }
    }
}

impl super::WebPlugin {
    pub(super) fn effective_endpoint(config: &SearchConfig) -> String {
        if config.endpoint.trim().is_empty() {
            url::DEFAULT_TAVILY_ENDPOINT.to_string()
        } else {
            config.endpoint.trim().to_string()
        }
    }

    pub(super) fn search_reason(&self, config: &WebConfig) -> Option<String> {
        let search = &config.search;
        if !search.enabled {
            return Some(i18n::t("Web search is disabled"));
        }
        if !search.egress_granted {
            return Some(i18n::t("Web search egress is not granted"));
        }
        if SearchProvider::parse(&search.provider).is_none() {
            return Some(i18n::t_args(
                "Unknown web search provider: {provider}",
                &[("provider", search.provider.clone())],
            ));
        }
        let endpoint = Self::effective_endpoint(search);
        if let Err(error) = url::validate_endpoint(&endpoint) {
            return Some(error);
        }
        if let Some(key) = &search.api_key
            && let Err(error) = key.resolve()
        {
            return Some(error);
        }
        None
    }

    pub(super) fn fetch_reason(&self, config: &WebConfig) -> Option<String> {
        let fetch = &config.fetch;
        if !fetch.enabled {
            return Some(i18n::t("Web fetch is disabled"));
        }
        if !fetch.egress_granted {
            return Some(i18n::t("Web fetch egress is not granted"));
        }
        None
    }

    pub(super) fn status_of(&self, config: &WebConfig) -> WebStatus {
        let search_reason = self.search_reason(config);
        let fetch_reason = self.fetch_reason(config);
        let provider = SearchProvider::parse(&config.search.provider)
            .map(|provider| provider.id().to_string())
            .unwrap_or_else(|| config.search.provider.trim().to_ascii_lowercase());
        let keyless = provider == "tavily" && config.search.api_key.is_none();
        WebStatus {
            search: WebSearchStatus {
                enabled: config.search.enabled,
                ready: search_reason.is_none(),
                provider,
                endpoint: Self::effective_endpoint(&config.search),
                api_key_hint: config.search.api_key.as_ref().map(SecretRef::hint),
                keyless,
                max_results: config.search.max_results,
                max_per_turn: config.search.max_per_turn,
                egress_granted: config.search.egress_granted,
                reason: search_reason,
            },
            fetch: WebFetchStatus {
                enabled: config.fetch.enabled,
                ready: fetch_reason.is_none(),
                egress_granted: config.fetch.egress_granted,
                max_bytes: config.fetch.max_bytes,
                timeout_secs: config.fetch.timeout_secs,
                max_chars: config.fetch.max_chars,
                max_per_turn: config.fetch.max_per_turn,
                reason: fetch_reason,
            },
        }
    }

    pub(super) fn apply_input(&self, input: WebConfigInput) -> Result<WebConfig, String> {
        let current = self.config.snapshot();
        let provider = if input.search.provider.trim().is_empty() {
            current.search.provider.clone()
        } else {
            input.search.provider.trim().to_ascii_lowercase()
        };
        let parsed = SearchProvider::parse(&provider).ok_or_else(|| {
            i18n::t_args(
                "Unknown web search provider: {provider}",
                &[("provider", provider.clone())],
            )
        })?;
        let endpoint = input.search.endpoint.trim().to_string();
        let endpoint = if endpoint.is_empty() && parsed == SearchProvider::Tavily {
            url::DEFAULT_TAVILY_ENDPOINT.to_string()
        } else if endpoint.is_empty() {
            return Err(i18n::t("The SearXNG endpoint is required"));
        } else {
            endpoint
        };
        url::validate_endpoint(&endpoint)?;
        let api_key = if input.search.clear_api_key {
            None
        } else {
            match input.search.api_key.as_deref() {
                Some(value) if !value.trim().is_empty() => {
                    Some(SecretRef::normalize(value).ok_or_else(|| i18n::t("API key is empty"))?)
                }
                _ => current.search.api_key.clone(),
            }
        };
        Ok(WebConfig {
            search: SearchConfig {
                enabled: input.search.enabled,
                provider: parsed.id().to_string(),
                endpoint,
                api_key,
                max_results: clamp_u32(input.search.max_results, 1, 10, DEFAULT_MAX_RESULTS),
                max_per_turn: clamp_u32(input.search.max_per_turn, 1, 50, DEFAULT_MAX_PER_TURN),
                egress_granted: input.search.egress_granted,
            },
            fetch: FetchConfig {
                enabled: input.fetch.enabled,
                egress_granted: input.fetch.egress_granted,
                max_bytes: clamp_u64(
                    input.fetch.max_bytes,
                    1024 * 1024,
                    20 * 1024 * 1024,
                    DEFAULT_MAX_BYTES,
                ),
                timeout_secs: clamp_u64(input.fetch.timeout_secs, 5, 60, DEFAULT_TIMEOUT_SECS),
                max_chars: clamp_usize(input.fetch.max_chars, 1_000, 100_000, DEFAULT_MAX_CHARS),
                max_per_turn: clamp_u32(input.fetch.max_per_turn, 1, 50, DEFAULT_MAX_PER_TURN),
            },
        })
    }
}

fn clamp_u32(value: u32, min: u32, max: u32, default: u32) -> u32 {
    if value == 0 {
        default
    } else {
        value.clamp(min, max)
    }
}

fn clamp_u64(value: u64, min: u64, max: u64, default: u64) -> u64 {
    if value == 0 {
        default
    } else {
        value.clamp(min, max)
    }
}

fn clamp_usize(value: usize, min: usize, max: usize, default: usize) -> usize {
    if value == 0 {
        default
    } else {
        value.clamp(min, max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_disabled_until_egress_is_granted() {
        let config = WebConfig::default();
        assert!(config.search.enabled);
        assert!(!config.search.egress_granted);
        assert!(config.fetch.enabled);
        assert!(!config.fetch.egress_granted);
        assert_eq!(config.search.provider, "tavily");
    }

    #[test]
    fn clamps_limits() {
        assert_eq!(clamp_u32(0, 1, 10, 5), 5);
        assert_eq!(clamp_u32(99, 1, 10, 5), 10);
        assert_eq!(clamp_u64(1, 1024, 2048, 1024), 1024);
        assert_eq!(clamp_usize(10, 1_000, 100_000, 50_000), 1_000);
    }
}

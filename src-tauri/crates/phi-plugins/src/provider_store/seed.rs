pub(super) fn default_base_url() -> String {
    std::env::var("PHI_ANTHROPIC_BASE_URL")
        .unwrap_or_else(|_| "https://api.anthropic.com".to_string())
}

pub(super) fn default_model() -> String {
    std::env::var("PHI_MODEL").unwrap_or_else(|_| "claude-sonnet-5".to_string())
}

pub(super) fn api_key_env() -> Option<&'static str> {
    match std::env::var("ANTHROPIC_API_KEY") {
        Ok(value) if !value.trim().is_empty() => Some("ANTHROPIC_API_KEY"),
        _ => match std::env::var("PHI_API_KEY") {
            Ok(value) if !value.trim().is_empty() => Some("PHI_API_KEY"),
            _ => None,
        },
    }
}

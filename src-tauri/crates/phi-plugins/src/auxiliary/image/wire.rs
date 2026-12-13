use std::time::Duration;

use base64::Engine;
use serde_json::{Value, json};

use phi_domain::contracts::auxiliary::{ImageRequest, ImageUsage};
use phi_domain::contracts::provider::{AuthMode, ProviderProfile};
use phi_domain::contracts::util::truncate_chars;
use phi_i18n as i18n;

use super::ImagePlugin;
use super::config::ImageConfig;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ImageApi {
    OpenAiImages,
    GeminiImages,
}

pub(super) struct ImageEndpoint {
    pub(super) profile: ProviderProfile,
    pub(super) model: String,
    api_key: Option<String>,
}

pub(super) fn image_api(profile: &ProviderProfile) -> ImageApi {
    if profile
        .base_url
        .to_ascii_lowercase()
        .contains("generativelanguage.googleapis.com")
    {
        ImageApi::GeminiImages
    } else {
        ImageApi::OpenAiImages
    }
}

pub(super) fn openai_image_url(base_url: &str) -> String {
    let base = base_url.trim_end_matches('/');
    if base.ends_with("/images/generations") {
        base.to_string()
    } else {
        format!("{base}/images/generations")
    }
}

pub(super) fn gemini_image_url(base_url: &str, model: &str) -> String {
    let base = base_url.trim_end_matches('/');
    let base = base.strip_suffix("/openai").unwrap_or(base);
    format!("{base}/models/{model}:generateContent")
}

impl ImagePlugin {
    pub(super) fn endpoint(&self, config: &ImageConfig) -> Result<ImageEndpoint, String> {
        if config.model.trim().is_empty() {
            return Err(i18n::t("Image generation is not configured"));
        }
        let resolved = match config
            .provider_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
        {
            Some(id) => self.providers.resolve_for_listing(id)?,
            None => self
                .providers
                .resolve_active_for_listing()?
                .ok_or_else(|| i18n::t("No provider is configured; add one in Settings"))?,
        };
        Ok(ImageEndpoint {
            model: resolved.profile.resolve_model(&config.model),
            profile: resolved.profile,
            api_key: resolved.api_key,
        })
    }

    fn authorize(
        builder: reqwest::RequestBuilder,
        profile: &ProviderProfile,
        api_key: Option<&str>,
    ) -> reqwest::RequestBuilder {
        let Some(key) = api_key else {
            return builder;
        };
        match profile.auth_mode() {
            AuthMode::Bearer => builder.bearer_auth(key),
            AuthMode::XApiKey => builder.header("x-api-key", key),
            AuthMode::None => builder,
        }
    }

    fn with_provider_headers(
        mut builder: reqwest::RequestBuilder,
        profile: &ProviderProfile,
    ) -> reqwest::RequestBuilder {
        for (key, value) in &profile.headers {
            builder = builder.header(key, value);
        }
        builder
    }

    pub(super) async fn call_openai(
        &self,
        endpoint: &ImageEndpoint,
        config: &ImageConfig,
        request: &ImageRequest,
    ) -> Result<(Vec<(Vec<u8>, String)>, Option<ImageUsage>), String> {
        let url = openai_image_url(&endpoint.profile.base_url);
        let mut body = json!({
            "model": endpoint.model,
            "prompt": request.prompt,
            "n": request.count,
            "response_format": "b64_json",
        });
        if let Some(size) = request.size.as_ref().or(config.size.as_ref()) {
            body["size"] = json!(size);
        }
        if let Some(quality) = config.quality.as_ref() {
            body["quality"] = json!(quality);
        }
        let builder = Self::with_provider_headers(
            Self::authorize(
                self.client.post(url),
                &endpoint.profile,
                endpoint.api_key.as_deref(),
            ),
            &endpoint.profile,
        );
        let response = builder
            .json(&body)
            .timeout(Duration::from_secs(120))
            .send()
            .await
            .map_err(|error| {
                i18n::t_args(
                    "Image request failed: {error}",
                    &[("error", error.to_string())],
                )
            })?;
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(i18n::t_args(
                "Image provider returned {status}: {body}",
                &[
                    ("status", status.as_u16().to_string()),
                    ("body", truncate_chars(&text, 1000)),
                ],
            ));
        }
        let value: Value = serde_json::from_str(&text).map_err(|error| {
            i18n::t_args(
                "Image provider returned invalid JSON: {error}",
                &[("error", error.to_string())],
            )
        })?;
        let mut images = Vec::new();
        for item in value["data"].as_array().into_iter().flatten() {
            let Some(encoded) = item["b64_json"].as_str() else {
                if item["url"].is_string() {
                    return Err(i18n::t(
                        "The image provider returned a remote URL; configure it to return base64 data instead",
                    ));
                }
                continue;
            };
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(encoded)
                .map_err(|error| {
                    i18n::t_args(
                        "Image data is not valid base64: {error}",
                        &[("error", error.to_string())],
                    )
                })?;
            images.push((bytes, String::new()));
        }
        if images.is_empty() {
            return Err(i18n::t("The image provider returned no images"));
        }
        Ok((
            images,
            Some(ImageUsage {
                images: request.count,
            }),
        ))
    }

    pub(super) async fn call_gemini(
        &self,
        endpoint: &ImageEndpoint,
        request: &ImageRequest,
    ) -> Result<(Vec<(Vec<u8>, String)>, Option<ImageUsage>), String> {
        let url = gemini_image_url(&endpoint.profile.base_url, &endpoint.model);
        let body = json!({
            "contents": [{ "parts": [{ "text": request.prompt }] }],
            "generationConfig": { "responseModalities": ["TEXT", "IMAGE"] }
        });
        let mut builder = self.client.post(url);
        if let Some(key) = endpoint.api_key.as_deref()
            && endpoint.profile.auth_mode() != AuthMode::None
        {
            builder = builder.header("x-goog-api-key", key);
        }
        let builder = Self::with_provider_headers(builder, &endpoint.profile);
        let response = builder
            .json(&body)
            .timeout(Duration::from_secs(120))
            .send()
            .await
            .map_err(|error| {
                i18n::t_args(
                    "Image request failed: {error}",
                    &[("error", error.to_string())],
                )
            })?;
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(i18n::t_args(
                "Image provider returned {status}: {body}",
                &[
                    ("status", status.as_u16().to_string()),
                    ("body", truncate_chars(&text, 1000)),
                ],
            ));
        }
        let value: Value = serde_json::from_str(&text).map_err(|error| {
            i18n::t_args(
                "Image provider returned invalid JSON: {error}",
                &[("error", error.to_string())],
            )
        })?;
        let mut images = Vec::new();
        for candidate in value["candidates"].as_array().into_iter().flatten() {
            for part in candidate["content"]["parts"]
                .as_array()
                .into_iter()
                .flatten()
            {
                let Some(encoded) = part["inlineData"]["data"].as_str() else {
                    continue;
                };
                let mime = part["inlineData"]["mimeType"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string();
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(encoded)
                    .map_err(|error| {
                        i18n::t_args(
                            "Image data is not valid base64: {error}",
                            &[("error", error.to_string())],
                        )
                    })?;
                images.push((bytes, mime));
            }
        }
        if images.is_empty() {
            return Err(i18n::t("The image provider returned no images"));
        }
        Ok((images, None))
    }
}

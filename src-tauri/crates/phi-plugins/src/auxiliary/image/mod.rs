mod config;
mod ports;
mod wire;

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use base64::Engine;
use tokio_util::sync::CancellationToken;

use crate::auxiliary::assets::FsAssetStore;
use crate::gateway::provider_store::ProviderStore;
use phi_domain::contracts::auxiliary::{
    ImageAsset, ImageConfigInput, ImageRequest, ImageResponse, ImageStatus,
};
use phi_domain::contracts::redaction::redact_secrets;
use phi_domain::contracts::util::truncate_chars;
use phi_domain::events::DomainEvent;
use phi_i18n as i18n;
use phi_kernel::event_bus::EventBus;
use phi_kernel::json_store::JsonStore;
use phi_kernel::ports::{ClockPort, LogPort};

use config::ImageConfig;
use wire::{ImageApi, image_api};

pub struct ImagePlugin {
    config: JsonStore<ImageConfig>,
    providers: Arc<ProviderStore>,
    assets: FsAssetStore,
    client: reqwest::Client,
    bus: Arc<EventBus>,
    clock: Arc<dyn ClockPort>,
    log: Arc<dyn LogPort>,
    turn_counts: Mutex<HashMap<String, u32>>,
}

impl ImagePlugin {
    pub fn new(
        config_path: std::path::PathBuf,
        providers: Arc<ProviderStore>,
        assets_root: std::path::PathBuf,
        bus: Arc<EventBus>,
        clock: Arc<dyn ClockPort>,
        log: Arc<dyn LogPort>,
    ) -> Self {
        Self {
            config: JsonStore::load(config_path),
            providers,
            assets: FsAssetStore::new(assets_root),
            client: reqwest::Client::new(),
            bus,
            clock,
            log,
            turn_counts: Mutex::new(HashMap::new()),
        }
    }

    fn prompt_preview(prompt: &str) -> String {
        let redacted = redact_secrets(prompt).text;
        truncate_chars(&redacted, 200)
    }

    fn sniff_mime(bytes: &[u8]) -> Option<&'static str> {
        if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
            return Some("image/png");
        }
        if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            return Some("image/jpeg");
        }
        if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            return Some("image/webp");
        }
        if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
            return Some("image/gif");
        }
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(512)]);
        if head.trim_start().starts_with("<svg") || head.contains("<svg") {
            return Some("image/svg+xml");
        }
        None
    }
}

fn prune_session_turn_counts(
    counts: &mut HashMap<String, u32>,
    session_id: &str,
    current_turn_key: &str,
) {
    let session_prefix = format!("{session_id}:");
    counts.retain(|key, _| key == current_turn_key || !key.starts_with(&session_prefix));
}

impl ImagePlugin {
    pub fn status(&self) -> ImageStatus {
        self.status_of(&self.config.snapshot())
    }

    pub fn configure(&self, input: ImageConfigInput) -> Result<ImageStatus, String> {
        let next = self.apply_input(input)?;
        self.config.update(|current| {
            *current = next;
            Ok::<(), String>(())
        })??;
        Ok(self.status())
    }

    pub async fn generate(
        &self,
        request: ImageRequest,
        session_id: Option<String>,
        cancel: CancellationToken,
    ) -> Result<ImageResponse, String> {
        let config = self.config.snapshot();
        if let Some(reason) = self.reason(&config) {
            return Err(reason);
        }
        let endpoint = self.endpoint(&config)?;
        let prompt = request.prompt.trim().to_string();
        if prompt.is_empty() {
            return Err(i18n::t("Image prompt is empty"));
        }
        if prompt.chars().count() > 4000 {
            return Err(i18n::t("Image prompt is too long (max 4000 characters)"));
        }
        let count = request.count.clamp(1, 4);
        let request = ImageRequest {
            prompt: prompt.clone(),
            count,
            ..request
        };
        let result = tokio::select! {
            result = async {
                match image_api(&endpoint.profile) {
                    ImageApi::OpenAiImages => self.call_openai(&endpoint, &config, &request).await,
                    ImageApi::GeminiImages => self.call_gemini(&endpoint, &request).await,
                }
            } => result,
            _ = cancel.cancelled() => return Err("cancelled".to_string()),
        };
        let (images, usage) = result?;
        let now = self.clock.now_rfc3339();
        let mut assets = Vec::new();
        for (bytes, provider_mime) in images {
            if bytes.len() as u64 > config.max_bytes {
                return Err(i18n::t_args(
                    "Image is too large ({bytes} bytes; max {max})",
                    &[
                        ("bytes", bytes.len().to_string()),
                        ("max", config.max_bytes.to_string()),
                    ],
                ));
            }
            let sniffed = Self::sniff_mime(&bytes)
                .ok_or_else(|| i18n::t("The image provider returned an unsupported file format"))?;
            let mime = if provider_mime.trim().is_empty() {
                sniffed.to_string()
            } else if provider_mime == sniffed {
                provider_mime
            } else {
                return Err(i18n::t_args(
                    "Image MIME mismatch: provider said {provider}, bytes look like {sniffed}",
                    &[
                        ("provider", provider_mime),
                        ("sniffed", sniffed.to_string()),
                    ],
                ));
            };
            let asset = self.assets.put(
                &bytes,
                ImageAsset {
                    asset_id: String::new(),
                    mime,
                    width: None,
                    height: None,
                    model: endpoint.model.clone(),
                    prompt_preview: Self::prompt_preview(&prompt),
                    session_id: session_id.clone(),
                    created_at: now.clone(),
                },
            )?;
            let _ = self.bus.publish(
                session_id.as_deref().unwrap_or("node"),
                "plugin-image",
                &DomainEvent::ImageGenerated {
                    asset_id: asset.asset_id.clone(),
                    session_id: session_id.clone(),
                    model: asset.model.clone(),
                    mime: asset.mime.clone(),
                    width: asset.width,
                    height: asset.height,
                    prompt_preview: asset.prompt_preview.clone(),
                },
            );
            assets.push(asset);
        }
        self.log
            .info(&format!("generated {} image asset(s)", assets.len()));
        Ok(ImageResponse { assets, usage })
    }

    pub fn list(&self, session_id: Option<&str>) -> Vec<ImageAsset> {
        self.assets.list(session_id)
    }

    pub fn delete(&self, asset_id: &str) -> Result<bool, String> {
        let meta = self.assets.meta(asset_id).ok();
        let deleted = self.assets.delete(asset_id)?;
        if deleted {
            let _ = self.bus.publish(
                meta.as_ref()
                    .and_then(|asset| asset.session_id.as_deref())
                    .unwrap_or("node"),
                "plugin-image",
                &DomainEvent::ImageDeleted {
                    asset_id: asset_id.to_string(),
                },
            );
        }
        Ok(deleted)
    }

    pub fn bytes(&self, asset_id: &str) -> Result<Vec<u8>, String> {
        self.assets.read(asset_id)
    }

    pub fn asset(&self, asset_id: &str) -> Result<ImageAsset, String> {
        self.assets.meta(asset_id)
    }

    pub fn store_upload(
        &self,
        source: &Path,
        session_id: Option<&str>,
    ) -> Result<ImageAsset, String> {
        let bytes = fs::read(source).map_err(|error| {
            i18n::t_args(
                "Failed to read the selected image: {error}",
                &[("error", error.to_string())],
            )
        })?;
        let name = source
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("image");
        self.store_upload_bytes(bytes, name, session_id)
    }

    pub fn store_upload_bytes(
        &self,
        bytes: Vec<u8>,
        name: &str,
        session_id: Option<&str>,
    ) -> Result<ImageAsset, String> {
        let max_bytes = self.config.snapshot().max_bytes;
        if bytes.len() as u64 > max_bytes {
            return Err(i18n::t_args(
                "Image is too large ({bytes} bytes; max {max})",
                &[
                    ("bytes", bytes.len().to_string()),
                    ("max", max_bytes.to_string()),
                ],
            ));
        }
        let mime = Self::sniff_mime(&bytes)
            .filter(|mime| *mime != "image/svg+xml")
            .ok_or_else(|| i18n::t("Unsupported image format; use PNG, JPEG, WebP or GIF"))?;
        let asset = self.assets.put(
            &bytes,
            ImageAsset {
                asset_id: String::new(),
                mime: mime.to_string(),
                width: None,
                height: None,
                model: "upload".to_string(),
                prompt_preview: name.chars().take(120).collect(),
                session_id: session_id.map(str::to_string),
                created_at: self.clock.now_rfc3339(),
            },
        )?;
        self.log
            .info(&format!("stored uploaded image asset {}", asset.asset_id));
        Ok(asset)
    }

    pub fn data_url(&self, asset_id: &str) -> Result<String, String> {
        let asset = self.assets.meta(asset_id)?;
        let bytes = self.assets.read(asset_id)?;
        Ok(format!(
            "data:{};base64,{}",
            asset.mime,
            base64::engine::general_purpose::STANDARD.encode(bytes)
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::wire::{ImageApi, gemini_image_url, image_api, openai_image_url};
    use super::*;
    use crate::adapters::fs_journal::JsonlJournal;
    use crate::adapters::system::{StderrLog, SystemClock, UuidIds};
    use phi_domain::contracts::provider::{AuthMode, ProviderInput, ProviderProfile};
    use std::collections::HashMap;

    fn test_plugin(dir: &Path) -> (ImagePlugin, Arc<ProviderStore>) {
        let log: Arc<dyn LogPort> = Arc::new(StderrLog);
        let providers = Arc::new(ProviderStore::load(dir.join("providers.json"), log.clone()));
        let bus = Arc::new(EventBus::new(
            Arc::new(JsonlJournal::new(dir.join("events.jsonl"))),
            Arc::new(SystemClock::new()),
            Arc::new(UuidIds),
            log.clone(),
        ));
        let plugin = ImagePlugin::new(
            dir.join("image.json"),
            providers.clone(),
            dir.join("assets"),
            bus,
            Arc::new(SystemClock::new()),
            log,
        );
        (plugin, providers)
    }

    fn image_input(provider_id: Option<String>, model: &str) -> ImageConfigInput {
        ImageConfigInput {
            enabled: true,
            provider_id,
            model: model.to_string(),
            format: "png".to_string(),
            egress_granted: true,
            ..Default::default()
        }
    }

    #[test]
    fn uploaded_image_round_trips_as_a_data_url() {
        let dir = std::env::temp_dir().join(format!("phi-image-upload-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let source = dir.join("pixel.png");
        fs::write(&source, [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]).unwrap();
        let (plugin, _providers) = test_plugin(&dir);

        let asset = plugin.store_upload(&source, Some("sess")).unwrap();
        assert_eq!(asset.mime, "image/png");
        let url = plugin.data_url(&asset.asset_id).unwrap();
        assert!(url.starts_with("data:image/png;base64,"), "{url}");

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn uploaded_bytes_keep_the_picker_display_name() {
        let dir = std::env::temp_dir().join(format!("phi-image-bytes-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let (plugin, _providers) = test_plugin(&dir);

        let bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        let asset = plugin
            .store_upload_bytes(bytes, "IMG_0042.png", Some("sess"))
            .unwrap();
        assert_eq!(asset.mime, "image/png");
        assert_eq!(asset.prompt_preview, "IMG_0042.png");
        assert_eq!(asset.session_id.as_deref(), Some("sess"));

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn image_generation_binds_to_a_gateway_provider() {
        let dir = std::env::temp_dir().join(format!("phi-image-status-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let (plugin, providers) = test_plugin(&dir);

        let status = plugin.status();
        assert!(!status.ready);
        assert!(!status.configured);

        let provider = providers
            .upsert(ProviderInput {
                name: Some("Images".to_string()),
                protocol: Some("openai_chat".to_string()),
                base_url: Some("http://127.0.0.1:9/v1".to_string()),
                api_key: Some("literal:test-image-key".to_string()),
                model: Some("gpt-image-test".to_string()),
                ..Default::default()
            })
            .unwrap();

        let status = plugin
            .configure(image_input(None, "gpt-image-test"))
            .unwrap();
        assert!(status.ready, "{:?}", status.reason);
        assert_eq!(status.provider_id, None);
        assert_eq!(status.provider_name, "Images");

        let status = plugin
            .configure(image_input(Some(provider.id.clone()), "gpt-image-test"))
            .unwrap();
        assert_eq!(status.provider_id.as_deref(), Some(provider.id.as_str()));

        providers.remove(&provider.id).unwrap();
        let status = plugin.status();
        assert!(!status.ready);
        assert!(
            status.reason.is_some(),
            "a removed provider must be reported: {status:?}"
        );

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn unknown_provider_ids_are_rejected_at_configure_time() {
        let dir = std::env::temp_dir().join(format!("phi-image-unknown-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let (plugin, _providers) = test_plugin(&dir);

        let error = plugin
            .configure(image_input(Some("missing".to_string()), "gpt-image-test"))
            .unwrap_err();
        assert!(error.contains("Unknown provider"), "{error}");

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn image_urls_follow_the_provider_base() {
        assert_eq!(
            openai_image_url("https://api.openai.com/v1"),
            "https://api.openai.com/v1/images/generations"
        );
        assert_eq!(
            openai_image_url("https://gateway.example/v1/images/generations/"),
            "https://gateway.example/v1/images/generations"
        );
        assert_eq!(
            gemini_image_url(
                "https://generativelanguage.googleapis.com/v1beta",
                "nano-banana-2.1"
            ),
            "https://generativelanguage.googleapis.com/v1beta/models/nano-banana-2.1:generateContent"
        );
        assert_eq!(
            gemini_image_url(
                "https://generativelanguage.googleapis.com/v1beta/openai/",
                "nano"
            ),
            "https://generativelanguage.googleapis.com/v1beta/models/nano:generateContent"
        );
    }

    #[test]
    fn image_api_is_chosen_from_the_provider_host() {
        let mut profile = ProviderProfile {
            id: "p".into(),
            name: "p".into(),
            protocol: phi_domain::contracts::provider::Protocol::OpenAiChat,
            base_url: "https://api.openai.com/v1".into(),
            api_key: None,
            model: "m".into(),
            models: Vec::new(),
            model_map: HashMap::new(),
            auth: Some(AuthMode::Bearer),
            headers: HashMap::new(),
            max_output_tokens: None,
            temperature: None,
            enabled: true,
            sort_index: 0,
            icon: None,
            icon_color: None,
            website_url: None,
            notes: None,
            created_at: String::new(),
            updated_at: String::new(),
        };
        assert_eq!(image_api(&profile), ImageApi::OpenAiImages);
        profile.base_url = "https://generativelanguage.googleapis.com/v1beta/openai".into();
        assert_eq!(image_api(&profile), ImageApi::GeminiImages);
    }

    #[test]
    fn pruning_keeps_only_the_current_turn_of_the_session() {
        let mut counts = HashMap::from([
            ("session-a:turn-1".to_string(), 2u32),
            ("session-a:turn-2".to_string(), 1u32),
            ("session-b:turn-1".to_string(), 3u32),
        ]);

        prune_session_turn_counts(&mut counts, "session-a", "session-a:turn-2");

        assert_eq!(counts.len(), 2);
        assert_eq!(counts.get("session-a:turn-2"), Some(&1));
        assert_eq!(counts.get("session-b:turn-1"), Some(&3));
        assert!(!counts.contains_key("session-a:turn-1"));
    }

    #[test]
    fn pruning_does_not_match_sessions_with_a_shared_prefix() {
        let mut counts = HashMap::from([
            ("session:turn-1".to_string(), 1u32),
            ("session-extra:turn-1".to_string(), 2u32),
        ]);

        prune_session_turn_counts(&mut counts, "session", "session:turn-1");

        assert_eq!(counts.len(), 2);
        assert_eq!(counts.get("session-extra:turn-1"), Some(&2));
    }
}

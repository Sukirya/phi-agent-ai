use serde::{Deserialize, Serialize};

use phi_contracts::auxiliary::{ImageConfigInput, ImageStatus};
use phi_i18n as i18n;

use super::ImagePlugin;

const MAX_BYTES_LIMIT: u64 = 50 * 1024 * 1024;
const DEFAULT_MAX_BYTES: u64 = 20 * 1024 * 1024;
const DEFAULT_MAX_PER_TURN: u32 = 4;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct ImageConfig {
    pub(super) enabled: bool,
    pub(super) provider_id: Option<String>,
    pub(super) model: String,
    pub(super) size: Option<String>,
    pub(super) quality: Option<String>,
    pub(super) format: String,
    pub(super) max_per_turn: u32,
    pub(super) max_bytes: u64,
    pub(super) egress_granted: bool,
}

impl Default for ImageConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            provider_id: None,
            model: String::new(),
            size: None,
            quality: None,
            format: "png".to_string(),
            max_per_turn: DEFAULT_MAX_PER_TURN,
            max_bytes: DEFAULT_MAX_BYTES,
            egress_granted: false,
        }
    }
}

impl ImagePlugin {
    pub(super) fn reason(&self, config: &ImageConfig) -> Option<String> {
        if !config.enabled {
            return Some(i18n::t("Image generation is disabled"));
        }
        if let Err(error) = self.endpoint(config) {
            return Some(error);
        }
        if !config.egress_granted {
            return Some(i18n::t("Image prompt egress is not granted"));
        }
        None
    }

    pub(super) fn status_of(&self, config: &ImageConfig) -> ImageStatus {
        let reason = self.reason(config);
        let provider_name = self
            .endpoint(config)
            .map(|endpoint| endpoint.profile.name)
            .unwrap_or_default();
        ImageStatus {
            configured: !config.model.trim().is_empty(),
            enabled: config.enabled,
            ready: reason.is_none(),
            provider_id: config.provider_id.clone(),
            provider_name,
            model: config.model.clone(),
            size: config.size.clone(),
            quality: config.quality.clone(),
            format: config.format.clone(),
            max_per_turn: config.max_per_turn,
            max_bytes: config.max_bytes,
            egress_granted: config.egress_granted,
            reason,
        }
    }

    pub(super) fn apply_input(&self, input: ImageConfigInput) -> Result<ImageConfig, String> {
        let provider_id = input
            .provider_id
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        if let Some(id) = provider_id.as_deref() {
            if self.providers.view(id).is_none() {
                return Err(i18n::t_args(
                    "Unknown provider: {id}",
                    &[("id", id.to_string())],
                ));
            }
        }
        let format = if input.format.trim().is_empty() {
            "png".to_string()
        } else {
            input.format.trim().to_ascii_lowercase()
        };
        if !matches!(format.as_str(), "png" | "jpeg" | "webp" | "gif" | "svg") {
            return Err(i18n::t_args(
                "Unsupported image format {format}; expected png, jpeg, webp, gif or svg",
                &[("format", format)],
            ));
        }
        Ok(ImageConfig {
            enabled: input.enabled,
            provider_id,
            model: input.model.trim().to_string(),
            size: input
                .size
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty()),
            quality: input
                .quality
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty()),
            format,
            max_per_turn: if input.max_per_turn == 0 {
                DEFAULT_MAX_PER_TURN
            } else {
                input.max_per_turn.clamp(1, 8)
            },
            max_bytes: if input.max_bytes == 0 {
                DEFAULT_MAX_BYTES
            } else {
                input.max_bytes.clamp(1024 * 1024, MAX_BYTES_LIMIT)
            },
            egress_granted: input.egress_granted,
        })
    }
}

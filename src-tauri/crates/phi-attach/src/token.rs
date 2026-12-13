use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};

use phi_i18n as i18n;

use crate::identity::{KEY_LEN, decode_fixed, random_bytes};

pub const LINK_PREFIX: &str = "phi1.";
const LINK_VERSION: u32 = 1;
const SECRET_LEN: usize = 32;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingLink {
    pub version: u32,
    pub pairing_id: String,
    pub secret: String,
    pub urls: Vec<String>,
    pub server_public_key: String,
    pub tls_fingerprint: String,
    pub node_id: String,
    pub fingerprint: String,
}

impl PairingLink {
    pub fn encode(&self) -> String {
        let payload = serde_json::to_vec(self).expect("pairing links are serializable");
        format!("{LINK_PREFIX}{}", URL_SAFE_NO_PAD.encode(payload))
    }

    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        let payload = trimmed
            .strip_prefix(LINK_PREFIX)
            .ok_or_else(|| i18n::t("This is not a connection link (expected the phi1. prefix)"))?;
        let bytes = URL_SAFE_NO_PAD.decode(payload).map_err(|error| {
            i18n::t_args(
                "The connection link is damaged: {error}",
                &[("error", error.to_string())],
            )
        })?;
        let link: Self = serde_json::from_slice(&bytes).map_err(|error| {
            i18n::t_args(
                "The connection link is damaged: {error}",
                &[("error", error.to_string())],
            )
        })?;
        if link.version != LINK_VERSION {
            return Err(i18n::t_args(
                "This connection link uses version {version}; this build supports version {supported}",
                &[
                    ("version", link.version.to_string()),
                    ("supported", LINK_VERSION.to_string()),
                ],
            ));
        }
        if link.urls.is_empty() {
            return Err(i18n::t("The connection link has no addresses"));
        }
        if link.secret.is_empty() || link.pairing_id.is_empty() {
            return Err(i18n::t("The connection link has no pairing secret"));
        }
        decode_fixed::<KEY_LEN>(&link.server_public_key)?;
        if link.fingerprint.is_empty() {
            return Err(i18n::t("The connection link has no fingerprint"));
        }
        Ok(link)
    }
}

pub fn new_pairing_secret() -> Result<String, String> {
    let bytes = random_bytes::<SECRET_LEN>()?;
    Ok(crate::identity::encode(&bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PairingLink {
        PairingLink {
            version: LINK_VERSION,
            pairing_id: "pair_123".to_string(),
            secret: "c2VjcmV0".to_string(),
            urls: vec!["wss://127.0.0.1:7777/v1/attach".to_string()],
            server_public_key: crate::identity::encode(&[7u8; 32]),
            tls_fingerprint: "aa".repeat(32),
            node_id: "node_1".to_string(),
            fingerprint: "ABCD-EF12".to_string(),
        }
    }

    #[test]
    fn links_round_trip() {
        let link = sample();
        let encoded = link.encode();
        assert!(encoded.starts_with(LINK_PREFIX));
        let parsed = PairingLink::parse(&encoded).unwrap();
        assert_eq!(parsed.pairing_id, link.pairing_id);
        assert_eq!(parsed.urls, link.urls);
        assert_eq!(parsed.server_public_key, link.server_public_key);
    }

    #[test]
    fn foreign_text_is_rejected() {
        assert!(PairingLink::parse("wss://example/v1/attach").is_err());
        assert!(PairingLink::parse("phi1.not-base64!").is_err());
    }

    #[test]
    fn newer_link_versions_are_rejected() {
        let mut link = sample();
        link.version = LINK_VERSION + 1;
        let encoded = link.encode();
        let error = PairingLink::parse(&encoded).unwrap_err();
        assert!(error.contains("version"), "{error}");
    }
}

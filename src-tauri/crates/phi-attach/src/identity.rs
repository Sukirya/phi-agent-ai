use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use phi_i18n as i18n;
use phi_kernel::fs_atomic::write_atomic;

pub const KEY_LEN: usize = 32;
pub const SIGNATURE_LEN: usize = 64;

const KEY_FILE_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeyFile {
    version: u32,
    public_key: String,
    secret_key: String,
}

pub struct Identity {
    signing: SigningKey,
}

impl Identity {
    pub fn load_or_create(path: &Path) -> Result<Self, String> {
        if path.exists() {
            let raw = std::fs::read(path).map_err(|error| {
                i18n::t_args(
                    "Failed to read the key file {path}: {error}",
                    &[
                        ("path", path.display().to_string()),
                        ("error", error.to_string()),
                    ],
                )
            })?;
            let file: KeyFile = serde_json::from_slice(&raw).map_err(|error| {
                i18n::t_args(
                    "The key file {path} is not valid JSON: {error}",
                    &[
                        ("path", path.display().to_string()),
                        ("error", error.to_string()),
                    ],
                )
            })?;
            if file.version != KEY_FILE_VERSION {
                return Err(i18n::t_args(
                    "Unsupported key file version {version} in {path}",
                    &[
                        ("version", file.version.to_string()),
                        ("path", path.display().to_string()),
                    ],
                ));
            }
            let secret = decode_fixed::<KEY_LEN>(&file.secret_key)?;
            let signing = SigningKey::from_bytes(&secret);
            if encode(signing.verifying_key().as_bytes()) != file.public_key {
                return Err(i18n::t_args(
                    "The key file {path} has a public key that does not match its secret",
                    &[("path", path.display().to_string())],
                ));
            }
            return Ok(Self { signing });
        }

        let secret = random_bytes::<KEY_LEN>()?;
        let signing = SigningKey::from_bytes(&secret);
        let file = KeyFile {
            version: KEY_FILE_VERSION,
            public_key: encode(signing.verifying_key().as_bytes()),
            secret_key: encode(&secret),
        };
        let bytes = serde_json::to_vec_pretty(&file).map_err(|error| error.to_string())?;
        write_private(path, &bytes)?;
        Ok(Self { signing })
    }

    pub fn public_key(&self) -> [u8; KEY_LEN] {
        self.signing.verifying_key().to_bytes()
    }

    pub fn public_key_b64(&self) -> String {
        encode(&self.public_key())
    }

    pub fn fingerprint(&self) -> String {
        short_fingerprint(self.signing.verifying_key().as_bytes())
    }

    pub fn sign(&self, message: &[u8]) -> String {
        encode(&self.signing.sign(message).to_bytes())
    }
}

pub fn verify(public_key_b64: &str, message: &[u8], signature_b64: &str) -> Result<(), String> {
    let key = decode_fixed::<KEY_LEN>(public_key_b64)?;
    let verifying =
        VerifyingKey::from_bytes(&key).map_err(|_| i18n::t("The public key is not valid"))?;
    let signature = decode_fixed::<SIGNATURE_LEN>(signature_b64)?;
    let signature = Signature::from_bytes(&signature);
    verifying
        .verify_strict(message, &signature)
        .map_err(|_| i18n::t("The signature is not valid"))
}

pub fn encode(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn decode_fixed<const N: usize>(value: &str) -> Result<[u8; N], String> {
    let bytes = URL_SAFE_NO_PAD.decode(value.trim()).map_err(|error| {
        i18n::t_args(
            "The value is not valid base64url: {error}",
            &[("error", error.to_string())],
        )
    })?;
    let actual = bytes.len();
    bytes.try_into().map_err(|_| {
        i18n::t_args(
            "Expected {expected} bytes, got {actual}",
            &[("expected", N.to_string()), ("actual", actual.to_string())],
        )
    })
}

pub fn random_bytes<const N: usize>() -> Result<[u8; N], String> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|error| {
        i18n::t_args(
            "Failed to read random bytes: {error}",
            &[("error", error.to_string())],
        )
    })?;
    Ok(bytes)
}

pub fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut difference = 0u8;
    for (a, b) in left.iter().zip(right.iter()) {
        difference |= a ^ b;
    }
    difference == 0
}

pub fn short_fingerprint(key: &[u8]) -> String {
    let digest = Sha256::digest(key);
    let hex = hex::encode_upper(&digest[..4]);
    format!("{}-{}", &hex[..4], &hex[4..])
}

pub fn secret_hash(secret: &str) -> String {
    hex::encode(Sha256::digest(secret.as_bytes()))
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    write_atomic(path, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).map_err(
            |error| {
                i18n::t_args(
                    "Failed to restrict the key file {path}: {error}",
                    &[
                        ("path", path.display().to_string()),
                        ("error", error.to_string()),
                    ],
                )
            },
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir()
            .join(format!(
                "phi-attach-identity-{name}-{}",
                uuid::Uuid::new_v4()
            ))
            .join("key.json")
    }

    #[test]
    fn identity_round_trips_and_signs() {
        let path = temp_path("roundtrip");
        let identity = Identity::load_or_create(&path).unwrap();
        let public = identity.public_key_b64();
        let signature = identity.sign(b"hello");

        let reloaded = Identity::load_or_create(&path).unwrap();
        assert_eq!(reloaded.public_key_b64(), public);
        verify(&public, b"hello", &signature).unwrap();
        assert!(verify(&public, b"other", &signature).is_err());
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn fingerprint_is_stable_and_short() {
        let fingerprint = short_fingerprint(b"key material");
        assert_eq!(fingerprint.len(), 9);
        assert_eq!(fingerprint.chars().nth(4), Some('-'));
        assert_eq!(fingerprint, short_fingerprint(b"key material"));
    }

    #[test]
    fn constant_time_eq_matches_plain_equality() {
        assert!(constant_time_eq(b"secret", b"secret"));
        assert!(!constant_time_eq(b"secret", b"secreT"));
        assert!(!constant_time_eq(b"secret", b"secret2"));
    }
}

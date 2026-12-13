use std::path::{Path, PathBuf};
use std::sync::Arc;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, ServerConfig, SignatureScheme};
use sha2::{Digest, Sha256};

use phi_i18n as i18n;
use phi_kernel::fs_atomic::write_atomic;

use crate::identity::constant_time_eq;

pub struct ServerTls {
    pub config: Arc<ServerConfig>,
    pub cert_der: CertificateDer<'static>,
    pub fingerprint: String,
}

pub fn load_or_create_server_tls(dir: &Path) -> Result<ServerTls, String> {
    let cert_path = dir.join("cert.der");
    let key_path = dir.join("key.der");

    let (cert_der, key_der) = match (cert_path.exists(), key_path.exists()) {
        (true, true) => {
            let cert = std::fs::read(&cert_path).map_err(|error| {
                i18n::t_args(
                    "Failed to read the TLS certificate: {error}",
                    &[("error", error.to_string())],
                )
            })?;
            let key = std::fs::read(&key_path).map_err(|error| {
                i18n::t_args(
                    "Failed to read the TLS key: {error}",
                    &[("error", error.to_string())],
                )
            })?;
            (CertificateDer::from(cert), key)
        }
        (false, false) => generate(dir)?,
        _ => {
            return Err(i18n::t(
                "The TLS certificate and key are out of sync; delete the attach TLS directory to regenerate both",
            ));
        }
    };

    let fingerprint = fingerprint(&cert_der);
    let config = server_config(cert_der.clone(), key_der)?;
    Ok(ServerTls {
        config: Arc::new(config),
        cert_der,
        fingerprint,
    })
}

fn generate(dir: &Path) -> Result<(CertificateDer<'static>, Vec<u8>), String> {
    let rcgen::CertifiedKey { cert, signing_key } =
        rcgen::generate_simple_self_signed(vec!["phi-agent".to_string()]).map_err(|error| {
            i18n::t_args(
                "Failed to generate the TLS certificate: {error}",
                &[("error", error.to_string())],
            )
        })?;
    let cert_der = cert.der().clone();
    let key_der = signing_key.serialize_der();
    write_atomic(&dir.join("cert.der"), cert_der.as_ref())?;
    write_atomic(&dir.join("key.der"), &key_der)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ =
            std::fs::set_permissions(dir.join("key.der"), std::fs::Permissions::from_mode(0o600));
    }
    Ok((cert_der, key_der))
}

fn server_config(cert: CertificateDer<'static>, key: Vec<u8>) -> Result<ServerConfig, String> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key));
    ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| error.to_string())?
        .with_no_client_auth()
        .with_single_cert(vec![cert], key)
        .map_err(|error| {
            i18n::t_args(
                "The TLS certificate or key is not valid: {error}",
                &[("error", error.to_string())],
            )
        })
}

pub fn client_config(tls_fingerprint: &str) -> Result<Arc<ClientConfig>, String> {
    let expected = decode_fingerprint(tls_fingerprint)?;
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let verifier = Arc::new(PinnedCertVerifier {
        expected,
        provider: provider.clone(),
    });
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| error.to_string())?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    Ok(Arc::new(config))
}

pub fn fingerprint(cert: &CertificateDer<'_>) -> String {
    hex::encode(Sha256::digest(cert.as_ref()))
}

pub fn decode_fingerprint(value: &str) -> Result<[u8; 32], String> {
    let bytes = hex::decode(value.trim()).map_err(|error| {
        i18n::t_args(
            "The TLS fingerprint is not valid hex: {error}",
            &[("error", error.to_string())],
        )
    })?;
    bytes
        .try_into()
        .map_err(|_| i18n::t("The TLS fingerprint must be a SHA-256 digest (32 bytes)"))
}

#[derive(Debug)]
struct PinnedCertVerifier {
    expected: [u8; 32],
    provider: Arc<rustls::crypto::CryptoProvider>,
}

impl ServerCertVerifier for PinnedCertVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let actual = Sha256::digest(end_entity.as_ref());
        if constant_time_eq(actual.as_slice(), &self.expected) {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::InvalidCertificate(
                rustls::CertificateError::UnknownIssuer,
            ))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

pub fn tls_dir(attach_dir: &Path) -> PathBuf {
    attach_dir.join("tls")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_certificates_are_stable_on_disk() {
        let dir = std::env::temp_dir().join(format!("phi-attach-tls-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = load_or_create_server_tls(&dir).unwrap();
        let second = load_or_create_server_tls(&dir).unwrap();
        assert_eq!(first.fingerprint, second.fingerprint);
        assert_eq!(decode_fingerprint(&first.fingerprint).unwrap().len(), 32);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

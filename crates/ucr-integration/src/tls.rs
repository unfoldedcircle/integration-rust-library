//! The certificate of a driver that serves secure WebSocket.

use std::fmt;
use std::path::Path;
use std::sync::Arc;

use rustls::ServerConfig;
use rustls::crypto::CryptoProvider;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use tokio_rustls::TlsAcceptor;

use crate::Error;

/// The certificate and private key a driver serves secure WebSocket (`wss`) with. Give it to
/// [`IntegrationBuilder::listen_tls`](crate::IntegrationBuilder::listen_tls).
///
/// The library uses [`rustls`] and brings no cryptography of its own: the driver installs the
/// `CryptoProvider` it wants once, before it creates the configuration. A driver that connects
/// to its device with `rustls` has done so already.
///
/// ```no_run
/// use ucr_integration::{DriverMetadata, Integration, TlsConfig};
///
/// # async fn example(metadata: DriverMetadata) -> Result<(), ucr_integration::Error> {
/// rustls::crypto::aws_lc_rs::default_provider().install_default().ok();
///
/// let tls = TlsConfig::from_pem_files("certificate.pem", "key.pem")?;
/// let integration = Integration::builder(metadata)
///     .listen_tls(([0, 0, 0, 0], 9443), tls)
///     .bind()
///     .await?;
/// # Ok(())
/// # }
/// ```
///
/// A driver that needs more, for example to replace the certificate while it runs, builds a
/// [`rustls::ServerConfig`] itself; a `TlsConfig` is made from one with `into()`.
#[derive(Clone)]
pub struct TlsConfig {
    pub(crate) acceptor: TlsAcceptor,
}

impl TlsConfig {
    /// Creates the configuration from PEM text: the certificate of the driver, followed by the
    /// certificates of the authorities that issued it if there are any, and its private key in
    /// PKCS#8, PKCS#1 or SEC1 format.
    ///
    /// # Errors
    ///
    /// [`Error::Tls`] if no certificate or key is found, if they do not belong together, or if
    /// no `CryptoProvider` is installed.
    pub fn from_pem(certificates: impl AsRef<[u8]>, key: impl AsRef<[u8]>) -> Result<Self, Error> {
        let tls =
            |problem: &str, error: &dyn fmt::Display| Error::Tls(format!("{problem}: {error}"));
        let certificates = CertificateDer::pem_slice_iter(certificates.as_ref())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| tls("cannot read the certificate", &error))?;
        if certificates.is_empty() {
            return Err(Error::Tls("no certificate found".into()));
        }
        let key = PrivateKeyDer::from_pem_slice(key.as_ref())
            .map_err(|error| tls("cannot read the private key", &error))?;
        let Some(provider) = CryptoProvider::get_default() else {
            return Err(Error::Tls("no rustls CryptoProvider is installed".into()));
        };
        let config = ServerConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()
            .map_err(|error| tls("the CryptoProvider cannot be used", &error))?
            .with_no_client_auth()
            .with_single_cert(certificates, key)
            .map_err(|error| tls("the certificate and the private key cannot be used", &error))?;
        Ok(config.into())
    }

    /// Creates the configuration from two PEM files, see [`from_pem`](Self::from_pem). The
    /// files are read once, now.
    ///
    /// # Errors
    ///
    /// [`Error::Tls`] if a file cannot be read, and as [`from_pem`](Self::from_pem).
    pub fn from_pem_files(
        certificates: impl AsRef<Path>,
        key: impl AsRef<Path>,
    ) -> Result<Self, Error> {
        let read = |path: &Path| {
            std::fs::read(path)
                .map_err(|error| Error::Tls(format!("cannot read {}: {error}", path.display())))
        };
        Self::from_pem(read(certificates.as_ref())?, read(key.as_ref())?)
    }
}

impl From<ServerConfig> for TlsConfig {
    fn from(config: ServerConfig) -> Self {
        Arc::new(config).into()
    }
}

impl From<Arc<ServerConfig>> for TlsConfig {
    fn from(config: Arc<ServerConfig>) -> Self {
        Self {
            acceptor: TlsAcceptor::from(config),
        }
    }
}

impl fmt::Debug for TlsConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Not the configuration: it holds the private key.
        f.debug_struct("TlsConfig").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problem(result: Result<TlsConfig, Error>) -> String {
        match result {
            Err(Error::Tls(problem)) => problem,
            other => panic!("expected a TLS error, got {other:?}"),
        }
    }

    #[test]
    fn input_without_a_certificate_or_key_is_refused() {
        let key = rcgen::KeyPair::generate().unwrap();
        let certificate = rcgen::CertificateParams::new(vec!["localhost".to_owned()])
            .unwrap()
            .self_signed(&key)
            .unwrap();

        assert_eq!(
            problem(TlsConfig::from_pem(
                "not a certificate",
                key.serialize_pem()
            )),
            "no certificate found"
        );
        let no_key = problem(TlsConfig::from_pem(certificate.pem(), "not a key"));
        assert!(
            no_key.starts_with("cannot read the private key"),
            "{no_key}"
        );
    }

    #[test]
    fn a_missing_file_is_named() {
        let missing = problem(TlsConfig::from_pem_files(
            "/nonexistent/cert.pem",
            "key.pem",
        ));
        assert!(
            missing.starts_with("cannot read /nonexistent/cert.pem"),
            "{missing}"
        );
    }

    #[test]
    fn the_debug_output_has_no_key_material() {
        let key = rcgen::KeyPair::generate().unwrap();
        let certificate = rcgen::CertificateParams::new(vec!["localhost".to_owned()])
            .unwrap()
            .self_signed(&key)
            .unwrap();
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![certificate.der().clone()],
                PrivateKeyDer::try_from(key.serialize_der()).unwrap(),
            )
            .unwrap();
        assert_eq!(format!("{:?}", TlsConfig::from(config)), "TlsConfig { .. }");
    }
}

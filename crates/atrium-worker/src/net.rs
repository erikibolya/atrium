//! Shared bounded TCP/TLS transport helper for the worker HTTP clients.
//!
//! Loopback `http://` connections remain plain TCP. `https://` connections are upgraded with
//! rustls using the compiled-in Mozilla root store (`webpki-root-certs`) and hostname/IP
//! verification; no redirects, proxies, client certificates or plaintext fallback are attempted.
//! Connect errors are fixed, secret-free values so callers can map them to their typed errors.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, RootCertStore};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

/// Async stream supertrait used by the worker HTTP clients (plain TCP or TLS).
pub(crate) trait AsyncStream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> AsyncStream for T {}

/// Boxed async stream used by the worker HTTP clients (plain TCP or TLS).
pub(crate) type BoxedIo = Box<dyn AsyncStream>;

/// Fixed connect failure categories (never contain credentials or response data).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConnectError {
    /// TCP connect or TLS handshake exceeded the connect timeout.
    Timeout,
    /// TCP connection could not be established.
    Connect,
    /// TLS configuration or handshake failed.
    Tls,
    /// Host name could not be converted to a TLS server name.
    InvalidHost,
}

/// Reusable rustls connector with the compiled-in public root store.
#[derive(Clone)]
pub(crate) struct TlsClient {
    connector: TlsConnector,
}

impl std::fmt::Debug for TlsClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("TlsClient")
            .field("root_store", &"webpki-root-certs")
            .field("alpn", &"http/1.1")
            .finish()
    }
}

impl TlsClient {
    /// Builds a rustls client connector with the compiled-in Mozilla roots and HTTP/1.1 ALPN.
    ///
    /// # Errors
    ///
    /// Returns [`ConnectError::Tls`] if the rustls client configuration cannot be constructed.
    #[allow(deprecated)]
    pub(crate) fn new() -> Result<Self, ConnectError> {
        let mut roots = RootCertStore::empty();
        let (_added, _ignored) = roots.add_parsable_certificates(
            webpki_root_certs::TLS_SERVER_ROOT_CERTS.iter().cloned(),
        );
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let mut config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|_| ConnectError::Tls)?
            .with_root_certificates(roots)
            .with_no_client_auth();
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        Ok(Self {
            connector: TlsConnector::from(Arc::new(config)),
        })
    }

    /// Returns the number of compiled-in root certificates trusted by the connector.
    #[cfg(test)]
    pub(crate) const fn root_count() -> usize {
        webpki_root_certs::TLS_SERVER_ROOT_CERTS.len()
    }
}

static SHARED_TLS_CLIENT: OnceLock<Result<TlsClient, ConnectError>> = OnceLock::new();

fn shared_tls_client() -> Result<TlsClient, ConnectError> {
    SHARED_TLS_CLIENT
        .get_or_init(TlsClient::new)
        .as_ref()
        .cloned()
        .map_err(|_| ConnectError::Tls)
}

/// Connects to `host:port` using plain TCP or TLS depending on `use_tls`, bounded by `timeout`.
///
/// The timeout covers both the TCP connect and the TLS handshake.
///
/// # Errors
///
/// Returns a fixed [`ConnectError`] for timeout, connection, TLS or host-name failures.
pub(crate) async fn connect(
    host: &str,
    port: u16,
    use_tls: bool,
    timeout: Duration,
) -> Result<BoxedIo, ConnectError> {
    if timeout.is_zero() {
        return Err(ConnectError::Timeout);
    }
    let host_owned = host.to_owned();
    let connect = async move {
        let stream = TcpStream::connect((host_owned.as_str(), port))
            .await
            .map_err(|_| ConnectError::Connect)?;
        let _ = stream.set_nodelay(true);
        if !use_tls {
            return Ok(Box::new(stream) as BoxedIo);
        }
        let tls = shared_tls_client()?;
        let server_name = ServerName::try_from(host_owned)
            .map_err(|_| ConnectError::InvalidHost)?;
        let stream = tls
            .connector
            .connect(server_name, stream)
            .await
            .map_err(|_| ConnectError::Tls)?;
        Ok(Box::new(stream) as BoxedIo)
    };
    match tokio::time::timeout(timeout, connect).await {
        Ok(result) => result,
        Err(_) => Err(ConnectError::Timeout),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tls_client_constructs_with_compiled_in_roots_and_http11_alpn() {
        let client = TlsClient::new().expect("TLS client");
        assert!(TlsClient::root_count() > 50);
        let debug = format!("{client:?}");
        assert!(debug.contains("webpki-root-certs"));
        assert!(debug.contains("http/1.1"));
    }

    #[tokio::test]
    async fn https_connect_maps_timeout_or_connect_failure_without_panicking() {
        // Reserve and release a loopback port so nothing is listening on it.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let port = listener.local_addr().expect("addr").port();
        drop(listener);
        let Err(error) = connect("127.0.0.1", port, true, Duration::from_millis(250)).await else {
            panic!("expected connect failure");
        };
        assert!(matches!(
            error,
            ConnectError::Connect | ConnectError::Timeout | ConnectError::Tls
        ));
    }

    #[tokio::test]
    async fn plain_loopback_connect_still_works() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let accept = tokio::spawn(async move {
            let _ = listener.accept().await;
        });
        let stream = connect("127.0.0.1", port, false, Duration::from_secs(1))
            .await
            .expect("plain connect");
        drop(stream);
        let _ = accept.await;
    }
}

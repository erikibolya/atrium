//! Single-release v1 approval. The operator validates platform and channel out of band
//! and pins the same canonical bytes the publisher signs. No key authorizes a feed.

use super::install::{UpdateArtifactFetcher, UpdateFailure};
use super::policy::{MAX_ALLOWED_ARTIFACT_BYTES, UpdateConfigError};
use crate::exec::CancelToken;
use atrium_contracts::updates::{
    TrustedUpdateKey, TrustedUpdateKeys, UpdateManifest, UpdateSignatureVerifier,
    UpdateVerificationFailure,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use reqwest::{Client, StatusCode, Url, header};
use ring::signature::{ED25519, UnparsedPublicKey};
use sha2::{Digest, Sha256};
use std::time::Duration;

/// Exact `sha256:<lowercase hex>` of the canonical v1 manifest.
pub const MANIFEST_PIN_ENV: &str = "ATRIUM_WORKER_UPDATE_MANIFEST_SHA256";
/// Canonical HTTPS directory URL ending in `/`.
pub const RELEASE_BASE_ENV: &str = "ATRIUM_WORKER_UPDATE_RELEASE_BASE";
/// Separate operator consent for the exit handoff, scoped to the same digest.
pub const RESTART_APPROVAL_ENV: &str = "ATRIUM_WORKER_UPDATE_RESTART_APPROVAL";

#[derive(Clone)]
pub(super) struct Approval {
    pin: String,
    base: String,
    #[cfg(test)]
    pub(super) test_root: Option<reqwest::Certificate>,
}

fn decode<const N: usize>(encoded: &str) -> Option<[u8; N]> {
    let data = encoded.strip_prefix("ed25519:")?;
    if data.len() != N.div_ceil(3) * 4 {
        return None;
    }
    STANDARD.decode(data).ok()?.try_into().ok()
}

impl Approval {
    pub(super) fn load(
        keys: &TrustedUpdateKeys,
        lookup: impl Fn(&str) -> Option<String>,
    ) -> Result<Self, UpdateConfigError> {
        let invalid = UpdateConfigError::InvalidApproval;
        let pin = lookup(MANIFEST_PIN_ENV).ok_or_else(|| invalid.clone())?;
        let base = lookup(RELEASE_BASE_ENV).ok_or_else(|| invalid.clone())?;
        if !pin.strip_prefix("sha256:").is_some_and(|hex| {
            hex.len() == 64
                && hex
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        }) || lookup(RESTART_APPROVAL_ENV).as_ref() != Some(&pin)
            || !base.ends_with('/')
            || canonical_https(&base).is_none()
            || keys.is_empty()
            || keys
                .keys
                .iter()
                .any(|k| decode::<32>(&k.public_key).is_none())
        {
            return Err(invalid);
        }
        Ok(Self {
            pin,
            base,
            #[cfg(test)]
            test_root: None,
        })
    }

    fn artifact(&self, raw: &str) -> Option<Url> {
        let relative = raw.strip_prefix(&self.base)?;
        if relative.is_empty() || relative.ends_with('/') {
            return None;
        }
        canonical_https(raw)
    }

    pub(super) fn allows(&self, manifest: &UpdateManifest) -> bool {
        // Bound both the number of requests and total staged artifact bytes.
        if manifest.dependencies.len() > 64 {
            return false;
        }
        let mut remaining = MAX_ALLOWED_ARTIFACT_BYTES;
        let mut allowed = |url: &str, size| {
            if size > remaining || self.artifact(url).is_none() {
                return false;
            }
            remaining -= size;
            true
        };
        allowed(&manifest.worker.artifact_url, manifest.worker.size_bytes)
            && manifest
                .renderers
                .iter()
                .all(|r| allowed(&r.artifact_url, r.size_bytes))
            && manifest
                .dependencies
                .iter()
                .all(|d| allowed(&d.artifact_url, d.size_bytes))
    }
}

fn canonical_https(raw: &str) -> Option<Url> {
    let url = Url::parse(raw).ok()?;
    // Reject parser normalization, encoded separators, empty path segments,
    // dot segments, alternate authorities, userinfo and opaque URL suffixes.
    (url.scheme() == "https"
        && url.as_str() == raw
        && url.host().is_some()
        && !raw.contains(['@', '?', '#', '%', '\\'])
        && !url.path().contains("//")
        && url
            .path()
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~')))
    .then_some(url)
}

impl UpdateSignatureVerifier for Approval {
    fn verify(
        &self,
        key: &TrustedUpdateKey,
        message: &[u8],
        signature: &str,
    ) -> Result<(), UpdateVerificationFailure> {
        let invalid = UpdateVerificationFailure::InvalidSignature;
        let public = decode::<32>(&key.public_key).ok_or(invalid)?;
        let signature = decode::<64>(signature).ok_or(invalid)?;
        UnparsedPublicKey::new(&ED25519, public)
            .verify(message, &signature)
            .map_err(|_| invalid)?;
        if format!("sha256:{:x}", Sha256::digest(message)) != self.pin {
            return Err(UpdateVerificationFailure::HashMismatch);
        }
        Ok(())
    }
}

fn rejected() -> UpdateFailure {
    UpdateFailure::new(
        "verified",
        "artifact_fetch_failed",
        "Approved release artifact unavailable or invalid.",
        false,
    )
}

const DOWNLOAD_BUDGET: Duration = Duration::from_secs(120);

fn client() -> reqwest::ClientBuilder {
    Client::builder()
        .use_rustls_tls()
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .referer(false)
        .no_gzip()
        .no_brotli()
        .no_deflate()
        .no_zstd()
        .connect_timeout(Duration::from_secs(10))
        .timeout(DOWNLOAD_BUDGET)
}

async fn download(client: Client, url: Url, size: u64) -> Result<Vec<u8>, UpdateFailure> {
    // One deadline covers all attempts, backoff and the complete body.
    tokio::time::timeout(DOWNLOAD_BUDGET, async {
        for delay_ms in [0, 250, 500] {
            if delay_ms != 0 {
                tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            }
            let request = client
                .get(url.clone())
                .header(header::ACCEPT_ENCODING, "identity")
                .send();
            // Bound the wait for headers separately so a stalled origin can
            // recover. Never retry a body read, even if it times out.
            match tokio::time::timeout(Duration::from_secs(30), request).await {
                Err(_) => {}
                Ok(Err(error)) if error.is_timeout() => {}
                Ok(Err(_)) => return Err(rejected()),
                Ok(Ok(response)) => match response.status() {
                    StatusCode::BAD_GATEWAY
                    | StatusCode::SERVICE_UNAVAILABLE
                    | StatusCode::GATEWAY_TIMEOUT => {}
                    _ => return read_artifact(response, size).await,
                },
            }
        }
        Err(rejected())
    })
    .await
    .map_err(|_| rejected())?
}

async fn read_artifact(
    mut response: reqwest::Response,
    size: u64,
) -> Result<Vec<u8>, UpdateFailure> {
    if response.status() != StatusCode::OK
        || response.headers().contains_key(header::CONTENT_ENCODING)
        || response.headers().contains_key(header::CONTENT_RANGE)
        || response.headers().contains_key(header::TRANSFER_ENCODING)
        || response.content_length() != Some(size)
    {
        return Err(rejected());
    }
    let size = usize::try_from(size).map_err(|_| rejected())?;
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(size).map_err(|_| rejected())?;
    while let Some(chunk) = response.chunk().await.map_err(|_| rejected())? {
        if chunk.len() > size - bytes.len() {
            return Err(rejected());
        }
        bytes.extend_from_slice(&chunk);
    }
    if bytes.len() != size {
        return Err(rejected());
    }
    Ok(bytes)
}

impl UpdateArtifactFetcher for Approval {
    fn fetch(&self, raw: &str, size: u64) -> Result<Vec<u8>, UpdateFailure> {
        self.fetch_cancellable(raw, size, &CancelToken::new())
    }

    fn fetch_cancellable(
        &self,
        raw: &str,
        size: u64,
        shutdown: &CancelToken,
    ) -> Result<Vec<u8>, UpdateFailure> {
        let url = self.artifact(raw).ok_or_else(rejected)?;
        if !(1..=MAX_ALLOWED_ARTIFACT_BYTES).contains(&size) {
            return Err(rejected());
        }
        // The trait is synchronous and also reachable from legacy async command
        // handlers. Never construct/drop a blocking client in a Tokio runtime.
        #[cfg(test)]
        let test_root = self.test_root.clone();
        let shutdown = shutdown.clone();
        std::thread::Builder::new()
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|_| rejected())?;
                let result = runtime.block_on(async {
                    let builder = client();
                    #[cfg(test)]
                    let builder = match test_root {
                        Some(root) => builder.add_root_certificate(root),
                        None => builder,
                    };
                    let client = builder.build().map_err(|_| rejected())?;
                    tokio::select! {
                        biased;
                        () = shutdown.cancelled() => Err(super::install::cancelled()),
                        result = download(client, url, size) => result,
                    }
                });
                runtime.shutdown_background();
                result
            })
            .map_err(|_| rejected())?
            .join()
            .map_err(|_| rejected())?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn canonical_directory_is_a_strict_boundary() {
        let approval = Approval {
            pin: String::new(),
            base: "https://updates.invalid/stable/".into(),
            test_root: None,
        };
        assert!(
            approval
                .artifact("https://updates.invalid/stable/linux/worker.bin")
                .is_some()
        );
        for raw in [
            "https://updates.invalid/stable-other/file",
            "https://updates.invalid.evil/stable/file",
            "https://updates.invalid:8443/stable/file",
            "http://updates.invalid/stable/file",
            "https://token@updates.invalid/stable/file",
            "https://updates.invalid/stable/../beta/x",
            "https://updates.invalid/stable/%2e%2e/x",
            "https://updates.invalid/stable/x%2fy",
            "https://updates.invalid/stable/a\\b",
            "https://updates.invalid/stable//x",
            "https://updates.invalid/stable/file?token",
            "https://updates.invalid/stable/file#token",
        ] {
            assert!(approval.artifact(raw).is_none());
        }
    }

    async fn get(listener: &tokio::net::TcpListener) -> tokio::net::TcpStream {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            assert!(request.len() < 4096);
            request.push(stream.read_u8().await.unwrap());
        }
        let request = String::from_utf8(request).unwrap().to_ascii_lowercase();
        assert!(request.starts_with("get /file http/1.1"));
        assert!(request.contains("accept-encoding: identity"));
        for name in ["authorization:", "cookie:", "referer:"] {
            assert!(!request.contains(name));
        }
        stream
    }

    async fn local(response: &'static str) -> Result<Vec<u8>, UpdateFailure> {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = Url::parse(&format!("http://{}/file", listener.local_addr().unwrap())).unwrap();
        let server = tokio::spawn(async move {
            let mut stream = get(&listener).await;
            stream.write_all(response.as_bytes()).await.unwrap();
        });
        // HTTP is only enabled on this loopback test client.
        let client = client()
            .https_only(false)
            .timeout(Duration::from_secs(2))
            .build()
            .unwrap();
        let result = download(client, url, 3).await;
        server.await.unwrap();
        result
    }

    #[tokio::test]
    async fn cancellation_interrupts_an_in_flight_tls_handshake() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let approval = Approval {
            pin: String::new(),
            base: format!("https://{}/", listener.local_addr().unwrap()),
            test_root: None,
        };
        let cancel = CancelToken::new();
        let shutdown = cancel.clone();
        let task = tokio::task::spawn_blocking(move || {
            approval.fetch_cancellable(&format!("{}file", approval.base), 3, &shutdown)
        });
        tokio::time::timeout(Duration::from_secs(3), async {
            let (mut client, _) = listener.accept().await.unwrap();
            assert_eq!(client.read_u8().await.unwrap(), 22); // TLS handshake
            cancel.cancel();
            assert_eq!(task.await.unwrap().unwrap_err().code, "update_cancelled");
            let mut handshake = vec![];
            assert!(client.read_to_end(&mut handshake).await.unwrap() >= 4);
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn timeout_waiting_for_headers_can_retry_the_same_get() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = Url::parse(&format!("http://{}/file", listener.local_addr().unwrap())).unwrap();
        let server = tokio::spawn(async move {
            for attempt in 1..=2 {
                let mut stream = get(&listener).await;
                if attempt == 1 {
                    // Hold the first socket until the client abandons the request.
                    assert_eq!(stream.read(&mut [0]).await.unwrap(), 0);
                } else {
                    stream
                        .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nabc")
                        .await
                        .unwrap();
                }
            }
        });
        let client = client()
            .https_only(false)
            .timeout(Duration::from_millis(500))
            .build()
            .unwrap();
        assert_eq!(download(client, url, 3).await.unwrap(), b"abc");
        server.await.unwrap();
    }

    #[tokio::test]
    async fn retries_and_stalled_body_share_the_original_budget() {
        use tokio::time::{Instant, advance, pause, resume, timeout};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = Url::parse(&format!("http://{}/file", listener.local_addr().unwrap())).unwrap();
        let client = client().https_only(false).build().unwrap();
        let started = Instant::now();
        let task = tokio::spawn(download(client, url, 3));
        let mut first = get(&listener).await;
        pause();
        advance(Duration::from_secs(20)).await;
        resume();
        first
            .write_all(b"HTTP/1.1 503 Busy\r\nConnection: close\r\nContent-Length: 0\r\n\r\n")
            .await
            .unwrap();
        drop(first);
        let mut second = timeout(Duration::from_secs(3), get(&listener))
            .await
            .unwrap();
        second
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\na")
            .await
            .unwrap();
        // Keep the body incomplete. A fresh request deadline would expire
        // around 140s; a header-only deadline would expire around 50s.
        pause();
        let result = tokio::select! {
            result = task => result.unwrap(),
            _ = listener.accept() => panic!("retried a partial response"),
        };
        assert_eq!(result.unwrap_err().code, "artifact_fetch_failed");
        assert!((120..123).contains(&started.elapsed().as_secs()));
    }

    #[tokio::test]
    async fn delivery_requires_exact_bounded_identity_response() {
        assert_eq!(
            local("HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nabc")
                .await
                .unwrap(),
            b"abc"
        );
        for reply in [
            "HTTP/1.1 302 Found\r\nLocation: /secret\r\nContent-Length: 3\r\n\r\nabc",
            "HTTP/1.1 206 Partial Content\r\nContent-Length: 3\r\n\r\nabc",
            "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: 3\r\n\r\nabc",
            "HTTP/1.1 200 OK\r\nContent-Length: 9999999999\r\n\r\nabc",
            "HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nab",
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n0\r\n\r\n",
            "HTTP/1.1 200 OK\r\n\r\nabc",
        ] {
            let error = local(reply).await.unwrap_err();
            assert!(!format!("{error:?}").contains("secret"));
        }
    }
}

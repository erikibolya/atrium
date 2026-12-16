//! Bounded, cancellation-safe worker proof round upload transport with retries.
//!
//! The production wire speaks minimal HTTP/1.1 multipart/form-data over plain loopback/local HTTP
//! or TLS (`https://`) to the configured Atrium server
//! (`POST /api/v1/worker/runs/{run_id}/proof-rounds`) using the
//! worker agent token and active lease credentials. Files stream from disk in bounded chunks
//! (never buffered wholly in memory), lease/token values are never logged or embedded in URLs,
//! retryable transport/5xx/429 failures retry with exponential backoff and a stable idempotency
//! key, and cancellation aborts the attempt immediately.

use std::fmt;
use std::fs::File;
use std::future::Future;
use std::io::Read;
use std::path::PathBuf;
use std::pin::Pin;
use std::time::Duration;

use atrium_contracts::capture::{Annotation, CAPTURE_SCHEMA_VERSION, RoundArtifactKind};
use atrium_contracts::common::HEADER_ATRIUM_PROTOCOL;
use atrium_contracts::ids::{CommandId, LeaseId, RunId, Sha256Hash};
use atrium_contracts::proof::MAX_PROOF_ARTIFACTS;
use atrium_contracts::validation::Validate;
use atrium_contracts::worker::WORKER_PROTOCOL_VERSION;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use url::Url;

use crate::config::{SecretToken, WorkerConfig, worker_version};
use crate::net::{self, BoxedIo, ConnectError};
use crate::runtime::Cancellation;

/// Default maximum upload attempts per proof round (including the first attempt).
pub const DEFAULT_PROOF_UPLOAD_ATTEMPTS: usize = 3;
/// Default base retry delay for proof upload retries.
pub const DEFAULT_PROOF_RETRY_DELAY: Duration = Duration::from_millis(200);
/// Default proof upload request timeout.
pub const DEFAULT_PROOF_REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_HEADER_LINE_BYTES: usize = 16 * 1024;
const MAX_RESPONSE_HEADER_BYTES: usize = 64 * 1024;
const MAX_RESPONSE_BODY_BYTES: usize = 4 * 1024 * 1024;
const STREAM_CHUNK_BYTES: usize = 64 * 1024;

/// One proof artifact file to upload.
#[derive(Clone, PartialEq, Eq)]
pub struct ProofArtifactUpload {
    /// Multipart part name (`artifact_0`, ...).
    pub part_name: String,
    /// Round artifact kind.
    pub kind: RoundArtifactKind,
    /// Safe display filename.
    pub filename: String,
    /// Worker-local file path (never logged or put in URLs).
    pub path: PathBuf,
    /// Expected lowercase MIME type.
    pub mime: String,
    /// Content hash.
    pub sha256: Sha256Hash,
    /// Exact file byte size.
    pub size_bytes: u64,
}

impl fmt::Debug for ProofArtifactUpload {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ProofArtifactUpload")
            .field("part_name", &self.part_name)
            .field("kind", &self.kind)
            .field("filename", &self.filename)
            .field("mime", &self.mime)
            .field("sha256", &self.sha256)
            .field("size_bytes", &self.size_bytes)
            .finish_non_exhaustive()
    }
}

/// One proof round upload request bound to an active worker lease.
#[derive(Clone, PartialEq)]
pub struct ProofRoundUploadRequest {
    /// Run producing the proof.
    pub run_id: RunId,
    /// Active worker command id.
    pub command_id: CommandId,
    /// Active lease id.
    pub lease_id: LeaseId,
    /// Active lease credential (never logged or placed in URLs).
    pub lease_token: String,
    /// Stable idempotency key sent with the upload.
    pub idempotency_key: String,
    /// Optional proof summary (already redacted/bounded by the caller).
    pub summary: Option<String>,
    /// Optional proof annotations.
    pub annotations: Vec<Annotation>,
    /// Proof artifact files.
    pub artifacts: Vec<ProofArtifactUpload>,
}

impl fmt::Debug for ProofRoundUploadRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ProofRoundUploadRequest")
            .field("run_id", &self.run_id)
            .field("command_id", &self.command_id)
            .field("lease_id", &self.lease_id)
            .field("lease_token", &"[REDACTED]")
            .field("idempotency_key", &self.idempotency_key)
            .field("summary", &self.summary)
            .field("annotations", &self.annotations.len())
            .field("artifacts", &self.artifacts)
            .finish()
    }
}

/// Successful proof round upload receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofRoundUploadReceipt {
    /// Created proof round id.
    pub round_id: String,
    /// Server-allocated round number.
    pub round_number: u32,
    /// Stored artifact ids in upload order.
    pub artifact_ids: Vec<String>,
}

/// Category of a fixed, secret-free proof upload failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProofUploadErrorKind {
    /// Transport/timeout/rate-limit/5xx failure (retryable when `retryable` is true).
    Transport,
    /// Lease is stale/expired/lost (`409 lease_lost`).
    LeaseLost,
    /// Agent token authentication/authorization failure.
    Auth,
    /// Idempotency or domain conflict.
    Conflict,
    /// Validation/media/cap rejection.
    Rejected,
    /// Command cancellation aborted the upload.
    Cancelled,
    /// Local proof file IO/size mismatch failure.
    Io,
    /// Protocol/decode failure.
    Protocol,
}

impl ProofUploadErrorKind {
    /// Stable lowercase label for logs/events.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Transport => "transport",
            Self::LeaseLost => "lease_lost",
            Self::Auth => "auth",
            Self::Conflict => "conflict",
            Self::Rejected => "rejected",
            Self::Cancelled => "cancelled",
            Self::Io => "io",
            Self::Protocol => "protocol",
        }
    }
}

/// Fixed, secret-free proof upload failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofUploadError {
    /// Failure category.
    pub kind: ProofUploadErrorKind,
    /// Bounded safe message (never contains tokens, lease credentials or file contents).
    pub message: String,
    /// Whether retrying the same idempotent request is safe.
    pub retryable: bool,
}

impl ProofUploadError {
    /// Creates a bounded fixed error.
    #[must_use]
    pub fn new(kind: ProofUploadErrorKind, message: impl Into<String>, retryable: bool) -> Self {
        Self {
            kind,
            message: atrium_core::redaction::bound_text(&message.into(), 500),
            retryable,
        }
    }

    /// Cancellation error.
    #[must_use]
    pub fn cancelled() -> Self {
        Self::new(
            ProofUploadErrorKind::Cancelled,
            "Proof upload was cancelled because the command was cancelled.",
            false,
        )
    }
}

/// Boxed future returned by [`ProofRoundUploader::upload_proof_round`].
pub type ProofUploadFuture<'a> =
    Pin<Box<dyn Future<Output = Result<ProofRoundUploadReceipt, ProofUploadError>> + Send + 'a>>;

/// Cancellable proof round uploader abstraction (production HTTP wire or test doubles).
pub trait ProofRoundUploader: Send + Sync + 'static {
    /// Uploads one proof round bundle. Implementations must never log or echo lease/token values.
    fn upload_proof_round(
        &self,
        request: ProofRoundUploadRequest,
        cancellation: Cancellation,
    ) -> ProofUploadFuture<'_>;
}

/// Single-attempt wire transport underneath the retrying uploader.
pub trait ProofRoundWire: Send + Sync + 'static {
    /// Sends one multipart proof round upload attempt.
    fn send_once<'a>(&'a self, request: &'a ProofRoundUploadRequest) -> ProofUploadFuture<'a>;
}

/// Retrying uploader with cancellation-safe exponential backoff.
pub struct RetryingProofUploader<W: ProofRoundWire> {
    wire: W,
    max_attempts: usize,
    base_delay: Duration,
}

impl<W: ProofRoundWire> fmt::Debug for RetryingProofUploader<W> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RetryingProofUploader")
            .field("max_attempts", &self.max_attempts)
            .field("base_delay", &self.base_delay)
            .finish_non_exhaustive()
    }
}

impl<W: ProofRoundWire> RetryingProofUploader<W> {
    /// Creates a retrying uploader with explicit attempt/delay bounds.
    #[must_use]
    pub fn new(wire: W, max_attempts: usize, base_delay: Duration) -> Self {
        Self {
            wire,
            max_attempts: max_attempts.max(1),
            base_delay,
        }
    }

    /// Returns the underlying wire transport (tests/inspection).
    #[must_use]
    pub const fn wire(&self) -> &W {
        &self.wire
    }
}

impl<W: ProofRoundWire> ProofRoundUploader for RetryingProofUploader<W> {
    fn upload_proof_round(
        &self,
        request: ProofRoundUploadRequest,
        cancellation: Cancellation,
    ) -> ProofUploadFuture<'_> {
        Box::pin(async move {
            let mut attempt = 1usize;
            loop {
                if cancellation.is_cancelled() {
                    return Err(ProofUploadError::cancelled());
                }
                let outcome = tokio::select! {
                    biased;
                    () = cancellation.cancelled() => return Err(ProofUploadError::cancelled()),
                    result = self.wire.send_once(&request) => result,
                };
                match outcome {
                    Ok(receipt) => return Ok(receipt),
                    Err(error) if error.retryable && attempt < self.max_attempts => {
                        if error.kind == ProofUploadErrorKind::Cancelled {
                            return Err(error);
                        }
                        let shift = u32::try_from(attempt.saturating_sub(1)).unwrap_or(0).min(6);
                        let multiplier = 1u32 << shift;
                        let delay = self
                            .base_delay
                            .saturating_mul(multiplier)
                            .min(Duration::from_secs(30));
                        tokio::select! {
                            biased;
                            () = cancellation.cancelled() => return Err(ProofUploadError::cancelled()),
                            () = tokio::time::sleep(delay) => {}
                        }
                        attempt += 1;
                    }
                    Err(error) => return Err(error),
                }
            }
        })
    }
}

/// Production HTTP multipart wire for the worker proof route.
pub struct HttpProofWire {
    server_url: String,
    token: SecretToken,
    request_timeout: Duration,
}

impl fmt::Debug for HttpProofWire {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("HttpProofWire")
            .field("server_url", &self.server_url)
            .field("token", &"[REDACTED]")
            .field("request_timeout", &self.request_timeout)
            .finish()
    }
}

/// Production proof uploader type alias.
pub type HttpProofRoundUploader = RetryingProofUploader<HttpProofWire>;

impl HttpProofWire {
    /// Builds the wire from validated worker configuration.
    #[must_use]
    pub fn from_config(config: &WorkerConfig) -> Self {
        Self::from_url_and_token(config.server_url(), config.token().clone())
    }

    /// Builds the wire from an explicit server URL and agent token (tests/tools).
    #[must_use]
    pub fn from_url_and_token(server_url: &str, token: SecretToken) -> Self {
        Self {
            server_url: server_url.trim_end_matches('/').to_owned(),
            token,
            request_timeout: DEFAULT_PROOF_REQUEST_TIMEOUT,
        }
    }

    /// Overrides the request timeout (tests/embedding).
    #[must_use]
    pub const fn with_timeout(mut self, request_timeout: Duration) -> Self {
        self.request_timeout = request_timeout;
        self
    }
}

impl RetryingProofUploader<HttpProofWire> {
    /// Creates the default production proof uploader from worker configuration.
    #[must_use]
    pub fn from_config(config: &WorkerConfig) -> Self {
        Self::new(
            HttpProofWire::from_config(config),
            DEFAULT_PROOF_UPLOAD_ATTEMPTS,
            DEFAULT_PROOF_RETRY_DELAY,
        )
    }
}

struct Endpoint {
    host: String,
    port: u16,
    tls: bool,
    target: String,
}

impl Endpoint {
    fn parse(raw: &str, path: &str) -> Result<Self, ProofUploadError> {
        let parsed = Url::parse(raw).map_err(|_| {
            ProofUploadError::new(
                ProofUploadErrorKind::Protocol,
                "Worker server URL is invalid.",
                false,
            )
        })?;
        let tls = match parsed.scheme() {
            "http" => false,
            "https" => true,
            _ => {
                return Err(ProofUploadError::new(
                    ProofUploadErrorKind::Protocol,
                    "Worker upload requires an http:// or https:// server URL.",
                    false,
                ));
            }
        };
        if !parsed.username().is_empty()
            || parsed.password().is_some()
            || parsed.query().is_some()
            || parsed.fragment().is_some()
        {
            return Err(ProofUploadError::new(
                ProofUploadErrorKind::Protocol,
                "Worker server URL must not contain credentials, query or fragment.",
                false,
            ));
        }
        let Some(host) = parsed.host_str() else {
            return Err(ProofUploadError::new(
                ProofUploadErrorKind::Protocol,
                "Worker server URL is missing a host.",
                false,
            ));
        };
        let host = host
            .strip_prefix('[')
            .and_then(|value| value.strip_suffix(']'))
            .unwrap_or(host);
        let base_path = parsed.path().trim_end_matches('/');
        if base_path.contains('\r')
            || base_path.contains('\n')
            || base_path.contains('\0')
            || base_path.contains(' ')
        {
            return Err(ProofUploadError::new(
                ProofUploadErrorKind::Protocol,
                "Worker server base path is invalid.",
                false,
            ));
        }
        let port = parsed
            .port_or_known_default()
            .unwrap_or(if tls { 443 } else { 80 });
        Ok(Self {
            host: host.to_owned(),
            port,
            tls,
            target: format!("{base_path}{path}"),
        })
    }

    fn host_header(&self) -> String {
        let host = if self.host.contains(':') && !self.host.starts_with('[') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        if self.port == if self.tls { 443 } else { 80 } {
            host
        } else {
            format!("{host}:{}", self.port)
        }
    }
}

fn multipart_disposition(name: &str, filename: Option<&str>) -> String {
    match filename {
        Some(filename) => format!(
            "Content-Disposition: form-data; name=\"{name}\"; filename=\"{}\"",
            filename.replace(['"', '\r', '\n'], "_")
        ),
        None => format!("Content-Disposition: form-data; name=\"{name}\""),
    }
}

fn extension_mime(mime: &str) -> &'static str {
    match mime {
        "image/png" => "image/png",
        "image/jpeg" => "image/jpeg",
        "image/webp" => "image/webp",
        "video/mp4" => "video/mp4",
        "video/webm" => "video/webm",
        "application/json" => "application/json",
        _ => "application/octet-stream",
    }
}

impl ProofRoundWire for HttpProofWire {
    #[allow(clippy::too_many_lines)]
    fn send_once<'a>(&'a self, request: &'a ProofRoundUploadRequest) -> ProofUploadFuture<'a> {
        Box::pin(async move {
            let path = format!("/api/v1/worker/runs/{}/proof-rounds", request.run_id);
            let endpoint = Endpoint::parse(&self.server_url, &path)?;
            let boundary = format!("atrium-proof-{}-{}", request.command_id, request.run_id);
            let metadata = atrium_contracts::proof::ProofRoundUploadMetadata {
                schema_version: CAPTURE_SCHEMA_VERSION,
                capture_id: None,
                summary: request.summary.clone(),
                annotations: request.annotations.clone(),
                artifacts: request
                    .artifacts
                    .iter()
                    .map(
                        |artifact| atrium_contracts::proof::ProofRoundArtifactUpload {
                            kind: artifact.kind,
                            part_name: artifact.part_name.clone(),
                            filename: Some(artifact.filename.clone()),
                            sha256: Some(artifact.sha256.clone()),
                            size_bytes: Some(artifact.size_bytes),
                            mime: Some(artifact.mime.clone()),
                        },
                    )
                    .collect(),
                source_client: Some("worker".to_owned()),
            };
            if metadata.validate().is_err() {
                return Err(ProofUploadError::new(
                    ProofUploadErrorKind::Rejected,
                    "Proof upload manifest failed client-side validation.",
                    false,
                ));
            }
            if request.artifacts.is_empty() || request.artifacts.len() > MAX_PROOF_ARTIFACTS {
                return Err(ProofUploadError::new(
                    ProofUploadErrorKind::Rejected,
                    "Proof upload artifact count is outside configured bounds.",
                    false,
                ));
            }
            let metadata_json = serde_json::to_vec(&metadata).map_err(|_| {
                ProofUploadError::new(
                    ProofUploadErrorKind::Protocol,
                    "Proof upload metadata could not be encoded.",
                    false,
                )
            })?;
            let mut preamble = Vec::new();
            preamble.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
            preamble.extend_from_slice(multipart_disposition("metadata", None).as_bytes());
            preamble.extend_from_slice(b"\r\nContent-Type: application/json\r\n\r\n");
            preamble.extend_from_slice(&metadata_json);
            preamble.extend_from_slice(b"\r\n");
            for (name, value) in [
                ("command_id", request.command_id.to_string()),
                ("lease_id", request.lease_id.to_string()),
                ("lease_token", request.lease_token.clone()),
            ] {
                preamble.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
                preamble.extend_from_slice(multipart_disposition(name, None).as_bytes());
                preamble.extend_from_slice(b"\r\n\r\n");
                preamble.extend_from_slice(value.as_bytes());
                preamble.extend_from_slice(b"\r\n");
            }
            let mut headers: Vec<Vec<u8>> = Vec::with_capacity(request.artifacts.len());
            for artifact in &request.artifacts {
                let mut header = Vec::new();
                header.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
                header.extend_from_slice(
                    multipart_disposition(&artifact.part_name, Some(&artifact.filename)).as_bytes(),
                );
                header.extend_from_slice(
                    format!(
                        "\r\nContent-Type: {}\r\n\r\n",
                        extension_mime(&artifact.mime)
                    )
                    .as_bytes(),
                );
                headers.push(header);
            }
            let closing = format!("--{boundary}--\r\n").into_bytes();
            let mut content_length = preamble.len() + closing.len();
            for (artifact, header) in request.artifacts.iter().zip(headers.iter()) {
                let on_disk = std::fs::metadata(&artifact.path).map_err(|_| {
                    ProofUploadError::new(
                        ProofUploadErrorKind::Io,
                        "Proof artifact file could not be read.",
                        false,
                    )
                })?;
                if on_disk.len() != artifact.size_bytes {
                    return Err(ProofUploadError::new(
                        ProofUploadErrorKind::Io,
                        "Proof artifact size changed before upload.",
                        false,
                    ));
                }
                content_length = content_length
                    .saturating_add(header.len())
                    .saturating_add(usize::try_from(artifact.size_bytes).unwrap_or(usize::MAX))
                    .saturating_add(2);
            }
            let mut head = String::new();
            {
                use std::fmt::Write as _;
                let _ = write!(head, "POST {} HTTP/1.1\r\n", endpoint.target);
                let _ = write!(head, "Host: {}\r\n", endpoint.host_header());
                let _ = write!(head, "Accept: application/json\r\n");
                let _ = write!(head, "User-Agent: atrium-worker/{}\r\n", worker_version());
                let _ = write!(
                    head,
                    "{HEADER_ATRIUM_PROTOCOL}: {WORKER_PROTOCOL_VERSION}\r\n"
                );
                let _ = write!(
                    head,
                    "Authorization: Bearer {}\r\n",
                    self.token.expose_secret()
                );
                let _ = write!(head, "Idempotency-Key: {}\r\n", request.idempotency_key);
                let _ = write!(
                    head,
                    "Content-Type: multipart/form-data; boundary={boundary}\r\n"
                );
                let _ = write!(head, "Content-Length: {content_length}\r\n");
                head.push_str("Connection: close\r\n\r\n");
            }
            let connect_timeout = Duration::from_secs(3).min(self.request_timeout);
            let stream = net::connect(
                &endpoint.host,
                endpoint.port,
                endpoint.tls,
                connect_timeout,
            )
            .await
            .map_err(|error| match error {
                ConnectError::Timeout => ProofUploadError::new(
                    ProofUploadErrorKind::Transport,
                    "Proof upload connection timed out.",
                    true,
                ),
                ConnectError::Tls | ConnectError::InvalidHost => ProofUploadError::new(
                    ProofUploadErrorKind::Transport,
                    "Proof upload TLS connection failed.",
                    false,
                ),
                ConnectError::Connect => ProofUploadError::new(
                    ProofUploadErrorKind::Transport,
                    "Proof upload could not connect to the server.",
                    true,
                ),
            })?;
            let exchange = async {
                let mut stream = stream;
                stream.write_all(head.as_bytes()).await.map_err(|_| {
                    ProofUploadError::new(
                        ProofUploadErrorKind::Transport,
                        "Proof upload failed while writing the request.",
                        true,
                    )
                })?;
                stream.write_all(&preamble).await.map_err(|_| {
                    ProofUploadError::new(
                        ProofUploadErrorKind::Transport,
                        "Proof upload failed while writing the request.",
                        true,
                    )
                })?;
                for (artifact, header) in request.artifacts.iter().zip(headers.iter()) {
                    stream.write_all(header).await.map_err(|_| {
                        ProofUploadError::new(
                            ProofUploadErrorKind::Transport,
                            "Proof upload failed while writing the request.",
                            true,
                        )
                    })?;
                    let mut file = File::open(&artifact.path).map_err(|_| {
                        ProofUploadError::new(
                            ProofUploadErrorKind::Io,
                            "Proof artifact file could not be read.",
                            false,
                        )
                    })?;
                    let mut buffer = vec![0_u8; STREAM_CHUNK_BYTES];
                    let mut written = 0u64;
                    loop {
                        let read = file.read(&mut buffer).map_err(|_| {
                            ProofUploadError::new(
                                ProofUploadErrorKind::Io,
                                "Proof artifact file could not be read.",
                                false,
                            )
                        })?;
                        if read == 0 {
                            break;
                        }
                        written = written.saturating_add(u64::try_from(read).unwrap_or(u64::MAX));
                        if written > artifact.size_bytes {
                            return Err(ProofUploadError::new(
                                ProofUploadErrorKind::Io,
                                "Proof artifact size changed before upload.",
                                false,
                            ));
                        }
                        stream.write_all(&buffer[..read]).await.map_err(|_| {
                            ProofUploadError::new(
                                ProofUploadErrorKind::Transport,
                                "Proof upload failed while writing the request.",
                                true,
                            )
                        })?;
                    }
                    if written != artifact.size_bytes {
                        return Err(ProofUploadError::new(
                            ProofUploadErrorKind::Io,
                            "Proof artifact size changed before upload.",
                            false,
                        ));
                    }
                    stream.write_all(b"\r\n").await.map_err(|_| {
                        ProofUploadError::new(
                            ProofUploadErrorKind::Transport,
                            "Proof upload failed while writing the request.",
                            true,
                        )
                    })?;
                }
                stream.write_all(&closing).await.map_err(|_| {
                    ProofUploadError::new(
                        ProofUploadErrorKind::Transport,
                        "Proof upload failed while writing the request.",
                        true,
                    )
                })?;
                stream.flush().await.map_err(|_| {
                    ProofUploadError::new(
                        ProofUploadErrorKind::Transport,
                        "Proof upload failed while flushing the request.",
                        true,
                    )
                })?;
                let (status, body) = read_http_response(stream).await?;
                map_upload_response(status, &body)
            };
            tokio::time::timeout(self.request_timeout, exchange)
                .await
                .map_err(|_| {
                    ProofUploadError::new(
                        ProofUploadErrorKind::Transport,
                        "Proof upload request timed out.",
                        true,
                    )
                })?
        })
    }
}

#[cfg(test)]
#[allow(clippy::items_after_test_module)]
mod tests {
    use super::*;

    #[test]
    fn proof_upload_endpoint_accepts_https_and_rejects_unsafe_urls() {
        let https = Endpoint::parse("https://atrium.example.test/base", "/upload").expect("https");
        assert!(https.tls);
        assert_eq!(https.port, 443);
        assert_eq!(https.host_header(), "atrium.example.test");
        assert_eq!(https.target, "/base/upload");

        let custom = Endpoint::parse("https://atrium.example.test:8443", "/upload").expect("port");
        assert_eq!(custom.port, 8443);
        assert_eq!(custom.host_header(), "atrium.example.test:8443");

        let plain = Endpoint::parse("http://127.0.0.1:8080", "/upload").expect("plain");
        assert!(!plain.tls);
        assert_eq!(plain.port, 8080);

        for invalid in [
            "ftp://127.0.0.1:8080",
            "https://user:secret@example.test",
            "https://example.test?token=secret",
        ] {
            assert!(
                Endpoint::parse(invalid, "/upload").is_err(),
                "expected invalid URL {invalid:?}"
            );
        }
    }
}

async fn read_line_bounded(
    reader: &mut BufReader<BoxedIo>,
    max_bytes: usize,
) -> Result<Vec<u8>, ProofUploadError> {
    let mut line = Vec::new();
    loop {
        let available = reader.fill_buf().await.map_err(|_| {
            ProofUploadError::new(
                ProofUploadErrorKind::Transport,
                "Proof upload response could not be read.",
                true,
            )
        })?;
        if available.is_empty() {
            break;
        }
        let (consume, done) = match available.iter().position(|byte| *byte == b'\n') {
            Some(index) => (index + 1, true),
            None => (available.len(), false),
        };
        if line.len().saturating_add(consume) > max_bytes {
            return Err(ProofUploadError::new(
                ProofUploadErrorKind::Protocol,
                "Proof upload response header exceeded its cap.",
                false,
            ));
        }
        line.extend_from_slice(&available[..consume]);
        reader.consume(consume);
        if done {
            break;
        }
    }
    Ok(line)
}

fn parse_error_code(body: &[u8]) -> Option<String> {
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    value
        .get("error")
        .and_then(|error| error.get("code"))
        .and_then(serde_json::Value::as_str)
        .map(ToOwned::to_owned)
}

fn map_upload_response(
    status: u16,
    body: &[u8],
) -> Result<ProofRoundUploadReceipt, ProofUploadError> {
    match status {
        200..=299 => {
            let response: atrium_contracts::proof::ProofRoundUploadResponse =
                serde_json::from_slice(body).map_err(|_| {
                    ProofUploadError::new(
                        ProofUploadErrorKind::Protocol,
                        "Proof upload response could not be decoded.",
                        false,
                    )
                })?;
            Ok(ProofRoundUploadReceipt {
                round_id: response.round.round.id.to_string(),
                round_number: response.round.round.round_number,
                artifact_ids: response
                    .artifacts
                    .iter()
                    .map(|artifact| artifact.artifact_id.to_string())
                    .collect(),
            })
        }
        409 => {
            let code = parse_error_code(body);
            if code.as_deref() == Some("lease_lost") {
                Err(ProofUploadError::new(
                    ProofUploadErrorKind::LeaseLost,
                    "Proof upload lease is no longer active.",
                    false,
                ))
            } else if code.as_deref() == Some("idempotency_conflict") {
                Err(ProofUploadError::new(
                    ProofUploadErrorKind::Conflict,
                    "Proof upload idempotency key was reused with a different payload.",
                    false,
                ))
            } else {
                Err(ProofUploadError::new(
                    ProofUploadErrorKind::Conflict,
                    "Proof upload conflicted with server state.",
                    false,
                ))
            }
        }
        401 | 403 => Err(ProofUploadError::new(
            ProofUploadErrorKind::Auth,
            "Proof upload was not authorized.",
            false,
        )),
        429 => Err(ProofUploadError::new(
            ProofUploadErrorKind::Transport,
            "Proof upload was rate limited by the server.",
            true,
        )),
        400 | 404 | 413 | 415 | 422 => Err(ProofUploadError::new(
            ProofUploadErrorKind::Rejected,
            "Proof upload was rejected by the server.",
            false,
        )),
        500..=599 => Err(ProofUploadError::new(
            ProofUploadErrorKind::Transport,
            "Proof upload failed with a server error.",
            true,
        )),
        _ => Err(ProofUploadError::new(
            ProofUploadErrorKind::Protocol,
            "Proof upload returned an unexpected response status.",
            false,
        )),
    }
}

#[allow(clippy::too_many_lines)]
async fn read_http_response(stream: BoxedIo) -> Result<(u16, Vec<u8>), ProofUploadError> {
    let mut reader = BufReader::new(stream);
    let mut header_bytes = 0usize;
    let (status, headers) = loop {
        let line = read_line_bounded(&mut reader, MAX_HEADER_LINE_BYTES).await?;
        header_bytes = header_bytes.saturating_add(line.len());
        if header_bytes > MAX_RESPONSE_HEADER_BYTES {
            return Err(ProofUploadError::new(
                ProofUploadErrorKind::Protocol,
                "Proof upload response headers exceeded their cap.",
                false,
            ));
        }
        if line.is_empty() {
            return Err(ProofUploadError::new(
                ProofUploadErrorKind::Transport,
                "Proof upload connection closed before a response.",
                true,
            ));
        }
        let text = String::from_utf8_lossy(&line);
        let status = text
            .split_whitespace()
            .nth(1)
            .and_then(|value| value.parse::<u16>().ok())
            .ok_or_else(|| {
                ProofUploadError::new(
                    ProofUploadErrorKind::Protocol,
                    "Proof upload response status line was malformed.",
                    false,
                )
            })?;
        let mut headers = std::collections::HashMap::new();
        loop {
            let line = read_line_bounded(&mut reader, MAX_HEADER_LINE_BYTES).await?;
            header_bytes = header_bytes.saturating_add(line.len());
            if header_bytes > MAX_RESPONSE_HEADER_BYTES {
                return Err(ProofUploadError::new(
                    ProofUploadErrorKind::Protocol,
                    "Proof upload response headers exceeded their cap.",
                    false,
                ));
            }
            if line == b"\r\n" || line == b"\n" {
                break;
            }
            if line.is_empty() {
                return Err(ProofUploadError::new(
                    ProofUploadErrorKind::Transport,
                    "Proof upload connection closed during response headers.",
                    true,
                ));
            }
            let text = String::from_utf8_lossy(&line);
            let trimmed = text.trim_end_matches(['\r', '\n']);
            if let Some((name, value)) = trimmed.split_once(':') {
                headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
            }
        }
        if (100..200).contains(&status) {
            continue;
        }
        break (status, headers);
    };
    let mut body = Vec::new();
    let chunked = headers.get("transfer-encoding").is_some_and(|value| {
        value
            .split(',')
            .any(|part| part.trim().eq_ignore_ascii_case("chunked"))
    });
    if status == 204 || status == 304 {
        return Ok((status, body));
    }
    if chunked {
        loop {
            let line = read_line_bounded(&mut reader, MAX_HEADER_LINE_BYTES).await?;
            let text = String::from_utf8_lossy(&line);
            let size_text = text.trim().split(';').next().unwrap_or_default().trim();
            let size = usize::from_str_radix(size_text, 16).map_err(|_| {
                ProofUploadError::new(
                    ProofUploadErrorKind::Protocol,
                    "Proof upload chunked response was malformed.",
                    false,
                )
            })?;
            if size == 0 {
                loop {
                    let trailer = read_line_bounded(&mut reader, MAX_HEADER_LINE_BYTES).await?;
                    if trailer == b"\r\n" || trailer == b"\n" || trailer.is_empty() {
                        break;
                    }
                }
                break;
            }
            if body.len().saturating_add(size) > MAX_RESPONSE_BODY_BYTES {
                return Err(ProofUploadError::new(
                    ProofUploadErrorKind::Protocol,
                    "Proof upload response body exceeded its cap.",
                    false,
                ));
            }
            let start = body.len();
            body.resize(start + size, 0);
            reader.read_exact(&mut body[start..]).await.map_err(|_| {
                ProofUploadError::new(
                    ProofUploadErrorKind::Transport,
                    "Proof upload response body was truncated.",
                    true,
                )
            })?;
            let mut crlf = [0_u8; 2];
            reader.read_exact(&mut crlf).await.map_err(|_| {
                ProofUploadError::new(
                    ProofUploadErrorKind::Transport,
                    "Proof upload response body was truncated.",
                    true,
                )
            })?;
        }
    } else if let Some(length) = headers
        .get("content-length")
        .and_then(|value| value.parse::<usize>().ok())
    {
        if length > MAX_RESPONSE_BODY_BYTES {
            return Err(ProofUploadError::new(
                ProofUploadErrorKind::Protocol,
                "Proof upload response body exceeded its cap.",
                false,
            ));
        }
        body.resize(length, 0);
        reader.read_exact(&mut body).await.map_err(|_| {
            ProofUploadError::new(
                ProofUploadErrorKind::Transport,
                "Proof upload response body was truncated.",
                true,
            )
        })?;
    } else {
        let mut limited =
            reader.take(u64::try_from(MAX_RESPONSE_BODY_BYTES + 1).unwrap_or(u64::MAX));
        limited.read_to_end(&mut body).await.map_err(|_| {
            ProofUploadError::new(
                ProofUploadErrorKind::Transport,
                "Proof upload response could not be read.",
                true,
            )
        })?;
        if body.len() > MAX_RESPONSE_BODY_BYTES {
            return Err(ProofUploadError::new(
                ProofUploadErrorKind::Protocol,
                "Proof upload response body exceeded its cap.",
                false,
            ));
        }
    }
    Ok((status, body))
}

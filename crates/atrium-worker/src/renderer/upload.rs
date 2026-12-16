//! Lease-bound artifact upload interface for the worker renderer bridge.
//!
//! The server is the only durable artifact authority (P4-01 shared blob store). The worker
//! renderer bridge never writes server storage directly: it hands each verified/sanitized
//! artifact to a [`RenderArtifactUploader`] with the active lease credentials and waits for an
//! artifact reference. No upload is attempted after lease loss/cancellation and an uploader
//! failure is classified as infrastructure `artifact_io_failed`.

use std::collections::HashMap;
use std::fmt;
use std::fmt::Write as _;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::time::Duration;

use atrium_contracts::common::HEADER_ATRIUM_PROTOCOL;
use atrium_contracts::ids::{ArtifactId, CommandId, LeaseId, ProjectId, Sha256Hash};
use atrium_contracts::renderer::RenderArtifactKind;
use atrium_contracts::worker::{WORKER_PROTOCOL_VERSION, WorkerArtifactRef};
use serde::Deserialize;
use sha2::{Digest as _, Sha256};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use url::Url;

use crate::config::{SecretToken, WorkerConfig, worker_version};
use crate::net::{self, BoxedIo, ConnectError};

/// Request passed to an artifact uploader for one verified artifact file.
#[derive(Clone)]
pub struct RenderArtifactUploadRequest {
    /// Project owning the artifacts.
    pub project_id: ProjectId,
    /// Active command id (idempotency correlation).
    pub command_id: CommandId,
    /// Active lease id.
    pub lease_id: LeaseId,
    /// Active lease credential (never logged or placed in URLs by uploaders).
    pub lease_token: String,
    /// Validated relative output prefix from the command payload.
    pub output_prefix: String,
    /// Manifest-relative artifact path under the render output directory.
    pub artifact_path: String,
    /// Logical upload path (`<output_prefix>/<artifact_path>`).
    pub upload_path: String,
    /// Artifact kind.
    pub kind: RenderArtifactKind,
    /// Lowercase MIME type.
    pub mime: String,
    /// Verified `sha256:<64 lower hex>` content hash.
    pub sha256: String,
    /// Verified byte size.
    pub size_bytes: u64,
    /// Optional owning variant id.
    pub variant_id: Option<String>,
    /// Workspace-local file path (valid only while the render outcome is alive).
    pub file_path: PathBuf,
}

impl fmt::Debug for RenderArtifactUploadRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RenderArtifactUploadRequest")
            .field("project_id", &self.project_id)
            .field("command_id", &self.command_id)
            .field("lease_id", &self.lease_id)
            .field("lease_token", &"[REDACTED]")
            .field("output_prefix", &self.output_prefix)
            .field("artifact_path", &self.artifact_path)
            .field("upload_path", &self.upload_path)
            .field("kind", &self.kind)
            .field("mime", &self.mime)
            .field("sha256", &self.sha256)
            .field("size_bytes", &self.size_bytes)
            .field("variant_id", &self.variant_id)
            .field("file_path", &"[WORKDIR]")
            .finish()
    }
}

/// Successful upload receipt with the artifact reference reported in the command result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadedRenderArtifact {
    /// Server artifact metadata id when persisted.
    pub artifact_id: Option<ArtifactId>,
    /// Worker artifact reference for the result envelope.
    pub artifact: WorkerArtifactRef,
}

/// Fixed, secret-free upload failure returned by an uploader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactUploadError {
    /// Bounded safe message (no secrets/host paths).
    pub message: String,
    /// Advisory retryability.
    pub retryable: bool,
}

impl ArtifactUploadError {
    /// Creates a fixed upload error.
    #[must_use]
    pub fn new(message: impl Into<String>, retryable: bool) -> Self {
        Self {
            message: atrium_core::redaction::bound_text(&message.into(), 500),
            retryable,
        }
    }
}

/// Boxed future returned by [`RenderArtifactUploader::upload_artifact`].
pub type ArtifactUploadFuture<'a> =
    Pin<Box<dyn Future<Output = Result<UploadedRenderArtifact, ArtifactUploadError>> + Send + 'a>>;

/// Lease-bound artifact uploader callback implemented by the P4-01 worker ingestion transport.
pub trait RenderArtifactUploader: Send + Sync + 'static {
    /// Uploads one artifact file under the active lease and returns its artifact reference.
    fn upload_artifact(&self, request: RenderArtifactUploadRequest) -> ArtifactUploadFuture<'_>;
}

/// Fail-closed uploader used when no explicit transport/configuration is wired (tests/embedding).
///
/// It never pretends an upload succeeded and never stores artifacts locally on the worker.
#[derive(Debug, Clone, Copy, Default)]
pub struct UnconfiguredRenderArtifactUploader;

impl RenderArtifactUploader for UnconfiguredRenderArtifactUploader {
    fn upload_artifact(&self, request: RenderArtifactUploadRequest) -> ArtifactUploadFuture<'_> {
        Box::pin(async move {
            let _ = request;
            Err(ArtifactUploadError::new(
                "Worker artifact upload transport is not configured.",
                false,
            ))
        })
    }
}

/// Default connect timeout for worker artifact uploads.
pub const DEFAULT_ARTIFACT_UPLOAD_CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// Default per-upload request timeout for worker artifact uploads.
pub const DEFAULT_ARTIFACT_UPLOAD_REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_HEADER_LINE_BYTES: usize = 16 * 1024;
const MAX_RESPONSE_HEADER_BYTES: usize = 64 * 1024;
const MAX_RESPONSE_BODY_BYTES: usize = 1024 * 1024;
const STREAM_CHUNK_BYTES: usize = 64 * 1024;
const PATH_WORKER_ARTIFACTS: &str = "/api/v1/worker/artifacts";

/// Endpoint parsed and validated for the worker artifact upload route.
#[derive(Debug, Clone, PartialEq, Eq)]
struct UploadEndpoint {
    host: String,
    port: u16,
    tls: bool,
    target: String,
}

impl UploadEndpoint {
    fn parse(raw: &str) -> Result<Self, ArtifactUploadError> {
        let parsed = Url::parse(raw)
            .map_err(|_| ArtifactUploadError::new("Worker server URL is invalid.", false))?;
        let tls = match parsed.scheme() {
            "http" => false,
            "https" => true,
            _ => {
                return Err(ArtifactUploadError::new(
                    "Worker artifact upload requires an http:// or https:// server URL.",
                    false,
                ));
            }
        };
        if !parsed.username().is_empty()
            || parsed.password().is_some()
            || parsed.query().is_some()
            || parsed.fragment().is_some()
        {
            return Err(ArtifactUploadError::new(
                "Worker server URL must not contain credentials, query or fragment.",
                false,
            ));
        }
        let Some(host) = parsed.host_str() else {
            return Err(ArtifactUploadError::new(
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
            return Err(ArtifactUploadError::new(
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
            target: format!("{base_path}{PATH_WORKER_ARTIFACTS}"),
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

/// Lease-bound HTTP multipart uploader for `POST /api/v1/worker/artifacts`.
///
/// Uploads stream the verified artifact file in bounded chunks using the worker agent token and
/// active lease credentials. Tokens and lease values are never logged or embedded in URLs; all
/// failures map to fixed, secret-free [`ArtifactUploadError`] messages.
pub struct HttpRenderArtifactUploader {
    endpoint: UploadEndpoint,
    token: SecretToken,
    connect_timeout: Duration,
    request_timeout: Duration,
}

impl fmt::Debug for HttpRenderArtifactUploader {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("HttpRenderArtifactUploader")
            .field("host", &self.endpoint.host)
            .field("port", &self.endpoint.port)
            .field("tls", &self.endpoint.tls)
            .field("token", &"[REDACTED]")
            .field("connect_timeout", &self.connect_timeout)
            .field("request_timeout", &self.request_timeout)
            .finish()
    }
}

impl HttpRenderArtifactUploader {
    /// Builds the uploader from validated worker configuration.
    ///
    /// # Errors
    ///
    /// Returns a fixed [`ArtifactUploadError`] when the configured server URL is not a valid
    /// `http://`/`https://` base URL.
    pub fn from_config(config: &WorkerConfig) -> Result<Self, ArtifactUploadError> {
        Self::from_url_and_token(config.server_url(), config.token().clone())
    }

    /// Builds the uploader from an explicit server URL and worker agent token.
    ///
    /// # Errors
    ///
    /// Returns a fixed [`ArtifactUploadError`] when the server URL is invalid.
    pub fn from_url_and_token(
        server_url: &str,
        token: SecretToken,
    ) -> Result<Self, ArtifactUploadError> {
        Ok(Self {
            endpoint: UploadEndpoint::parse(server_url)?,
            token,
            connect_timeout: DEFAULT_ARTIFACT_UPLOAD_CONNECT_TIMEOUT,
            request_timeout: DEFAULT_ARTIFACT_UPLOAD_REQUEST_TIMEOUT,
        })
    }

    /// Overrides connect/request timeouts (tests/embedding).
    #[must_use]
    pub const fn with_timeouts(
        mut self,
        connect_timeout: Duration,
        request_timeout: Duration,
    ) -> Self {
        self.connect_timeout = connect_timeout;
        self.request_timeout = request_timeout;
        self
    }
}

impl RenderArtifactUploader for HttpRenderArtifactUploader {
    fn upload_artifact(&self, request: RenderArtifactUploadRequest) -> ArtifactUploadFuture<'_> {
        Box::pin(async move { self.upload_inner(&request).await })
    }
}

impl HttpRenderArtifactUploader {
    #[allow(clippy::too_many_lines)]
    async fn upload_inner(
        &self,
        request: &RenderArtifactUploadRequest,
    ) -> Result<UploadedRenderArtifact, ArtifactUploadError> {
        let expected_hash = Sha256Hash::parse(&request.sha256)
            .map_err(|_| ArtifactUploadError::new("Render artifact hash is invalid.", false))?;
        verify_local_file(&request.file_path, request.size_bytes, &request.sha256).await?;
        let filename = safe_upload_filename(&request.artifact_path);
        let kind = super::artifact_kind_wire(request.kind);
        let boundary = format!(
            "atrium-artifact-{}-{}",
            request.command_id, request.lease_id
        );
        let mut preamble = Vec::new();
        for (name, value) in [
            ("command_id", request.command_id.to_string()),
            ("lease_id", request.lease_id.to_string()),
            ("lease_token", request.lease_token.clone()),
            ("kind", kind.to_owned()),
        ] {
            if value.contains(['\r', '\n', '\0']) {
                return Err(ArtifactUploadError::new(
                    "Render artifact upload field data is invalid.",
                    false,
                ));
            }
            preamble.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
            preamble.extend_from_slice(
                format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
            );
            preamble.extend_from_slice(value.as_bytes());
            preamble.extend_from_slice(b"\r\n");
        }
        let file_header = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{}\"\r\nContent-Type: {}\r\n\r\n",
            filename.replace(['"', '\r', '\n'], "_"),
            request.mime.replace(['\r', '\n'], "")
        );
        let closing = format!("--{boundary}--\r\n");
        let content_length = preamble
            .len()
            .saturating_add(file_header.len())
            .saturating_add(usize::try_from(request.size_bytes).unwrap_or(usize::MAX))
            .saturating_add(2)
            .saturating_add(closing.len());
        let mut head = String::new();
        let _ = write!(head, "POST {} HTTP/1.1\r\n", self.endpoint.target);
        let _ = write!(head, "Host: {}\r\n", self.endpoint.host_header());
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
        let _ = write!(
            head,
            "Content-Type: multipart/form-data; boundary={boundary}\r\n"
        );
        let _ = write!(head, "Content-Length: {content_length}\r\n");
        head.push_str("Connection: close\r\n\r\n");

        let stream = net::connect(
            &self.endpoint.host,
            self.endpoint.port,
            self.endpoint.tls,
            self.connect_timeout.min(self.request_timeout),
        )
        .await
        .map_err(|error| match error {
            ConnectError::Timeout => {
                ArtifactUploadError::new("Render artifact upload connection timed out.", true)
            }
            ConnectError::Tls | ConnectError::InvalidHost => {
                ArtifactUploadError::new("Render artifact upload TLS connection failed.", false)
            }
            ConnectError::Connect => ArtifactUploadError::new(
                "Render artifact upload could not connect to the server.",
                true,
            ),
        })?;
        let exchange = async {
            let mut stream = stream;
            stream.write_all(head.as_bytes()).await.map_err(|_| {
                ArtifactUploadError::new(
                    "Render artifact upload failed while writing the request.",
                    true,
                )
            })?;
            stream.write_all(&preamble).await.map_err(|_| {
                ArtifactUploadError::new(
                    "Render artifact upload failed while writing the request.",
                    true,
                )
            })?;
            stream
                .write_all(file_header.as_bytes())
                .await
                .map_err(|_| {
                    ArtifactUploadError::new(
                        "Render artifact upload failed while writing the request.",
                        true,
                    )
                })?;
            let mut file = tokio::fs::File::open(&request.file_path)
                .await
                .map_err(|_| {
                    ArtifactUploadError::new("Render artifact file could not be read.", false)
                })?;
            let mut buffer = vec![0_u8; STREAM_CHUNK_BYTES];
            let mut written = 0u64;
            loop {
                let read = file.read(&mut buffer).await.map_err(|_| {
                    ArtifactUploadError::new("Render artifact file could not be read.", false)
                })?;
                if read == 0 {
                    break;
                }
                written = written.saturating_add(u64::try_from(read).unwrap_or(u64::MAX));
                if written > request.size_bytes {
                    return Err(ArtifactUploadError::new(
                        "Render artifact size changed before upload.",
                        false,
                    ));
                }
                stream.write_all(&buffer[..read]).await.map_err(|_| {
                    ArtifactUploadError::new(
                        "Render artifact upload failed while writing the request.",
                        true,
                    )
                })?;
            }
            if written != request.size_bytes {
                return Err(ArtifactUploadError::new(
                    "Render artifact size changed before upload.",
                    false,
                ));
            }
            stream.write_all(b"\r\n").await.map_err(|_| {
                ArtifactUploadError::new(
                    "Render artifact upload failed while writing the request.",
                    true,
                )
            })?;
            stream.write_all(closing.as_bytes()).await.map_err(|_| {
                ArtifactUploadError::new(
                    "Render artifact upload failed while writing the request.",
                    true,
                )
            })?;
            stream.flush().await.map_err(|_| {
                ArtifactUploadError::new(
                    "Render artifact upload failed while flushing the request.",
                    true,
                )
            })?;
            let (status, body) = read_http_response(stream).await?;
            map_artifact_response(status, &body, request, kind, &expected_hash)
        };
        tokio::time::timeout(self.request_timeout, exchange)
            .await
            .map_err(|_| {
                ArtifactUploadError::new("Render artifact upload request timed out.", true)
            })?
    }
}

async fn verify_local_file(
    path: &std::path::Path,
    expected_size: u64,
    expected_sha256: &str,
) -> Result<(), ArtifactUploadError> {
    let metadata = tokio::fs::metadata(path)
        .await
        .map_err(|_| ArtifactUploadError::new("Render artifact file could not be read.", false))?;
    if !metadata.is_file() || metadata.len() != expected_size {
        return Err(ArtifactUploadError::new(
            "Render artifact size changed before upload.",
            false,
        ));
    }
    let mut file = tokio::fs::File::open(path)
        .await
        .map_err(|_| ArtifactUploadError::new("Render artifact file could not be read.", false))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; STREAM_CHUNK_BYTES];
    let mut total = 0u64;
    loop {
        let read = file.read(&mut buffer).await.map_err(|_| {
            ArtifactUploadError::new("Render artifact file could not be read.", false)
        })?;
        if read == 0 {
            break;
        }
        total = total.saturating_add(u64::try_from(read).unwrap_or(u64::MAX));
        if total > expected_size {
            return Err(ArtifactUploadError::new(
                "Render artifact size changed before upload.",
                false,
            ));
        }
        hasher.update(&buffer[..read]);
    }
    if total != expected_size {
        return Err(ArtifactUploadError::new(
            "Render artifact size changed before upload.",
            false,
        ));
    }
    let digest = hasher.finalize();
    let mut actual = String::with_capacity(7 + 64);
    actual.push_str("sha256:");
    for byte in digest {
        let _ = write!(actual, "{byte:02x}");
    }
    if actual != expected_sha256 {
        return Err(ArtifactUploadError::new(
            "Render artifact content changed before upload.",
            false,
        ));
    }
    Ok(())
}

const WINDOWS_RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

fn safe_upload_filename(artifact_path: &str) -> String {
    let base = artifact_path.rsplit('/').next().unwrap_or("artifact.bin");
    let mut cleaned: String = base
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_' | '+' | ' ')
            {
                character
            } else {
                '_'
            }
        })
        .collect();
    while cleaned.contains("..") {
        cleaned = cleaned.replace("..", "_");
    }
    let trimmed = cleaned.trim_matches(['.', ' ']);
    let shortened: String = trimmed.chars().take(200).collect();
    let mut result = shortened.trim_end_matches(['.', ' ']).to_owned();
    if result.is_empty() {
        "artifact.bin".clone_into(&mut result);
    }
    let stem = result
        .split('.')
        .next()
        .unwrap_or(&result)
        .trim()
        .to_ascii_uppercase();
    if WINDOWS_RESERVED_NAMES.contains(&stem.as_str()) {
        result.insert_str(0, "artifact-");
    }
    result
}

#[derive(Debug, Deserialize)]
struct ArtifactUploadResponse {
    id: ArtifactId,
    sha256: Sha256Hash,
    size_bytes: u64,
}

fn parse_error_code(body: &[u8]) -> Option<String> {
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    value
        .get("error")
        .and_then(|error| error.get("code"))
        .and_then(serde_json::Value::as_str)
        .map(ToOwned::to_owned)
}

fn map_artifact_response(
    status: u16,
    body: &[u8],
    request: &RenderArtifactUploadRequest,
    kind: &str,
    expected_hash: &Sha256Hash,
) -> Result<UploadedRenderArtifact, ArtifactUploadError> {
    match status {
        200..=299 => {
            let parsed: ArtifactUploadResponse = serde_json::from_slice(body).map_err(|_| {
                ArtifactUploadError::new(
                    "Render artifact upload response could not be decoded.",
                    false,
                )
            })?;
            if parsed.sha256.as_str() != expected_hash.as_str()
                || parsed.size_bytes != request.size_bytes
            {
                return Err(ArtifactUploadError::new(
                    "Artifact upload receipt does not match the verified artifact.",
                    false,
                ));
            }
            Ok(UploadedRenderArtifact {
                artifact_id: Some(parsed.id),
                artifact: WorkerArtifactRef {
                    kind: kind.to_owned(),
                    path: request.upload_path.clone(),
                    sha256: expected_hash.clone(),
                    size_bytes: request.size_bytes,
                    mime: request.mime.clone(),
                },
            })
        }
        409 => {
            if parse_error_code(body).as_deref() == Some("lease_lost") {
                Err(ArtifactUploadError::new(
                    "Render artifact upload lease is no longer active.",
                    false,
                ))
            } else {
                Err(ArtifactUploadError::new(
                    "Render artifact upload conflicted with server state.",
                    false,
                ))
            }
        }
        401 | 403 => Err(ArtifactUploadError::new(
            "Render artifact upload was not authorized.",
            false,
        )),
        429 => Err(ArtifactUploadError::new(
            "Render artifact upload was rate limited by the server.",
            true,
        )),
        400 | 404 | 413 | 415 | 422 => Err(ArtifactUploadError::new(
            "Render artifact upload was rejected by the server.",
            false,
        )),
        500..=599 => Err(ArtifactUploadError::new(
            "Render artifact upload failed with a server error.",
            true,
        )),
        _ => Err(ArtifactUploadError::new(
            "Render artifact upload returned an unexpected response status.",
            false,
        )),
    }
}

async fn read_line_bounded(
    reader: &mut BufReader<BoxedIo>,
    max_bytes: usize,
) -> Result<Vec<u8>, ArtifactUploadError> {
    let mut line = Vec::new();
    loop {
        let available = reader.fill_buf().await.map_err(|_| {
            ArtifactUploadError::new("Render artifact upload response could not be read.", true)
        })?;
        if available.is_empty() {
            break;
        }
        let (consume, done) = match available.iter().position(|byte| *byte == b'\n') {
            Some(index) => (index + 1, true),
            None => (available.len(), false),
        };
        if line.len().saturating_add(consume) > max_bytes {
            return Err(ArtifactUploadError::new(
                "Render artifact upload response header exceeded its cap.",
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

#[allow(clippy::too_many_lines)]
async fn read_http_response(stream: BoxedIo) -> Result<(u16, Vec<u8>), ArtifactUploadError> {
    let mut reader = BufReader::new(stream);
    let mut header_bytes = 0usize;
    let (status, headers) = loop {
        let line = read_line_bounded(&mut reader, MAX_HEADER_LINE_BYTES).await?;
        header_bytes = header_bytes.saturating_add(line.len());
        if header_bytes > MAX_RESPONSE_HEADER_BYTES {
            return Err(ArtifactUploadError::new(
                "Render artifact upload response headers exceeded their cap.",
                false,
            ));
        }
        if line.is_empty() {
            return Err(ArtifactUploadError::new(
                "Render artifact upload connection closed before a response.",
                true,
            ));
        }
        let text = String::from_utf8_lossy(&line);
        let status = text
            .split_whitespace()
            .nth(1)
            .and_then(|value| value.parse::<u16>().ok())
            .ok_or_else(|| {
                ArtifactUploadError::new(
                    "Render artifact upload response status line was malformed.",
                    false,
                )
            })?;
        let mut headers = HashMap::new();
        loop {
            let line = read_line_bounded(&mut reader, MAX_HEADER_LINE_BYTES).await?;
            header_bytes = header_bytes.saturating_add(line.len());
            if header_bytes > MAX_RESPONSE_HEADER_BYTES {
                return Err(ArtifactUploadError::new(
                    "Render artifact upload response headers exceeded their cap.",
                    false,
                ));
            }
            if line == b"\r\n" || line == b"\n" {
                break;
            }
            if line.is_empty() {
                return Err(ArtifactUploadError::new(
                    "Render artifact upload connection closed during response headers.",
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
    if status == 204 || status == 304 {
        return Ok((status, body));
    }
    let chunked = headers.get("transfer-encoding").is_some_and(|value| {
        value
            .split(',')
            .any(|part| part.trim().eq_ignore_ascii_case("chunked"))
    });
    if chunked {
        loop {
            let line = read_line_bounded(&mut reader, MAX_HEADER_LINE_BYTES).await?;
            let text = String::from_utf8_lossy(&line);
            let size_text = text.trim().split(';').next().unwrap_or_default().trim();
            let size = usize::from_str_radix(size_text, 16).map_err(|_| {
                ArtifactUploadError::new(
                    "Render artifact upload chunked response was malformed.",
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
                return Err(ArtifactUploadError::new(
                    "Render artifact upload response body exceeded its cap.",
                    false,
                ));
            }
            let start = body.len();
            body.resize(start + size, 0);
            reader.read_exact(&mut body[start..]).await.map_err(|_| {
                ArtifactUploadError::new(
                    "Render artifact upload response body was truncated.",
                    true,
                )
            })?;
            let mut crlf = [0_u8; 2];
            reader.read_exact(&mut crlf).await.map_err(|_| {
                ArtifactUploadError::new(
                    "Render artifact upload response body was truncated.",
                    true,
                )
            })?;
        }
    } else if let Some(length) = headers
        .get("content-length")
        .and_then(|value| value.parse::<usize>().ok())
    {
        if length > MAX_RESPONSE_BODY_BYTES {
            return Err(ArtifactUploadError::new(
                "Render artifact upload response body exceeded its cap.",
                false,
            ));
        }
        body.resize(length, 0);
        reader.read_exact(&mut body).await.map_err(|_| {
            ArtifactUploadError::new("Render artifact upload response body was truncated.", true)
        })?;
    } else {
        let mut limited =
            reader.take(u64::try_from(MAX_RESPONSE_BODY_BYTES + 1).unwrap_or(u64::MAX));
        limited.read_to_end(&mut body).await.map_err(|_| {
            ArtifactUploadError::new("Render artifact upload response could not be read.", true)
        })?;
        if body.len() > MAX_RESPONSE_BODY_BYTES {
            return Err(ArtifactUploadError::new(
                "Render artifact upload response body exceeded its cap.",
                false,
            ));
        }
    }
    Ok((status, body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_debug_redacts_lease_token_and_host_path() {
        let request = RenderArtifactUploadRequest {
            project_id: ProjectId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00").unwrap(),
            command_id: CommandId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10").unwrap(),
            lease_id: LeaseId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e11").unwrap(),
            lease_token: "TEST_LeaseSecret_123".to_owned(),
            output_prefix: "out".to_owned(),
            artifact_path: "variants/desktop/index.html".to_owned(),
            upload_path: "out/variants/desktop/index.html".to_owned(),
            kind: RenderArtifactKind::PreviewHtml,
            mime: "text/html".to_owned(),
            sha256: "sha256:0000000000000000000000000000000000000000000000000000000000000000"
                .to_owned(),
            size_bytes: 10,
            variant_id: Some("desktop".to_owned()),
            file_path: PathBuf::from("/home/eriki/secret/render/out/variants/desktop/index.html"),
        };
        let debug = format!("{request:?}");
        assert!(!debug.contains("TEST_LeaseSecret_123"));
        assert!(!debug.contains("/home/eriki/secret"));
        assert!(debug.contains("[REDACTED]"));
        assert!(debug.contains("[WORKDIR]"));
    }

    fn test_request(file_path: PathBuf, content: &[u8]) -> RenderArtifactUploadRequest {
        let mut hash = Sha256::new();
        hash.update(content);
        let mut sha = String::from("sha256:");
        for byte in hash.finalize() {
            let _ = write!(sha, "{byte:02x}");
        }
        RenderArtifactUploadRequest {
            project_id: ProjectId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00").unwrap(),
            command_id: CommandId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10").unwrap(),
            lease_id: LeaseId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e11").unwrap(),
            lease_token: "TEST_LeaseSecret_123".to_owned(),
            output_prefix: "out".to_owned(),
            artifact_path: "variants/desktop/index.html".to_owned(),
            upload_path: "out/variants/desktop/index.html".to_owned(),
            kind: RenderArtifactKind::PreviewHtml,
            mime: "text/html".to_owned(),
            sha256: sha,
            size_bytes: u64::try_from(content.len()).unwrap(),
            variant_id: Some("desktop".to_owned()),
            file_path,
        }
    }

    struct CapturedRequest {
        head: String,
        body: Vec<u8>,
    }

    async fn serve_once(
        status: u16,
        response_body: &'static str,
    ) -> (
        std::net::SocketAddr,
        tokio::task::JoinHandle<CapturedRequest>,
    ) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr");
        let handle = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept");
            let mut buffer = Vec::new();
            let mut chunk = [0u8; 4096];
            let head_end = loop {
                let read = stream.read(&mut chunk).await.expect("read");
                assert!(read != 0, "connection closed before headers");
                buffer.extend_from_slice(&chunk[..read]);
                if let Some(index) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
                    break index + 4;
                }
            };
            let head = String::from_utf8_lossy(&buffer[..head_end]).into_owned();
            let content_length = head
                .lines()
                .find_map(|line| {
                    line.split_once(':')
                        .filter(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                        .and_then(|(_, value)| value.trim().parse::<usize>().ok())
                })
                .unwrap_or(0);
            let mut body = buffer[head_end..].to_vec();
            while body.len() < content_length {
                let read = stream.read(&mut chunk).await.expect("read body");
                if read == 0 {
                    break;
                }
                body.extend_from_slice(&chunk[..read]);
            }
            let response = format!(
                "HTTP/1.1 {status} Status\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response_body}",
                response_body.len()
            );
            stream
                .write_all(response.as_bytes())
                .await
                .expect("write response");
            let _ = stream.flush().await;
            CapturedRequest { head, body }
        });
        (addr, handle)
    }

    #[tokio::test]
    async fn http_uploader_posts_multipart_with_lease_credentials_and_returns_receipt() {
        let dir = std::env::temp_dir().join(format!(
            "atrium-upload-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |value| value.as_nanos())
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let file = dir.join("index.html");
        let content = b"<html>render artifact</html>";
        std::fs::write(&file, content).expect("write artifact");
        let request = test_request(file.clone(), content);
        let response = format!(
            r#"{{"id":"0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e22","sha256":"{}","size_bytes":{},"mime":"text/html","kind":"preview_html"}}"#,
            request.sha256, request.size_bytes
        );
        let response: &'static str = Box::leak(response.into_boxed_str());
        let (addr, server) = serve_once(201, response).await;
        let uploader = HttpRenderArtifactUploader::from_url_and_token(
            &format!("http://{addr}"),
            SecretToken::new("atr_agt_TEST_worker_token_123"),
        )
        .expect("uploader");
        let debug = format!("{uploader:?}");
        assert!(!debug.contains("atr_agt_TEST_worker_token_123"));
        assert!(debug.contains("[REDACTED]"));
        let receipt = uploader
            .upload_artifact(request.clone())
            .await
            .expect("upload");
        assert_eq!(
            receipt.artifact_id.expect("artifact id").to_string(),
            "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e22"
        );
        assert_eq!(receipt.artifact.kind, "preview_html");
        assert_eq!(receipt.artifact.path, request.upload_path);
        assert_eq!(receipt.artifact.sha256.as_str(), request.sha256);
        assert_eq!(receipt.artifact.size_bytes, request.size_bytes);
        let captured = server.await.expect("server");
        assert!(
            captured
                .head
                .starts_with("POST /api/v1/worker/artifacts HTTP/1.1")
        );
        assert!(
            captured
                .head
                .to_ascii_lowercase()
                .contains("authorization: bearer atr_agt_test_worker_token_123")
        );
        assert!(
            captured
                .head
                .to_ascii_lowercase()
                .contains("atrium-protocol: 1")
        );
        assert!(
            captured
                .head
                .to_ascii_lowercase()
                .contains("content-type: multipart/form-data; boundary=")
        );
        let body = String::from_utf8_lossy(&captured.body);
        assert!(body.contains("name=\"command_id\""));
        assert!(body.contains(&request.command_id.to_string()));
        assert!(body.contains("name=\"lease_id\""));
        assert!(body.contains(&request.lease_id.to_string()));
        assert!(body.contains("name=\"lease_token\""));
        assert!(body.contains("TEST_LeaseSecret_123"));
        assert!(body.contains("name=\"kind\""));
        assert!(body.contains("preview_html"));
        assert!(body.contains("name=\"file\"; filename=\"index.html\""));
        assert!(body.contains("<html>render artifact</html>"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn http_uploader_maps_lease_auth_rate_limit_server_errors_safely() {
        let dir = std::env::temp_dir().join(format!(
            "atrium-upload-errors-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |value| value.as_nanos())
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let file = dir.join("index.html");
        let content = b"artifact";
        std::fs::write(&file, content).expect("write artifact");
        let cases = [
            (
                409,
                r#"{"error":{"code":"lease_lost","message":"secret TEST_LeaseSecret_123"}}"#,
                false,
                "lease",
            ),
            (
                401,
                r#"{"error":{"code":"unauthenticated","message":"no"}}"#,
                false,
                "authorized",
            ),
            (
                429,
                r#"{"error":{"code":"rate_limited","message":"slow"}}"#,
                true,
                "rate",
            ),
            (
                500,
                r#"{"error":{"code":"internal_error","message":"boom"}}"#,
                true,
                "server error",
            ),
            (
                422,
                r#"{"error":{"code":"validation_failed","message":"bad"}}"#,
                false,
                "rejected",
            ),
        ];
        for (status, body, retryable, needle) in cases {
            let (addr, server) = serve_once(status, body).await;
            let uploader = HttpRenderArtifactUploader::from_url_and_token(
                &format!("http://{addr}"),
                SecretToken::new("atr_agt_TEST_worker_token_123"),
            )
            .expect("uploader");
            let error = uploader
                .upload_artifact(test_request(file.clone(), content))
                .await
                .expect_err("upload fails");
            assert_eq!(error.retryable, retryable, "status {status}");
            assert!(error.message.to_ascii_lowercase().contains(needle));
            assert!(!error.message.contains("TEST_LeaseSecret_123"));
            assert!(!error.message.contains("atr_agt_TEST_worker_token_123"));
            let _ = server.await;
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn http_uploader_validates_urls_and_local_content_before_upload() {
        for url in [
            "ftp://127.0.0.1:8080",
            "http://user:secret@127.0.0.1:8080",
            "https://example.test?x=1",
            "not-a-url",
        ] {
            assert!(
                HttpRenderArtifactUploader::from_url_and_token(
                    url,
                    SecretToken::new("atr_agt_TEST_token")
                )
                .is_err(),
                "expected URL rejection: {url:?}"
            );
        }
        let https = HttpRenderArtifactUploader::from_url_and_token(
            "https://atrium.example.test",
            SecretToken::new("atr_agt_TEST_token"),
        )
        .expect("https uploader");
        assert!(https.endpoint.tls);
        assert_eq!(https.endpoint.port, 443);

        let dir = std::env::temp_dir().join(format!(
            "atrium-upload-verify-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |value| value.as_nanos())
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let file = dir.join("index.html");
        std::fs::write(&file, b"changed").expect("write");
        let mut request = test_request(file.clone(), b"original");
        let uploader = HttpRenderArtifactUploader::from_url_and_token(
            "http://127.0.0.1:1",
            SecretToken::new("atr_agt_TEST_token"),
        )
        .expect("uploader");
        let error = uploader
            .upload_artifact(request.clone())
            .await
            .expect_err("size mismatch");
        assert!(!error.retryable);
        assert!(error.message.contains("size changed"));
        std::fs::write(&file, b"original").expect("restore size");
        request.sha256 =
            "sha256:ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff".to_owned();
        let error = uploader
            .upload_artifact(request)
            .await
            .expect_err("hash mismatch");
        assert!(!error.retryable);
        assert!(error.message.contains("content changed"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn upload_filename_is_sanitized_for_server_validation() {
        assert_eq!(
            safe_upload_filename("variants/desktop/index.html"),
            "index.html"
        );
        assert_eq!(safe_upload_filename("out/../CON"), "artifact-CON");
        assert_eq!(safe_upload_filename(".hidden"), "hidden");
        assert_eq!(safe_upload_filename(""), "artifact.bin");
    }

    #[tokio::test]
    async fn unconfigured_uploader_fails_closed() {
        let uploader = UnconfiguredRenderArtifactUploader;
        let request = RenderArtifactUploadRequest {
            project_id: ProjectId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00").unwrap(),
            command_id: CommandId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10").unwrap(),
            lease_id: LeaseId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e11").unwrap(),
            lease_token: "TEST_LeaseSecret_123".to_owned(),
            output_prefix: "out".to_owned(),
            artifact_path: "variants/desktop/index.html".to_owned(),
            upload_path: "out/variants/desktop/index.html".to_owned(),
            kind: RenderArtifactKind::PreviewHtml,
            mime: "text/html".to_owned(),
            sha256: "sha256:0000000000000000000000000000000000000000000000000000000000000000"
                .to_owned(),
            size_bytes: 10,
            variant_id: Some("desktop".to_owned()),
            file_path: PathBuf::from("index.html"),
        };
        let error = uploader.upload_artifact(request).await.unwrap_err();
        assert!(error.message.contains("not configured"));
        assert!(!error.retryable);
    }
}

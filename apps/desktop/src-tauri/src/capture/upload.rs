//! Authenticated multipart capture upload and intake JSON actions.
//!
//! The WebView sends already-built metadata JSON + base64 media/trace parts and an
//! Idempotency-Key; Rust validates ids/sizes/MIME magic, redacts metadata/trace once more,
//! streams a bounded multipart body through the P6-01 keyring credential transport (never
//! exposing tokens to JS), and parses typed contract error envelopes (401/403/404/409/413/429).

use std::time::Duration;

use futures_util::StreamExt;
use reqwest::header::{ACCEPT, CONTENT_TYPE};
use reqwest::Method;
use serde::Deserialize;
use serde_json::Value;
use tauri::AppHandle;
use uuid::Uuid;

use super::base64;
use super::error::{CaptureCommandError, CaptureResult};
use super::limits::{
    MAX_CAPTURE_RESPONSE_BYTES, MAX_IDEMPOTENCY_KEY_LEN, MAX_IMAGE_BYTES, MAX_INTAKE_BODY_BYTES,
    MAX_METADATA_PART_BYTES, MAX_TRACE_BYTES, MAX_VIDEO_BYTES,
};
use super::redaction::redact_json_value;
use crate::api::{auth_headers, error_from_response};
use crate::auth::{Profile, StoredCredential};
use crate::identity::AccountScope;
use crate::security::resolve_api_url;
use crate::BackendState;

const UPLOAD_TIMEOUT: Duration = Duration::from_secs(180);
const INTAKE_TIMEOUT: Duration = Duration::from_secs(60);

/// Request from the WebView capture upload adapter.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UploadRequest {
    pub project_id: String,
    #[serde(default)]
    pub task_id: Option<String>,
    pub idempotency_key: String,
    pub metadata: Value,
    pub media_base64: String,
    pub media_mime: String,
    #[serde(default)]
    pub media_filename: Option<String>,
    #[serde(default)]
    pub trace_base64: Option<String>,
    #[serde(default)]
    pub trace_mime: Option<String>,
    #[serde(default)]
    pub trace_filename: Option<String>,
}

/// Validated multipart upload ready for the authenticated transport.
#[derive(Debug, Clone)]
pub struct UploadEnvelope {
    pub path: String,
    pub idempotency_key: String,
    pub content_type: String,
    pub body: Vec<u8>,
    pub metadata_json: String,
    pub media_size: usize,
    pub(super) media_sha256: String,
    pub(super) trace_sha256: Option<String>,
    pub trace_size: Option<usize>,
    expected: UploadTarget,
}

#[derive(Debug, Clone)]
struct UploadTarget {
    project_id: String,
    task_id: Option<String>,
    kind: String,
    mime: String,
}

pub(super) struct VerifiedUpload {
    pub body: Value,
    pub receipt: Value,
}

fn server_id(value: &Value) -> bool {
    value.as_str().is_some_and(|s| {
        Uuid::parse_str(s).is_ok_and(|id| {
            id.get_version_num() == 7
                && id.get_variant() == uuid::Variant::RFC4122
                && id.to_string() == s
        })
    })
}

fn submission_timestamp(value: &Value) -> bool {
    use time::{format_description::well_known::Rfc3339, OffsetDateTime};
    value.as_str().is_some_and(|s| {
        s.len() == 24
            && s.ends_with('Z')
            && s.as_bytes()[19] == b'.'
            && OffsetDateTime::parse(s, &Rfc3339).is_ok_and(|time| {
                u64::try_from(time.unix_timestamp_nanos() / 1_000_000)
                    .is_ok_and(|ms| super::format_unix_ms_rfc3339(ms) == s)
            })
    })
}

impl UploadEnvelope {
    // A successful HTTP status alone cannot authorize an intake action. Check
    // both server records against the owner and the bytes sent by this command.
    fn verify_response(&self, owner: &AccountScope, body: Value) -> CaptureResult<VerifiedUpload> {
        let capture = &body["capture"];
        let round = &body["round"];
        let media = &capture["media"];
        let matches_target = |record: &Value| {
            record["project_id"] == self.expected.project_id
                && record
                    .get("task_id")
                    .is_some_and(|id| match self.expected.task_id.as_deref() {
                        Some(task) => id == task,
                        None => id.is_null(),
                    })
                && record["created_by"]["kind"] == "user"
                && record["created_by"]["id"] == owner.account_id
                && record["status"] == "submitted"
        };
        let receipt = serde_json::json!({
            "capture_id": capture["id"],
            "round_id": round["id"],
            "round_number": round["round_number"],
            "submitted_at": round["submitted_at"],
        });
        if !server_id(&capture["id"])
            || !server_id(&round["id"])
            || !matches_target(capture)
            || !matches_target(round)
            || capture["round_id"] != round["id"]
            || round["capture_id"] != capture["id"]
            || round["round_number"]
                .as_u64()
                .is_none_or(|n| n == 0 || n > u64::from(u32::MAX))
            || capture["round_number"] != round["round_number"]
            || !submission_timestamp(&round["submitted_at"])
            || capture["source"] != "desktop"
            || capture["kind"] != self.expected.kind
            || media["mime"] != self.expected.mime
            || media["size_bytes"].as_u64() != Some(self.media_size as u64)
            || media["sha256"] != format!("sha256:{}", self.media_sha256)
            || ["capture_id", "round_id", "round_number", "submitted_at"]
                .iter()
                .any(|&field| {
                    body.get(field)
                        .is_some_and(|value| value != &receipt[field])
                })
        {
            return Err(CaptureCommandError::new(
                "invalid_server_response",
                "The server confirmation does not match this capture.",
            ));
        }
        Ok(VerifiedUpload { body, receipt })
    }
}

/// One multipart part for the pure body builder.
pub struct MultipartPart<'a> {
    pub name: &'a str,
    pub filename: Option<&'a str>,
    pub content_type: &'a str,
    pub bytes: &'a [u8],
}

fn invalid(message: &'static str) -> CaptureCommandError {
    CaptureCommandError::new("invalid_request", message)
}

/// Strict canonical lowercase hyphenated UUID (project/task/capture ids in URL paths).
pub fn validate_canonical_uuid(raw: &str, label: &'static str) -> CaptureResult<String> {
    if raw.len() != 36 || raw.chars().any(|ch| ch.is_ascii_uppercase()) {
        return Err(CaptureCommandError::new("invalid_request", label));
    }
    let parsed =
        Uuid::parse_str(raw).map_err(|_| CaptureCommandError::new("invalid_request", label))?;
    let canonical = parsed.hyphenated().to_string();
    if canonical != raw {
        return Err(CaptureCommandError::new("invalid_request", label));
    }
    Ok(canonical)
}

/// Validates the server's Idempotency-Key rule (1..=200 printable characters).
pub fn validate_idempotency_key(raw: &str) -> CaptureResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.chars().count() > MAX_IDEMPOTENCY_KEY_LEN
        || trimmed.chars().any(char::is_control)
    {
        return Err(invalid(
            "Idempotency-Key must be 1..=200 printable characters.",
        ));
    }
    Ok(trimmed.to_string())
}

fn validate_safe_filename(raw: &str, label: &'static str) -> CaptureResult<()> {
    if raw.is_empty()
        || raw.len() > 64
        || raw == "."
        || raw == ".."
        || raw
            .chars()
            .any(|ch| ch.is_control() || matches!(ch, '/' | '\\' | ':' | '"' | '\'' | '\r' | '\n'))
    {
        return Err(CaptureCommandError::new("invalid_request", label));
    }
    Ok(())
}

fn validate_metadata_shape(metadata: &Value, task_id: Option<&str>) -> CaptureResult<()> {
    let Some(object) = metadata.as_object() else {
        return Err(invalid("Upload metadata must be a JSON object."));
    };
    const ALLOWED: &[&str] = &[
        "schema_version",
        "kind",
        "source",
        "url",
        "page_title",
        "viewport",
        "media",
        "annotations",
        "summary",
        "task_id",
        "run_id",
        "round_kind",
        "source_client",
    ];
    for key in object.keys() {
        if !ALLOWED.contains(&key.as_str()) {
            return Err(invalid("Upload metadata contains an unknown field."));
        }
    }
    if object.get("schema_version").and_then(Value::as_u64) != Some(1) {
        return Err(invalid("Upload metadata schema_version must be 1."));
    }
    let kind = object
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !matches!(kind, "screenshot" | "video" | "trace") {
        return Err(invalid("Upload capture kind is invalid."));
    }
    if object.get("source").and_then(Value::as_str) != Some("desktop") {
        return Err(invalid("Upload source must be desktop."));
    }
    let Some(viewport) = object.get("viewport").and_then(Value::as_object) else {
        return Err(invalid("Upload viewport is required."));
    };
    for key in ["width", "height"] {
        if viewport
            .get(key)
            .and_then(Value::as_u64)
            .is_none_or(|value| value == 0)
        {
            return Err(invalid("Upload viewport dimensions must be positive."));
        }
    }
    let dsf = viewport
        .get("device_scale_factor")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    if !dsf.is_finite() || dsf <= 0.0 || dsf > 8.0 {
        return Err(invalid("Upload viewport scale factor is invalid."));
    }
    let Some(media) = object.get("media").and_then(Value::as_object) else {
        return Err(invalid("Upload media metadata is required."));
    };
    for key in ["width", "height"] {
        if media
            .get(key)
            .and_then(Value::as_u64)
            .is_none_or(|value| value == 0)
        {
            return Err(invalid("Upload media dimensions must be positive."));
        }
    }
    if kind == "video"
        && media
            .get("duration_ms")
            .and_then(Value::as_u64)
            .is_none_or(|v| v == 0)
    {
        return Err(invalid("Video uploads require positive media.duration_ms."));
    }
    if let Some(annotations) = object.get("annotations").and_then(Value::as_array) {
        if annotations.len() > crate::capture::limits::MAX_DRAFT_ANNOTATIONS {
            return Err(invalid("Upload has too many annotations."));
        }
    } else {
        return Err(invalid("Upload annotations must be an array."));
    }
    if let Some(url) = object.get("url").and_then(Value::as_str) {
        if url.len() > 4096 || !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err(invalid("Upload url must be an http or https URL."));
        }
    }
    if let Some(title) = object.get("page_title").and_then(Value::as_str) {
        if title.chars().count() > 1000 {
            return Err(invalid("Upload page_title is too long."));
        }
    }
    if let Some(summary) = object.get("summary").and_then(Value::as_str) {
        if summary.chars().count() > 4000 {
            return Err(invalid("Upload summary is too long."));
        }
    }
    if let Some(metadata_task) = object.get("task_id").and_then(Value::as_str) {
        validate_canonical_uuid(metadata_task, "Upload task_id is invalid.")?;
    }
    let metadata_task = object.get("task_id").and_then(Value::as_str);
    if task_id != metadata_task {
        return Err(invalid("Upload task_id does not match request task_id."));
    }
    if let Some(run_id) = object.get("run_id").and_then(Value::as_str) {
        validate_canonical_uuid(run_id, "Upload run_id is invalid.")?;
    }
    if let Some(round_kind) = object.get("round_kind").and_then(Value::as_str) {
        if round_kind != "intake" && round_kind != "revision" {
            return Err(invalid("Upload round_kind is invalid."));
        }
    }
    if let Some(source_client) = object.get("source_client").and_then(Value::as_str) {
        if source_client.chars().count() > 64 || source_client.chars().any(char::is_control) {
            return Err(invalid("Upload source_client is invalid."));
        }
    }
    Ok(())
}

fn media_magic_ok(mime: &str, bytes: &[u8]) -> bool {
    match mime {
        "image/png" => bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]),
        "image/jpeg" => bytes.starts_with(&[0xff, 0xd8, 0xff]),
        "image/webp" => bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
        "video/webm" => bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]),
        "video/mp4" => bytes.len() >= 12 && &bytes[4..8] == b"ftyp",
        _ => false,
    }
}

fn safe_filename_for_mime(mime: &str) -> &'static str {
    match mime {
        "image/png" => "capture.png",
        "image/jpeg" => "capture.jpg",
        "image/webp" => "capture.webp",
        "video/mp4" => "capture.mp4",
        "video/webm" => "capture.webm",
        _ => "capture.bin",
    }
}

/// Builds a CRLF-correct multipart/form-data body with internal safe names/filenames.
#[must_use]
pub fn build_multipart(boundary: &str, parts: &[MultipartPart<'_>]) -> Vec<u8> {
    let mut body = Vec::new();
    for part in parts {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        match part.filename {
            Some(filename) => body.extend_from_slice(
                format!(
                    "Content-Disposition: form-data; name=\"{}\"; filename=\"{filename}\"\r\n",
                    part.name
                )
                .as_bytes(),
            ),
            None => body.extend_from_slice(
                format!("Content-Disposition: form-data; name=\"{}\"\r\n", part.name).as_bytes(),
            ),
        }
        body.extend_from_slice(format!("Content-Type: {}\r\n\r\n", part.content_type).as_bytes());
        body.extend_from_slice(part.bytes);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    body
}

fn parse_media_mime(raw: &str, kind: &str) -> CaptureResult<String> {
    let mime = raw.trim().to_ascii_lowercase();
    let allowed = match kind {
        "video" => matches!(mime.as_str(), "video/mp4" | "video/webm"),
        "screenshot" | "trace" => {
            matches!(mime.as_str(), "image/png" | "image/jpeg" | "image/webp")
        }
        _ => false,
    };
    if !allowed {
        return Err(CaptureCommandError::new(
            "unsupported_media_type",
            "Media MIME type is not allowed for this capture kind.",
        )
        .with_status(415));
    }
    Ok(mime)
}

/// Validates and redacts an upload request, returning the exact multipart body/path/headers.
pub fn build_upload_envelope(request: &UploadRequest) -> CaptureResult<UploadEnvelope> {
    let project_id = validate_canonical_uuid(&request.project_id, "Project id is invalid.")?;
    let task_id = match request.task_id.as_deref() {
        Some(raw) => Some(validate_canonical_uuid(raw, "Task id is invalid.")?),
        None => None,
    };
    let idempotency_key = validate_idempotency_key(&request.idempotency_key)?;
    validate_metadata_shape(&request.metadata, task_id.as_deref())?;
    if let Some(filename) = request.media_filename.as_deref() {
        validate_safe_filename(filename, "Media filename is invalid.")?;
    }
    if let Some(filename) = request.trace_filename.as_deref() {
        validate_safe_filename(filename, "Trace filename is invalid.")?;
    }
    let kind = request
        .metadata
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or("screenshot");
    let media_mime = parse_media_mime(&request.media_mime, kind)?;
    if request.media_base64.is_empty() {
        return Err(invalid("Upload media is required."));
    }
    let media_cap = if kind == "video" {
        MAX_VIDEO_BYTES
    } else {
        MAX_IMAGE_BYTES
    };
    if request.media_base64.len() as u64 > media_cap.div_ceil(3) * 4 + 4 {
        return Err(CaptureCommandError::new(
            "payload_too_large",
            "Media exceeds the allowed upload cap.",
        )
        .with_status(413)
        .with_retryable(false));
    }
    let media_bytes = base64::decode(&request.media_base64).map_err(|_| {
        CaptureCommandError::new("invalid_media", "Media base64 payload is invalid.")
    })?;
    if media_bytes.is_empty() || media_bytes.len() as u64 > media_cap {
        return Err(CaptureCommandError::new(
            "payload_too_large",
            "Media exceeds the allowed upload cap.",
        )
        .with_status(413)
        .with_retryable(false));
    }
    if !media_magic_ok(&media_mime, &media_bytes) {
        return Err(CaptureCommandError::new(
            "invalid_media",
            "Media bytes do not match the declared MIME type.",
        ));
    }

    let redacted_metadata = redact_json_value(&request.metadata);
    let metadata_json = serde_json::to_string(&redacted_metadata)
        .map_err(|_| invalid("Upload metadata could not be serialized."))?;
    if metadata_json.len() > MAX_METADATA_PART_BYTES {
        return Err(CaptureCommandError::new(
            "payload_too_large",
            "Upload metadata exceeds the allowed size.",
        )
        .with_status(413));
    }

    let mut trace_size: Option<usize> = None;
    let trace_owned: Option<(String, String, Vec<u8>)> = match request.trace_base64.as_deref() {
        Some(encoded) => {
            let mime = request
                .trace_mime
                .as_deref()
                .unwrap_or("application/json")
                .trim()
                .to_ascii_lowercase();
            if mime != "application/json" {
                return Err(CaptureCommandError::new(
                    "unsupported_media_type",
                    "Trace MIME type must be application/json.",
                )
                .with_status(415));
            }
            if encoded.len() as u64 > MAX_TRACE_BYTES.div_ceil(3) * 4 + 4 {
                return Err(CaptureCommandError::new(
                    "payload_too_large",
                    "Trace exceeds the allowed upload cap.",
                )
                .with_status(413));
            }
            let bytes = base64::decode(encoded).map_err(|_| {
                CaptureCommandError::new("invalid_media", "Trace base64 payload is invalid.")
            })?;
            if bytes.is_empty() || bytes.len() as u64 > MAX_TRACE_BYTES {
                return Err(CaptureCommandError::new(
                    "payload_too_large",
                    "Trace exceeds the allowed upload cap.",
                )
                .with_status(413));
            }
            let parsed: Value = serde_json::from_slice(&bytes).map_err(|_| {
                CaptureCommandError::new("invalid_trace", "Trace payload is not valid JSON.")
            })?;
            if !parsed.is_object() {
                return Err(CaptureCommandError::new(
                    "invalid_trace",
                    "Trace payload must be a JSON object.",
                ));
            }
            let redacted = redact_json_value(&parsed);
            let serialized = serde_json::to_vec(&redacted)
                .map_err(|_| invalid("Trace payload could not be serialized."))?;
            if serialized.len() as u64 > MAX_TRACE_BYTES {
                return Err(CaptureCommandError::new(
                    "payload_too_large",
                    "Trace exceeds the allowed upload cap.",
                )
                .with_status(413));
            }
            trace_size = Some(serialized.len());
            Some(("trace".to_string(), mime, serialized))
        }
        None => {
            if kind == "trace" {
                return Err(invalid("Trace captures require a trace part."));
            }
            None
        }
    };

    let boundary = format!("atrium-{}", Uuid::new_v4().simple());
    let media_filename = safe_filename_for_mime(&media_mime);
    let mut parts: Vec<MultipartPart<'_>> = Vec::with_capacity(3);
    parts.push(MultipartPart {
        name: "metadata",
        filename: None,
        content_type: "application/json",
        bytes: metadata_json.as_bytes(),
    });
    parts.push(MultipartPart {
        name: "media",
        filename: Some(media_filename),
        content_type: &media_mime,
        bytes: &media_bytes,
    });
    if let Some((_, mime, bytes)) = trace_owned.as_ref() {
        parts.push(MultipartPart {
            name: "trace",
            filename: Some("trace.json"),
            content_type: mime,
            bytes,
        });
    }
    let body = build_multipart(&boundary, &parts);
    let content_type = format!("multipart/form-data; boundary={boundary}");
    Ok(UploadEnvelope {
        path: format!("/api/v1/projects/{project_id}/captures"),
        idempotency_key,
        content_type,
        body,
        metadata_json,
        media_size: media_bytes.len(),
        media_sha256: crate::updater::sha256_hex(&media_bytes),
        trace_sha256: trace_owned
            .as_ref()
            .map(|(_, _, bytes)| crate::updater::sha256_hex(bytes)),
        trace_size,
        expected: UploadTarget {
            project_id,
            task_id,
            kind: kind.to_owned(),
            mime: media_mime,
        },
    })
}

fn parse_retry_after_ms(headers: &reqwest::header::HeaderMap) -> Option<u64> {
    let raw = headers.get("retry-after")?.to_str().ok()?.trim();
    let seconds = raw.parse::<u64>().ok()?;
    seconds.checked_mul(1000)
}

async fn read_bounded_response(
    response: reqwest::Response,
) -> CaptureResult<(u16, Vec<u8>, Option<u64>, Option<String>)> {
    let status = response.status().as_u16();
    let retry_after_ms = parse_retry_after_ms(response.headers());
    let request_id = response
        .headers()
        .get("x-request-id")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let mut stream = response.bytes_stream();
    let mut body = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| {
            CaptureCommandError::new("network_error", "The server response failed.")
                .with_retryable(true)
        })?;
        if body.len() + chunk.len() > MAX_CAPTURE_RESPONSE_BYTES {
            return Err(CaptureCommandError::new(
                "response_too_large",
                "The server response exceeded the desktop limit.",
            ));
        }
        body.extend_from_slice(&chunk);
    }
    Ok((status, body, retry_after_ms, request_id))
}

#[allow(clippy::too_many_arguments)]
async fn send_authorized(
    state: &BackendState,
    profile: &Profile,
    credential: &StoredCredential,
    method: Method,
    path: &str,
    idempotency_key: Option<&str>,
    content_type: &str,
    body: Vec<u8>,
    timeout: Duration,
) -> CaptureResult<(u16, Vec<u8>, Option<u64>, Option<String>)> {
    let url = resolve_api_url(&profile.server_url, path)?;
    let headers = auth_headers(credential, &method)?;
    let mut builder = state
        .api()
        .stream_http()
        .request(method, url)
        .header(CONTENT_TYPE, content_type)
        .header(ACCEPT, "application/json");
    for (name, value) in headers {
        builder = builder.header(name, value);
    }
    if let Some(key) = idempotency_key {
        builder = builder.header("Idempotency-Key", key);
    }
    // The streaming client has no total deadline. Include the body so a server
    // which sends headers and stalls cannot hold the draft or update lock.
    tokio::time::timeout(timeout, async {
        let response = builder.body(body).send().await.map_err(|_| {
            CaptureCommandError::new("network_error", "Could not reach the Atrium server.")
                .with_retryable(true)
        })?;
        read_bounded_response(response).await
    })
    .await
    .map_err(|_| {
        CaptureCommandError::new("timeout", "The Atrium request timed out.").with_retryable(true)
    })?
}

fn response_to_result<R: tauri::Runtime>(
    app: Option<&AppHandle<R>>,
    state: &BackendState,
    session: (&AccountScope, &Profile, &StoredCredential),
    status: u16,
    body: &[u8],
    retry_after_ms: Option<u64>,
    request_id: Option<String>,
) -> CaptureResult<Value> {
    let (owner, profile, credential) = session;
    if status == 401 {
        let revoked = if let Some(app) = app {
            crate::handle_revocation(app, state, profile, credential)
        } else {
            matches!(
                state.forget_credential(profile, Some(credential))?,
                crate::identity::ForgetOutcome::Removed(_)
            )
        };
        if !revoked {
            return Err(crate::identity::account_changed().into());
        }
    } else {
        drop(state.recheck_account(owner, credential)?);
    }
    if (200..300).contains(&status) {
        if body.is_empty() {
            return Err(CaptureCommandError::new(
                "invalid_server_response",
                "The server returned an empty response.",
            ));
        }
        return serde_json::from_slice::<Value>(body).map_err(|_| {
            CaptureCommandError::new(
                "invalid_server_response",
                "The server returned an unexpected response.",
            )
        });
    }
    let text = String::from_utf8_lossy(body);
    let payload = error_from_response(status, &text, request_id.as_deref());
    let mut error = CaptureCommandError::from(payload);
    error.status = Some(status);
    error.retry_after_ms = retry_after_ms;
    if error.request_id.is_none() {
        error.request_id = request_id;
    }
    Err(error)
}

/// Performs the authenticated multipart capture upload. Tokens never leave Rust.
pub async fn perform_upload(
    app: Option<&AppHandle>,
    state: &BackendState,
    owner: &AccountScope,
    request: UploadRequest,
) -> CaptureResult<Value> {
    let envelope = build_upload_envelope(&request)?;
    Ok(send_upload(app, state, owner, envelope).await?.body)
}

pub(super) async fn send_upload<R: tauri::Runtime>(
    app: Option<&AppHandle<R>>,
    state: &BackendState,
    owner: &AccountScope,
    mut envelope: UploadEnvelope,
) -> CaptureResult<VerifiedUpload> {
    let (profile, credential) = state.authorize_account(owner)?;
    let (status, body, retry_after_ms, request_id) = send_authorized(
        state,
        &profile,
        &credential,
        Method::POST,
        &envelope.path,
        Some(&envelope.idempotency_key),
        &envelope.content_type,
        std::mem::take(&mut envelope.body),
        UPLOAD_TIMEOUT,
    )
    .await?;
    let response = response_to_result(
        app,
        state,
        (owner, &profile, &credential),
        status,
        &body,
        retry_after_ms,
        request_id,
    )?;
    envelope.verify_response(owner, response)
}

fn validate_task_create_body(request: &Value) -> CaptureResult<()> {
    let Some(object) = request.as_object() else {
        return Err(invalid("Task request must be a JSON object."));
    };
    const ALLOWED: &[&str] = &[
        "title",
        "description",
        "kind",
        "priority",
        "approved_draft",
        "acceptance_criteria",
        "retry_guidance",
        "role_key",
        "round_id",
        "queue",
    ];
    for key in object.keys() {
        if !ALLOWED.contains(&key.as_str()) {
            return Err(invalid("Task request contains an unknown field."));
        }
    }
    let Some(title) = object.get("title").and_then(Value::as_str) else {
        return Err(invalid("Task title is required."));
    };
    let trimmed = title.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 200 {
        return Err(invalid("Task title must be 1..=200 characters."));
    }
    if let Some(kind) = object.get("kind").and_then(Value::as_str) {
        if !matches!(
            kind,
            "visual_task" | "implementation" | "audit" | "design_study"
        ) {
            return Err(invalid("Task kind is invalid."));
        }
    }
    if let Some(priority) = object.get("priority") {
        if priority.as_i64().is_none() {
            return Err(invalid("Task priority must be an integer."));
        }
    }
    for key in ["description", "acceptance_criteria", "retry_guidance"] {
        if let Some(text) = object.get(key).and_then(Value::as_str) {
            if text.chars().count() > 20_000 {
                return Err(invalid("Task text field is too long."));
            }
        }
    }
    if let Some(role_key) = object.get("role_key").and_then(Value::as_str) {
        if role_key.is_empty() || role_key.chars().count() > 64 {
            return Err(invalid("Task role_key is invalid."));
        }
    }
    if let Some(round_id) = object.get("round_id").and_then(Value::as_str) {
        validate_canonical_uuid(round_id, "Task round_id is invalid.")?;
    }
    if let Some(queue) = object.get("queue") {
        if !queue.is_boolean() {
            return Err(invalid("Task queue flag must be a boolean."));
        }
    }
    Ok(())
}

fn validate_attach_body(request: &Value) -> CaptureResult<()> {
    let Some(object) = request.as_object() else {
        return Err(invalid("Attach request must be a JSON object."));
    };
    const ALLOWED: &[&str] = &["task_id", "kind", "summary"];
    for key in object.keys() {
        if !ALLOWED.contains(&key.as_str()) {
            return Err(invalid("Attach request contains an unknown field."));
        }
    }
    let Some(task_id) = object.get("task_id").and_then(Value::as_str) else {
        return Err(invalid("Attach task_id is required."));
    };
    validate_canonical_uuid(task_id, "Attach task_id is invalid.")?;
    if let Some(kind) = object.get("kind").and_then(Value::as_str) {
        if kind != "intake" && kind != "revision" {
            return Err(invalid("Attach kind is invalid."));
        }
    }
    if let Some(summary) = object.get("summary").and_then(Value::as_str) {
        if summary.chars().count() > 4000 {
            return Err(invalid("Attach summary is too long."));
        }
    }
    Ok(())
}

pub(super) async fn conversation(
    app: Option<&AppHandle>,
    state: &BackendState,
    owner: &AccountScope,
    project: &str,
    capture: &str,
    request: Option<&Value>,
) -> CaptureResult<Value> {
    let project = validate_canonical_uuid(project, "Invalid project id.")?;
    let capture = validate_canonical_uuid(capture, "Invalid capture id.")?;
    let (method, bytes) = if let Some(value) = request {
        if redact_json_value(value) != *value {
            return Err(invalid("Remove sensitive data from the question."));
        }
        let bytes = serde_json::to_vec(value).map_err(|_| invalid("Invalid question."))?;
        if bytes.len() > 32768 {
            return Err(invalid("Question is too long."));
        }
        (Method::POST, bytes)
    } else {
        (Method::GET, Vec::new())
    };
    let (profile, credential) = state.authorize_account(owner)?;
    let path = format!("/api/v1/projects/{project}/captures/{capture}/conversation");
    let (status, body, retry, id) = send_authorized(
        state,
        &profile,
        &credential,
        method,
        &path,
        None,
        "application/json",
        bytes,
        INTAKE_TIMEOUT,
    )
    .await?;
    response_to_result(
        app,
        state,
        (owner, &profile, &credential),
        status,
        &body,
        retry,
        id,
    )
}

async fn perform_intake(
    app: Option<&AppHandle>,
    state: &BackendState,
    owner: &AccountScope,
    capture_id: &str,
    idempotency_key: &str,
    request: &Value,
    action: &str,
) -> CaptureResult<Value> {
    let capture_id = validate_canonical_uuid(capture_id, "Capture id is invalid.")?;
    let idempotency_key = validate_idempotency_key(idempotency_key)?;
    if action == "task" {
        validate_task_create_body(request)?;
    } else {
        validate_attach_body(request)?;
    }
    let redacted = redact_json_value(request);
    if request.get("approved_draft") != redacted.get("approved_draft") {
        return Err(invalid("Remove sensitive data from the approved draft."));
    }
    let body = serde_json::to_vec(&redacted)
        .map_err(|_| invalid("Intake request could not be serialized."))?;
    if body.len() > MAX_INTAKE_BODY_BYTES {
        return Err(CaptureCommandError::new(
            "payload_too_large",
            "Intake request exceeds the allowed size.",
        )
        .with_status(413));
    }
    let (profile, credential) = state.authorize_account(owner)?;
    let path = format!("/api/v1/captures/{capture_id}/{action}");
    let (status, response_body, retry_after_ms, request_id) = send_authorized(
        state,
        &profile,
        &credential,
        Method::POST,
        &path,
        Some(&idempotency_key),
        "application/json",
        body,
        INTAKE_TIMEOUT,
    )
    .await?;
    response_to_result(
        app,
        state,
        (owner, &profile, &credential),
        status,
        &response_body,
        retry_after_ms,
        request_id,
    )
}

/// Creates a task from an uploaded capture (idempotent via `Idempotency-Key`).
pub async fn perform_create_task(
    app: Option<&AppHandle>,
    state: &BackendState,
    owner: &AccountScope,
    capture_id: &str,
    idempotency_key: &str,
    request: &Value,
) -> CaptureResult<Value> {
    perform_intake(
        app,
        state,
        owner,
        capture_id,
        idempotency_key,
        request,
        "task",
    )
    .await
}

/// Attaches an uploaded capture to an existing task (idempotent via `Idempotency-Key`).
pub async fn perform_attach_capture(
    app: Option<&AppHandle>,
    state: &BackendState,
    owner: &AccountScope,
    capture_id: &str,
    idempotency_key: &str,
    request: &Value,
) -> CaptureResult<Value> {
    perform_intake(
        app,
        state,
        owner,
        capture_id,
        idempotency_key,
        request,
        "attach",
    )
    .await
}

#[cfg(test)]
mod discussion_tests {
    use super::*;
    use crate::auth::MemoryCredentialBackend;
    use serde_json::json;
    use std::sync::Arc;

    #[tokio::test]
    async fn a_stalled_response_body_cannot_hold_an_upload_open_past_its_timeout() {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = format!("http://{}", listener.local_addr().unwrap());
        let (finish, held) = std::sync::mpsc::channel::<()>();
        let response = std::thread::spawn(move || {
            let (mut client, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(&client);
            let mut headers = String::new();
            while !headers.ends_with("\r\n\r\n") {
                assert!(reader.read_line(&mut headers).unwrap() > 0);
            }
            client
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{")
                .unwrap();
            let _ = held.recv_timeout(Duration::from_secs(3));
        });
        let state = BackendState::new(
            std::env::temp_dir().join(Uuid::new_v4().to_string()),
            Arc::new(MemoryCredentialBackend::new()),
        );
        let profile = Profile::with_id(Some("local"), "Local", &server).unwrap();
        let key = StoredCredential::Pat {
            token: format!("atr_pat_TEST_{}", Uuid::new_v4().simple()),
        };
        let result = tokio::time::timeout(
            Duration::from_secs(2),
            send_authorized(
                &state,
                &profile,
                &key,
                Method::GET,
                "/api/v1/auth/me",
                None,
                "application/json",
                Vec::new(),
                Duration::from_millis(300),
            ),
        )
        .await;
        let _ = finish.send(());
        response.join().unwrap();
        let error = result
            .expect("transport omitted the body timeout")
            .unwrap_err();
        assert_eq!(error.code, "timeout");
        assert!(error.retryable);
    }

    #[tokio::test]
    async fn conversation_rejects_bad_ids_and_oversized_questions_before_transport() {
        let state = BackendState::new(
            std::env::temp_dir().join(Uuid::new_v4().to_string()),
            Arc::new(MemoryCredentialBackend::new()),
        );
        let id = "01900000-0000-7000-8000-000000000001";
        let owner = AccountScope {
            profile_id: "missing".to_owned(),
            server_url: "http://127.0.0.1:9".to_owned(),
            account_id: id.to_owned(),
        };
        let long = json!({"question":"x".repeat(32768)});
        for (project, capture, request) in
            [("../", id, None), (id, "../", None), (id, id, Some(&long))]
        {
            let error = conversation(None, &state, &owner, project, capture, request)
                .await
                .unwrap_err();
            assert_eq!(error.code, "invalid_request");
        }
        let error = conversation(None, &state, &owner, id, id, None)
            .await
            .unwrap_err();
        assert_eq!(error.code, "profile_not_found");
    }
}

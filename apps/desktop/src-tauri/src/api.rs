//! Rust-side authenticated HTTP proxy for Atrium Desktop.
//!
//! Decision (P6-01): REST and SSE traffic flows through Rust commands using credentials loaded
//! from the OS keyring. The WebView only sees server JSON and typed errors, never bearer tokens,
//! session cookies or CSRF secrets; CSP `connect-src` stays `'self' ipc: http://ipc.localhost`
//! with no remote origins. Every request path is validated against the configured profile origin
//! (`security::resolve_api_url`), so the WebView cannot turn the proxy into an SSRF primitive.
//! Tokens are never logged, never placed in URLs and never included in error payloads.

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

use base64::Engine as _;
use reqwest::header::{ACCEPT, CONTENT_TYPE, IF_MATCH};
use reqwest::{Client, Method};
use serde::{Deserialize, Serialize};

use crate::auth::{validate_pat_input, CredentialError, StoredCredential};
use crate::security::{resolve_api_url, ValidationError};

/// Maximum response body forwarded to the WebView (bytes).
pub const MAX_RESPONSE_BYTES: usize = 16 * 1024 * 1024;
/// Maximum binary image response encoded as base64 for the WebView (matches the 25 MiB image cap).
pub const MAX_BINARY_RESPONSE_BYTES: usize = 40 * 1024 * 1024;
/// Maximum number of multipart parts accepted from the WebView.
pub const MAX_MULTIPART_PARTS: usize = 16;
/// Maximum decoded bytes of one multipart file part.
pub const MAX_MULTIPART_FILE_BYTES: usize = 26 * 1024 * 1024;
/// Maximum combined decoded multipart body bytes.
pub const MAX_MULTIPART_TOTAL_BYTES: usize = 40 * 1024 * 1024;
/// Maximum email length accepted by unauthenticated auth helper commands.
pub const MAX_AUTH_EMAIL_CHARS: usize = 254;
/// Maximum one-time invite/reset token length accepted by auth helper commands.
pub const MAX_AUTH_TOKEN_CHARS: usize = 512;
/// Maximum password length accepted by auth helper commands (characters).
pub const MAX_AUTH_PASSWORD_CHARS: usize = 1024;
/// Maximum display-name length accepted by invite acceptance.
pub const MAX_AUTH_DISPLAY_NAME_CHARS: usize = 120;
/// Maximum serialized JSON body accepted by auth helper requests.
pub const MAX_AUTH_REQUEST_BYTES: usize = 16 * 1024;
/// Default request timeout (REST proxy).
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// User agent sent by the desktop proxy.
pub const USER_AGENT: &str = "AtriumDesktop/0.1.0";

/// Typed, value-free error returned by proxy commands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiErrorPayload {
    /// Stable machine code (`invalid_path`, `network_error`, `invalid_token`, ...).
    pub code: String,
    /// Short generic message; never contains credentials or raw URLs with secrets.
    pub message: String,
    /// Upstream HTTP status when available.
    #[serde(default)]
    pub status: Option<u16>,
    /// Advisory retry hint.
    #[serde(default)]
    pub retryable: bool,
    /// Server request id for correlation.
    #[serde(default)]
    pub request_id: Option<String>,
}

impl ApiErrorPayload {
    /// Creates a new error payload.
    #[must_use]
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            status: None,
            retryable: false,
            request_id: None,
        }
    }

    /// Adds an upstream HTTP status.
    #[must_use]
    pub fn with_status(mut self, status: u16) -> Self {
        self.status = Some(status);
        self
    }

    /// Adds a retry hint.
    #[must_use]
    pub fn with_retryable(mut self, retryable: bool) -> Self {
        self.retryable = retryable;
        self
    }
}

impl fmt::Display for ApiErrorPayload {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for ApiErrorPayload {}

impl From<ValidationError> for ApiErrorPayload {
    fn from(error: ValidationError) -> Self {
        Self::new(error.code, error.message)
    }
}

impl From<CredentialError> for ApiErrorPayload {
    fn from(error: CredentialError) -> Self {
        Self::new(error.code, error.message)
    }
}

/// One plain text multipart form field supplied by the WebView.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProxyMultipartField {
    /// Form field name (`title`, `regions`, ...).
    pub name: String,
    /// UTF-8 plain text value.
    pub value: String,
}

/// One binary multipart file part supplied by the WebView as base64.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProxyMultipartFile {
    /// Form field name (`file`, `preview`, ...).
    pub name: String,
    /// Safe display filename (never a path).
    pub filename: String,
    /// Optional declared media type.
    #[serde(default)]
    pub content_type: Option<String>,
    /// Base64-encoded file bytes.
    pub data_base64: String,
}

/// Multipart envelope rebuilt into a genuine multipart/form-data request by Rust.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProxyMultipart {
    /// Plain text fields.
    pub fields: Vec<ProxyMultipartField>,
    /// Binary file parts.
    pub files: Vec<ProxyMultipartFile>,
}

/// WebView-facing request descriptor. Arbitrary headers are not accepted.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProxyRequest {
    /// HTTP method (`GET`, `POST`, `PUT`, `PATCH`, `DELETE`, `HEAD`).
    pub method: String,
    /// Absolute path + optional query on the configured server.
    pub path: String,
    /// Optional JSON request body.
    #[serde(default)]
    pub body: Option<serde_json::Value>,
    /// Optional multipart/form-data parts (mutually exclusive with `body`).
    #[serde(default)]
    pub multipart: Option<ProxyMultipart>,
    /// Return binary response bytes base64-encoded in `body_base64`.
    #[serde(default)]
    pub response_binary: bool,
    /// A bounded Studio retry key. The WebView cannot specify arbitrary HTTP headers.
    #[serde(default, deserialize_with = "deserialize_idempotency_key")]
    pub idempotency_key: Option<String>,
    /// Only a numeric revision can be supplied. Rust builds the conditional header.
    #[serde(default)]
    pub if_match_revision: Option<u64>,
}

fn deserialize_idempotency_key<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let key = Option::<String>::deserialize(deserializer)?;
    if key.as_ref().is_some_and(|value| {
        value.is_empty() || value.len() > 200 || !value.bytes().all(|byte| byte.is_ascii_graphic())
    }) {
        return Err(serde::de::Error::custom("Invalid idempotency key"));
    }
    Ok(key)
}

/// Response forwarded to the WebView.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiResponse {
    /// HTTP status code.
    pub status: u16,
    /// Raw body text, or standard base64 for verified raster preview responses.
    pub body: String,
    /// Health of a sanitized preview, including HTTP 200 placeholder pages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_state: Option<String>,
    /// Base64 binary response bytes when `response_binary` was requested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_base64: Option<String>,
    /// Response content type.
    #[serde(default)]
    pub content_type: Option<String>,
    /// Strong/weak ETag header when present.
    #[serde(default)]
    pub etag: Option<String>,
    /// Authoritative stream sequence header `X-Atrium-Stream-Seq` when present.
    #[serde(default)]
    pub stream_seq: Option<u64>,
    /// Server request id header (`X-Request-Id`) when present.
    #[serde(default)]
    pub request_id: Option<String>,
    /// Retry-After milliseconds/seconds hint when present.
    #[serde(default)]
    pub retry_after_ms: Option<u64>,
}

/// Generic accepted response returned by `POST /api/v1/auth/password/forgot`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasswordForgotAccepted {
    /// Always true for enumeration-safe acceptance.
    pub accepted: bool,
}

/// Password reset completion returned by `POST /api/v1/auth/password/reset`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasswordResetCompleted {
    /// True when the password was updated and sessions were revoked.
    pub ok: bool,
}

/// Minimal account fields returned after accepting an invite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InviteAcceptedAccount {
    /// New account id.
    pub id: String,
    /// Normalized account email.
    pub email: String,
    /// Chosen display name.
    pub display_name: String,
}

/// Response returned by `POST /api/v1/auth/invite/accept`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InviteAccepted {
    /// Newly created active account.
    pub account: InviteAcceptedAccount,
}

/// Shared HTTP client pair (REST + streaming) used by the proxy.
#[derive(Clone)]
pub struct ApiClient {
    http: Client,
    stream_http: Client,
}

impl ApiClient {
    /// Builds clients with bounded connect timeouts and no secret-bearing defaults.
    #[must_use]
    pub fn new() -> Self {
        let http = Client::builder()
            .user_agent(USER_AGENT)
            .timeout(REQUEST_TIMEOUT)
            .connect_timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap_or_else(|_| Client::new());
        let stream_http = Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap_or_else(|_| Client::new());
        Self { http, stream_http }
    }

    /// REST client.
    #[must_use]
    pub fn http(&self) -> &Client {
        &self.http
    }

    /// Streaming client (no total timeout; SSE tails indefinitely).
    #[must_use]
    pub fn stream_http(&self) -> &Client {
        &self.stream_http
    }
}

impl Default for ApiClient {
    fn default() -> Self {
        Self::new()
    }
}

/// Parses the method allowlist.
pub fn parse_method(raw: &str) -> Result<Method, ApiErrorPayload> {
    match raw.trim().to_ascii_uppercase().as_str() {
        "GET" => Ok(Method::GET),
        "POST" => Ok(Method::POST),
        "PUT" => Ok(Method::PUT),
        "PATCH" => Ok(Method::PATCH),
        "DELETE" => Ok(Method::DELETE),
        "HEAD" => Ok(Method::HEAD),
        _ => Err(ApiErrorPayload::new(
            "invalid_method",
            "HTTP method is not allowed.",
        )),
    }
}

/// Builds authentication headers for a credential. Tokens never go into URLs.
pub fn auth_headers(
    credential: &StoredCredential,
    method: &Method,
) -> Result<BTreeMap<&'static str, String>, ApiErrorPayload> {
    credential.validate()?;
    let mut headers = BTreeMap::new();
    match credential {
        StoredCredential::Pat { token } => {
            headers.insert("authorization", format!("Bearer {token}"));
        }
        StoredCredential::Session {
            session_cookie,
            csrf_token,
        } => {
            headers.insert(
                "cookie",
                format!("atrium_session={session_cookie}; atrium_csrf={csrf_token}"),
            );
            if matches!(
                *method,
                Method::POST | Method::PUT | Method::PATCH | Method::DELETE
            ) {
                headers.insert("x-csrf-token", csrf_token.clone());
            }
        }
    }
    Ok(headers)
}

/// Extracts the first cookie value by name from `Set-Cookie` header strings.
#[must_use]
pub fn extract_cookie(set_cookies: &[String], name: &str) -> Option<String> {
    let prefix = format!("{name}=");
    for raw in set_cookies {
        let first = raw.split(';').next().unwrap_or_default().trim();
        if let Some(value) = first.strip_prefix(&prefix) {
            let value = value.trim();
            if !value.is_empty()
                && !value
                    .chars()
                    .any(|ch| ch.is_control() || ch == ';' || ch == ',')
            {
                return Some(value.to_owned());
            }
        }
    }
    None
}

fn sanitize_message(raw: &str) -> String {
    let mut out: String = raw
        .chars()
        .filter(|ch| !ch.is_control())
        .take(200)
        .collect();
    out = out.trim().to_owned();
    if out.is_empty() {
        "Request failed.".to_owned()
    } else {
        out
    }
}

/// Parses the contract error envelope, falling back to the HTTP status.
#[must_use]
pub fn error_from_response(status: u16, body: &str, request_id: Option<&str>) -> ApiErrorPayload {
    let parsed: Option<serde_json::Value> = serde_json::from_str(body).ok();
    let error = parsed.as_ref().and_then(|value| value.get("error"));
    let code = error
        .and_then(|value| value.get("code"))
        .and_then(serde_json::Value::as_str)
        .map(|value| {
            value
                .chars()
                .filter(|ch| ch.is_ascii_lowercase() || *ch == '_')
                .take(64)
                .collect::<String>()
        })
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| match status {
            400 => "malformed_request".to_owned(),
            401 => "session_expired".to_owned(),
            403 => "forbidden".to_owned(),
            404 => "not_found".to_owned(),
            409 => "conflict".to_owned(),
            413 => "payload_too_large".to_owned(),
            415 => "unsupported_media_type".to_owned(),
            429 => "rate_limited".to_owned(),
            500..=599 => "internal_error".to_owned(),
            _ => "request_failed".to_owned(),
        });
    let message = error
        .and_then(|value| value.get("message"))
        .and_then(serde_json::Value::as_str)
        .map(sanitize_message)
        .unwrap_or_else(|| "Request failed.".to_owned());
    let retryable = error
        .and_then(|value| value.get("retryable"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(matches!(status, 429 | 502 | 503 | 504));
    let request_id = error
        .and_then(|value| value.get("request_id"))
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .or_else(|| request_id.map(str::to_owned));
    let mut payload = ApiErrorPayload::new(code, message)
        .with_status(status)
        .with_retryable(retryable);
    payload.request_id = request_id;
    payload
}

fn map_reqwest_error(error: &reqwest::Error) -> ApiErrorPayload {
    if error.is_timeout() {
        ApiErrorPayload::new("timeout", "The Atrium server did not respond in time.")
            .with_retryable(true)
    } else if error.is_connect() {
        ApiErrorPayload::new("network_error", "Could not connect to the Atrium server.")
            .with_retryable(true)
    } else {
        ApiErrorPayload::new("network_error", "The server request failed.").with_retryable(true)
    }
}

fn parse_retry_after_ms(headers: &reqwest::header::HeaderMap) -> Option<u64> {
    headers
        .get("retry-after")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok())
        .map(|seconds| seconds.saturating_mul(1000))
}

fn multipart_token_ok(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn multipart_filename_ok(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 255
        && !value
            .chars()
            .any(|ch| ch.is_control() || ch == '"' || ch == '\\')
        && !value.contains('/')
}

fn build_multipart_body(
    multipart: &ProxyMultipart,
    boundary: &str,
) -> Result<Vec<u8>, ApiErrorPayload> {
    let part_count = multipart.fields.len().saturating_add(multipart.files.len());
    if part_count > MAX_MULTIPART_PARTS {
        return Err(ApiErrorPayload::new(
            "malformed_request",
            "Multipart request contains too many parts.",
        ));
    }
    let mut body = Vec::new();
    let mut total = 0usize;
    for field in &multipart.fields {
        if !multipart_token_ok(&field.name) || field.value.len() > 256 * 1024 {
            return Err(ApiErrorPayload::new(
                "malformed_request",
                "Multipart form field is invalid.",
            ));
        }
        total = total.saturating_add(field.value.len());
        if total > MAX_MULTIPART_TOTAL_BYTES {
            return Err(ApiErrorPayload::new(
                "payload_too_large",
                "Multipart request exceeds the desktop size limit.",
            )
            .with_status(413));
        }
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n",
                field.name
            )
            .as_bytes(),
        );
        body.extend_from_slice(field.value.as_bytes());
        body.extend_from_slice(b"\r\n");
    }
    for file in &multipart.files {
        if !multipart_token_ok(&file.name) {
            return Err(ApiErrorPayload::new(
                "malformed_request",
                "Multipart file field name is invalid.",
            ));
        }
        if !multipart_filename_ok(&file.filename) {
            return Err(ApiErrorPayload::new(
                "malformed_request",
                "Multipart filename is invalid.",
            ));
        }
        let content_type = file
            .content_type
            .as_deref()
            .unwrap_or("application/octet-stream")
            .trim()
            .to_ascii_lowercase();
        if content_type.is_empty()
            || content_type.len() > 128
            || !content_type.bytes().all(|byte| {
                byte.is_ascii_alphanumeric()
                    || matches!(byte, b'/' | b'+' | b'-' | b'.' | b';' | b' ')
            })
        {
            return Err(ApiErrorPayload::new(
                "malformed_request",
                "Multipart content type is invalid.",
            ));
        }
        if file.data_base64.len() as u64 > (MAX_MULTIPART_FILE_BYTES as u64).div_ceil(3) * 4 + 4 {
            return Err(ApiErrorPayload::new(
                "payload_too_large",
                "Multipart file part exceeds the desktop size limit.",
            )
            .with_status(413));
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(file.data_base64.as_bytes())
            .map_err(|_| {
                ApiErrorPayload::new("malformed_request", "Multipart file base64 is invalid.")
            })?;
        if bytes.is_empty() || bytes.len() > MAX_MULTIPART_FILE_BYTES {
            return Err(ApiErrorPayload::new(
                "payload_too_large",
                "Multipart file part exceeds the desktop size limit.",
            )
            .with_status(413));
        }
        total = total.saturating_add(bytes.len());
        if total > MAX_MULTIPART_TOTAL_BYTES {
            return Err(ApiErrorPayload::new(
                "payload_too_large",
                "Multipart request exceeds the desktop size limit.",
            )
            .with_status(413));
        }
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\nContent-Type: {content_type}\r\n\r\n",
                file.name, file.filename
            )
            .as_bytes(),
        );
        body.extend_from_slice(&bytes);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    Ok(body)
}

/// Executes a validated proxy request and returns the upstream response (including 4xx/5xx bodies
/// for typed UI errors). Network/path validation failures are returned as `Err`.
pub async fn execute_http(
    client: &Client,
    base_url: &str,
    credential: Option<&StoredCredential>,
    request: &ProxyRequest,
) -> Result<ApiResponse, ApiErrorPayload> {
    Ok(
        execute_http_with_cookies(client, base_url, credential, request)
            .await?
            .0,
    )
}

/// Executes a validated proxy request and also returns raw `Set-Cookie` headers for Rust-side
/// session rotation. Callers must never forward these header values to the WebView.
pub async fn execute_http_with_cookies(
    client: &Client,
    base_url: &str,
    credential: Option<&StoredCredential>,
    request: &ProxyRequest,
) -> Result<(ApiResponse, Vec<String>), ApiErrorPayload> {
    let method = parse_method(&request.method)?;
    let url = resolve_api_url(base_url, &request.path)?;
    let mut builder = client
        .request(method.clone(), url)
        .header(ACCEPT, "application/json");
    if let Some(credential) = credential {
        for (name, value) in auth_headers(credential, &method)? {
            builder = builder.header(name, value);
        }
    }
    if let Some(key) = request.idempotency_key.as_deref() {
        builder = builder.header("Idempotency-Key", key);
    }
    if let Some(revision) = request.if_match_revision {
        builder = builder.header(IF_MATCH, format!("W/\"{revision}\""));
    }
    if request.body.is_some() && request.multipart.is_some() {
        return Err(ApiErrorPayload::new(
            "malformed_request",
            "Request cannot include both JSON and multipart bodies.",
        ));
    }
    if let Some(body) = request.body.as_ref() {
        builder = builder.header(CONTENT_TYPE, "application/json").json(body);
    } else if let Some(multipart) = request.multipart.as_ref() {
        let boundary = format!("atrium-proxy-{}", uuid::Uuid::new_v4().simple());
        let body = build_multipart_body(multipart, &boundary)?;
        builder = builder
            .header(
                CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(body);
    }
    let mut response = builder
        .send()
        .await
        .map_err(|error| map_reqwest_error(&error))?;
    let status = response.status().as_u16();
    let headers = response.headers().clone();
    let set_cookies: Vec<String> = headers
        .get_all("set-cookie")
        .iter()
        .filter_map(|value| value.to_str().ok().map(str::to_owned))
        .collect();
    let content_type = headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let etag = headers
        .get("etag")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let stream_seq = headers
        .get("x-atrium-stream-seq")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok());
    let request_id = headers
        .get("x-request-id")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let retry_after_ms = parse_retry_after_ms(&headers);
    let response_limit = if request.response_binary {
        MAX_BINARY_RESPONSE_BYTES
    } else {
        MAX_RESPONSE_BYTES
    };
    if let Some(length) = headers
        .get("content-length")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<usize>().ok())
    {
        if length > response_limit {
            return Err(ApiErrorPayload::new(
                "payload_too_large",
                "The server response exceeded the desktop size limit.",
            )
            .with_status(413));
        }
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| map_reqwest_error(&error))?
    {
        if chunk.len() > response_limit - bytes.len() {
            return Err(ApiErrorPayload::new(
                "payload_too_large",
                "The server response exceeded the desktop size limit.",
            )
            .with_status(413));
        }
        bytes.extend_from_slice(&chunk);
    }
    let preview_state = if method == Method::GET
        && request.path.ends_with("/preview")
        && (request.path.starts_with("/api/v1/artifacts/")
            || request.path.starts_with("/api/v1/design/variants/"))
    {
        headers
            .get("x-atrium-preview-state")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    } else {
        None
    };
    let mime = content_type
        .as_deref()
        .and_then(|value| value.split(';').next())
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let (body, body_base64) = if request.response_binary && (200..300).contains(&status) {
        (
            String::new(),
            Some(base64::engine::general_purpose::STANDARD.encode(&bytes)),
        )
    } else if status == 200
        && preview_state.as_deref() == Some("available")
        && matches!(mime.as_str(), "image/png" | "image/jpeg" | "image/webp")
    {
        (
            base64::engine::general_purpose::STANDARD.encode(&bytes),
            None,
        )
    } else {
        (String::from_utf8_lossy(&bytes).into_owned(), None)
    };
    Ok((
        ApiResponse {
            status,
            body,
            preview_state,
            body_base64,
            content_type,
            etag,
            stream_seq,
            request_id,
            retry_after_ms,
        },
        set_cookies,
    ))
}

/// Returns true for the authenticated password-change route aliases whose success rotates the
/// session cookie and CSRF token.
#[must_use]
pub fn is_password_change_request(method: &str, path: &str) -> bool {
    if !method.trim().eq_ignore_ascii_case("POST") {
        return false;
    }
    let path_part = path.split('?').next().unwrap_or_default();
    path_part == "/api/v1/auth/change-password" || path_part == "/api/v1/auth/password/change"
}

/// Extracts a rotated session credential from `Set-Cookie` headers returned by password change.
#[must_use]
pub fn rotated_session_credential(
    set_cookies: &[String],
    current: &StoredCredential,
) -> Option<StoredCredential> {
    if !matches!(current, StoredCredential::Session { .. }) {
        return None;
    }
    let session_cookie = extract_cookie(set_cookies, "atrium_session")?;
    let csrf_token = extract_cookie(set_cookies, "atrium_csrf")?;
    let next = StoredCredential::Session {
        session_cookie,
        csrf_token,
    };
    next.validate().ok()?;
    Some(next)
}

/// Returns true when a 401 response should revoke the stored credential. Wrong current password
/// errors are also HTTP 401 (`invalid_credentials`) and must not sign the user out.
#[must_use]
pub fn should_revoke_on_unauthorized(status: u16, body: &str) -> bool {
    if status != 401 {
        return false;
    }
    let parsed: Option<serde_json::Value> = serde_json::from_str(body).ok();
    let code = parsed
        .as_ref()
        .and_then(|value| value.get("error"))
        .and_then(|error| error.get("code"))
        .and_then(serde_json::Value::as_str);
    code != Some("invalid_credentials")
}

fn validate_auth_email(raw: &str) -> Result<String, ApiErrorPayload> {
    let email = raw.trim();
    if email.is_empty()
        || email.chars().count() > MAX_AUTH_EMAIL_CHARS
        || email
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(ApiErrorPayload::new(
            "invalid_email",
            "Enter a valid email address.",
        ));
    }
    let mut parts = email.split('@');
    let local = parts.next().unwrap_or_default();
    let domain = parts.next().unwrap_or_default();
    if parts.next().is_some()
        || local.is_empty()
        || domain.is_empty()
        || !domain.contains('.')
        || domain.starts_with('.')
        || domain.ends_with('.')
    {
        return Err(ApiErrorPayload::new(
            "invalid_email",
            "Enter a valid email address.",
        ));
    }
    Ok(email.to_owned())
}

fn validate_auth_token(raw: &str) -> Result<String, ApiErrorPayload> {
    let token = raw.trim();
    if token.is_empty()
        || token.chars().count() > MAX_AUTH_TOKEN_CHARS
        || token
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(ApiErrorPayload::new(
            "invalid_token_input",
            "The token is invalid or no longer usable.",
        ));
    }
    Ok(token.to_owned())
}

fn validate_auth_new_password(raw: &str) -> Result<String, ApiErrorPayload> {
    let chars = raw.chars().count();
    if chars == 0 || chars > MAX_AUTH_PASSWORD_CHARS || raw.contains('\0') {
        return Err(ApiErrorPayload::new(
            "invalid_password",
            "Enter a valid new password.",
        ));
    }
    Ok(raw.to_owned())
}

fn validate_auth_display_name(raw: &str) -> Result<String, ApiErrorPayload> {
    let name = raw.trim();
    if name.is_empty()
        || name.chars().count() > MAX_AUTH_DISPLAY_NAME_CHARS
        || name.chars().any(char::is_control)
    {
        return Err(ApiErrorPayload::new(
            "invalid_display_name",
            "Enter a valid display name.",
        ));
    }
    Ok(name.to_owned())
}

fn ensure_auth_body_size(body: &serde_json::Value) -> Result<(), ApiErrorPayload> {
    let bytes = serde_json::to_vec(body).map_err(|_| {
        ApiErrorPayload::new(
            "malformed_request",
            "The request body could not be encoded.",
        )
    })?;
    if bytes.len() > MAX_AUTH_REQUEST_BYTES {
        return Err(
            ApiErrorPayload::new("payload_too_large", "Request payload is too large.")
                .with_status(413),
        );
    }
    Ok(())
}

async fn public_auth_post(
    client: &Client,
    base_url: &str,
    path: &str,
    body: serde_json::Value,
) -> Result<ApiResponse, ApiErrorPayload> {
    ensure_auth_body_size(&body)?;
    execute_http(
        client,
        base_url,
        None,
        &ProxyRequest {
            idempotency_key: None,
            if_match_revision: None,
            method: "POST".to_owned(),
            path: path.to_owned(),
            body: Some(body),
            multipart: None,
            response_binary: false,
        },
    )
    .await
}

fn invalid_auth_server_response() -> ApiErrorPayload {
    ApiErrorPayload::new(
        "invalid_server_response",
        "The server returned an unexpected authentication response.",
    )
}

/// Requests a self-service password reset (`POST /api/v1/auth/password/forgot`).
///
/// The request is unauthenticated (no keyring credential/headers) and the server response is
/// enumeration-safe; no token is returned or logged.
pub async fn request_password_reset(
    client: &Client,
    base_url: &str,
    email: &str,
) -> Result<PasswordForgotAccepted, ApiErrorPayload> {
    let email = validate_auth_email(email)?;
    let response = public_auth_post(
        client,
        base_url,
        "/api/v1/auth/password/forgot",
        serde_json::json!({ "email": email }),
    )
    .await?;
    if !matches!(response.status, 200 | 202) {
        return Err(error_from_response(
            response.status,
            &response.body,
            response.request_id.as_deref(),
        ));
    }
    let parsed: PasswordForgotAccepted =
        serde_json::from_str(&response.body).map_err(|_| invalid_auth_server_response())?;
    if !parsed.accepted {
        return Err(invalid_auth_server_response());
    }
    Ok(parsed)
}

/// Completes a password reset (`POST /api/v1/auth/password/reset`).
///
/// Unauthenticated; the single-use token and new password are sent only in the JSON body.
pub async fn reset_password(
    client: &Client,
    base_url: &str,
    token: &str,
    new_password: &str,
) -> Result<PasswordResetCompleted, ApiErrorPayload> {
    let token = validate_auth_token(token)?;
    let new_password = validate_auth_new_password(new_password)?;
    let response = public_auth_post(
        client,
        base_url,
        "/api/v1/auth/password/reset",
        serde_json::json!({ "token": token, "new_password": new_password }),
    )
    .await?;
    if response.status != 200 {
        return Err(error_from_response(
            response.status,
            &response.body,
            response.request_id.as_deref(),
        ));
    }
    let parsed: PasswordResetCompleted =
        serde_json::from_str(&response.body).map_err(|_| invalid_auth_server_response())?;
    if !parsed.ok {
        return Err(invalid_auth_server_response());
    }
    Ok(parsed)
}

/// Accepts an invite and creates the invited account (`POST /api/v1/auth/invite/accept`).
///
/// Unauthenticated; no session cookies are set by this endpoint.
pub async fn accept_invite(
    client: &Client,
    base_url: &str,
    token: &str,
    display_name: &str,
    password: &str,
) -> Result<InviteAccepted, ApiErrorPayload> {
    let token = validate_auth_token(token)?;
    let display_name = validate_auth_display_name(display_name)?;
    let password = validate_auth_new_password(password)?;
    let response = public_auth_post(
        client,
        base_url,
        "/api/v1/auth/invite/accept",
        serde_json::json!({
            "token": token,
            "display_name": display_name,
            "password": password,
        }),
    )
    .await?;
    if response.status != 200 {
        return Err(error_from_response(
            response.status,
            &response.body,
            response.request_id.as_deref(),
        ));
    }
    let parsed: InviteAccepted =
        serde_json::from_str(&response.body).map_err(|_| invalid_auth_server_response())?;
    if parsed.account.id.trim().is_empty() || parsed.account.email.trim().is_empty() {
        return Err(invalid_auth_server_response());
    }
    Ok(parsed)
}

/// Checks server liveness (`GET /health/live`).
pub async fn check_health(client: &Client, base_url: &str) -> Result<ApiResponse, ApiErrorPayload> {
    execute_http(
        client,
        base_url,
        None,
        &ProxyRequest {
            idempotency_key: None,
            if_match_revision: None,
            method: "GET".to_owned(),
            path: "/health/live".to_owned(),
            body: None,
            multipart: None,
            response_binary: false,
        },
    )
    .await
}

/// Fetches `/api/v1/auth/me` with the supplied credential.
pub async fn fetch_me(
    client: &Client,
    base_url: &str,
    credential: &StoredCredential,
) -> Result<ApiResponse, ApiErrorPayload> {
    execute_http(
        client,
        base_url,
        Some(credential),
        &ProxyRequest {
            idempotency_key: None,
            if_match_revision: None,
            method: "GET".to_owned(),
            path: "/api/v1/auth/me".to_owned(),
            body: None,
            multipart: None,
            response_binary: false,
        },
    )
    .await
}

/// Validates a PAT against `/api/v1/auth/me` before storing it in the keyring.
pub async fn login_with_pat(
    client: &Client,
    base_url: &str,
    raw_token: &str,
) -> Result<(StoredCredential, String), ApiErrorPayload> {
    let token = validate_pat_input(raw_token)?;
    let credential = StoredCredential::Pat { token };
    let response = fetch_me(client, base_url, &credential).await?;
    if response.status == 200 {
        Ok((credential, response.body))
    } else {
        Err(error_from_response(
            response.status,
            &response.body,
            response.request_id.as_deref(),
        ))
    }
}

fn validate_login_fields(email: &str, password: &str) -> Result<(String, String), ApiErrorPayload> {
    let email = email.trim();
    if email.is_empty()
        || email.len() > 254
        || !email.contains('@')
        || email.chars().any(char::is_control)
    {
        return Err(ApiErrorPayload::new(
            "invalid_credentials",
            "Enter a valid email address and password.",
        ));
    }
    if password.is_empty() || password.len() > 1024 || password.contains('\0') {
        return Err(ApiErrorPayload::new(
            "invalid_credentials",
            "Enter a valid email address and password.",
        ));
    }
    Ok((email.to_owned(), password.to_owned()))
}

/// Signs in with email + password against `/api/v1/auth/login`, capturing session cookies.
///
/// The Rust proxy performs the cookie/CSRF exchange; the WebView never sees session cookies.
pub async fn login_with_password(
    client: &Client,
    base_url: &str,
    email: &str,
    password: &str,
) -> Result<(StoredCredential, String), ApiErrorPayload> {
    let (email, password) = validate_login_fields(email, password)?;
    let url = resolve_api_url(base_url, "/api/v1/auth/login")?;
    let response = client
        .post(url)
        .header(ACCEPT, "application/json")
        .json(&serde_json::json!({ "email": email, "password": password }))
        .send()
        .await
        .map_err(|error| map_reqwest_error(&error))?;
    let status = response.status().as_u16();
    let headers = response.headers().clone();
    let body = response
        .text()
        .await
        .map_err(|error| map_reqwest_error(&error))?;
    if status != 200 {
        return Err(error_from_response(status, &body, None));
    }
    let set_cookies: Vec<String> = headers
        .get_all("set-cookie")
        .iter()
        .filter_map(|value| value.to_str().ok().map(str::to_owned))
        .collect();
    let Some(session_cookie) = extract_cookie(&set_cookies, "atrium_session") else {
        return Err(ApiErrorPayload::new(
            "invalid_server_response",
            "The server did not return a session cookie.",
        ));
    };
    let Some(csrf_token) = extract_cookie(&set_cookies, "atrium_csrf") else {
        return Err(ApiErrorPayload::new(
            "invalid_server_response",
            "The server did not return a CSRF cookie.",
        ));
    };
    let credential = StoredCredential::Session {
        session_cookie,
        csrf_token,
    };
    credential.validate()?;
    Ok((credential, body))
}

/// Best-effort server-side session logout.
pub async fn logout_session(
    client: &Client,
    base_url: &str,
    credential: &StoredCredential,
) -> bool {
    let Ok(response) = execute_http(
        client,
        base_url,
        Some(credential),
        &ProxyRequest {
            idempotency_key: None,
            if_match_revision: None,
            method: "POST".to_owned(),
            path: "/api/v1/auth/logout".to_owned(),
            body: Some(serde_json::json!({})),
            multipart: None,
            response_binary: false,
        },
    )
    .await
    else {
        return false;
    };
    response.status == 200
}

/// Best-effort server-side PAT revocation using the PAT's own token id.
pub async fn revoke_pat(client: &Client, base_url: &str, token: &str) -> bool {
    let credential = StoredCredential::Pat {
        token: token.to_owned(),
    };
    let Ok(me) = fetch_me(client, base_url, &credential).await else {
        return false;
    };
    if me.status != 200 {
        return false;
    }
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&me.body) else {
        return false;
    };
    let Some(token_id) = value
        .pointer("/principal/token_id")
        .and_then(serde_json::Value::as_str)
    else {
        return false;
    };
    let Ok(parsed) = uuid::Uuid::parse_str(token_id) else {
        return false;
    };
    let path = format!("/api/v1/me/tokens/{}", parsed.hyphenated());
    let Ok(response) = execute_http(
        client,
        base_url,
        Some(&credential),
        &ProxyRequest {
            idempotency_key: None,
            if_match_revision: None,
            method: "DELETE".to_owned(),
            path,
            body: None,
            multipart: None,
            response_binary: false,
        },
    )
    .await
    else {
        return false;
    };
    matches!(response.status, 200 | 202 | 204 | 404)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::thread;

    #[derive(Debug, Clone)]
    struct CapturedRequest {
        head: String,
        body: String,
    }

    fn spawn_one_shot_server(
        status_line: &'static str,
        headers: Vec<(&'static str, &'static str)>,
        body: &'static str,
    ) -> (String, Arc<Mutex<Option<CapturedRequest>>>) {
        spawn_bytes_server(status_line, headers, body.as_bytes())
    }

    fn spawn_bytes_server(
        status_line: &'static str,
        headers: Vec<(&'static str, &'static str)>,
        body: &'static [u8],
    ) -> (String, Arc<Mutex<Option<CapturedRequest>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind test server");
        let addr = listener.local_addr().expect("local addr");
        let captured = Arc::new(Mutex::new(None));
        let captured_clone = Arc::clone(&captured);
        thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buffer = Vec::new();
                let mut chunk = [0u8; 4096];
                let mut header_end = None;
                loop {
                    match stream.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(read) => {
                            buffer.extend_from_slice(&chunk[..read]);
                            if let Some(position) =
                                buffer.windows(4).position(|window| window == b"\r\n\r\n")
                            {
                                header_end = Some(position + 4);
                                break;
                            }
                        }
                    }
                }
                let header_end = header_end.unwrap_or(buffer.len());
                let head = String::from_utf8_lossy(&buffer[..header_end]).into_owned();
                let content_length = head
                    .lines()
                    .find_map(|line| {
                        let lower = line.to_ascii_lowercase();
                        lower
                            .strip_prefix("content-length:")
                            .and_then(|value| value.trim().parse::<usize>().ok())
                    })
                    .unwrap_or(0);
                while buffer.len() < header_end + content_length {
                    match stream.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(read) => buffer.extend_from_slice(&chunk[..read]),
                    }
                }
                let body_bytes =
                    &buffer[header_end..(header_end + content_length).min(buffer.len())];
                let request_body = String::from_utf8_lossy(body_bytes).into_owned();
                if let Ok(mut guard) = captured_clone.lock() {
                    *guard = Some(CapturedRequest {
                        head,
                        body: request_body,
                    });
                }
                let mut response = format!("HTTP/1.1 {status_line}\r\n");
                for (name, value) in headers {
                    response.push_str(&format!("{name}: {value}\r\n"));
                }
                response.push_str(&format!("content-length: {}\r\n", body.len()));
                response.push_str("connection: close\r\n\r\n");
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.write_all(body);
                let _ = stream.flush();
            }
        });
        (format!("http://{addr}"), captured)
    }

    #[tokio::test]
    async fn authenticated_preview_preserves_binary_bytes() {
        let (base, captured) = spawn_bytes_server(
            "200 OK",
            vec![
                ("content-type", "image/png"),
                ("x-atrium-preview-state", "available"),
            ],
            b"\x89PNG\r\n\x1a\n",
        );
        let credential = StoredCredential::Session {
            session_cookie: "sess".to_owned(),
            csrf_token: "csrf".to_owned(),
        };
        let request = serde_json::from_value::<ProxyRequest>(serde_json::json!({
            "method": "GET",
            "path": "/api/v1/artifacts/0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f20/preview",
        }))
        .unwrap();
        let response = execute_http(ApiClient::new().http(), &base, Some(&credential), &request)
            .await
            .unwrap();
        assert!(captured
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .head
            .contains("atrium_session=sess"));
        assert_eq!(response.body, "iVBORw0KGgo=");
        assert_eq!(
            serde_json::to_value(response).unwrap()["preview_state"],
            "available"
        );
    }

    #[tokio::test]
    async fn preview_proxy_preserves_placeholder_health_and_sanitized_html() {
        let client = ApiClient::new();
        for state in ["missing", "corrupt", "available"] {
            let (base, _) = spawn_one_shot_server(
                "200 OK",
                vec![
                    ("content-type", "text/html; charset=utf-8"),
                    ("x-atrium-preview-state", state),
                ],
                "<h1>Preview</h1>",
            );
            let request = serde_json::from_value::<ProxyRequest>(serde_json::json!({
                "method": "GET",
                "path": "/api/v1/design/variants/0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f20/preview",
            }))
            .unwrap();
            let response = execute_http(client.http(), &base, None, &request)
                .await
                .unwrap();
            assert_eq!(response.body, "<h1>Preview</h1>");
            assert_eq!(
                serde_json::to_value(response).unwrap()["preview_state"],
                state
            );
        }
    }

    #[test]
    fn auth_headers_never_put_tokens_in_urls() {
        let pat = StoredCredential::Pat {
            token: "atr_pat_TEST_0123456789abcdef".to_owned(),
        };
        let headers = auth_headers(&pat, &Method::GET).unwrap();
        assert_eq!(
            headers.get("authorization").map(String::as_str),
            Some("Bearer atr_pat_TEST_0123456789abcdef")
        );
        assert!(!headers.contains_key("x-csrf-token"));

        let session = StoredCredential::Session {
            session_cookie: "sess".to_owned(),
            csrf_token: "csrf".to_owned(),
        };
        let get_headers = auth_headers(&session, &Method::GET).unwrap();
        assert_eq!(
            get_headers.get("cookie").map(String::as_str),
            Some("atrium_session=sess; atrium_csrf=csrf")
        );
        assert!(!get_headers.contains_key("x-csrf-token"));
        let post_headers = auth_headers(&session, &Method::POST).unwrap();
        assert_eq!(
            post_headers.get("x-csrf-token").map(String::as_str),
            Some("csrf")
        );
    }

    #[test]
    fn methods_are_allowlisted() {
        assert_eq!(parse_method("get").unwrap(), Method::GET);
        assert_eq!(parse_method("PATCH").unwrap(), Method::PATCH);
        assert!(parse_method("TRACE").is_err());
        assert!(parse_method("CONNECT").is_err());
        assert!(parse_method("").is_err());
    }

    #[test]
    fn set_cookie_extraction_is_strict() {
        let cookies = vec![
            "atrium_session=abc123; HttpOnly; Secure; SameSite=Lax; Path=/".to_owned(),
            "atrium_csrf=csrf456; Secure; SameSite=Lax; Path=/".to_owned(),
            "other=value".to_owned(),
        ];
        assert_eq!(
            extract_cookie(&cookies, "atrium_session").as_deref(),
            Some("abc123")
        );
        assert_eq!(
            extract_cookie(&cookies, "atrium_csrf").as_deref(),
            Some("csrf456")
        );
        assert_eq!(extract_cookie(&cookies, "missing"), None);
        assert_eq!(
            extract_cookie(
                &["atrium_session=bad,value; Path=/".to_owned()],
                "atrium_session"
            ),
            None
        );
        assert_eq!(
            extract_cookie(
                &["atrium_session=bad\nvalue; Path=/".to_owned()],
                "atrium_session"
            ),
            None
        );
    }

    #[test]
    fn error_envelope_is_parsed_without_echoing_unknown_bodies() {
        let payload = error_from_response(
            403,
            r#"{"error":{"code":"csrf_failed","message":"CSRF token mismatch.","request_id":"req-1","retryable":false}}"#,
            None,
        );
        assert_eq!(payload.code, "csrf_failed");
        assert_eq!(payload.message, "CSRF token mismatch.");
        assert_eq!(payload.status, Some(403));
        assert_eq!(payload.request_id.as_deref(), Some("req-1"));
        assert!(!payload.retryable);

        let fallback = error_from_response(503, "<html>bad gateway</html>", Some("req-2"));
        assert_eq!(fallback.code, "internal_error");
        assert!(fallback.retryable);
        assert_eq!(fallback.request_id.as_deref(), Some("req-2"));
        assert!(!fallback.message.contains("html"));
    }

    #[tokio::test]
    async fn pat_login_uses_bearer_header_and_validates_against_auth_me() {
        let (base, captured) = spawn_one_shot_server(
            "200 OK",
            vec![("content-type", "application/json")],
            r#"{"account":{"id":"acc"},"principal":{"kind":"pat"},"available_projects":[]}"#,
        );
        let client = ApiClient::new();
        let token = "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz";
        let (credential, body) = login_with_pat(client.http(), &base, token).await.unwrap();
        assert!(matches!(credential, StoredCredential::Pat { .. }));
        assert!(body.contains("\"account\""));
        let captured = captured.lock().unwrap().clone().expect("request captured");
        let head_lower = captured.head.to_ascii_lowercase();
        assert!(head_lower.starts_with("get /api/v1/auth/me http/1.1"));
        assert!(head_lower.contains(&format!(
            "authorization: bearer {}",
            token.to_ascii_lowercase()
        )));
        assert!(!captured.head.contains("?token"));
    }

    #[tokio::test]
    async fn pat_login_rejects_invalid_token_and_agent_tokens() {
        let (base, _captured) = spawn_one_shot_server(
            "401 Unauthorized",
            vec![("content-type", "application/json")],
            r#"{"error":{"code":"invalid_token","message":"Token is invalid.","request_id":"req-1","retryable":false}}"#,
        );
        let client = ApiClient::new();
        let error = login_with_pat(client.http(), &base, "atr_pat_TEST_0123456789abcdef")
            .await
            .unwrap_err();
        assert_eq!(error.code, "invalid_token");
        assert_eq!(error.status, Some(401));
        let error = login_with_pat(client.http(), &base, "atr_agt_TEST_0123456789abcdef")
            .await
            .unwrap_err();
        assert_eq!(error.code, "invalid_token_format");
    }

    #[tokio::test]
    async fn password_login_captures_session_cookies_from_set_cookie() {
        let (base, captured) = spawn_one_shot_server(
            "200 OK",
            vec![
                ("content-type", "application/json"),
                (
                    "set-cookie",
                    "atrium_session=sess-secret; HttpOnly; Secure; SameSite=Lax; Path=/",
                ),
                (
                    "set-cookie",
                    "atrium_csrf=csrf-secret; Secure; SameSite=Lax; Path=/",
                ),
            ],
            r#"{"account":{"id":"acc"},"principal":{"kind":"session"},"csrf_token":"csrf-secret","available_projects":[]}"#,
        );
        let client = ApiClient::new();
        let (credential, body) = login_with_password(
            client.http(),
            &base,
            "owner@example.test",
            "correct horse battery staple",
        )
        .await
        .unwrap();
        assert_eq!(
            credential,
            StoredCredential::Session {
                session_cookie: "sess-secret".to_owned(),
                csrf_token: "csrf-secret".to_owned(),
            }
        );
        assert!(body.contains("\"csrf_token\""));
        let captured = captured.lock().unwrap().clone().expect("request captured");
        assert!(captured
            .head
            .to_ascii_lowercase()
            .starts_with("post /api/v1/auth/login"));
        assert!(captured.body.contains("owner@example.test"));
    }

    #[tokio::test]
    async fn proxy_encodes_a_numeric_revision_as_a_weak_if_match() {
        let (base, captured) = spawn_one_shot_server(
            "409 Conflict",
            vec![("content-type", "application/json")],
            r#"{"error":{"code":"revision_conflict","details":{"revision":6}}}"#,
        );
        let request = |revision: serde_json::Value| {
            serde_json::from_value::<ProxyRequest>(serde_json::json!({
                "method": "POST",
                "path": "/api/v1/runs/r1/cancel",
                "body": { "reason": "Stop" },
                "if_match_revision": revision,
            }))
        };
        for invalid in [
            serde_json::json!("5\r\nX-Injected: test"),
            serde_json::json!("*"),
            serde_json::json!(-1),
            serde_json::json!(5.5),
        ] {
            assert!(request(invalid).is_err());
        }
        let valid = request(serde_json::json!(5)).unwrap();
        let response = execute_http(ApiClient::new().http(), &base, None, &valid)
            .await
            .unwrap();
        assert_eq!(response.status, 409);
        assert!(response.body.contains("revision_conflict"));
        let captured = captured.lock().unwrap().clone().unwrap();
        assert!(captured
            .head
            .lines()
            .any(|line| line.eq_ignore_ascii_case("if-match: W/\"5\"")));
        assert!(!captured.body.contains("if_match_revision"));
    }

    #[tokio::test]
    async fn proxy_forwards_only_a_validated_idempotency_key() {
        let (base, captured) = spawn_one_shot_server(
            "201 Created",
            vec![("content-type", "application/json")],
            "{}",
        );
        let client = ApiClient::new();
        let request = |key: &str| {
            serde_json::from_value::<ProxyRequest>(serde_json::json!({
                "method": "POST",
                "path": "/api/v1/projects/p/design/studies",
                "body": { "title": "Example" },
                "idempotency_key": key,
            }))
        };
        for invalid in ["", "key\r\nX-Injected: test", &"a".repeat(201)] {
            assert!(request(invalid).is_err());
        }
        let valid = request("desktop-design_study:abc-123").unwrap();
        execute_http(client.http(), &base, None, &valid)
            .await
            .unwrap();
        let captured = captured.lock().unwrap().clone().unwrap();
        assert!(captured
            .head
            .to_lowercase()
            .contains("idempotency-key: desktop-design_study:abc-123"));
        assert!(!captured.body.contains("idempotency_key"));
    }

    #[tokio::test]
    async fn proxy_request_rejects_traversal_and_worker_paths_before_network() {
        let client = ApiClient::new();
        let error = execute_http(
            client.http(),
            "https://atrium.example.test",
            None,
            &ProxyRequest {
                idempotency_key: None,
                if_match_revision: None,
                method: "GET".to_owned(),
                path: "/api/v1/worker/claim".to_owned(),
                body: None,
                multipart: None,
                response_binary: false,
            },
        )
        .await
        .unwrap_err();
        assert_eq!(error.code, "invalid_path");
    }

    #[tokio::test]
    async fn session_logout_sends_csrf_header_and_json_body() {
        let (base, captured) = spawn_one_shot_server(
            "200 OK",
            vec![("content-type", "application/json")],
            r#"{"logged_out":true}"#,
        );
        let client = ApiClient::new();
        let session = StoredCredential::Session {
            session_cookie: "sess".to_owned(),
            csrf_token: "csrf".to_owned(),
        };
        assert!(logout_session(client.http(), &base, &session).await);
        let captured = captured.lock().unwrap().clone().expect("request captured");
        let head_lower = captured.head.to_ascii_lowercase();
        assert!(head_lower.starts_with("post /api/v1/auth/logout"));
        assert!(head_lower.contains("x-csrf-token: csrf"));
        assert!(head_lower.contains("cookie: atrium_session=sess; atrium_csrf=csrf"));
        assert_eq!(captured.body.trim(), "{}");
    }

    #[tokio::test]
    async fn password_forgot_posts_json_unauthenticated_and_accepts_202() {
        let (base, captured) = spawn_one_shot_server(
            "202 Accepted",
            vec![("content-type", "application/json")],
            r#"{"accepted":true}"#,
        );
        let client = ApiClient::new();
        let accepted = request_password_reset(client.http(), &base, "  Owner@Example.test ")
            .await
            .unwrap();
        assert!(accepted.accepted);
        let captured = captured.lock().unwrap().clone().expect("request captured");
        let head_lower = captured.head.to_ascii_lowercase();
        assert!(head_lower.starts_with("post /api/v1/auth/password/forgot"));
        assert!(!head_lower.contains("authorization:"));
        assert!(!head_lower.contains("cookie:"));
        assert!(!head_lower.contains("x-csrf-token:"));
        let body: serde_json::Value = serde_json::from_str(&captured.body).unwrap();
        assert_eq!(body, serde_json::json!({ "email": "Owner@Example.test" }));
    }

    #[tokio::test]
    async fn password_reset_posts_token_and_new_password_in_json_body() {
        let (base, captured) = spawn_one_shot_server(
            "200 OK",
            vec![("content-type", "application/json")],
            r#"{"ok":true}"#,
        );
        let client = ApiClient::new();
        let completed = reset_password(
            client.http(),
            &base,
            "reset-token-0123456789",
            "a long replacement passphrase",
        )
        .await
        .unwrap();
        assert!(completed.ok);
        let captured = captured.lock().unwrap().clone().expect("request captured");
        let head_lower = captured.head.to_ascii_lowercase();
        assert!(head_lower.starts_with("post /api/v1/auth/password/reset"));
        assert!(!head_lower.contains("authorization:"));
        let body: serde_json::Value = serde_json::from_str(&captured.body).unwrap();
        assert_eq!(
            body,
            serde_json::json!({
                "token": "reset-token-0123456789",
                "new_password": "a long replacement passphrase"
            })
        );
        assert!(!captured.head.contains("reset-token-0123456789"));
    }

    #[tokio::test]
    async fn invite_accept_posts_contract_fields_and_returns_account() {
        let (base, captured) = spawn_one_shot_server(
            "200 OK",
            vec![("content-type", "application/json")],
            r#"{"account":{"id":"0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02","email":"invitee@example.test","display_name":"Invitee","global_role":"member","status":"active","revision":1,"created_at":"2026-12-16T10:00:00.000Z","updated_at":"2026-12-16T10:00:00.000Z"}}"#,
        );
        let client = ApiClient::new();
        let accepted = accept_invite(
            client.http(),
            &base,
            "invite-token-0123456789",
            "  Invitee  ",
            "another long passphrase",
        )
        .await
        .unwrap();
        assert_eq!(accepted.account.email, "invitee@example.test");
        assert_eq!(accepted.account.display_name, "Invitee");
        let captured = captured.lock().unwrap().clone().expect("request captured");
        assert!(captured
            .head
            .to_ascii_lowercase()
            .starts_with("post /api/v1/auth/invite/accept"));
        let body: serde_json::Value = serde_json::from_str(&captured.body).unwrap();
        assert_eq!(
            body,
            serde_json::json!({
                "token": "invite-token-0123456789",
                "display_name": "Invitee",
                "password": "another long passphrase"
            })
        );
    }

    #[tokio::test]
    async fn public_auth_helpers_propagate_typed_errors_and_reject_bad_input_before_network() {
        let (base, _captured) = spawn_one_shot_server(
            "422 Unprocessable Entity",
            vec![("content-type", "application/json")],
            r#"{"error":{"code":"validation_failed","message":"Request validation failed.","request_id":"req-9","retryable":false}}"#,
        );
        let client = ApiClient::new();
        let error = reset_password(
            client.http(),
            &base,
            "bad-token",
            "new password long enough",
        )
        .await
        .unwrap_err();
        assert_eq!(error.code, "validation_failed");
        assert_eq!(error.status, Some(422));
        assert_eq!(error.request_id.as_deref(), Some("req-9"));

        // Local validation rejects malformed/oversized input before any network request.
        for (email, code) in [
            ("", "invalid_email"),
            ("not-an-email", "invalid_email"),
            ("user name@example.test", "invalid_email"),
            (
                &format!("{}@example.test", "a".repeat(260)),
                "invalid_email",
            ),
        ] {
            let error = request_password_reset(client.http(), "http://127.0.0.1:9", email)
                .await
                .unwrap_err();
            assert_eq!(error.code, code);
        }
        let long_token = "a".repeat(MAX_AUTH_TOKEN_CHARS + 1);
        assert_eq!(
            reset_password(
                client.http(),
                "http://127.0.0.1:9",
                &long_token,
                "valid password value"
            )
            .await
            .unwrap_err()
            .code,
            "invalid_token_input"
        );
        assert_eq!(
            reset_password(
                client.http(),
                "http://127.0.0.1:9",
                "token value with space",
                "valid pass"
            )
            .await
            .unwrap_err()
            .code,
            "invalid_token_input"
        );
        assert_eq!(
            accept_invite(
                client.http(),
                "http://127.0.0.1:9",
                "token",
                "  ",
                "valid pass"
            )
            .await
            .unwrap_err()
            .code,
            "invalid_display_name"
        );
        assert_eq!(
            accept_invite(client.http(), "http://127.0.0.1:9", "token", "Name", "")
                .await
                .unwrap_err()
                .code,
            "invalid_password"
        );
    }

    #[test]
    fn multipart_rebuild_encodes_fields_and_decoded_files_without_base64_leak() {
        let uploaded = b"synthetic-png-original-bytes";
        let multipart = ProxyMultipart {
            fields: vec![
                ProxyMultipartField {
                    name: "title".to_owned(),
                    value: "Checkout reference".to_owned(),
                },
                ProxyMultipartField {
                    name: "regions".to_owned(),
                    value: r#"[{"x":0.1}]"#.to_owned(),
                },
            ],
            files: vec![ProxyMultipartFile {
                name: "file".to_owned(),
                filename: "reference.png".to_owned(),
                content_type: Some("image/png".to_owned()),
                data_base64: base64::engine::general_purpose::STANDARD.encode(uploaded),
            }],
        };
        let body = build_multipart_body(&multipart, "atrium-proxy-test").expect("multipart");
        let text = String::from_utf8(body).expect("utf8 multipart");
        assert!(text.starts_with("--atrium-proxy-test\r\n"));
        assert!(text.contains(
            "name=\"title\"\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nCheckout reference\r\n"
        ));
        assert!(text.contains("name=\"regions\""));
        assert!(text.contains(
            "name=\"file\"; filename=\"reference.png\"\r\nContent-Type: image/png\r\n\r\nsynthetic-png-original-bytes\r\n"
        ));
        assert!(text.ends_with("--atrium-proxy-test--\r\n"));
        let encoded = base64::engine::general_purpose::STANDARD.encode(uploaded);
        assert!(!text.contains(&encoded));

        let invalid_base64 = ProxyMultipart {
            fields: Vec::new(),
            files: vec![ProxyMultipartFile {
                name: "file".to_owned(),
                filename: "bad.png".to_owned(),
                content_type: Some("image/png".to_owned()),
                data_base64: "not base64!!!".to_owned(),
            }],
        };
        assert_eq!(
            build_multipart_body(&invalid_base64, "b").unwrap_err().code,
            "malformed_request"
        );
        let path_filename = ProxyMultipart {
            fields: Vec::new(),
            files: vec![ProxyMultipartFile {
                name: "file".to_owned(),
                filename: "../escape.png".to_owned(),
                content_type: Some("image/png".to_owned()),
                data_base64: base64::engine::general_purpose::STANDARD.encode(b"x"),
            }],
        };
        assert_eq!(
            build_multipart_body(&path_filename, "b").unwrap_err().code,
            "malformed_request"
        );
        let too_many_fields = ProxyMultipart {
            fields: (0..=MAX_MULTIPART_PARTS)
                .map(|index| ProxyMultipartField {
                    name: format!("field_{index}"),
                    value: "value".to_owned(),
                })
                .collect(),
            files: Vec::new(),
        };
        assert_eq!(
            build_multipart_body(&too_many_fields, "b")
                .unwrap_err()
                .code,
            "malformed_request"
        );
    }

    #[tokio::test]
    async fn proxy_request_rebuilds_multipart_and_returns_binary_base64() {
        let (base, captured) = spawn_one_shot_server(
            "200 OK",
            vec![("content-type", "image/png"), ("etag", "\"sha256:abc\"")],
            "synthetic-png-response",
        );
        let client = ApiClient::new();
        let uploaded = b"synthetic-png-original-bytes";
        let request = ProxyRequest {
            idempotency_key: None,
            if_match_revision: None,
            method: "POST".to_owned(),
            path: "/api/v1/projects/proj/briefs/brief/images".to_owned(),
            body: None,
            multipart: Some(ProxyMultipart {
                fields: vec![ProxyMultipartField {
                    name: "title".to_owned(),
                    value: "Reference".to_owned(),
                }],
                files: vec![ProxyMultipartFile {
                    name: "file".to_owned(),
                    filename: "reference.png".to_owned(),
                    content_type: Some("image/png".to_owned()),
                    data_base64: base64::engine::general_purpose::STANDARD.encode(uploaded),
                }],
            }),
            response_binary: false,
        };
        let response = execute_http(client.http(), &base, None, &request)
            .await
            .expect("multipart request");
        assert_eq!(response.status, 200);
        assert_eq!(response.body, "synthetic-png-response");
        assert!(response.body_base64.is_none());
        let captured = captured.lock().unwrap().clone().expect("request captured");
        let head_lower = captured.head.to_ascii_lowercase();
        assert!(head_lower.starts_with("post /api/v1/projects/proj/briefs/brief/images"));
        assert!(head_lower.contains("content-type: multipart/form-data; boundary=atrium-proxy-"));
        assert!(captured.body.contains("name=\"title\""));
        assert!(captured.body.contains("Reference"));
        assert!(captured.body.contains("filename=\"reference.png\""));
        assert!(captured.body.contains("synthetic-png-original-bytes"));

        let (binary_base, _captured) = spawn_one_shot_server(
            "200 OK",
            vec![("content-type", "image/png")],
            "synthetic-png-binary-response",
        );
        let binary_request = ProxyRequest {
            idempotency_key: None,
            if_match_revision: None,
            method: "GET".to_owned(),
            path: "/api/v1/projects/proj/briefs/brief/images/image/content".to_owned(),
            body: None,
            multipart: None,
            response_binary: true,
        };
        let binary_response = execute_http(client.http(), &binary_base, None, &binary_request)
            .await
            .expect("binary response");
        assert_eq!(binary_response.status, 200);
        assert!(binary_response.body.is_empty());
        assert_eq!(binary_response.content_type.as_deref(), Some("image/png"));
        let encoded = binary_response.body_base64.expect("base64 body");
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(encoded.as_bytes())
            .expect("base64 decodes");
        assert_eq!(decoded, b"synthetic-png-binary-response");

        let (missing_base, _) = spawn_one_shot_server(
            "404 Not Found",
            vec![("content-type", "application/json")],
            r#"{"error":{"code":"not_found"}}"#,
        );
        let missing = execute_http(client.http(), &missing_base, None, &binary_request)
            .await
            .expect("typed error");
        assert_eq!(missing.status, 404);
        assert!(missing.body_base64.is_none());
        assert!(missing.body.contains("not_found"));
    }

    #[tokio::test]
    async fn password_change_rotates_session_cookie_and_csrf_from_set_cookie() {
        let (base, captured) = spawn_one_shot_server(
            "200 OK",
            vec![
                ("content-type", "application/json"),
                (
                    "set-cookie",
                    "atrium_session=rotated-session; HttpOnly; Secure; SameSite=Lax; Path=/",
                ),
                (
                    "set-cookie",
                    "atrium_csrf=rotated-csrf; Secure; SameSite=Lax; Path=/",
                ),
            ],
            r#"{"account":{"id":"acc"},"principal":{"kind":"session"},"csrf_token":"rotated-csrf","available_projects":[]}"#,
        );
        let client = ApiClient::new();
        let session = StoredCredential::Session {
            session_cookie: "old-session".to_owned(),
            csrf_token: "old-csrf".to_owned(),
        };
        let request = ProxyRequest {
            idempotency_key: None,
            if_match_revision: None,
            method: "POST".to_owned(),
            path: "/api/v1/auth/change-password".to_owned(),
            body: Some(serde_json::json!({
                "current_password": "old passphrase",
                "new_password": "new passphrase long enough",
            })),
            multipart: None,
            response_binary: false,
        };
        let (response, set_cookies) =
            execute_http_with_cookies(client.http(), &base, Some(&session), &request)
                .await
                .unwrap();
        assert_eq!(response.status, 200);
        let rotated = rotated_session_credential(&set_cookies, &session).expect("rotation");
        assert_eq!(
            rotated,
            StoredCredential::Session {
                session_cookie: "rotated-session".to_owned(),
                csrf_token: "rotated-csrf".to_owned(),
            }
        );
        assert!(rotated_session_credential(&[], &session).is_none());
        let pat = StoredCredential::Pat {
            token: "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz".to_owned(),
        };
        assert!(rotated_session_credential(&set_cookies, &pat).is_none());
        let captured = captured.lock().unwrap().clone().expect("request captured");
        let head_lower = captured.head.to_ascii_lowercase();
        assert!(head_lower.starts_with("post /api/v1/auth/change-password"));
        assert!(head_lower.contains("x-csrf-token: old-csrf"));
        assert!(head_lower.contains("cookie: atrium_session=old-session; atrium_csrf=old-csrf"));
    }

    #[test]
    fn password_change_route_and_revocation_gate_are_precise() {
        assert!(is_password_change_request(
            "POST",
            "/api/v1/auth/change-password"
        ));
        assert!(is_password_change_request(
            "post",
            "/api/v1/auth/password/change"
        ));
        assert!(!is_password_change_request(
            "GET",
            "/api/v1/auth/change-password"
        ));
        assert!(!is_password_change_request("POST", "/api/v1/tasks/1/queue"));

        assert!(!should_revoke_on_unauthorized(
            401,
            r#"{"error":{"code":"invalid_credentials","message":"Current password is incorrect."}}"#
        ));
        assert!(should_revoke_on_unauthorized(
            401,
            r#"{"error":{"code":"session_expired","message":"Session expired."}}"#
        ));
        assert!(should_revoke_on_unauthorized(
            401,
            r#"{"error":{"code":"invalid_token","message":"Token invalid."}}"#
        ));
        assert!(should_revoke_on_unauthorized(401, "not json"));
        assert!(!should_revoke_on_unauthorized(403, "{}"));
    }
}

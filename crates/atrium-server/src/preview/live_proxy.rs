//! Authenticated, signed-URL proxy for bounded live-preview sessions (P9-10 follow-up).
//!
//! - Disabled unless live preview is explicitly enabled with a dedicated preview origin, the
//!   preview origin differs from the application origin, and `ATRIUM_LIVE_PREVIEW_PROXY_SECRET`
//!   (32+ chars) is configured.
//! - Per-session signed URL: `HMAC-SHA256(secret, "live-preview:v1:<session>:<expires_ms>")` in
//!   the path. Verification is constant-time and re-checks persisted session status, expiry and
//!   active project on every request.
//! - Upstream is restricted to a loopback plain-HTTP instance URL from the session row. Browser
//!   cookies, authorization headers and other request headers are never forwarded.
//! - Responses get a strict CSP with `frame-ancestors` limited to the app origin, `no-store`,
//!   `nosniff` and `Referrer-Policy: no-referrer`; HTML root-relative attributes are prefixed into
//!   the session proxy path so assets and navigation stay inside the signed session.

use std::time::Duration;

use atrium_contracts::preview::{
    LivePreviewSessionStatus, LivePreviewSessionView, LivePreviewStatusView,
};
use atrium_contracts::time::Timestamp;
use axum::body::Body;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::response::Response;
use reqwest::redirect::Policy as RedirectPolicy;
use sha2::{Digest, Sha256};
use sqlx::Row;
use time::Duration as TimeDuration;
use url::{Host, Url};
use uuid::Uuid;

use crate::AppState;
use crate::api::http::{database_error, timestamp_from_datetime};
use crate::auth::{RateLimitPolicy, RequestContext};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::preview::PreviewConfig;

/// Maximum bytes read from one proxied live-preview response.
pub const MAX_LIVE_PREVIEW_PROXY_BYTES: usize = 5 * 1024 * 1024;
const PROXY_TIMEOUT: Duration = Duration::from_secs(10);
const PROXY_RATE_LIMIT_MAX: usize = 600;
const PROXY_RATE_LIMIT_WINDOW_MINUTES: i64 = 1;

/// Builds the CSP header for proxied live-preview content. `frame-ancestors` is limited to the
/// preview origin itself plus the configured application origin; no wildcard is ever emitted.
#[must_use]
pub fn live_preview_proxy_csp(public_url: Option<&Url>) -> String {
    let mut ancestors = vec!["'self'".to_owned()];
    if let Some(public) = public_url {
        let origin = public.origin().ascii_serialization();
        if !ancestors.iter().any(|existing| existing == &origin) {
            ancestors.push(origin);
        }
    }
    format!(
        "default-src 'self' 'unsafe-inline' data: blob:; \
         script-src 'self' 'unsafe-inline' 'unsafe-eval' blob: data:; \
         style-src 'self' 'unsafe-inline'; \
         img-src 'self' data: blob:; \
         font-src 'self' data:; \
         connect-src 'self'; \
         frame-ancestors {}; \
         base-uri 'self'; \
         form-action 'self'",
        ancestors.join(" ")
    )
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut key_block = [0_u8; 64];
    if key.len() > 64 {
        let digest = Sha256::digest(key);
        key_block[..32].copy_from_slice(&digest);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }
    let mut inner_pad = [0x36_u8; 64];
    let mut outer_pad = [0x5c_u8; 64];
    for index in 0..64 {
        inner_pad[index] ^= key_block[index];
        outer_pad[index] ^= key_block[index];
    }
    let mut inner = Sha256::new();
    inner.update(inner_pad);
    inner.update(data);
    let inner_digest = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(outer_pad);
    outer.update(inner_digest);
    outer.finalize().into()
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    output
}

fn signature_message(session_id: Uuid, expires_at: Timestamp) -> String {
    format!("live-preview:v1:{session_id}:{}", expires_at.unix_millis())
}

/// Computes the per-session signed URL signature (lowercase hex HMAC-SHA256).
#[must_use]
pub fn sign_live_preview_url(secret: &str, session_id: Uuid, expires_at: Timestamp) -> String {
    let message = signature_message(session_id, expires_at);
    hex_encode(&hmac_sha256(secret.as_bytes(), message.as_bytes()))
}

/// Verifies a per-session signature in constant time.
#[must_use]
pub fn verify_live_preview_signature(
    secret: &str,
    session_id: Uuid,
    expires_at: Timestamp,
    signature: &str,
) -> bool {
    if signature.len() != 64 || !signature.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return false;
    }
    let expected = sign_live_preview_url(secret, session_id, expires_at);
    crate::auth::constant_time_eq(
        expected.as_bytes(),
        signature.to_ascii_lowercase().as_bytes(),
    )
}

/// Returns the absolute signed proxy URL for a ready session when the proxy is available.
#[must_use]
pub fn build_live_preview_proxy_url(
    preview: &PreviewConfig,
    secret: Option<&str>,
    session: &LivePreviewSessionView,
    now: Timestamp,
) -> Option<String> {
    let secret = secret?;
    if !preview.live_preview_available()
        || session.status != LivePreviewSessionStatus::Ready
        || session.expires_at.unix_millis() <= now.unix_millis()
    {
        return None;
    }
    let origin = preview.preview_origin.as_deref()?.trim_end_matches('/');
    let signature = sign_live_preview_url(secret, session.id.as_uuid(), session.expires_at);
    Some(format!(
        "{origin}/api/v1/preview/live/{}/{}",
        session.id.as_uuid(),
        signature
    ))
}

/// Attaches the per-session signed preview URL when the proxy is enabled for this app.
#[must_use]
pub fn attach_live_preview_url(
    state: &AppState,
    mut status: LivePreviewStatusView,
) -> LivePreviewStatusView {
    if !state.config().live_preview_proxy_available() {
        return status;
    }
    let preview = state.config().preview_config();
    let secret = state.config().preview_proxy_secret();
    let now_millis =
        i64::try_from(state.auth().now().unix_timestamp_nanos() / 1_000_000).unwrap_or(i64::MAX);
    let Ok(now) = Timestamp::from_unix_millis(now_millis) else {
        return status;
    };
    if let Some(session) = status.session.as_mut() {
        session.preview_url = build_live_preview_proxy_url(&preview, secret, session, now);
    }
    status
}

fn proxy_disabled_error(state: &AppState) -> ApiError {
    let preview = state.config().preview_config();
    let reason = if !preview.live_preview_enabled {
        "live_preview_disabled"
    } else if preview.preview_origin.is_none() {
        "live_preview_not_configured"
    } else if state.config().preview_proxy_secret().is_none() {
        "live_preview_proxy_not_configured"
    } else {
        "live_preview_proxy_disabled"
    };
    ApiError::new(
        ErrorCode::Forbidden,
        "Live preview proxy is disabled or not configured.",
    )
    .with_details(serde_json::json!({
        "reason": reason,
        "enabled": preview.live_preview_enabled,
    }))
}

fn validate_loopback_instance_url(raw: &str) -> ApiResult<Url> {
    let parsed = Url::parse(raw).map_err(|_| {
        ApiError::new(
            ErrorCode::DependencyUnavailable,
            "Live preview instance URL is invalid.",
        )
    })?;
    if parsed.scheme() != "http"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || !matches!(parsed.path(), "" | "/")
    {
        return Err(ApiError::new(
            ErrorCode::DependencyUnavailable,
            "Live preview instance URL must be loopback HTTP.",
        ));
    }
    let loopback = match parsed.host() {
        Some(Host::Ipv4(address)) => address.is_loopback(),
        Some(Host::Ipv6(address)) => address.is_loopback(),
        Some(Host::Domain(domain)) => domain.eq_ignore_ascii_case("localhost"),
        None => false,
    };
    if !loopback || parsed.port().is_none() {
        return Err(ApiError::new(
            ErrorCode::DependencyUnavailable,
            "Live preview instance URL must be loopback HTTP.",
        ));
    }
    Ok(parsed)
}

fn rewrite_root_relative_html(input: &str, prefix: &str) -> String {
    let mut output = input.to_owned();
    for attribute in ["href", "src", "action", "poster"] {
        for quote in ['"', '\''] {
            let needle = format!("{attribute}={quote}/");
            let replacement = format!("{attribute}={quote}{prefix}/");
            output = output.replace(&needle, &replacement);
        }
    }
    output = output.replace("url(/", &format!("url({prefix}/"));
    output
}

fn sanitize_content_type(raw: Option<&str>) -> String {
    let raw = raw.unwrap_or("application/octet-stream");
    let trimmed = raw
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if trimmed.is_empty()
        || trimmed.len() > 128
        || !trimmed
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'+' | b'-' | b'.'))
    {
        return "application/octet-stream".to_owned();
    }
    raw.chars()
        .filter(|character| !character.is_control() && *character != '\r' && *character != '\n')
        .take(256)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn enforce_proxy_rate_limit(
    state: &AppState,
    request_context: &RequestContext,
    session_id: Uuid,
) -> ApiResult<()> {
    let now = state.auth().now();
    let policy = RateLimitPolicy::new(
        PROXY_RATE_LIMIT_MAX,
        TimeDuration::minutes(PROXY_RATE_LIMIT_WINDOW_MINUTES),
    );
    let limiter = state.auth().rate_limiter();
    limiter
        .check(
            &format!(
                "live-preview-proxy:{session_id}:{}",
                request_context.ip_address.as_deref().unwrap_or("unknown")
            ),
            policy,
            now,
        )
        .map_err(|exceeded| {
            ApiError::new(ErrorCode::RateLimited, "Too many requests. Retry later.")
                .with_retry_after_ms(exceeded.retry_after_ms())
                .with_details(serde_json::json!({
                    "retry_after_ms": exceeded.retry_after_ms(),
                }))
        })?;
    limiter.record_failure(
        &format!(
            "live-preview-proxy:{session_id}:{}",
            request_context.ip_address.as_deref().unwrap_or("unknown")
        ),
        policy,
        now,
    );
    Ok(())
}

/// Root proxy handler (`/api/v1/preview/live/{session_id}/{signature}`).
pub(crate) async fn live_preview_proxy_root(
    State(state): State<AppState>,
    request_context: RequestContext,
    Path((session_id, signature)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    proxy_live_preview(
        state,
        request_context,
        session_id,
        signature,
        String::new(),
        request,
    )
    .await
}

/// Wildcard proxy handler (`/api/v1/preview/live/{session_id}/{signature}/{*rest}`).
pub(crate) async fn live_preview_proxy_path(
    State(state): State<AppState>,
    request_context: RequestContext,
    Path((session_id, signature, rest)): Path<(String, String, String)>,
    request: Request,
) -> ApiResult<Response> {
    proxy_live_preview(state, request_context, session_id, signature, rest, request).await
}

#[allow(clippy::too_many_lines)]
async fn proxy_live_preview(
    state: AppState,
    request_context: RequestContext,
    session_id: String,
    signature: String,
    rest: String,
    request: Request,
) -> ApiResult<Response> {
    if !state.config().live_preview_proxy_available() {
        return Err(proxy_disabled_error(&state));
    }
    let method = request.method().clone();
    if method != Method::GET && method != Method::HEAD {
        return Err(ApiError::new(
            ErrorCode::MalformedRequest,
            "Only GET and HEAD are supported by the live preview proxy.",
        ));
    }
    let session_uuid = Uuid::parse_str(&session_id).map_err(|_| ApiError::not_found())?;
    let secret = state
        .config()
        .preview_proxy_secret()
        .ok_or_else(|| proxy_disabled_error(&state))?
        .to_owned();
    let now = state.auth().now();
    let row = sqlx::query(
        "SELECT s.status, s.expires_at, s.instance_url, p.status AS project_status, p.deleted_at \
         FROM design_preview_sessions s \
         JOIN design_studies ds ON ds.id = s.study_id \
         JOIN projects p ON p.id = ds.project_id \
         WHERE s.id = $1",
    )
    .bind(session_uuid)
    .fetch_optional(state.pool())
    .await
    .map_err(|error| database_error(&error))?
    .ok_or_else(ApiError::not_found)?;
    let status: String = row
        .try_get("status")
        .map_err(|_| ApiError::internal_error())?;
    let expires_at: time::OffsetDateTime = row
        .try_get("expires_at")
        .map_err(|_| ApiError::internal_error())?;
    let instance_url: Option<String> = row
        .try_get("instance_url")
        .map_err(|_| ApiError::internal_error())?;
    let project_status: String = row
        .try_get("project_status")
        .map_err(|_| ApiError::internal_error())?;
    let project_deleted_at: Option<time::OffsetDateTime> = row
        .try_get("deleted_at")
        .map_err(|_| ApiError::internal_error())?;
    if status != "ready"
        || project_status != "active"
        || project_deleted_at.is_some()
        || expires_at <= now
    {
        return Err(ApiError::not_found());
    }
    let expires_timestamp = timestamp_from_datetime(expires_at)?;
    if !verify_live_preview_signature(&secret, session_uuid, expires_timestamp, &signature) {
        return Err(ApiError::not_found());
    }
    let instance_url = instance_url.ok_or_else(|| {
        ApiError::new(
            ErrorCode::DependencyUnavailable,
            "Live preview instance URL is unavailable.",
        )
    })?;
    let base = validate_loopback_instance_url(&instance_url)?;
    enforce_proxy_rate_limit(&state, &request_context, session_uuid)?;

    let base_text = base.as_str().trim_end_matches('/').to_owned();
    let path_suffix = if rest.is_empty() {
        "/".to_owned()
    } else {
        format!("/{}", rest.trim_start_matches('/'))
    };
    let mut target = format!("{base_text}{path_suffix}");
    if let Some(query) = request.uri().query()
        && !query.is_empty()
    {
        target.push('?');
        target.push_str(query);
    }
    let client = reqwest::Client::builder()
        .redirect(RedirectPolicy::none())
        .timeout(PROXY_TIMEOUT)
        .build()
        .map_err(|_| {
            ApiError::new(
                ErrorCode::DependencyUnavailable,
                "Live preview proxy client is unavailable.",
            )
        })?;
    // Deliberately never forward browser cookies, authorization headers or other request headers.
    let upstream = client
        .request(method.clone(), &target)
        .header(header::ACCEPT, "*/*")
        .send()
        .await
        .map_err(|_| {
            ApiError::new(
                ErrorCode::DependencyUnavailable,
                "Live preview instance is unreachable.",
            )
        })?;
    let upstream_status = upstream.status();
    let content_type = sanitize_content_type(
        upstream
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
    );
    let location = upstream
        .headers()
        .get(header::LOCATION)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let mut body = if method == Method::HEAD {
        Vec::new()
    } else {
        let mut response = upstream;
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| {
            ApiError::new(
                ErrorCode::DependencyUnavailable,
                "Live preview instance stream failed.",
            )
        })? {
            if bytes.len().saturating_add(chunk.len()) > MAX_LIVE_PREVIEW_PROXY_BYTES {
                return Err(ApiError::new(
                    ErrorCode::DependencyUnavailable,
                    "Live preview response exceeded the size limit.",
                ));
            }
            bytes.extend_from_slice(&chunk);
        }
        bytes
    };
    let prefix = format!("/api/v1/preview/live/{session_uuid}/{signature}");
    if content_type.to_ascii_lowercase().starts_with("text/html")
        && let Ok(text) = String::from_utf8(std::mem::take(&mut body))
    {
        body = rewrite_root_relative_html(&text, &prefix).into_bytes();
    }
    let mut builder = Response::builder()
        .status(StatusCode::from_u16(upstream_status.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY));
    builder = builder.header(header::CONTENT_TYPE, content_type);
    builder = builder.header(header::CONTENT_LENGTH, body.len().to_string());
    builder = builder.header(header::CACHE_CONTROL, "no-store");
    builder = builder.header(header::REFERRER_POLICY, "no-referrer");
    builder = builder.header(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    builder = builder.header(
        header::CONTENT_SECURITY_POLICY,
        live_preview_proxy_csp(state.config().public_url()),
    );
    if let Some(location) = location {
        let rewritten = if location.starts_with('/') && !location.starts_with("//") {
            format!("{prefix}{location}")
        } else {
            location
        };
        if let Ok(value) = HeaderValue::from_str(&rewritten) {
            builder = builder.header(header::LOCATION, value);
        }
    }
    builder
        .body(Body::from(body))
        .map_err(|_| ApiError::internal_error())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(millis: i64) -> Timestamp {
        Timestamp::from_unix_millis(millis).expect("valid timestamp")
    }

    #[test]
    fn signature_is_deterministic_session_and_expiry_bound_and_tamper_evident() {
        let session = Uuid::now_v7();
        let expires = ts(1_700_000_000_000);
        let signature =
            sign_live_preview_url("TEST_secret_at_least_32_characters_long", session, expires);
        assert_eq!(signature.len(), 64);
        assert!(signature.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert!(verify_live_preview_signature(
            "TEST_secret_at_least_32_characters_long",
            session,
            expires,
            &signature
        ));
        assert!(!verify_live_preview_signature(
            "wrong_secret_at_least_32_characters_long",
            session,
            expires,
            &signature
        ));
        assert!(!verify_live_preview_signature(
            "TEST_secret_at_least_32_characters_long",
            Uuid::now_v7(),
            expires,
            &signature
        ));
        assert!(!verify_live_preview_signature(
            "TEST_secret_at_least_32_characters_long",
            session,
            ts(1_700_000_001_000),
            &signature
        ));
        assert!(!verify_live_preview_signature(
            "TEST_secret_at_least_32_characters_long",
            session,
            expires,
            "not-hex"
        ));
    }

    #[test]
    fn csp_limits_frame_ancestors_to_app_origin_without_wildcards() {
        let public = Url::parse("https://atrium.example.test/path").expect("url");
        let csp = live_preview_proxy_csp(Some(&public));
        assert!(csp.contains("frame-ancestors 'self' https://atrium.example.test"));
        assert!(!csp.contains('*'));
        assert!(!csp.contains("frame-ancestors *"));
        assert!(live_preview_proxy_csp(None).contains("frame-ancestors 'self';"));
    }

    #[test]
    fn loopback_instance_url_guard_rejects_remote_and_credentialed_targets() {
        assert!(validate_loopback_instance_url("http://127.0.0.1:43123").is_ok());
        assert!(validate_loopback_instance_url("http://[::1]:43123/").is_ok());
        assert!(validate_loopback_instance_url("http://localhost:43123").is_ok());
        for bad in [
            "https://127.0.0.1:43123",
            "http://example.com:43123",
            "http://user:pass@127.0.0.1:43123",
            "http://127.0.0.1:43123/path",
            "http://127.0.0.1:43123?x=1",
            "http://127.0.0.1",
        ] {
            assert!(
                validate_loopback_instance_url(bad).is_err(),
                "{bad} must be rejected"
            );
        }
    }

    #[test]
    fn root_relative_html_attributes_are_prefixed() {
        let html = r#"<a href="/next">x</a><script src='/app.js'></script><img src="/a.png"><div style="background:url(/bg.png)"></div>"#;
        let rewritten = rewrite_root_relative_html(html, "/api/v1/preview/live/id/sig");
        assert!(rewritten.contains(r#"href="/api/v1/preview/live/id/sig/next""#));
        assert!(rewritten.contains("src='/api/v1/preview/live/id/sig/app.js'"));
        assert!(rewritten.contains(r#"src="/api/v1/preview/live/id/sig/a.png""#));
        assert!(rewritten.contains("url(/api/v1/preview/live/id/sig/bg.png)"));
    }
}

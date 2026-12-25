//! Request correlation context and request-id middleware for auth routes.
//!
//! The middleware accepts a client-supplied `X-Request-Id` when it is a valid UUID, otherwise
//! generates a `UUIDv7`. It attaches [`RequestContext`] (correlation id, trusted peer IP when
//! available via `ConnectInfo`, and bounded user agent) to request extensions for audit records
//! and handlers, sets `X-Request-Id` on every response, and aligns the `request_id` inside JSON
//! error envelopes with that header and the audit row.

use std::net::SocketAddr;
use std::time::Instant;

use axum::body::{Body, to_bytes};
use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::request::Parts;
use axum::http::{Extensions, HeaderMap, HeaderName, HeaderValue, Request, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde_json::Value;
use tracing::Instrument;
use uuid::Uuid;

use atrium_contracts::HEADER_REQUEST_ID;

use crate::AppState;
use crate::audit::AuditRecord;
use crate::error::ApiError;

const MAX_ERROR_BODY_BYTES: usize = 1024 * 1024;
const MAX_USER_AGENT_CHARS: usize = 1024;
const REQUEST_ID_HEADER: HeaderName = HeaderName::from_static("x-request-id");

/// Per-request metadata used for audit correlation, rate limiting and logging.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestContext {
    /// Correlation id matching `X-Request-Id` and `error.request_id` on responses.
    pub request_id: Uuid,
    /// Peer IP address from trusted `ConnectInfo` when the server provides it; never from
    /// arbitrary `X-Forwarded-For` headers.
    pub ip_address: Option<String>,
    /// Bounded client user agent string, if present.
    pub user_agent: Option<String>,
}

impl RequestContext {
    fn from_headers_and_extensions(headers: &HeaderMap, extensions: &Extensions) -> Self {
        let request_id = headers
            .get(HEADER_REQUEST_ID)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| Uuid::parse_str(value.trim()).ok())
            .unwrap_or_else(Uuid::now_v7);
        let ip_address = extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|connect_info| connect_info.0.ip().to_string());
        let user_agent = headers
            .get(header::USER_AGENT)
            .and_then(|value| value.to_str().ok())
            .map(|value| value.chars().take(MAX_USER_AGENT_CHARS).collect());
        Self {
            request_id,
            ip_address,
            user_agent,
        }
    }

    pub(crate) fn from_parts(parts: &Parts) -> Self {
        Self::from_headers_and_extensions(&parts.headers, &parts.extensions)
    }
}

/// Attaches the request correlation id, peer IP and user agent to an audit record.
pub(crate) fn audit_record_with_context(
    mut record: AuditRecord,
    context: &RequestContext,
) -> AuditRecord {
    record = record.with_request_id(context.request_id);
    if let Some(ip_address) = context.ip_address.as_deref() {
        record = record.with_ip_address(ip_address);
    }
    if let Some(user_agent) = context.user_agent.as_deref() {
        record = record.with_user_agent(user_agent);
    }
    record
}

impl FromRequestParts<AppState> for RequestContext {
    type Rejection = ApiError;

    #[allow(clippy::unused_async_trait_impl)]
    async fn from_request_parts(
        parts: &mut Parts,
        _state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        if let Some(context) = parts.extensions.get::<Self>() {
            return Ok(context.clone());
        }
        Ok(Self::from_parts(parts))
    }
}

/// Axum middleware that creates [`RequestContext`], attaches it to the request, normalizes error
/// envelope `request_id`, and sets `X-Request-Id` and `Cache-Control: no-store` on responses.
///
/// It also emits one structured request completion log line with `request_id`, method, redacted
/// path (never the query string), action, status and latency. Request/response bodies, headers,
/// cookies and credentials are never logged, including on auth/token routes.
pub async fn request_context_middleware(mut request: Request<Body>, next: Next) -> Response {
    let started = Instant::now();
    let context =
        RequestContext::from_headers_and_extensions(request.headers(), request.extensions());
    let request_id_string = context.request_id.to_string();
    let method = request.method().as_str().to_owned();
    let path = crate::audit::redact_log_field("path", request.uri().path());
    request.extensions_mut().insert(context);

    let span = tracing::info_span!(
        "http.request",
        request_id = %request_id_string,
        method = %method,
        path = %path,
    );
    let mut response = next.run(request).instrument(span).await;
    let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let status = response.status();
    tracing::info!(
        target: "atrium_server::http",
        request_id = %request_id_string,
        method = %method,
        path = %path,
        action = "http.request",
        status = %status.as_u16(),
        latency_ms = latency_ms,
        "http request completed"
    );
    if response.status().is_client_error() || response.status().is_server_error() {
        let is_json = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.starts_with("application/json"));
        if is_json {
            response = patch_error_request_id(response, &request_id_string).await;
        }
    }

    if let Ok(value) = HeaderValue::from_str(&request_id_string) {
        response.headers_mut().insert(REQUEST_ID_HEADER, value);
    }
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

async fn patch_error_request_id(response: Response, request_id: &str) -> Response {
    let (mut parts, body) = response.into_parts();
    let Ok(bytes) = to_bytes(body, MAX_ERROR_BODY_BYTES).await else {
        return ApiError::internal_error().into_response();
    };
    let Ok(mut value) = serde_json::from_slice::<Value>(&bytes) else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    let Some(error) = value.get_mut("error").and_then(Value::as_object_mut) else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    let is_invalid_token = error.get("code").and_then(Value::as_str) == Some("invalid_token");
    if error.contains_key("request_id") {
        error.insert(
            "request_id".to_owned(),
            Value::String(request_id.to_owned()),
        );
    }
    if is_invalid_token {
        parts.headers.insert(
            header::WWW_AUTHENTICATE,
            HeaderValue::from_static("Bearer realm=\"atrium\", error=\"invalid_token\""),
        );
    }
    let Ok(new_bytes) = serde_json::to_vec(&value) else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    parts.headers.remove(header::CONTENT_LENGTH);
    if let Ok(length) = HeaderValue::from_str(&new_bytes.len().to_string()) {
        parts.headers.insert(header::CONTENT_LENGTH, length);
    }
    Response::from_parts(parts, Body::from(new_bytes))
}

//! Static serving for the built Atrium Ops web UI (P7-02).
//!
//! The Ops app in `apps/ops` is built to `apps/ops/dist` (or `ATRIUM_OPS_UI_DIR`) and served by
//! the server at `/ops` and `/ops/*`. The shell is unauthenticated static content; every Ops API
//! call it makes is enforced server-side through the admin-only `/api/v1/ops/*` handlers.
//!
//! Security rules:
//!
//! - every response (HTML, assets, 404/500) carries the strict Ops Content Security Policy with
//!   no inline or third-party script origins, `connect-src 'self'`, `frame-ancestors 'none'`,
//!   `base-uri 'none'`, `form-action 'self'` and `object-src 'none'`;
//! - paths are validated segment-by-segment (no `..`, `.`, backslash, NUL, drive/ADS colon,
//!   dotfiles, source maps, directories or Windows reserved names), then canonicalized and
//!   checked for containment under the canonical static root; symlink escapes are rejected;
//! - missing fingerprint assets return a safe 404 instead of the SPA shell; extension-less app
//!   routes fall back to `index.html` for client-side routing;
//! - hashed Vite assets under `/ops/assets/` are cached immutably while the HTML shell is
//!   `no-store`; error bodies contain no filesystem paths, stack traces or secrets.

use std::io;
use std::path::Path;

use axum::Router;
use axum::body::Body;
use axum::extract::{Path as AxumPath, Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;

use crate::AppState;

/// Strict Content Security Policy applied to every `/ops` response.
///
/// No inline scripts/styles, no third-party origins, same-origin API calls only and no framing.
pub const OPS_UI_CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'; object-src 'none'";

/// Maximum static asset size served from disk (32 MiB).
pub const OPS_UI_MAX_ASSET_BYTES: u64 = 32 * 1024 * 1024;
/// Maximum accepted decoded request path length for `/ops/*`.
pub const OPS_UI_MAX_PATH_BYTES: usize = 512;

const CACHE_IMMUTABLE: &str = "public, max-age=31536000, immutable";
const CACHE_SHORT: &str = "public, max-age=300";
const CACHE_NO_STORE: &str = "no-store";

/// Returns the Atrium Ops static UI router merged by [`crate::build_router`].
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/ops", get(serve_index))
        .route("/ops/", get(serve_index))
        .route("/ops/{*path}", get(serve_path))
        .layer(middleware::from_fn(ops_security_headers))
}

/// Adds strict security headers and a safe default cache policy to every `/ops` response.
async fn ops_security_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(OPS_UI_CSP),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::HeaderName::from_static("cross-origin-opener-policy"),
        HeaderValue::from_static("same-origin"),
    );
    headers.insert(
        header::HeaderName::from_static("cross-origin-resource-policy"),
        HeaderValue::from_static("same-origin"),
    );
    headers.insert(
        header::HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static("camera=(), microphone=(), geolocation=(), payment=()"),
    );
    if !headers.contains_key(header::CACHE_CONTROL) {
        headers.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static(CACHE_NO_STORE),
        );
    }
    response
}

async fn serve_index(State(state): State<AppState>) -> Response {
    let root = state.config().ops_ui_dir().to_path_buf();
    match tokio::task::spawn_blocking(move || load_index(&root)).await {
        Ok(Ok(bytes)) => html_response(bytes),
        Ok(Err(StaticFailure::NotFound)) => {
            safe_error(StatusCode::SERVICE_UNAVAILABLE, "Ops UI is not available.")
        }
        Ok(Err(StaticFailure::Io)) | Err(_) => {
            safe_error(StatusCode::INTERNAL_SERVER_ERROR, "Internal error.")
        }
    }
}

async fn serve_path(
    State(state): State<AppState>,
    AxumPath(raw_path): AxumPath<String>,
    request: Request,
) -> Response {
    if *request.method() != Method::GET && *request.method() != Method::HEAD {
        return safe_error(StatusCode::METHOD_NOT_ALLOWED, "Method not allowed.");
    }
    if !valid_relative_path(&raw_path) {
        return safe_error(StatusCode::NOT_FOUND, "Not found.");
    }
    let looks_like_file = raw_path.starts_with("assets/")
        || raw_path.starts_with("updates/")
        || Path::new(&raw_path).extension().is_some();
    let root = state.config().ops_ui_dir().to_path_buf();
    let path = raw_path.clone();
    match tokio::task::spawn_blocking(move || load_asset(&root, &path)).await {
        Ok(Ok(Some(file))) => asset_response(file),
        Ok(Ok(None)) => {
            if looks_like_file {
                safe_error(StatusCode::NOT_FOUND, "Not found.")
            } else {
                // SPA fallback: serve the shell so client-side routes can load; the shell itself
                // contains no data and all API calls require admin authentication.
                serve_index(State(state)).await
            }
        }
        Ok(Err(_)) | Err(_) => safe_error(StatusCode::INTERNAL_SERVER_ERROR, "Internal error."),
    }
}

/// Validates a decoded path captured under `/ops/*`. Returns false for any traversal, hidden or
/// platform-ambiguous path segment.
#[must_use]
pub fn valid_relative_path(path: &str) -> bool {
    if path.is_empty() || path.len() > OPS_UI_MAX_PATH_BYTES || path.contains('\\') {
        return false;
    }
    let segments: Vec<&str> = path.split('/').collect();
    if segments.len() > 32 {
        return false;
    }
    segments.iter().all(|segment| valid_segment(segment))
}

fn valid_segment(segment: &str) -> bool {
    if segment.is_empty() || segment == "." || segment == ".." {
        return false;
    }
    if segment.starts_with('.') || segment.ends_with('.') || segment.ends_with(' ') {
        return false;
    }
    if segment
        .chars()
        .any(|character| character.is_control() || matches!(character, '\\' | '/' | ':' | '\0'))
    {
        return false;
    }
    let lower = segment.to_ascii_lowercase();
    if Path::new(&lower)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("map"))
    {
        return false;
    }
    let stem = lower.split('.').next().unwrap_or_default();
    !matches!(
        stem,
        "con"
            | "prn"
            | "aux"
            | "nul"
            | "com1"
            | "com2"
            | "com3"
            | "com4"
            | "com5"
            | "com6"
            | "com7"
            | "com8"
            | "com9"
            | "lpt1"
            | "lpt2"
            | "lpt3"
            | "lpt4"
            | "lpt5"
            | "lpt6"
            | "lpt7"
            | "lpt8"
            | "lpt9"
    )
}

#[derive(Debug)]
struct StaticFile {
    bytes: Vec<u8>,
    content_type: &'static str,
    cache_control: &'static str,
    content_disposition: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StaticFailure {
    NotFound,
    Io,
}

fn load_index(root: &Path) -> Result<Vec<u8>, StaticFailure> {
    let canonical_root = std::fs::canonicalize(root).map_err(|_| StaticFailure::NotFound)?;
    if !canonical_root.is_dir() {
        return Err(StaticFailure::NotFound);
    }
    let candidate = canonical_root.join("index.html");
    let canonical = std::fs::canonicalize(&candidate).map_err(|_| StaticFailure::NotFound)?;
    if !canonical.starts_with(&canonical_root) || !canonical.is_file() {
        return Err(StaticFailure::NotFound);
    }
    let metadata = std::fs::metadata(&canonical).map_err(|_| StaticFailure::Io)?;
    if !metadata.is_file() || metadata.len() > OPS_UI_MAX_ASSET_BYTES {
        return Err(StaticFailure::Io);
    }
    std::fs::read(&canonical).map_err(|_| StaticFailure::Io)
}

fn load_asset(root: &Path, relative: &str) -> Result<Option<StaticFile>, StaticFailure> {
    let canonical_root = match std::fs::canonicalize(root) {
        Ok(path) if path.is_dir() => path,
        _ => return Ok(None),
    };
    let mut candidate = canonical_root.clone();
    for segment in relative.split('/') {
        candidate.push(segment);
    }
    let canonical = match std::fs::canonicalize(&candidate) {
        Ok(path) => path,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(StaticFailure::Io),
    };
    if !canonical.starts_with(&canonical_root) || !canonical.is_file() {
        return Ok(None);
    }
    let metadata = std::fs::metadata(&canonical).map_err(|_| StaticFailure::Io)?;
    if !metadata.is_file() || metadata.len() > OPS_UI_MAX_ASSET_BYTES {
        return Ok(None);
    }
    let bytes = std::fs::read(&canonical).map_err(|_| StaticFailure::Io)?;
    let (content_type, content_disposition) = content_type_for(&canonical);
    let cache_control = if relative.starts_with("assets/") {
        CACHE_IMMUTABLE
    } else if relative.starts_with("updates/")
        || relative == "index.html"
        || canonical.extension().is_some_and(|ext| ext == "html")
    {
        CACHE_NO_STORE
    } else {
        CACHE_SHORT
    };
    Ok(Some(StaticFile {
        bytes,
        content_type,
        cache_control,
        content_disposition,
    }))
}

fn content_type_for(path: &Path) -> (&'static str, Option<&'static str>) {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("html" | "htm") => ("text/html; charset=utf-8", None),
        Some("js" | "mjs") => ("text/javascript; charset=utf-8", None),
        Some("css") => ("text/css; charset=utf-8", None),
        Some("json") => ("application/json", None),
        Some("svg") => ("image/svg+xml", None),
        Some("png") => ("image/png", None),
        Some("jpg" | "jpeg") => ("image/jpeg", None),
        Some("webp") => ("image/webp", None),
        Some("gif") => ("image/gif", None),
        Some("ico") => ("image/x-icon", None),
        Some("woff") => ("font/woff", None),
        Some("woff2") => ("font/woff2", None),
        Some("ttf") => ("font/ttf", None),
        Some("wasm") => ("application/wasm", None),
        Some("txt") => ("text/plain; charset=utf-8", None),
        _ => ("application/octet-stream", Some("attachment")),
    }
}

fn html_response(bytes: Vec<u8>) -> Response {
    let mut response = Response::new(Body::from(bytes));
    *response.status_mut() = StatusCode::OK;
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(CACHE_NO_STORE),
    );
    response
}

fn asset_response(file: StaticFile) -> Response {
    let mut response = Response::new(Body::from(file.bytes));
    *response.status_mut() = StatusCode::OK;
    let headers = response.headers_mut();
    if let Ok(value) = HeaderValue::from_str(file.content_type) {
        headers.insert(header::CONTENT_TYPE, value);
    }
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(file.cache_control),
    );
    if let Some(disposition) = file.content_disposition {
        headers.insert(
            header::CONTENT_DISPOSITION,
            HeaderValue::from_static(disposition),
        );
    }
    response
}

fn safe_error(status: StatusCode, message: &'static str) -> Response {
    let mut response = (status, message).into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(CACHE_NO_STORE),
    );
    response
}

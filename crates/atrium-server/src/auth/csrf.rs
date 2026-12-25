//! Double-submit CSRF validation for cookie-authenticated unsafe requests.
//!
//! The `X-CSRF-Token` header and `atrium_csrf` cookie must match each other in constant time and
//! the cookie value's SHA-256 digest must match the session's stored `csrf_token_hash` in constant
//! time. When configured app origins are available (`ATRIUM_PUBLIC_URL`), `Origin` (or `Referer`)
//! is checked against them and `Sec-Fetch-Site: cross-site` is always rejected. Non-browser clients
//! that omit `Origin`/`Referer` remain usable with the CSRF header/cookie pair.
//!
//! Contract naming: `docs/CONTRACTS.md` and `atrium-contracts` use `X-CSRF-Token`; the older
//! P1-02 task text mentioning `X-Atrium-CSRF` is superseded by the binding contracts baseline.

use std::fmt;

use axum::http::{HeaderMap, Method, header};
use url::Url;

use atrium_contracts::HEADER_CSRF_TOKEN;

use crate::auth::cookies::{CSRF_COOKIE_NAME, cookie_value};
use crate::auth::token::{constant_time_eq, verify_hashed_secret};

/// Reason a cookie-authenticated unsafe request failed CSRF validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CsrfFailure {
    /// The `atrium_csrf` cookie was absent or empty.
    MissingCookie,
    /// The `X-CSRF-Token` header was absent or empty.
    MissingHeader,
    /// Header and cookie values did not match.
    Mismatch,
    /// The cookie value did not match the session-bound CSRF hash.
    SessionMismatch,
    /// `Origin`/`Referer` did not match a configured allowed origin.
    OriginRejected,
    /// `Sec-Fetch-Site: cross-site` was present.
    CrossSiteRejected,
}

impl CsrfFailure {
    /// Returns a stable non-secret reason code suitable for audit metadata.
    #[must_use]
    pub const fn reason(self) -> &'static str {
        match self {
            Self::MissingCookie => "missing_csrf_cookie",
            Self::MissingHeader => "missing_csrf_header",
            Self::Mismatch => "csrf_mismatch",
            Self::SessionMismatch => "csrf_session_mismatch",
            Self::OriginRejected => "origin_rejected",
            Self::CrossSiteRejected => "cross_site_rejected",
        }
    }
}

impl fmt::Display for CsrfFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.reason())
    }
}

impl std::error::Error for CsrfFailure {}

/// Returns true for methods that require CSRF on cookie-authenticated requests.
#[must_use]
pub fn method_requires_csrf(method: &Method) -> bool {
    matches!(
        *method,
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    )
}

/// Validates the double-submit CSRF pair and origin policy for a cookie session.
///
/// # Errors
///
/// Returns [`CsrfFailure`] describing which check failed. Never include token values in errors.
pub fn validate_csrf(
    headers: &HeaderMap,
    session_csrf_token_hash: &str,
    allowed_origins: &[String],
) -> Result<(), CsrfFailure> {
    validate_origin(headers, allowed_origins)?;
    let cookie = cookie_value(headers, CSRF_COOKIE_NAME)
        .filter(|value| !value.is_empty())
        .ok_or(CsrfFailure::MissingCookie)?;
    let header_value = headers
        .get(HEADER_CSRF_TOKEN)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(CsrfFailure::MissingHeader)?;
    if !constant_time_eq(header_value.as_bytes(), cookie.as_bytes()) {
        return Err(CsrfFailure::Mismatch);
    }
    if !verify_hashed_secret(&cookie, session_csrf_token_hash) {
        return Err(CsrfFailure::SessionMismatch);
    }
    Ok(())
}

fn validate_origin(headers: &HeaderMap, allowed_origins: &[String]) -> Result<(), CsrfFailure> {
    if let Some(site) = headers
        .get("sec-fetch-site")
        .and_then(|value| value.to_str().ok())
        && site.trim().eq_ignore_ascii_case("cross-site")
    {
        return Err(CsrfFailure::CrossSiteRejected);
    }
    if allowed_origins.is_empty() {
        return Ok(());
    }
    if let Some(origin) = headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
    {
        return if allowed_origins
            .iter()
            .any(|allowed| origin_matches(origin, allowed))
        {
            Ok(())
        } else {
            Err(CsrfFailure::OriginRejected)
        };
    }
    if let Some(referer) = headers
        .get(header::REFERER)
        .and_then(|value| value.to_str().ok())
    {
        return if allowed_origins
            .iter()
            .any(|allowed| origin_matches(referer, allowed))
        {
            Ok(())
        } else {
            Err(CsrfFailure::OriginRejected)
        };
    }
    Ok(())
}

fn origin_matches(candidate: &str, allowed: &str) -> bool {
    let (Ok(candidate), Ok(allowed)) = (Url::parse(candidate.trim()), Url::parse(allowed.trim()))
    else {
        return false;
    };
    candidate.scheme().eq_ignore_ascii_case(allowed.scheme())
        && candidate
            .host_str()
            .zip(allowed.host_str())
            .is_some_and(|(left, right)| left.eq_ignore_ascii_case(right))
        && candidate.port_or_known_default() == allowed.port_or_known_default()
}

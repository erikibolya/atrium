//! Session and CSRF cookie parsing and `Set-Cookie` construction.
//!
//! Cookie names are fixed by `docs/CONTRACTS.md`: `atrium_session` (`HttpOnly`) and `atrium_csrf`
//! (readable by browser JavaScript for double-submit). Both are host-only (`Path=/`, no `Domain`)
//! and `SameSite=Lax`; `Secure` is emitted unless the explicit local-development override
//! `ATRIUM_DEV_INSECURE_COOKIES=1` disabled it.

use axum::http::{HeaderMap, header};

use atrium_contracts::{COOKIE_CSRF, COOKIE_SESSION};

/// Session cookie name from the wire contract.
pub const SESSION_COOKIE_NAME: &str = COOKIE_SESSION;
/// CSRF cookie name from the wire contract.
pub const CSRF_COOKIE_NAME: &str = COOKIE_CSRF;

/// Extracts one cookie value from the request's `Cookie` header(s).
///
/// Later duplicate names win, matching common browser/proxy behavior. Surrounding double quotes
/// are removed; cookie values are otherwise returned verbatim.
#[must_use]
pub fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    let mut found = None;
    for value in headers.get_all(header::COOKIE) {
        let Ok(cookie_header) = value.to_str() else {
            continue;
        };
        for pair in cookie_header.split(';') {
            let Some((raw_name, raw_value)) = pair.split_once('=') else {
                continue;
            };
            if raw_name.trim() != name {
                continue;
            }
            let trimmed = raw_value.trim();
            let unquoted = trimmed
                .strip_prefix('"')
                .and_then(|value| value.strip_suffix('"'))
                .unwrap_or(trimmed);
            found = Some(unquoted.to_owned());
        }
    }
    found
}

/// Builds the `Set-Cookie` value for an issued session cookie.
#[must_use]
pub fn session_cookie_header(token: &str, secure: bool) -> String {
    build_cookie(SESSION_COOKIE_NAME, token, true, secure)
}

/// Builds the `Set-Cookie` value for an issued CSRF cookie (intentionally not `HttpOnly`).
#[must_use]
pub fn csrf_cookie_header(token: &str, secure: bool) -> String {
    build_cookie(CSRF_COOKIE_NAME, token, false, secure)
}

/// Builds the `Set-Cookie` value that clears the session cookie on logout.
#[must_use]
pub fn clear_session_cookie_header(secure: bool) -> String {
    clear_cookie(SESSION_COOKIE_NAME, true, secure)
}

/// Builds the `Set-Cookie` value that clears the CSRF cookie on logout.
#[must_use]
pub fn clear_csrf_cookie_header(secure: bool) -> String {
    clear_cookie(CSRF_COOKIE_NAME, false, secure)
}

fn build_cookie(name: &str, value: &str, http_only: bool, secure: bool) -> String {
    let mut header = format!("{name}={value}; Path=/");
    if http_only {
        header.push_str("; HttpOnly");
    }
    header.push_str("; SameSite=Lax");
    if secure {
        header.push_str("; Secure");
    }
    header
}

fn clear_cookie(name: &str, http_only: bool, secure: bool) -> String {
    let mut header = format!("{name}=; Path=/; Max-Age=0; Expires=Thu, 01 Jan 1970 00:00:00 GMT");
    if http_only {
        header.push_str("; HttpOnly");
    }
    header.push_str("; SameSite=Lax");
    if secure {
        header.push_str("; Secure");
    }
    header
}

//! Input validation shared by the Rust proxy and native commands.
//!
//! The WebView is treated as untrusted UI content: every URL, API path, theme colour and
//! notification payload crossing the IPC boundary is validated here before it can reach the
//! network, the OS browser or a native window API. Errors are deliberately stable, generic and
//! value-free so secrets never leak into logs or UI error payloads.

use std::fmt;
use std::net::{Ipv4Addr, Ipv6Addr};

use url::{Host, Url};

/// Maximum length accepted for server, API and external URLs.
pub const MAX_URL_LEN: usize = 2048;

/// Stable, value-free validation failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValidationError {
    /// Stable error code (`invalid_url`, `invalid_scheme`, `invalid_path`, ...).
    pub code: &'static str,
    /// Short generic message; never contains the rejected value.
    pub message: &'static str,
}

impl ValidationError {
    /// Creates a validation error.
    pub const fn new(code: &'static str, message: &'static str) -> Self {
        Self { code, message }
    }
}

impl fmt::Display for ValidationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message)
    }
}

impl std::error::Error for ValidationError {}

fn has_control_or_space(value: &str) -> bool {
    value
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace())
}

fn parse_url(raw: &str) -> Result<Url, ValidationError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_URL_LEN {
        return Err(ValidationError::new(
            "invalid_url",
            "URL is empty or too long.",
        ));
    }
    if has_control_or_space(trimmed) {
        return Err(ValidationError::new(
            "invalid_url",
            "URL contains whitespace or control characters.",
        ));
    }
    Url::parse(trimmed).map_err(|_| ValidationError::new("invalid_url", "URL could not be parsed."))
}

fn is_loopback_host(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(domain)) => domain.eq_ignore_ascii_case("localhost"),
        Some(Host::Ipv4(address)) => address == Ipv4Addr::LOCALHOST,
        Some(Host::Ipv6(address)) => address == Ipv6Addr::LOCALHOST,
        None => false,
    }
}

/// Validates and normalizes a server profile URL. Only `https` origins (or plain `http` for
/// loopback development hosts `localhost`, `127.0.0.1` and `::1`) without credentials, path
/// segments, query or fragment are accepted.
pub fn normalize_server_url(raw: &str) -> Result<String, ValidationError> {
    let url = parse_url(raw)?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(ValidationError::new(
            "invalid_scheme",
            "Server URL scheme must be http or https.",
        ));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(ValidationError::new(
            "invalid_url",
            "Server URL must not contain credentials.",
        ));
    }
    if url.host_str().is_none() {
        return Err(ValidationError::new(
            "invalid_url",
            "Server URL must include a host.",
        ));
    }
    if url.scheme() == "http" && !is_loopback_host(&url) {
        return Err(ValidationError::new(
            "insecure_scheme",
            "Server URL must use https; plain http is allowed only for localhost, 127.0.0.1 or ::1.",
        ));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(ValidationError::new(
            "invalid_url",
            "Server URL must not include a query string or fragment.",
        ));
    }
    let path = url.path();
    if !(path.is_empty() || path == "/") {
        return Err(ValidationError::new(
            "invalid_url",
            "Server URL must be an origin without a path.",
        ));
    }
    let mut normalized = url;
    normalized.set_path("");
    normalized.set_query(None);
    normalized.set_fragment(None);
    let text = normalized.as_str().trim_end_matches('/').to_owned();
    if text.is_empty() || text.len() > MAX_URL_LEN {
        return Err(ValidationError::new(
            "invalid_url",
            "Server URL is invalid.",
        ));
    }
    Ok(text)
}

/// Resolves an API path against a validated server origin and verifies the request cannot
/// escape to another host/scheme/port. Only `/health/live`, `/health/ready` and `/api/v1/...`
/// paths are allowed; worker and admin routes are excluded from the desktop thin client.
pub fn resolve_api_url(base: &str, path: &str) -> Result<Url, ValidationError> {
    let normalized_base = normalize_server_url(base)?;
    if path.is_empty() || path.len() > MAX_URL_LEN {
        return Err(ValidationError::new(
            "invalid_path",
            "API path is empty or too long.",
        ));
    }
    if !path.starts_with('/') || path.starts_with("//") {
        return Err(ValidationError::new(
            "invalid_path",
            "API path must be an absolute path on the configured server.",
        ));
    }
    if path.contains('\\') || path.contains('#') || has_control_or_space(path) {
        return Err(ValidationError::new(
            "invalid_path",
            "API path contains disallowed characters.",
        ));
    }
    let path_part = path.split('?').next().unwrap_or_default();
    if path_part
        .split('/')
        .any(|segment| segment == ".." || segment == ".")
    {
        return Err(ValidationError::new(
            "invalid_path",
            "API path must not contain traversal segments.",
        ));
    }
    let path_lower = path_part.to_ascii_lowercase();
    if path_lower.contains("%2e") || path_lower.contains("%2f") || path_lower.contains("%5c") {
        return Err(ValidationError::new(
            "invalid_path",
            "API path must not contain encoded traversal characters.",
        ));
    }
    let allowed = path_part == "/health/live"
        || path_part == "/health/ready"
        || (path_part.starts_with("/api/v1/") && path_part.len() > "/api/v1/".len());
    if !allowed {
        return Err(ValidationError::new(
            "invalid_path",
            "API path is outside the allowed Atrium API surface.",
        ));
    }
    if path_part == "/api/v1/worker" || path_part.starts_with("/api/v1/worker/") {
        return Err(ValidationError::new(
            "invalid_path",
            "Worker routes are not available to the desktop client.",
        ));
    }
    if path_part == "/api/v1/admin" || path_part.starts_with("/api/v1/admin/") {
        return Err(ValidationError::new(
            "invalid_path",
            "Admin routes are served by Atrium Ops, not the desktop client.",
        ));
    }
    let base_url = Url::parse(&normalized_base)
        .map_err(|_| ValidationError::new("invalid_url", "Server URL could not be parsed."))?;
    let joined = base_url
        .join(path)
        .map_err(|_| ValidationError::new("invalid_path", "API path could not be resolved."))?;
    if joined.scheme() != base_url.scheme()
        || joined.host_str() != base_url.host_str()
        || joined.port_or_known_default() != base_url.port_or_known_default()
    {
        return Err(ValidationError::new(
            "invalid_path",
            "API path must stay on the configured server origin.",
        ));
    }
    if !joined.username().is_empty() || joined.password().is_some() {
        return Err(ValidationError::new(
            "invalid_path",
            "API URL must not contain credentials.",
        ));
    }
    Ok(joined)
}

/// Validates an external link before handing it to the system browser. Only `http` and `https`
/// URLs with a host are accepted; `file:`, `javascript:`, `data:` and custom schemes are rejected.
pub fn validate_external_url(raw: &str) -> Result<String, ValidationError> {
    let url = parse_url(raw)?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(ValidationError::new(
            "invalid_scheme",
            "External links must use http or https.",
        ));
    }
    if url.host_str().is_none() {
        return Err(ValidationError::new(
            "invalid_url",
            "External link must include a host.",
        ));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(ValidationError::new(
            "invalid_url",
            "External link must not contain credentials.",
        ));
    }
    Ok(url.as_str().to_owned())
}

/// Parses a strict `#RRGGBB` colour into RGB channels.
pub fn parse_hex_color(raw: &str) -> Result<(u8, u8, u8), ValidationError> {
    let bytes = raw.as_bytes();
    if bytes.len() != 7 || bytes[0] != b'#' {
        return Err(ValidationError::new(
            "invalid_color",
            "Colour must use #RRGGBB format.",
        ));
    }
    if !bytes[1..].iter().all(u8::is_ascii_hexdigit) {
        return Err(ValidationError::new(
            "invalid_color",
            "Colour contains non-hex characters.",
        ));
    }
    let red = u8::from_str_radix(&raw[1..3], 16)
        .map_err(|_| ValidationError::new("invalid_color", "Colour could not be parsed."))?;
    let green = u8::from_str_radix(&raw[3..5], 16)
        .map_err(|_| ValidationError::new("invalid_color", "Colour could not be parsed."))?;
    let blue = u8::from_str_radix(&raw[5..7], 16)
        .map_err(|_| ValidationError::new("invalid_color", "Colour could not be parsed."))?;
    Ok((red, green, blue))
}

/// Native theme appearance accepted from the WebView.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeAppearance {
    /// Dark chrome.
    Dark,
    /// Light chrome.
    Light,
    /// High contrast (dark base).
    HighContrast,
}

impl ThemeAppearance {
    /// Parses the token theme appearance string.
    pub fn parse(raw: &str) -> Result<Self, ValidationError> {
        match raw {
            "dark" => Ok(Self::Dark),
            "light" => Ok(Self::Light),
            "high-contrast" => Ok(Self::HighContrast),
            _ => Err(ValidationError::new(
                "invalid_theme",
                "Unknown theme appearance.",
            )),
        }
    }

    /// Returns the token-schema string for this appearance.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::HighContrast => "high-contrast",
        }
    }
}

/// Validated theme payload sent from the WebView to native windows.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeThemeRequest {
    /// Resolved theme appearance.
    pub appearance: String,
    /// Window background colour (`#RRGGBB`).
    pub background: String,
    /// Resolved theme id (stored as a non-secret preference hint).
    #[serde(default)]
    pub theme_id: Option<String>,
}

/// Validated native theme ready for Tauri window APIs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeTheme {
    /// Appearance.
    pub appearance: ThemeAppearance,
    /// RGB background.
    pub background: (u8, u8, u8),
}

impl Default for NativeTheme {
    fn default() -> Self {
        Self {
            appearance: ThemeAppearance::Dark,
            background: (0x0f, 0x11, 0x15),
        }
    }
}

impl NativeTheme {
    /// Validates a theme request.
    pub fn from_request(request: &NativeThemeRequest) -> Result<Self, ValidationError> {
        let appearance = ThemeAppearance::parse(&request.appearance)?;
        let background = parse_hex_color(&request.background)?;
        Ok(Self {
            appearance,
            background,
        })
    }
}

/// Validates a theme preference id coming from settings/UI. Built-ins, `system` and safe custom
/// ids (`[a-z0-9][a-z0-9._-]{0,63}`) are accepted; arbitrary strings are rejected.
pub fn validate_theme_preference(raw: &str) -> Result<String, ValidationError> {
    if matches!(
        raw,
        "atrium-dark" | "atrium-light" | "atrium-brand" | "atrium-high-contrast" | "system"
    ) {
        return Ok(raw.to_owned());
    }
    if raw.is_empty() || raw.len() > 64 {
        return Err(ValidationError::new(
            "invalid_theme",
            "Theme preference is invalid.",
        ));
    }
    let mut chars = raw.chars();
    let Some(first) = chars.next() else {
        return Err(ValidationError::new(
            "invalid_theme",
            "Theme preference is invalid.",
        ));
    };
    if !(first.is_ascii_lowercase() || first.is_ascii_digit())
        || !chars.all(|ch| {
            ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '.' | '_' | '-')
        })
    {
        return Err(ValidationError::new(
            "invalid_theme",
            "Theme preference is invalid.",
        ));
    }
    Ok(raw.to_owned())
}

/// Validates a locale preference (`en` or `cs`).
pub fn validate_locale(raw: &str) -> Result<String, ValidationError> {
    match raw {
        "en" | "cs" => Ok(raw.to_owned()),
        _ => Err(ValidationError::new(
            "invalid_locale",
            "Unsupported locale; use en or cs.",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_http_and_https_server_origins() {
        assert_eq!(
            normalize_server_url("https://atrium.example.test/").unwrap(),
            "https://atrium.example.test"
        );
        assert_eq!(
            normalize_server_url(" http://127.0.0.1:8080 ").unwrap(),
            "http://127.0.0.1:8080"
        );
        assert_eq!(
            normalize_server_url("http://localhost:8080/").unwrap(),
            "http://localhost:8080"
        );
        assert_eq!(
            normalize_server_url("HTTP://LOCALHOST:8080").unwrap(),
            "http://localhost:8080"
        );
        assert_eq!(
            normalize_server_url("http://[::1]:8080").unwrap(),
            "http://[::1]:8080"
        );
        assert_eq!(
            normalize_server_url("https://example.test:8443").unwrap(),
            "https://example.test:8443"
        );
    }

    #[test]
    fn rejects_plain_http_for_non_loopback_hosts() {
        for raw in [
            "http://atrium.example.test",
            "http://atrium.example.test:8080",
            "http://192.168.1.20:8080",
            "http://0.0.0.0:8080",
            "http://127.0.0.2:8080",
            "http://localhost.atrium.example.test",
            "http://[::2]:8080",
        ] {
            let error =
                normalize_server_url(raw).expect_err(&format!("expected {raw:?} to be rejected"));
            assert_eq!(error.code, "insecure_scheme");
            assert!(error.message.contains("https"));
            assert!(error.message.contains("localhost"));
        }
        for raw in [
            "https://atrium.example.test",
            "https://192.168.1.20:8443",
            "https://[::2]:8443",
        ] {
            assert!(
                normalize_server_url(raw).is_ok(),
                "expected {raw:?} to be accepted"
            );
        }
    }

    #[test]
    fn rejects_unsafe_or_malformed_server_urls() {
        for raw in [
            "",
            "file:///C:/Windows/win.ini",
            "javascript:alert(1)",
            "ftp://example.test",
            "http://atrium.example.test",
            "https://user:pass@example.test",
            "https://example.test/api",
            "https://example.test/?token=abc",
            "https://example.test/#frag",
            "https://example.test/a path",
            "not a url",
        ] {
            assert!(
                normalize_server_url(raw).is_err(),
                "expected {raw:?} to be rejected"
            );
        }
    }

    #[test]
    fn resolves_api_paths_only_on_the_configured_origin() {
        let base = "https://atrium.example.test";
        assert_eq!(
            resolve_api_url(base, "/api/v1/projects").unwrap().as_str(),
            "https://atrium.example.test/api/v1/projects"
        );
        assert_eq!(
            resolve_api_url(base, "/api/v1/projects?limit=50")
                .unwrap()
                .as_str(),
            "https://atrium.example.test/api/v1/projects?limit=50"
        );
        assert_eq!(
            resolve_api_url(base, "/health/ready").unwrap().as_str(),
            "https://atrium.example.test/health/ready"
        );
    }

    #[test]
    fn rejects_path_traversal_absolute_urls_and_other_hosts() {
        let base = "https://atrium.example.test";
        for path in [
            "",
            "api/v1/projects",
            "//evil.example/api/v1/projects",
            "https://evil.example/api/v1/projects",
            "/api/v1/../admin",
            "/api/v1/%2e%2e/admin",
            "/api/v1/projects\\evil",
            "/api/v1/worker/claim",
            "/api/v1/worker",
            "/api/v1/admin/agent-tokens",
            "/other",
            "/api/v1/projects\r\nX-Evil: 1",
            "/api/v1/projects#frag",
        ] {
            assert!(
                resolve_api_url(base, path).is_err(),
                "expected path {path:?} to be rejected"
            );
        }
    }

    #[test]
    fn external_links_allow_only_http_and_https() {
        assert_eq!(
            validate_external_url("https://docs.example.test/path?x=1#y").unwrap(),
            "https://docs.example.test/path?x=1#y"
        );
        assert_eq!(
            validate_external_url("http://localhost:8080/").unwrap(),
            "http://localhost:8080/"
        );
        for raw in [
            "file:///C:/Windows/System32/calc.exe",
            "javascript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "atrium://open?window=studio",
            "mailto:test@example.test",
            "https://user:pass@example.test/",
            "//example.test/path",
            "/relative",
            "",
        ] {
            assert!(
                validate_external_url(raw).is_err(),
                "expected external URL {raw:?} to be rejected"
            );
        }
    }

    #[test]
    fn hex_colors_and_theme_requests_are_strict() {
        assert_eq!(parse_hex_color("#14B8A6").unwrap(), (0x14, 0xB8, 0xA6));
        assert_eq!(parse_hex_color("#0f766e").unwrap(), (0x0f, 0x76, 0x6e));
        for raw in [
            "#FFF",
            "#14B8A6FF",
            "14B8A6",
            "#14B8AG",
            "red",
            "",
            "#14B8A6 ",
        ] {
            assert!(parse_hex_color(raw).is_err(), "expected {raw:?} to fail");
        }
        let theme = NativeTheme::from_request(&NativeThemeRequest {
            appearance: "dark".to_owned(),
            background: "#111827".to_owned(),
            theme_id: Some("atrium-dark".to_owned()),
        })
        .unwrap();
        assert_eq!(theme.appearance, ThemeAppearance::Dark);
        assert_eq!(theme.background, (0x11, 0x18, 0x27));
        assert!(NativeTheme::from_request(&NativeThemeRequest {
            appearance: "neon".to_owned(),
            background: "#111827".to_owned(),
            theme_id: None,
        })
        .is_err());
        assert!(NativeTheme::from_request(&NativeThemeRequest {
            appearance: "dark".to_owned(),
            background: "url(javascript:alert(1))".to_owned(),
            theme_id: None,
        })
        .is_err());
        assert_eq!(
            NativeTheme::from_request(&NativeThemeRequest {
                appearance: "high-contrast".to_owned(),
                background: "#000000".to_owned(),
                theme_id: None,
            })
            .unwrap()
            .appearance,
            ThemeAppearance::HighContrast
        );
    }

    #[test]
    fn theme_preference_and_locale_are_validated() {
        for valid in [
            "atrium-dark",
            "atrium-light",
            "atrium-brand",
            "atrium-high-contrast",
            "system",
            "custom-theme-1",
        ] {
            assert_eq!(validate_theme_preference(valid).unwrap(), valid);
        }
        for invalid in [
            "",
            "Atrium Dark",
            "../theme",
            "a b",
            "x".repeat(65).as_str(),
            "evil;drop",
        ] {
            assert!(validate_theme_preference(invalid).is_err());
        }
        assert_eq!(validate_locale("en").unwrap(), "en");
        assert_eq!(validate_locale("cs").unwrap(), "cs");
        assert!(validate_locale("de").is_err());
    }
}

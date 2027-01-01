//! Validation issue shape, deterministic ordering and shared request validators.
//!
//! `validation_failed` (422) and `malformed_request` (400) responses report issues in
//! `details.issues`, sorted deterministically by `(location, path, code)` where the location order
//! is `body`, `query`, `path`, `header`, followed by the RFC 6901 JSON Pointer path and validator
//! code in byte order. Paths point at the smallest useful field; unknown body fields report their
//! pointer.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

mod json_size;
pub use json_size::JsonSize;

/// Location a validation issue refers to.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ValidationLocation {
    /// JSON request body.
    Body,
    /// Query string parameter.
    Query,
    /// Path parameter.
    Path,
    /// Request header.
    Header,
}

impl ValidationLocation {
    /// Returns the stable lowercase wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Body => "body",
            Self::Query => "query",
            Self::Path => "path",
            Self::Header => "header",
        }
    }
}

impl fmt::Display for ValidationLocation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// One deterministic validation issue placed in `details.issues`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct ValidationIssue {
    /// Location of the invalid value (`body`, `query`, `path` or `header`).
    pub location: ValidationLocation,
    /// RFC 6901 JSON Pointer relative to the location (`""` for the root).
    pub path: String,
    /// Short validator code such as `required`, `too_long`, `out_of_range`,
    /// `invalid_coordinate` or `unknown_field`.
    pub code: String,
    /// Short English developer-facing message; never contains raw secret input or internals.
    pub message: String,
}

impl ValidationIssue {
    /// Creates a validation issue.
    #[must_use]
    pub fn new(
        location: ValidationLocation,
        path: impl Into<String>,
        code: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            location,
            path: path.into(),
            code: code.into(),
            message: message.into(),
        }
    }

    /// Creates an issue in the JSON request body.
    #[must_use]
    pub fn body(
        path: impl Into<String>,
        code: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self::new(ValidationLocation::Body, path, code, message)
    }

    /// Creates an issue in a query parameter.
    #[must_use]
    pub fn query(
        path: impl Into<String>,
        code: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self::new(ValidationLocation::Query, path, code, message)
    }

    /// Creates an issue in a path parameter.
    #[must_use]
    pub fn path(
        path: impl Into<String>,
        code: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self::new(ValidationLocation::Path, path, code, message)
    }

    /// Creates an issue in a request header.
    #[must_use]
    pub fn header(
        path: impl Into<String>,
        code: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self::new(ValidationLocation::Header, path, code, message)
    }
}

/// Sorts issues by `(location, path, code)` and removes exact duplicates.
pub fn sort_issues(issues: &mut Vec<ValidationIssue>) {
    issues.sort_by(|left, right| {
        (left.location, left.path.as_str(), left.code.as_str()).cmp(&(
            right.location,
            right.path.as_str(),
            right.code.as_str(),
        ))
    });
    issues.dedup();
}

/// Implemented by strict request/config/capture DTOs to report deterministic issues.
pub trait Validate {
    /// Collects validation issues without mutating the value.
    fn validation_issues(&self) -> Vec<ValidationIssue>;

    /// Returns `Ok(())` when valid or the sorted issue list when invalid.
    ///
    /// # Errors
    ///
    /// Returns the deterministically sorted validation issues for the value.
    fn validate(&self) -> Result<(), Vec<ValidationIssue>> {
        let mut issues = self.validation_issues();
        if issues.is_empty() {
            Ok(())
        } else {
            sort_issues(&mut issues);
            Err(issues)
        }
    }
}

pub(crate) fn push_required_text(
    issues: &mut Vec<ValidationIssue>,
    path: &str,
    value: &str,
    max_chars: usize,
) {
    let length = value.chars().count();
    if length == 0 {
        issues.push(ValidationIssue::body(
            path,
            "required",
            "Must not be empty.",
        ));
    } else if length > max_chars {
        issues.push(ValidationIssue::body(
            path,
            "too_long",
            format!("Must be at most {max_chars} characters."),
        ));
    }
}

pub(crate) fn push_optional_text(
    issues: &mut Vec<ValidationIssue>,
    path: &str,
    value: Option<&str>,
    max_chars: usize,
) {
    if let Some(value) = value
        && value.chars().count() > max_chars
    {
        issues.push(ValidationIssue::body(
            path,
            "too_long",
            format!("Must be at most {max_chars} characters."),
        ));
    }
}

pub(crate) fn push_bounds(
    issues: &mut Vec<ValidationIssue>,
    path: &str,
    value: u64,
    min: u64,
    max: u64,
) {
    if value < min || value > max {
        issues.push(ValidationIssue::body(
            path,
            "out_of_range",
            format!("Must be between {min} and {max}."),
        ));
    }
}

pub(crate) fn push_bounds_i64(
    issues: &mut Vec<ValidationIssue>,
    path: &str,
    value: i64,
    min: i64,
    max: i64,
) {
    if value < min || value > max {
        issues.push(ValidationIssue::body(
            path,
            "out_of_range",
            format!("Must be between {min} and {max}."),
        ));
    }
}

pub(crate) fn push_unknown_scope(
    issues: &mut Vec<ValidationIssue>,
    path: &str,
    scope: &str,
    known: bool,
) {
    if !known {
        issues.push(ValidationIssue::body(
            path,
            "invalid_enum",
            format!("Unknown scope `{scope}`."),
        ));
    }
}

pub(crate) fn is_valid_email(value: &str) -> bool {
    if value.len() > 254 || value.chars().any(char::is_whitespace) {
        return false;
    }
    let mut parts = value.split('@');
    let Some(local) = parts.next() else {
        return false;
    };
    let Some(domain) = parts.next() else {
        return false;
    };
    if parts.next().is_some() || local.is_empty() || domain.is_empty() {
        return false;
    }
    domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.')
}

pub(crate) fn is_valid_slug(value: &str) -> bool {
    if value.is_empty() || value.len() > 80 {
        return false;
    }
    let mut previous_hyphen = false;
    for (index, character) in value.chars().enumerate() {
        let valid = character.is_ascii_lowercase() || character.is_ascii_digit();
        if valid {
            previous_hyphen = false;
        } else if character == '-' && index > 0 && index + 1 < value.len() && !previous_hyphen {
            previous_hyphen = true;
        } else {
            return false;
        }
    }
    !previous_hyphen
}

pub(crate) fn is_valid_branch_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 255
        && !value.starts_with('-')
        && !value.starts_with('/')
        && !value.ends_with('/')
        && !value.contains("..")
        && !value.contains("//")
        && !value.contains("@{")
        && !value.chars().any(|character| {
            character.is_control()
                || matches!(character, ' ' | '~' | '^' | ':' | '?' | '*' | '[' | '\\')
        })
}

/// Repository metadata may be returned by REST/MCP and snapshotted for checkout.
/// A plain SSH login is allowed. Worker publication has a stricter protocol policy.
#[must_use]
pub fn is_valid_repository_url(value: &str) -> bool {
    if value.is_empty()
        || value.len() > 2048
        || value.contains(['?', '#', '\\'])
        || value
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return false;
    }
    let safe_path = |path: &str| {
        !path.is_empty()
            && !path
                .split('/')
                .any(atrium_core::environments::looks_like_raw_secret)
    };
    if let Some(remote) = value.strip_prefix("git@") {
        return remote.split_once(':').is_some_and(|(host, path)| {
            crate::updates::parse_host_port(host, false).is_some() && safe_path(path)
        });
    }
    let Some((scheme, rest)) = value.split_once("://") else {
        return false;
    };
    let Some((host, path)) = rest.split_once('/') else {
        return false;
    };
    let valid_host = match scheme {
        "ssh" => crate::updates::parse_host_port(host, true).is_some(),
        "http" | "https" => crate::updates::parse_host_port(host, false).is_some(),
        "file" => host.is_empty() || crate::updates::parse_host_port(host, false).is_some(),
        _ => false,
    };
    valid_host && safe_path(path)
}

pub(crate) fn is_valid_hex_color(value: &str) -> bool {
    let Some(hex) = value.strip_prefix('#') else {
        return false;
    };
    hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub(crate) fn is_normalized_coordinate(value: f64) -> bool {
    value.is_finite() && (0.0..=1.0).contains(&value)
}

pub(crate) fn is_safe_relative_posix_path(value: &str, allow_current: bool) -> bool {
    if value.is_empty()
        || value.len() > 1024
        || value.starts_with('/')
        || value.ends_with('/')
        || value.contains('\\')
        || value.contains('\0')
        || value.contains(':')
    {
        return false;
    }
    if allow_current && value == "." {
        return true;
    }
    value
        .split('/')
        .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}

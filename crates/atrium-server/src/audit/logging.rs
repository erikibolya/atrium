//! Logging redaction helpers for request, authentication and audit diagnostics.
//!
//! The server should never log request/response bodies for auth, token, invite/reset, password or
//! cookie routes. When free-form text or structured fields must be logged, pass them through
//! [`redact_log_message`] or [`redact_log_field`] so the shared `atrium-core` redaction rules
//! apply before output. Sensitive field names (passwords, tokens, cookies, authorization headers,
//! API keys) are replaced unconditionally even when the value itself has no recognizable prefix.
//!
//! Wiring requirement for P1-02 and later handlers:
//!
//! ```ignore
//! let safe_reason = audit::logging::redact_log_message(reason);
//! tracing::warn!(request_id = %request_id, reason = %safe_reason, "login failed");
//! ```
//!
//! Never bind raw passwords, cookies, authorization headers or token values directly to tracing
//! fields, even if they would also pass through [`redact_log_field`].

use atrium_core::redaction::{
    REDACTED, RedactionConfig, is_sensitive_field_name, redact_text_with_config,
};

/// Maximum characters retained in one redacted log message or field.
pub const MAX_LOG_FIELD_CHARS: usize = 2048;

/// Returns the bounded redaction configuration used for log output.
#[must_use]
pub fn log_redaction_config() -> RedactionConfig {
    RedactionConfig::new().with_max_chars(MAX_LOG_FIELD_CHARS)
}

/// Redacts free-form log message text and bounds its length.
#[must_use]
pub fn redact_log_message(message: &str) -> String {
    redact_text_with_config(message, &log_redaction_config())
}

/// Redacts one named structured log field.
///
/// Sensitive names are always replaced with [`REDACTED`]; other values are text-redacted,
/// scrubbed of control characters and bounded to [`MAX_LOG_FIELD_CHARS`].
#[must_use]
pub fn redact_log_field(name: &str, value: &str) -> String {
    if is_sensitive_field_name(name) {
        REDACTED.to_owned()
    } else {
        redact_text_with_config(value, &log_redaction_config())
    }
}

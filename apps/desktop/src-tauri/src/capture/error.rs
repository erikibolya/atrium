//! Typed, value-free errors for desktop capture commands and capture backends.
//!
//! Payloads never contain credentials, raw URLs, file paths or rejected input values. They map
//! to the WebView `CaptureApiError` shape (CONTRACTS §2 error envelope fields).

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::api::ApiErrorPayload;

/// Serializable capture error payload shared by Tauri commands and pure helpers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureCommandError {
    /// Stable machine code (`capture_backend_unavailable`, `invalid_request`, ...).
    pub code: String,
    /// Short value-free message.
    pub message: String,
    /// Upstream HTTP status when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    /// Advisory retry hint.
    pub retryable: bool,
    /// Server request id for correlation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    /// Server Retry-After hint converted to milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_after_ms: Option<u64>,
    /// Only the recorder can confirm shutdown after an unsuccessful stop.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub recording_ended: bool,
}

impl CaptureCommandError {
    /// Creates a non-retryable error with a stable code and generic message.
    #[must_use]
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            status: None,
            retryable: false,
            request_id: None,
            retry_after_ms: None,
            recording_ended: false,
        }
    }

    #[must_use]
    pub fn with_status(mut self, status: u16) -> Self {
        self.status = Some(status);
        self
    }

    #[must_use]
    pub fn with_retryable(mut self, retryable: bool) -> Self {
        self.retryable = retryable;
        self
    }

    #[must_use]
    pub fn with_request_id(mut self, request_id: Option<String>) -> Self {
        self.request_id = request_id;
        self
    }

    #[must_use]
    pub fn with_retry_after_ms(mut self, retry_after_ms: Option<u64>) -> Self {
        self.retry_after_ms = retry_after_ms;
        self
    }

    pub(super) fn after_recording(mut self) -> Self {
        self.recording_ended = true;
        self
    }
}

impl fmt::Display for CaptureCommandError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for CaptureCommandError {}

impl From<ApiErrorPayload> for CaptureCommandError {
    fn from(error: ApiErrorPayload) -> Self {
        Self {
            code: error.code,
            message: error.message,
            status: error.status,
            retryable: error.retryable,
            request_id: error.request_id,
            retry_after_ms: None,
            recording_ended: false,
        }
    }
}

impl From<crate::security::ValidationError> for CaptureCommandError {
    fn from(error: crate::security::ValidationError) -> Self {
        Self::new(error.code, error.message)
    }
}

impl From<crate::auth::CredentialError> for CaptureCommandError {
    fn from(error: crate::auth::CredentialError) -> Self {
        Self::new(error.code, error.message)
    }
}

/// Convenience result alias for capture operations.
pub type CaptureResult<T> = Result<T, CaptureCommandError>;

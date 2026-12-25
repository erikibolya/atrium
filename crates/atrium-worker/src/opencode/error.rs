//! Typed `OpenCode` adapter errors classified with the shared `atrium-core` failure rules.
//!
//! Every message stored in an error is already redacted and bounded by the adapter; errors never
//! carry auth headers, request bodies, prompts or raw response bodies.

use atrium_core::{
    FailureClass, FailureReason, RunFailureClassifier, agent_error_failure_reason,
    is_configuration_agent_error, is_provider_auth_error,
};
use thiserror::Error;

/// Result alias for `OpenCode` adapter operations.
pub type OpenCodeResult<T> = Result<T, OpenCodeError>;

/// Typed `OpenCode` adapter error.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum OpenCodeError {
    /// Invalid adapter configuration (bad URL, model reference, missing auth env, ...).
    #[error("opencode configuration error: {message}")]
    Config {
        /// Redacted configuration diagnostic (never includes secrets).
        message: String,
    },
    /// The `OpenCode` server could not be reached, returned a transport-level failure or a 5xx
    /// response, or is otherwise offline.
    #[error("opencode unavailable during {operation}: {message}")]
    Offline {
        /// Operation that failed.
        operation: String,
        /// Redacted, bounded diagnostic.
        message: String,
    },
    /// The server answered with an unexpected HTTP status.
    #[error("opencode {operation} returned HTTP {status}: {message}")]
    HttpStatus {
        /// Operation that failed.
        operation: String,
        /// HTTP status code.
        status: u16,
        /// Redacted, bounded diagnostic.
        message: String,
    },
    /// The server response did not match the pinned `OpenCode` API contract.
    #[error("opencode protocol error during {operation}: {message}")]
    Protocol {
        /// Operation that failed.
        operation: String,
        /// Redacted, bounded diagnostic.
        message: String,
    },
    /// A configured model reference is invalid or unavailable in the runtime.
    #[error("opencode model '{model}' is unavailable: {message}")]
    ModelUnavailable {
        /// Redacted, bounded model reference.
        model: String,
        /// Explanation that the run stopped without provider/model fallback.
        message: String,
    },
    /// The runtime reported a model from a different provider than the selected model.
    #[error(
        "opencode substituted the provider for model '{requested}': runtime reported '{actual}'"
    )]
    ModelSubstitution {
        /// Redacted, bounded requested model reference.
        requested: String,
        /// Redacted, bounded runtime-reported model reference.
        actual: String,
        /// Explanation of the explicit rejection and retained evidence.
        message: String,
    },
    /// The runtime reported a different model identity (same provider) than the selected model.
    #[error(
        "opencode substituted the model identity for '{requested}': runtime reported '{actual}'"
    )]
    ModelIdentitySubstitution {
        /// Redacted, bounded requested model reference.
        requested: String,
        /// Redacted, bounded runtime-reported model reference.
        actual: String,
        /// Explanation of the explicit rejection and retained evidence.
        message: String,
    },
    /// The runtime omitted the actual model identity from the session statistics.
    #[error("opencode omitted the runtime model identity: {message}")]
    ModelIdentityMissing {
        /// Explanation of the fail-closed rejection.
        message: String,
    },
    /// The runtime reported an actual model identity that failed validation.
    #[error("opencode reported an invalid runtime model identity: {message}")]
    ModelIdentityInvalid {
        /// Explanation of the fail-closed rejection (never echoes invalid credential values).
        message: String,
    },
    /// The server reported an `OpenCode` version outside the configured accepted versions.
    #[error("opencode version {actual} is not supported (expected one of: {expected:?})")]
    VersionMismatch {
        /// Accepted version prefixes/exact versions.
        expected: Vec<String>,
        /// Redacted, bounded reported version.
        actual: String,
    },
    /// The operation or wait deadline expired.
    #[error("opencode {stage} timed out after {timeout_ms} ms")]
    Timeout {
        /// Stage that timed out (`connect`, `health`, `event stream`, `wait`, ...).
        stage: String,
        /// Configured timeout in milliseconds.
        timeout_ms: u64,
    },
    /// The caller cancelled the operation.
    #[error("opencode {stage} was cancelled")]
    Cancelled {
        /// Stage that was cancelled.
        stage: String,
    },
    /// The `OpenCode` session was interrupted before producing a final verdict/outcome.
    #[error("opencode session was interrupted: {message}")]
    Interrupted {
        /// Redacted, bounded diagnostic.
        message: String,
    },
    /// `OpenCode` ran the prompt but reported an agent/task-level failure.
    #[error("opencode agent failed: {message}")]
    AgentFailed {
        /// Optional redacted, bounded error code/type from `OpenCode`.
        code: Option<String>,
        /// Redacted, bounded diagnostic message.
        message: String,
    },
}

impl OpenCodeError {
    /// Creates a redacted configuration error.
    #[must_use]
    pub fn config(message: impl Into<String>) -> Self {
        Self::Config {
            message: message.into(),
        }
    }

    /// Creates an offline/transport error.
    #[must_use]
    pub fn offline(operation: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Offline {
            operation: operation.into(),
            message: message.into(),
        }
    }

    /// Creates an unexpected-HTTP-status error.
    #[must_use]
    pub fn http_status(
        operation: impl Into<String>,
        status: u16,
        message: impl Into<String>,
    ) -> Self {
        Self::HttpStatus {
            operation: operation.into(),
            status,
            message: message.into(),
        }
    }

    /// Creates a protocol error.
    #[must_use]
    pub fn protocol(operation: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Protocol {
            operation: operation.into(),
            message: message.into(),
        }
    }

    /// Creates an unavailable/invalid model error (never triggers a provider model fallback).
    #[must_use]
    pub fn model_unavailable(model: impl Into<String>, message: impl Into<String>) -> Self {
        Self::ModelUnavailable {
            model: model.into(),
            message: message.into(),
        }
    }

    /// Creates an explicit unexpected-provider-substitution error.
    #[must_use]
    pub fn model_substitution(
        requested: impl Into<String>,
        actual: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self::ModelSubstitution {
            requested: requested.into(),
            actual: actual.into(),
            message: message.into(),
        }
    }

    /// Creates an explicit unexpected model-identity-substitution error.
    #[must_use]
    pub fn model_identity_substitution(
        requested: impl Into<String>,
        actual: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self::ModelIdentitySubstitution {
            requested: requested.into(),
            actual: actual.into(),
            message: message.into(),
        }
    }

    /// Creates a fail-closed missing runtime model identity error.
    #[must_use]
    pub fn model_identity_missing(message: impl Into<String>) -> Self {
        Self::ModelIdentityMissing {
            message: message.into(),
        }
    }

    /// Creates a fail-closed invalid runtime model identity error.
    #[must_use]
    pub fn model_identity_invalid(message: impl Into<String>) -> Self {
        Self::ModelIdentityInvalid {
            message: message.into(),
        }
    }

    /// Creates a version mismatch error.
    #[must_use]
    pub fn version_mismatch(expected: Vec<String>, actual: impl Into<String>) -> Self {
        Self::VersionMismatch {
            expected,
            actual: actual.into(),
        }
    }

    /// Creates a timeout error.
    #[must_use]
    pub fn timeout(stage: impl Into<String>, timeout: std::time::Duration) -> Self {
        Self::Timeout {
            stage: stage.into(),
            timeout_ms: u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX),
        }
    }

    /// Creates a cancelled error.
    #[must_use]
    pub fn cancelled(stage: impl Into<String>) -> Self {
        Self::Cancelled {
            stage: stage.into(),
        }
    }

    /// Creates an interrupted-session error.
    #[must_use]
    pub fn interrupted(message: impl Into<String>) -> Self {
        Self::Interrupted {
            message: message.into(),
        }
    }

    /// Creates an agent-level failure error.
    #[must_use]
    pub fn agent_failed(code: Option<String>, message: impl Into<String>) -> Self {
        Self::AgentFailed {
            code,
            message: message.into(),
        }
    }

    /// Stable machine-readable error code.
    ///
    /// Auth/configuration agent failures share the existing `opencode_config_invalid` code so
    /// worker consumers and the server generation classifier treat them as configuration rather
    /// than task failures; the upstream `opencode_error_code` diagnostic (for example
    /// `provider.auth`) is preserved separately.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Config { .. } => "opencode_config_invalid",
            Self::ModelUnavailable { .. } => "model_unavailable",
            Self::ModelSubstitution { .. } => "model_provider_substituted",
            Self::ModelIdentitySubstitution { .. } => "model_identity_substituted",
            Self::ModelIdentityMissing { .. } => "model_identity_missing",
            Self::ModelIdentityInvalid { .. } => "model_identity_invalid",
            Self::Offline { .. } => "opencode_offline",
            Self::HttpStatus { .. } => "opencode_http_status",
            Self::Protocol { .. } => "opencode_protocol_error",
            Self::VersionMismatch { .. } => "opencode_version_mismatch",
            Self::Timeout { .. } => "opencode_timeout",
            Self::Cancelled { .. } => "opencode_cancelled",
            Self::Interrupted { .. } => "opencode_interrupted",
            Self::AgentFailed { code, message }
                if is_configuration_agent_error(code.as_deref(), message) =>
            {
                "opencode_config_invalid"
            }
            Self::AgentFailed { .. } => "opencode_failed",
        }
    }

    /// True when this error is an in-session agent failure caused by an expired/revoked provider
    /// sign-in or invalid global provider configuration.
    #[must_use]
    pub fn is_provider_auth_failure(&self) -> bool {
        match self {
            Self::AgentFailed { code, message } => is_provider_auth_error(code.as_deref(), message),
            _ => false,
        }
    }

    /// True when this error is an in-session agent auth/config failure.
    #[must_use]
    pub fn is_agent_configuration_failure(&self) -> bool {
        match self {
            Self::AgentFailed { code, message } => {
                is_configuration_agent_error(code.as_deref(), message)
            }
            Self::Config { .. }
            | Self::ModelUnavailable { .. }
            | Self::ModelSubstitution { .. }
            | Self::ModelIdentitySubstitution { .. }
            | Self::ModelIdentityMissing { .. }
            | Self::ModelIdentityInvalid { .. } => true,
            _ => false,
        }
    }

    /// Maps this adapter error to the shared core failure reason.
    ///
    /// Transport, version, protocol, timeout and interruption failures are infrastructure-shaped
    /// (`OpencodeOffline`, `Timeout`, `Infrastructure`); configuration errors and in-session agent
    /// auth/config failures (`provider.auth`, expired sign-in, ...) map to `ConfigurationFailed`
    /// (non-task-attributable); other in-session agent errors map to the task-attributable
    /// `OpencodeFailed`.
    #[must_use]
    pub fn failure_reason(&self) -> FailureReason {
        match self {
            Self::Config { .. }
            | Self::ModelUnavailable { .. }
            | Self::ModelSubstitution { .. }
            | Self::ModelIdentitySubstitution { .. }
            | Self::ModelIdentityMissing { .. }
            | Self::ModelIdentityInvalid { .. } => FailureReason::ConfigurationFailed,
            Self::Offline { .. }
            | Self::HttpStatus { .. }
            | Self::Protocol { .. }
            | Self::VersionMismatch { .. } => FailureReason::OpencodeOffline,
            Self::Timeout { .. } => FailureReason::Timeout,
            Self::Cancelled { .. } | Self::Interrupted { .. } => FailureReason::Infrastructure,
            Self::AgentFailed { code, message } => {
                agent_error_failure_reason(code.as_deref(), message)
            }
        }
    }

    /// Shared core failure class derived from [`Self::failure_reason`].
    #[must_use]
    pub fn failure_class(&self) -> FailureClass {
        RunFailureClassifier::classify(self.failure_reason(), None)
    }

    /// True when the shared classifier treats this error as infrastructure-shaped (never consumes
    /// a task attempt and never trips the repeated-failure gate).
    #[must_use]
    pub fn is_infrastructure(&self) -> bool {
        RunFailureClassifier::is_infrastructure(self.failure_reason(), None)
    }

    /// True when the shared classifier treats this error as task-attributable.
    #[must_use]
    pub fn is_task_attributable(&self) -> bool {
        RunFailureClassifier::is_task_attributable(self.failure_reason(), None)
    }

    /// True for caller cancellation or an externally interrupted session.
    #[must_use]
    pub const fn is_cancelled(&self) -> bool {
        matches!(self, Self::Cancelled { .. } | Self::Interrupted { .. })
    }

    /// Advisory retryability for transient infrastructure failures.
    #[must_use]
    pub const fn retryable(&self) -> bool {
        match self {
            Self::Offline { .. } | Self::Timeout { .. } => true,
            Self::HttpStatus { status, .. } => *status >= 500 || *status == 408 || *status == 429,
            Self::Config { .. }
            | Self::ModelUnavailable { .. }
            | Self::ModelSubstitution { .. }
            | Self::ModelIdentitySubstitution { .. }
            | Self::ModelIdentityMissing { .. }
            | Self::ModelIdentityInvalid { .. }
            | Self::Protocol { .. }
            | Self::VersionMismatch { .. }
            | Self::Cancelled { .. }
            | Self::Interrupted { .. }
            | Self::AgentFailed { .. } => false,
        }
    }

    /// Redacted, human-readable diagnostic message stored in this error.
    #[must_use]
    pub fn message(&self) -> &str {
        match self {
            Self::Config { message }
            | Self::ModelSubstitution { message, .. }
            | Self::ModelIdentitySubstitution { message, .. }
            | Self::ModelIdentityMissing { message }
            | Self::ModelIdentityInvalid { message }
            | Self::Offline { message, .. }
            | Self::HttpStatus { message, .. }
            | Self::Protocol { message, .. }
            | Self::Interrupted { message }
            | Self::AgentFailed { message, .. } => message,
            Self::ModelUnavailable { model, message } => {
                if message.contains(model.as_str()) {
                    message
                } else {
                    model
                }
            }
            Self::VersionMismatch { actual, .. } => actual,
            Self::Timeout { stage, .. } | Self::Cancelled { stage } => stage,
        }
    }

    /// Complete redacted diagnostic including operation, HTTP status or timeout stage when present.
    #[must_use]
    pub fn detail(&self) -> String {
        match self {
            Self::Config { message } => format!("configuration error: {message}"),
            Self::ModelUnavailable { message, .. }
            | Self::ModelSubstitution { message, .. }
            | Self::ModelIdentitySubstitution { message, .. }
            | Self::ModelIdentityMissing { message }
            | Self::ModelIdentityInvalid { message } => format!("{}: {message}", self.code()),
            Self::Offline { operation, message } => {
                format!("unavailable during {operation}: {message}")
            }
            Self::HttpStatus {
                operation,
                status,
                message,
            } => format!("{operation} returned HTTP {status}: {message}"),
            Self::Protocol { operation, message } => {
                format!("protocol error during {operation}: {message}")
            }
            Self::VersionMismatch { expected, actual } => {
                format!("version {actual} is not supported (expected one of: {expected:?})")
            }
            Self::Timeout { stage, timeout_ms } => {
                format!("timed out during {stage} after {timeout_ms} ms")
            }
            Self::Cancelled { stage } => format!("cancelled during {stage}"),
            Self::Interrupted { message } => format!("session was interrupted: {message}"),
            Self::AgentFailed { message, .. } => format!("agent failed: {message}"),
        }
    }
}

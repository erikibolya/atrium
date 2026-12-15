//! Typed errors for process execution, environment policy and path containment.

use std::path::PathBuf;

use atrium_core::FailureReason;
use thiserror::Error;

/// Validation and preparation errors from the child environment policy.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EnvPolicyError {
    /// The environment variable name is syntactically invalid.
    #[error("environment key is invalid: {0}")]
    InvalidKey(String),
    /// The variable is owned by the runner's required guard set and cannot be overridden.
    #[error("environment key is reserved and cannot be overridden: {0}")]
    ReservedKey(String),
    /// The variable name denotes host secrets, credentials or platform state.
    #[error("environment key is not allowed: {0}")]
    DisallowedKey(String),
    /// The environment value for `key` is invalid (for example contains NUL or a newline).
    #[error("environment value for {key} is invalid")]
    InvalidValue {
        /// Rejected key (the value is never echoed in errors).
        key: String,
    },
    /// A configured tool directory or run root path is invalid.
    #[error("path is invalid: {0}")]
    InvalidPath(String),
    /// A path resolves outside its configured root (for example through a symlink).
    #[error("path escapes its configured root: {0}")]
    PathEscape(PathBuf),
    /// Preparing an isolated directory under the run root failed.
    #[error("failed to prepare isolated directory: {0}")]
    Io(String),
}

/// Errors returned by the bounded command runner and its containment policy.
#[derive(Debug, Error)]
pub enum ExecError {
    /// The execution policy is invalid or incomplete.
    #[error("invalid execution policy: {0}")]
    InvalidPolicy(String),
    /// The working directory is missing, does not exist or is not a directory.
    #[error("invalid working directory: {0}")]
    InvalidWorkingDirectory(String),
    /// The working directory canonicalizes outside every configured allowed root.
    #[error("working directory escapes allowed roots: {0}")]
    WorkingDirectoryEscape(PathBuf),
    /// A command argument or launch field is invalid (for example contains NUL).
    #[error("invalid command argument: {0}")]
    InvalidArgument(String),
    /// Environment validation failed.
    #[error(transparent)]
    Environment(#[from] EnvPolicyError),
    /// The executable could not be resolved in the allowlisted PATH or roots.
    #[error("executable not found: {0}")]
    ExecutableNotFound(String),
    /// The executable exists but is not executable or escapes the configured roots.
    #[error("executable is outside allowed roots: {0}")]
    ExecutableNotAllowed(String),
    /// The requested sandbox profile is not implemented by the active launcher.
    #[error("unsupported sandbox profile: {0}")]
    UnsupportedSandbox(String),
    /// The sandbox launcher could not prepare or start a sandbox.
    #[error("sandbox unavailable: {0}")]
    SandboxUnavailable(String),
    /// Spawning the process failed.
    #[error("failed to spawn {program}: {message}")]
    SpawnFailed {
        /// Program that failed to spawn.
        program: String,
        /// Short sanitized failure reason (never includes environment values).
        message: String,
    },
    /// Waiting for the process failed.
    #[error("failed to wait for process: {0}")]
    WaitFailed(String),
    /// Reading output or setting up process pipes failed.
    #[error("process I/O failed: {0}")]
    Io(String),
    /// The asynchronous wrapper could not use the Tokio blocking runtime.
    #[error("runner runtime unavailable: {0}")]
    RuntimeUnavailable(String),
}

impl ExecError {
    /// Maps the error to the shared infrastructure failure classification.
    ///
    /// Spawn, policy, path-containment and sandbox failures are infrastructure-shaped: they must
    /// never consume a task attempt and never count toward the repeated-failure gate.
    #[must_use]
    pub fn failure_reason(&self) -> FailureReason {
        match self {
            Self::UnsupportedSandbox(_)
            | Self::SandboxUnavailable(_)
            | Self::InvalidPolicy(_)
            | Self::WorkingDirectoryEscape(_)
            | Self::Environment(_) => FailureReason::SandboxUnavailable,
            Self::InvalidWorkingDirectory(_)
            | Self::InvalidArgument(_)
            | Self::ExecutableNotFound(_)
            | Self::ExecutableNotAllowed(_)
            | Self::SpawnFailed { .. }
            | Self::WaitFailed(_)
            | Self::Io(_)
            | Self::RuntimeUnavailable(_) => FailureReason::Infrastructure,
        }
    }

    /// Returns true when the error is an infrastructure failure (never a task attempt).
    #[must_use]
    pub fn is_infrastructure(&self) -> bool {
        self.failure_reason().is_infrastructure()
    }
}

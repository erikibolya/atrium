//! Shared run-failure classification.
//!
//! One definition decides whether a failure belongs to the infrastructure (so it never consumes a
//! task attempt and never counts toward the repeated-failure streak), to the task (verify failure,
//! review rejection or agent error) or to configuration (blocked for a human and also excluded
//! from the repeated-failure streak).
//!
//! The persisted reason `VerifyFailed` is reclassified as infrastructure when its feedback names a
//! stale test-host worktree DLL lock (`MSB3026` / `MSB3027`, matched case-insensitively). That
//! mirrors the legacy `AgentAtrium` classifier and keeps lock failures from spending an agent
//! attempt. Agent errors whose upstream diagnostics identify an expired/revoked provider sign-in
//! or invalid provider configuration (`provider.auth`, `provider.config`, ...) map to
//! [`FailureReason::ConfigurationFailed`] so a global credential problem never spends a task
//! attempt, invents a review rejection or trips the task-failure gate.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Broad class of a failure, deciding budget and streak handling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureClass {
    /// Infrastructure-shaped failure. Never consumes a task attempt and is excluded from the
    /// repeated-failure streak; retried on the separate infrastructure budget.
    Infrastructure,
    /// A real task-attributable failure such as verify/test failure, empty diff or agent error.
    TaskAttributable,
    /// A review rejection. The task returns to `Ready` with feedback when progress is made;
    /// repeated feedback or exhausted attempts split/block it through the review policy.
    ReviewRejection,
    /// A configuration, audit-contract or budget failure that blocks for a human instead of
    /// being retried automatically.
    Configuration,
}

impl FailureClass {
    /// Returns the stable `snake_case` wire name of this failure class.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Infrastructure => "infrastructure",
            Self::TaskAttributable => "task_attributable",
            Self::ReviewRejection => "review_rejection",
            Self::Configuration => "configuration",
        }
    }

    /// True for infrastructure-shaped failures.
    #[must_use]
    pub const fn is_infrastructure(self) -> bool {
        matches!(self, Self::Infrastructure)
    }

    /// True for real task-attributable failures only (not infrastructure, review or config).
    #[must_use]
    pub const fn is_task_attributable(self) -> bool {
        matches!(self, Self::TaskAttributable)
    }

    /// True for review rejections.
    #[must_use]
    pub const fn is_review_rejection(self) -> bool {
        matches!(self, Self::ReviewRejection)
    }

    /// True for non-retryable configuration, contract or budget failures.
    #[must_use]
    pub const fn is_configuration(self) -> bool {
        matches!(self, Self::Configuration)
    }

    /// True when this class counts toward the project's repeated-failure streak.
    ///
    /// Infrastructure-shaped failures and routine review rejections are excluded: reviewer
    /// iterations are normal autonomous work and must not stop the project loop or an autonomy
    /// session. Configuration failures have a separate provider gate.
    #[must_use]
    pub const fn counts_toward_failure_streak(self) -> bool {
        matches!(self, Self::TaskAttributable)
    }

    /// True when this failure consumed a normal agent attempt.
    ///
    /// Infrastructure and configuration failures never consume a task attempt; task-attributable
    /// failures and review rejections occur on a real agent attempt.
    #[must_use]
    pub const fn consumes_agent_attempt(self) -> bool {
        matches!(self, Self::TaskAttributable | Self::ReviewRejection)
    }
}

impl fmt::Display for FailureClass {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Typed reason a run, verify step, review or task execution failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureReason {
    /// The worker disappeared or could not accept the command.
    WorkerOffline,
    /// The `OpenCode` runtime/session lane was unavailable or offline.
    OpencodeOffline,
    /// Worktree ensure, reuse, sync, repair or cleanup failed before the agent could work.
    WorktreeFailed,
    /// The run, verify command or renderer exceeded its time limit.
    Timeout,
    /// The queue recovered an expired lease for an orphaned run.
    LeaseExpired,
    /// A lease renewal found the lease was lost or revoked while running.
    LeaseLost,
    /// The worker sandbox (bubblewrap/Docker/process containment) was unavailable or failed.
    SandboxUnavailable,
    /// The renderer environment or adapter failed (toolchain resolution, renderer crash,
    /// protocol error, stale renderer build or invalid manifest).
    RendererEnvironmentFailed,
    /// Artifact or output IO failed (storage, hash mismatch, bounded output handling).
    ArtifactIoFailed,
    /// Legacy catch-all infrastructure failure.
    Infrastructure,
    /// A real compile, build or test failure attributable to the task.
    VerifyFailed,
    /// An essential verification dependency or service was unavailable. This is
    /// infrastructure-shaped and never a task-attributable verification failure.
    VerificationUnavailable,
    /// The verify command left the worktree dirty, so the verified tree differs from the commit.
    VerifyDirtyTree,
    /// The run produced no diff while a non-empty diff is required.
    EmptyDiff,
    /// `OpenCode` ran but failed for a reason attributable to the agent attempt/task.
    OpencodeFailed,
    /// An unexpected run failure that is not known to be infrastructure-shaped.
    Unexpected,
    /// The reviewer rejected the run; feedback handling uses the signature/retry policy.
    ReviewRejected,
    /// Project configuration needed to run the task is missing or invalid.
    ConfigurationFailed,
    /// Reviewer configuration or run evidence needed for review is missing or invalid.
    ReviewerConfigFailed,
    /// A task, project or daily budget was exhausted; retrying would keep spending.
    BudgetExhausted,
    /// A read-only audit returned a missing, malformed or oversized report.
    AuditReportInvalid,
}

impl FailureReason {
    /// Returns the stable `snake_case` wire name of this failure reason.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::WorkerOffline => "worker_offline",
            Self::OpencodeOffline => "opencode_offline",
            Self::WorktreeFailed => "worktree_failed",
            Self::Timeout => "timeout",
            Self::LeaseExpired => "lease_expired",
            Self::LeaseLost => "lease_lost",
            Self::SandboxUnavailable => "sandbox_unavailable",
            Self::RendererEnvironmentFailed => "renderer_environment_failed",
            Self::ArtifactIoFailed => "artifact_io_failed",
            Self::Infrastructure => "infrastructure",
            Self::VerifyFailed => "verify_failed",
            Self::VerificationUnavailable => "verification_unavailable",
            Self::VerifyDirtyTree => "verify_dirty_tree",
            Self::EmptyDiff => "empty_diff",
            Self::OpencodeFailed => "opencode_failed",
            Self::Unexpected => "unexpected",
            Self::ReviewRejected => "review_rejected",
            Self::ConfigurationFailed => "configuration_failed",
            Self::ReviewerConfigFailed => "reviewer_config_failed",
            Self::BudgetExhausted => "budget_exhausted",
            Self::AuditReportInvalid => "audit_report_invalid",
        }
    }

    /// The failure class of this reason before any feedback-based lock reclassification.
    #[must_use]
    pub const fn class(self) -> FailureClass {
        match self {
            Self::WorkerOffline
            | Self::OpencodeOffline
            | Self::WorktreeFailed
            | Self::Timeout
            | Self::LeaseExpired
            | Self::LeaseLost
            | Self::SandboxUnavailable
            | Self::RendererEnvironmentFailed
            | Self::ArtifactIoFailed
            | Self::Infrastructure
            | Self::VerificationUnavailable => FailureClass::Infrastructure,
            Self::VerifyFailed
            | Self::VerifyDirtyTree
            | Self::EmptyDiff
            | Self::OpencodeFailed
            | Self::Unexpected => FailureClass::TaskAttributable,
            Self::ReviewRejected => FailureClass::ReviewRejection,
            Self::ConfigurationFailed
            | Self::ReviewerConfigFailed
            | Self::BudgetExhausted
            | Self::AuditReportInvalid => FailureClass::Configuration,
        }
    }

    /// True when this reason's base class is infrastructure (ignoring feedback reclassification).
    #[must_use]
    pub const fn is_infrastructure(self) -> bool {
        self.class().is_infrastructure()
    }
}

impl fmt::Display for FailureReason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Temporary-failure exit code a verify command returns when an essential verification service
/// is unavailable. Treated like the explicit marker below and never as a task failure.
pub const VERIFY_UNAVAILABLE_EXIT_CODE: i32 = 75;
/// Explicit line prefix a verify command prints when an essential verification dependency is
/// unavailable, even if the wrapper cannot preserve exit code 75.
pub const VERIFY_UNAVAILABLE_MARKER: &str = "ATRIUM_VERIFY_UNAVAILABLE:";
/// Base and maximum delay for automatic verification-unavailable retries. The delay grows
/// exponentially with the infrastructure attempt count and never consumes a task attempt.
pub const VERIFICATION_UNAVAILABLE_RETRY_BASE_MS: i64 = 15_000;
/// Maximum delay between verification-unavailable retries.
pub const VERIFICATION_UNAVAILABLE_RETRY_MAX_MS: i64 = 300_000;

/// `MSBuild`'s "could not copy while the file is locked" warning/error code.
pub const MSB3026: &str = "MSB3026";
/// `MSBuild`'s "could not copy the file" error code.
pub const MSB3027: &str = "MSB3027";

/// True when `output` contains the `MSB3026` or `MSB3027` lock marker, ignoring ASCII case.
#[must_use]
pub fn contains_msb_lock_marker(output: &str) -> bool {
    contains_ignore_ascii_case(output, MSB3026) || contains_ignore_ascii_case(output, MSB3027)
}

/// True when verify output contains a line starting with [`VERIFY_UNAVAILABLE_MARKER`].
///
/// Requiring the marker at the start of a line prevents ordinary test output that happens to
/// mention the marker from reclassifying a real task failure.
#[must_use]
pub fn contains_verify_unavailable_marker(output: &str) -> bool {
    output
        .lines()
        .any(|line| line.trim_start().starts_with(VERIFY_UNAVAILABLE_MARKER))
}

/// True when verify evidence reports that an essential verification service was unavailable.
#[must_use]
pub fn is_verify_unavailable(exit_code: Option<i32>, output: &str) -> bool {
    exit_code == Some(VERIFY_UNAVAILABLE_EXIT_CODE) || contains_verify_unavailable_marker(output)
}

/// Exponential delay before retrying a verification-unavailable run.
///
/// `infrastructure_attempts` is the counter after recording the current failure (starting at 1).
#[must_use]
pub fn verification_unavailable_retry_delay_ms(infrastructure_attempts: u32) -> i64 {
    let exponent = infrastructure_attempts.saturating_sub(1).min(5);
    let multiplier = 1_i64 << exponent;
    let delay = VERIFICATION_UNAVAILABLE_RETRY_BASE_MS.saturating_mul(multiplier);
    if delay > VERIFICATION_UNAVAILABLE_RETRY_MAX_MS {
        VERIFICATION_UNAVAILABLE_RETRY_MAX_MS
    } else {
        delay
    }
}

/// True when verify output/diagnostics indicates a missing executable or toolchain (for example
/// shell exit 127 / "command not found"). This is an environment/configuration failure, never a
/// task-attributable verify failure.
#[must_use]
pub fn contains_missing_toolchain_marker(output: &str) -> bool {
    const PHRASES: [&str; 4] = [
        "command not found",
        "executable file not found",
        "is not recognized as an internal or external command",
        "cannot execute binary file",
    ];
    let lower = output.to_ascii_lowercase();
    let shell_not_found = lower.lines().any(|line| {
        line.trim()
            .strip_suffix(": not found")
            .is_some_and(|prefix| {
                prefix.split_once(':').is_some_and(|(shell, _)| {
                    matches!(
                        shell.rsplit('/').next(),
                        Some("sh" | "bash" | "zsh" | "dash")
                    )
                })
            })
    });
    // Rust also reports ENOENT for missing source files, manifests and test fixtures.
    // Only treat it as a toolchain failure with evidence of a process launch failure.
    let launch_failed = lower.contains("no such file or directory (os error 2)")
        && (lower.contains("could not execute process") || lower.contains("failed to spawn"));
    PHRASES.iter().any(|phrase| lower.contains(phrase))
        || shell_not_found
        || launch_failed
        || lower.contains("exit code some(127)")
        || [
            "\"exit_code\":",
            "exit code ",
            "exit code:",
            "exit status ",
            "exit status:",
        ]
        .iter()
        .any(|marker| {
            lower.split(marker).skip(1).any(|tail| {
                tail.trim_start()
                    .strip_prefix("127")
                    .is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_digit()))
            })
        })
}

fn contains_ignore_ascii_case(haystack: &str, needle: &str) -> bool {
    let needle = needle.as_bytes();
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }

    haystack
        .as_bytes()
        .windows(needle.len())
        .any(|window| window.eq_ignore_ascii_case(needle))
}

/// Normalizes an upstream error code for provider auth/configuration matching.
fn normalized_error_code(code: &str) -> String {
    code.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

/// Exact upstream OpenAI/ChatGPT expired/revoked sign-in diagnostic.
///
/// The worker still attaches structured diagnostics for this error; matching only the complete
/// upstream diagnostic keeps snippets from task output or feedback from being misclassified.
pub const PROVIDER_AUTH_EXPIRED_DIAGNOSTIC: &str =
    "This ChatGPT sign-in has expired or was revoked. Connect again.";

/// Exact provider configuration diagnostics recognized as a last-resort fallback when an upstream
/// agent error carries no structured error code.
const PROVIDER_CONFIG_DIAGNOSTICS: [&str; 3] = [
    "Provider is not configured.",
    "Provider configuration is invalid.",
    "Missing provider configuration.",
];

/// True when an upstream agent/provider error code identifies an expired/revoked provider sign-in
/// (for example `provider.auth` / `ProviderAuthError`) that requires a human to reconnect the
/// provider.
///
/// Only provider-scoped authentication diagnostics are matched; generic error codes such as
/// `auth`, `config`, `forbidden` or `unauthorized` are deliberately excluded so ordinary task
/// errors can never be misclassified as a global provider configuration problem.
#[must_use]
pub fn is_provider_auth_error_code(code: &str) -> bool {
    matches!(
        normalized_error_code(code).as_str(),
        "providerauth"
            | "providerautherror"
            | "providerunauthorized"
            | "providerunauthenticated"
            | "invalidapikey"
            | "missingapikey"
            | "apikeyinvalid"
    )
}

/// True when an upstream agent/provider error code identifies a global provider configuration or
/// authentication failure that blocks for a human instead of consuming a task attempt.
///
/// Matches `provider.auth` (including dotted/snake/camel variants such as `ProviderAuthError`) and
/// provider configuration codes such as `provider.config` / `ProviderConfigError`. Ordinary
/// provider/task errors such as `ProviderError` return false.
#[must_use]
pub fn is_configuration_agent_error_code(code: &str) -> bool {
    is_provider_auth_error_code(code)
        || matches!(
            normalized_error_code(code).as_str(),
            "providerconfig"
                | "providerconfigerror"
                | "providerconfiguration"
                | "providerconfigurationerror"
                | "providernotconfigured"
                | "providerinvalidconfig"
        )
}

/// True when `text` is exactly the complete upstream OpenAI/ChatGPT expired or revoked sign-in
/// diagnostic (case-insensitive, surrounding whitespace ignored).
///
/// Fragments such as "sign-in has expired" or "sign-in was revoked", generic auth wording and
/// messages that merely mention `provider.auth` never match: task output, verify logs or reviewer
/// feedback can legitimately contain those phrases.
#[must_use]
pub fn contains_provider_auth_error_text(text: &str) -> bool {
    text.trim()
        .eq_ignore_ascii_case(PROVIDER_AUTH_EXPIRED_DIAGNOSTIC)
}

/// True when `text` is exactly one of the known provider configuration diagnostics (or the exact
/// expired sign-in diagnostic). Freeform fragments and code-like substrings do not match.
#[must_use]
pub fn contains_configuration_agent_error_text(text: &str) -> bool {
    contains_provider_auth_error_text(text)
        || PROVIDER_CONFIG_DIAGNOSTICS
            .iter()
            .any(|diagnostic| text.trim().eq_ignore_ascii_case(diagnostic))
}

fn explicit_error_code(code: Option<&str>) -> Option<&str> {
    code.map(str::trim).filter(|value| !value.is_empty())
}

/// True when an upstream agent error code, or (only when no code was supplied) the exact full
/// upstream diagnostic, identifies an expired/revoked provider sign-in.
///
/// An explicit non-provider error code wins over free text: for example `ProviderError` paired
/// with an expired-sign-in phrase stays task-attributable.
#[must_use]
pub fn is_provider_auth_error(code: Option<&str>, message: &str) -> bool {
    match explicit_error_code(code) {
        Some(code) => is_provider_auth_error_code(code),
        None => contains_provider_auth_error_text(message),
    }
}

/// True when an upstream agent error code, or (only when no code was supplied) the exact full
/// upstream diagnostic, identifies a provider auth/configuration problem.
#[must_use]
pub fn is_configuration_agent_error(code: Option<&str>, message: &str) -> bool {
    match explicit_error_code(code) {
        Some(code) => is_configuration_agent_error_code(code),
        None => contains_configuration_agent_error_text(message),
    }
}

/// Canonical structured error code for an expired/revoked provider sign-in.
pub const PROVIDER_AUTH_ERROR_CODE: &str = "provider.auth";

/// Canonical structured error code for a global provider configuration error.
pub const PROVIDER_CONFIG_ERROR_CODE: &str = "provider.config";

/// Returns the canonical provider configuration error code recognized from structured upstream
/// diagnostics or, only when no upstream code was supplied, the exact full diagnostic text.
///
/// This lets the worker attach a structured `configuration_error_code` marker for code-less
/// provider auth/config failures so the server's global configuration gate never has to inspect
/// freeform error messages. Generic code-less messages and explicit non-provider codes return
/// `None`.
#[must_use]
pub fn configuration_agent_error_code(code: Option<&str>, message: &str) -> Option<&'static str> {
    if let Some(code) = explicit_error_code(code) {
        if is_provider_auth_error_code(code) {
            return Some(PROVIDER_AUTH_ERROR_CODE);
        }
        if is_configuration_agent_error_code(code) {
            return Some(PROVIDER_CONFIG_ERROR_CODE);
        }
        return None;
    }
    if contains_provider_auth_error_text(message) {
        Some(PROVIDER_AUTH_ERROR_CODE)
    } else if contains_configuration_agent_error_text(message) {
        Some(PROVIDER_CONFIG_ERROR_CODE)
    } else {
        None
    }
}

/// Maps an in-session agent error to the shared failure reason.
///
/// Provider auth/configuration errors (`provider.auth`, expired sign-in, missing/invalid provider
/// config, ...) are configuration failures (non-task-attributable, never consuming a task
/// attempt); all other agent failures remain task-attributable `OpencodeFailed`.
#[must_use]
pub fn agent_error_failure_reason(code: Option<&str>, message: &str) -> FailureReason {
    if is_configuration_agent_error(code, message) {
        FailureReason::ConfigurationFailed
    } else {
        FailureReason::OpencodeFailed
    }
}

/// Classifies a failure reason together with optional feedback.
///
/// A `VerifyFailed` reason with an `MSB3026`/`MSB3027` lock, a missing toolchain,
/// verification-unavailable marker or disk or PostgreSQL shared memory exhaustion is
/// infrastructure. Every other reason keeps its base [`FailureReason::class`].
#[must_use]
pub fn classify_failure(reason: FailureReason, feedback: Option<&str>) -> FailureClass {
    if reason == FailureReason::VerifyFailed
        && feedback.is_some_and(|text| {
            contains_msb_lock_marker(text)
                || contains_missing_toolchain_marker(text)
                || contains_verify_unavailable_marker(text)
                || text.lines().any(|line| {
                    line.contains("No space left on device (os error 28)")
                        || line.contains("There is not enough space on the disk. (os error 112)")
                        || line.contains("IO failure on output stream: No space left on device")
                        || matches!(
                            line.trim(),
                            "npm ERR! code ENOSPC" | "npm error code ENOSPC"
                        )
                        || line
                            .split_once("could not resize shared memory segment \"/PostgreSQL.")
                            .is_some_and(|(_, detail)| {
                                detail.contains("bytes: No space left on device")
                            })
                })
        })
    {
        FailureClass::Infrastructure
    } else {
        reason.class()
    }
}

/// True when the failure is infrastructure-shaped and must not consume a task attempt or count in
/// the repeated-failure streak.
#[must_use]
pub fn is_infrastructure(reason: FailureReason, feedback: Option<&str>) -> bool {
    classify_failure(reason, feedback).is_infrastructure()
}

/// True when the failure counts as task-attributable for the repeated-failure streak.
///
/// Only task-attributable failures advance the streak. Review feedback has a separate
/// repetition check, and provider configuration has its own pause threshold.
#[must_use]
pub fn is_task_attributable_failure(reason: FailureReason, feedback: Option<&str>) -> bool {
    classify_failure(reason, feedback).counts_toward_failure_streak()
}

/// Namespace matching the shared `RunFailureClassifier` contract referenced by the architecture
/// and wire contracts.
#[derive(Debug, Clone, Copy)]
pub struct RunFailureClassifier;

impl RunFailureClassifier {
    /// Classifies a failure reason and optional feedback. See [`classify_failure`].
    #[must_use]
    pub fn classify(reason: FailureReason, feedback: Option<&str>) -> FailureClass {
        classify_failure(reason, feedback)
    }

    /// True when the failure is infrastructure-shaped. See [`is_infrastructure`].
    #[must_use]
    pub fn is_infrastructure(reason: FailureReason, feedback: Option<&str>) -> bool {
        is_infrastructure(reason, feedback)
    }

    /// True when the failure counts toward the repeated-failure streak. See
    /// [`is_task_attributable_failure`].
    #[must_use]
    pub fn is_task_attributable(reason: FailureReason, feedback: Option<&str>) -> bool {
        classify_failure(reason, feedback).counts_toward_failure_streak()
    }

    /// Maps an in-session agent error to the shared failure reason. See
    /// [`agent_error_failure_reason`].
    #[must_use]
    pub fn agent_error_failure_reason(code: Option<&str>, message: &str) -> FailureReason {
        agent_error_failure_reason(code, message)
    }

    /// True when feedback/code identifies an expired/revoked provider sign-in. See
    /// [`is_provider_auth_error`].
    #[must_use]
    pub fn is_provider_auth_error(code: Option<&str>, message: &str) -> bool {
        is_provider_auth_error(code, message)
    }

    /// True when feedback contains a case-insensitive `MSB3026`/`MSB3027` lock marker.
    #[must_use]
    pub fn contains_lock_marker(output: &str) -> bool {
        contains_msb_lock_marker(output)
    }

    /// True when feedback indicates a missing executable/toolchain (exit 127 / command not found).
    #[must_use]
    pub fn contains_missing_toolchain_marker(output: &str) -> bool {
        contains_missing_toolchain_marker(output)
    }

    /// True when verify output contains the explicit verification-unavailable marker.
    #[must_use]
    pub fn contains_verify_unavailable_marker(output: &str) -> bool {
        contains_verify_unavailable_marker(output)
    }

    /// True when verify exit code/marker reports an unavailable verification service.
    #[must_use]
    pub fn is_verify_unavailable(exit_code: Option<i32>, output: &str) -> bool {
        is_verify_unavailable(exit_code, output)
    }
}

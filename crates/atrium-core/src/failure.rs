//! Shared run-failure classification.
//!
//! One definition decides whether a failure belongs to the infrastructure (so it never consumes a
//! task attempt and never counts toward the repeated-failure streak) or to the task (verify
//! failure, review rejection, agent error or a non-retryable configuration/budget block).
//!
//! The persisted reason `VerifyFailed` is reclassified as infrastructure when its feedback names a
//! stale test-host worktree DLL lock (`MSB3026` / `MSB3027`, matched case-insensitively). That
//! mirrors the legacy `AgentAtrium` classifier and keeps lock failures from spending an agent
//! attempt.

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
    /// Only infrastructure-shaped failures are excluded; every other class is task-attributable
    /// for failure-gate purposes.
    #[must_use]
    pub const fn counts_toward_failure_streak(self) -> bool {
        !self.is_infrastructure()
    }

    /// True when this failure consumed a normal agent attempt.
    ///
    /// Infrastructure failures never consume a task attempt; all other classes occur on a real
    /// agent attempt.
    #[must_use]
    pub const fn consumes_agent_attempt(self) -> bool {
        !self.is_infrastructure()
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
            | Self::Infrastructure => FailureClass::Infrastructure,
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

/// `MSBuild`'s "could not copy while the file is locked" warning/error code.
pub const MSB3026: &str = "MSB3026";
/// `MSBuild`'s "could not copy the file" error code.
pub const MSB3027: &str = "MSB3027";

/// True when `output` contains the `MSB3026` or `MSB3027` lock marker, ignoring ASCII case.
#[must_use]
pub fn contains_msb_lock_marker(output: &str) -> bool {
    contains_ignore_ascii_case(output, MSB3026) || contains_ignore_ascii_case(output, MSB3027)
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

/// Classifies a failure reason together with optional feedback.
///
/// A `VerifyFailed` reason whose feedback contains an `MSB3026`/`MSB3027` lock marker or a
/// missing-executable/toolchain marker (case-insensitive) is infrastructure: the task never got a
/// fair verify attempt. Every other reason keeps its base [`FailureReason::class`].
#[must_use]
pub fn classify_failure(reason: FailureReason, feedback: Option<&str>) -> FailureClass {
    if reason == FailureReason::VerifyFailed
        && feedback.is_some_and(|text| {
            contains_msb_lock_marker(text) || contains_missing_toolchain_marker(text)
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
/// This is the exact complement of [`is_infrastructure`]: every non-infrastructure class
/// (including configuration blocks and review rejections) breaks the infrastructure-only streak.
#[must_use]
pub fn is_task_attributable_failure(reason: FailureReason, feedback: Option<&str>) -> bool {
    !is_infrastructure(reason, feedback)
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
        is_task_attributable_failure(reason, feedback)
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
}

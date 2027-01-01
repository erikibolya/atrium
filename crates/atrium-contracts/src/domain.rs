//! Wire-side mirrors of `atrium-core` enums with explicit conversions.
//!
//! `atrium-core` owns the pure domain vocabulary and deliberately does not depend on schema
//! generation. The contracts crate mirrors those enums with the exact same `snake_case` wire
//! strings and provides `From` conversions in both directions; conversion tests assert that every
//! core variant serializes to the same string as its wire mirror. Server/worker code converts at
//! the boundary instead of re-implementing domain rules.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

macro_rules! wire_enum {
    (
        $(#[$meta:meta])*
        $name:ident from $core:path {
            $(
                $(#[$variant_meta:meta])*
                $variant:ident => $wire:literal => $core_variant:ident
            ),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
            JsonSchema,
        )]
        #[serde(rename_all = "snake_case")]
        pub enum $name {
            $(
                $(#[$variant_meta])*
                $variant,
            )+
        }

        impl $name {
            /// Every known variant in declaration order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// Returns the stable `snake_case` wire name.
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $wire),+
                }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(self.as_str())
            }
        }

        impl From<$core> for $name {
            fn from(value: $core) -> Self {
                match value {
                    $(<$core>::$core_variant => Self::$variant),+
                }
            }
        }

        impl From<$name> for $core {
            fn from(value: $name) -> Self {
                match value {
                    $(<$name>::$variant => <$core>::$core_variant),+
                }
            }
        }
    };
}

wire_enum! {
    /// Lifecycle status of a task or goal.
    TaskStatus from atrium_core::TaskStatus {
        /// Captured but not queued for execution.
        Backlog => "backlog" => Backlog,
        /// Queued and claimable by a worker.
        Ready => "ready" => Ready,
        /// Claimed and executing in a run.
        Running => "running" => Running,
        /// Awaiting verify/review or a human Design Studio decision.
        Review => "review" => Review,
        /// Completed successfully.
        Done => "done" => Done,
        /// Stopped and needs a human decision or retry.
        Blocked => "blocked" => Blocked,
        /// Closed without completion.
        Cancelled => "cancelled" => Cancelled,
    }
}

wire_enum! {
    /// What kind of output a task produces and which gates apply.
    TaskKind from atrium_core::TaskKind {
        /// Normal code or documentation delivery task.
        Implementation => "implementation" => Implementation,
        /// Human-only Design Studio study; never automerged.
        DesignStudy => "design_study" => DesignStudy,
        /// Read-only audit task.
        Audit => "audit" => Audit,
        /// Implementation task backed by visual evidence.
        VisualTask => "visual_task" => VisualTask,
    }
}

wire_enum! {
    /// Lifecycle status of one run attempt.
    RunStatus from atrium_core::RunStatus {
        /// The worker claimed the command and is preparing the worktree/toolchain.
        Starting => "starting" => Starting,
        /// The agent, verify command or renderer is executing.
        Running => "running" => Running,
        /// The run is waiting for an approval decision.
        WaitingForApproval => "waiting_for_approval" => WaitingForApproval,
        /// The run finished successfully and its evidence is available.
        Succeeded => "succeeded" => Succeeded,
        /// The run failed; the cause is recorded as a typed failure reason.
        Failed => "failed" => Failed,
        /// The run was cancelled by a human, lease loss or shutdown.
        Cancelled => "cancelled" => Cancelled,
    }
}

wire_enum! {
    /// How much of the review gate a project delegates to the autonomous supervisor.
    MergePolicy from atrium_core::MergePolicy {
        /// Reviewer-approved work waits for a human decision before merge.
        HumanApproval => "human_approval" => HumanApproval,
        /// Reviewer-approved work may be merged automatically after deterministic verify passes.
        FullAutonomy => "full_autonomy" => FullAutonomy,
    }
}

wire_enum! {
    /// Broad class of a run failure.
    FailureClass from atrium_core::FailureClass {
        /// Infrastructure-shaped failure; never consumes a task attempt.
        Infrastructure => "infrastructure" => Infrastructure,
        /// Task-attributable failure such as verify/test failure or agent error.
        TaskAttributable => "task_attributable" => TaskAttributable,
        /// Review rejection governed by the feedback signature gate.
        ReviewRejection => "review_rejection" => ReviewRejection,
        /// Configuration, audit-contract or budget failure that blocks for a human.
        Configuration => "configuration" => Configuration,
    }
}

wire_enum! {
    /// Typed reason a run, verify step, review or task execution failed.
    FailureReason from atrium_core::FailureReason {
        /// The worker disappeared or could not accept the command.
        WorkerOffline => "worker_offline" => WorkerOffline,
        /// The `OpenCode` runtime/session lane was unavailable or offline.
        OpencodeOffline => "opencode_offline" => OpencodeOffline,
        /// Worktree ensure, reuse, sync, repair or cleanup failed.
        WorktreeFailed => "worktree_failed" => WorktreeFailed,
        /// The run, verify command or renderer exceeded its time limit.
        Timeout => "timeout" => Timeout,
        /// The queue recovered an expired lease for an orphaned run.
        LeaseExpired => "lease_expired" => LeaseExpired,
        /// A lease renewal found the lease was lost or revoked while running.
        LeaseLost => "lease_lost" => LeaseLost,
        /// The worker sandbox was unavailable or failed.
        SandboxUnavailable => "sandbox_unavailable" => SandboxUnavailable,
        /// The renderer environment or adapter failed.
        RendererEnvironmentFailed => "renderer_environment_failed" => RendererEnvironmentFailed,
        /// Artifact or output IO failed.
        ArtifactIoFailed => "artifact_io_failed" => ArtifactIoFailed,
        /// Legacy catch-all infrastructure failure.
        Infrastructure => "infrastructure" => Infrastructure,
        /// A real compile, build or test failure attributable to the task.
        VerifyFailed => "verify_failed" => VerifyFailed,
        /// An essential verification dependency or service was unavailable.
        VerificationUnavailable => "verification_unavailable" => VerificationUnavailable,
        /// The verify command left the worktree dirty.
        VerifyDirtyTree => "verify_dirty_tree" => VerifyDirtyTree,
        /// The run produced no diff while a non-empty diff is required.
        EmptyDiff => "empty_diff" => EmptyDiff,
        /// `OpenCode` ran but failed for a task-attributable reason.
        OpencodeFailed => "opencode_failed" => OpencodeFailed,
        /// An unexpected run failure not known to be infrastructure-shaped.
        Unexpected => "unexpected" => Unexpected,
        /// The reviewer rejected the run.
        ReviewRejected => "review_rejected" => ReviewRejected,
        /// Project configuration needed to run the task is missing or invalid.
        ConfigurationFailed => "configuration_failed" => ConfigurationFailed,
        /// Reviewer configuration or run evidence needed for review is invalid.
        ReviewerConfigFailed => "reviewer_config_failed" => ReviewerConfigFailed,
        /// A task, project or daily budget was exhausted.
        BudgetExhausted => "budget_exhausted" => BudgetExhausted,
        /// A read-only audit returned a missing, malformed or oversized report.
        AuditReportInvalid => "audit_report_invalid" => AuditReportInvalid,
    }
}

wire_enum! {
    /// Reviewer verdict recorded as evidence.
    ReviewVerdict from atrium_core::ReviewVerdict {
        /// The reviewer approved the run.
        Approve => "approve" => Approve,
        /// The reviewer rejected the run.
        Reject => "reject" => Reject,
        /// The reviewer could not produce a usable verdict.
        Error => "error" => Error,
    }
}

wire_enum! {
    /// Severity of a reviewer finding.
    ReviewFindingSeverity from atrium_core::ReviewFindingSeverity {
        /// Blocks approval; must be fixed.
        Blocker => "blocker" => Blocker,
        /// Significant issue included in the feedback signature.
        Major => "major" => Major,
        /// Minor issue excluded from the signature.
        Minor => "minor" => Minor,
        /// Trivial nit excluded from the signature.
        Nit => "nit" => Nit,
    }
}

wire_enum! {
    /// What the review-feedback policy decided after a rejection.
    ReviewFeedbackAction from atrium_core::ReviewFeedbackAction {
        /// Return the task to `Ready` with the reviewer feedback.
        Retry => "retry" => Retry,
        /// Split stalled feedback into a remediation goal.
        Split => "split" => Split,
        /// Block the task for a human.
        Block => "block" => Block,
    }
}

wire_enum! {
    /// Stable reason code for a review-feedback decision.
    ReviewFeedbackReason from atrium_core::ReviewFeedbackReason {
        /// Feedback changed and the task returns to `Ready`.
        NewFeedback => "new_feedback" => NewFeedback,
        /// The same signature repeated beyond the configured limit.
        SameSignature => "same_signature" => SameSignature,
        /// Too many distinct signatures were seen.
        DistinctSignatureLimit => "distinct_signature_limit" => DistinctSignatureLimit,
        /// Multiple independent blocker findings cannot be answered by one attempt.
        MultipleBlockers => "multiple_blockers" => MultipleBlockers,
        /// The hard agent attempt budget is spent.
        AgentBudget => "agent_budget" => AgentBudget,
        /// A task, project or daily budget is exhausted.
        BudgetExhausted => "budget_exhausted" => BudgetExhausted,
        /// Reviewer configuration or run evidence is invalid.
        ConfigurationFailure => "configuration_failure" => ConfigurationFailure,
        /// A reviewer requires externally supplied evidence.
        ExternalDependency => "external_dependency" => ExternalDependency,
        /// Repeated recoveries require a human split decision.
        ScopeBudgetEscalation => "scope_budget_escalation" => ScopeBudgetEscalation,
    }
}

/// Classification carried by worker/renderer protocol errors (`infrastructure` or `task`).
///
/// The server validates this proposed classification against the shared `RunFailureClassifier`;
/// `task` maps to [`FailureClass::TaskAttributable`] in core domain terms.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ProtocolFailureClass {
    /// Infrastructure-shaped failure; never consumes a task attempt.
    Infrastructure,
    /// Task-attributable failure.
    Task,
}

impl ProtocolFailureClass {
    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Infrastructure => "infrastructure",
            Self::Task => "task",
        }
    }
}

impl fmt::Display for ProtocolFailureClass {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl From<ProtocolFailureClass> for atrium_core::FailureClass {
    fn from(value: ProtocolFailureClass) -> Self {
        match value {
            ProtocolFailureClass::Infrastructure => Self::Infrastructure,
            ProtocolFailureClass::Task => Self::TaskAttributable,
        }
    }
}

impl TryFrom<atrium_core::FailureClass> for ProtocolFailureClass {
    type Error = ();

    fn try_from(value: atrium_core::FailureClass) -> Result<Self, Self::Error> {
        match value {
            atrium_core::FailureClass::Infrastructure => Ok(Self::Infrastructure),
            atrium_core::FailureClass::TaskAttributable => Ok(Self::Task),
            atrium_core::FailureClass::ReviewRejection
            | atrium_core::FailureClass::Configuration => Err(()),
        }
    }
}

/// One structured reviewer finding on the wire.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewFinding {
    /// File path the finding refers to (empty when unlocated).
    pub file: String,
    /// Optional one-based line number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// Severity of the finding.
    pub severity: ReviewFindingSeverity,
    /// Finding message text.
    pub message: String,
}

impl ReviewFinding {
    /// Shortens already redacted fields for transport or display, retaining
    /// distinct locations and the human-evidence requirement.
    #[must_use]
    pub fn bounded(&self, file_limit: usize, message_limit: usize) -> Self {
        use atrium_core::ReviewFeedbackPolicy;
        Self {
            file: ReviewFeedbackPolicy::bounded_location(&self.file, file_limit),
            message: ReviewFeedbackPolicy::bounded_evidence(&self.message, message_limit),
            ..*self
        }
    }
}

impl From<atrium_core::ReviewFinding> for ReviewFinding {
    fn from(value: atrium_core::ReviewFinding) -> Self {
        Self {
            file: value.file,
            line: value.line,
            severity: value.severity.into(),
            message: value.message,
        }
    }
}

impl From<ReviewFinding> for atrium_core::ReviewFinding {
    fn from(value: ReviewFinding) -> Self {
        Self {
            file: value.file,
            line: value.line,
            severity: value.severity.into(),
            message: value.message,
        }
    }
}

/// Reviewer evidence structure shared with the core signature policy.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewEvidence {
    /// Reviewer verdict; `None` cannot describe a decision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verdict: Option<ReviewVerdict>,
    /// Stable machine-readable error code when the reviewer errored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    /// Short reviewer summary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Structured findings.
    #[serde(default)]
    pub findings: Vec<ReviewFinding>,
    /// Reviewer error message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Reviewer feedback text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback: Option<String>,
}

impl From<atrium_core::ReviewEvidence> for ReviewEvidence {
    fn from(value: atrium_core::ReviewEvidence) -> Self {
        Self {
            verdict: value.verdict.map(Into::into),
            error_code: value.error_code,
            summary: value.summary,
            findings: value.findings.into_iter().map(Into::into).collect(),
            error: value.error,
            feedback: value.feedback,
        }
    }
}

impl From<ReviewEvidence> for atrium_core::ReviewEvidence {
    fn from(value: ReviewEvidence) -> Self {
        Self {
            verdict: value.verdict.map(Into::into),
            error_code: value.error_code,
            summary: value.summary,
            findings: value.findings.into_iter().map(Into::into).collect(),
            error: value.error,
            feedback: value.feedback,
        }
    }
}

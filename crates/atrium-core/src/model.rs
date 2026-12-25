//! Core enums and status predicates for tasks, runs and merge policy.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Lifecycle status of a task or goal.
///
/// The wire names are lowercase `snake_case` (`backlog`, `ready`, ...). A task is *open* while it
/// is in any status other than [`TaskStatus::Done`] or [`TaskStatus::Cancelled`]; that matches the
/// parent-goal rule so board and goal projections agree on what keeps a goal open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    /// Captured but not queued for execution.
    Backlog,
    /// Queued and claimable by a worker.
    Ready,
    /// Claimed and executing in a run.
    Running,
    /// Awaiting verify/review or a human Design Studio decision.
    Review,
    /// Completed successfully.
    Done,
    /// Stopped and needs a human decision or retry.
    Blocked,
    /// Closed without completion; cancelled children do not keep a parent goal open.
    Cancelled,
}

impl TaskStatus {
    /// Returns the stable `snake_case` wire name of this status.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Backlog => "backlog",
            Self::Ready => "ready",
            Self::Running => "running",
            Self::Review => "review",
            Self::Done => "done",
            Self::Blocked => "blocked",
            Self::Cancelled => "cancelled",
        }
    }

    /// True for the closed statuses `Done` and `Cancelled`.
    #[must_use]
    pub const fn is_closed(self) -> bool {
        matches!(self, Self::Done | Self::Cancelled)
    }

    /// True when the task is still open (the opposite of [`TaskStatus::is_closed`]).
    #[must_use]
    pub const fn is_open(self) -> bool {
        !self.is_closed()
    }

    /// True for terminal statuses; terminal tasks have no outgoing transitions.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        self.is_closed()
    }

    /// Base transitions available to an ordinary task, independent of task kind.
    ///
    /// The read-only audit fast path `Running -> Done` and the audit prohibition on `Review` are
    /// kind-specific and live in [`TaskStateMachine`](crate::TaskStateMachine).
    #[must_use]
    pub const fn allowed_transitions(self) -> &'static [Self] {
        match self {
            Self::Backlog | Self::Blocked => &[Self::Ready, Self::Cancelled],
            Self::Ready => &[Self::Running, Self::Backlog, Self::Blocked, Self::Cancelled],
            Self::Running => &[Self::Review, Self::Ready, Self::Blocked, Self::Cancelled],
            Self::Review => &[Self::Done, Self::Ready, Self::Blocked, Self::Cancelled],
            Self::Done | Self::Cancelled => &[],
        }
    }

    /// True when the base transition table allows `self -> next`.
    #[must_use]
    pub fn can_transition_to(self, next: Self) -> bool {
        self.allowed_transitions().contains(&next)
    }
}

impl fmt::Display for TaskStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// What kind of output a task produces and which gates apply to it.
///
/// Every kind except [`TaskKind::Audit`] goes through review. Only [`TaskKind::Implementation`] and
/// [`TaskKind::VisualTask`] may ever be merged automatically, and only after verify and reviewer
/// approval under a full-autonomy policy. [`TaskKind::DesignStudy`] is human-only and never
/// automerges; [`TaskKind::Audit`] is read-only and never commits, verifies, reviews or merges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskKind {
    /// Normal code or documentation delivery task.
    Implementation,
    /// Human-only Design Studio study; variants are selected by a human and never automerged.
    DesignStudy,
    /// Read-only audit; produces a report and completes from `Running` directly to `Done`.
    Audit,
    /// Implementation task backed by visual intake/proof evidence; visual proof never bypasses
    /// verify or review.
    VisualTask,
}

impl TaskKind {
    /// Returns the stable `snake_case` wire name of this task kind.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Implementation => "implementation",
            Self::DesignStudy => "design_study",
            Self::Audit => "audit",
            Self::VisualTask => "visual_task",
        }
    }

    /// True when a reviewer/policy-approved run may be merged automatically for this task kind.
    ///
    /// Design studies and audits always return `false`, regardless of the project's merge policy.
    #[must_use]
    pub const fn automerge_permitted(self) -> bool {
        matches!(self, Self::Implementation | Self::VisualTask)
    }

    /// True when the task must pass through `Review` before reaching `Done`.
    #[must_use]
    pub const fn requires_review(self) -> bool {
        !matches!(self, Self::Audit)
    }

    /// True for the read-only audit kind, which never commits, verifies, reviews or merges.
    #[must_use]
    pub const fn is_read_only(self) -> bool {
        matches!(self, Self::Audit)
    }
}

impl fmt::Display for TaskKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Lifecycle status of one run attempt.
///
/// `Succeeded`, `Failed` and `Cancelled` are terminal: a retry is a new run attempt, not a
/// transition out of a finished run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    /// The worker claimed the command and is preparing the worktree/toolchain.
    Starting,
    /// The agent, verify command or renderer is executing.
    Running,
    /// The run is paused waiting for an approval decision.
    WaitingForApproval,
    /// The run finished successfully and its evidence is available.
    Succeeded,
    /// The run failed; the cause is recorded as a typed failure reason.
    Failed,
    /// The run was cancelled by a human, lease loss or shutdown.
    Cancelled,
}

impl RunStatus {
    /// Returns the stable `snake_case` wire name of this run status.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Starting => "starting",
            Self::Running => "running",
            Self::WaitingForApproval => "waiting_for_approval",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    /// True for terminal run statuses (`Succeeded`, `Failed`, `Cancelled`).
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Cancelled)
    }

    /// True for non-terminal statuses that still occupy a run slot.
    #[must_use]
    pub const fn is_active(self) -> bool {
        matches!(
            self,
            Self::Starting | Self::Running | Self::WaitingForApproval
        )
    }

    /// Returns the statuses reachable from `self` in one valid transition.
    #[must_use]
    pub const fn allowed_transitions(self) -> &'static [Self] {
        match self {
            Self::Starting | Self::WaitingForApproval => {
                &[Self::Running, Self::Failed, Self::Cancelled]
            }
            Self::Running => &[
                Self::WaitingForApproval,
                Self::Succeeded,
                Self::Failed,
                Self::Cancelled,
            ],
            Self::Succeeded | Self::Failed | Self::Cancelled => &[],
        }
    }

    /// True when the run state machine allows `self -> next`.
    #[must_use]
    pub fn can_transition_to(self, next: Self) -> bool {
        self.allowed_transitions().contains(&next)
    }
}

impl fmt::Display for RunStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// How much of the review gate a project delegates to the autonomous supervisor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MergePolicy {
    /// Reviewer-approved work waits for a human decision before merge.
    HumanApproval,
    /// Reviewer-approved work may be merged automatically after deterministic verify passes.
    FullAutonomy,
}

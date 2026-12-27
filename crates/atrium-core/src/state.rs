//! Deterministic task and run state machines.
//!
//! The transition tables are pure and explicit. Manual task transitions follow the `AgentAtrium`
//! lifecycle, with two kind-specific safety rules:
//!
//! - An [`TaskKind::Audit`] task completes directly from `Running` to `Done` and never enters
//!   `Review`.
//! - No task kind can jump from `Running` to `Done`; only the dedicated audit completion path can
//!   do that, so implementation, visual and design tasks must pass through `Review`.
//!
//! Design studies can reach `Done` only through a human review decision; [`TaskKind::automerge_permitted`]
//! and [`TaskStateMachine::automerge_allowed`] always reject automatic merges for them.

use thiserror::Error;

use crate::model::{MergePolicy, RunStatus, TaskKind, TaskStatus};

/// Error returned when a task transition is not valid.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TaskTransitionError {
    /// The `(from, to, kind)` transition is not allowed.
    #[error("task transition {from} -> {to} is not allowed for kind {kind}")]
    InvalidTransition {
        /// Status the task is currently in.
        from: TaskStatus,
        /// Status the caller tried to move to.
        to: TaskStatus,
        /// Kind of the task being transitioned.
        kind: TaskKind,
    },
    /// The dedicated audit completion path requires an audit task in `Running`.
    #[error("an audit task can complete only from running, not {from}")]
    AuditCompletionRequiresRunning {
        /// Status the audit task was in instead of `Running`.
        from: TaskStatus,
    },
}

/// Pure task state machine.
#[derive(Debug, Clone, Copy)]
pub struct TaskStateMachine;

impl TaskStateMachine {
    /// True when `from -> to` is a valid transition for a task of `kind`.
    #[must_use]
    pub fn can_transition(from: TaskStatus, to: TaskStatus, kind: TaskKind) -> bool {
        if from == to {
            return false;
        }

        match (kind, from, to) {
            // A read-only audit finishes directly from Running; it never enters Review.
            (TaskKind::Audit, TaskStatus::Running, TaskStatus::Done) => true,
            // Implementation, design and visual tasks cannot skip Review to Done; an audit never
            // enters Review and never transitions out of it either.
            (TaskKind::Audit, TaskStatus::Review, _)
            | (TaskKind::Audit, _, TaskStatus::Review)
            | (_, TaskStatus::Running, TaskStatus::Done) => false,
            _ => from.can_transition_to(to),
        }
    }

    /// Validates and returns the target task status.
    ///
    /// # Errors
    ///
    /// Returns [`TaskTransitionError::InvalidTransition`] when `from -> to` is not allowed for
    /// `kind`.
    pub fn transition(
        from: TaskStatus,
        to: TaskStatus,
        kind: TaskKind,
    ) -> Result<TaskStatus, TaskTransitionError> {
        if Self::can_transition(from, to, kind) {
            Ok(to)
        } else {
            Err(TaskTransitionError::InvalidTransition { from, to, kind })
        }
    }

    /// Quarantine a review when a pending or issued merge cannot safely
    /// proceed. A restored audit may already be in this
    /// invalid state. Recovery can only block it; ordinary audit transitions
    /// still forbid both entering and leaving review.
    ///
    /// # Errors
    ///
    /// Returns [`TaskTransitionError::InvalidTransition`] outside of `Review`.
    pub fn block_unconfirmed_merge(
        from: TaskStatus,
        kind: TaskKind,
    ) -> Result<TaskStatus, TaskTransitionError> {
        if from == TaskStatus::Review {
            Ok(TaskStatus::Blocked)
        } else {
            Err(TaskTransitionError::InvalidTransition {
                from,
                to: TaskStatus::Blocked,
                kind,
            })
        }
    }

    /// Completes a read-only audit task directly from `Running` to `Done`.
    ///
    /// # Errors
    ///
    /// Returns [`TaskTransitionError::InvalidTransition`] for a non-audit task and
    /// [`TaskTransitionError::AuditCompletionRequiresRunning`] when the task is not `Running`.
    pub fn complete_audit(
        from: TaskStatus,
        kind: TaskKind,
    ) -> Result<TaskStatus, TaskTransitionError> {
        if kind != TaskKind::Audit {
            return Err(TaskTransitionError::InvalidTransition {
                from,
                to: TaskStatus::Done,
                kind,
            });
        }

        if from != TaskStatus::Running {
            return Err(TaskTransitionError::AuditCompletionRequiresRunning { from });
        }

        Ok(TaskStatus::Done)
    }

    /// True when a task of `kind` may ever be merged automatically.
    #[must_use]
    pub fn can_automerge(kind: TaskKind) -> bool {
        kind.automerge_permitted()
    }

    /// True when the task of `kind` may be merged automatically under the given policy and gates.
    ///
    /// Automatic merge requires all of: a kind that permits it (never [`TaskKind::DesignStudy`] or
    /// [`TaskKind::Audit`]), [`MergePolicy::FullAutonomy`], a passed deterministic verify, and
    /// reviewer approval. Visual proof, by itself, never satisfies any of these gates.
    #[must_use]
    pub fn automerge_allowed(
        kind: TaskKind,
        policy: MergePolicy,
        verify_passed: bool,
        review_approved: bool,
    ) -> bool {
        kind.automerge_permitted()
            && policy == MergePolicy::FullAutonomy
            && verify_passed
            && review_approved
    }

    /// True when `kind` must pass through `Review` before completion.
    #[must_use]
    pub fn requires_review(kind: TaskKind) -> bool {
        kind.requires_review()
    }
}

/// Error returned when a run transition is not valid.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RunTransitionError {
    /// The `from -> to` run transition is not allowed.
    #[error("run transition {from} -> {to} is not allowed")]
    InvalidTransition {
        /// Status the run is currently in.
        from: RunStatus,
        /// Status the caller tried to move to.
        to: RunStatus,
    },
}

/// Pure run state machine.
#[derive(Debug, Clone, Copy)]
pub struct RunStateMachine;

impl RunStateMachine {
    /// True when `from -> to` is a valid run transition.
    #[must_use]
    pub fn can_transition(from: RunStatus, to: RunStatus) -> bool {
        from.can_transition_to(to)
    }

    /// Validates and returns the target run status.
    ///
    /// # Errors
    ///
    /// Returns [`RunTransitionError::InvalidTransition`] when `from -> to` is not allowed.
    pub fn transition(from: RunStatus, to: RunStatus) -> Result<RunStatus, RunTransitionError> {
        if Self::can_transition(from, to) {
            Ok(to)
        } else {
            Err(RunTransitionError::InvalidTransition { from, to })
        }
    }

    /// True when the run status is terminal.
    #[must_use]
    pub fn is_terminal(status: RunStatus) -> bool {
        status.is_terminal()
    }
}

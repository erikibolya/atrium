//! Parent goal status derivation from child task statuses.

use crate::model::TaskStatus;

/// The single rule that derives a goal's persisted status from its child tasks.
///
/// A child is closed when it is `Done` or `Cancelled`; every other status is open. A goal with at
/// least one open child must never be `Done`, and a goal whose children are all closed becomes
/// `Done`. A task with no children is not a goal and is never rewritten.
#[derive(Debug, Clone, Copy)]
pub struct ParentGoalStatusRule;

impl ParentGoalStatusRule {
    /// True when a child in this status counts as closed for its parent goal.
    #[must_use]
    pub const fn is_closed(status: TaskStatus) -> bool {
        status.is_closed()
    }

    /// True when a child in this status keeps its parent goal open.
    #[must_use]
    pub const fn is_open(status: TaskStatus) -> bool {
        status.is_open()
    }

    /// Derives the status a goal must have for the given child statuses.
    ///
    /// Returns `None` when there are no children because the task is not a goal. Otherwise returns
    /// `Some(TaskStatus::Done)` when every child is closed (Done or Cancelled) and
    /// `Some(TaskStatus::Backlog)` when any child is still open.
    #[must_use]
    pub fn derive(child_statuses: &[TaskStatus]) -> Option<TaskStatus> {
        if child_statuses.is_empty() {
            return None;
        }

        if child_statuses.iter().all(|status| Self::is_closed(*status)) {
            Some(TaskStatus::Done)
        } else {
            Some(TaskStatus::Backlog)
        }
    }

    /// Returns the corrected persisted status for a goal, or `None` when it already agrees with
    /// its children.
    ///
    /// Only two contradictions are corrected:
    ///
    /// - A `Done` goal with an open child is reopened to `Backlog`.
    /// - A non-`Done`, non-`Cancelled` goal whose children are all closed is completed.
    ///
    /// A manually `Cancelled` goal is left alone, and a task without children is never changed.
    #[must_use]
    pub fn next(current_status: TaskStatus, child_statuses: &[TaskStatus]) -> Option<TaskStatus> {
        let derived = Self::derive(child_statuses)?;
        match derived {
            TaskStatus::Done => {
                if matches!(current_status, TaskStatus::Done | TaskStatus::Cancelled) {
                    None
                } else {
                    Some(TaskStatus::Done)
                }
            }
            TaskStatus::Backlog => {
                if current_status == TaskStatus::Done {
                    Some(TaskStatus::Backlog)
                } else {
                    None
                }
            }
            // `derive` only ever returns Done or Backlog; keep the match total without a panic.
            _ => None,
        }
    }
}

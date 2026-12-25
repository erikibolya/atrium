//! Parent goal status derivation from child task statuses.

use crate::model::TaskStatus;

/// Closing the last child requests acceptance. Only separately verified goals can be Done.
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
    /// `Some(TaskStatus::Blocked)` when every child is closed (Done or Cancelled) and
    /// `Some(TaskStatus::Backlog)` when any child is still open.
    #[must_use]
    pub fn derive(child_statuses: &[TaskStatus]) -> Option<TaskStatus> {
        if child_statuses.is_empty() {
            return None;
        }

        if child_statuses.iter().all(|status| Self::is_closed(*status)) {
            Some(TaskStatus::Blocked)
        } else {
            Some(TaskStatus::Backlog)
        }
    }

    /// Preserve accepted and cancelled history when displaying a closed set of children.
    #[must_use]
    pub fn projection(current: TaskStatus, children: &[TaskStatus]) -> TaskStatus {
        match Self::derive(children) {
            Some(TaskStatus::Blocked) if current.is_closed() => current,
            Some(status) => status,
            None => current,
        }
    }

    /// Never finish a goal on child states alone, or overwrite an unrelated block.
    #[must_use]
    pub fn next(current_status: TaskStatus, child_statuses: &[TaskStatus]) -> Option<TaskStatus> {
        let derived = Self::derive(child_statuses)?;
        match derived {
            TaskStatus::Blocked => {
                if current_status.is_closed() || current_status == TaskStatus::Blocked {
                    None
                } else {
                    Some(TaskStatus::Blocked)
                }
            }
            TaskStatus::Backlog => {
                if current_status == TaskStatus::Done {
                    Some(TaskStatus::Backlog)
                } else {
                    None
                }
            }
            // `derive` only returns Blocked or Backlog.
            _ => None,
        }
    }
}

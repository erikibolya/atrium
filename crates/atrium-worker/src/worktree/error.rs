//! Typed worktree errors and shared failure classification mapping.

use std::path::PathBuf;

use atrium_core::{FailureClass, FailureReason, RunFailureClassifier};
use thiserror::Error;

use crate::exec::ExecError;

/// Typed error returned by the worktree service.
///
/// All variants map to [`FailureReason::WorktreeFailed`] and therefore classify as infrastructure
/// through the shared [`RunFailureClassifier`].
#[derive(Debug, Error)]
pub enum WorktreeError {
    /// The worktree configuration is invalid (roots, identity, timeouts, branch, mappings).
    #[error("invalid worktree configuration: {0}")]
    InvalidConfig(String),
    /// An opaque project/task/run identifier is not a safe single path component.
    #[error("invalid {kind} identifier: {reason}")]
    InvalidIdentifier {
        /// Identifier kind (`project`, `task` or `run`).
        kind: &'static str,
        /// Short reason the identifier was rejected.
        reason: &'static str,
    },
    /// A branch name is empty, malformed or not accepted by the branch policy.
    #[error("invalid branch name: {0}")]
    InvalidBranchName(String),
    /// A protected branch (`main`/`master`) was requested as a base/default or merge target.
    #[error("protected branch is not allowed: {0}")]
    ProtectedBranch(String),
    /// The merge target differs from the configured project default branch.
    #[error("target branch {actual} does not match configured default branch {expected}")]
    TargetBranchMismatch {
        /// Configured default branch.
        expected: String,
        /// Requested target branch.
        actual: String,
    },
    /// A force merge/override was requested; the service never forces.
    #[error("force merge is not allowed")]
    ForceNotAllowed,
    /// A path escaped (or traversed/symlinked out of) its configured root.
    #[error("path escapes configured roots: {}", .0.display())]
    PathEscape(PathBuf),
    /// A derived path exists but is not the expected directory/worktree kind.
    #[error("path is already occupied or unsafe: {}", .0.display())]
    PathOccupied(PathBuf),
    /// The project base repository directory does not exist under the configured repo root.
    #[error("base repository is missing for project {project_id}")]
    RepoMissing {
        /// Project whose base repository is missing.
        project_id: String,
    },
    /// The configured base repository path exists but is not a git repository.
    #[error("not a git repository: {}", .0.display())]
    NotGitRepository(PathBuf),
    /// The resolved local default/base branch ref does not exist.
    #[error("base ref is missing: {branch}")]
    BaseRefMissing {
        /// Missing branch name.
        branch: String,
    },
    /// The task branch ref does not exist when a merge was requested.
    #[error("task branch is missing: {branch}")]
    TaskBranchMissing {
        /// Missing task branch name.
        branch: String,
    },
    /// The task branch head differs from the expected commit.
    #[error("branch {branch} head mismatch: expected {expected}, actual {actual}")]
    BranchHeadMismatch {
        /// Branch that was verified.
        branch: String,
        /// Expected commit id.
        expected: String,
        /// Actual commit id.
        actual: String,
    },
    /// The target/default branch head differs from the expected commit.
    #[error("target head mismatch: expected {expected}, actual {actual}")]
    TargetHeadMismatch {
        /// Expected commit id.
        expected: String,
        /// Actual commit id.
        actual: String,
    },
    /// A worktree is checked out on a different branch or detached HEAD.
    #[error("worktree is on branch {actual:?}, expected {expected}")]
    BranchMismatch {
        /// Expected branch.
        expected: String,
        /// Actual branch, or `None` for detached HEAD.
        actual: Option<String>,
    },
    /// An existing worktree has uncommitted/untracked changes or an interrupted git operation.
    #[error("worktree is dirty: {} ({reason})", .path.display())]
    WorktreeDirty {
        /// Dirty worktree path (left untouched).
        path: PathBuf,
        /// Short reason (changes, interrupted operation or locked worktree).
        reason: String,
    },
    /// A sync or merge conflict occurred; the operation was aborted cleanly.
    #[error("worktree {operation} conflict: {summary}")]
    WorktreeConflict {
        /// Operation that conflicted (`sync` or `merge`).
        operation: &'static str,
        /// Bounded diagnostic summary.
        summary: String,
    },
    /// A task-branch worktree exists outside the configured task worktree location.
    #[error("worktree path is outside the configured task root: {}", .0.display())]
    WorktreeOutsideRoot(PathBuf),
    /// The default branch is checked out in a worktree the service cannot safely integrate in.
    #[error("default branch is checked out in an unsupported worktree: {}", .0.display())]
    TargetBranchCheckedOut(PathBuf),
    /// A file lock could not be acquired within the configured timeout.
    #[error("worktree lock is busy: {resource}")]
    WorktreeLocked {
        /// Lock resource name (file name only).
        resource: String,
    },
    /// A required worktree path does not exist (or was already removed).
    #[error("worktree path is missing: {}", .0.display())]
    WorktreeMissing(PathBuf),
    /// The path exists but is not a directory/worktree.
    #[error("path is not a git worktree: {}", .0.display())]
    NotWorktree(PathBuf),
    /// A commit id or expected head is not a full lowercase/uppercase hex object id.
    #[error("invalid commit object id: {0}")]
    InvalidCommit(String),
    /// A commit message was empty, too long or contained forbidden bytes.
    #[error("invalid commit message: {0}")]
    InvalidMessage(&'static str),
    /// A git command exited unsuccessfully or timed out.
    #[error("git {operation} failed (exit {exit_code:?}): {summary}")]
    GitFailed {
        /// Git operation label.
        operation: &'static str,
        /// Process exit code when available.
        exit_code: Option<i32>,
        /// Bounded diagnostic summary (already redacted by the command runner).
        summary: String,
    },
    /// A filesystem operation failed.
    #[error("filesystem operation failed: {operation}: {message}")]
    Io {
        /// Operation label.
        operation: &'static str,
        /// Short error message.
        message: String,
    },
    /// The bounded command runner rejected or failed the git invocation.
    #[error(transparent)]
    Exec(#[from] ExecError),
}

impl WorktreeError {
    /// Maps every worktree failure to the shared infrastructure failure reason.
    #[must_use]
    pub const fn failure_reason(&self) -> FailureReason {
        FailureReason::WorktreeFailed
    }

    /// Classifies the failure through the shared `atrium-core` classifier.
    #[must_use]
    pub fn failure_class(&self) -> FailureClass {
        RunFailureClassifier::classify(self.failure_reason(), None)
    }

    /// Returns true when this error is infrastructure-shaped (never a task attempt).
    #[must_use]
    pub fn is_infrastructure(&self) -> bool {
        self.failure_class().is_infrastructure()
    }
}

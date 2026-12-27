//! Git worktree lifecycle service for task runs (P2-03).
//!
//! P2-03 owns this module: one worktree per run, clean base-branch sync on reuse, branch safety,
//! merge-to-dev (never main, never force) and cleanup, executed through the bounded command runner
//! in [`crate::exec`].
//!
//! # Layout and path policy
//!
//! All paths are derived from validated opaque identifiers (ASCII alphanumerics plus `-`/`_`;
//! traversal, separators, NUL and Windows reserved names are rejected):
//!
//! - Worktree root: `<worktree_root>/{project_id}/task-{task_id}/run-{run_id}` — unique per run.
//!   If that path exceeds 215 UTF-8 bytes on Windows, the leaf for a canonical `UUIDv7` becomes
//!   `run-_<lowercase base36 UUID>`. The full project and task directories stay unchanged.
//!   [`WorktreeService::run_worktree_path`] resolves the local path before checkout.
//! - Base repository cache: `<repo_root>/{project_id}` (or a per-project override supplied through
//!   [`WorktreeConfig::with_project_repo`] that must resolve inside `repo_root`).
//! - Lock files: `<repo_root>/.atrium-locks/...` and `<worktree_root>/.atrium-locks/...`, guarding
//!   the repository, task and branch scopes with exclusive create-new lock files.
//! - Service scratch space: `<worktree_root>/.atrium-hooks` (empty hooks directory passed via
//!   `-c core.hooksPath=...`), `<worktree_root>/.atrium-tmp` (detached sync worktrees) and
//!   `<worktree_root>/.atrium-integration/{project_id}` (dedicated merge-to-default checkout when
//!   the default branch is not already checked out in the base repository).
//!
//! Roots must exist as absolute directories inside the runner's allowed roots. Derived paths are
//! created component by component, reject symlink components, and are canonicalized and verified
//! to remain below their configured root. Cleanup only ever removes registered git worktrees whose
//! canonical path is strictly under `worktree_root` and matches the expected task layout; base
//! repositories, lock/hook directories, symlink escapes and paths outside the root are never
//! removed.
//!
//! # Base branch, task branch and sync policy
//!
//! The local/offline base repository assumption applies in P2: no network fetch or clone is
//! performed. The base repository and the local default branch (`dev` unless configured or
//! requested, validated with git ref rules) must already exist; a missing repository or ref is a
//! typed infrastructure error. `main` and `master` are protected and are rejected as default/base
//! branches and merge targets (case-insensitive, including `refs/heads/` prefixes).
//!
//! Each task has a deterministic branch `atrium/task-{task_id}` reused across attempts/runs. A
//! fresh task branch is created from the resolved base commit at the per-run worktree path. For an
//! existing task branch, the service inspects all associated worktrees:
//!
//! - Any dirty worktree (tracked changes, staged changes, untracked files, or an interrupted
//!   merge/rebase/cherry-pick/revert/bisect marker) aborts with typed [`WorktreeError::WorktreeDirty`]
//!   before any mutation, leaving it untouched for the builder.
//! - Clean stale/old task worktrees under the configured root are removed safely (never forced).
//! - The default branch is synced into the task branch non-destructively: a detached temporary
//!   worktree at the current task head merges the resolved base commit, a conflict aborts the merge
//!   and removes the temporary worktree while the task branch, refs and existing worktree remain
//!   untouched and [`WorktreeError::WorktreeConflict`] is returned. On success the task branch ref
//!   is advanced with a guarded `git update-ref` (old value checked, fast-forward descendant only),
//!   and the new run worktree is created on the reused branch.
//!
//! The default branch is never checked out in a task worktree.
//!
//! # Merge-to-default policy
//!
//! [`WorktreeService::merge_to_default`] requires the target branch to equal the configured default
//! branch, rejects protected branches and any request with `force = true` (typed
//! [`WorktreeError::ProtectedBranch`] / [`WorktreeError::ForceNotAllowed`]), verifies the task
//! branch head matches the expected commit, and merges with `--no-ff --no-edit` in a locked
//! integration checkout (the base repository checkout when it has the default branch checked out
//! cleanly, otherwise a dedicated worktree below the worker root). A conflict runs `git merge
//! --abort`, leaves the default branch and task branch/worktree untouched and returns
//! [`WorktreeError::WorktreeConflict`]. The service never pushes and never force-merges/rebases.
//!
//! # Cleanup policy
//!
//! Cleanup removes only clean registered worktrees and is idempotent. Dirty or conflict worktrees
//! are preserved and reported in [`CleanupOutcome::preserved_dirty`]. Branch deletion is opt-in
//! and uses safe `git branch -d` only (unmerged branches are preserved). Stale cleanup sweeps
//! clean `atrium/task-*` worktrees under the configured root that are older than a caller-provided
//! threshold (the `.git` link file creation time is used when available) and never touches dirty,
//! locked, non-task or outside-root worktrees; task branches are preserved for reuse.
//!
//! # Git isolation and credentials
//!
//! Every git invocation runs through [`crate::exec::CommandRunner`] in direct-exec argv mode (no
//! shell) under [`crate::exec::EnvironmentPolicy`]: host environment is not inherited,
//! `GIT_CONFIG_NOSYSTEM=1`, `GIT_CONFIG_GLOBAL` points at the null device, `HOME`/`TMPDIR`/`XDG_*`
//! are isolated under the runner run root, and git prompts are disabled. The service adds
//! `-c core.hooksPath=<empty>`, `-c core.autocrlf=false`, `-c core.safecrlf=false`,
//! `-c commit.gpgsign=false`, `-c core.fsmonitor=false`, `-c gc.auto=0`, `-c maintenance.auto=false`
//! and `color.ui=false`; commit identity is supplied only through `GIT_AUTHOR_*`/`GIT_COMMITTER_*`
//! environment variables so host user git config is never read or written.
//!
//! # Failure classification
//!
//! Every [`WorktreeError`] maps to [`atrium_core::FailureReason::WorktreeFailed`], which the shared
//! [`atrium_core::RunFailureClassifier`] classifies as infrastructure — worktree failures never
//! consume task attempts or stop the repeated-failure gate.
//!
//! # P2 limitations
//!
//! P2 does not fetch or clone base repositories; operators provision them locally under
//! `repo_root`. File locks coordinate multiple workers sharing a root, but one worker per shared
//! repository cache remains the recommended deployment. Windows supports direct-child execution
//! for local development; Linux CI is authoritative for process-group containment and symlink
//! behavior.

mod config;
mod error;
mod git;
mod lock;
mod path;
mod service;

pub use config::{
    DEFAULT_BRANCH, DEFAULT_GIT_PROGRAM, DEFAULT_GIT_TIMEOUT, DEFAULT_LOCK_STALE_AFTER,
    DEFAULT_LOCK_TIMEOUT, GitIdentity, TASK_BRANCH_PREFIX, WorktreeConfig, is_protected_branch,
    task_branch_name, validate_branch_name,
};
pub use error::WorktreeError;
pub use service::{
    CleanupOutcome, CleanupRequest, CommitSummary, MergeOutcome, MergeToDefaultRequest,
    PrepareRequest, PreparedWorktree, ResolvedBase, StaleCleanupOutcome, StaleCleanupRequest,
    WorktreeLockPaths, WorktreeService, WorktreeStatus,
};

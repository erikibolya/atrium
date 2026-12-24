//! Worktree service orchestration: prepare, inspect/commit, merge-to-default and cleanup.

use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::exec::CommandRunner;
use crate::worktree::config::{
    TASK_BRANCH_PREFIX, WorktreeConfig, is_protected_branch, task_branch_name, task_id_from_branch,
    validate_branch_name, validate_default_branch_for_config, validate_git_program,
    validate_identifier, validate_identity,
};
use crate::worktree::error::WorktreeError;
use crate::worktree::git::{
    GitClient, WorktreeEntry, normalize_commit, summarize_result, validate_commit_oid,
};
use crate::worktree::lock::{LockSet, acquire_lock, fnv1a64};
use crate::worktree::path::{
    canonical_contained_dir, canonical_root, ensure_safe_dir, git_path_arg, worktree_timestamp,
};

const LOCK_DIR: &str = ".atrium-locks";
const HOOKS_DIR: &str = ".atrium-hooks";
const TMP_DIR: &str = ".atrium-tmp";
const INTEGRATION_DIR: &str = ".atrium-integration";
const MAX_MESSAGE_BYTES: usize = 8192;
const RUN_DIR_PREFIX: &str = "run-";
const TASK_DIR_PREFIX: &str = "task-";

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// Resolved base branch and commit in the local base repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedBase {
    /// Resolved base/default branch name.
    pub branch: String,
    /// Deterministic commit id of the base branch tip.
    pub commit: String,
}

/// Request to prepare a per-run worktree for a task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrepareRequest {
    /// Project identifier (validated path component).
    pub project_id: String,
    /// Task identifier (validated path/branch component).
    pub task_id: String,
    /// Run identifier (unique worktree path component).
    pub run_id: String,
    /// Optional project default branch override for base resolution (rejects `main`/`master`).
    pub default_branch: Option<String>,
    /// When true, a dirty worktree left by an earlier attempt is preserved in a quarantine
    /// directory instead of blocking the retry forever.
    pub recover_dirty: bool,
}

impl PrepareRequest {
    /// Creates a prepare request using the configured default branch.
    #[must_use]
    pub fn new(
        project_id: impl Into<String>,
        task_id: impl Into<String>,
        run_id: impl Into<String>,
    ) -> Self {
        Self {
            project_id: project_id.into(),
            task_id: task_id.into(),
            run_id: run_id.into(),
            default_branch: None,
            recover_dirty: false,
        }
    }

    /// Overrides the base branch for this prepare operation.
    #[must_use]
    pub fn with_default_branch(mut self, branch: impl Into<String>) -> Self {
        self.default_branch = Some(branch.into());
        self
    }

    /// Enables automatic quarantine of dirty worktrees left by earlier attempts.
    #[must_use]
    pub fn with_dirty_recovery(mut self, recover_dirty: bool) -> Self {
        self.recover_dirty = recover_dirty;
        self
    }
}

/// Handle returned by [`WorktreeService::prepare`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedWorktree {
    /// Canonical worktree path under the configured worktree root.
    pub path: PathBuf,
    /// Deterministic task branch name (`atrium/task-{task_id}`).
    pub branch: String,
    /// Base/default branch resolved for this prepare.
    pub base_branch: String,
    /// Base commit resolved from the default branch before sync/creation.
    pub base_commit: String,
    /// Task branch head commit after creation/sync.
    pub head_commit: String,
    /// True when an existing task branch was reused.
    pub reused: bool,
    /// True when syncing the default branch advanced the reused task branch head.
    pub synced: bool,
    /// Conflict summary when syncing the default branch conflicted; the merge is materialized
    /// in the run worktree so the coding agent can resolve it before committing.
    pub sync_conflict: Option<String>,
    // Only the creator of a pinned checkout can release that particular Git registration.
    pinned_owner: Option<Box<PinnedOwner>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PinnedOwner {
    marker: PathBuf,
    base: String,
    head: String,
}

/// Inspection snapshot of a worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeStatus {
    /// Canonical worktree path.
    pub path: PathBuf,
    /// Checked-out branch, or `None` when HEAD is detached.
    pub branch: Option<String>,
    /// Current HEAD commit id.
    pub head_commit: String,
    /// True when tracked/untracked changes or an interrupted git operation exist.
    pub dirty: bool,
    /// Short dirty reason when `dirty` is true.
    pub dirty_reason: Option<String>,
}

/// One commit entry returned by [`WorktreeService::commit_list`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitSummary {
    /// Full commit id.
    pub commit: String,
    /// Single-line commit subject.
    pub subject: String,
}

/// Request to merge a task branch into the protected project default branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeToDefaultRequest {
    /// Project identifier.
    pub project_id: String,
    /// Task identifier; the task branch name is derived deterministically from it.
    pub task_id: String,
    /// Expected task branch head commit (verified before merging).
    pub expected_head: String,
    /// Target branch; must equal the configured default branch and never `main`/`master`.
    pub target_branch: String,
    /// Optional expected current target branch head (optimistic check; skipped when the task
    /// head is already reachable from the target head so identical retries stay idempotent).
    pub expected_target_head: Option<String>,
    /// Optional commit message for the `--no-ff` merge commit.
    pub commit_message: Option<String>,
    /// Force override request; must be `false` and is rejected with
    /// [`WorktreeError::ForceNotAllowed`] otherwise.
    pub force: bool,
}

impl MergeToDefaultRequest {
    /// Creates a merge request for a task branch head and target branch.
    #[must_use]
    pub fn new(
        project_id: impl Into<String>,
        task_id: impl Into<String>,
        expected_head: impl Into<String>,
        target_branch: impl Into<String>,
    ) -> Self {
        Self {
            project_id: project_id.into(),
            task_id: task_id.into(),
            expected_head: expected_head.into(),
            target_branch: target_branch.into(),
            expected_target_head: None,
            commit_message: None,
            force: false,
        }
    }

    /// Sets the expected current target branch head.
    #[must_use]
    pub fn with_expected_target_head(mut self, head: impl Into<String>) -> Self {
        self.expected_target_head = Some(head.into());
        self
    }

    /// Overrides the merge commit message.
    #[must_use]
    pub fn with_commit_message(mut self, message: impl Into<String>) -> Self {
        self.commit_message = Some(message.into());
        self
    }
}

/// Result of a successful merge-to-default operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeOutcome {
    /// Task branch merged from.
    pub task_branch: String,
    /// Verified task branch head commit.
    pub task_head: String,
    /// Target/default branch merged into.
    pub target_branch: String,
    /// Target branch head after the operation.
    pub target_head: String,
    /// New merge commit id (or the existing target head when already merged).
    pub merge_commit: String,
    /// True when the task head was already reachable from the target head (idempotent no-op).
    pub already_merged: bool,
}

/// Request to clean up task worktrees (and optionally the task branch).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanupRequest {
    /// Project identifier.
    pub project_id: String,
    /// Task identifier.
    pub task_id: String,
    /// Specific run id to clean, or `None` for all task worktrees under the task directory.
    pub run_id: Option<String>,
    /// Delete the task branch with safe `git branch -d` when no worktree uses it.
    pub delete_branch: bool,
}

impl CleanupRequest {
    /// Creates a cleanup request for all worktrees of a task.
    #[must_use]
    pub fn new(project_id: impl Into<String>, task_id: impl Into<String>) -> Self {
        Self {
            project_id: project_id.into(),
            task_id: task_id.into(),
            run_id: None,
            delete_branch: false,
        }
    }

    /// Creates a cleanup request for one specific run worktree.
    #[must_use]
    pub fn for_run(
        project_id: impl Into<String>,
        task_id: impl Into<String>,
        run_id: impl Into<String>,
    ) -> Self {
        Self {
            project_id: project_id.into(),
            task_id: task_id.into(),
            run_id: Some(run_id.into()),
            delete_branch: false,
        }
    }

    /// Enables or disables safe task branch deletion.
    #[must_use]
    pub const fn with_delete_branch(mut self, delete_branch: bool) -> Self {
        self.delete_branch = delete_branch;
        self
    }
}

/// Result of a cleanup operation (idempotent when worktrees/branches are already absent).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CleanupOutcome {
    /// Clean registered worktrees removed by this call.
    pub removed_worktrees: Vec<PathBuf>,
    /// Dirty/conflict worktrees preserved untouched.
    pub preserved_dirty: Vec<PathBuf>,
    /// Outside-root, symlinked or unmanaged paths preserved untouched.
    pub preserved_outside_root: Vec<PathBuf>,
    /// Locked or otherwise unremovable managed paths preserved untouched.
    pub preserved_other: Vec<PathBuf>,
    /// True when the task branch was deleted with safe `git branch -d`.
    pub removed_branch: bool,
    /// True when the task branch still exists after cleanup.
    pub branch_present: bool,
}

/// Request for bounded stale worktree cleanup under the configured root.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StaleCleanupRequest {
    /// Optional project filter; `None` scans all discovered project repositories.
    pub project_id: Option<String>,
    /// Minimum worktree age; `Duration::ZERO` considers every matching worktree stale.
    pub older_than: Duration,
}

impl StaleCleanupRequest {
    /// Creates a stale cleanup request for all projects with zero age threshold.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Scopes stale cleanup to one project.
    #[must_use]
    pub fn for_project(project_id: impl Into<String>) -> Self {
        Self {
            project_id: Some(project_id.into()),
            older_than: Duration::ZERO,
        }
    }

    /// Sets the minimum worktree age.
    #[must_use]
    pub const fn with_older_than(mut self, older_than: Duration) -> Self {
        self.older_than = older_than;
        self
    }
}

/// Result of stale worktree cleanup.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StaleCleanupOutcome {
    /// Clean stale `atrium/task-*` worktrees removed.
    pub removed_worktrees: Vec<PathBuf>,
    /// Dirty/conflict worktrees preserved untouched.
    pub preserved_dirty: Vec<PathBuf>,
    /// Locked, outside-root, non-task or otherwise unmanaged worktrees preserved.
    pub preserved_other: Vec<PathBuf>,
}

/// Paths of the repository, task and branch lock files for one operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeLockPaths {
    /// Repository/project lock file path under the repo root lock directory.
    pub repo_lock: PathBuf,
    /// Task lock file path under the worktree root lock directory.
    pub task_lock: PathBuf,
    /// Branch lock file path under the worktree root lock directory.
    pub branch_lock: PathBuf,
}

/// Git worktree lifecycle service executing every git command through [`CommandRunner`].
#[derive(Clone)]
pub struct WorktreeService {
    config: WorktreeConfig,
    worktree_root: PathBuf,
    repo_root: PathBuf,
    hooks_dir: PathBuf,
    repo_lock_dir: PathBuf,
    worktree_lock_dir: PathBuf,
    runner: CommandRunner,
}

enum SyncResult {
    Synced(String),
    Conflict(String),
}

struct IntegrationCheckout {
    path: PathBuf,
    created: bool,
}

impl WorktreeService {
    /// Creates a validated worktree service bound to a bounded command runner.
    ///
    /// # Errors
    ///
    /// Returns [`WorktreeError::InvalidConfig`], [`WorktreeError::InvalidBranchName`],
    /// [`WorktreeError::ProtectedBranch`] or [`WorktreeError::PathEscape`] when the configuration
    /// is invalid, the default branch is protected, a root is missing/relative/outside the
    /// runner's allowed roots, or internal directories cannot be prepared safely.
    pub fn new(config: WorktreeConfig, runner: CommandRunner) -> Result<Self, WorktreeError> {
        validate_default_branch_for_config(&config.default_branch)?;
        validate_git_program(&config.git_program)?;
        if config.git_timeout.is_zero() {
            return Err(WorktreeError::InvalidConfig(
                "git timeout must be greater than zero".to_owned(),
            ));
        }
        validate_identity(&config.identity)?;
        for (project_id, path) in &config.project_repos {
            validate_identifier("project", project_id)?;
            if !path.is_absolute() {
                return Err(WorktreeError::InvalidConfig(format!(
                    "project repository path must be absolute for {project_id}"
                )));
            }
        }
        let worktree_root = canonical_root(&config.worktree_root, "worktree root")?;
        let repo_root = canonical_root(&config.repo_root, "repository root")?;
        let allowed = runner.policy().allowed_roots();
        for root in [&worktree_root, &repo_root] {
            if !allowed
                .iter()
                .any(|allowed_root| root.starts_with(allowed_root))
            {
                return Err(WorktreeError::PathEscape(root.clone()));
            }
        }
        for path in config.project_repos.values() {
            if let Ok(canonical) = fs::canonicalize(path)
                && !canonical.starts_with(&repo_root)
            {
                return Err(WorktreeError::PathEscape(canonical));
            }
        }
        let hooks_dir = ensure_safe_dir(&worktree_root, &[HOOKS_DIR])?;
        let repo_lock_dir = ensure_safe_dir(&repo_root, &[LOCK_DIR])?;
        let worktree_lock_dir = ensure_safe_dir(&worktree_root, &[LOCK_DIR])?;
        Ok(Self {
            config,
            worktree_root,
            repo_root,
            hooks_dir,
            repo_lock_dir,
            worktree_lock_dir,
            runner,
        })
    }

    /// Returns the canonical worktree root.
    #[must_use]
    pub fn worktree_root(&self) -> &Path {
        &self.worktree_root
    }

    /// Returns the canonical base repository cache root.
    #[must_use]
    pub fn repo_root(&self) -> &Path {
        &self.repo_root
    }

    /// Returns the validated configuration.
    #[must_use]
    pub fn config(&self) -> &WorktreeConfig {
        &self.config
    }

    fn git(&self) -> GitClient<'_> {
        GitClient {
            runner: &self.runner,
            program: &self.config.git_program,
            timeout: self.config.git_timeout,
            identity: &self.config.identity,
            hooks_dir: &self.hooks_dir,
        }
    }

    /// Returns the deterministic lexical worktree path for a run (does not create it).
    ///
    /// # Errors
    ///
    /// Returns [`WorktreeError::InvalidIdentifier`] for unsafe project/task/run identifiers.
    pub fn run_worktree_path(
        &self,
        project_id: &str,
        task_id: &str,
        run_id: &str,
    ) -> Result<PathBuf, WorktreeError> {
        validate_identifier("project", project_id)?;
        validate_identifier("task", task_id)?;
        validate_identifier("run", run_id)?;
        Ok(self
            .worktree_root
            .join(project_id)
            .join(format!("{TASK_DIR_PREFIX}{task_id}"))
            .join(format!("{RUN_DIR_PREFIX}{run_id}")))
    }

    fn task_dir_path(&self, project_id: &str, task_id: &str) -> PathBuf {
        self.worktree_root
            .join(project_id)
            .join(format!("{TASK_DIR_PREFIX}{task_id}"))
    }

    fn integration_path(&self, project_id: &str) -> PathBuf {
        self.worktree_root.join(INTEGRATION_DIR).join(project_id)
    }

    fn repo_path(&self, project_id: &str) -> Result<PathBuf, WorktreeError> {
        validate_identifier("project", project_id)?;
        let configured = self
            .config
            .project_repos
            .get(project_id)
            .cloned()
            .unwrap_or_else(|| self.repo_root.join(project_id));
        if !configured.is_absolute() {
            return Err(WorktreeError::InvalidConfig(format!(
                "base repository path must be absolute for {project_id}"
            )));
        }
        let canonical = match fs::canonicalize(&configured) {
            Ok(path) => path,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Err(WorktreeError::RepoMissing {
                    project_id: project_id.to_owned(),
                });
            }
            Err(error) => {
                return Err(WorktreeError::Io {
                    operation: "resolve base repository",
                    message: error.to_string(),
                });
            }
        };
        if !canonical.starts_with(&self.repo_root) {
            return Err(WorktreeError::PathEscape(canonical));
        }
        if !canonical.is_dir() {
            return Err(WorktreeError::NotGitRepository(canonical));
        }
        Ok(canonical)
    }

    /// Returns whether the worktree's direct `target/` directory contains git-tracked files.
    ///
    /// Returns `Some(true)` when tracked files exist under `target/` (callers must preserve it),
    /// `Some(false)` when git confirms none are tracked, or `None` when the path is not a git
    /// worktree/git is unavailable (callers decide the safety policy). Used by build-artifact
    /// cleanup to avoid ever deleting tracked source files inside a directory named `target`.
    #[must_use]
    pub fn target_has_tracked_files(&self, worktree: &Path) -> Option<bool> {
        let git_marker = worktree.join(".git");
        let marker = fs::symlink_metadata(&git_marker).ok()?;
        if marker.file_type().is_symlink() {
            return None;
        }
        let git = self.git();
        let result = git
            .run(worktree, &["ls-files", "-z", "--", "target"], false)
            .ok()?;
        if !result.success() {
            return None;
        }
        Some(!result.stdout.text.is_empty())
    }

    /// Returns the canonical existing base repository path for a project after verifying git.
    ///
    /// # Errors
    ///
    /// Returns [`WorktreeError::RepoMissing`], [`WorktreeError::NotGitRepository`],
    /// [`WorktreeError::PathEscape`] or command runner errors when the base repository is missing,
    /// outside the configured repo root or not a git repository.
    pub fn base_repo_path(&self, project_id: &str) -> Result<PathBuf, WorktreeError> {
        let repo = self.repo_path(project_id)?;
        let git = self.git();
        git.verify_repository(&repo)?;
        Ok(repo)
    }

    /// Resolves the project default/base branch and its deterministic commit id without fetching.
    ///
    /// The branch is taken from `requested_branch` or the configured default (`dev`), validated
    /// with git ref rules, and rejected when `main`/`master` (protected). The local branch ref must
    /// exist in the configured local base repository; missing repositories or refs return typed
    /// infrastructure errors.
    ///
    /// # Errors
    ///
    /// Returns [`WorktreeError`] for invalid identifiers/branches, protected branches, missing or
    /// invalid repositories, missing base refs and git/runner failures.
    pub fn resolve_base(
        &self,
        project_id: &str,
        requested_branch: Option<&str>,
    ) -> Result<ResolvedBase, WorktreeError> {
        validate_identifier("project", project_id)?;
        let branch = self.resolve_base_branch_name(requested_branch)?;
        let repo = self.repo_path(project_id)?;
        let git = self.git();
        git.verify_repository(&repo)?;
        let commit =
            git.branch_head(&repo, &branch)?
                .ok_or_else(|| WorktreeError::BaseRefMissing {
                    branch: branch.clone(),
                })?;
        Ok(ResolvedBase { branch, commit })
    }

    fn resolve_base_branch_name(
        &self,
        requested_branch: Option<&str>,
    ) -> Result<String, WorktreeError> {
        let branch = requested_branch
            .unwrap_or(self.config.default_branch.as_str())
            .to_owned();
        validate_branch_name(&branch)?;
        if is_protected_branch(&branch) {
            return Err(WorktreeError::ProtectedBranch(branch));
        }
        Ok(branch)
    }

    /// Returns the deterministic repo/task/branch lock file paths (creating lock directories
    /// safely if needed).
    ///
    /// # Errors
    ///
    /// Returns [`WorktreeError::InvalidIdentifier`], [`WorktreeError::InvalidBranchName`] or path
    /// errors for invalid inputs or unsafe lock directories.
    pub fn lock_paths(
        &self,
        project_id: &str,
        task_id: &str,
        branch: &str,
    ) -> Result<WorktreeLockPaths, WorktreeError> {
        validate_identifier("project", project_id)?;
        validate_identifier("task", task_id)?;
        validate_branch_name(branch)?;
        Ok(WorktreeLockPaths {
            repo_lock: self.repo_lock_dir.join(format!("repo-{project_id}.lock")),
            task_lock: self
                .worktree_lock_dir
                .join(format!("task-{project_id}-task-{task_id}.lock")),
            branch_lock: self
                .worktree_lock_dir
                .join(format!("branch-{:016x}.lock", fnv1a64(branch.as_bytes()))),
        })
    }

    fn repo_lock_file(&self, project_id: &str) -> Result<PathBuf, WorktreeError> {
        validate_identifier("project", project_id)?;
        Ok(self.repo_lock_dir.join(format!("repo-{project_id}.lock")))
    }

    fn acquire_lock_files(&self, files: &[PathBuf]) -> Result<LockSet, WorktreeError> {
        let mut guards = Vec::with_capacity(files.len());
        for file in files {
            guards.push(acquire_lock(
                file,
                self.config.lock_timeout,
                self.config.lock_stale_after,
            )?);
        }
        Ok(LockSet::new(guards))
    }

    fn acquire_locks(
        &self,
        project_id: &str,
        task_id: &str,
        branch: &str,
    ) -> Result<LockSet, WorktreeError> {
        let paths = self.lock_paths(project_id, task_id, branch)?;
        self.acquire_lock_files(&[paths.repo_lock, paths.task_lock, paths.branch_lock])
    }

    fn acquire_merge_locks(
        &self,
        project_id: &str,
        task_id: &str,
        task_branch: &str,
        target_branch: &str,
    ) -> Result<LockSet, WorktreeError> {
        let paths = self.lock_paths(project_id, task_id, task_branch)?;
        let mut files = vec![paths.repo_lock, paths.task_lock, paths.branch_lock.clone()];
        let target_lock = self.worktree_lock_dir.join(format!(
            "branch-{:016x}.lock",
            fnv1a64(target_branch.as_bytes())
        ));
        if target_lock != paths.branch_lock {
            files.push(target_lock);
        }
        self.acquire_lock_files(&files)
    }

    /// Prepares the per-run worktree, creating a fresh task branch or reusing/syncing a clean one.
    ///
    /// # Errors
    ///
    /// Returns [`WorktreeError::WorktreeDirty`] when an existing task worktree has changes or an
    /// interrupted git operation (left untouched), [`WorktreeError::WorktreeConflict`] when sync
    /// conflicts (task branch/worktree left untouched), and typed infrastructure errors for
    /// invalid inputs, locking timeouts, missing repositories/refs and git failures.
    #[allow(clippy::too_many_lines)]
    pub fn prepare(&self, request: &PrepareRequest) -> Result<PreparedWorktree, WorktreeError> {
        validate_identifier("project", &request.project_id)?;
        validate_identifier("task", &request.task_id)?;
        validate_identifier("run", &request.run_id)?;
        let task_branch = task_branch_name(&request.task_id)?;
        let base_branch = self.resolve_base_branch_name(request.default_branch.as_deref())?;
        let _locks = self.acquire_locks(&request.project_id, &request.task_id, &task_branch)?;
        let repo = self.repo_path(&request.project_id)?;
        let git = self.git();
        git.verify_repository(&repo)?;
        let base_commit =
            git.branch_head(&repo, &base_branch)?
                .ok_or_else(|| WorktreeError::BaseRefMissing {
                    branch: base_branch.clone(),
                })?;
        git.prune_worktrees(&repo)?;
        let entries = git.worktree_list(&repo)?;
        let task_dir = self.task_dir_path(&request.project_id, &request.task_id);
        let clean_worktrees = self.associated_clean_worktrees(
            &git,
            &repo,
            &entries,
            &task_branch,
            &task_dir,
            request.recover_dirty,
        )?;
        let run_path =
            self.run_worktree_path(&request.project_id, &request.task_id, &request.run_id)?;
        if let Ok(metadata) = fs::symlink_metadata(&run_path) {
            if metadata.file_type().is_symlink() {
                return Err(WorktreeError::PathEscape(run_path));
            }
            let canonical_run = fs::canonicalize(&run_path).map_err(|error| WorktreeError::Io {
                operation: "canonicalize run path",
                message: error.to_string(),
            })?;
            if !clean_worktrees.contains(&canonical_run) {
                return Err(WorktreeError::PathOccupied(run_path));
            }
        }
        let branch_head = git.branch_head(&repo, &task_branch)?;
        let Some(old_head) = branch_head else {
            for worktree in &clean_worktrees {
                self.remove_registered_worktree(&git, &repo, worktree)?;
            }
            let canonical_task_dir = ensure_safe_dir(
                &self.worktree_root,
                &[
                    &request.project_id,
                    &format!("{TASK_DIR_PREFIX}{}", request.task_id),
                ],
            )?;
            let run_path = canonical_task_dir.join(format!("{RUN_DIR_PREFIX}{}", request.run_id));
            Self::create_worktree(
                &git,
                &repo,
                &run_path,
                Some((&task_branch, &base_commit)),
                None,
            )?;
            let canonical_run = canonical_contained_dir(&run_path, &self.worktree_root)?;
            let head_commit = git.head_commit(&canonical_run)?;
            Self::verify_worktree(&git, &canonical_run, &task_branch, &head_commit)?;
            return Ok(PreparedWorktree {
                path: canonical_run,
                branch: task_branch,
                base_branch,
                base_commit,
                head_commit,
                reused: false,
                synced: false,
                sync_conflict: None,
                pinned_owner: None,
            });
        };

        let mut sync_conflict = None;
        let (new_head, synced) = if git.is_ancestor(&repo, &base_commit, &old_head)? {
            (old_head.clone(), false)
        } else {
            match self.sync_branch(
                &git,
                &repo,
                &request.project_id,
                &request.task_id,
                &request.run_id,
                &task_branch,
                &old_head,
                &base_branch,
                &base_commit,
            )? {
                SyncResult::Synced(head) => {
                    let synced = head != old_head;
                    (head, synced)
                }
                SyncResult::Conflict(summary) => {
                    sync_conflict = Some(summary);
                    (old_head.clone(), false)
                }
            }
        };
        for worktree in &clean_worktrees {
            self.remove_registered_worktree(&git, &repo, worktree)?;
        }
        if new_head != old_head {
            if !git.is_ancestor(&repo, &old_head, &new_head)? {
                return Err(WorktreeError::GitFailed {
                    operation: "verify sync",
                    exit_code: None,
                    summary: "task branch did not advance as a descendant commit".to_owned(),
                });
            }
            git.update_branch_ref(&repo, &task_branch, &new_head, &old_head)?;
        }
        let canonical_task_dir = ensure_safe_dir(
            &self.worktree_root,
            &[
                &request.project_id,
                &format!("{TASK_DIR_PREFIX}{}", request.task_id),
            ],
        )?;
        let run_path = canonical_task_dir.join(format!("{RUN_DIR_PREFIX}{}", request.run_id));
        Self::create_worktree(&git, &repo, &run_path, None, Some(&task_branch))?;
        let canonical_run = canonical_contained_dir(&run_path, &self.worktree_root)?;
        if let Some(summary) = sync_conflict.clone() {
            // A clean task branch conflicted when syncing the default branch. Materialize the
            // conflict inside the new run worktree so the coding agent can resolve it; the
            // task branch and default branch stay untouched until the agent commits.
            let message = format!("Sync {base_branch} into {task_branch}");
            let merge_result = git.merge(&canonical_run, &message, &base_commit, false)?;
            if merge_result.success() {
                let merged_head = git.head_commit(&canonical_run)?;
                let merged_synced = merged_head != old_head;
                Self::verify_worktree(&git, &canonical_run, &task_branch, &merged_head)?;
                return Ok(PreparedWorktree {
                    path: canonical_run,
                    branch: task_branch,
                    base_branch,
                    base_commit,
                    head_commit: merged_head,
                    reused: true,
                    synced: merged_synced,
                    sync_conflict: None,
                    pinned_owner: None,
                });
            }
            let git_dir = git.absolute_git_dir(&canonical_run)?;
            if !git_dir.join("MERGE_HEAD").exists() {
                let _ = self.remove_registered_worktree(&git, &repo, &canonical_run);
                return Err(git.failure("merge", &merge_result));
            }
            let head_commit = git.head_commit(&canonical_run)?;
            if head_commit != old_head {
                return Err(WorktreeError::BranchHeadMismatch {
                    branch: task_branch,
                    expected: old_head,
                    actual: head_commit,
                });
            }
            let branch = git.current_branch(&canonical_run)?;
            if branch.as_deref() != Some(task_branch.as_str()) {
                return Err(WorktreeError::BranchMismatch {
                    expected: task_branch,
                    actual: branch,
                });
            }
            return Ok(PreparedWorktree {
                path: canonical_run,
                branch: task_branch,
                base_branch,
                base_commit,
                head_commit,
                reused: true,
                synced: false,
                sync_conflict: Some(summary),
                pinned_owner: None,
            });
        }
        let head_commit = git.head_commit(&canonical_run)?;
        if head_commit != new_head {
            return Err(WorktreeError::BranchHeadMismatch {
                branch: task_branch,
                expected: new_head,
                actual: head_commit,
            });
        }
        Self::verify_worktree(&git, &canonical_run, &task_branch, &new_head)?;
        Ok(PreparedWorktree {
            path: canonical_run,
            branch: task_branch,
            base_branch,
            base_commit,
            head_commit: new_head,
            reused: true,
            synced,
            sync_conflict: None,
            pinned_owner: None,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn associated_clean_worktrees(
        &self,
        git: &GitClient<'_>,
        repo: &Path,
        entries: &[WorktreeEntry],
        task_branch: &str,
        task_dir: &Path,
        recover_dirty: bool,
    ) -> Result<Vec<PathBuf>, WorktreeError> {
        let mut clean = Vec::new();
        for entry in entries {
            let symlink = fs::symlink_metadata(&entry.path)
                .is_ok_and(|metadata| metadata.file_type().is_symlink());
            if fs::symlink_metadata(&entry.path).is_err() {
                continue;
            }
            let branch_match = entry.branch.as_deref() == Some(task_branch);
            if symlink {
                if branch_match || entry.path.starts_with(task_dir) {
                    return Err(WorktreeError::PathEscape(entry.path.clone()));
                }
                continue;
            }
            let canonical = fs::canonicalize(&entry.path).map_err(|error| WorktreeError::Io {
                operation: "canonicalize worktree",
                message: error.to_string(),
            })?;
            let under_task = canonical.starts_with(task_dir);
            if !branch_match && !under_task {
                continue;
            }
            if !canonical.starts_with(&self.worktree_root) {
                return Err(WorktreeError::PathEscape(entry.path.clone()));
            }
            if !under_task {
                if branch_match {
                    let info = git.dirty_info_external(repo, &canonical)?;
                    if info.dirty {
                        return Err(WorktreeError::WorktreeDirty {
                            path: canonical,
                            reason: info.reason.unwrap_or_else(|| "dirty worktree".to_owned()),
                        });
                    }
                    return Err(WorktreeError::WorktreeOutsideRoot(canonical));
                }
                continue;
            }
            let info = git.dirty_info_cwd(&canonical)?;
            if info.dirty {
                if recover_dirty {
                    Self::quarantine_dirty_worktree(git, repo, &canonical, task_dir)?;
                    continue;
                }
                return Err(WorktreeError::WorktreeDirty {
                    path: canonical,
                    reason: info.reason.unwrap_or_else(|| "dirty worktree".to_owned()),
                });
            }
            if entry.locked {
                return Err(WorktreeError::WorktreeDirty {
                    path: canonical,
                    reason: "git worktree is locked".to_owned(),
                });
            }
            clean.push(canonical);
        }
        Ok(clean)
    }

    fn quarantine_dirty_worktree(
        git: &GitClient<'_>,
        repo: &Path,
        canonical: &Path,
        task_dir: &Path,
    ) -> Result<PathBuf, WorktreeError> {
        let name = canonical
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("worktree");
        let mut target = task_dir.join(format!("preserved-{name}"));
        let mut suffix = 1_u32;
        while fs::symlink_metadata(&target).is_ok() {
            target = task_dir.join(format!("preserved-{name}-{suffix}"));
            suffix = suffix.saturating_add(1);
        }
        fs::rename(canonical, &target).map_err(|error| WorktreeError::Io {
            operation: "preserve dirty worktree",
            message: error.to_string(),
        })?;
        // The moved directory is no longer at the registered path; prune clears the stale
        // worktree entry without touching the preserved files.
        git.prune_worktrees(repo)?;
        Ok(target)
    }

    fn create_worktree(
        git: &GitClient<'_>,
        repo: &Path,
        run_path: &Path,
        create_branch: Option<(&str, &str)>,
        existing_branch: Option<&str>,
    ) -> Result<(), WorktreeError> {
        if fs::symlink_metadata(run_path).is_ok() {
            return Err(WorktreeError::PathOccupied(run_path.to_path_buf()));
        }
        let run_arg = git_path_arg(run_path);
        let result = if let Some((branch, start_commit)) = create_branch {
            git.run(
                repo,
                &["worktree", "add", "-b", branch, &run_arg, start_commit],
                false,
            )?
        } else if let Some(branch) = existing_branch {
            git.run(repo, &["worktree", "add", &run_arg, branch], false)?
        } else {
            return Err(WorktreeError::InvalidConfig(
                "worktree creation requires a branch".to_owned(),
            ));
        };
        if !result.success() {
            return Err(git.failure("worktree add", &result));
        }
        Ok(())
    }

    /// Checks out an existing pinned implementation without syncing, pruning or reusing
    /// any checkout. A clean registration alone is never evidence that its owner stopped.
    ///
    /// # Errors
    ///
    /// Rejects occupied paths, changed pins, invalid ancestry, dirty checkouts and Git errors.
    pub fn prepare_existing(
        &self,
        request: &PrepareRequest,
        expected: &str,
    ) -> Result<PreparedWorktree, WorktreeError> {
        validate_identifier("project", &request.project_id)?;
        validate_identifier("task", &request.task_id)?;
        validate_identifier("run", &request.run_id)?;
        let branch = task_branch_name(&request.task_id)?;
        let base_branch = self.resolve_base_branch_name(request.default_branch.as_deref())?;
        if base_branch == branch || base_branch != self.config.default_branch {
            return Err(WorktreeError::TargetBranchMismatch {
                expected: self.config.default_branch.clone(),
                actual: base_branch,
            });
        }
        let _locks = self.acquire_locks(&request.project_id, &request.task_id, &branch)?;
        let repo = self.repo_path(&request.project_id)?;
        let git = self.git();
        git.verify_repository(&repo)?;
        let base_commit =
            git.branch_head(&repo, &base_branch)?
                .ok_or_else(|| WorktreeError::BaseRefMissing {
                    branch: base_branch.clone(),
                })?;
        let head_commit =
            git.branch_head(&repo, &branch)?
                .ok_or_else(|| WorktreeError::TaskBranchMissing {
                    branch: branch.clone(),
                })?;
        if head_commit != expected {
            return Err(WorktreeError::BranchHeadMismatch {
                branch,
                expected: expected.to_owned(),
                actual: head_commit,
            });
        }
        if base_commit == head_commit || !git.is_ancestor(&repo, &base_commit, &head_commit)? {
            return Err(WorktreeError::InvalidCommit(head_commit));
        }
        let task_dir = self.task_dir_path(&request.project_id, &request.task_id);
        self.check_pinned_entries(&repo, &task_dir, &branch, None)?;
        let dir = ensure_safe_dir(
            &self.worktree_root,
            &[
                &request.project_id,
                &format!("{TASK_DIR_PREFIX}{}", request.task_id),
            ],
        )?;
        let run_path = dir.join(format!("{RUN_DIR_PREFIX}{}", request.run_id));
        Self::create_worktree(&git, &repo, &run_path, None, Some(&branch))?;
        let path = canonical_contained_dir(&run_path, &self.worktree_root)?;
        Self::verify_worktree(&git, &path, &branch, expected)?;
        if git.dirty_info_cwd(&path)?.dirty {
            return Err(WorktreeError::WorktreeDirty {
                path,
                reason: "Dirty verification checkout".to_owned(),
            });
        }
        // A remove/add at the same path can reuse both the branch and Git's admin directory
        // name. Keep a per-registration marker there, outside the source tree. Git removes
        // it with this worktree; a recreated checkout cannot inherit it.
        let admin = self.pinned_admin_dir(&git, &repo, &path)?;
        let mut nonce = [0; 16];
        getrandom::fill(&mut nonce).map_err(|error| WorktreeError::Io {
            operation: "identify pinned checkout",
            message: error.to_string(),
        })?;
        let marker = admin.join(format!("atrium-pin-{:032x}", u128::from_ne_bytes(nonce)));
        fs::File::create_new(&marker).map_err(|error| WorktreeError::Io {
            operation: "record pinned checkout ownership",
            message: error.to_string(),
        })?;
        Ok(PreparedWorktree {
            pinned_owner: Some(Box::new(PinnedOwner {
                marker,
                base: base_commit.clone(),
                head: head_commit.clone(),
            })),
            path,
            branch,
            base_branch,
            base_commit,
            head_commit,
            reused: true,
            synced: false,
            sync_conflict: None,
        })
    }

    // Admission requires no associated worktree. Release requires exactly the registration
    // this worker created. Git's porcelain paths omit the Windows verbatim prefix.
    fn check_pinned_entries(
        &self,
        repo: &Path,
        task_dir: &Path,
        branch: &str,
        mut owned: Option<&PreparedWorktree>,
    ) -> Result<(), WorktreeError> {
        let git = self.git();
        let task_dir = PathBuf::from(git_path_arg(task_dir));
        for entry in git.worktree_list(repo)? {
            let matches_branch = entry.branch.as_deref() == Some(branch);
            if matches_branch || entry.path.starts_with(&task_dir) {
                if !owned.take().is_some_and(|tree| {
                    matches_branch
                        && entry.path == Path::new(&git_path_arg(&tree.path))
                        && entry.head.as_ref() == Some(&tree.head_commit)
                        && !entry.locked
                        && !entry.prunable
                        && !entry.detached
                        && !entry.bare
                }) {
                    return Err(WorktreeError::PathOccupied(entry.path));
                }
            } else if !entry.bare
                && entry.branch.as_deref() == Some(&self.config.default_branch)
                && git.dirty_info_external(repo, &entry.path)?.dirty
            {
                return Err(WorktreeError::WorktreeDirty {
                    path: entry.path,
                    reason: "Dirty default branch checkout".to_owned(),
                });
            }
        }
        if let Some(missing) = owned {
            return Err(WorktreeError::WorktreeMissing(missing.path.clone()));
        }
        Ok(())
    }

    fn pinned_admin_dir(
        &self,
        git: &GitClient<'_>,
        repo: &Path,
        path: &Path,
    ) -> Result<PathBuf, WorktreeError> {
        let gitfile = path.join(".git");
        if !fs::symlink_metadata(&gitfile).is_ok_and(|meta| meta.is_file()) {
            return Err(WorktreeError::PathEscape(gitfile));
        }
        let common = git.run_checked(
            repo,
            &["rev-parse", "--git-common-dir"],
            false,
            "resolve worktree registry",
        )?;
        let common = canonical_contained_dir(&repo.join(common.trim()), &self.repo_root)?;
        let worktrees = common.join("worktrees");
        if canonical_contained_dir(&worktrees, &self.repo_root)? != worktrees {
            return Err(WorktreeError::PathEscape(worktrees));
        }
        let admin = git.absolute_git_dir(path)?;
        let canonical = canonical_contained_dir(&admin, &worktrees)?;
        if canonical.parent() != Some(&worktrees) || Path::new(&git_path_arg(&canonical)) != admin {
            return Err(WorktreeError::PathEscape(admin));
        }
        for name in ["gitdir", "commondir", "HEAD", "index"] {
            let file = canonical.join(name);
            if !fs::symlink_metadata(&file).is_ok_and(|meta| meta.is_file()) {
                return Err(WorktreeError::PathEscape(file));
            }
        }
        Ok(canonical)
    }

    /// Releases the original pinned checkout after the verifier has stopped on lease loss.
    /// The caller must have awaited the command runner. Never call this from `Drop`: abandoning
    /// an executor future can leave a blocking command still draining. No other run may take
    /// over the checkout; a replacement will prepare a fresh one under its own run ID.
    ///
    /// # Errors
    ///
    /// Preserves the checkout on ownership, path, branch, commit, lock or cleanliness failures.
    pub fn release_lost_verification(
        &self,
        request: &PrepareRequest,
        prepared: &PreparedWorktree,
    ) -> Result<(), WorktreeError> {
        let path =
            self.run_worktree_path(&request.project_id, &request.task_id, &request.run_id)?;
        let branch = task_branch_name(&request.task_id)?;
        let base = self.resolve_base_branch_name(request.default_branch.as_deref())?;
        let occupied = || WorktreeError::PathOccupied(path.clone());
        let owner = prepared.pinned_owner.as_ref().ok_or_else(occupied)?;
        if path != prepared.path
            || prepared.branch != branch
            || prepared.base_branch != base
            || base != self.config.default_branch
            || prepared.base_commit != owner.base
            || prepared.head_commit != owner.head
        {
            return Err(occupied());
        }
        let _locks = self.acquire_locks(&request.project_id, &request.task_id, &branch)?;
        let task = self.task_dir_path(&request.project_id, &request.task_id);
        for dir in [&self.worktree_root.join(&request.project_id), &task, &path] {
            if self.canonical_worktree(dir)? != *dir {
                return Err(WorktreeError::PathEscape(dir.clone()));
            }
        }
        let repo = self.repo_path(&request.project_id)?;
        let git = self.git();
        let admin = self.pinned_admin_dir(&git, &repo, &path)?;
        if owner.marker.parent() != Some(&admin)
            || !fs::symlink_metadata(&owner.marker).is_ok_and(|meta| meta.is_file())
        {
            return Err(occupied());
        }
        for name in ["index.lock", "HEAD.lock", "locked"] {
            if !fs::symlink_metadata(admin.join(name))
                .is_err_and(|e| e.kind() == ErrorKind::NotFound)
            {
                return Err(WorktreeError::WorktreeLocked {
                    resource: name.to_owned(),
                });
            }
        }
        self.check_pinned_entries(&repo, &task, &branch, Some(prepared))?;
        if git.branch_head(&repo, &branch)?.as_ref() != Some(&prepared.head_commit)
            || git.branch_head(&repo, &base)?.as_ref() != Some(&prepared.base_commit)
        {
            return Err(occupied());
        }
        Self::verify_worktree(&git, &path, &branch, &prepared.head_commit)?;
        let info = git.dirty_info_cwd(&path)?;
        if info.dirty {
            return Err(WorktreeError::WorktreeDirty {
                path,
                reason: info
                    .reason
                    .unwrap_or_else(|| "dirty verification checkout".to_owned()),
            });
        }
        // No force, branch deletion, prune of unrelated registrations or dirty quarantine.
        git.run_checked(
            &repo,
            &["worktree", "remove", &git_path_arg(&path)],
            false,
            "release pinned checkout",
        )?;
        Ok(())
    }

    fn verify_worktree(
        git: &GitClient<'_>,
        worktree_path: &Path,
        expected_branch: &str,
        expected_head: &str,
    ) -> Result<(), WorktreeError> {
        let branch = git.current_branch(worktree_path)?;
        if branch.as_deref() != Some(expected_branch) {
            return Err(WorktreeError::BranchMismatch {
                expected: expected_branch.to_owned(),
                actual: branch,
            });
        }
        let head = git.head_commit(worktree_path)?;
        if head != expected_head {
            return Err(WorktreeError::BranchHeadMismatch {
                branch: expected_branch.to_owned(),
                expected: expected_head.to_owned(),
                actual: head,
            });
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn sync_branch(
        &self,
        git: &GitClient<'_>,
        repo: &Path,
        project_id: &str,
        task_id: &str,
        run_id: &str,
        task_branch: &str,
        old_head: &str,
        base_branch: &str,
        base_commit: &str,
    ) -> Result<SyncResult, WorktreeError> {
        let temp_root = ensure_safe_dir(&self.worktree_root, &[TMP_DIR])?;
        let temp_path =
            unique_temp_path(&temp_root, &format!("sync-{project_id}-{task_id}-{run_id}"))?;
        let add = git.run(
            repo,
            &[
                "worktree",
                "add",
                "--detach",
                &git_path_arg(&temp_path),
                old_head,
            ],
            false,
        )?;
        if !add.success() {
            return Err(git.failure("worktree add sync", &add));
        }
        let message = format!("Sync {base_branch} into {task_branch}");
        let merge_result = git.merge(&temp_path, &message, base_commit, false)?;
        if merge_result.success() {
            let new_head = git.head_commit(&temp_path)?;
            self.remove_registered_worktree(git, repo, &temp_path)?;
            return Ok(SyncResult::Synced(new_head));
        }
        let git_dir = git.absolute_git_dir(&temp_path)?;
        if git_dir.join("MERGE_HEAD").exists() {
            let abort = git.run(&temp_path, &["merge", "--abort"], false)?;
            if !abort.success() {
                return Err(git.failure("merge abort", &abort));
            }
            let after = git.dirty_info_cwd(&temp_path)?;
            if after.dirty {
                return Err(WorktreeError::GitFailed {
                    operation: "sync abort cleanup",
                    exit_code: None,
                    summary: after.reason.unwrap_or_else(|| {
                        "temporary sync worktree remained dirty after abort".to_owned()
                    }),
                });
            }
            self.remove_registered_worktree(git, repo, &temp_path)?;
            return Ok(SyncResult::Conflict(summarize_result(&merge_result)));
        }
        let info = git.dirty_info_cwd(&temp_path)?;
        if !info.dirty {
            self.remove_registered_worktree(git, repo, &temp_path)?;
        }
        Err(git.failure("merge", &merge_result))
    }

    fn remove_registered_worktree(
        &self,
        git: &GitClient<'_>,
        repo: &Path,
        path: &Path,
    ) -> Result<(), WorktreeError> {
        let canonical = canonical_contained_dir(path, &self.worktree_root)?;
        let result = git.run(
            repo,
            &["worktree", "remove", &git_path_arg(&canonical)],
            false,
        )?;
        if !result.success() {
            return Err(git.failure("worktree remove", &result));
        }
        if fs::symlink_metadata(&canonical).is_ok() {
            return Err(WorktreeError::GitFailed {
                operation: "worktree remove",
                exit_code: Some(0),
                summary: "worktree directory remains after removal".to_owned(),
            });
        }
        git.prune_worktrees(repo)?;
        Ok(())
    }

    fn remove_worktree_best_effort(git: &GitClient<'_>, repo: &Path, path: &Path) {
        if git
            .run(repo, &["worktree", "remove", &git_path_arg(path)], false)
            .is_ok_and(|result| result.success())
        {
            let _ = git.prune_worktrees(repo);
        }
    }

    fn canonical_worktree(&self, worktree_path: &Path) -> Result<PathBuf, WorktreeError> {
        canonical_contained_dir(worktree_path, &self.worktree_root)
    }

    /// Checks whether a worktree is dirty (tracked/staged changes, untracked files or an
    /// interrupted merge/rebase/cherry-pick/revert/bisect).
    ///
    /// # Errors
    ///
    /// Returns [`WorktreeError::PathEscape`], [`WorktreeError::WorktreeMissing`],
    /// [`WorktreeError::NotWorktree`] or git/runner errors for invalid paths or git failures.
    pub fn is_dirty(&self, worktree_path: &Path) -> Result<bool, WorktreeError> {
        let canonical = self.canonical_worktree(worktree_path)?;
        let git = self.git();
        Ok(git.dirty_info_cwd(&canonical)?.dirty)
    }

    /// Inspects branch, head commit and dirty state of a worktree.
    ///
    /// # Errors
    ///
    /// Returns containment/missing errors or git/runner errors.
    pub fn inspect(&self, worktree_path: &Path) -> Result<WorktreeStatus, WorktreeError> {
        let canonical = self.canonical_worktree(worktree_path)?;
        let git = self.git();
        let branch = git.current_branch(&canonical)?;
        let head_commit = git.head_commit(&canonical)?;
        let info = git.dirty_info_cwd(&canonical)?;
        Ok(WorktreeStatus {
            path: canonical,
            branch,
            head_commit,
            dirty: info.dirty,
            dirty_reason: info.reason,
        })
    }

    /// Returns the HEAD commit id of a worktree.
    ///
    /// # Errors
    ///
    /// Returns containment/missing errors or git/runner errors.
    pub fn head_commit(&self, worktree_path: &Path) -> Result<String, WorktreeError> {
        let canonical = self.canonical_worktree(worktree_path)?;
        self.git().head_commit(&canonical)
    }

    /// Returns the checked-out branch of a worktree, or `None` when detached.
    ///
    /// # Errors
    ///
    /// Returns containment/missing errors or git/runner errors.
    pub fn current_branch(&self, worktree_path: &Path) -> Result<Option<String>, WorktreeError> {
        let canonical = self.canonical_worktree(worktree_path)?;
        self.git().current_branch(&canonical)
    }

    /// Verifies a worktree is on `expected_branch` and returns its head commit.
    ///
    /// # Errors
    ///
    /// Returns [`WorktreeError::BranchMismatch`] when the worktree is on another branch/detached,
    /// [`WorktreeError::InvalidBranchName`] for malformed branch names, containment/missing errors
    /// or git/runner errors.
    pub fn verify_branch(
        &self,
        worktree_path: &Path,
        expected_branch: &str,
    ) -> Result<String, WorktreeError> {
        validate_branch_name(expected_branch)?;
        let canonical = self.canonical_worktree(worktree_path)?;
        let git = self.git();
        let actual = git.current_branch(&canonical)?;
        if actual.as_deref() != Some(expected_branch) {
            return Err(WorktreeError::BranchMismatch {
                expected: expected_branch.to_owned(),
                actual,
            });
        }
        git.head_commit(&canonical)
    }

    /// Returns `git diff --stat` for `base_commit..HEAD` in a worktree.
    ///
    /// # Errors
    ///
    /// Returns [`WorktreeError::InvalidCommit`] for invalid base commit ids, containment/missing
    /// errors or git/runner errors.
    pub fn diff_stat(
        &self,
        worktree_path: &Path,
        base_commit: &str,
    ) -> Result<String, WorktreeError> {
        let base = normalize_commit(base_commit)?;
        let canonical = self.canonical_worktree(worktree_path)?;
        let git = self.git();
        let output = git.run_checked(
            &canonical,
            &["diff", "--stat", "--no-color", &base, "HEAD"],
            false,
            "diff --stat",
        )?;
        Ok(output.trim_end().to_owned())
    }

    /// Lists commits in `base_commit..HEAD` (newest first) with full id and subject.
    ///
    /// # Errors
    ///
    /// Returns [`WorktreeError::InvalidCommit`] for invalid base commit ids, malformed git output,
    /// containment/missing errors or git/runner errors.
    pub fn commit_list(
        &self,
        worktree_path: &Path,
        base_commit: &str,
    ) -> Result<Vec<CommitSummary>, WorktreeError> {
        let base = normalize_commit(base_commit)?;
        let canonical = self.canonical_worktree(worktree_path)?;
        let git = self.git();
        let range = format!("{base}..HEAD");
        let output = git.run_checked(
            &canonical,
            &["log", "--no-color", "--format=%H%x1f%s", &range],
            false,
            "log",
        )?;
        let mut commits = Vec::new();
        for line in output.lines() {
            let line = line.trim_end_matches('\r');
            if line.is_empty() {
                continue;
            }
            let Some((commit, subject)) = line.split_once('\u{1f}') else {
                return Err(WorktreeError::GitFailed {
                    operation: "log",
                    exit_code: Some(0),
                    summary: "unexpected commit log format".to_owned(),
                });
            };
            validate_commit_oid(commit)?;
            commits.push(CommitSummary {
                commit: commit.to_ascii_lowercase(),
                subject: subject.to_owned(),
            });
        }
        Ok(commits)
    }

    /// Stages all changes (including untracked files) and commits with the isolated identity.
    ///
    /// Returns `Ok(None)` when there is nothing to commit and `Ok(Some(commit_id))` otherwise.
    ///
    /// # Errors
    ///
    /// Returns [`WorktreeError::InvalidMessage`] for empty/overlong messages with forbidden
    /// control characters, containment/missing errors or git/runner errors.
    pub fn commit_all(
        &self,
        worktree_path: &Path,
        message: &str,
    ) -> Result<Option<String>, WorktreeError> {
        validate_commit_message(message)?;
        let canonical = self.canonical_worktree(worktree_path)?;
        let git = self.git();
        git.stage_all(&canonical)?;
        if !git.has_staged_changes(&canonical)? {
            return Ok(None);
        }
        let head = git.commit(&canonical, message)?;
        Ok(Some(head))
    }

    /// Merges a verified task branch head into the configured project default branch.
    ///
    /// # Errors
    ///
    /// Returns [`WorktreeError::ProtectedBranch`] for `main`/`master`,
    /// [`WorktreeError::ForceNotAllowed`] when `force` is true, [`WorktreeError::TargetBranchMismatch`]
    /// when the target differs from the configured default branch,
    /// [`WorktreeError::WorktreeConflict`] on merge conflict (aborted cleanly with target/task
    /// untouched), [`WorktreeError::WorktreeDirty`] if the integration checkout is dirty, and typed
    /// infrastructure errors for head mismatches, missing refs/repositories, lock timeouts and git
    /// failures.
    #[allow(clippy::too_many_lines)]
    pub fn merge_to_default(
        &self,
        request: &MergeToDefaultRequest,
    ) -> Result<MergeOutcome, WorktreeError> {
        validate_identifier("project", &request.project_id)?;
        validate_identifier("task", &request.task_id)?;
        let task_branch = task_branch_name(&request.task_id)?;
        validate_branch_name(&request.target_branch)?;
        if is_protected_branch(&request.target_branch) {
            return Err(WorktreeError::ProtectedBranch(
                request.target_branch.clone(),
            ));
        }
        if request.force {
            return Err(WorktreeError::ForceNotAllowed);
        }
        if request.target_branch != self.config.default_branch {
            return Err(WorktreeError::TargetBranchMismatch {
                expected: self.config.default_branch.clone(),
                actual: request.target_branch.clone(),
            });
        }
        let target_branch = request.target_branch.clone();
        let expected_head = normalize_commit(&request.expected_head)?;
        let expected_target_head = request
            .expected_target_head
            .as_deref()
            .map(normalize_commit)
            .transpose()?;
        let message = match request.commit_message.as_deref() {
            Some(custom) => {
                validate_commit_message(custom)?;
                custom.to_owned()
            }
            None => format!("Merge {task_branch} into {target_branch}"),
        };
        let _locks = self.acquire_merge_locks(
            &request.project_id,
            &request.task_id,
            &task_branch,
            &target_branch,
        )?;
        let repo = self.repo_path(&request.project_id)?;
        let git = self.git();
        git.verify_repository(&repo)?;
        git.prune_worktrees(&repo)?;
        let actual_task_head = git.branch_head(&repo, &task_branch)?;
        if let Some(actual) = &actual_task_head
            && *actual != expected_head
        {
            return Err(WorktreeError::BranchHeadMismatch {
                branch: task_branch,
                expected: expected_head,
                actual: actual.clone(),
            });
        }
        let actual_target_head = git.branch_head(&repo, &target_branch)?.ok_or_else(|| {
            WorktreeError::BaseRefMissing {
                branch: target_branch.clone(),
            }
        })?;
        // Cleanup can delete the task branch before the server acknowledges the result.
        // A replay without that ref is a no-op only if the target contains the verified head.
        if git.is_ancestor(&repo, &expected_head, &actual_target_head)? {
            let merge_commit = git
                .merge_commit_introducing(&repo, &expected_head, &actual_target_head)?
                .unwrap_or_else(|| actual_target_head.clone());
            return Ok(MergeOutcome {
                task_branch,
                task_head: expected_head,
                target_branch,
                target_head: actual_target_head,
                merge_commit,
                already_merged: true,
            });
        }
        if actual_task_head.is_none() {
            return Err(WorktreeError::TaskBranchMissing {
                branch: task_branch,
            });
        }
        if let Some(expected) = &expected_target_head
            && *expected != actual_target_head
        {
            return Err(WorktreeError::TargetHeadMismatch {
                expected: expected.clone(),
                actual: actual_target_head,
            });
        }

        let entries = git.worktree_list(&repo)?;
        let integration_path = self.integration_path(&request.project_id);
        let mut checkout: Option<IntegrationCheckout> = None;
        for entry in &entries {
            if entry.branch.as_deref() != Some(target_branch.as_str()) {
                continue;
            }
            let metadata = match fs::symlink_metadata(&entry.path) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(error) => {
                    return Err(WorktreeError::Io {
                        operation: "inspect target worktree",
                        message: error.to_string(),
                    });
                }
            };
            if metadata.file_type().is_symlink() {
                return Err(WorktreeError::PathEscape(entry.path.clone()));
            }
            if !metadata.is_dir() {
                return Err(WorktreeError::PathOccupied(entry.path.clone()));
            }
            let canonical = fs::canonicalize(&entry.path).map_err(|error| WorktreeError::Io {
                operation: "canonicalize target worktree",
                message: error.to_string(),
            })?;
            if canonical == repo {
                checkout = Some(IntegrationCheckout {
                    path: canonical,
                    created: false,
                });
                break;
            }
            if canonical == integration_path {
                checkout = Some(IntegrationCheckout {
                    path: canonical,
                    created: true,
                });
                break;
            }
            let info = git.dirty_info_external(&repo, &canonical)?;
            if info.dirty {
                return Err(WorktreeError::WorktreeDirty {
                    path: canonical,
                    reason: info.reason.unwrap_or_else(|| "dirty worktree".to_owned()),
                });
            }
            return Err(WorktreeError::TargetBranchCheckedOut(canonical));
        }
        if checkout.is_none() {
            let integration_root = ensure_safe_dir(&self.worktree_root, &[INTEGRATION_DIR])?;
            let integration_path = integration_root.join(&request.project_id);
            if fs::symlink_metadata(&integration_path).is_ok() {
                return Err(WorktreeError::PathOccupied(integration_path));
            }
            let result = git.run(
                &repo,
                &[
                    "worktree",
                    "add",
                    &git_path_arg(&integration_path),
                    &target_branch,
                ],
                false,
            )?;
            if !result.success() {
                return Err(git.failure("worktree add integration", &result));
            }
            let canonical = canonical_contained_dir(&integration_path, &self.worktree_root)?;
            checkout = Some(IntegrationCheckout {
                path: canonical,
                created: true,
            });
        }
        let Some(checkout) = checkout else {
            return Err(WorktreeError::GitFailed {
                operation: "integration checkout",
                exit_code: None,
                summary: "no integration checkout available".to_owned(),
            });
        };
        let checkout_branch = git.current_branch(&checkout.path)?;
        if checkout_branch.as_deref() != Some(target_branch.as_str()) {
            return Err(WorktreeError::BranchMismatch {
                expected: target_branch,
                actual: checkout_branch,
            });
        }
        let checkout_head = git.head_commit(&checkout.path)?;
        if checkout_head != actual_target_head {
            return Err(WorktreeError::TargetHeadMismatch {
                expected: actual_target_head,
                actual: checkout_head,
            });
        }
        let checkout_dirty = git.dirty_info_cwd(&checkout.path)?;
        if checkout_dirty.dirty {
            return Err(WorktreeError::WorktreeDirty {
                path: checkout.path,
                reason: checkout_dirty
                    .reason
                    .unwrap_or_else(|| "dirty integration checkout".to_owned()),
            });
        }
        let merge_result = git.merge(&checkout.path, &message, &expected_head, true)?;
        if merge_result.success() {
            let new_target = git.branch_head(&repo, &target_branch)?.ok_or_else(|| {
                WorktreeError::GitFailed {
                    operation: "read target branch",
                    exit_code: None,
                    summary: "target branch missing after merge".to_owned(),
                }
            })?;
            let already_merged = new_target == actual_target_head;
            if !already_merged {
                let parents = git.commit_parents(&repo, &new_target)?;
                let has_target = parents
                    .iter()
                    .skip(1)
                    .any(|parent| parent == &actual_target_head);
                let has_task = parents
                    .iter()
                    .skip(1)
                    .any(|parent| parent == &expected_head);
                if !has_target || !has_task {
                    return Err(WorktreeError::GitFailed {
                        operation: "verify merge commit",
                        exit_code: None,
                        summary: "merge commit parents are not target and task heads".to_owned(),
                    });
                }
            }
            if checkout.created {
                Self::remove_worktree_best_effort(&git, &repo, &checkout.path);
            }
            return Ok(MergeOutcome {
                task_branch,
                task_head: expected_head,
                target_branch,
                target_head: new_target.clone(),
                merge_commit: new_target,
                already_merged,
            });
        }
        let git_dir = git.absolute_git_dir(&checkout.path)?;
        if git_dir.join("MERGE_HEAD").exists() {
            let summary = summarize_result(&merge_result);
            let abort = git.run(&checkout.path, &["merge", "--abort"], false)?;
            if !abort.success() {
                return Err(git.failure("merge abort", &abort));
            }
            let after = git.dirty_info_cwd(&checkout.path)?;
            if after.dirty {
                return Err(WorktreeError::GitFailed {
                    operation: "merge abort cleanup",
                    exit_code: None,
                    summary: after.reason.unwrap_or_else(|| {
                        "integration checkout remained dirty after abort".to_owned()
                    }),
                });
            }
            let target_now = git.branch_head(&repo, &target_branch)?;
            if target_now.as_deref() != Some(actual_target_head.as_str()) {
                return Err(WorktreeError::GitFailed {
                    operation: "merge abort check",
                    exit_code: None,
                    summary: "target branch changed during an aborted merge".to_owned(),
                });
            }
            if checkout.created {
                Self::remove_worktree_best_effort(&git, &repo, &checkout.path);
            }
            return Err(WorktreeError::WorktreeConflict {
                operation: "merge",
                summary,
            });
        }
        if checkout.created {
            let info = git.dirty_info_cwd(&checkout.path)?;
            if !info.dirty {
                Self::remove_worktree_best_effort(&git, &repo, &checkout.path);
            }
        }
        Err(git.failure("merge", &merge_result))
    }

    /// Removes clean worktrees for a task/run and optionally deletes the task branch safely.
    ///
    /// Dirty worktrees and outside-root paths are preserved and reported; the operation is
    /// idempotent when worktrees/branches are already absent.
    ///
    /// # Errors
    ///
    /// Returns validation, lock, path containment and git/runner errors.
    #[allow(clippy::too_many_lines)]
    pub fn cleanup(&self, request: &CleanupRequest) -> Result<CleanupOutcome, WorktreeError> {
        validate_identifier("project", &request.project_id)?;
        validate_identifier("task", &request.task_id)?;
        if let Some(run_id) = &request.run_id {
            validate_identifier("run", run_id)?;
        }
        let task_branch = task_branch_name(&request.task_id)?;
        let _locks = self.acquire_locks(&request.project_id, &request.task_id, &task_branch)?;
        let repo = self.repo_path(&request.project_id)?;
        let git = self.git();
        git.verify_repository(&repo)?;
        git.prune_worktrees(&repo)?;
        let entries = git.worktree_list(&repo)?;
        let task_dir = self.task_dir_path(&request.project_id, &request.task_id);
        let expected_run_path = request
            .run_id
            .as_deref()
            .map(|run_id| self.run_worktree_path(&request.project_id, &request.task_id, run_id))
            .transpose()?;
        let mut outcome = CleanupOutcome::default();
        for entry in &entries {
            let metadata = match fs::symlink_metadata(&entry.path) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(error) => {
                    return Err(WorktreeError::Io {
                        operation: "inspect worktree",
                        message: error.to_string(),
                    });
                }
            };
            let branch_match = entry.branch.as_deref() == Some(task_branch.as_str());
            if metadata.file_type().is_symlink() {
                let matches = branch_match
                    || expected_run_path
                        .as_ref()
                        .is_some_and(|path| entry.path == *path)
                    || entry.path.starts_with(&task_dir);
                if matches {
                    outcome.preserved_outside_root.push(entry.path.clone());
                }
                continue;
            }
            let canonical = fs::canonicalize(&entry.path).map_err(|error| WorktreeError::Io {
                operation: "canonicalize worktree",
                message: error.to_string(),
            })?;
            let under_task =
                canonical.starts_with(&task_dir) && canonical.starts_with(&self.worktree_root);
            let matches = match &expected_run_path {
                Some(run_path) => canonical == *run_path,
                None => branch_match || under_task,
            };
            if !matches {
                continue;
            }
            if !under_task {
                outcome.preserved_outside_root.push(canonical);
                continue;
            }
            if entry.locked {
                outcome.preserved_other.push(canonical);
                continue;
            }
            let info = git.dirty_info_cwd(&canonical)?;
            if info.dirty {
                outcome.preserved_dirty.push(canonical);
                continue;
            }
            self.remove_registered_worktree(&git, &repo, &canonical)?;
            outcome.removed_worktrees.push(canonical);
        }
        if let Some(run_path) = &expected_run_path
            && fs::symlink_metadata(run_path).is_ok()
        {
            let tracked = outcome
                .removed_worktrees
                .iter()
                .chain(outcome.preserved_dirty.iter())
                .chain(outcome.preserved_outside_root.iter())
                .chain(outcome.preserved_other.iter())
                .any(|path| path == run_path);
            if !tracked {
                outcome.preserved_other.push(run_path.clone());
            }
        }
        if request.delete_branch {
            let branch_present = git.branch_head(&repo, &task_branch)?.is_some();
            if branch_present {
                let remaining = git.worktree_list(&repo)?;
                let in_use = remaining.iter().any(|entry| {
                    entry.branch.as_deref() == Some(task_branch.as_str())
                        && fs::symlink_metadata(&entry.path).is_ok()
                });
                if !in_use {
                    let result = git.run(&repo, &["branch", "-d", &task_branch], false)?;
                    if result.success() {
                        outcome.removed_branch = true;
                    } else if result.exit.code == Some(1) && !result.timed_out && !result.cancelled
                    {
                        // Unmerged branch: safe delete refused; preserve for the builder.
                    } else {
                        return Err(git.failure("branch -d", &result));
                    }
                }
            }
        }
        outcome.branch_present = git.branch_head(&repo, &task_branch)?.is_some();
        Ok(outcome)
    }

    /// Discards one failed isolated design-generation attempt: force-removes its worker-owned
    /// generation worktree (even when partially written/dirty) and force-deletes the isolated
    /// generation branch so a retry can prepare cleanly from the default branch. Only
    /// `design-*` task ids under the generation task layout are accepted; normal task worktrees
    /// keep the dirty-preserving [`Self::cleanup`] policy.
    ///
    /// # Errors
    ///
    /// Returns validation, lock, path containment and git/runner errors.
    #[allow(clippy::too_many_lines)]
    pub fn discard_generation_attempt(
        &self,
        project_id: &str,
        task_id: &str,
        run_id: &str,
    ) -> Result<CleanupOutcome, WorktreeError> {
        validate_identifier("project", project_id)?;
        validate_identifier("task", task_id)?;
        validate_identifier("run", run_id)?;
        if !task_id.starts_with("design-") {
            return Err(WorktreeError::InvalidConfig(
                "discard_generation_attempt only accepts isolated design generation worktrees"
                    .to_owned(),
            ));
        }
        let task_branch = task_branch_name(task_id)?;
        let _locks = self.acquire_locks(project_id, task_id, &task_branch)?;
        let repo = self.repo_path(project_id)?;
        let git = self.git();
        git.verify_repository(&repo)?;
        git.prune_worktrees(&repo)?;
        let entries = git.worktree_list(&repo)?;
        let task_dir = self.task_dir_path(project_id, task_id);
        let expected_run_path = self.run_worktree_path(project_id, task_id, run_id)?;
        let mut outcome = CleanupOutcome::default();
        for entry in &entries {
            let metadata = match fs::symlink_metadata(&entry.path) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(error) => {
                    return Err(WorktreeError::Io {
                        operation: "inspect generation worktree",
                        message: error.to_string(),
                    });
                }
            };
            if metadata.file_type().is_symlink() {
                continue;
            }
            let canonical = fs::canonicalize(&entry.path).map_err(|error| WorktreeError::Io {
                operation: "canonicalize generation worktree",
                message: error.to_string(),
            })?;
            if canonical != expected_run_path {
                continue;
            }
            if !canonical.starts_with(&task_dir) || !canonical.starts_with(&self.worktree_root) {
                outcome.preserved_outside_root.push(canonical);
                continue;
            }
            if entry.locked {
                outcome.preserved_other.push(canonical);
                continue;
            }
            self.remove_registered_worktree_forced(&git, &repo, &canonical)?;
            outcome.removed_worktrees.push(canonical);
        }
        if git.branch_head(&repo, &task_branch)?.is_some() {
            let remaining = git.worktree_list(&repo)?;
            let in_use = remaining.iter().any(|entry| {
                entry.branch.as_deref() == Some(task_branch.as_str())
                    && fs::symlink_metadata(&entry.path).is_ok()
            });
            if !in_use {
                let result = git.run(&repo, &["branch", "-D", &task_branch], false)?;
                if result.success() {
                    outcome.removed_branch = true;
                } else if result.exit.code == Some(1) && !result.timed_out && !result.cancelled {
                    // Branch disappeared concurrently.
                } else {
                    return Err(git.failure("branch -D", &result));
                }
            }
        }
        outcome.branch_present = git.branch_head(&repo, &task_branch)?.is_some();
        Ok(outcome)
    }

    fn remove_registered_worktree_forced(
        &self,
        git: &GitClient<'_>,
        repo: &Path,
        path: &Path,
    ) -> Result<(), WorktreeError> {
        let canonical = canonical_contained_dir(path, &self.worktree_root)?;
        let result = git.run(
            repo,
            &["worktree", "remove", "--force", &git_path_arg(&canonical)],
            false,
        )?;
        if !result.success() {
            return Err(git.failure("worktree remove --force", &result));
        }
        if fs::symlink_metadata(&canonical).is_ok() {
            return Err(WorktreeError::GitFailed {
                operation: "worktree remove --force",
                exit_code: Some(0),
                summary: "generation worktree directory remains after forced removal".to_owned(),
            });
        }
        git.prune_worktrees(repo)?;
        Ok(())
    }

    /// Removes clean stale `atrium/task-*` worktrees under the configured root.
    ///
    /// Only worktrees whose canonical path matches the task/run layout under `worktree_root`,
    /// whose branch matches `atrium/task-{task_id}`, and whose age meets `older_than` are removed.
    /// Dirty, locked, non-task and outside-root paths are preserved and task branches are kept.
    ///
    /// # Errors
    ///
    /// Returns validation, lock, path and git/runner errors. When a project filter is given,
    /// missing/non-git repositories return typed errors; an unfiltered sweep skips project
    /// directories that are not git repositories.
    pub fn cleanup_stale(
        &self,
        request: &StaleCleanupRequest,
    ) -> Result<StaleCleanupOutcome, WorktreeError> {
        let projects = if let Some(project_id) = &request.project_id {
            validate_identifier("project", project_id)?;
            vec![project_id.clone()]
        } else {
            self.discover_projects()?
        };
        let mut outcome = StaleCleanupOutcome::default();
        for project_id in projects {
            let explicit = request.project_id.is_some();
            match self.repo_path(&project_id) {
                Ok(repo) => {
                    let git = self.git();
                    if let Err(error) = git.verify_repository(&repo) {
                        if explicit || !matches!(error, WorktreeError::NotGitRepository(_)) {
                            return Err(error);
                        }
                        continue;
                    }
                    self.cleanup_stale_project(
                        &git,
                        &repo,
                        &project_id,
                        request.older_than,
                        &mut outcome,
                    )?;
                }
                Err(error)
                    if !explicit
                        && matches!(
                            error,
                            WorktreeError::RepoMissing { .. } | WorktreeError::NotGitRepository(_)
                        ) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(outcome)
    }

    fn cleanup_stale_project(
        &self,
        git: &GitClient<'_>,
        repo: &Path,
        project_id: &str,
        older_than: Duration,
        outcome: &mut StaleCleanupOutcome,
    ) -> Result<(), WorktreeError> {
        let _repo_lock = acquire_lock(
            &self.repo_lock_file(project_id)?,
            self.config.lock_timeout,
            self.config.lock_stale_after,
        )?;
        git.prune_worktrees(repo)?;
        let entries = git.worktree_list(repo)?;
        for entry in &entries {
            let Some(branch) = entry.branch.as_deref() else {
                continue;
            };
            if !branch.starts_with(TASK_BRANCH_PREFIX) {
                continue;
            }
            let Some(task_id) = task_id_from_branch(branch) else {
                continue;
            };
            let metadata = match fs::symlink_metadata(&entry.path) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(error) => {
                    return Err(WorktreeError::Io {
                        operation: "inspect stale worktree",
                        message: error.to_string(),
                    });
                }
            };
            if metadata.file_type().is_symlink() {
                outcome.preserved_other.push(entry.path.clone());
                continue;
            }
            let canonical = fs::canonicalize(&entry.path).map_err(|error| WorktreeError::Io {
                operation: "canonicalize stale worktree",
                message: error.to_string(),
            })?;
            if !canonical.starts_with(&self.worktree_root) {
                outcome.preserved_other.push(canonical);
                continue;
            }
            let expected_task_dir = self
                .worktree_root
                .join(project_id)
                .join(format!("{TASK_DIR_PREFIX}{task_id}"));
            if canonical.parent() != Some(expected_task_dir.as_path()) {
                outcome.preserved_other.push(canonical);
                continue;
            }
            if !older_than.is_zero()
                && !worktree_timestamp(&canonical).is_some_and(|modified| {
                    modified
                        .elapsed()
                        .is_ok_and(|elapsed| elapsed >= older_than)
                })
            {
                continue;
            }
            let paths = self.lock_paths(project_id, task_id, branch)?;
            let task_lock = acquire_lock(
                &paths.task_lock,
                self.config.lock_timeout,
                self.config.lock_stale_after,
            )?;
            let branch_lock = acquire_lock(
                &paths.branch_lock,
                self.config.lock_timeout,
                self.config.lock_stale_after,
            )?;
            if entry.locked {
                outcome.preserved_other.push(canonical);
                drop(branch_lock);
                drop(task_lock);
                continue;
            }
            let info = git.dirty_info_cwd(&canonical)?;
            if info.dirty {
                outcome.preserved_dirty.push(canonical);
                drop(branch_lock);
                drop(task_lock);
                continue;
            }
            self.remove_registered_worktree(git, repo, &canonical)?;
            outcome.removed_worktrees.push(canonical);
            drop(branch_lock);
            drop(task_lock);
        }
        Ok(())
    }

    fn discover_projects(&self) -> Result<Vec<String>, WorktreeError> {
        let mut projects = BTreeSet::new();
        let mut mapped_paths = BTreeSet::new();
        for (project_id, path) in &self.config.project_repos {
            validate_identifier("project", project_id)?;
            projects.insert(project_id.clone());
            if let Ok(canonical) = fs::canonicalize(path) {
                mapped_paths.insert(canonical);
            }
        }
        let entries = fs::read_dir(&self.repo_root).map_err(|error| WorktreeError::Io {
            operation: "scan repository root",
            message: error.to_string(),
        })?;
        for entry in entries {
            let entry = entry.map_err(|error| WorktreeError::Io {
                operation: "scan repository root",
                message: error.to_string(),
            })?;
            let Some(name) = entry.file_name().to_str().map(ToOwned::to_owned) else {
                continue;
            };
            if name.starts_with('.') || validate_identifier("project", &name).is_err() {
                continue;
            }
            if entry.path().is_dir() {
                if let Ok(canonical) = fs::canonicalize(entry.path())
                    && mapped_paths.contains(&canonical)
                {
                    continue;
                }
                projects.insert(name);
            }
        }
        Ok(projects.into_iter().collect())
    }
}

fn unique_temp_path(root: &Path, prefix: &str) -> Result<PathBuf, WorktreeError> {
    for _ in 0..16 {
        let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let candidate = root.join(format!(
            "{prefix}-{}-{nanos}-{sequence}",
            std::process::id()
        ));
        match fs::symlink_metadata(&candidate) {
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(candidate),
            Err(error) => {
                return Err(WorktreeError::Io {
                    operation: "reserve temporary worktree path",
                    message: error.to_string(),
                });
            }
        }
    }
    Err(WorktreeError::Io {
        operation: "reserve temporary worktree path",
        message: "could not find a unique temporary path".to_owned(),
    })
}

fn validate_commit_message(message: &str) -> Result<(), WorktreeError> {
    if message.trim().is_empty() {
        return Err(WorktreeError::InvalidMessage("message is empty"));
    }
    if message.len() > MAX_MESSAGE_BYTES {
        return Err(WorktreeError::InvalidMessage("message is too long"));
    }
    if message.contains('\0')
        || message
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err(WorktreeError::InvalidMessage(
            "message contains forbidden control characters",
        ));
    }
    Ok(())
}

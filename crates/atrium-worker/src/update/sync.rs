//! Reviewed-commit checkout sync to `origin/dev` (P3-09).
//!
//! The service executes every git fact/push operation through the P2-04 bounded command runner
//! with isolated git environment/config (no host git config reads/writes), uses P2-03 repository
//! path validation and lock file conventions, validates the remote URL/branch against strict
//! allowlists (never `main`/`master`, no embedded credentials), and pushes only the exact reviewed
//! commit with explicit non-force fast-forward semantics. It never rewrites history, never runs a
//! shell, never touches dirty worktrees and never logs or returns the remote URL or credentials.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use atrium_contracts::updates::{
    RefSyncDecision, RemoteUrlPolicy, SyncFailureClass, evaluate_ref_sync, is_full_commit_oid,
    validate_remote_url, validate_sync_branch,
};
use serde_json::Value;

use crate::exec::{
    CancelToken, CommandResult, CommandRunner, CommandSpec, ExecError, OutputCaps, RunOptions,
};
use crate::runtime::WorkerServices;
use crate::worktree::WorktreeService;

const SYNC_TASK_ID: &str = "sync";
const SYNC_HOOKS_DIR: &str = "update-git-hooks";
const MAX_GIT_OUTPUT_BYTES: usize = 256 * 1024;

/// Checkout sync policy configuration (worker-local, never contains credentials in URLs).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CheckoutSyncPolicy {
    /// Explicitly allow local filesystem remotes (tests/local only; default false).
    pub allow_local_remote: bool,
    /// Optional owner-managed git credential helper executable path (no secret value in argv).
    pub credential_helper: Option<PathBuf>,
}

/// Typed checkout sync failure (fixed, secret-free message).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncError {
    class: SyncFailureClass,
    code: &'static str,
    message: &'static str,
    retryable: bool,
}

impl SyncError {
    /// Creates a typed error.
    #[must_use]
    pub const fn new(
        class: SyncFailureClass,
        code: &'static str,
        message: &'static str,
        retryable: bool,
    ) -> Self {
        Self {
            class,
            code,
            message,
            retryable,
        }
    }

    /// Not-applicable/skipped result (for example no remote configured).
    #[must_use]
    pub const fn skipped(code: &'static str, message: &'static str) -> Self {
        Self::new(SyncFailureClass::Skipped, code, message, false)
    }

    /// Needs-human-attention failure (remote unchanged; not retryable).
    #[must_use]
    pub const fn needs_attention(code: &'static str, message: &'static str) -> Self {
        Self::new(SyncFailureClass::NeedsAttention, code, message, false)
    }

    /// Infrastructure failure (never a task attempt; bounded retry when `retryable`).
    #[must_use]
    pub const fn infrastructure(
        code: &'static str,
        message: &'static str,
        retryable: bool,
    ) -> Self {
        Self::new(SyncFailureClass::Infrastructure, code, message, retryable)
    }

    /// Failure class.
    #[must_use]
    pub const fn class(&self) -> SyncFailureClass {
        self.class
    }

    /// Stable error code.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        self.code
    }

    /// Fixed safe message (never contains URLs, credentials, tokens or git output).
    #[must_use]
    pub const fn safe_message(&self) -> &'static str {
        self.message
    }

    /// Whether infrastructure retry is safe.
    #[must_use]
    pub const fn retryable(&self) -> bool {
        self.retryable
    }
}

impl std::fmt::Display for SyncError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for SyncError {}

/// Checkout sync request for one reviewed commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckoutSyncRequest {
    /// Project identifier (matches the worker repo root layout).
    pub project_id: String,
    /// Target branch (must equal the worker configured default branch; never main/master).
    pub target_branch: String,
    /// Exact reviewed commit to push.
    pub target_commit: String,
}

/// Successful checkout sync outcome/evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckoutSyncOutcome {
    /// Pure ref decision applied.
    pub decision: RefSyncDecision,
    /// Target branch.
    pub target_branch: String,
    /// Target/remote ref name (`refs/heads/<branch>`).
    pub remote_ref: String,
    /// Target commit pushed/verified.
    pub target_commit: String,
    /// Observed remote head after the operation (or already-present head).
    pub remote_head: Option<String>,
    /// True when a non-force git push was executed.
    pub pushed: bool,
    /// True when the remote was not modified (already up-to-date/already present).
    pub remote_unchanged: bool,
}

/// Worker checkout sync service bound to validated runner/worktree services.
#[derive(Clone)]
pub struct CheckoutSyncService {
    runner: CommandRunner,
    worktree: WorktreeService,
    hooks_dir: PathBuf,
    policy: CheckoutSyncPolicy,
    git_program: String,
    git_timeout: Duration,
    default_branch: String,
    lock_timeout: Duration,
    lock_stale_after: Duration,
    cancel: Option<CancelToken>,
}

impl std::fmt::Debug for CheckoutSyncService {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CheckoutSyncService")
            .field("default_branch", &self.default_branch)
            .field("allow_local_remote", &self.policy.allow_local_remote)
            .finish_non_exhaustive()
    }
}

impl CheckoutSyncService {
    /// Creates a sync service from worker services (P2-03 worktree + P2-04 runner).
    ///
    /// # Errors
    ///
    /// Returns a typed [`SyncError`] when the contained hooks directory cannot be prepared safely.
    pub fn new(services: &WorkerServices, policy: CheckoutSyncPolicy) -> Result<Self, SyncError> {
        let config = services.config();
        let tmp_root = fs::canonicalize(config.tmp_root()).map_err(|_| {
            SyncError::infrastructure("git_failed", "Worker tmp root is unavailable.", false)
        })?;
        let hooks_candidate = tmp_root.join(SYNC_HOOKS_DIR);
        fs::create_dir_all(&hooks_candidate).map_err(|_| {
            SyncError::infrastructure(
                "git_failed",
                "Failed to prepare isolated git hooks dir.",
                false,
            )
        })?;
        let hooks_dir = fs::canonicalize(&hooks_candidate).map_err(|_| {
            SyncError::infrastructure(
                "git_failed",
                "Failed to resolve isolated git hooks dir.",
                false,
            )
        })?;
        if !hooks_dir.starts_with(&tmp_root) || !hooks_dir.is_dir() {
            return Err(SyncError::infrastructure(
                "path_escape",
                "Isolated git hooks directory escaped the worker tmp root.",
                false,
            ));
        }
        if let Some(helper) = policy.credential_helper.as_deref()
            && (!helper.is_absolute() || helper.to_string_lossy().chars().any(char::is_control))
        {
            return Err(SyncError::needs_attention(
                "remote_config_error",
                "Configured git credential helper path is invalid.",
            ));
        }
        let worktree = services.worktree().clone();
        let worktree_config = worktree.config().clone();
        Ok(Self {
            runner: services.runner().clone(),
            worktree,
            hooks_dir,
            policy,
            git_program: worktree_config.git_program,
            git_timeout: worktree_config.git_timeout,
            default_branch: worktree_config.default_branch,
            lock_timeout: worktree_config.lock_timeout,
            lock_stale_after: worktree_config.lock_stale_after,
            cancel: None,
        })
    }

    /// Returns a clone bound to a cooperative cancellation token for in-flight git commands.
    ///
    /// Cancellation is checked before every git invocation; a cancelled git process is terminated
    /// by the bounded runner and the sync reports a retryable infrastructure error while the
    /// server retains lease recovery ownership.
    #[must_use]
    pub fn with_cancel_token(mut self, cancel: CancelToken) -> Self {
        self.cancel = Some(cancel);
        self
    }

    /// True when cooperative cancellation has been requested.
    #[must_use]
    fn is_cancelled(&self) -> bool {
        self.cancel.as_ref().is_some_and(CancelToken::is_cancelled)
    }

    /// Returns the configured default branch.
    #[must_use]
    pub fn default_branch(&self) -> &str {
        &self.default_branch
    }

    fn git_spec(&self, cwd: &Path, args: &[&str]) -> CommandSpec {
        let hooks_value = format!("core.hooksPath={}", git_path_arg(&self.hooks_dir));
        let mut full_args: Vec<String> = Vec::with_capacity(args.len() + 32);
        for (key, value) in [
            ("core.autocrlf", "false"),
            ("core.safecrlf", "false"),
            ("core.fsmonitor", "false"),
            ("core.pager", "cat"),
            ("commit.gpgsign", "false"),
            ("tag.gpgsign", "false"),
            ("gc.auto", "0"),
            ("maintenance.auto", "false"),
            ("color.ui", "false"),
            ("core.quotepath", "false"),
            ("advice.detachedHead", "false"),
        ] {
            full_args.push("-c".to_owned());
            full_args.push(format!("{key}={value}"));
        }
        full_args.push("-c".to_owned());
        full_args.push(hooks_value);
        if let Some(helper) = self.policy.credential_helper.as_deref() {
            full_args.push("-c".to_owned());
            full_args.push(format!("credential.helper={}", git_path_arg(helper)));
        }
        full_args.extend(args.iter().map(|arg| (*arg).to_owned()));
        CommandSpec::direct(self.git_program.clone(), full_args)
            .cwd(cwd)
            .timeout(self.git_timeout)
            .env("LC_ALL", "C")
            .output_caps(
                OutputCaps::new(MAX_GIT_OUTPUT_BYTES, 64 * 1024)
                    .with_total_bytes(MAX_GIT_OUTPUT_BYTES + 64 * 1024),
            )
    }

    fn run_git(&self, cwd: &Path, args: &[&str]) -> Result<CommandResult, SyncError> {
        if self.is_cancelled() {
            return Err(SyncError::infrastructure(
                "cancelled",
                "Checkout sync was cancelled.",
                true,
            ));
        }
        let spec = self.git_spec(cwd, args);
        let mut options = RunOptions::new();
        if let Some(cancel) = &self.cancel {
            options = options.with_cancel(cancel.clone());
        }
        self.runner.run_blocking(&spec, &options).map_err(|error| {
            let retryable = !matches!(error, ExecError::ExecutableNotFound(_));
            let _ = error;
            SyncError::infrastructure(
                "git_failed",
                "Git command could not be executed in the isolated environment.",
                retryable,
            )
        })
    }

    fn run_git_required(
        &self,
        cwd: &Path,
        args: &[&str],
        operation_code: &'static str,
        operation_message: &'static str,
    ) -> Result<String, SyncError> {
        let result = self.run_git(cwd, args)?;
        if result.timed_out {
            return Err(SyncError::infrastructure(
                "timeout",
                "Git command timed out.",
                true,
            ));
        }
        if result.cancelled {
            return Err(SyncError::infrastructure(
                "git_failed",
                "Git command was cancelled.",
                true,
            ));
        }
        if !result.success() {
            return Err(SyncError::infrastructure(
                operation_code,
                operation_message,
                true,
            ));
        }
        Ok(result.stdout.text)
    }

    fn temp_ref_name(branch: &str) -> String {
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        for byte in branch.as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        format!("refs/atrium-sync/{hash:016x}")
    }

    fn local_branch_head(&self, repo: &Path, branch: &str) -> Result<Option<String>, SyncError> {
        let refname = format!("refs/heads/{branch}");
        let exists = self.run_git(repo, &["show-ref", "--verify", "--quiet", &refname])?;
        if exists.timed_out {
            return Err(SyncError::infrastructure(
                "timeout",
                "Git show-ref timed out.",
                true,
            ));
        }
        if exists.exit.code == Some(1) && !exists.cancelled {
            return Ok(None);
        }
        if !exists.success() {
            return Err(SyncError::infrastructure(
                "git_failed",
                "Failed to inspect local target branch.",
                true,
            ));
        }
        let spec = format!("{refname}^{{commit}}");
        let output = self.run_git_required(
            repo,
            &["rev-parse", "--verify", &spec],
            "git_failed",
            "Failed to resolve local target branch.",
        )?;
        let oid = output.trim().to_ascii_lowercase();
        if !is_full_commit_oid(&oid) {
            return Err(SyncError::infrastructure(
                "git_failed",
                "Local target branch head is not a valid commit id.",
                false,
            ));
        }
        Ok(Some(oid))
    }

    fn commit_exists(&self, repo: &Path, commit: &str) -> Result<bool, SyncError> {
        let spec = format!("{commit}^{{commit}}");
        let result = self.run_git(repo, &["cat-file", "-e", &spec])?;
        if result.timed_out {
            return Err(SyncError::infrastructure(
                "timeout",
                "Git cat-file timed out.",
                true,
            ));
        }
        Ok(result.success())
    }

    fn is_ancestor(
        &self,
        repo: &Path,
        ancestor: &str,
        descendant: &str,
    ) -> Result<bool, SyncError> {
        let result = self.run_git(repo, &["merge-base", "--is-ancestor", ancestor, descendant])?;
        if result.timed_out {
            return Err(SyncError::infrastructure(
                "timeout",
                "Git ancestry check timed out.",
                true,
            ));
        }
        if result.success() {
            Ok(true)
        } else if result.exit.code == Some(1) && !result.cancelled {
            Ok(false)
        } else {
            Err(SyncError::infrastructure(
                "git_failed",
                "Git ancestry check failed.",
                true,
            ))
        }
    }

    fn remote_head(&self, repo: &Path, branch: &str) -> Result<Option<String>, SyncError> {
        let refname = format!("refs/heads/{branch}");
        let result = self.run_git(repo, &["ls-remote", "--refs", "origin", &refname])?;
        if result.timed_out {
            return Err(SyncError::infrastructure(
                "timeout",
                "Git ls-remote timed out.",
                true,
            ));
        }
        if !result.success() {
            return Err(SyncError::infrastructure(
                "remote_unreachable",
                "Remote could not be queried.",
                true,
            ));
        }
        let mut found: Option<String> = None;
        for line in result.stdout.text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let mut parts = line.split_whitespace();
            let Some(oid) = parts.next() else {
                return Err(SyncError::needs_attention(
                    "remote_config_error",
                    "Remote returned malformed ref listing.",
                ));
            };
            let Some(name) = parts.next() else {
                return Err(SyncError::needs_attention(
                    "remote_config_error",
                    "Remote returned malformed ref listing.",
                ));
            };
            if name != refname {
                continue;
            }
            let oid = oid.to_ascii_lowercase();
            if !is_full_commit_oid(&oid) {
                return Err(SyncError::needs_attention(
                    "remote_config_error",
                    "Remote returned an invalid head commit id.",
                ));
            }
            if found.replace(oid).is_some() {
                return Err(SyncError::needs_attention(
                    "remote_config_error",
                    "Remote returned duplicate target refs.",
                ));
            }
        }
        Ok(found)
    }

    fn delete_ref(&self, repo: &Path, refname: &str) {
        let _ = self.run_git(repo, &["update-ref", "-d", refname]);
    }

    fn acquire_lock(&self, path: &Path) -> Result<SyncLock, SyncError> {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let started = Instant::now();
        loop {
            match OpenOptions::new().write(true).create_new(true).open(path) {
                Ok(mut file) => {
                    let _ = writeln!(
                        file,
                        "pid={} created_nanos={}",
                        std::process::id(),
                        SystemTime::now()
                            .duration_since(SystemTime::UNIX_EPOCH)
                            .map_or(0, |duration| duration.as_nanos())
                    );
                    let _ = file.flush();
                    return Ok(SyncLock {
                        path: path.to_path_buf(),
                    });
                }
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                    let stale = fs::metadata(path)
                        .ok()
                        .and_then(|metadata| metadata.modified().ok())
                        .and_then(|modified| modified.elapsed().ok())
                        .is_some_and(|elapsed| elapsed >= self.lock_stale_after);
                    if stale && fs::remove_file(path).is_ok() {
                        continue;
                    }
                    if started.elapsed() >= self.lock_timeout {
                        return Err(SyncError::infrastructure(
                            "lock_timeout",
                            "Checkout sync lock is busy.",
                            true,
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(_) => {
                    return Err(SyncError::infrastructure(
                        "lock_timeout",
                        "Checkout sync lock could not be created.",
                        true,
                    ));
                }
            }
        }
    }

    fn acquire_locks(&self, project_id: &str, branch: &str) -> Result<SyncLocks, SyncError> {
        let paths = self
            .worktree
            .lock_paths(project_id, SYNC_TASK_ID, branch)
            .map_err(|error| map_worktree_error(&error))?;
        let repo_lock = self.acquire_lock(&paths.repo_lock)?;
        let branch_lock = match self.acquire_lock(&paths.branch_lock) {
            Ok(lock) => lock,
            Err(error) => {
                drop(repo_lock);
                return Err(error);
            }
        };
        Ok(SyncLocks {
            _repo_lock: repo_lock,
            _branch_lock: branch_lock,
        })
    }

    /// Executes the reviewed-commit sync following the non-force/fast-forward policy.
    ///
    /// # Errors
    ///
    /// Returns a typed [`SyncError`]: `Skipped` when no remote is configured, `NeedsAttention`
    /// for diverged/non-fast-forward/conflict/unsafe config (remote unchanged), or
    /// `Infrastructure` for transient git/remote failures (never consumes task attempts).
    #[allow(clippy::too_many_lines)]
    pub fn sync_reviewed_commit(
        &self,
        request: &CheckoutSyncRequest,
    ) -> Result<CheckoutSyncOutcome, SyncError> {
        if self.is_cancelled() {
            return Err(SyncError::infrastructure(
                "cancelled",
                "Checkout sync was cancelled.",
                true,
            ));
        }
        validate_sync_branch(&request.target_branch, &self.default_branch)
            .map_err(|error| SyncError::needs_attention(error.code(), error.message()))?;
        let target_commit = request.target_commit.trim().to_ascii_lowercase();
        if !is_full_commit_oid(&target_commit) {
            return Err(SyncError::needs_attention(
                "local_commit_mismatch",
                "Reviewed target commit must be a full commit id.",
            ));
        }
        let repo = self
            .worktree
            .base_repo_path(&request.project_id)
            .map_err(|error| map_worktree_error(&error))?;
        let _locks = self.acquire_locks(&request.project_id, &request.target_branch)?;

        // Read origin only from owner-provisioned local repo config; never modify it.
        let remotes = self.run_git_required(
            &repo,
            &["remote"],
            "remote_config_error",
            "Failed to list configured remotes.",
        )?;
        if !remotes.lines().any(|line| line.trim() == "origin") {
            return Err(SyncError::skipped(
                "no_remote_configured",
                "No origin remote is configured; checkout sync is not applicable.",
            ));
        }
        let origin_output = self.run_git(&repo, &["remote", "get-url", "origin"])?;
        if origin_output.timed_out {
            return Err(SyncError::infrastructure(
                "timeout",
                "Reading origin remote timed out.",
                true,
            ));
        }
        if !origin_output.success() {
            return Err(SyncError::needs_attention(
                "remote_config_error",
                "Origin remote URL is unavailable.",
            ));
        }
        let origin_url = origin_output.stdout.text.trim();
        validate_remote_url(
            origin_url,
            RemoteUrlPolicy {
                allow_local: self.policy.allow_local_remote,
            },
        )
        .map_err(|error| SyncError::needs_attention(error.code(), error.message()))?;

        // Verify the exact reviewed commit exists locally and is on the local target branch.
        if !self.commit_exists(&repo, &target_commit)? {
            return Err(SyncError::needs_attention(
                "local_commit_mismatch",
                "Reviewed commit is not present in the worker repository.",
            ));
        }
        let Some(local_head) = self.local_branch_head(&repo, &request.target_branch)? else {
            return Err(SyncError::needs_attention(
                "local_commit_mismatch",
                "Local target branch is missing in the worker repository.",
            ));
        };
        if !self.is_ancestor(&repo, &target_commit, &local_head)? {
            return Err(SyncError::needs_attention(
                "local_commit_mismatch",
                "Reviewed commit is not on the local target branch.",
            ));
        }

        let expected_ref = format!("refs/heads/{}", request.target_branch);
        let observed_remote = self.remote_head(&repo, &request.target_branch)?;
        if observed_remote.as_deref() == Some(target_commit.as_str()) {
            return Ok(CheckoutSyncOutcome {
                decision: RefSyncDecision::UpToDate,
                target_branch: request.target_branch.clone(),
                remote_ref: expected_ref,
                target_commit,
                remote_head: observed_remote,
                pushed: false,
                remote_unchanged: true,
            });
        }

        let (remote_contains_target, remote_is_ancestor_of_target, verified_remote_head) =
            if let Some(remote_head) = observed_remote.as_deref() {
                let temp_ref = Self::temp_ref_name(&request.target_branch);
                self.delete_ref(&repo, &temp_ref);
                let refspec = format!(
                    "refs/heads/{branch}:{temp_ref}",
                    branch = request.target_branch
                );
                let fetch_result = self.run_git(
                    &repo,
                    &[
                        "fetch",
                        "--no-tags",
                        "--no-write-fetch-head",
                        "origin",
                        &refspec,
                    ],
                );
                let outcome = match fetch_result {
                    Err(error) => Err(error),
                    Ok(result) if result.timed_out => Err(SyncError::infrastructure(
                        "timeout",
                        "Fetching remote branch timed out.",
                        true,
                    )),
                    Ok(result) if !result.success() => Err(SyncError::infrastructure(
                        "fetch_failed",
                        "Fetching the remote branch failed.",
                        true,
                    )),
                    Ok(_) => (|| {
                        let oid = self.run_git_required(
                            &repo,
                            &["rev-parse", "--verify", &format!("{temp_ref}^{{commit}}")],
                            "git_failed",
                            "Failed to resolve fetched remote commit.",
                        )?;
                        let oid = oid.trim().to_ascii_lowercase();
                        if oid != remote_head {
                            return Err(SyncError::needs_attention(
                                "remote_changed",
                                "Remote branch changed while synchronizing.",
                            ));
                        }
                        let remote_contains = self.is_ancestor(&repo, &target_commit, &oid)?;
                        let remote_ancestor = self.is_ancestor(&repo, &oid, &target_commit)?;
                        Ok((remote_contains, remote_ancestor, Some(oid)))
                    })(),
                };
                self.delete_ref(&repo, &temp_ref);
                outcome?
            } else {
                (false, false, None)
            };

        let decision = evaluate_ref_sync(
            &request.target_branch,
            &self.default_branch,
            false,
            &target_commit,
            verified_remote_head.as_deref(),
            remote_contains_target,
            remote_is_ancestor_of_target,
        )
        .map_err(|(code, message)| {
            if code == "non_fast_forward" {
                SyncError::needs_attention("non_fast_forward", message)
            } else if code == "local_commit_mismatch" {
                SyncError::needs_attention("local_commit_mismatch", message)
            } else {
                SyncError::needs_attention(code, message)
            }
        })?;
        match decision {
            RefSyncDecision::UpToDate | RefSyncDecision::AlreadyPresent => {
                Ok(CheckoutSyncOutcome {
                    decision,
                    target_branch: request.target_branch.clone(),
                    remote_ref: expected_ref,
                    target_commit,
                    remote_head: verified_remote_head,
                    pushed: false,
                    remote_unchanged: true,
                })
            }
            RefSyncDecision::Diverged => Err(SyncError::needs_attention(
                "remote_diverged",
                "Remote branch diverged; non-fast-forward push is refused.",
            )),
            RefSyncDecision::CreateBranch | RefSyncDecision::FastForward => {
                let refspec = format!("{target_commit}:{expected_ref}");
                let push_args = ["push", "--porcelain", "--no-verify", "origin", &refspec];
                let result = self.run_git(&repo, &push_args)?;
                if result.timed_out {
                    return Err(SyncError::infrastructure(
                        "timeout",
                        "Git push timed out.",
                        true,
                    ));
                }
                if result.cancelled {
                    return Err(SyncError::infrastructure(
                        "push_failed",
                        "Git push was cancelled.",
                        true,
                    ));
                }
                if !result.success() {
                    let combined = format!(
                        "{}\n{}",
                        result.stdout.text.to_ascii_lowercase(),
                        result.stderr.text.to_ascii_lowercase()
                    );
                    let rejected = combined.contains("non-fast-forward")
                        || combined.contains("fetch first")
                        || combined.contains("non-fast-forward updates were rejected")
                        || combined.contains("failed to push some refs")
                            && combined.contains("rejected");
                    if rejected {
                        return Err(SyncError::needs_attention(
                            "non_fast_forward",
                            "Push was rejected (non-fast-forward or remote changed); remote is unchanged.",
                        ));
                    }
                    return Err(SyncError::infrastructure(
                        "push_failed",
                        "Push to origin failed; remote is unchanged.",
                        true,
                    ));
                }
                let after = self.remote_head(&repo, &request.target_branch)?;
                if after.as_deref() != Some(target_commit.as_str()) {
                    return Err(SyncError::needs_attention(
                        "remote_changed",
                        "Remote head did not match the pushed reviewed commit.",
                    ));
                }
                Ok(CheckoutSyncOutcome {
                    decision,
                    target_branch: request.target_branch.clone(),
                    remote_ref: expected_ref,
                    target_commit,
                    remote_head: after,
                    pushed: true,
                    remote_unchanged: false,
                })
            }
        }
    }

    /// Applies allowlisted environment/config descriptor shape (no secret values) for diagnostics.
    #[must_use]
    pub fn configuration_summary(&self) -> BTreeMap<String, Value> {
        let mut map = BTreeMap::new();
        map.insert(
            "allow_local_remote".to_owned(),
            Value::Bool(self.policy.allow_local_remote),
        );
        map.insert(
            "credential_helper_configured".to_owned(),
            Value::Bool(self.policy.credential_helper.is_some()),
        );
        map.insert(
            "default_branch".to_owned(),
            Value::String(self.default_branch.clone()),
        );
        map
    }
}

fn map_worktree_error(error: &crate::worktree::WorktreeError) -> SyncError {
    use crate::worktree::WorktreeError;
    match error {
        WorktreeError::RepoMissing { .. } => SyncError::infrastructure(
            "repo_missing",
            "Worker project repository is missing.",
            false,
        ),
        WorktreeError::NotGitRepository(_) => SyncError::infrastructure(
            "not_git_repository",
            "Worker project repository is not a git repository.",
            false,
        ),
        WorktreeError::InvalidIdentifier { .. }
        | WorktreeError::PathEscape(_)
        | WorktreeError::InvalidConfig(_) => SyncError::needs_attention(
            "remote_config_error",
            "Worker project repository configuration is invalid.",
        ),
        WorktreeError::WorktreeLocked { .. } => {
            SyncError::infrastructure("lock_timeout", "Checkout sync lock is busy.", true)
        }
        WorktreeError::ProtectedBranch(_) => SyncError::needs_attention(
            "protected_branch",
            "Checkout sync must never target main or master.",
        ),
        _ => SyncError::infrastructure("git_failed", "Git repository operation failed.", true),
    }
}

struct SyncLock {
    path: PathBuf,
}

impl Drop for SyncLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

struct SyncLocks {
    _repo_lock: SyncLock,
    _branch_lock: SyncLock,
}

fn git_path_arg(path: &Path) -> String {
    let raw = path.to_string_lossy();
    #[cfg(windows)]
    {
        let cleaned = if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
            format!(r"\\{rest}")
        } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
            rest.to_owned()
        } else {
            raw.into_owned()
        };
        cleaned.replace('\\', "/")
    }
    #[cfg(not(windows))]
    {
        raw.into_owned()
    }
}

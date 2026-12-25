//! Worktree configuration, git identity and branch/identifier validation.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use crate::worktree::error::WorktreeError;

/// Default project default/base branch (`dev`).
pub const DEFAULT_BRANCH: &str = "dev";
/// Default git executable name resolved through the runner PATH allowlist.
pub const DEFAULT_GIT_PROGRAM: &str = "git";
/// Default git command timeout.
pub const DEFAULT_GIT_TIMEOUT: Duration = Duration::from_secs(120);
/// Default lock acquisition timeout before returning [`WorktreeError::WorktreeLocked`].
pub const DEFAULT_LOCK_TIMEOUT: Duration = Duration::from_secs(30);
/// Default age after which an abandoned lock file is treated as stale and removed.
pub const DEFAULT_LOCK_STALE_AFTER: Duration = Duration::from_mins(15);
/// Prefix of deterministic task branches.
pub const TASK_BRANCH_PREFIX: &str = "atrium/task-";

const MAX_IDENTIFIER_BYTES: usize = 128;
const MAX_BRANCH_BYTES: usize = 200;
const MAX_IDENTITY_BYTES: usize = 256;

/// Git author/committer identity supplied through isolated environment variables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitIdentity {
    /// Author and committer display name.
    pub name: String,
    /// Author and committer email.
    pub email: String,
}

impl Default for GitIdentity {
    fn default() -> Self {
        Self {
            name: "Atrium Worker".to_owned(),
            email: "atrium-worker@atrium.invalid".to_owned(),
        }
    }
}

/// Worker worktree configuration passed to [`crate::worktree::WorktreeService::new`].
#[derive(Debug, Clone)]
pub struct WorktreeConfig {
    /// Existing absolute root directory for per-run task worktrees.
    pub worktree_root: PathBuf,
    /// Existing absolute root directory holding per-project base repository caches/clones.
    pub repo_root: PathBuf,
    /// Project default branch; defaults to [`DEFAULT_BRANCH`] (`dev`) and never `main`/`master`.
    pub default_branch: String,
    /// Git executable name resolved from the command runner's allowlisted PATH directories.
    pub git_program: String,
    /// Wall-clock timeout for each git invocation.
    pub git_timeout: Duration,
    /// Maximum wait for task/branch/repo lock files.
    pub lock_timeout: Duration,
    /// Age after which an orphaned lock file may be removed as stale.
    pub lock_stale_after: Duration,
    /// Git author/committer identity used for commits and merge commits.
    pub identity: GitIdentity,
    /// Optional per-project base repository paths (must resolve inside `repo_root`). When a
    /// project is not mapped, `<repo_root>/{project_id}` is used.
    pub project_repos: BTreeMap<String, PathBuf>,
}

impl WorktreeConfig {
    /// Creates a configuration with `dev` default branch, `git` program and default limits.
    #[must_use]
    pub fn new(worktree_root: impl Into<PathBuf>, repo_root: impl Into<PathBuf>) -> Self {
        Self {
            worktree_root: worktree_root.into(),
            repo_root: repo_root.into(),
            default_branch: DEFAULT_BRANCH.to_owned(),
            git_program: DEFAULT_GIT_PROGRAM.to_owned(),
            git_timeout: DEFAULT_GIT_TIMEOUT,
            lock_timeout: DEFAULT_LOCK_TIMEOUT,
            lock_stale_after: DEFAULT_LOCK_STALE_AFTER,
            identity: GitIdentity::default(),
            project_repos: BTreeMap::new(),
        }
    }

    /// Overrides the configured project default branch.
    #[must_use]
    pub fn with_default_branch(mut self, branch: impl Into<String>) -> Self {
        self.default_branch = branch.into();
        self
    }

    /// Overrides the git executable name.
    #[must_use]
    pub fn with_git_program(mut self, program: impl Into<String>) -> Self {
        self.git_program = program.into();
        self
    }

    /// Overrides the git command timeout.
    #[must_use]
    pub const fn with_git_timeout(mut self, timeout: Duration) -> Self {
        self.git_timeout = timeout;
        self
    }

    /// Overrides the lock acquisition timeout.
    #[must_use]
    pub const fn with_lock_timeout(mut self, timeout: Duration) -> Self {
        self.lock_timeout = timeout;
        self
    }

    /// Overrides the stale lock age.
    #[must_use]
    pub const fn with_lock_stale_after(mut self, stale_after: Duration) -> Self {
        self.lock_stale_after = stale_after;
        self
    }

    /// Overrides the git commit identity.
    #[must_use]
    pub fn with_identity(mut self, identity: GitIdentity) -> Self {
        self.identity = identity;
        self
    }

    /// Maps a project to a base repository path inside `repo_root`.
    #[must_use]
    pub fn with_project_repo(
        mut self,
        project_id: impl Into<String>,
        path: impl Into<PathBuf>,
    ) -> Self {
        self.project_repos.insert(project_id.into(), path.into());
        self
    }
}

/// Returns the deterministic task branch name for a validated task id.
///
/// # Errors
///
/// Returns [`WorktreeError::InvalidIdentifier`] when `task_id` is not a safe path/branch
/// component, or [`WorktreeError::InvalidBranchName`] if the resulting branch name is invalid.
pub fn task_branch_name(task_id: &str) -> Result<String, WorktreeError> {
    validate_identifier("task", task_id)?;
    let branch = format!("{TASK_BRANCH_PREFIX}{task_id}");
    validate_branch_name(&branch)?;
    Ok(branch)
}

/// Validates a git branch name against strict ref-format rules.
///
/// # Errors
///
/// Returns [`WorktreeError::InvalidBranchName`] for empty/overlong names, option-like leading
/// `-`, control characters, whitespace or git-forbidden characters, `..`/`@{`/`//`, empty path
/// components, components starting with `.` or ending with `.lock`, and leading/trailing dots.
pub fn validate_branch_name(branch: &str) -> Result<(), WorktreeError> {
    let invalid = || WorktreeError::InvalidBranchName(branch.to_owned());
    if branch.is_empty()
        || branch.len() > MAX_BRANCH_BYTES
        || branch == "@"
        || branch.starts_with('-')
        || branch.starts_with('/')
        || branch.ends_with('/')
        || branch.ends_with('.')
        || branch.contains("..")
        || branch.contains("@{")
        || branch.contains("//")
        || branch.contains('\0')
    {
        return Err(invalid());
    }
    for character in branch.chars() {
        if character.is_control()
            || matches!(
                character,
                ' ' | '~' | '^' | ':' | '?' | '*' | '[' | '\\' | '\u{7f}'
            )
        {
            return Err(invalid());
        }
    }
    for component in branch.split('/') {
        if component.is_empty()
            || component.starts_with('.')
            || component.ends_with('.')
            || std::path::Path::new(component)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("lock"))
        {
            return Err(invalid());
        }
    }
    Ok(())
}

/// Returns true when `branch` is `main` or `master` (case-insensitive).
#[must_use]
pub fn is_protected_branch(branch: &str) -> bool {
    let short = branch.strip_prefix("refs/heads/").unwrap_or(branch);
    short.eq_ignore_ascii_case("main") || short.eq_ignore_ascii_case("master")
}

pub(crate) fn validate_identifier(kind: &'static str, value: &str) -> Result<(), WorktreeError> {
    let reject = |reason| WorktreeError::InvalidIdentifier { kind, reason };
    if value.is_empty() {
        return Err(reject("value is empty"));
    }
    if value.len() > MAX_IDENTIFIER_BYTES {
        return Err(reject("value is too long"));
    }
    let bytes = value.as_bytes();
    if !bytes[0].is_ascii_alphanumeric() {
        return Err(reject("value must start with an ASCII letter or digit"));
    }
    if !bytes
        .iter()
        .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-' || *byte == b'_')
    {
        return Err(reject(
            "value must contain only ASCII letters, digits, '-' or '_'",
        ));
    }
    if is_windows_reserved_name(value) {
        return Err(reject("value is a reserved device name"));
    }
    Ok(())
}

fn is_windows_reserved_name(value: &str) -> bool {
    let upper = value.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

pub(crate) fn task_id_from_branch(branch: &str) -> Option<&str> {
    let rest = branch.strip_prefix(TASK_BRANCH_PREFIX)?;
    validate_identifier("task", rest).ok()?;
    Some(rest)
}

pub(crate) fn validate_identity(identity: &GitIdentity) -> Result<(), WorktreeError> {
    for (label, value) in [("name", &identity.name), ("email", &identity.email)] {
        if value.trim().is_empty()
            || value.len() > MAX_IDENTITY_BYTES
            || value.chars().any(char::is_control)
            || value.contains('<')
            || value.contains('>')
        {
            return Err(WorktreeError::InvalidConfig(format!(
                "git identity {label} is invalid"
            )));
        }
    }
    Ok(())
}

pub(crate) fn validate_git_program(program: &str) -> Result<(), WorktreeError> {
    if program.is_empty()
        || program.len() > 256
        || program.contains('\0')
        || program.chars().any(char::is_control)
    {
        return Err(WorktreeError::InvalidConfig(
            "git program is invalid".to_owned(),
        ));
    }
    Ok(())
}

pub(crate) fn validate_default_branch_for_config(branch: &str) -> Result<(), WorktreeError> {
    validate_branch_name(branch)?;
    if is_protected_branch(branch) {
        return Err(WorktreeError::ProtectedBranch(branch.to_owned()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_reject_traversal_and_reserved_names() {
        for bad in [
            "", ".", "..", "../x", "a/b", "a\\b", "a b", "-x", "CON", "nul", "a:b",
        ] {
            assert!(
                validate_identifier("task", bad).is_err(),
                "expected rejection for {bad:?}"
            );
        }
        for good in ["P2-03", "task_1", "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01"] {
            assert!(validate_identifier("task", good).is_ok(), "{good}");
        }
        assert_eq!(
            task_branch_name("P2-03").expect("branch"),
            "atrium/task-P2-03"
        );
    }

    #[test]
    fn branch_validation_and_protection() {
        for good in ["dev", "release/1.0", "atrium/task-P2-03", "feature-x"] {
            assert!(validate_branch_name(good).is_ok(), "{good}");
        }
        for bad in [
            "",
            "-x",
            "main..x",
            "a b",
            "a~b",
            "a^b",
            "a:b",
            "a?b",
            "a*b",
            "a[b",
            "a\\b",
            "/dev",
            "dev/",
            "a//b",
            "a/.hidden",
            "a/x.lock",
            "@",
            "x@{y}",
            "dev.",
            "refs/heads/.x",
        ] {
            assert!(validate_branch_name(bad).is_err(), "{bad:?}");
        }
        for protected in [
            "main",
            "master",
            "MAIN",
            "refs/heads/main",
            "refs/heads/Master",
        ] {
            assert!(is_protected_branch(protected), "{protected}");
        }
        assert!(!is_protected_branch("dev"));
        assert!(!is_protected_branch("mainline"));
    }
}

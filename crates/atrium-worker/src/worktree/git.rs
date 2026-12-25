//! Git command wrappers executed through the bounded command runner.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::exec::{CommandResult, CommandRunner, CommandSpec, RunOptions};
use crate::worktree::config::GitIdentity;
use crate::worktree::error::WorktreeError;
use crate::worktree::path::git_path_arg;

/// One parsed `git worktree list --porcelain` entry.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WorktreeEntry {
    pub(crate) path: PathBuf,
    pub(crate) head: Option<String>,
    pub(crate) branch: Option<String>,
    pub(crate) detached: bool,
    pub(crate) bare: bool,
    pub(crate) locked: bool,
    pub(crate) prunable: bool,
}

/// Dirty inspection result including the reason summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DirtyInfo {
    pub(crate) dirty: bool,
    pub(crate) reason: Option<String>,
}

/// Git invocation helper binding the service config to the bounded command runner.
pub(crate) struct GitClient<'a> {
    pub(crate) runner: &'a CommandRunner,
    pub(crate) program: &'a str,
    pub(crate) timeout: Duration,
    pub(crate) identity: &'a GitIdentity,
    pub(crate) hooks_dir: &'a Path,
}

impl GitClient<'_> {
    /// Builds a direct-exec git command spec (never a shell) with isolated config guards.
    fn spec(&self, cwd: &Path, args: &[&str], with_identity: bool) -> CommandSpec {
        let hooks = format!("core.hooksPath={}", git_path_arg(self.hooks_dir));
        let mut full_args: Vec<String> = Vec::with_capacity(args.len() + 26);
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
            ("advice.detachedHead", "false"),
        ] {
            full_args.push("-c".to_owned());
            full_args.push(format!("{key}={value}"));
        }
        full_args.push("-c".to_owned());
        full_args.push(hooks);
        full_args.extend(args.iter().map(|arg| (*arg).to_owned()));

        let mut spec = CommandSpec::direct(self.program.to_owned(), full_args)
            .cwd(cwd)
            .timeout(self.timeout)
            .env("LC_ALL", "C");
        if with_identity {
            spec = spec
                .env("GIT_AUTHOR_NAME", self.identity.name.clone())
                .env("GIT_AUTHOR_EMAIL", self.identity.email.clone())
                .env("GIT_COMMITTER_NAME", self.identity.name.clone())
                .env("GIT_COMMITTER_EMAIL", self.identity.email.clone());
        }
        spec
    }

    /// Runs git and returns the raw bounded result.
    pub(crate) fn run(
        &self,
        cwd: &Path,
        args: &[&str],
        with_identity: bool,
    ) -> Result<CommandResult, WorktreeError> {
        let spec = self.spec(cwd, args, with_identity);
        self.runner
            .run_blocking(&spec, &RunOptions::new())
            .map_err(WorktreeError::from)
    }

    /// Runs git and requires a zero exit status.
    pub(crate) fn run_checked(
        &self,
        cwd: &Path,
        args: &[&str],
        with_identity: bool,
        operation: &'static str,
    ) -> Result<String, WorktreeError> {
        let result = self.run(cwd, args, with_identity)?;
        if result.success() {
            Ok(result.stdout.text.clone())
        } else {
            Err(self.failure(operation, &result))
        }
    }

    pub(crate) fn failure(&self, operation: &'static str, result: &CommandResult) -> WorktreeError {
        WorktreeError::GitFailed {
            operation,
            exit_code: result.exit.code,
            summary: format!("{}: {}", self.program, summarize_result(result)),
        }
    }

    /// Verifies the directory is a git repository (bare or with worktree).
    pub(crate) fn verify_repository(&self, repo: &Path) -> Result<(), WorktreeError> {
        // Git searches ancestors by default. Compare the actual worktree root (or bare
        // Git directory) so an empty project cannot resolve another project's branch.
        let invalid = || WorktreeError::NotGitRepository(repo.to_path_buf());
        let query = |flag| {
            let result = self.run(repo, &["rev-parse", flag], false)?;
            if result.timed_out || result.cancelled {
                return Err(self.failure("rev-parse repository root", &result));
            }
            if !result.success() {
                return Err(invalid());
            }
            Ok(result.stdout.text.trim_end_matches(['\r', '\n']).to_owned())
        };
        let root = match query("--is-bare-repository")?.as_str() {
            "true" => query("--absolute-git-dir")?,
            "false" => query("--show-toplevel")?,
            _ => return Err(invalid()),
        };
        let root = Path::new(&root);
        if !root.is_absolute()
            || root.canonicalize().map_err(|_| invalid())?
                != repo.canonicalize().map_err(|_| invalid())?
        {
            return Err(invalid());
        }
        Ok(())
    }

    /// Returns the commit id of a local branch, or `None` when the branch does not exist.
    pub(crate) fn branch_head(
        &self,
        repo: &Path,
        branch: &str,
    ) -> Result<Option<String>, WorktreeError> {
        let refname = format!("refs/heads/{branch}");
        let exists = self.run(repo, &["show-ref", "--verify", "--quiet", &refname], false)?;
        if exists.success() {
            let spec = format!("{refname}^{{commit}}");
            let output = self.run_checked(
                repo,
                &["rev-parse", "--verify", &spec],
                false,
                "resolve branch",
            )?;
            let commit = output.trim().to_owned();
            validate_commit_oid(&commit)?;
            Ok(Some(commit.to_ascii_lowercase()))
        } else if exists.exit.code == Some(1) && !exists.timed_out && !exists.cancelled {
            Ok(None)
        } else {
            Err(self.failure("show-ref", &exists))
        }
    }

    /// Resolves `HEAD^{commit}` in a worktree.
    pub(crate) fn head_commit(&self, cwd: &Path) -> Result<String, WorktreeError> {
        let output = self.run_checked(
            cwd,
            &["rev-parse", "--verify", "HEAD^{commit}"],
            false,
            "resolve head",
        )?;
        let commit = output.trim().to_owned();
        validate_commit_oid(&commit)?;
        Ok(commit.to_ascii_lowercase())
    }

    /// Returns the checked-out branch, or `None` for detached HEAD.
    pub(crate) fn current_branch(&self, cwd: &Path) -> Result<Option<String>, WorktreeError> {
        let result = self.run(cwd, &["symbolic-ref", "--quiet", "--short", "HEAD"], false)?;
        if result.success() {
            Ok(Some(result.stdout.text.trim().to_owned()))
        } else if result.exit.code == Some(1) && !result.timed_out && !result.cancelled {
            Ok(None)
        } else {
            Err(self.failure("symbolic-ref", &result))
        }
    }

    /// Prunes stale administrative metadata for worktrees whose directories no longer exist.
    pub(crate) fn prune_worktrees(&self, repo: &Path) -> Result<(), WorktreeError> {
        let _ = self.run_checked(repo, &["worktree", "prune"], false, "worktree prune")?;
        Ok(())
    }

    /// Lists all registered worktrees of a repository.
    pub(crate) fn worktree_list(&self, repo: &Path) -> Result<Vec<WorktreeEntry>, WorktreeError> {
        let result = self.run(repo, &["worktree", "list", "--porcelain"], false)?;
        if !result.success() {
            return Err(self.failure("worktree list", &result));
        }
        // A partial record can omit the lock flag or an additional checkout of the task.
        if result.stdout.truncated {
            return Err(WorktreeError::GitFailed {
                operation: "worktree list",
                exit_code: result.exit.code,
                summary: "worktree list was truncated".to_owned(),
            });
        }
        Ok(parse_worktree_list(&result.stdout.text))
    }

    /// Returns true when `ancestor` is an ancestor of `descendant` (or equal).
    pub(crate) fn is_ancestor(
        &self,
        repo: &Path,
        ancestor: &str,
        descendant: &str,
    ) -> Result<bool, WorktreeError> {
        let result = self.run(
            repo,
            &["merge-base", "--is-ancestor", ancestor, descendant],
            false,
        )?;
        if result.success() {
            Ok(true)
        } else if result.exit.code == Some(1) && !result.timed_out && !result.cancelled {
            Ok(false)
        } else {
            Err(self.failure("merge-base --is-ancestor", &result))
        }
    }

    /// Advances a branch ref with a guarded old-value check (never forces).
    pub(crate) fn update_branch_ref(
        &self,
        repo: &Path,
        branch: &str,
        new_head: &str,
        old_head: &str,
    ) -> Result<(), WorktreeError> {
        let refname = format!("refs/heads/{branch}");
        let _ = self.run_checked(
            repo,
            &["update-ref", &refname, new_head, old_head],
            false,
            "update-ref",
        )?;
        Ok(())
    }

    /// Returns parent commit ids of a commit (first element is the commit itself in git output).
    pub(crate) fn commit_parents(
        &self,
        repo: &Path,
        commit: &str,
    ) -> Result<Vec<String>, WorktreeError> {
        let output = self.run_checked(
            repo,
            &["rev-list", "--parents", "-n", "1", commit],
            false,
            "rev-list parents",
        )?;
        let ids: Vec<String> = output.split_whitespace().map(ToOwned::to_owned).collect();
        if ids.is_empty() {
            return Err(WorktreeError::GitFailed {
                operation: "rev-list parents",
                exit_code: Some(0),
                summary: "empty parent list".to_owned(),
            });
        }
        Ok(ids)
    }

    /// Finds the oldest merge commit reachable from `target_head` that merged `task_head`.
    ///
    /// A task branch is merged with `--no-ff`, so the introducing commit is a merge commit with
    /// `task_head` as a parent. Returns `None` when no such merge commit exists in the range
    /// (for example when `task_head` is not reachable from `target_head` or target advanced by
    /// fast-forward).
    pub(crate) fn merge_commit_introducing(
        &self,
        repo: &Path,
        task_head: &str,
        target_head: &str,
    ) -> Result<Option<String>, WorktreeError> {
        let range = format!("{task_head}..{target_head}");
        let output = self.run_checked(
            repo,
            &["rev-list", "--merges", "--parents", "--reverse", &range],
            false,
            "rev-list merge commit",
        )?;
        for line in output.lines() {
            let mut fields = line.split_whitespace();
            let Some(commit) = fields.next() else {
                continue;
            };
            let parents: Vec<&str> = fields.collect();
            if parents.len() >= 2 && parents.contains(&task_head) {
                validate_commit_oid(commit)?;
                return Ok(Some(commit.to_ascii_lowercase()));
            }
        }
        Ok(None)
    }

    /// Stages all changes (including untracked files) in a worktree.
    pub(crate) fn stage_all(&self, worktree: &Path) -> Result<(), WorktreeError> {
        let _ = self.run_checked(worktree, &["add", "-A"], false, "add -A")?;
        Ok(())
    }

    /// Returns true when there are staged changes relative to HEAD.
    pub(crate) fn has_staged_changes(&self, worktree: &Path) -> Result<bool, WorktreeError> {
        let result = self.run(worktree, &["diff", "--cached", "--quiet"], false)?;
        if result.success() {
            Ok(false)
        } else if result.exit.code == Some(1) && !result.timed_out && !result.cancelled {
            Ok(true)
        } else {
            Err(self.failure("diff --cached", &result))
        }
    }

    /// Creates a commit with explicit isolated identity.
    pub(crate) fn commit(&self, worktree: &Path, message: &str) -> Result<String, WorktreeError> {
        let _ = self.run_checked(
            worktree,
            &["commit", "--no-verify", "-m", message],
            true,
            "commit",
        )?;
        self.head_commit(worktree)
    }

    /// Merges `commit` into the current worktree; `no_ff` forbids/favours a merge commit.
    pub(crate) fn merge(
        &self,
        worktree: &Path,
        message: &str,
        commit: &str,
        no_ff: bool,
    ) -> Result<CommandResult, WorktreeError> {
        let args: Vec<&str> = if no_ff {
            vec![
                "merge",
                "--no-ff",
                "--no-edit",
                "--no-verify",
                "-m",
                message,
                commit,
            ]
        } else {
            vec!["merge", "--no-edit", "--no-verify", "-m", message, commit]
        };
        self.run(worktree, &args, true)
    }

    /// Returns the commit id currently pointed at by `HEAD` in a worktree (no validation errors
    /// beyond git failures).
    pub(crate) fn dirty_info_cwd(&self, cwd: &Path) -> Result<DirtyInfo, WorktreeError> {
        self.dirty_info_inner(cwd, None)
    }

    /// Read-only dirty inspection of an external worktree (used to avoid touching or deleting
    /// task worktrees outside the configured root while still reporting dirty state).
    pub(crate) fn dirty_info_external(
        &self,
        repo_cwd: &Path,
        target: &Path,
    ) -> Result<DirtyInfo, WorktreeError> {
        self.dirty_info_inner(repo_cwd, Some(target))
    }

    fn dirty_info_inner(
        &self,
        cwd: &Path,
        target: Option<&Path>,
    ) -> Result<DirtyInfo, WorktreeError> {
        let target_arg = target.map(git_path_arg);
        // Inspecting a checkout we may have to preserve must not refresh its index on disk.
        let mut status_args = vec!["--no-optional-locks"];
        if let Some(arg) = target_arg.as_deref() {
            status_args.push("-C");
            status_args.push(arg);
        }
        status_args.extend(["status", "--porcelain=v1", "-z", "--untracked-files=all"]);
        let status = self.run(cwd, &status_args, false)?;
        if !status.success() {
            return Err(self.failure("status", &status));
        }
        let status_dirty = !status.stdout.text.is_empty();

        let mut gitdir_args: Vec<&str> = Vec::new();
        if let Some(arg) = target_arg.as_deref() {
            gitdir_args.push("-C");
            gitdir_args.push(arg);
        }
        gitdir_args.extend(["rev-parse", "--absolute-git-dir"]);
        let gitdir_result = self.run(cwd, &gitdir_args, false)?;
        if !gitdir_result.success() {
            return Err(self.failure("rev-parse --absolute-git-dir", &gitdir_result));
        }
        let git_dir = PathBuf::from(gitdir_result.stdout.text.trim());
        let marker = marker_operation(&git_dir);
        let dirty = status_dirty || marker.is_some();
        let reason = match (status_dirty, marker) {
            (true, Some(marker)) => Some(format!("uncommitted or untracked changes and {marker}")),
            (true, None) => Some("uncommitted or untracked changes".to_owned()),
            (false, Some(marker)) => Some(marker.to_owned()),
            (false, None) => None,
        };
        Ok(DirtyInfo { dirty, reason })
    }

    /// Returns the absolute git dir of a worktree.
    pub(crate) fn absolute_git_dir(&self, cwd: &Path) -> Result<PathBuf, WorktreeError> {
        let output = self.run_checked(
            cwd,
            &["rev-parse", "--absolute-git-dir"],
            false,
            "rev-parse --absolute-git-dir",
        )?;
        Ok(PathBuf::from(output.trim()))
    }
}

fn marker_operation(git_dir: &Path) -> Option<&'static str> {
    for (marker, label) in [
        ("MERGE_HEAD", "merge in progress"),
        ("rebase-merge", "rebase in progress"),
        ("rebase-apply", "rebase or am in progress"),
        ("REBASE_HEAD", "rebase in progress"),
        ("CHERRY_PICK_HEAD", "cherry-pick in progress"),
        ("REVERT_HEAD", "revert in progress"),
        ("BISECT_LOG", "bisect in progress"),
    ] {
        if git_dir.join(marker).exists() {
            return Some(label);
        }
    }
    None
}

pub(crate) fn summarize_result(result: &CommandResult) -> String {
    if result.timed_out {
        return "timed out".to_owned();
    }
    if result.cancelled {
        return "cancelled".to_owned();
    }
    let stderr = result.stderr.text.trim();
    let stdout = result.stdout.text.trim();
    let raw = if stderr.is_empty() { stdout } else { stderr };
    let line: String = raw
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .take(4)
        .collect::<Vec<_>>()
        .join(" | ");
    if line.is_empty() {
        "command failed".to_owned()
    } else {
        truncate_chars(&line, 600)
    }
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_owned()
    } else {
        let mut shortened: String = text.chars().take(max_chars).collect();
        shortened.push_str("...");
        shortened
    }
}

pub(crate) fn validate_commit_oid(value: &str) -> Result<(), WorktreeError> {
    if (value.len() == 40 || value.len() == 64)
        && value.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        Ok(())
    } else {
        Err(WorktreeError::InvalidCommit(value.to_owned()))
    }
}

pub(crate) fn normalize_commit(value: &str) -> Result<String, WorktreeError> {
    validate_commit_oid(value)?;
    Ok(value.to_ascii_lowercase())
}

pub(crate) fn parse_worktree_list(output: &str) -> Vec<WorktreeEntry> {
    let mut entries = Vec::new();
    let mut current: Option<WorktreeEntry> = None;
    for raw_line in output.lines() {
        let line = raw_line.trim_end_matches('\r');
        if let Some(rest) = line.strip_prefix("worktree ") {
            if let Some(entry) = current.take() {
                entries.push(entry);
            }
            current = Some(WorktreeEntry {
                path: PathBuf::from(rest),
                head: None,
                branch: None,
                detached: false,
                bare: false,
                locked: false,
                prunable: false,
            });
        } else if line.is_empty() {
            if let Some(entry) = current.take() {
                entries.push(entry);
            }
        } else if let Some(rest) = line.strip_prefix("HEAD ") {
            if let Some(entry) = current.as_mut() {
                entry.head = Some(rest.to_owned());
            }
        } else if let Some(rest) = line.strip_prefix("branch ") {
            if let Some(entry) = current.as_mut() {
                entry.branch = Some(rest.strip_prefix("refs/heads/").unwrap_or(rest).to_owned());
            }
        } else if line == "detached" {
            if let Some(entry) = current.as_mut() {
                entry.detached = true;
            }
        } else if line == "bare" {
            if let Some(entry) = current.as_mut() {
                entry.bare = true;
            }
        } else if line == "locked" || line.starts_with("locked ") {
            if let Some(entry) = current.as_mut() {
                entry.locked = true;
            }
        } else if (line == "prunable" || line.starts_with("prunable "))
            && let Some(entry) = current.as_mut()
        {
            entry.prunable = true;
        }
    }
    if let Some(entry) = current.take() {
        entries.push(entry);
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worktree_list_parses_branches_bare_and_flags() {
        let parsed = parse_worktree_list(
            "worktree C:/repo\nHEAD abc\nbranch refs/heads/dev\n\n\
             worktree C:/repo-wt\nHEAD def\nbranch refs/heads/atrium/task-P2-03\nlocked reason\n\n\
             worktree C:/bare\nbare\n",
        );
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].branch.as_deref(), Some("dev"));
        assert_eq!(parsed[1].branch.as_deref(), Some("atrium/task-P2-03"));
        assert!(parsed[1].locked);
        assert!(parsed[2].bare);
    }

    #[test]
    fn oid_validation_accepts_sha1_and_sha256_full_ids() {
        let sha1 = "a".repeat(40);
        let sha256 = "b".repeat(64);
        assert!(validate_commit_oid(&sha1).is_ok());
        assert!(validate_commit_oid(&sha256).is_ok());
        assert!(validate_commit_oid("abc123").is_err());
        assert!(validate_commit_oid(&"z".repeat(40)).is_err());
        assert_eq!(
            normalize_commit(&"A".repeat(40)).expect("upper"),
            "a".repeat(40)
        );
    }
}

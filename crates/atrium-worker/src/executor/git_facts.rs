//! Small read-only git fact queries needed by the P2-06 executor.
//!
//! P2-03's worktree service exposes branch/head inspection, `diff --stat` and commit lists, but not
//! a changed-file list or ancestry check. These helpers run read-only `git diff --name-only -z`
//! and `git merge-base --is-ancestor` through the same P2-04 [`CommandRunner`] with the same
//! isolated git flags (no host config reads/writes, no shell, allowlisted PATH) instead of
//! duplicating worktree mutation/commit/merge logic.

use std::path::Path;
use std::time::Duration;

use crate::exec::{CancelToken, CommandRunner, CommandSpec, OutputCaps, RunOptions};

/// Result of a read-only git fact query.
pub(super) enum GitFactError {
    Cancelled,
    Failed(String),
}

fn git_spec(program: &str, cwd: &Path, timeout: Duration, args: &[&str]) -> CommandSpec {
    let mut full_args: Vec<String> = Vec::with_capacity(args.len() + 24);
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
    ] {
        full_args.push("-c".to_owned());
        full_args.push(format!("{key}={value}"));
    }
    full_args.extend(args.iter().map(|arg| (*arg).to_owned()));
    CommandSpec::direct(program.to_owned(), full_args)
        .cwd(cwd)
        .timeout(timeout)
        .env("LC_ALL", "C")
        .output_caps(OutputCaps::new(512 * 1024, 64 * 1024).with_total_bytes(576 * 1024))
}

fn summarize(text: &str) -> String {
    let line: String = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .take(4)
        .collect::<Vec<_>>()
        .join(" | ");
    if line.is_empty() {
        "git command failed".to_owned()
    } else {
        line.chars().take(600).collect()
    }
}

fn failure_text(result: &crate::exec::CommandResult) -> String {
    if result.timed_out {
        "git command timed out".to_owned()
    } else if result.stderr.text.trim().is_empty() {
        summarize(&result.stdout.text)
    } else {
        summarize(&result.stderr.text)
    }
}

/// Validates a full git object id (40 or 64 hex characters) and lowercases it.
pub(super) fn normalize_oid(value: &str) -> Result<String, GitFactError> {
    let trimmed = value.trim();
    if (trimmed.len() == 40 || trimmed.len() == 64)
        && trimmed.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        Ok(trimmed.to_ascii_lowercase())
    } else {
        Err(GitFactError::Failed(
            "expected a full 40 or 64 character hex commit id".to_owned(),
        ))
    }
}

/// Returns changed file paths between `base` and `head` (NUL-delimited, exact paths).
pub(super) async fn changed_files(
    runner: &CommandRunner,
    program: &str,
    timeout: Duration,
    worktree: &Path,
    base: &str,
    head: &str,
    cancel: &CancelToken,
) -> Result<Vec<String>, GitFactError> {
    let base = normalize_oid(base)?;
    let head = normalize_oid(head)?;
    let spec = git_spec(
        program,
        worktree,
        timeout,
        &["diff", "--name-only", "-z", base.as_str(), head.as_str()],
    );
    let result = runner
        .run(&spec, RunOptions::new().with_cancel(cancel.clone()))
        .await
        .map_err(|error| GitFactError::Failed(error.to_string()))?;
    if result.cancelled || cancel.is_cancelled() {
        return Err(GitFactError::Cancelled);
    }
    if result.timed_out {
        return Err(GitFactError::Failed("git diff timed out".to_owned()));
    }
    if !result.success() {
        return Err(GitFactError::Failed(failure_text(&result)));
    }
    if result.stdout.truncated {
        return Err(GitFactError::Failed(
            "git diff changed-file list exceeded the output cap".to_owned(),
        ));
    }
    Ok(result
        .stdout
        .text
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(ToOwned::to_owned)
        .collect())
}

/// Maximum size of the diff item in the review prompt.
pub(super) const REVIEW_PATCH_BYTES: usize = 32_000;

/// Keep nearby lines in small patches. If the patch overflows the review
/// item, ask Git for the changed lines only before applying the final bound.
/// A single unchanged row in a generated table can exceed the entire budget.
pub(super) async fn diff_patch(
    runner: &CommandRunner,
    program: &str,
    timeout: Duration,
    worktree: &Path,
    base: &str,
    head: &str,
    cancel: &CancelToken,
) -> Result<String, GitFactError> {
    let base = normalize_oid(base)?;
    let head = normalize_oid(head)?;
    let started = std::time::Instant::now();
    let mut context = "--unified=2";
    loop {
        let remaining = timeout.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            return Err(GitFactError::Failed("git diff timed out".to_owned()));
        }
        let spec = git_spec(
            program,
            worktree,
            remaining,
            &[
                "diff",
                "--no-color",
                "--no-ext-diff",
                "--no-textconv",
                context,
                base.as_str(),
                head.as_str(),
            ],
        );
        let result = runner
            .run(&spec, RunOptions::new().with_cancel(cancel.clone()))
            .await
            .map_err(|error| GitFactError::Failed(error.to_string()))?;
        if result.cancelled || cancel.is_cancelled() {
            return Err(GitFactError::Cancelled);
        }
        if !result.success() {
            return Err(GitFactError::Failed(failure_text(&result)));
        }
        if context == "--unified=0"
            || (!result.stdout.truncated && result.stdout.text.len() <= REVIEW_PATCH_BYTES)
        {
            return Ok(result.stdout.text);
        }
        context = "--unified=0";
    }
}

/// Returns true when `ancestor` is an ancestor of (or equal to) `descendant`.
pub(super) async fn is_ancestor(
    runner: &CommandRunner,
    program: &str,
    timeout: Duration,
    repo: &Path,
    ancestor: &str,
    descendant: &str,
    cancel: &CancelToken,
) -> Result<bool, GitFactError> {
    let ancestor = normalize_oid(ancestor)?;
    let descendant = normalize_oid(descendant)?;
    let spec = git_spec(
        program,
        repo,
        timeout,
        &[
            "merge-base",
            "--is-ancestor",
            ancestor.as_str(),
            descendant.as_str(),
        ],
    );
    let result = runner
        .run(&spec, RunOptions::new().with_cancel(cancel.clone()))
        .await
        .map_err(|error| GitFactError::Failed(error.to_string()))?;
    if result.cancelled || cancel.is_cancelled() {
        return Err(GitFactError::Cancelled);
    }
    if result.timed_out {
        return Err(GitFactError::Failed("git merge-base timed out".to_owned()));
    }
    match result.exit.code {
        Some(0) if result.success() => Ok(true),
        Some(1) if !result.success() => Ok(false),
        _ => Err(GitFactError::Failed(failure_text(&result))),
    }
}

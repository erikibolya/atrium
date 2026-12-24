//! `merge_run` executor: policy-approved merge of a verified task branch into the project default
//! branch (`dev`; never `main`/`master`, never force), with conflict-safe reporting and cleanup.

use atrium_contracts::validation::Validate;
use atrium_contracts::worker::{
    CommandResultPayload, GitConflictInfo, MergeRunPayload, MergeRunResult, is_protected_branch,
};
use atrium_core::FailureReason;
use serde_json::json;

use crate::runtime::{CommandContext, CommandExecutionResult};
use crate::worktree::{
    CleanupRequest, MergeToDefaultRequest, WorktreeError, task_branch_name, validate_branch_name,
};

use super::run_task::safe_worktree_message;
use super::{
    ExecEvents, ExecFailure, ExecRedactor, RuntimeProvider, cancelled_result, events_for,
    failure_result, git_facts, succeeded_result,
};

/// Executes one policy-approved `merge_run` command.
#[allow(clippy::too_many_lines)]
pub(super) async fn execute(
    _provider: &RuntimeProvider,
    context: &CommandContext,
    payload: &MergeRunPayload,
) -> CommandExecutionResult {
    let redactor = ExecRedactor::from_context(context);
    let events = events_for(context, &redactor);
    let command = &context.command;
    if context.cancellation.is_cancelled() {
        return cancelled_result(context);
    }
    let project_id = command.project_id.to_string();
    let Some(task_id) = command.task_id.map(|id| id.to_string()) else {
        return invalid_merge_command(
            &events,
            &redactor,
            "invalid_payload",
            "MergeRun command envelope is missing task_id.",
        )
        .await;
    };
    let Some(run_id) = command.run_id.map(|id| id.to_string()) else {
        return invalid_merge_command(
            &events,
            &redactor,
            "invalid_payload",
            "MergeRun command envelope is missing run_id.",
        )
        .await;
    };

    events
        .started(
            "merge_run",
            json!({
                "project_id": project_id,
                "task_id": task_id,
                "run_id": run_id,
                "attempt": command.attempt,
                "task_branch": redactor.text(&payload.task_branch, 200),
                "target_branch": redactor.text(&payload.target_branch, 200),
            }),
        )
        .await;

    if let Err((code, message)) = validate_merge_payload(payload, &task_id, &redactor) {
        let failure = ExecFailure::new(
            FailureReason::ConfigurationFailed,
            code,
            false,
            message,
            &redactor,
        )
        .with_diagnostic("stage", json!("validate"), &redactor);
        events
            .signal("error", "failure", failure.event_fields())
            .await;
        events
            .signal(
                "error",
                "run.finished",
                json!({ "status": "failed", "code": failure.code }),
            )
            .await;
        events.phase("failed").await;
        return CommandExecutionResult {
            status: atrium_contracts::worker::CommandResultStatus::Failed,
            result: None,
            error: Some(failure.to_command_error()),
            usage: None,
            artifacts: Vec::new(),
        };
    }

    let expected_head = payload
        .expected_head_commit
        .as_deref()
        .map(str::trim)
        .map_or_else(String::new, ToOwned::to_owned);
    let target_branch = payload.target_branch.clone();
    let task_branch = payload.task_branch.clone();

    let configured_default = context.services.worktree().config().default_branch.clone();
    if target_branch != configured_default {
        let failure = ExecFailure::new(
            FailureReason::ConfigurationFailed,
            "invalid_merge_target",
            false,
            format!(
                "Merge target {target_branch} does not match the worker configured default branch {configured_default}."
            ),
            &redactor,
        )
        .with_diagnostic("stage", json!("validate"), &redactor);
        return finish_merge_error(
            &events,
            &redactor,
            payload,
            &target_branch,
            &task_branch,
            None,
            failure,
            Some("target_unchanged"),
        )
        .await;
    }

    events.phase("merge").await;
    let target_before = match context
        .services
        .worktree()
        .resolve_base(&project_id, Some(&target_branch))
    {
        Ok(resolved) => resolved,
        Err(error) => {
            let failure = merge_worktree_failure(&error, &redactor, "resolve target");
            return finish_merge_error(
                &events,
                &redactor,
                payload,
                &target_branch,
                &task_branch,
                None,
                failure,
                Some("target_unchanged"),
            )
            .await;
        }
    };
    if context.cancellation.is_cancelled() {
        return cancelled_result(context);
    }

    // Verify the expected base commit is an ancestor of the expected task head when provided.
    if let Some(expected_base) = payload.expected_base_commit.as_deref() {
        let Ok(expected_base) = git_facts::normalize_oid(expected_base) else {
            let failure = ExecFailure::new(
                FailureReason::ConfigurationFailed,
                "invalid_expected_base",
                false,
                "MergeRunPayload expected_base_commit must be a full hex commit id.",
                &redactor,
            )
            .with_diagnostic("stage", json!("validate"), &redactor);
            return finish_merge_error(
                &events,
                &redactor,
                payload,
                &target_branch,
                &task_branch,
                Some(&target_before.commit),
                failure,
                Some("target_unchanged"),
            )
            .await;
        };
        let repo = match context.services.worktree().base_repo_path(&project_id) {
            Ok(repo) => repo,
            Err(error) => {
                let failure = merge_worktree_failure(&error, &redactor, "resolve repository");
                return finish_merge_error(
                    &events,
                    &redactor,
                    payload,
                    &target_branch,
                    &task_branch,
                    Some(&target_before.commit),
                    failure,
                    Some("target_unchanged"),
                )
                .await;
            }
        };
        let git_program = context.services.worktree().config().git_program.clone();
        let git_timeout = context.services.worktree().config().git_timeout;
        let cancel = context.exec_cancel_token();
        let ancestor = git_facts::is_ancestor(
            context.services.runner(),
            &git_program,
            git_timeout,
            &repo,
            &expected_base,
            &expected_head,
            &cancel,
        )
        .await;
        if context.cancellation.is_cancelled() {
            return cancelled_result(context);
        }
        match ancestor {
            Ok(true) => {}
            Ok(false) => {
                let failure = ExecFailure::new(
                    FailureReason::WorktreeFailed,
                    "base_commit_mismatch",
                    false,
                    "Expected base commit is not an ancestor of the task branch head.",
                    &redactor,
                )
                .with_diagnostic("stage", json!("validate"), &redactor);
                return finish_merge_error(
                    &events,
                    &redactor,
                    payload,
                    &target_branch,
                    &task_branch,
                    Some(&target_before.commit),
                    failure,
                    Some("target_unchanged"),
                )
                .await;
            }
            Err(git_facts::GitFactError::Cancelled) => return cancelled_result(context),
            Err(git_facts::GitFactError::Failed(message)) => {
                let failure = ExecFailure::new(
                    FailureReason::WorktreeFailed,
                    "worktree_failed",
                    false,
                    format!("Could not verify expected base commit: {message}"),
                    &redactor,
                )
                .with_diagnostic("stage", json!("validate"), &redactor);
                return finish_merge_error(
                    &events,
                    &redactor,
                    payload,
                    &target_branch,
                    &task_branch,
                    Some(&target_before.commit),
                    failure,
                    Some("target_unchanged"),
                )
                .await;
            }
        }
    }

    if context.cancellation.is_cancelled() {
        return cancelled_result(context);
    }
    // The ordinary queue may merge concurrent independent changes. Prepared
    // commits have only been verified against one exact base. The worktree
    // service checks the target under its locks, after recognizing a replay.
    let expected_target = if payload.require_verified_base {
        payload
            .expected_base_commit
            .as_deref()
            .expect("validated verified base")
    } else {
        &target_before.commit
    };
    events
        .signal(
            "info",
            "merge.started",
            json!({
                "task_branch": redactor.text(&task_branch, 200),
                "target_branch": redactor.text(&target_branch, 200),
                "expected_head": expected_head,
                "expected_target_head": expected_target,
            }),
        )
        .await;
    let commit_message = format!(
        "atrium: merge {task_branch} into {target_branch} (task {task_id} attempt {})",
        payload.run_attempt
    );
    let request = MergeToDefaultRequest::new(&project_id, &task_id, &expected_head, &target_branch)
        .with_expected_target_head(expected_target)
        .with_commit_message(commit_message);

    // The merge operation itself is synchronous and conflict-aborting. Cancellation is checked
    // immediately before starting and immediately after; a merge completed just before lease loss
    // remains idempotent (a retry observes `already_merged`).
    let merge_result = context.services.worktree().merge_to_default(&request);
    if context.cancellation.is_cancelled() {
        return cancelled_result(context);
    }
    match merge_result {
        Ok(outcome) => {
            events
                .signal(
                    "info",
                    "merge.finished",
                    json!({
                        "merged": true,
                        "already_merged": outcome.already_merged,
                        "merge_commit": outcome.merge_commit,
                        "target_head": outcome.target_head,
                        "task_head": outcome.task_head,
                        "target_branch": redactor.text(&outcome.target_branch, 200),
                        "task_branch": redactor.text(&outcome.task_branch, 200),
                    }),
                )
                .await;
            events.progress(0.8, "merge completed").await;
            if context.cancellation.is_cancelled() {
                return cancelled_result(context);
            }
            events.phase("cleanup").await;
            let cleanup_request =
                CleanupRequest::new(&project_id, &task_id).with_delete_branch(true);
            match context.services.worktree().cleanup(&cleanup_request) {
                Ok(cleanup) => {
                    let preserved: Vec<_> = cleanup
                        .preserved_dirty
                        .iter()
                        .chain(cleanup.preserved_other.iter())
                        .cloned()
                        .collect();
                    let target_cleanups = context.services.cleanup_preserved_targets(&preserved);
                    events
                        .signal(
                            "info",
                            "cleanup",
                            json!({
                                "removed_worktrees": cleanup.removed_worktrees.len(),
                                "preserved_dirty": cleanup.preserved_dirty.len(),
                                "preserved_outside_root": cleanup.preserved_outside_root.len(),
                                "preserved_other": cleanup.preserved_other.len(),
                                "removed_branch": cleanup.removed_branch,
                                "branch_present": cleanup.branch_present,
                                "build_targets_removed": target_cleanups
                                    .iter()
                                    .filter(|cleanup| cleanup.status == crate::cleanup::TargetCleanupStatus::Removed)
                                    .count(),
                                "scope": "task",
                            }),
                        )
                        .await;
                    let post_status = if outcome.already_merged {
                        "already_merged"
                    } else {
                        "merged"
                    };
                    let result = MergeRunResult {
                        target_branch,
                        task_branch: Some(task_branch),
                        merge_commit: Some(outcome.merge_commit),
                        target_head: Some(outcome.target_head),
                        merged: true,
                        conflict: None,
                        failure_reason: None,
                        failure: None,
                        post_merge_status: Some(post_status.to_owned()),
                    };
                    events
                        .signal(
                            "info",
                            "run.finished",
                            json!({ "status": "succeeded", "post_merge_status": post_status }),
                        )
                        .await;
                    events.phase("completed").await;
                    events.progress(1.0, "merge completed").await;
                    succeeded_result(CommandResultPayload::MergeRun(result), None)
                }
                Err(error) => {
                    let task_dir = context
                        .services
                        .worktree()
                        .worktree_root()
                        .join(&project_id)
                        .join(format!("task-{task_id}"));
                    if let Ok(entries) = std::fs::read_dir(&task_dir) {
                        let preserved: Vec<_> = entries
                            .filter_map(Result::ok)
                            .map(|entry| entry.path())
                            .filter(|path| {
                                path.file_name().and_then(|name| name.to_str()).is_some_and(
                                    |name| {
                                        name.starts_with("run-")
                                            || name.starts_with("preserved-run-")
                                    },
                                )
                            })
                            .collect();
                        let _ = context.services.cleanup_preserved_targets(&preserved);
                    }
                    let failure = ExecFailure::new(
                        FailureReason::WorktreeFailed,
                        "worktree_cleanup_failed",
                        false,
                        format!(
                            "Merge succeeded but task worktree cleanup failed: {}",
                            safe_worktree_message(&error, "cleanup")
                        ),
                        &redactor,
                    )
                    .with_diagnostic("stage", json!("cleanup"), &redactor)
                    .with_diagnostic(
                        "worktree_error_kind",
                        json!(merge_worktree_error_kind(&error)),
                        &redactor,
                    );
                    let result = MergeRunResult {
                        target_branch,
                        task_branch: Some(task_branch),
                        merge_commit: Some(outcome.merge_commit),
                        target_head: Some(outcome.target_head),
                        merged: true,
                        conflict: None,
                        failure_reason: Some("worktree_cleanup_failed".to_owned()),
                        failure: Some(failure.to_command_error()),
                        post_merge_status: Some("merged_cleanup_failed".to_owned()),
                    };
                    events
                        .signal("error", "failure", failure.event_fields())
                        .await;
                    events
                        .signal(
                            "error",
                            "run.finished",
                            json!({ "status": "failed", "code": failure.code }),
                        )
                        .await;
                    events.phase("failed").await;
                    failure_result(CommandResultPayload::MergeRun(result), &failure, None)
                }
            }
        }
        Err(error) => {
            if context.cancellation.is_cancelled() {
                return cancelled_result(context);
            }
            let failure = merge_worktree_failure(&error, &redactor, "merge");
            let conflict = match &error {
                WorktreeError::WorktreeConflict { summary, .. } => Some(GitConflictInfo {
                    paths: Vec::new(),
                    message: Some(redactor.text(summary, 1000)),
                }),
                _ => None,
            };
            let failure_reason = merge_failure_reason(&error);
            let post_status = "target_unchanged";
            events
                .signal(
                    "error",
                    "merge.finished",
                    json!({
                        "merged": false,
                        "failure_reason": failure_reason,
                        "code": failure.code,
                        "message": failure.message,
                    }),
                )
                .await;
            let result = MergeRunResult {
                target_branch,
                task_branch: Some(task_branch),
                merge_commit: None,
                target_head: Some(target_before.commit),
                merged: false,
                conflict,
                failure_reason: Some(failure_reason.to_owned()),
                failure: Some(failure.to_command_error()),
                post_merge_status: Some(post_status.to_owned()),
            };
            events
                .signal("error", "failure", failure.event_fields())
                .await;
            events
                .signal(
                    "error",
                    "run.finished",
                    json!({ "status": "failed", "code": failure.code }),
                )
                .await;
            events.phase("failed").await;
            failure_result(CommandResultPayload::MergeRun(result), &failure, None)
        }
    }
}

async fn invalid_merge_command(
    events: &ExecEvents,
    redactor: &ExecRedactor,
    code: &str,
    message: &str,
) -> CommandExecutionResult {
    let failure = ExecFailure::new(
        FailureReason::ConfigurationFailed,
        code,
        false,
        message,
        redactor,
    );
    events
        .signal("error", "failure", failure.event_fields())
        .await;
    events.phase("failed").await;
    CommandExecutionResult {
        status: atrium_contracts::worker::CommandResultStatus::Failed,
        result: None,
        error: Some(failure.to_command_error()),
        usage: None,
        artifacts: Vec::new(),
    }
}

fn validate_merge_payload(
    payload: &MergeRunPayload,
    task_id: &str,
    redactor: &ExecRedactor,
) -> Result<(), (&'static str, String)> {
    if is_protected_branch(&payload.target_branch)
        || is_protected_branch(&payload.project.default_branch)
    {
        return Err((
            "protected_branch",
            "Merge target must never be main or master.".to_owned(),
        ));
    }
    if is_protected_branch(&payload.task_branch) {
        return Err((
            "protected_branch",
            "Task branch must never be main or master.".to_owned(),
        ));
    }
    if payload.target_branch != payload.project.default_branch {
        return Err((
            "invalid_merge_target",
            "Merge target must equal the project default branch.".to_owned(),
        ));
    }
    if payload.task_branch == payload.target_branch {
        return Err((
            "invalid_merge_target",
            "Task branch must differ from the merge target.".to_owned(),
        ));
    }
    if validate_branch_name(&payload.task_branch).is_err()
        || validate_branch_name(&payload.target_branch).is_err()
    {
        return Err((
            "invalid_merge_payload",
            "Merge branch names are invalid.".to_owned(),
        ));
    }
    if payload.expected_head_commit.is_none() {
        return Err((
            "missing_expected_head",
            "MergeRunPayload requires expected_head_commit.".to_owned(),
        ));
    }
    if let Some(expected_head) = payload.expected_head_commit.as_deref()
        && git_facts::normalize_oid(expected_head).is_err()
    {
        return Err((
            "invalid_expected_head",
            "expected_head_commit must be a full hex commit id.".to_owned(),
        ));
    }
    if let Some(expected_base) = payload.expected_base_commit.as_deref()
        && git_facts::normalize_oid(expected_base).is_err()
    {
        return Err((
            "invalid_expected_base",
            "expected_base_commit must be a full hex commit id.".to_owned(),
        ));
    }
    let expected_branch = task_branch_name(task_id).map_err(|_| {
        (
            "invalid_task_id",
            "Task id cannot be used for a deterministic task branch.".to_owned(),
        )
    })?;
    if payload.task_branch != expected_branch {
        return Err((
            "task_branch_mismatch",
            format!("Task branch must equal the deterministic task branch {expected_branch}."),
        ));
    }
    if let Err(issues) = payload.validate() {
        let _ = redactor;
        return Err((
            "invalid_merge_payload",
            format!(
                "MergeRunPayload failed validation ({} issues).",
                issues.len()
            ),
        ));
    }
    Ok(())
}

fn merge_worktree_error_kind(error: &WorktreeError) -> &'static str {
    match error {
        WorktreeError::WorktreeConflict { .. } => "worktree_conflict",
        WorktreeError::WorktreeDirty { .. } => "worktree_dirty",
        WorktreeError::WorktreeLocked { .. } => "worktree_locked",
        WorktreeError::BranchHeadMismatch { .. } => "branch_head_mismatch",
        WorktreeError::TargetHeadMismatch { .. } => "target_head_mismatch",
        WorktreeError::ProtectedBranch(_) => "protected_branch",
        WorktreeError::ForceNotAllowed => "force_not_allowed",
        WorktreeError::TargetBranchMismatch { .. } => "target_branch_mismatch",
        WorktreeError::TaskBranchMissing { .. } => "task_branch_missing",
        WorktreeError::BaseRefMissing { .. } => "base_ref_missing",
        WorktreeError::RepoMissing { .. } => "repo_missing",
        WorktreeError::NotGitRepository(_) => "not_git_repository",
        WorktreeError::PathEscape(_) => "path_escape",
        WorktreeError::PathOccupied(_) => "path_occupied",
        WorktreeError::WorktreeOutsideRoot(_) => "worktree_outside_root",
        WorktreeError::TargetBranchCheckedOut(_) => "target_branch_checked_out",
        WorktreeError::WorktreeMissing(_) => "worktree_missing",
        WorktreeError::NotWorktree(_) => "not_worktree",
        WorktreeError::InvalidCommit(_) => "invalid_commit",
        WorktreeError::InvalidMessage(_) => "invalid_message",
        WorktreeError::InvalidConfig(_) => "invalid_config",
        WorktreeError::InvalidIdentifier { .. } => "invalid_identifier",
        WorktreeError::InvalidBranchName(_) => "invalid_branch_name",
        WorktreeError::BranchMismatch { .. } => "branch_mismatch",
        WorktreeError::GitFailed { .. } => "git_failed",
        WorktreeError::Io { .. } => "io",
        WorktreeError::Exec(_) => "exec",
    }
}

fn merge_failure_reason(error: &WorktreeError) -> &'static str {
    match error {
        WorktreeError::WorktreeConflict { .. } => "merge_conflict",
        WorktreeError::WorktreeDirty { .. } => "worktree_dirty",
        WorktreeError::WorktreeLocked { .. } => "worktree_locked",
        WorktreeError::BranchHeadMismatch { .. } => "expected_head_mismatch",
        WorktreeError::TargetHeadMismatch { .. } => "target_head_mismatch",
        WorktreeError::ProtectedBranch(_) => "protected_branch",
        WorktreeError::ForceNotAllowed => "force_not_allowed",
        WorktreeError::TargetBranchMismatch { .. } => "invalid_merge_target",
        WorktreeError::TaskBranchMissing { .. } => "task_branch_missing",
        WorktreeError::BaseRefMissing { .. } => "base_ref_missing",
        WorktreeError::RepoMissing { .. } => "repo_missing",
        WorktreeError::NotGitRepository(_) => "not_git_repository",
        _ => "worktree_failed",
    }
}

fn merge_worktree_failure(
    error: &WorktreeError,
    redactor: &ExecRedactor,
    stage: &str,
) -> ExecFailure {
    let (code, reason, retryable) = match error {
        WorktreeError::WorktreeConflict { .. } => {
            ("merge_conflict", FailureReason::WorktreeFailed, false)
        }
        WorktreeError::BranchHeadMismatch { .. } => (
            "expected_head_mismatch",
            FailureReason::WorktreeFailed,
            false,
        ),
        WorktreeError::TargetHeadMismatch { .. } => {
            ("target_head_mismatch", FailureReason::WorktreeFailed, false)
        }
        WorktreeError::ProtectedBranch(_) => (
            "protected_branch",
            FailureReason::ConfigurationFailed,
            false,
        ),
        WorktreeError::ForceNotAllowed => (
            "force_not_allowed",
            FailureReason::ConfigurationFailed,
            false,
        ),
        WorktreeError::TargetBranchMismatch { .. } => (
            "invalid_merge_target",
            FailureReason::ConfigurationFailed,
            false,
        ),
        WorktreeError::WorktreeLocked { .. } => {
            ("worktree_locked", FailureReason::WorktreeFailed, true)
        }
        WorktreeError::WorktreeDirty { .. } => {
            ("worktree_dirty", FailureReason::WorktreeFailed, false)
        }
        WorktreeError::TaskBranchMissing { .. } => {
            ("task_branch_missing", FailureReason::WorktreeFailed, false)
        }
        _ => ("worktree_failed", FailureReason::WorktreeFailed, false),
    };
    let message = format!(
        "Worktree {stage} failed: {}",
        safe_worktree_message(error, stage)
    );
    ExecFailure::new(reason, code, retryable, message, redactor)
        .with_feedback(None)
        .with_diagnostic("stage", json!(stage), redactor)
        .with_diagnostic(
            "worktree_error_kind",
            json!(merge_worktree_error_kind(error)),
            redactor,
        )
}

#[allow(clippy::too_many_arguments)]
async fn finish_merge_error(
    events: &ExecEvents,
    redactor: &ExecRedactor,
    payload: &MergeRunPayload,
    target_branch: &str,
    task_branch: &str,
    target_head: Option<&str>,
    failure: ExecFailure,
    post_merge_status: Option<&str>,
) -> CommandExecutionResult {
    let _ = redactor;
    let result = MergeRunResult {
        target_branch: target_branch.to_owned(),
        task_branch: Some(task_branch.to_owned()),
        merge_commit: None,
        target_head: target_head.map(ToOwned::to_owned),
        merged: false,
        conflict: None,
        failure_reason: Some(failure.code.clone()),
        failure: Some(failure.to_command_error()),
        post_merge_status: post_merge_status.map(ToOwned::to_owned),
    };
    let _ = payload;
    // Validate the result shape; if the payload had an invalid branch we already returned early.
    events
        .signal("error", "failure", failure.event_fields())
        .await;
    events
        .signal(
            "error",
            "run.finished",
            json!({ "status": "failed", "code": failure.code }),
        )
        .await;
    events.phase("failed").await;
    failure_result(CommandResultPayload::MergeRun(result), &failure, None)
}

//! `run_task` executor: worktree prepare -> agent -> commit/dirty check -> verify -> reviewer ->
//! cleanup -> typed result.
#![allow(clippy::too_many_arguments, clippy::result_large_err)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use atrium_contracts::common::{Metadata, TokenUsage};
use atrium_contracts::domain::{ReviewVerdict, TaskKind as WireTaskKind};
use atrium_contracts::validation::Validate;
use atrium_contracts::worker::{
    AgentRunStats, CommandResultPayload, CommitSummary as WireCommitSummary, ReviewerOutcome,
    RunTaskPayload, RunTaskResult, VerifyEvidence, is_protected_branch,
};
use atrium_core::FailureReason;
use atrium_core::prompt::{
    EvidenceItem, EvidenceKind, PromptCaps, insert_reviewer_evidence_with_redaction,
};
use serde_json::json;

use crate::exec::{CommandSpec, OutputCaps, RunOptions};
use crate::opencode::SessionStats;
use crate::proof::{HttpProofRoundUploader, ProofRoundUploader};
use crate::runtime::{CommandContext, CommandExecutionResult};
use crate::worktree::{
    CleanupRequest, PrepareRequest, PreparedWorktree, WorktreeError, task_branch_name,
    validate_branch_name,
};

use super::session::{SessionFailure, SessionRequest, SessionSuccess, run_prompt_session};
use super::{
    AttachmentFetcher, ExecEvents, ExecFailure, ExecRedactor, RuntimeProvider, cancelled_result,
    create_runtime, events_for, failure_result, git_facts, open_code_failure, prepare_run_dir,
    remove_run_dir, succeeded_result,
};

const MAX_FINDINGS_DIAGNOSTIC: usize = 200;
const VERIFY_TRUNCATION_MARKER: &str = "\n[truncated]";

struct RunIdentity {
    project_id: String,
    task_id: String,
    run_id: String,
    branch: String,
    base_branch: String,
}

#[derive(Default)]
struct RunTaskResultBuilder {
    branch_name: Option<String>,
    base_branch: Option<String>,
    base_commit: Option<String>,
    head_commit: Option<String>,
    commits: Vec<WireCommitSummary>,
    changed_files: Vec<String>,
    diff_stat: Option<String>,
    diff_summary: Option<String>,
    verify: Option<VerifyEvidence>,
    agent: Option<AgentRunStats>,
    reviewer: Option<ReviewerOutcome>,
    failure: Option<atrium_contracts::worker::RunTaskFailure>,
    dirty_tree: bool,
    summary: Option<String>,
    audit_report: Option<atrium_contracts::audit_tasks::AuditReportPayload>,
    orchestrator_plan: Option<atrium_contracts::orchestrator::OrchestratorPlanPayload>,
    artifacts: Vec<atrium_contracts::worker::WorkerArtifactRef>,
}

impl RunTaskResultBuilder {
    fn build(&self) -> RunTaskResult {
        RunTaskResult {
            branch_name: self.branch_name.clone(),
            base_branch: self.base_branch.clone(),
            base_commit: self.base_commit.clone(),
            head_commit: self.head_commit.clone(),
            commits: self.commits.clone(),
            changed_files: self.changed_files.clone(),
            diff_stat: self.diff_stat.clone(),
            diff_summary: self.diff_summary.clone(),
            verify: self.verify.clone(),
            agent: self.agent.clone(),
            reviewer: self.reviewer.clone(),
            failure: self.failure.clone(),
            dirty_tree: self.dirty_tree,
            summary: self.summary.clone(),
            audit_report: self.audit_report.clone(),
            orchestrator_plan: self.orchestrator_plan.clone(),
            artifacts: self.artifacts.clone(),
        }
    }
}

/// Executes one `run_task` command.
#[allow(clippy::too_many_lines)]
pub(super) async fn execute(
    provider: &RuntimeProvider,
    proof_uploader: Option<Arc<dyn ProofRoundUploader>>,
    attachment_fetcher: Option<Arc<dyn AttachmentFetcher>>,
    context: &CommandContext,
    payload: &RunTaskPayload,
) -> CommandExecutionResult {
    let redactor = ExecRedactor::from_context(context);
    let events = events_for(context, &redactor);
    let command = &context.command;
    if context.cancellation.is_cancelled() {
        return cancelled_result(context);
    }
    let project_id = command.project_id.to_string();
    let Some(task_id) = command.task_id.map(|id| id.to_string()) else {
        return missing_identity_failure(context, &events, &redactor, "task_id");
    };
    let Some(run_id) = command.run_id.map(|id| id.to_string()) else {
        return missing_identity_failure(context, &events, &redactor, "run_id");
    };

    events
        .started(
            "run_task",
            json!({
                "project_id": project_id,
                "task_id": task_id,
                "run_id": run_id,
                "attempt": command.attempt,
                "task_kind": payload.task.kind.as_str(),
                "branch": redactor.text(&payload.worktree.branch, 200),
                "base_branch": redactor.text(&payload.project.default_branch, 200),
            }),
        )
        .await;

    let mut acc = RunTaskResultBuilder::default();
    let identity = RunIdentity {
        project_id,
        task_id: task_id.clone(),
        run_id: run_id.clone(),
        branch: payload.worktree.branch.clone(),
        base_branch: payload.project.default_branch.clone(),
    };

    // 1. Validate payload and branch safety guards before touching any repository state.
    if let Err(failure) = validate_payload(payload, &task_id, &redactor) {
        events.phase("validate").await;
        return finish_failure(
            context, &events, &redactor, &identity, acc, failure, None, None, false,
        )
        .await;
    }
    acc.branch_name = Some(identity.branch.clone());
    acc.base_branch = Some(identity.base_branch.clone());

    let is_audit = payload.task.kind == WireTaskKind::Audit;
    let is_orchestrator = super::orchestrator::is_orchestrator(payload);
    let is_read_only = super::orchestrator::is_read_only(payload);

    // Missing verify configuration blocks immediately without running the agent or consuming an
    // attempt (typed configuration failure; see module docs).
    if !is_read_only
        && payload
            .project
            .verify_command
            .as_deref()
            .is_none_or(|command| command.trim().is_empty())
    {
        let failure = ExecFailure::new(
            FailureReason::ConfigurationFailed,
            "verify_command_missing",
            false,
            "Project verify_command is missing or empty; configure it before running this task.",
            &redactor,
        )
        .with_diagnostic("stage", json!("verify"), &redactor);
        return finish_failure(
            context, &events, &redactor, &identity, acc, failure, None, None, false,
        )
        .await;
    }

    events.phase("worktree_prepare").await;
    let prepare_request =
        PrepareRequest::new(&identity.project_id, &identity.task_id, &identity.run_id)
            .with_default_branch(identity.base_branch.clone())
            .with_dirty_recovery(true);
    let prepared = match context.services.worktree().prepare(&prepare_request) {
        Ok(prepared) => prepared,
        Err(error) => {
            let failure = worktree_failure(&error, &redactor, "prepare");
            return finish_failure(
                context, &events, &redactor, &identity, acc, failure, None, None, false,
            )
            .await;
        }
    };
    let _active_worktree_guard = context.services.active_worktrees().register(&prepared.path);
    if context.cancellation.is_cancelled() {
        return cancelled_result(context);
    }
    acc.base_branch = Some(prepared.base_branch.clone());
    acc.base_commit = Some(prepared.base_commit.clone());
    acc.head_commit = Some(prepared.head_commit.clone());
    acc.branch_name = Some(prepared.branch.clone());
    events
        .signal(
            "info",
            "worktree.prepared",
            json!({
                "branch": redactor.text(&prepared.branch, 200),
                "base_branch": redactor.text(&prepared.base_branch, 200),
                "base_commit": prepared.base_commit,
                "head_commit": prepared.head_commit,
                "reused": prepared.reused,
                "synced": prepared.synced,
                "sync_conflict": prepared.sync_conflict.is_some(),
            }),
        )
        .await;
    events.progress(0.15, "worktree prepared").await;

    if let Err(failure) = super::orchestrator::stage_attachments(
        attachment_fetcher.as_ref(),
        payload,
        &identity.task_id,
        &prepared.path,
        &redactor,
    )
    .await
    {
        return finish_failure(
            context,
            &events,
            &redactor,
            &identity,
            acc,
            failure,
            None,
            Some(&prepared),
            true,
        )
        .await;
    }

    // 2. Agent session with the server-rendered prompt.
    events.phase("agent").await;
    let agent_usage = match run_agent_phase(
        provider, context, payload, &prepared, &identity, &redactor, &mut acc,
    )
    .await
    {
        AgentPhase::Success(usage, summary) => (usage, summary),
        AgentPhase::Cancelled => return cancelled_result(context),
        AgentPhase::Failed {
            failure,
            usage,
            summary,
        } => {
            acc.summary = summary;
            return finish_failure(
                context,
                &events,
                &redactor,
                &identity,
                acc,
                failure,
                usage,
                Some(&prepared),
                true,
            )
            .await;
        }
    };
    let (agent_usage, agent_summary) = agent_usage;
    if context.cancellation.is_cancelled() {
        return cancelled_result(context);
    }
    events.progress(0.45, "agent finished").await;

    // 2b. Read-only orchestrator planning path (Aria goal split).
    if is_orchestrator {
        return finish_orchestrator(
            context,
            &events,
            &redactor,
            &identity,
            acc,
            &prepared,
            agent_usage,
            &agent_summary,
        )
        .await;
    }

    // 2c. Read-only audit path: never commit, verify or review.
    if is_audit {
        return finish_audit(
            context,
            &events,
            &redactor,
            &identity,
            acc,
            &prepared,
            agent_usage,
            &agent_summary,
        )
        .await;
    }

    // 3. Commit builder changes and require a clean tree.
    events.phase("commit").await;
    let commit_message = task_commit_message(payload, &identity.task_id, &redactor);
    let committed_head = match context
        .services
        .worktree()
        .commit_all(&prepared.path, &commit_message)
    {
        Ok(head) => head,
        Err(error) => {
            let mut failure = dirty_tree_failure(
                format!(
                    "Worker could not commit agent changes: {}",
                    safe_worktree_message(&error, "commit")
                ),
                &redactor,
            )
            .with_diagnostic("stage", json!("commit"), &redactor)
            .with_diagnostic(
                "worktree_error_kind",
                json!(worktree_error_kind(&error)),
                &redactor,
            );
            if let Ok(status) = context.services.worktree().inspect(&prepared.path) {
                acc.head_commit = Some(status.head_commit);
                acc.dirty_tree = status.dirty;
                if let Some(reason) = status.dirty_reason {
                    failure = failure.with_diagnostic(
                        "dirty_reason",
                        json!(redactor.text(&reason, 500)),
                        &redactor,
                    );
                }
            } else {
                acc.dirty_tree = true;
            }
            return finish_failure(
                context,
                &events,
                &redactor,
                &identity,
                acc,
                failure,
                Some(agent_usage),
                Some(&prepared),
                true,
            )
            .await;
        }
    };
    if context.cancellation.is_cancelled() {
        return cancelled_result(context);
    }
    match context.services.worktree().is_dirty(&prepared.path) {
        Ok(false) => {}
        Ok(true) => {
            let mut failure = dirty_tree_failure(
                "Worktree has uncommitted or untracked leftover files after commit.",
                &redactor,
            )
            .with_diagnostic("stage", json!("commit"), &redactor);
            acc.dirty_tree = true;
            if let Ok(status) = context.services.worktree().inspect(&prepared.path) {
                acc.head_commit = Some(status.head_commit);
                if let Some(reason) = status.dirty_reason {
                    failure = failure.with_diagnostic(
                        "dirty_reason",
                        json!(redactor.text(&reason, 500)),
                        &redactor,
                    );
                }
            }
            return finish_failure(
                context,
                &events,
                &redactor,
                &identity,
                acc,
                failure,
                Some(agent_usage),
                Some(&prepared),
                true,
            )
            .await;
        }
        Err(error) => {
            let failure = worktree_failure(&error, &redactor, "inspect");
            return finish_failure(
                context,
                &events,
                &redactor,
                &identity,
                acc,
                failure,
                Some(agent_usage),
                Some(&prepared),
                true,
            )
            .await;
        }
    }
    let head_commit = match context.services.worktree().head_commit(&prepared.path) {
        Ok(head) => head,
        Err(error) => {
            let failure = worktree_failure(&error, &redactor, "inspect");
            return finish_failure(
                context,
                &events,
                &redactor,
                &identity,
                acc,
                failure,
                Some(agent_usage),
                Some(&prepared),
                true,
            )
            .await;
        }
    };
    let branch = match context.services.worktree().current_branch(&prepared.path) {
        Ok(branch) => branch,
        Err(error) => {
            let failure = worktree_failure(&error, &redactor, "inspect");
            return finish_failure(
                context,
                &events,
                &redactor,
                &identity,
                acc,
                failure,
                Some(agent_usage),
                Some(&prepared),
                true,
            )
            .await;
        }
    };
    if branch.as_deref() != Some(prepared.branch.as_str()) {
        let failure = ExecFailure::new(
            FailureReason::WorktreeFailed,
            "worktree_failed",
            false,
            format!(
                "Worktree branch changed unexpectedly (expected {}, got {}).",
                prepared.branch,
                branch.as_deref().unwrap_or("detached HEAD")
            ),
            &redactor,
        )
        .with_diagnostic("stage", json!("commit"), &redactor);
        return finish_failure(
            context,
            &events,
            &redactor,
            &identity,
            acc,
            failure,
            Some(agent_usage),
            Some(&prepared),
            true,
        )
        .await;
    }
    acc.head_commit = Some(head_commit.clone());
    let commit_subject = commit_message
        .lines()
        .next()
        .map_or_else(String::new, |line| redactor.text(line, 200));
    events
        .signal(
            "info",
            "commit",
            json!({
                "committed": committed_head.is_some(),
                "commit_sha": committed_head,
                "branch": redactor.text(&prepared.branch, 200),
                "subject": commit_subject,
            }),
        )
        .await;

    // Capture commit list, changed files and bounded diff evidence.
    let commits_raw = match context
        .services
        .worktree()
        .commit_list(&prepared.path, &prepared.base_commit)
    {
        Ok(commits) => commits,
        Err(error) => {
            let failure = worktree_failure(&error, &redactor, "inspect commits");
            return finish_failure(
                context,
                &events,
                &redactor,
                &identity,
                acc,
                failure,
                Some(agent_usage),
                Some(&prepared),
                true,
            )
            .await;
        }
    };
    acc.commits = commits_raw
        .iter()
        .take(1000)
        .map(|commit| WireCommitSummary {
            sha: commit.commit.clone(),
            subject: redactor.text(&commit.subject, 2000),
        })
        .collect();
    let diff_stat_raw = match context
        .services
        .worktree()
        .diff_stat(&prepared.path, &prepared.base_commit)
    {
        Ok(stat) => stat,
        Err(error) => {
            let failure = worktree_failure(&error, &redactor, "diff stat");
            return finish_failure(
                context,
                &events,
                &redactor,
                &identity,
                acc,
                failure,
                Some(agent_usage),
                Some(&prepared),
                true,
            )
            .await;
        }
    };
    let diff_stat = redactor.text(diff_stat_raw.trim(), 4000);
    acc.diff_stat = (!diff_stat.is_empty()).then_some(diff_stat.clone());
    let git_program = context.services.worktree().config().git_program.clone();
    let git_timeout = context.services.worktree().config().git_timeout;
    let cancel = context.exec_cancel_token();
    let changed_raw = match git_facts::changed_files(
        context.services.runner(),
        &git_program,
        git_timeout,
        &prepared.path,
        &prepared.base_commit,
        &head_commit,
        &cancel,
    )
    .await
    {
        Ok(files) => files,
        Err(git_facts::GitFactError::Cancelled) => return cancelled_result(context),
        Err(git_facts::GitFactError::Failed(message)) => {
            let failure = ExecFailure::new(
                FailureReason::WorktreeFailed,
                "worktree_failed",
                false,
                format!("Could not list changed files: {message}"),
                &redactor,
            )
            .with_diagnostic("stage", json!("diff"), &redactor);
            return finish_failure(
                context,
                &events,
                &redactor,
                &identity,
                acc,
                failure,
                Some(agent_usage),
                Some(&prepared),
                true,
            )
            .await;
        }
    };
    acc.changed_files = changed_raw
        .iter()
        .take(1000)
        .map(|path| redactor.text(path, 1024))
        .collect();
    let diff_summary = build_diff_summary(&acc, &redactor);
    acc.diff_summary = Some(diff_summary.clone());
    events
        .signal(
            "info",
            "diff",
            json!({
                "base_commit": prepared.base_commit,
                "head_commit": head_commit,
                "commits": acc.commits.len(),
                "changed_files": acc.changed_files.len(),
                "changed_file_sample": acc.changed_files.iter().take(20).collect::<Vec<_>>(),
                "diff_stat": redactor.text(&diff_stat, 1000),
                "diff_summary": redactor.text(&diff_summary, 1000),
            }),
        )
        .await;
    events.progress(0.55, "changes committed").await;
    if context.cancellation.is_cancelled() {
        return cancelled_result(context);
    }

    // 4. Execute the project verify command through the bounded P2-04 runner.
    events.phase("verify").await;
    let Some(build_permit) = context.acquire_build_slot().await else {
        return cancelled_result(context);
    };
    let verify_command = payload
        .project
        .verify_command
        .as_deref()
        .unwrap_or_default()
        .trim()
        .to_owned();
    let verify_command_safe = redactor.text(&verify_command, 4000);
    events
        .signal(
            "info",
            "verify.started",
            json!({
                "command": redactor.text(&verify_command, 1024),
                "timeout_ms": payload.limits.verify_timeout_ms,
            }),
        )
        .await;
    let max_output_bytes = usize::try_from(payload.limits.max_output_bytes)
        .unwrap_or(usize::MAX)
        .clamp(1, 64 * 1024 * 1024);
    let spec = CommandSpec::shell(verify_command.clone())
        .cwd(&prepared.path)
        .timeout(Duration::from_millis(payload.limits.verify_timeout_ms))
        .output_caps(OutputCaps::per_stream(max_output_bytes).with_total_bytes(max_output_bytes));
    let verify_started = Instant::now();
    let verify_result = context
        .services
        .runner()
        .run(
            &spec,
            RunOptions::new().with_cancel(context.exec_cancel_token()),
        )
        .await;
    drop(build_permit);
    if context.cancellation.is_cancelled() {
        return cancelled_result(context);
    }
    let verify_evidence = match verify_result {
        Err(error) => {
            let failure = ExecFailure::new(
                error.failure_reason(),
                "verify_execution_failed",
                false,
                format!("Verify command could not run: {error}"),
                &redactor,
            )
            .with_diagnostic("stage", json!("verify"), &redactor);
            events
                .signal(
                    "error",
                    "verify.finished",
                    json!({
                        "command": redactor.text(&verify_command, 1024),
                        "exit_code": null,
                        "timed_out": false,
                        "duration_ms": elapsed_ms(verify_started),
                        "output_truncated": false,
                        "output": "",
                        "error": failure.message,
                    }),
                )
                .await;
            return finish_failure(
                context,
                &events,
                &redactor,
                &identity,
                acc,
                failure,
                Some(agent_usage),
                Some(&prepared),
                true,
            )
            .await;
        }
        Ok(result) => {
            let duration_ms = u64::try_from(result.duration.as_millis()).unwrap_or(u64::MAX);
            let combined = combine_verify_output(&result.stdout, &result.stderr);
            let (output, extra_truncated) =
                bound_verify_output(&combined, &redactor, max_output_bytes);
            let output_truncated =
                result.stdout.truncated || result.stderr.truncated || extra_truncated;
            let evidence = VerifyEvidence {
                command: verify_command_safe.clone(),
                exit_code: result.exit.code,
                timed_out: result.timed_out,
                duration_ms,
                output: output.clone(),
                output_truncated,
            };
            acc.verify = Some(evidence.clone());
            if result.timed_out {
                let failure = ExecFailure::new(
                    FailureReason::Timeout,
                    "verify_timeout",
                    true,
                    format!(
                        "Project verify command timed out after {} ms.",
                        payload.limits.verify_timeout_ms
                    ),
                    &redactor,
                )
                .with_diagnostic("stage", json!("verify"), &redactor)
                .with_diagnostic(
                    "output_summary",
                    json!(redactor.text(&output, 1000)),
                    &redactor,
                );
                events
                    .signal(
                        "error",
                        "verify.finished",
                        json!({
                            "command": redactor.text(&verify_command, 1024),
                            "exit_code": result.exit.code,
                            "timed_out": true,
                            "duration_ms": duration_ms,
                            "output_truncated": output_truncated,
                            "output": redactor.text(&output, 1000),
                        }),
                    )
                    .await;
                return finish_failure(
                    context,
                    &events,
                    &redactor,
                    &identity,
                    acc,
                    failure,
                    Some(agent_usage),
                    Some(&prepared),
                    true,
                )
                .await;
            }
            if !result.success() {
                let missing_toolchain = result.exit.code == Some(127)
                    || atrium_core::contains_missing_toolchain_marker(&output);
                let (reason, code, message) = if missing_toolchain {
                    (
                        FailureReason::ConfigurationFailed,
                        "verify_command_unavailable",
                        format!(
                            "Project verify command could not find a required executable or toolchain (exit code {}).",
                            result
                                .exit
                                .code
                                .map_or_else(|| "unknown".to_owned(), |code| code.to_string())
                        ),
                    )
                } else {
                    (
                        FailureReason::VerifyFailed,
                        "verify_failed",
                        "Project verify command failed.".to_owned(),
                    )
                };
                let mut failure = ExecFailure::new(reason, code, false, message, &redactor)
                    .with_diagnostic("stage", json!("verify"), &redactor)
                    .with_diagnostic("exit_code", json!(result.exit.code), &redactor)
                    .with_diagnostic(
                        "output_summary",
                        json!(redactor.text(&output, 1000)),
                        &redactor,
                    );
                if !missing_toolchain {
                    failure = failure.with_feedback(Some(&output));
                }
                acc.dirty_tree = context
                    .services
                    .worktree()
                    .is_dirty(&prepared.path)
                    .unwrap_or(false);
                if let Some(code) = result.exit.code {
                    failure = failure.with_diagnostic("exit_code", json!(code), &redactor);
                }
                events
                    .signal(
                        "error",
                        "verify.finished",
                        json!({
                            "command": redactor.text(&verify_command, 1024),
                            "exit_code": result.exit.code,
                            "timed_out": false,
                            "duration_ms": duration_ms,
                            "output_truncated": output_truncated,
                            "output": redactor.text(&output, 1000),
                        }),
                    )
                    .await;
                return finish_failure(
                    context,
                    &events,
                    &redactor,
                    &identity,
                    acc,
                    failure,
                    Some(agent_usage),
                    Some(&prepared),
                    true,
                )
                .await;
            }
            events
                .signal(
                    "info",
                    "verify.finished",
                    json!({
                        "command": redactor.text(&verify_command, 1024),
                        "exit_code": result.exit.code,
                        "timed_out": false,
                        "duration_ms": duration_ms,
                        "output_truncated": output_truncated,
                        "output": redactor.text(&output, 1000),
                    }),
                )
                .await;
            events.progress(0.75, "verify passed").await;
            evidence
        }
    };

    // Verify must not leave the tree dirty (otherwise the verified tree differs from the commit).
    match context.services.worktree().is_dirty(&prepared.path) {
        Ok(false) => {}
        Ok(true) => {
            let mut failure = ExecFailure::new(
                FailureReason::VerifyDirtyTree,
                "verify_dirty_tree",
                false,
                "Verify command left the worktree dirty.",
                &redactor,
            )
            .with_diagnostic("stage", json!("verify"), &redactor);
            acc.dirty_tree = true;
            if let Ok(status) = context.services.worktree().inspect(&prepared.path)
                && let Some(reason) = status.dirty_reason
            {
                failure = failure.with_diagnostic(
                    "dirty_reason",
                    json!(redactor.text(&reason, 500)),
                    &redactor,
                );
            }
            return finish_failure(
                context,
                &events,
                &redactor,
                &identity,
                acc,
                failure,
                Some(agent_usage),
                Some(&prepared),
                true,
            )
            .await;
        }
        Err(error) => {
            let failure = worktree_failure(&error, &redactor, "inspect after verify");
            return finish_failure(
                context,
                &events,
                &redactor,
                &identity,
                acc,
                failure,
                Some(agent_usage),
                Some(&prepared),
                true,
            )
            .await;
        }
    }
    if context.cancellation.is_cancelled() {
        return cancelled_result(context);
    }

    // 5. Reviewer agent runs only after verify passed, in a second session, without modifying the
    // worktree.
    events.phase("reviewer").await;
    let pre_reviewer = match context.services.worktree().inspect(&prepared.path) {
        Ok(status) => status,
        Err(error) => {
            let failure = worktree_failure(&error, &redactor, "inspect before reviewer");
            return finish_failure(
                context,
                &events,
                &redactor,
                &identity,
                acc,
                failure,
                Some(agent_usage),
                Some(&prepared),
                true,
            )
            .await;
        }
    };
    if pre_reviewer.branch.as_deref() != Some(prepared.branch.as_str())
        || pre_reviewer.head_commit != head_commit
        || pre_reviewer.dirty
    {
        let failure = ExecFailure::new(
            FailureReason::WorktreeFailed,
            "worktree_failed",
            false,
            "Worktree changed unexpectedly before review.",
            &redactor,
        )
        .with_diagnostic("stage", json!("reviewer"), &redactor);
        acc.dirty_tree = pre_reviewer.dirty;
        return finish_failure(
            context,
            &events,
            &redactor,
            &identity,
            acc,
            failure,
            Some(agent_usage),
            Some(&prepared),
            true,
        )
        .await;
    }
    let reviewer_prompt = build_reviewer_prompt(payload, &acc, &verify_evidence, &redactor);
    events
        .signal(
            "info",
            "reviewer.started",
            json!({
                "title": format!("run:{run_id}:reviewer"),
                "head_commit": head_commit,
                "base_commit": prepared.base_commit,
            }),
        )
        .await;
    let reviewer_result = run_reviewer_phase(
        provider,
        context,
        payload,
        &prepared,
        &reviewer_prompt,
        &identity,
        &events,
        &redactor,
    )
    .await;
    if context.cancellation.is_cancelled() {
        return cancelled_result(context);
    }

    // Keep agent evidence session-specific, but account for both sessions even if
    // the reviewer failed or its verdict cannot be accepted.
    let reviewer_stats = match &reviewer_result {
        Ok(success) => Some(&success.stats),
        Err(failure) => failure.stats.as_ref(),
    };
    let reviewer_usage = reviewer_stats.map_or_default(contract_usage);
    let run_usage = TokenUsage {
        input_tokens: agent_usage
            .input_tokens
            .saturating_add(reviewer_usage.input_tokens),
        output_tokens: agent_usage
            .output_tokens
            .saturating_add(reviewer_usage.output_tokens),
        cost_micros: agent_usage
            .cost_micros
            .saturating_add(reviewer_usage.cost_micros),
    };

    // Verify the reviewer did not modify the worktree/head before accepting any verdict.
    let post_reviewer = context.services.worktree().inspect(&prepared.path);
    let (mutated, post_dirty, post_head) = match &post_reviewer {
        Ok(status) => (
            status.branch.as_deref() != Some(prepared.branch.as_str())
                || status.head_commit != pre_reviewer.head_commit
                || status.dirty,
            status.dirty,
            Some(status.head_commit.clone()),
        ),
        Err(_) => (true, true, None),
    };
    if mutated {
        acc.dirty_tree = post_dirty;
        if let Some(head) = post_head {
            acc.head_commit = Some(head);
        }
        let (session_id, error_message) = match &reviewer_result {
            Ok(success) => (Some(success.session_id.clone()), None),
            Err(failure) => (
                failure.session_id.clone(),
                Some(failure.error.message().to_owned()),
            ),
        };
        let message = error_message.map_or_else(
            || "Reviewer modified the worktree; the verdict was rejected.".to_owned(),
            |detail| {
                format!(
                    "Reviewer modified the worktree; the verdict was rejected (reviewer error: {detail})."
                )
            },
        );
        let failure = reviewer_config_failure("reviewer_worktree_modified", message, &redactor)
            .with_diagnostic("stage", json!("reviewer"), &redactor)
            .with_diagnostic("dirty_tree", json!(post_dirty), &redactor);
        acc.reviewer = Some(ReviewerOutcome {
            verdict: None,
            findings: Vec::new(),
            feedback: None,
            summary: None,
            failure: Some(failure.to_command_error()),
            session_id: session_id.map(|id| redactor.text(&id, 512)),
        });
        events
            .signal(
                "error",
                "reviewer.finished",
                json!({
                    "verdict": null,
                    "failure": true,
                    "code": failure.code,
                    "message": failure.message,
                }),
            )
            .await;
        return finish_failure(
            context,
            &events,
            &redactor,
            &identity,
            acc,
            failure,
            Some(run_usage),
            Some(&prepared),
            true,
        )
        .await;
    }

    match reviewer_result {
        Err(session_failure) => {
            if session_failure.error.is_cancelled() && context.cancellation.is_cancelled() {
                return cancelled_result(context);
            }
            let failure = reviewer_failure_from_session(&session_failure, &redactor);
            acc.reviewer = Some(ReviewerOutcome {
                verdict: None,
                findings: Vec::new(),
                feedback: None,
                summary: None,
                failure: Some(failure.to_command_error()),
                session_id: session_failure
                    .session_id
                    .as_deref()
                    .map(|id| redactor.text(id, 512)),
            });
            events
                .signal(
                    "error",
                    "reviewer.finished",
                    json!({
                        "verdict": null,
                        "failure": true,
                        "code": failure.code,
                        "message": failure.message,
                    }),
                )
                .await;
            finish_failure(
                context,
                &events,
                &redactor,
                &identity,
                acc,
                failure,
                Some(run_usage),
                Some(&prepared),
                true,
            )
            .await
        }
        Ok(success) => {
            let parsed = super::review::parse_reviewer_verdict(&success.summary, &redactor);
            match parsed {
                Err(message) => {
                    let failure =
                        reviewer_config_failure("reviewer_output_invalid", message, &redactor)
                            .with_diagnostic("stage", json!("reviewer"), &redactor)
                            .with_diagnostic(
                                "session_id",
                                json!(redactor.text(&success.session_id, 512)),
                                &redactor,
                            );
                    acc.reviewer = Some(ReviewerOutcome {
                        verdict: None,
                        findings: Vec::new(),
                        feedback: None,
                        summary: None,
                        failure: Some(failure.to_command_error()),
                        session_id: Some(redactor.text(&success.session_id, 512)),
                    });
                    events
                        .signal(
                            "error",
                            "reviewer.finished",
                            json!({
                                "verdict": null,
                                "failure": true,
                                "code": failure.code,
                                "message": failure.message,
                            }),
                        )
                        .await;
                    finish_failure(
                        context,
                        &events,
                        &redactor,
                        &identity,
                        acc,
                        failure,
                        Some(run_usage),
                        Some(&prepared),
                        true,
                    )
                    .await
                }
                Ok(verdict) => {
                    let verdict_label = verdict.verdict.as_str();
                    let findings_count = verdict.findings.len();
                    let detail = reviewer_rejection_detail(&verdict, &redactor);
                    acc.reviewer = Some(ReviewerOutcome {
                        verdict: Some(verdict.verdict),
                        findings: verdict.findings,
                        feedback: verdict.feedback,
                        summary: verdict.summary,
                        failure: None,
                        session_id: Some(redactor.text(&success.session_id, 512)),
                    });
                    events
                        .signal(
                            "info",
                            "reviewer.finished",
                            json!({
                                "verdict": verdict_label,
                                "failure": false,
                                "findings_count": findings_count,
                            }),
                        )
                        .await;
                    if verdict.verdict == ReviewVerdict::Approve {
                        acc.summary = Some(
                            redactor
                                .text("Run succeeded: verify passed and reviewer approved.", 4000),
                        );
                        finish_success(
                            context,
                            &events,
                            &redactor,
                            &identity,
                            acc,
                            run_usage,
                            &prepared,
                            proof_uploader.clone(),
                        )
                        .await
                    } else {
                        let mut failure = ExecFailure::new(
                            FailureReason::ReviewRejected,
                            "review_rejected",
                            false,
                            format!("Reviewer rejected the run: {detail}"),
                            &redactor,
                        )
                        .with_diagnostic("stage", json!("reviewer"), &redactor)
                        .with_diagnostic(
                            "findings_count",
                            json!(findings_count),
                            &redactor,
                        );
                        if findings_count > MAX_FINDINGS_DIAGNOSTIC {
                            failure = failure.with_diagnostic(
                                "findings_truncated",
                                json!(true),
                                &redactor,
                            );
                        }
                        acc.summary =
                            Some(redactor.text("Run failed: reviewer rejected the run.", 4000));
                        finish_failure(
                            context,
                            &events,
                            &redactor,
                            &identity,
                            acc,
                            failure,
                            Some(run_usage),
                            Some(&prepared),
                            true,
                        )
                        .await
                    }
                }
            }
        }
    }
}

enum AgentPhase {
    Success(TokenUsage, String),
    Cancelled,
    Failed {
        failure: ExecFailure,
        usage: Option<TokenUsage>,
        summary: Option<String>,
    },
}

#[allow(clippy::too_many_arguments)]
async fn run_agent_phase(
    provider: &RuntimeProvider,
    context: &CommandContext,
    payload: &RunTaskPayload,
    prepared: &PreparedWorktree,
    identity: &RunIdentity,
    redactor: &ExecRedactor,
    acc: &mut RunTaskResultBuilder,
) -> AgentPhase {
    let run_dir = match prepare_run_dir(context, "agent", redactor) {
        Ok(directory) => directory,
        Err(failure) => {
            return AgentPhase::Failed {
                failure,
                usage: None,
                summary: None,
            };
        }
    };
    let timeout = Duration::from_millis(payload.limits.agent_timeout_ms);
    let large_transcript =
        payload.task.kind == WireTaskKind::Audit || super::orchestrator::is_orchestrator(payload);
    let runtime = match create_runtime(
        provider,
        context,
        timeout,
        redactor,
        "agent",
        large_transcript.then_some(64 * 1024),
    ) {
        Ok(runtime) => runtime,
        Err(error) => {
            remove_run_dir(&run_dir);
            let failure = open_code_failure(&error, redactor, "agent");
            return AgentPhase::Failed {
                failure,
                usage: None,
                summary: None,
            };
        }
    };
    let base_prompt = super::orchestrator::build_prompt(payload, &identity.task_id);
    let conflict_notice = prepared.sync_conflict.as_deref().map(|summary| {
        format!(
            "IMPORTANT: Syncing the latest `{}` branch into this task branch produced merge conflicts. The conflicted merge is already in progress in your working tree. Resolve every conflict marker while preserving all required changes from both sides, run the relevant tests, and leave the worktree committable before finishing.\nConflict summary: {}\n\n",
            prepared.base_branch,
            redactor.text(summary, 2_000)
        )
    });
    let prompt = if payload.task.kind == WireTaskKind::Audit {
        super::audit::audit_prompt(&base_prompt)
    } else {
        base_prompt
    };
    let prompt = match conflict_notice {
        Some(notice) => format!("{notice}{prompt}"),
        None => prompt,
    };
    let request = SessionRequest {
        working_directory: prepared.path.clone(),
        run_root: run_dir.clone(),
        title: format!("run:{}:agent", identity.run_id),
        model: payload.model.clone(),
        prompt,
        timeout,
        source: "agent",
    };
    let result = run_prompt_session(
        runtime.as_ref(),
        &request,
        context.exec_cancel_token(),
        context,
        redactor,
    )
    .await;
    remove_run_dir(&run_dir);
    super::orchestrator::cleanup_staged_attachments(&prepared.path, &identity.task_id);
    if context.cancellation.is_cancelled() {
        return AgentPhase::Cancelled;
    }
    match result {
        Ok(success) => {
            let usage = contract_usage(&success.stats);
            acc.agent = Some(agent_run_stats(&success, usage, redactor));
            AgentPhase::Success(usage, success.summary)
        }
        Err(failure) => {
            if failure.error.is_cancelled() && context.cancellation.is_cancelled() {
                return AgentPhase::Cancelled;
            }
            let usage = failure.stats.as_ref().map(contract_usage);
            acc.agent = failure_agent_stats(&failure, redactor);
            acc.dirty_tree = context
                .services
                .worktree()
                .is_dirty(&prepared.path)
                .unwrap_or(false);
            let exec_failure = open_code_failure(&failure.error, redactor, "agent");
            AgentPhase::Failed {
                failure: exec_failure,
                usage,
                summary: None,
            }
        }
    }
}

#[allow(clippy::too_many_lines)]
async fn finish_audit(
    context: &CommandContext,
    events: &ExecEvents,
    redactor: &ExecRedactor,
    identity: &RunIdentity,
    mut acc: RunTaskResultBuilder,
    prepared: &PreparedWorktree,
    usage: TokenUsage,
    agent_summary: &str,
) -> CommandExecutionResult {
    let status = match context.services.worktree().inspect(&prepared.path) {
        Ok(status) => status,
        Err(error) => {
            let failure = worktree_failure(&error, redactor, "inspect audit worktree");
            return finish_failure(
                context,
                events,
                redactor,
                identity,
                acc,
                failure,
                Some(usage),
                Some(prepared),
                true,
            )
            .await;
        }
    };
    acc.head_commit = Some(status.head_commit.clone());
    if status.branch.as_deref() != Some(prepared.branch.as_str())
        || status.head_commit != prepared.head_commit
        || status.dirty
    {
        let mut failure = ExecFailure::new(
            FailureReason::VerifyDirtyTree,
            "audit_worktree_modified",
            false,
            "Audit task modified the worktree; audit runs are read-only.",
            redactor,
        )
        .with_diagnostic("stage", json!("audit"), redactor);
        acc.dirty_tree = status.dirty;
        if let Some(reason) = status.dirty_reason {
            failure = failure.with_diagnostic(
                "dirty_reason",
                json!(redactor.text(&reason, 500)),
                redactor,
            );
        }
        return finish_failure(
            context,
            events,
            redactor,
            identity,
            acc,
            failure,
            Some(usage),
            Some(prepared),
            true,
        )
        .await;
    }
    match super::audit::repository_base_unchanged(context, &identity.project_id, prepared) {
        Ok(true) => {}
        Ok(false) => {
            let failure = ExecFailure::new(
                FailureReason::VerifyDirtyTree,
                "audit_repository_modified",
                false,
                "Audit task modified the base repository branch; audit runs are read-only.",
                redactor,
            )
            .with_diagnostic("stage", json!("audit"), redactor);
            return finish_failure(
                context,
                events,
                redactor,
                identity,
                acc,
                failure,
                Some(usage),
                Some(prepared),
                true,
            )
            .await;
        }
        Err(error) => {
            let failure = worktree_failure(&error, redactor, "inspect audit base repository");
            return finish_failure(
                context,
                events,
                redactor,
                identity,
                acc,
                failure,
                Some(usage),
                Some(prepared),
                true,
            )
            .await;
        }
    }
    let report = match super::audit::parse_audit_report(agent_summary, redactor) {
        Ok(report) => report,
        Err(error) => {
            let failure = ExecFailure::new(
                FailureReason::AuditReportInvalid,
                error.code(),
                false,
                error.message(),
                redactor,
            )
            .with_diagnostic("stage", json!("audit"), redactor)
            .with_diagnostic("audit_report_error", json!(error.kind()), redactor);
            return finish_failure(
                context,
                events,
                redactor,
                identity,
                acc,
                failure,
                Some(usage),
                Some(prepared),
                true,
            )
            .await;
        }
    };
    acc.summary = Some(redactor.text(&report.summary, 4000));
    acc.audit_report = Some(report);
    finish_success(
        context, events, redactor, identity, acc, usage, prepared, None,
    )
    .await
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
async fn finish_orchestrator(
    context: &CommandContext,
    events: &ExecEvents,
    redactor: &ExecRedactor,
    identity: &RunIdentity,
    mut acc: RunTaskResultBuilder,
    prepared: &PreparedWorktree,
    usage: TokenUsage,
    agent_summary: &str,
) -> CommandExecutionResult {
    let status = match context.services.worktree().inspect(&prepared.path) {
        Ok(status) => status,
        Err(error) => {
            let failure = worktree_failure(&error, redactor, "inspect orchestrator worktree");
            return finish_failure(
                context,
                events,
                redactor,
                identity,
                acc,
                failure,
                Some(usage),
                Some(prepared),
                true,
            )
            .await;
        }
    };
    acc.head_commit = Some(status.head_commit.clone());
    if status.branch.as_deref() != Some(prepared.branch.as_str())
        || status.head_commit != prepared.head_commit
        || status.dirty
    {
        let mut failure = ExecFailure::new(
            FailureReason::VerifyDirtyTree,
            "orchestrator_worktree_modified",
            false,
            "Orchestrator run modified the worktree; planning runs are read-only.",
            redactor,
        )
        .with_diagnostic("stage", json!("orchestrator"), redactor);
        acc.dirty_tree = status.dirty;
        if let Some(reason) = status.dirty_reason {
            failure = failure.with_diagnostic(
                "dirty_reason",
                json!(redactor.text(&reason, 500)),
                redactor,
            );
        }
        return finish_failure(
            context,
            events,
            redactor,
            identity,
            acc,
            failure,
            Some(usage),
            Some(prepared),
            true,
        )
        .await;
    }
    match super::audit::repository_base_unchanged(context, &identity.project_id, prepared) {
        Ok(true) => {}
        Ok(false) => {
            let failure = ExecFailure::new(
                FailureReason::VerifyDirtyTree,
                "orchestrator_repository_modified",
                false,
                "Orchestrator run modified the base repository branch; planning runs are read-only.",
                redactor,
            )
            .with_diagnostic("stage", json!("orchestrator"), redactor);
            return finish_failure(
                context,
                events,
                redactor,
                identity,
                acc,
                failure,
                Some(usage),
                Some(prepared),
                true,
            )
            .await;
        }
        Err(error) => {
            let failure =
                worktree_failure(&error, redactor, "inspect orchestrator base repository");
            return finish_failure(
                context,
                events,
                redactor,
                identity,
                acc,
                failure,
                Some(usage),
                Some(prepared),
                true,
            )
            .await;
        }
    }
    let plan = match super::orchestrator::parse_plan(agent_summary, redactor) {
        Ok(plan) => plan,
        Err(error) => {
            let failure = super::orchestrator::plan_failure(&error, redactor);
            return finish_failure(
                context,
                events,
                redactor,
                identity,
                acc,
                failure,
                Some(usage),
                Some(prepared),
                true,
            )
            .await;
        }
    };
    acc.summary = Some(redactor.text(&plan.summary, 4000));
    acc.orchestrator_plan = Some(plan);
    finish_success(
        context, events, redactor, identity, acc, usage, prepared, None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn run_reviewer_phase(
    provider: &RuntimeProvider,
    context: &CommandContext,
    payload: &RunTaskPayload,
    prepared: &PreparedWorktree,
    reviewer_prompt: &str,
    identity: &RunIdentity,
    _events: &ExecEvents,
    redactor: &ExecRedactor,
) -> Result<SessionSuccess, SessionFailure> {
    let run_dir =
        prepare_run_dir(context, "reviewer", redactor).map_err(|failure| SessionFailure {
            error: crate::opencode::OpenCodeError::config(failure.message),
            session_id: None,
            stats: None,
            duration_ms: 0,
        })?;
    let timeout = Duration::from_millis(payload.limits.reviewer_timeout_ms);
    let runtime = match create_runtime(provider, context, timeout, redactor, "reviewer", None) {
        Ok(runtime) => runtime,
        Err(error) => {
            remove_run_dir(&run_dir);
            return Err(SessionFailure {
                error,
                session_id: None,
                stats: None,
                duration_ms: 0,
            });
        }
    };
    let request = SessionRequest {
        working_directory: prepared.path.clone(),
        run_root: run_dir.clone(),
        title: format!("run:{}:reviewer", identity.run_id),
        model: payload.reviewer_model.clone(),
        prompt: reviewer_prompt.to_owned(),
        timeout,
        source: "reviewer",
    };
    let result = run_prompt_session(
        runtime.as_ref(),
        &request,
        context.exec_cancel_token(),
        context,
        redactor,
    )
    .await;
    remove_run_dir(&run_dir);
    result
}

fn validate_payload(
    payload: &RunTaskPayload,
    task_id: &str,
    redactor: &ExecRedactor,
) -> Result<(), ExecFailure> {
    if is_protected_branch(&payload.project.default_branch) {
        return Err(ExecFailure::new(
            FailureReason::ConfigurationFailed,
            "protected_branch",
            false,
            "Project default branch must never be main or master.",
            redactor,
        ));
    }
    if is_protected_branch(&payload.worktree.base_ref) {
        return Err(ExecFailure::new(
            FailureReason::ConfigurationFailed,
            "protected_branch",
            false,
            "Base branch must never be main or master.",
            redactor,
        ));
    }
    if is_protected_branch(&payload.worktree.branch) {
        return Err(ExecFailure::new(
            FailureReason::ConfigurationFailed,
            "protected_branch",
            false,
            "Task branch must never be main or master.",
            redactor,
        ));
    }
    if validate_branch_name(&payload.project.default_branch).is_ok()
        && payload.worktree.base_ref != payload.project.default_branch
    {
        return Err(ExecFailure::new(
            FailureReason::ConfigurationFailed,
            "branch_mismatch",
            false,
            "Worktree base_ref must equal the project default branch.",
            redactor,
        ));
    }
    let expected_branch = task_branch_name(task_id).map_err(|error| {
        ExecFailure::new(
            FailureReason::ConfigurationFailed,
            "invalid_task_id",
            false,
            format!("Task id cannot be used for a deterministic task branch: {error}"),
            redactor,
        )
    })?;
    if payload.worktree.branch != expected_branch {
        return Err(ExecFailure::new(
            FailureReason::ConfigurationFailed,
            "branch_mismatch",
            false,
            format!("Worktree branch must equal the deterministic task branch {expected_branch}."),
            redactor,
        ));
    }
    if let Err(issues) = payload.validate() {
        let first = issues.first();
        let message = first.map_or_else(
            || "RunTaskPayload failed validation.".to_owned(),
            |issue| {
                format!(
                    "RunTaskPayload failed validation ({} issues; first at {}: {}).",
                    issues.len(),
                    issue.path,
                    issue.code
                )
            },
        );
        let failure = ExecFailure::new(
            FailureReason::ConfigurationFailed,
            "invalid_payload",
            false,
            message,
            redactor,
        )
        .with_diagnostic("issue_count", json!(issues.len()), redactor);
        return Err(failure);
    }
    Ok(())
}

fn missing_identity_failure(
    context: &CommandContext,
    events: &ExecEvents,
    redactor: &ExecRedactor,
    missing: &str,
) -> CommandExecutionResult {
    let failure = ExecFailure::new(
        FailureReason::ConfigurationFailed,
        "invalid_payload",
        false,
        format!("RunTask command envelope is missing {missing}."),
        redactor,
    );
    let result = CommandResultPayload::RunTask(RunTaskResult {
        branch_name: None,
        base_branch: None,
        base_commit: None,
        head_commit: None,
        commits: Vec::new(),
        changed_files: Vec::new(),
        diff_stat: None,
        diff_summary: None,
        verify: None,
        agent: None,
        reviewer: None,
        failure: Some(failure.to_run_task_failure()),
        dirty_tree: false,
        summary: Some(redactor.text(&failure.message, 4000)),
        audit_report: None,
        orchestrator_plan: None,
        artifacts: Vec::new(),
    });
    let _ = context;
    let _ = events;
    failure_result(result, &failure, None)
}

fn task_commit_message(payload: &RunTaskPayload, task_id: &str, redactor: &ExecRedactor) -> String {
    let title = redactor.text(payload.task.title.trim(), 120);
    let subject_title: String = title
        .chars()
        .map(|character| {
            if matches!(character, '\n' | '\r' | '\t') {
                ' '
            } else {
                character
            }
        })
        .collect();
    format!(
        "atrium: task {task_id} attempt {}\n\nTask: {}",
        payload.task.run_attempt,
        subject_title.trim()
    )
}

fn build_diff_summary(acc: &RunTaskResultBuilder, redactor: &ExecRedactor) -> String {
    let mut parts = vec![format!("{} commit(s) on task branch.", acc.commits.len())];
    if let Some(stat) = &acc.diff_stat
        && !stat.trim().is_empty()
    {
        parts.push(stat.clone());
    }
    if !acc.commits.is_empty() {
        let subjects = acc
            .commits
            .iter()
            .take(20)
            .map(|commit| commit.subject.as_str())
            .collect::<Vec<_>>()
            .join("; ");
        parts.push(format!("Commits: {subjects}"));
    }
    if !acc.changed_files.is_empty() {
        let files = acc
            .changed_files
            .iter()
            .take(50)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        parts.push(format!("Changed files: {files}"));
    }
    redactor.text(&parts.join("\n"), 8000)
}

fn build_reviewer_prompt(
    payload: &RunTaskPayload,
    acc: &RunTaskResultBuilder,
    verify: &VerifyEvidence,
    redactor: &ExecRedactor,
) -> String {
    let template = payload.reviewer_template.prompt.text.as_str();
    let evidence_cap = usize::try_from(payload.limits.max_reviewer_evidence_bytes)
        .unwrap_or(usize::MAX)
        .clamp(1, 1024 * 1024);
    let mut caps = PromptCaps::default();
    caps.reviewer_evidence_bytes = evidence_cap;
    caps.total_bytes = caps.total_bytes.max(
        template
            .len()
            .saturating_add(evidence_cap)
            .saturating_add(2048),
    );

    let mut diff_content = Vec::new();
    diff_content.push(format!(
        "base_commit: {}",
        acc.base_commit.as_deref().unwrap_or("(unknown)")
    ));
    diff_content.push(format!(
        "head_commit: {}",
        acc.head_commit.as_deref().unwrap_or("(unknown)")
    ));
    if let Some(stat) = &acc.diff_stat {
        diff_content.push(format!("diff_stat:\n{stat}"));
    }
    if let Some(summary) = &acc.diff_summary {
        diff_content.push(format!("diff_summary:\n{summary}"));
    }
    let files_content = if acc.changed_files.is_empty() {
        "(no file changes)".to_owned()
    } else {
        redactor.text(
            &acc.changed_files
                .iter()
                .take(100)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n"),
            4000,
        )
    };
    let verify_content = format!(
        "command: {}\nexit_code: {:?}\ntimed_out: {}\nduration_ms: {}\noutput:\n{}",
        verify.command, verify.exit_code, verify.timed_out, verify.duration_ms, verify.output
    );
    let evidence = vec![
        EvidenceItem {
            id: "diff-summary".to_owned(),
            kind: EvidenceKind::Diff,
            title: "Run commits and diff summary".to_owned(),
            content: redactor.text(&diff_content.join("\n"), 4000),
            path: None,
        },
        EvidenceItem {
            id: "changed-files".to_owned(),
            kind: EvidenceKind::Path,
            title: "Changed files".to_owned(),
            content: files_content,
            path: None,
        },
        EvidenceItem {
            id: "verify-result".to_owned(),
            kind: EvidenceKind::VerifyOutput,
            title: "Verify result".to_owned(),
            content: redactor.text(&verify_content, 4000),
            path: None,
        },
    ];
    insert_reviewer_evidence_with_redaction(template, &evidence, &caps, redactor.config()).text
}

fn reviewer_rejection_detail(
    verdict: &super::review::ParsedVerdict,
    redactor: &ExecRedactor,
) -> String {
    let raw = verdict
        .feedback
        .as_deref()
        .filter(|text| !text.trim().is_empty())
        .map(str::to_owned)
        .or_else(|| {
            verdict.findings.first().map(|finding| {
                if finding.file.trim().is_empty() {
                    finding.message.clone()
                } else {
                    format!("{}: {}", finding.file, finding.message)
                }
            })
        })
        .or_else(|| verdict.summary.clone())
        .unwrap_or_else(|| "no feedback provided".to_owned());
    redactor.text(&raw, 1500)
}

fn combine_verify_output(
    stdout: &crate::exec::BoundedOutput,
    stderr: &crate::exec::BoundedOutput,
) -> String {
    let stdout = stdout.text.trim_end_matches(['\r', '\n']);
    let stderr = stderr.text.trim_end_matches(['\r', '\n']);
    match (stdout.is_empty(), stderr.is_empty()) {
        (true, true) => String::new(),
        (false, true) => stdout.to_owned(),
        (true, false) => stderr.to_owned(),
        (false, false) => format!("{stdout}\n[stderr]\n{stderr}"),
    }
}

fn bound_verify_output(
    raw: &str,
    redactor: &ExecRedactor,
    max_output_bytes: usize,
) -> (String, bool) {
    let redacted = redactor.config().redact_text(raw);
    let mut truncated = false;
    let max_chars = 16_000;
    let text = if redacted.chars().count() > max_chars {
        truncated = true;
        atrium_core::redaction::bound_text(&redacted, max_chars)
    } else {
        atrium_core::redaction::bound_text(&redacted, redacted.chars().count().max(1))
    };
    let mut capped = text.clone();
    if capped.len() > max_output_bytes {
        truncated = true;
        let marker = VERIFY_TRUNCATION_MARKER;
        if max_output_bytes <= marker.len() {
            let mut end = max_output_bytes.min(capped.len());
            while end > 0 && !capped.is_char_boundary(end) {
                end -= 1;
            }
            capped.truncate(end);
        } else {
            let budget = max_output_bytes - marker.len();
            let mut end = budget.min(capped.len());
            while end > 0 && !capped.is_char_boundary(end) {
                end -= 1;
            }
            capped.truncate(end);
            capped.push_str(marker);
        }
    }
    (capped, truncated)
}

fn contract_usage(stats: &SessionStats) -> TokenUsage {
    let (input_tokens, output_tokens, cost_micros) = stats.usage.to_contract_usage();
    TokenUsage {
        input_tokens,
        output_tokens,
        cost_micros,
    }
}

fn agent_run_stats(
    success: &SessionSuccess,
    usage: TokenUsage,
    redactor: &ExecRedactor,
) -> AgentRunStats {
    let mut stats = Metadata::new();
    stats.insert("outcome".to_owned(), json!(success.outcome.as_str()));
    stats.insert("events_emitted".to_owned(), json!(success.events_emitted));
    stats.insert("events_skipped".to_owned(), json!(success.skipped_events));
    stats.insert(
        "events_truncated".to_owned(),
        json!(success.events_truncated),
    );
    AgentRunStats {
        session_id: Some(redactor.text(&success.session_id, 512)),
        model: success
            .stats
            .model
            .as_deref()
            .map(|model| redactor.text(model, 256)),
        duration_ms: Some(success.duration_ms),
        usage,
        stats,
    }
}

fn failure_agent_stats(failure: &SessionFailure, redactor: &ExecRedactor) -> Option<AgentRunStats> {
    let session_id = failure
        .session_id
        .as_deref()
        .map(|id| redactor.text(id, 512));
    if session_id.is_none() && failure.stats.is_none() {
        return None;
    }
    let usage = failure.stats.as_ref().map_or_default(contract_usage);
    let mut stats = Metadata::new();
    stats.insert("failed".to_owned(), json!(true));
    Some(AgentRunStats {
        session_id,
        model: failure
            .stats
            .as_ref()
            .and_then(|stats| stats.model.as_deref())
            .map(|model| redactor.text(model, 256)),
        duration_ms: Some(failure.duration_ms),
        usage,
        stats,
    })
}

fn reviewer_failure_from_session(failure: &SessionFailure, redactor: &ExecRedactor) -> ExecFailure {
    let message = format!("Reviewer was unavailable: {}", failure.error.detail());
    let mut exec_failure = if matches!(
        failure.error,
        crate::opencode::OpenCodeError::Timeout { .. }
    ) {
        // A control/stream timeout is infrastructure-shaped: let the task retry on its
        // infrastructure budget instead of blocking it as a reviewer configuration failure.
        ExecFailure::new(
            FailureReason::Timeout,
            "reviewer_timeout",
            true,
            message,
            redactor,
        )
    } else {
        reviewer_config_failure("reviewer_config_failed", message, redactor)
    }
    .with_diagnostic("stage", json!("reviewer"), redactor)
    .with_diagnostic("opencode_error_code", json!(failure.error.code()), redactor);
    if let Some(session_id) = &failure.session_id {
        exec_failure = exec_failure.with_diagnostic(
            "session_id",
            json!(redactor.text(session_id, 512)),
            redactor,
        );
    }
    exec_failure
}

fn reviewer_config_failure(
    code: &str,
    message: impl Into<String>,
    redactor: &ExecRedactor,
) -> ExecFailure {
    ExecFailure::new(
        FailureReason::ReviewerConfigFailed,
        code,
        false,
        message,
        redactor,
    )
}

fn dirty_tree_failure(message: impl Into<String>, redactor: &ExecRedactor) -> ExecFailure {
    ExecFailure::new(
        FailureReason::VerifyDirtyTree,
        "dirty_worktree",
        false,
        message,
        redactor,
    )
}

fn worktree_failure(error: &WorktreeError, redactor: &ExecRedactor, stage: &str) -> ExecFailure {
    let (code, retryable) = match error {
        WorktreeError::WorktreeDirty { .. } => ("worktree_dirty", false),
        WorktreeError::WorktreeConflict { .. } => ("worktree_conflict", false),
        WorktreeError::WorktreeLocked { .. } => ("worktree_locked", true),
        _ => ("worktree_failed", false),
    };
    let message = format!(
        "Worktree {stage} failed: {}",
        safe_worktree_message(error, stage)
    );
    ExecFailure::new(
        FailureReason::WorktreeFailed,
        code,
        retryable,
        message,
        redactor,
    )
    .with_diagnostic("stage", json!(stage), redactor)
    .with_diagnostic(
        "worktree_error_kind",
        json!(worktree_error_kind(error)),
        redactor,
    )
}

fn worktree_error_kind(error: &WorktreeError) -> &'static str {
    match error {
        WorktreeError::InvalidConfig(_) => "invalid_config",
        WorktreeError::InvalidIdentifier { .. } => "invalid_identifier",
        WorktreeError::InvalidBranchName(_) => "invalid_branch_name",
        WorktreeError::ProtectedBranch(_) => "protected_branch",
        WorktreeError::TargetBranchMismatch { .. } => "target_branch_mismatch",
        WorktreeError::ForceNotAllowed => "force_not_allowed",
        WorktreeError::PathEscape(_) => "path_escape",
        WorktreeError::PathOccupied(_) => "path_occupied",
        WorktreeError::RepoMissing { .. } => "repo_missing",
        WorktreeError::NotGitRepository(_) => "not_git_repository",
        WorktreeError::BaseRefMissing { .. } => "base_ref_missing",
        WorktreeError::TaskBranchMissing { .. } => "task_branch_missing",
        WorktreeError::BranchHeadMismatch { .. } => "branch_head_mismatch",
        WorktreeError::TargetHeadMismatch { .. } => "target_head_mismatch",
        WorktreeError::BranchMismatch { .. } => "branch_mismatch",
        WorktreeError::WorktreeDirty { .. } => "worktree_dirty",
        WorktreeError::WorktreeConflict { .. } => "worktree_conflict",
        WorktreeError::WorktreeOutsideRoot(_) => "worktree_outside_root",
        WorktreeError::TargetBranchCheckedOut(_) => "target_branch_checked_out",
        WorktreeError::WorktreeLocked { .. } => "worktree_locked",
        WorktreeError::WorktreeMissing(_) => "worktree_missing",
        WorktreeError::NotWorktree(_) => "not_worktree",
        WorktreeError::InvalidCommit(_) => "invalid_commit",
        WorktreeError::InvalidMessage(_) => "invalid_message",
        WorktreeError::GitFailed { .. } => "git_failed",
        WorktreeError::Io { .. } => "io",
        WorktreeError::Exec(_) => "exec",
    }
}

/// Safe worktree error text without absolute host paths.
pub(super) fn safe_worktree_message(error: &WorktreeError, stage: &str) -> String {
    match error {
        WorktreeError::InvalidConfig(detail) => format!("Invalid worktree configuration: {detail}"),
        WorktreeError::InvalidIdentifier { kind, reason } => {
            format!("Invalid {kind} identifier: {reason}")
        }
        WorktreeError::InvalidBranchName(name) => format!("Invalid branch name: {name}"),
        WorktreeError::ProtectedBranch(branch) => {
            format!("Protected branch is not allowed: {branch}")
        }
        WorktreeError::TargetBranchMismatch { expected, actual } => {
            format!("Target branch {actual} does not match configured default branch {expected}.")
        }
        WorktreeError::ForceNotAllowed => "Force merge is not allowed.".to_owned(),
        WorktreeError::PathEscape(_) => "Worktree path escaped the configured roots.".to_owned(),
        WorktreeError::PathOccupied(_) => "Worktree path is already occupied.".to_owned(),
        WorktreeError::RepoMissing { project_id } => {
            format!("Base repository is missing for project {project_id}.")
        }
        WorktreeError::NotGitRepository(_) => {
            "Base project repository is not a git repository.".to_owned()
        }
        WorktreeError::BaseRefMissing { branch } => {
            format!("Base branch ref is missing: {branch}")
        }
        WorktreeError::TaskBranchMissing { branch } => {
            format!("Task branch is missing: {branch}")
        }
        WorktreeError::BranchHeadMismatch { branch, .. } => {
            format!("Branch {branch} head did not match the expected commit.")
        }
        WorktreeError::TargetHeadMismatch { .. } => {
            "Target branch head did not match the expected commit.".to_owned()
        }
        WorktreeError::BranchMismatch { expected, .. } => {
            format!("Worktree is not on expected branch {expected}.")
        }
        WorktreeError::WorktreeDirty { reason, .. } => {
            format!("Existing task worktree is dirty and was left untouched ({reason}).")
        }
        WorktreeError::WorktreeConflict { operation, summary } => {
            format!("Worktree {operation} conflict was aborted cleanly: {summary}")
        }
        WorktreeError::WorktreeOutsideRoot(_) => {
            "Task worktree is outside the configured task root.".to_owned()
        }
        WorktreeError::TargetBranchCheckedOut(_) => {
            "Default branch is checked out in an unsupported worktree.".to_owned()
        }
        WorktreeError::WorktreeLocked { .. } => "Worktree lock is busy.".to_owned(),
        WorktreeError::WorktreeMissing(_) => "Worktree path is missing.".to_owned(),
        WorktreeError::NotWorktree(_) => "Path is not a git worktree.".to_owned(),
        WorktreeError::InvalidCommit(detail) => format!("Invalid commit object id: {detail}"),
        WorktreeError::InvalidMessage(detail) => format!("Invalid commit message: {detail}"),
        WorktreeError::GitFailed {
            operation,
            exit_code,
            summary,
        } => format!("Git {operation} failed (exit {exit_code:?}): {summary}"),
        WorktreeError::Io { operation, .. } => {
            format!("Filesystem operation failed during worktree {stage}: {operation}.")
        }
        WorktreeError::Exec(_) => "Worktree command runner failed.".to_owned(),
    }
}

async fn cleanup_run_worktree(
    context: &CommandContext,
    events: &ExecEvents,
    redactor: &ExecRedactor,
    identity: &RunIdentity,
    delete_branch: bool,
) -> Result<crate::worktree::CleanupOutcome, WorktreeError> {
    let request =
        CleanupRequest::for_run(&identity.project_id, &identity.task_id, &identity.run_id)
            .with_delete_branch(delete_branch);
    let run_path = context
        .services
        .worktree()
        .run_worktree_path(&identity.project_id, &identity.task_id, &identity.run_id)
        .ok();
    if let Some(path) = &run_path {
        context.services.active_worktrees().unregister(path);
    }
    let result = context.services.worktree().cleanup(&request);
    let mut preserved = Vec::new();
    if let Ok(outcome) = &result {
        preserved.extend(outcome.preserved_dirty.iter().cloned());
        preserved.extend(outcome.preserved_other.iter().cloned());
    }
    // Orphaned worktrees left behind by a failed cleanup attempt are stripped of build outputs
    // too; the worktree itself (source/dirty files) is never removed here.
    if let Some(path) = &run_path
        && std::fs::symlink_metadata(path).is_ok()
        && !preserved.iter().any(|candidate| candidate == path)
    {
        preserved.push(path.clone());
    }
    let target_cleanups = context.services.cleanup_preserved_targets(&preserved);
    let outcome = result?;
    events
        .signal(
            "info",
            "cleanup",
            json!({
                "removed_worktrees": outcome.removed_worktrees.len(),
                "preserved_dirty": outcome.preserved_dirty.len(),
                "preserved_outside_root": outcome.preserved_outside_root.len(),
                "preserved_other": outcome.preserved_other.len(),
                "branch_present": outcome.branch_present,
                "build_targets_removed": target_cleanups
                    .iter()
                    .filter(|cleanup| cleanup.status == crate::cleanup::TargetCleanupStatus::Removed)
                    .count(),
                "scope": redactor.text("run", 64),
            }),
        )
        .await;
    Ok(outcome)
}

#[allow(clippy::too_many_arguments)]
async fn finish_failure(
    context: &CommandContext,
    events: &ExecEvents,
    redactor: &ExecRedactor,
    identity: &RunIdentity,
    mut acc: RunTaskResultBuilder,
    mut failure: ExecFailure,
    usage: Option<TokenUsage>,
    prepared: Option<&PreparedWorktree>,
    do_cleanup: bool,
) -> CommandExecutionResult {
    if context.cancellation.is_cancelled() {
        return cancelled_result(context);
    }
    if do_cleanup && let Some(prepared) = prepared {
        events.phase("cleanup").await;
        let delete_branch = !prepared.reused
            && matches!(
                &context.command.payload,
                atrium_contracts::worker::CommandPayload::RunTask(payload)
                    if super::orchestrator::is_read_only(payload)
            );
        if let Err(error) =
            cleanup_run_worktree(context, events, redactor, identity, delete_branch).await
        {
            failure = failure.with_diagnostic(
                "cleanup_error_kind",
                json!(worktree_error_kind(&error)),
                redactor,
            );
            events
                .log(
                    "warn",
                    format!(
                        "Worktree cleanup after failure did not complete: {}",
                        safe_worktree_message(&error, "cleanup")
                    ),
                )
                .await;
        }
    }
    if acc.summary.is_none() {
        acc.summary = Some(redactor.text(&format!("Run failed: {}", failure.message), 4000));
    }
    acc.failure = Some(failure.to_run_task_failure());
    let result = CommandResultPayload::RunTask(acc.build());
    events
        .signal("error", "failure", failure.event_fields())
        .await;
    events
        .signal(
            "error",
            "run.finished",
            json!({
                "status": "failed",
                "code": failure.code,
                "reason": failure.reason.as_str(),
                "classification": failure.classification.as_str(),
            }),
        )
        .await;
    events.phase("failed").await;
    failure_result(result, &failure, usage)
}

#[allow(clippy::too_many_arguments)]
async fn finish_success(
    context: &CommandContext,
    events: &ExecEvents,
    redactor: &ExecRedactor,
    identity: &RunIdentity,
    mut acc: RunTaskResultBuilder,
    usage: TokenUsage,
    prepared: &PreparedWorktree,
    proof_uploader: Option<Arc<dyn ProofRoundUploader>>,
) -> CommandExecutionResult {
    if context.cancellation.is_cancelled() {
        return cancelled_result(context);
    }
    let is_read_only = matches!(
        &context.command.payload,
        atrium_contracts::worker::CommandPayload::RunTask(payload)
            if super::orchestrator::is_read_only(payload)
    );
    if !is_read_only
        && let Err(failure) = upload_run_proof(
            context,
            events,
            redactor,
            &mut acc,
            prepared,
            proof_uploader,
        )
        .await
    {
        return finish_failure(
            context,
            events,
            redactor,
            identity,
            acc,
            failure,
            Some(usage),
            Some(prepared),
            true,
        )
        .await;
    }
    if context.cancellation.is_cancelled() {
        return cancelled_result(context);
    }
    events.phase("cleanup").await;
    let delete_branch = !prepared.reused
        && matches!(
            &context.command.payload,
            atrium_contracts::worker::CommandPayload::RunTask(payload)
                if super::orchestrator::is_read_only(payload)
        );
    if let Err(error) =
        cleanup_run_worktree(context, events, redactor, identity, delete_branch).await
    {
        let failure = ExecFailure::new(
            FailureReason::WorktreeFailed,
            "worktree_cleanup_failed",
            false,
            format!(
                "Worktree cleanup failed: {}",
                safe_worktree_message(&error, "cleanup")
            ),
            redactor,
        )
        .with_diagnostic("stage", json!("cleanup"), redactor)
        .with_diagnostic(
            "worktree_error_kind",
            json!(worktree_error_kind(&error)),
            redactor,
        );
        acc.failure = Some(failure.to_run_task_failure());
        if acc.summary.is_none() {
            acc.summary = Some(redactor.text(
                "Run failed: worktree cleanup failed after verify/review.",
                4000,
            ));
        }
        let result = CommandResultPayload::RunTask(acc.build());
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
        return failure_result(result, &failure, Some(usage));
    }
    let _ = prepared;
    if acc.summary.is_none() {
        acc.summary = Some(redactor.text("Run succeeded.", 4000));
    }
    let result = CommandResultPayload::RunTask(acc.build());
    events
        .signal("info", "run.finished", json!({ "status": "succeeded" }))
        .await;
    events.phase("completed").await;
    events.progress(1.0, "run completed").await;
    succeeded_result(result, Some(usage))
}

#[allow(clippy::too_many_lines)]
async fn upload_run_proof(
    context: &CommandContext,
    events: &ExecEvents,
    redactor: &ExecRedactor,
    acc: &mut RunTaskResultBuilder,
    prepared: &PreparedWorktree,
    proof_uploader: Option<Arc<dyn ProofRoundUploader>>,
) -> Result<(), ExecFailure> {
    let collected = match crate::proof::collect_worktree_proof(&prepared.path) {
        Ok(Some(collected)) => collected,
        Ok(None) => return Ok(()),
        Err(error) => {
            events
                .log(
                    "error",
                    format!("Proof artifact collection failed: {error}"),
                )
                .await;
            let failure = ExecFailure::new(
                FailureReason::ArtifactIoFailed,
                "proof_upload_failed",
                true,
                format!("Proof artifact collection failed: {error}"),
                redactor,
            )
            .with_diagnostic("stage", json!("proof_upload"), redactor);
            return Err(failure);
        }
    };
    if context.cancellation.is_cancelled() {
        return Err(ExecFailure::new(
            FailureReason::ArtifactIoFailed,
            "proof_upload_failed",
            true,
            "Proof upload was cancelled because the command was cancelled.",
            redactor,
        )
        .with_diagnostic("stage", json!("proof_upload"), redactor));
    }
    let request = match crate::proof::build_proof_upload_request(
        context.command.as_ref(),
        &collected,
        Some(redactor.config()),
    ) {
        Ok(request) => request,
        Err(error) => {
            let failure = ExecFailure::new(
                FailureReason::ArtifactIoFailed,
                "proof_upload_failed",
                error.retryable,
                format!("Proof round upload failed: {}", error.message),
                redactor,
            )
            .with_diagnostic("stage", json!("proof_upload"), redactor)
            .with_diagnostic(
                "proof_upload_category",
                json!(error.kind.as_str()),
                redactor,
            );
            return Err(failure);
        }
    };
    let artifact_refs = crate::proof::proof_artifact_refs(&collected);
    let artifact_count = request.artifacts.len();
    let uploader: Arc<dyn ProofRoundUploader> = match proof_uploader {
        Some(uploader) => uploader,
        None => Arc::new(HttpProofRoundUploader::from_config(
            context.services.config(),
        )),
    };
    events.phase("proof_upload").await;
    match uploader
        .upload_proof_round(request, context.cancellation.clone())
        .await
    {
        Ok(receipt) => {
            events
                .signal(
                    "info",
                    "proof.uploaded",
                    json!({
                        "round_id": receipt.round_id,
                        "round_number": receipt.round_number,
                        "artifact_count": artifact_count,
                        "artifact_ids": receipt.artifact_ids,
                    }),
                )
                .await;
            acc.artifacts.extend(artifact_refs);
            Ok(())
        }
        Err(error) => {
            events
                .signal(
                    "error",
                    "proof.upload_failed",
                    json!({
                        "category": error.kind.as_str(),
                        "retryable": error.retryable,
                        "message": redactor.text(&error.message, 500),
                    }),
                )
                .await;
            let failure = ExecFailure::new(
                FailureReason::ArtifactIoFailed,
                "proof_upload_failed",
                error.retryable,
                format!("Proof round upload failed: {}", error.message),
                redactor,
            )
            .with_diagnostic("stage", json!("proof_upload"), redactor)
            .with_diagnostic(
                "proof_upload_category",
                json!(error.kind.as_str()),
                redactor,
            );
            Err(failure)
        }
    }
}

fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

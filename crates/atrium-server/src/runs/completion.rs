//! Server-side run completion hook (P2-06).
//!
//! `RunsCompletionHook` implements [`crate::queue::CommandCompletionHook`] and is installed as the
//! default hook in `AppState`. `QueueService::complete_command` invokes it exactly once, inside
//! the transaction that stores the redacted worker result, so every task/run transition, review
//! decision, evidence event, audit row and follow-up command commits or rolls back atomically.
//! Identical duplicate result submissions replay the stored outcome without re-running the hook.

use atrium_contracts::domain::ReviewVerdict as WireReviewVerdict;
use atrium_contracts::validation::Validate;
use atrium_contracts::worker::{
    CommandError, ReviewDiagnosis, ReviewerOutcome, RunTaskFailure, RunTaskResult,
    is_protected_branch,
};
use atrium_core::{
    FailureReason, ReviewFeedbackLimits, ReviewVerdict, RunFailureClassifier, RunStatus, TaskKind,
    TaskStatus,
};
use serde_json::{Value, json};
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::queue::UpdateRunInput;
use crate::queue::tx::{enqueue_approved_merge_in_tx, enqueue_retry_in_tx};
use crate::queue::update_run_in_tx;
use crate::queue::{
    CommandCompletionHook, CommandCompletionStatus, CommandKind, CompletionContext,
    CompletionHookFuture, EnqueueMergeRunRequest, InsertReviewDecisionInput, QueueActor,
    QueueError, ReviewDecisionSource, ReviewDecisionVerdict, RunRecord, RunTransitionInput,
    TaskRecord, TaskReviewStateInput, TaskTransitionInput, insert_review_decision_in_tx,
    lock_run_in_tx, lock_task_in_tx, record_audit_in_tx, transition_run_in_tx,
    transition_task_in_tx, update_task_review_state_in_tx,
};
use crate::review::gate::{RejectionGateContext, SignatureEvidence, apply_rejection_gate_in_tx};
use crate::review::policy::{
    ProjectReviewSettings, ReviewPolicyConfig, auto_merge_permitted,
    load_project_review_settings_in_tx, map_command_error_reason, merge_policy_label,
    merge_target_permitted, proposed_classification_label,
};
use crate::runs::evidence::{
    append_run_event_in_tx, bound_identifier, persist_run_task_evidence_in_tx, redact_bounded,
};
use crate::runs::failure::{
    ConfigurationKind, apply_configuration_block_in_tx, apply_configuration_block_with_kind_in_tx,
    apply_infrastructure_failure_in_tx, command_error_configuration_kind,
    record_merge_infra_attempt_in_tx, reset_configuration_failure_streak_in_tx,
    run_task_failure_configuration_kind,
};
use crate::runs::result::{ParsedStoredResult, combine_feedback, parse_stored_result};

/// Default transactional worker command completion hook implementing the P2-06 run/review/merge
/// lifecycle.
#[derive(Debug, Clone, Default)]
pub struct RunsCompletionHook {
    config: ReviewPolicyConfig,
}

impl RunsCompletionHook {
    /// Creates a hook with default core review-feedback limits.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Overrides the review-feedback limits (tests inject stricter limits; production uses core
    /// defaults `(1, 12, 2)`).
    #[must_use]
    pub const fn with_review_limits(mut self, limits: ReviewFeedbackLimits) -> Self {
        self.config.feedback_limits = limits;
        self
    }

    /// Returns the active review policy configuration.
    #[must_use]
    pub const fn config(&self) -> ReviewPolicyConfig {
        self.config
    }
}

impl CommandCompletionHook for RunsCompletionHook {
    fn on_completed<'a>(
        &'a self,
        context: &'a CompletionContext,
        tx: &'a mut Transaction<'_, Postgres>,
    ) -> CompletionHookFuture<'a> {
        Box::pin(async move {
            let parsed = parse_stored_result(context)?;
            match context.kind {
                CommandKind::RunTask => {
                    Box::pin(self.handle_run_task(context, &parsed, tx, None)).await
                }
                CommandKind::MergeRun => self.handle_merge_run(context, &parsed, tx).await,
            }
        })
    }
}

/// No hook effects have been committed. Settle the original usage, keep
/// verification evidence and refund the attempt without applying a verdict.
pub(crate) async fn record_unavailable_result(
    tx: &mut Transaction<'_, Postgres>,
    context: &CompletionContext,
    reason: &'static str,
) -> Result<(), QueueError> {
    let parsed = parse_stored_result(context)?;
    crate::budgets::record_spend_after_run_completion(tx, context).await?;
    Box::pin(RunsCompletionHook::new().handle_run_task(context, &parsed, tx, Some(reason))).await
}

fn wire_findings_to_core(
    findings: &[atrium_contracts::domain::ReviewFinding],
) -> Vec<atrium_core::ReviewFinding> {
    findings.iter().cloned().map(Into::into).collect()
}

// Workers return a typed *failed* command for a genuine rejection. Accept only the
// negative verdict here; a failed command can never reach the approval path.
pub(super) fn verified_rejection<'a>(
    result: &'a RunTaskResult,
    configured_verify: Option<&str>,
) -> Option<&'a ReviewerOutcome> {
    let reviewer = result.reviewer.as_ref()?;
    let verify = result.verify.as_ref()?;
    let session = reviewer.session_id.as_deref()?.trim();
    (FailureReason::from(result.failure.as_ref()?.reason) == FailureReason::ReviewRejected
        && !session.is_empty()
        && result
            .agent
            .as_ref()
            .and_then(|a| a.session_id.as_deref())
            .map(str::trim)
            != Some(session)
        && !result.dirty_tree
        && verification_command_matches(Some(result), configured_verify)
        && !verify.timed_out
        && verify.exit_code == Some(0)
        && reviewer.verdict == Some(WireReviewVerdict::Reject)
        && reviewer.failure.is_none()
        && reviewer.validate().is_ok()
        && (!reviewer.findings.is_empty()
            || reviewer
                .feedback
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())))
    .then_some(reviewer)
}

fn merge_task_branch(run: &RunRecord, task: &TaskRecord) -> String {
    run.branch_name
        .clone()
        .or_else(|| task.branch_name.clone())
        .map(|branch| branch.trim().to_owned())
        .filter(|branch| !branch.is_empty())
        .unwrap_or_else(|| format!("atrium/task-{}", task.id))
}

/// Returns substantive escalation evidence only when the attached verification genuinely failed
/// with a non-zero exit code and ran the project's configured verify command.
///
/// Successful verification output, verification timeouts (infrastructure-shaped retries that must
/// never consume attempts or trigger escalation), mismatched verification commands and
/// verification with no failing exit code attached to an unrelated agent/worker failure must never
/// become a new failure hypothesis.
fn verification_command_matches(
    result: Option<&RunTaskResult>,
    configured_verify: Option<&str>,
) -> bool {
    let Some(verify) = result.and_then(|result| result.verify.as_ref()) else {
        return false;
    };
    let Some(configured) = configured_verify
        .map(str::trim)
        .filter(|configured| !configured.is_empty())
    else {
        return false;
    };
    verify.command.trim() == configured
}

fn failed_verification_escalation_evidence(
    result: Option<&RunTaskResult>,
    configured_verify: Option<&str>,
) -> Option<String> {
    let verify = result?.verify.as_ref()?;
    if verify.timed_out || verify.exit_code.is_none_or(|code| code == 0) {
        return None;
    }
    if !verification_command_matches(result, configured_verify) {
        return None;
    }
    (!verify.output.trim().is_empty()).then(|| verify.output.clone())
}

const VERIFY_COMMAND_MISMATCH_FEEDBACK: &str =
    "Verify evidence command does not match the project configuration.";

fn merge_command_payload(
    run_id: Uuid,
    task_id: Uuid,
    task_branch: &str,
    target_branch: &str,
) -> Value {
    json!({
        "run_id": run_id,
        "task_id": task_id,
        "task_branch": task_branch,
        "target_branch": target_branch,
    })
}

#[allow(clippy::too_many_lines)]
async fn mark_task_awaiting_review_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    branch_name: Option<&str>,
    reason: &str,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<TaskRecord, QueueError> {
    let mut current = task.clone();
    if let Some(branch) = branch_name
        .map(str::trim)
        .filter(|branch| !branch.is_empty())
        .map(|branch| bound_identifier(branch, 256))
        .filter(|branch| !branch.is_empty())
        && current.branch_name.as_deref() != Some(branch.as_str())
    {
        current = update_task_review_state_in_tx(
            tx,
            &TaskReviewStateInput {
                task_id: current.id,
                expected_revision: Some(current.revision),
                last_feedback_signature: None,
                same_signature_streak: None,
                needs_attention_reason: None,
                branch_name: Some(Some(branch)),
                retry_guidance: None,
                actor,
                now,
            },
        )
        .await?;
    }
    transition_task_in_tx(
        tx,
        &TaskTransitionInput {
            task_id: current.id,
            expected_status: Some(current.status),
            expected_revision: Some(current.revision),
            to: TaskStatus::Review,
            reason: Some(reason.to_owned()),
            attempt_budget: None,
            actor,
            now,
        },
    )
    .await
}

impl RunsCompletionHook {
    #[allow(clippy::too_many_lines)]
    async fn handle_run_task(
        &self,
        context: &CompletionContext,
        parsed: &ParsedStoredResult,
        tx: &mut Transaction<'_, Postgres>,
        unavailable: Option<&'static str>,
    ) -> Result<(), QueueError> {
        let run_id = context
            .run_id
            .ok_or(QueueError::Validation("run_task result requires a run id."))?;
        let task = lock_task_in_tx(tx, context.task_id)
            .await?
            .ok_or(QueueError::NotFound("task"))?;
        let run = lock_run_in_tx(tx, run_id)
            .await?
            .ok_or(QueueError::NotFound("run"))?;
        if run.task_id != task.id {
            return Err(QueueError::Validation(
                "run_task result run does not belong to the task.",
            ));
        }
        if task.project_id != context.project_id {
            return Err(QueueError::Validation(
                "run_task result project does not match the task project.",
            ));
        }
        if run.status.is_terminal() {
            return Err(QueueError::Conflict("Run already finished."));
        }
        if task.status != TaskStatus::Running {
            return Err(QueueError::Conflict("Task is not running."));
        }
        if !matches!(run.status, RunStatus::Starting | RunStatus::Running) {
            return Err(QueueError::Conflict("Run is not in an executable state."));
        }
        let now = context.recorded_at;
        let actor = context
            .worker_id
            .map_or(QueueActor::System, QueueActor::Worker);
        let run = if run.status == RunStatus::Starting {
            transition_run_in_tx(
                tx,
                &RunTransitionInput {
                    run_id: run.id,
                    expected_status: Some(RunStatus::Starting),
                    expected_revision: Some(run.revision),
                    to: RunStatus::Running,
                    failure_reason: None,
                    failure_feedback: None,
                    failure_message: None,
                    actor,
                    now,
                },
            )
            .await?
        } else {
            run
        };
        let project = load_project_review_settings_in_tx(tx, task.project_id).await?;
        if parsed.status == CommandCompletionStatus::Succeeded
            && let Some((head, settings)) =
                crate::queue::tx::existing_verification(tx, run.id).await?
        {
            let branch = format!("atrium/task-{}", task.id);
            if task.kind != TaskKind::Implementation
                || crate::queue::tx::verification_settings(
                    &project.default_branch,
                    project.verify_command.as_deref(),
                )
                .as_ref()
                    != Some(&settings)
                || !parsed.run_task.as_ref().is_some_and(|result| {
                    result.head_commit.as_ref() == Some(&head)
                        && result.branch_name.as_ref() == Some(&branch)
                        && result.base_branch.as_ref() == Some(&project.default_branch)
                        && result.base_commit.as_deref().is_some_and(|base| {
                            atrium_contracts::worker::is_full_commit_sha(base) && base != head
                        })
                        && result.agent.as_ref().is_none_or(|stats| {
                            stats.session_id.is_none()
                                && stats.model.is_none()
                                && stats.duration_ms.is_none()
                                && stats
                                    .stats
                                    .get("ai_usage")
                                    .and_then(|usage| usage.get("agent"))
                                    .is_none()
                        })
                        && result
                            .reviewer
                            .as_ref()
                            .and_then(|r| r.session_id.as_deref())
                            .is_some_and(|id| !id.trim().is_empty())
                        && result.verify.as_ref().is_some_and(|v| {
                            Some(v.command.as_str())
                                == project.verify_command.as_deref().map(str::trim)
                        })
                })
            {
                return Err(QueueError::Conflict(
                    "Verification evidence does not match the admitted task commit.",
                ));
            }
        }
        let mut repaired = parsed.clone();
        // Legacy workers left a withdrawn task failure in cancelled retries.
        // Keep the original receipt for replay and the verify step for evidence.
        if repaired.status == CommandCompletionStatus::Cancelled
            && repaired
                .error
                .as_ref()
                .is_some_and(|error| error.code == FailureReason::LeaseLost.as_str())
            && let Some(result) = repaired.run_task.as_mut()
        {
            result.failure = None;
        }
        let server_branch = task
            .branch_name
            .as_deref()
            .map(str::trim)
            .filter(|branch| !branch.is_empty())
            .map_or_else(|| format!("atrium/task-{}", task.id), str::to_owned);
        if let Some(result) = repaired.run_task.as_mut()
            && result
                .branch_name
                .as_deref()
                .is_none_or(|branch| branch.trim().is_empty() || branch.contains("[REDACTED]"))
        {
            result.branch_name = Some(server_branch);
        }
        let parsed = &repaired;
        let run =
            persist_run_task_evidence_in_tx(tx, context, &run, &task, parsed, actor, now).await?;
        if let Some(reason) = unavailable {
            // Usage has been settled by the budget hook. Retain the exact
            // worker receipt for replay and never convert this to an approval.
            sqlx::query("UPDATE worker_commands SET status='failed' WHERE id=$1")
                .bind(context.command_id)
                .execute(tx.as_mut())
                .await?;
            return apply_infrastructure_failure_in_tx(
                tx,
                run.id,
                task.id,
                FailureReason::ArtifactIoFailed,
                None,
                Some(reason),
                RunStatus::Failed,
                actor,
                now,
            )
            .await;
        }
        let result = parsed.run_task.as_ref();

        if parsed.status != CommandCompletionStatus::Succeeded {
            if parsed.status == CommandCompletionStatus::Failed
                && task.kind == TaskKind::Implementation
                && let Some(result) = result
                && let Some(reviewer) =
                    verified_rejection(result, project.verify_command.as_deref())
            {
                let diagnosis = if project.review_policy == atrium_core::MergePolicy::FullAutonomy {
                    super::feedback::authorized_diagnosis(tx, context, result).await?
                } else {
                    None
                };
                return self
                    .handle_reviewer_rejection(
                        tx, &run, &task, &project, reviewer, diagnosis, actor, now,
                    )
                    .await;
            }
            // Older workers could leave a stale nested verify failure in a
            // cancelled usage retry. A lost renewal acknowledgement can
            // reach the server while its lease is still active.
            if parsed.status == CommandCompletionStatus::Failed
                && let Some(failure) = result.and_then(|result| result.failure.as_ref())
            {
                self.dispatch_task_failure(
                    tx,
                    context,
                    &run,
                    &task,
                    failure,
                    result,
                    project.verify_command.as_deref(),
                    actor,
                )
                .await?;
                return Ok(());
            }
            if let Some(error) = parsed.error.as_ref() {
                self.dispatch_command_error(
                    tx,
                    context,
                    &run,
                    &task,
                    error,
                    result,
                    parsed.status,
                    project.verify_command.as_deref(),
                    actor,
                )
                .await?;
                return Ok(());
            }
            // Cancelled without an error object: never consume a task attempt; retry on the
            // infrastructure budget with a typed reason.
            dispatch_run_task_failure_in_tx(
                tx,
                &run,
                &task,
                FailureReason::Infrastructure,
                ConfigurationKind::Local,
                None,
                None,
                None,
                None,
                Some("Command was cancelled before completion.".to_owned()),
                Some("Command was cancelled before completion.".to_owned()),
                if parsed.status == CommandCompletionStatus::Cancelled {
                    RunStatus::Cancelled
                } else {
                    RunStatus::Failed
                },
                self.config.feedback_limits,
                actor,
                context,
            )
            .await?;
            return Ok(());
        }

        let Some(result) = result else {
            return Err(QueueError::Validation(
                "Succeeded run_task result is missing its result payload.",
            ));
        };
        if let Some(failure) = result.failure.as_ref() {
            self.dispatch_task_failure(
                tx,
                context,
                &run,
                &task,
                failure,
                Some(result),
                project.verify_command.as_deref(),
                actor,
            )
            .await?;
            return Ok(());
        }
        if task.kind == TaskKind::Audit && !result.dirty_tree {
            let updated_task = transition_task_in_tx(
                tx,
                &TaskTransitionInput {
                    task_id: task.id,
                    expected_status: Some(TaskStatus::Running),
                    expected_revision: Some(task.revision),
                    to: TaskStatus::Done,
                    reason: Some("audit_completed".to_owned()),
                    attempt_budget: None,
                    actor,
                    now,
                },
            )
            .await?;
            let updated_run = transition_run_in_tx(
                tx,
                &RunTransitionInput {
                    run_id: run.id,
                    expected_status: Some(run.status),
                    expected_revision: Some(run.revision),
                    to: RunStatus::Succeeded,
                    failure_reason: None,
                    failure_feedback: None,
                    failure_message: None,
                    actor,
                    now,
                },
            )
            .await?;
            append_run_event_in_tx(
                tx,
                task.project_id,
                task.id,
                run.id,
                context.worker_id,
                "run.completed",
                json!({
                    "task_status": updated_task.status.as_str(),
                    "run_status": updated_run.status.as_str(),
                    "summary": result.summary.as_deref().map(|text| redact_bounded(text, 2_000)),
                }),
                actor,
                now,
                Some(updated_run.revision),
            )
            .await?;
            record_audit_in_tx(
                tx,
                actor,
                "run.audit_completed",
                Some(task.project_id),
                "task",
                task.id,
                json!({ "run_id": run.id, "task_kind": "audit" }),
            )
            .await?;
            let _ = crate::knowledge::learning::propose_run_learning_in_tx(
                tx,
                &task,
                run.id,
                run.attempt_number,
                result,
                now,
            )
            .await?;
            reset_configuration_failure_streak_in_tx(tx, task.project_id, now).await?;
            return Ok(());
        }
        if let Some(reviewer) = result.reviewer.as_ref() {
            if let Some(failure) = reviewer.failure.as_ref() {
                let message = format!(
                    "Reviewer failed ({}): {}",
                    failure.code.trim(),
                    failure.message.trim()
                );
                let kind =
                    command_error_configuration_kind(failure).with_receipt(&context.stored_result);
                apply_configuration_block_with_kind_in_tx(
                    tx,
                    run.id,
                    task.id,
                    FailureReason::ReviewerConfigFailed,
                    Some(&message),
                    kind,
                    actor,
                    now,
                )
                .await?;
                return Ok(());
            }
            if reviewer.verdict == Some(WireReviewVerdict::Error) {
                apply_configuration_block_in_tx(
                    tx,
                    run.id,
                    task.id,
                    FailureReason::ReviewerConfigFailed,
                    Some("Reviewer returned an error verdict."),
                    actor,
                    now,
                )
                .await?;
                return Ok(());
            }
        }
        if result.dirty_tree {
            let feedback = result
                .summary
                .clone()
                .or_else(|| result.diff_summary.clone())
                .filter(|text| !text.trim().is_empty())
                .or_else(|| Some("Worktree was dirty at result time.".to_owned()));
            let diagnostic = Some("Worktree left dirty after run.".to_owned());
            dispatch_run_task_failure_in_tx(
                tx,
                &run,
                &task,
                FailureReason::VerifyDirtyTree,
                ConfigurationKind::Local,
                None,
                None,
                result
                    .agent
                    .as_ref()
                    .and_then(|agent| agent.model.as_deref()),
                feedback.clone(),
                feedback.clone(),
                diagnostic,
                RunStatus::Failed,
                self.config.feedback_limits,
                actor,
                context,
            )
            .await?;
            return Ok(());
        }

        let Some(configured_verify) = project.verify_command.as_deref() else {
            apply_configuration_block_in_tx(
                tx,
                run.id,
                task.id,
                FailureReason::ConfigurationFailed,
                Some("Project verify_command is missing."),
                actor,
                now,
            )
            .await?;
            return Ok(());
        };
        let Some(verify) = result.verify.as_ref() else {
            apply_configuration_block_in_tx(
                tx,
                run.id,
                task.id,
                FailureReason::ConfigurationFailed,
                Some("Run result is missing verify evidence."),
                actor,
                now,
            )
            .await?;
            return Ok(());
        };
        if verify.command.trim().is_empty() || verify.command.trim() != configured_verify {
            apply_configuration_block_in_tx(
                tx,
                run.id,
                task.id,
                FailureReason::ConfigurationFailed,
                Some("Verify evidence command does not match the project configuration."),
                actor,
                now,
            )
            .await?;
            return Ok(());
        }
        let verify_passed = verify.exit_code == Some(0) && !verify.timed_out;
        if !verify_passed {
            let decision_feedback = if verify.output.trim().is_empty() {
                Some(format!(
                    "Verify command failed with exit code {:?}.",
                    verify.exit_code
                ))
            } else {
                Some(verify.output.clone())
            };
            let diagnostic = Some(if verify.timed_out {
                "Verify command timed out.".to_owned()
            } else {
                format!("Verify command exited with {:?}.", verify.exit_code)
            });
            let classifier_feedback = combine_feedback(&[
                decision_feedback.as_deref(),
                Some(verify.command.as_str()),
                result.summary.as_deref(),
            ]);
            // A timed-out verify command is an infrastructure timeout: it must never consume a
            // task attempt, never stop the repeated-failure gate and never trigger escalation.
            // Otherwise escalation requires substantive failed verification evidence.
            let failure_reason = if verify.timed_out {
                FailureReason::Timeout
            } else if atrium_core::is_verify_unavailable(verify.exit_code, &verify.output) {
                FailureReason::VerificationUnavailable
            } else {
                FailureReason::VerifyFailed
            };
            let escalation_evidence =
                failed_verification_escalation_evidence(Some(result), Some(configured_verify));
            dispatch_run_task_failure_in_tx(
                tx,
                &run,
                &task,
                failure_reason,
                ConfigurationKind::Local,
                None,
                escalation_evidence,
                result
                    .agent
                    .as_ref()
                    .and_then(|agent| agent.model.as_deref()),
                decision_feedback,
                classifier_feedback,
                diagnostic,
                RunStatus::Failed,
                self.config.feedback_limits,
                actor,
                context,
            )
            .await?;
            return Ok(());
        }

        let Some(reviewer) = result.reviewer.as_ref() else {
            apply_configuration_block_in_tx(
                tx,
                run.id,
                task.id,
                FailureReason::ReviewerConfigFailed,
                Some("Run result is missing reviewer outcome."),
                actor,
                now,
            )
            .await?;
            return Ok(());
        };
        let Some(verdict) = reviewer.verdict else {
            apply_configuration_block_in_tx(
                tx,
                run.id,
                task.id,
                FailureReason::ReviewerConfigFailed,
                Some("Reviewer outcome is missing a verdict."),
                actor,
                now,
            )
            .await?;
            return Ok(());
        };
        match verdict {
            WireReviewVerdict::Error => Err(QueueError::Internal(
                "reviewer error verdict should have blocked earlier",
            )),
            WireReviewVerdict::Reject => {
                self.handle_reviewer_rejection(
                    tx, &run, &task, &project, reviewer, None, actor, now,
                )
                .await
            }
            WireReviewVerdict::Approve => {
                self.handle_reviewer_approval(
                    tx,
                    context,
                    &run,
                    &task,
                    &project,
                    result,
                    reviewer,
                    verify.exit_code,
                    actor,
                    now,
                )
                .await
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn handle_reviewer_rejection(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        run: &RunRecord,
        task: &TaskRecord,
        project: &ProjectReviewSettings,
        reviewer: &ReviewerOutcome,
        diagnosis: Option<ReviewDiagnosis>,
        actor: QueueActor,
        now: OffsetDateTime,
    ) -> Result<(), QueueError> {
        let feedback = reviewer
            .feedback
            .clone()
            .or_else(|| reviewer.summary.clone());
        let mut policy = json!({
            "decision": "reviewer_reject",
            "review_policy": merge_policy_label(project.review_policy),
            "task_kind": task.kind.as_str(),
            "verify_exit_code": 0,
            "reviewer_session_id": reviewer.session_id.as_deref().map(|id| redact_bounded(id, 512)),
            "reviewer_summary": reviewer.summary.as_deref().map(|text| redact_bounded(text, 2_000)),
        });
        // Advice is separate from the signature: rewording it must not buy another retry.
        if let Some(mut advice) = diagnosis {
            advice.guidance = redact_bounded(&advice.guidance, 2_000);
            policy["review_diagnosis"] = json!(advice);
        }
        apply_rejection_gate_in_tx(
            tx,
            RejectionGateContext {
                run_id: run.id,
                task_id: task.id,
                source: ReviewDecisionSource::ReviewerAgent,
                actor_account_id: None,
                decision_verdict: ReviewDecisionVerdict::Reject,
                feedback: feedback.clone(),
                findings: wire_findings_to_core(&reviewer.findings),
                signature: SignatureEvidence {
                    verdict: ReviewVerdict::Reject,
                    error_code: None,
                    summary: reviewer.summary.clone(),
                    error: None,
                    feedback: reviewer.feedback.clone(),
                },
                failure_reason: FailureReason::ReviewRejected,
                failure_feedback: feedback,
                policy_snapshot: policy,
                limits: self.config.feedback_limits,
                actor,
                now,
            },
        )
        .await?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    async fn handle_reviewer_approval(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        context: &CompletionContext,
        run: &RunRecord,
        task: &TaskRecord,
        project: &ProjectReviewSettings,
        result: &RunTaskResult,
        reviewer: &ReviewerOutcome,
        verify_exit_code: Option<i32>,
        actor: QueueActor,
        now: OffsetDateTime,
    ) -> Result<(), QueueError> {
        let findings_json = serde_json::to_value(&reviewer.findings)
            .map_err(|_| QueueError::Internal("review findings encoding"))?;
        // Retain the identity of the reviewed change, and the result of the
        // session comparison without duplicating any builder session data.
        // A prepared commit has no builder; admission pins the head and
        // explicitly excludes builder output on this path.
        let adopted_head = crate::queue::tx::verified_existing_head(tx, run.id).await?;
        let builder = result
            .agent
            .as_ref()
            .and_then(|agent| agent.session_id.as_deref())
            .map(str::trim)
            .filter(|id| !id.is_empty() && !id.contains("[REDACTED]"));
        let independent = reviewer
            .session_id
            .as_deref()
            .map(str::trim)
            .is_some_and(|id| {
                !id.is_empty()
                    && !id.contains("[REDACTED]")
                    && (builder.is_some_and(|builder| builder != id)
                        || (adopted_head.is_some()
                            && adopted_head == run.head_commit
                            && builder.is_none()))
            });
        if project.protected_integration && task.kind == TaskKind::Implementation && !independent {
            return apply_configuration_block_in_tx(
                tx,
                run.id,
                task.id,
                FailureReason::ReviewerConfigFailed,
                Some("Protected publication requires a verifiable independent reviewer session."),
                actor,
                now,
            )
            .await;
        }
        let decision = insert_review_decision_in_tx(
            tx,
            &InsertReviewDecisionInput {
                run_id: run.id,
                task_id: task.id,
                source: ReviewDecisionSource::ReviewerAgent,
                actor_account_id: None,
                verdict: ReviewDecisionVerdict::Approve,
                feedback: reviewer.feedback.clone(),
                feedback_signature: None,
                findings: findings_json,
                policy_snapshot: json!({
                    "decision": "reviewer_approve",
                    "independent_review": independent,
                    "approved_base": run.base_commit,
                    "approved_head": run.head_commit,
                    "review_policy": merge_policy_label(project.review_policy),
                    "task_kind": task.kind.as_str(),
                    "verify_exit_code": verify_exit_code,
                    "dirty_tree": false,
                    "reviewer_session_id": reviewer.session_id.as_deref().map(|id| redact_bounded(id, 512)),
                    "reviewer_summary": reviewer.summary.as_deref().map(|text| redact_bounded(text, 2_000)),
                }),
                actor,
                now,
            },
        )
        .await?;
        let _ = crate::knowledge::learning::propose_run_learning_in_tx(
            tx,
            task,
            run.id,
            run.attempt_number,
            result,
            now,
        )
        .await?;
        // S-3: autonomy-linked work is never auto-approved, even if the project is currently in
        // full-autonomy review mode. It waits for a human decision on the autonomy review surface.
        let autonomy_linked = task.autonomy_session_id.is_some();
        let auto_merge = !autonomy_linked
            && adopted_head.is_none()
            && auto_merge_permitted(task.kind, project.review_policy, true, true, false);
        if auto_merge {
            if !merge_target_permitted(&project.default_branch) {
                apply_configuration_block_in_tx(
                    tx,
                    run.id,
                    task.id,
                    FailureReason::ConfigurationFailed,
                    Some("Merge target branch is protected or invalid."),
                    actor,
                    now,
                )
                .await?;
                return Ok(());
            }
            let updated_task = mark_task_awaiting_review_in_tx(
                tx,
                task,
                result.branch_name.as_deref(),
                "awaiting_merge",
                actor,
                now,
            )
            .await?;
            let task_branch = merge_task_branch(run, &updated_task);
            let target_branch = project.default_branch.trim().to_owned();
            let enqueue = enqueue_approved_merge_in_tx(
                tx,
                &EnqueueMergeRunRequest {
                    run_id: run.id,
                    idempotency_key: None,
                    payload: merge_command_payload(
                        run.id,
                        updated_task.id,
                        &task_branch,
                        &target_branch,
                    ),
                    priority: None,
                    actor,
                    now,
                },
            )
            .await?;
            append_run_event_in_tx(
                tx,
                task.project_id,
                task.id,
                run.id,
                context.worker_id,
                "merge.enqueued",
                json!({
                    "decision_id": decision.id,
                    "reviewer_verdict": "approve",
                    "review_policy": merge_policy_label(project.review_policy),
                    "task_kind": task.kind.as_str(),
                    "task_status": updated_task.status.as_str(),
                    "run_status": run.status.as_str(),
                    "merge_command_id": enqueue.command.id,
                    "target_branch": target_branch,
                    "task_branch": task_branch,
                    "source": "full_autonomy",
                }),
                actor,
                now,
                Some(run.revision),
            )
            .await?;
            record_audit_in_tx(
                tx,
                actor,
                "review.merge_enqueued",
                Some(task.project_id),
                "run",
                run.id,
                json!({
                    "task_id": task.id,
                    "decision_id": decision.id,
                    "merge_command_id": enqueue.command.id,
                    "target_branch": target_branch,
                    "task_branch": task_branch,
                    "replayed": enqueue.replayed,
                }),
            )
            .await?;
        } else {
            let updated_task = mark_task_awaiting_review_in_tx(
                tx,
                task,
                result.branch_name.as_deref(),
                "awaiting_human_review",
                actor,
                now,
            )
            .await?;
            let waiting_run = transition_run_in_tx(
                tx,
                &RunTransitionInput {
                    run_id: run.id,
                    expected_status: Some(run.status),
                    expected_revision: Some(run.revision),
                    to: RunStatus::WaitingForApproval,
                    failure_reason: None,
                    failure_feedback: None,
                    failure_message: None,
                    actor,
                    now,
                },
            )
            .await?;
            append_run_event_in_tx(
                tx,
                task.project_id,
                task.id,
                run.id,
                context.worker_id,
                "review.awaiting_human",
                json!({
                    "decision_id": decision.id,
                    "reviewer_verdict": "approve",
                    "review_policy": merge_policy_label(project.review_policy),
                    "task_kind": task.kind.as_str(),
                    "task_status": updated_task.status.as_str(),
                    "run_status": waiting_run.status.as_str(),
                    "autonomy_linked": autonomy_linked,
                }),
                actor,
                now,
                Some(waiting_run.revision),
            )
            .await?;
            record_audit_in_tx(
                tx,
                actor,
                "review.awaiting_human",
                Some(task.project_id),
                "run",
                run.id,
                json!({
                    "task_id": task.id,
                    "decision_id": decision.id,
                    "task_kind": task.kind.as_str(),
                    "review_policy": merge_policy_label(project.review_policy),
                    "autonomy_linked": autonomy_linked,
                }),
            )
            .await?;
        }
        reset_configuration_failure_streak_in_tx(tx, task.project_id, now).await?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn dispatch_task_failure(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        context: &CompletionContext,
        run: &RunRecord,
        task: &TaskRecord,
        failure: &RunTaskFailure,
        result: Option<&RunTaskResult>,
        configured_verify: Option<&str>,
        actor: QueueActor,
    ) -> Result<(), QueueError> {
        let verify_output = result
            .and_then(|result| result.verify.as_ref())
            .map(|verify| verify.output.as_str());
        let diagnostics = serde_json::to_string(&Value::Object(failure.diagnostics.clone())).ok();
        let classifier_feedback = combine_feedback(&[
            Some(failure.message.as_str()),
            verify_output,
            diagnostics.as_deref(),
        ]);
        let mut core_reason: FailureReason = failure.reason.into();
        // Verification timeout/unavailability evidence is authoritative even if an older worker
        // mislabeled the reason as `VerifyFailed`: infrastructure failures never spend a task
        // attempt.
        if core_reason == FailureReason::VerifyFailed
            && let Some(verify) = result.and_then(|result| result.verify.as_ref())
        {
            if verify.timed_out {
                core_reason = FailureReason::Timeout;
            } else if atrium_core::is_verify_unavailable(verify.exit_code, &verify.output) {
                core_reason = FailureReason::VerificationUnavailable;
            }
        }
        let decision_feedback = if core_reason == FailureReason::VerifyFailed {
            if result.and_then(|result| result.verify.as_ref()).is_some()
                && !verification_command_matches(result, configured_verify)
            {
                // Mismatched command evidence must not seed persisted hypothesis history and
                // thereby consume or block the task's single escalation later.
                Some(VERIFY_COMMAND_MISMATCH_FEEDBACK.to_owned())
            } else {
                verify_output
                    .filter(|text| !text.trim().is_empty())
                    .map(str::to_owned)
                    .or_else(|| Some(failure.message.clone()))
            }
        } else {
            Some(failure.message.clone())
        };
        let diagnostic = Some(redact_bounded(&failure.message, 1_000));
        let configuration_kind = run_task_failure_configuration_kind(failure);
        // Genuinely failed substantive verification output is the only escalation hypothesis
        // source; generic worker failure messages, synthetic exit-code diagnostics and successful
        // verification accompanying an unrelated failure fail closed.
        let escalation_evidence =
            failed_verification_escalation_evidence(result, configured_verify);
        dispatch_run_task_failure_in_tx(
            tx,
            run,
            task,
            core_reason,
            configuration_kind,
            Some(proposed_classification_label(failure.classification)),
            escalation_evidence,
            result
                .and_then(|result| result.agent.as_ref())
                .and_then(|agent| agent.model.as_deref()),
            decision_feedback,
            classifier_feedback,
            diagnostic,
            RunStatus::Failed,
            self.config.feedback_limits,
            actor,
            context,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn dispatch_command_error(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        context: &CompletionContext,
        run: &RunRecord,
        task: &TaskRecord,
        error: &CommandError,
        result: Option<&RunTaskResult>,
        status: CommandCompletionStatus,
        configured_verify: Option<&str>,
        actor: QueueActor,
    ) -> Result<(), QueueError> {
        let mut reason = map_command_error_reason(error);
        if reason == FailureReason::VerifyFailed
            && let Some(verify) = result.and_then(|result| result.verify.as_ref())
        {
            if verify.timed_out {
                reason = FailureReason::Timeout;
            } else if atrium_core::is_verify_unavailable(verify.exit_code, &verify.output) {
                reason = FailureReason::VerificationUnavailable;
            }
        }
        // A cancelled delivery can carry an older handler error as well as a
        // stale nested failure. Preserve typed infrastructure reasons (e.g.
        // lease_lost), but never turn cancellation into a rejection or a
        // configuration block.
        if status == CommandCompletionStatus::Cancelled && !reason.is_infrastructure() {
            reason = FailureReason::Infrastructure;
        }
        let configuration_kind = command_error_configuration_kind(error);
        let verify_output = result
            .and_then(|result| result.verify.as_ref())
            .map(|verify| verify.output.as_str());
        let summary = result.and_then(|result| result.summary.as_deref());
        let diag = serde_json::to_string(&Value::Object(error.details.clone())).ok();
        let classifier_feedback = combine_feedback(&[
            Some(error.message.as_str()),
            verify_output,
            diag.as_deref(),
            summary,
        ]);
        let decision_feedback = if reason == FailureReason::VerifyFailed
            && result.and_then(|result| result.verify.as_ref()).is_some()
            && !verification_command_matches(result, configured_verify)
        {
            Some(VERIFY_COMMAND_MISMATCH_FEEDBACK.to_owned())
        } else {
            verify_output
                .filter(|text| !text.trim().is_empty())
                .map(str::to_owned)
                .or_else(|| Some(error.message.clone()))
        };
        let diagnostic = Some(redact_bounded(&error.message, 1_000));
        // Escalation hypotheses must come from genuinely failed substantive verification evidence,
        // not a generic worker error message, the synthetic verify diagnostic, or successful
        // verification output accompanying an unrelated command error.
        let escalation_evidence =
            failed_verification_escalation_evidence(result, configured_verify);
        dispatch_run_task_failure_in_tx(
            tx,
            run,
            task,
            reason,
            configuration_kind,
            Some(proposed_classification_label(error.classification)),
            escalation_evidence,
            result
                .and_then(|result| result.agent.as_ref())
                .and_then(|agent| agent.model.as_deref()),
            decision_feedback,
            classifier_feedback,
            diagnostic,
            if status == CommandCompletionStatus::Cancelled {
                RunStatus::Cancelled
            } else {
                RunStatus::Failed
            },
            self.config.feedback_limits,
            actor,
            context,
        )
        .await
    }

    #[allow(clippy::too_many_lines)]
    async fn handle_merge_run(
        &self,
        context: &CompletionContext,
        parsed: &ParsedStoredResult,
        tx: &mut Transaction<'_, Postgres>,
    ) -> Result<(), QueueError> {
        let run_id = context.run_id.ok_or(QueueError::Validation(
            "merge_run result requires a run id.",
        ))?;
        let task_id: Option<Uuid> = sqlx::query_scalar("SELECT task_id FROM runs WHERE id = $1")
            .bind(run_id)
            .fetch_optional(tx.as_mut())
            .await?;
        let task_id = task_id.ok_or(QueueError::NotFound("run"))?;
        let task = lock_task_in_tx(tx, task_id)
            .await?
            .ok_or(QueueError::NotFound("task"))?;
        let run = lock_run_in_tx(tx, run_id)
            .await?
            .ok_or(QueueError::NotFound("run"))?;
        if task.id != context.task_id || task.project_id != context.project_id {
            return Err(QueueError::Validation(
                "merge_run result task/project mismatch.",
            ));
        }
        let now = context.recorded_at;
        let actor = context
            .worker_id
            .map_or(QueueActor::System, QueueActor::Worker);
        let project = load_project_review_settings_in_tx(tx, task.project_id).await?;
        if run.status == RunStatus::Succeeded
            && (task.status == TaskStatus::Done
                || (task.status == TaskStatus::Blocked
                    && run.merge_commit.is_some()
                    && crate::acceptance::has_plan(tx, task.id).await?))
        {
            return Ok(());
        }
        if task.status != TaskStatus::Review {
            return Err(QueueError::Conflict("Task is not awaiting merge."));
        }
        if run.status.is_terminal() {
            return Err(QueueError::Conflict("Run already finished."));
        }
        let result = parsed.merge_run.as_ref();
        let adopted = crate::queue::tx::existing_verification(tx, run.id).await?;
        let outcome_error = result
            .and_then(|result| result.failure.as_ref())
            .or(parsed.error.as_ref());
        let reason_text = result
            .and_then(|result| result.failure_reason.as_deref())
            .map(str::to_owned)
            .or_else(|| outcome_error.map(|error| error.message.clone()));
        let conflict = result.is_some_and(|result| result.conflict.is_some())
            || outcome_error
                .is_some_and(|error| error.code.to_ascii_lowercase().contains("conflict"))
            || reason_text
                .as_deref()
                .is_some_and(|text| text.to_ascii_lowercase().contains("conflict"));
        let success = parsed.status == CommandCompletionStatus::Succeeded
            && outcome_error.is_none()
            && !conflict
            && result.is_some_and(|result| {
                result.merged
                    && result
                        .merge_commit
                        .as_deref()
                        .is_some_and(|commit| !commit.trim().is_empty())
                    && result.failure_reason.is_none()
            });

        if success {
            let Some(result) = result else {
                return Err(QueueError::Validation(
                    "Succeeded merge_run result is missing its result payload.",
                ));
            };
            let target_branch = result.target_branch.trim();
            if let Some((head, settings)) = &adopted
                && (run.head_commit.as_ref() != Some(head)
                    || crate::queue::tx::verification_settings(
                        &project.default_branch,
                        project.verify_command.as_deref(),
                    )
                    .as_ref()
                        != Some(settings)
                    || run.base_branch.as_ref() != Some(&project.default_branch)
                    || result.task_branch.as_ref() != Some(&format!("atrium/task-{}", task.id))
                    || !result
                        .merge_commit
                        .as_deref()
                        .is_some_and(atrium_contracts::worker::is_full_commit_sha)
                    || !result
                        .target_head
                        .as_deref()
                        .is_some_and(atrium_contracts::worker::is_full_commit_sha))
            {
                return Err(QueueError::Conflict(
                    "Invalid merge evidence for adopted task.",
                ));
            }
            if !merge_target_permitted(target_branch)
                || target_branch != project.default_branch.trim()
            {
                return Err(QueueError::Conflict(
                    "Merge result target does not match the project default branch.",
                ));
            }
            if let Some(task_branch) = result.task_branch.as_deref() {
                let trimmed = task_branch.trim();
                if trimmed.is_empty() || trimmed == target_branch || is_protected_branch(trimmed) {
                    return Err(QueueError::Validation(
                        "Merge result task branch is invalid.",
                    ));
                }
            }
            let Some(merge_commit) = result
                .merge_commit
                .as_deref()
                .map(str::trim)
                .filter(|commit| !commit.is_empty())
            else {
                return Err(QueueError::Validation(
                    "Successful merge result requires merge_commit.",
                ));
            };
            let merge_commit = bound_identifier(merge_commit, 128);
            // The queue holds the evidence or has requested recovery. Keep
            // the actual commit and require independent acceptance before Done.
            let updated_run = update_run_in_tx(
                tx,
                &UpdateRunInput {
                    run_id: run.id,
                    expected_revision: Some(run.revision),
                    branch_name: None,
                    base_branch: None,
                    base_commit: None,
                    head_commit: None,
                    merge_commit: Some(Some(merge_commit.clone())),
                    verify_command: None,
                    verify_exit_code: None,
                    verify_output: None,
                    tokens_in: None,
                    tokens_out: None,
                    cost_usd: None,
                    started_at: None,
                    finished_at: None,
                    actor,
                    now,
                },
            )
            .await?;
            let mut current_run = updated_run;
            if matches!(
                current_run.status,
                RunStatus::Starting | RunStatus::WaitingForApproval
            ) {
                current_run = transition_run_in_tx(
                    tx,
                    &RunTransitionInput {
                        run_id: current_run.id,
                        expected_status: Some(current_run.status),
                        expected_revision: Some(current_run.revision),
                        to: RunStatus::Running,
                        failure_reason: None,
                        failure_feedback: None,
                        failure_message: None,
                        actor,
                        now,
                    },
                )
                .await?;
            }
            if current_run.status != RunStatus::Running {
                return Err(QueueError::Conflict(
                    "Run is not awaiting merge completion.",
                ));
            }
            let succeeded_run = transition_run_in_tx(
                tx,
                &RunTransitionInput {
                    run_id: current_run.id,
                    expected_status: Some(RunStatus::Running),
                    expected_revision: Some(current_run.revision),
                    to: RunStatus::Succeeded,
                    failure_reason: None,
                    failure_feedback: None,
                    failure_message: None,
                    actor,
                    now,
                },
            )
            .await?;
            let done_task = transition_task_in_tx(
                tx,
                &TaskTransitionInput {
                    task_id: task.id,
                    expected_status: Some(TaskStatus::Review),
                    expected_revision: Some(task.revision),
                    to: TaskStatus::Done,
                    reason: Some("merged".to_owned()),
                    attempt_budget: None,
                    actor,
                    now,
                },
            )
            .await?;
            append_run_event_in_tx(
                tx,
                task.project_id,
                task.id,
                run.id,
                context.worker_id,
                "merge.completed",
                json!({
                    "target_branch": target_branch,
                    "task_branch": result.task_branch.as_deref().map(|value| bound_identifier(value, 256)),
                    "merge_commit": merge_commit,
                    "target_head": result.target_head.as_deref().map(|value| bound_identifier(value, 128)),
                    "post_merge_status": result.post_merge_status.as_deref().map(|value| redact_bounded(value, 128)),
                    "task_status": done_task.status.as_str(),
                    "run_status": succeeded_run.status.as_str(),
                }),
                actor,
                now,
                Some(succeeded_run.revision),
            )
            .await?;
            record_audit_in_tx(
                tx,
                actor,
                "merge.completed",
                Some(task.project_id),
                "run",
                run.id,
                json!({
                    "task_id": task.id,
                    "target_branch": target_branch,
                    "merge_commit": merge_commit,
                    "target_head": result.target_head.as_deref().map(|value| bound_identifier(value, 128)),
                    "task_status": done_task.status.as_str(),
                    "run_status": succeeded_run.status.as_str(),
                }),
            )
            .await?;
            reset_configuration_failure_streak_in_tx(tx, task.project_id, now).await?;
            return Ok(());
        }

        if parsed.status == CommandCompletionStatus::Succeeded && !conflict {
            return Err(QueueError::Validation(
                "Succeeded merge_run result must report merged=true with merge_commit.",
            ));
        }

        if conflict {
            let conflict_message = result
                .and_then(|result| result.conflict.as_ref())
                .and_then(|conflict| conflict.message.clone())
                .or_else(|| reason_text.clone())
                .unwrap_or_else(|| "Merge conflict; target branch was left unchanged.".to_owned());
            let conflict_message = redact_bounded(&conflict_message, 1_000);
            // Merge conflicts are usually caused by concurrent tasks touching the same files.
            // Return the task to Ready with explicit guidance and let the coding agent resolve
            // the conflict on its next attempt while the agent attempt budget allows it. Only
            // block for attention once the budget is exhausted.
            let mut next_command_id = None;
            let updated_task = if adopted.is_none() && task.attempts_used < task.max_attempts {
                let guidance = redact_bounded(
                    &format!(
                        "The automatic merge into `{}` conflicted and the target branch was left unchanged. Sync the latest `{}` into the task branch, resolve every merge conflict marker while preserving all required changes from both sides, run verification again, and commit a clean worktree.\nConflict: {}",
                        project.default_branch.trim(),
                        project.default_branch.trim(),
                        conflict_message
                    ),
                    16_000,
                );
                let review_state = update_task_review_state_in_tx(
                    tx,
                    &TaskReviewStateInput {
                        task_id: task.id,
                        expected_revision: Some(task.revision),
                        last_feedback_signature: None,
                        same_signature_streak: None,
                        needs_attention_reason: Some(None),
                        branch_name: None,
                        retry_guidance: Some(Some(guidance)),
                        actor,
                        now,
                    },
                )
                .await?;
                let mut ready_task = transition_task_in_tx(
                    tx,
                    &TaskTransitionInput {
                        task_id: review_state.id,
                        expected_status: Some(TaskStatus::Review),
                        expected_revision: Some(review_state.revision),
                        to: TaskStatus::Ready,
                        reason: Some("merge_conflict_retry".to_owned()),
                        attempt_budget: None,
                        actor,
                        now,
                    },
                )
                .await?;
                if (ready_task.design_handoff_id.is_none()
                    || context.queue_config.artifact_store.is_some())
                    && crate::queue::evidence::held(tx, &ready_task)
                        .await?
                        .is_none()
                {
                    next_command_id = enqueue_retry_in_tx(tx, &mut ready_task, actor, now).await?;
                }
                ready_task
            } else {
                transition_task_in_tx(
                    tx,
                    &TaskTransitionInput {
                        task_id: task.id,
                        expected_status: Some(TaskStatus::Review),
                        expected_revision: Some(task.revision),
                        to: TaskStatus::Blocked,
                        reason: Some("merge_conflict".to_owned()),
                        attempt_budget: None,
                        actor,
                        now,
                    },
                )
                .await?
            };
            let updated_run = transition_run_in_tx(
                tx,
                &RunTransitionInput {
                    run_id: run.id,
                    expected_status: Some(run.status),
                    expected_revision: Some(run.revision),
                    to: RunStatus::Failed,
                    failure_reason: Some(FailureReason::Unexpected),
                    failure_feedback: Some(conflict_message.clone()),
                    // The run's verify output belongs to the reviewed commit.
                    // Report the merge diagnostic in its own event below.
                    failure_message: None,
                    actor,
                    now,
                },
            )
            .await?;
            let paths: Vec<String> = result
                .and_then(|result| result.conflict.as_ref())
                .map_or_default(|conflict| {
                    conflict
                        .paths
                        .iter()
                        .take(100)
                        .map(|path| redact_bounded(path, 512))
                        .collect()
                });
            append_run_event_in_tx(
                tx,
                task.project_id,
                task.id,
                run.id,
                context.worker_id,
                "merge.conflict",
                json!({
                    "target_branch": result.map(|result| bound_identifier(&result.target_branch, 256)),
                    "task_branch": result.and_then(|result| result.task_branch.as_deref()).map(|value| bound_identifier(value, 256)),
                    "conflict_paths": paths,
                    "message": conflict_message,
                    "target_unchanged": true,
                    "task_status": updated_task.status.as_str(),
                    "run_status": updated_run.status.as_str(),
                    "next_command_id": next_command_id,
                }),
                actor,
                now,
                Some(updated_run.revision),
            )
            .await?;
            record_audit_in_tx(
                tx,
                actor,
                "merge.conflict",
                Some(task.project_id),
                "run",
                run.id,
                json!({
                    "task_id": task.id,
                    "task_status": updated_task.status.as_str(),
                    "run_status": updated_run.status.as_str(),
                    "conflict_path_count": paths.len(),
                    "target_branch": result.map(|result| bound_identifier(&result.target_branch, 256)),
                    "next_command_id": next_command_id,
                }),
            )
            .await?;
            return Ok(());
        }

        let reason = outcome_error
            .map(map_command_error_reason)
            .or_else(|| {
                result
                    .and_then(|result| result.failure.as_ref())
                    .map(map_command_error_reason)
            })
            .unwrap_or(FailureReason::Unexpected);
        let feedback = combine_feedback(&[
            reason_text.as_deref(),
            outcome_error.map(|error| error.message.as_str()),
            result.and_then(|result| result.failure_reason.as_deref()),
        ]);
        let class = RunFailureClassifier::classify(reason, feedback.as_deref());
        let diagnostic = outcome_error
            .map(|error| redact_bounded(&error.message, 1_000))
            .or_else(|| {
                reason_text
                    .as_deref()
                    .map(|text| redact_bounded(text, 1_000))
            });
        if class.is_infrastructure() {
            // Merge infrastructure failures retry on the separate infrastructure budget without
            // consuming another agent attempt; the task remains in Review and the run stays
            // running until the retry or budget exhaustion.
            let budget = task.attempt_budget().record_infrastructure_failure();
            if budget.is_infrastructure_budget_exhausted() {
                let blocked_task = transition_task_in_tx(
                    tx,
                    &TaskTransitionInput {
                        task_id: task.id,
                        expected_status: Some(TaskStatus::Review),
                        expected_revision: Some(task.revision),
                        to: TaskStatus::Blocked,
                        reason: Some("infrastructure_exhausted".to_owned()),
                        attempt_budget: Some(budget),
                        actor,
                        now,
                    },
                )
                .await?;
                let failed_run = transition_run_in_tx(
                    tx,
                    &RunTransitionInput {
                        run_id: run.id,
                        expected_status: Some(run.status),
                        expected_revision: Some(run.revision),
                        to: RunStatus::Failed,
                        failure_reason: Some(reason),
                        failure_feedback: feedback.clone(),
                        failure_message: None,
                        actor,
                        now,
                    },
                )
                .await?;
                append_run_event_in_tx(
                    tx,
                    task.project_id,
                    task.id,
                    run.id,
                    context.worker_id,
                    "merge.failed",
                    json!({
                        "failure_reason": reason.as_str(),
                        "failure_class": "infrastructure",
                        "outcome": "budget_blocked",
                        "infrastructure_budget_exhausted": true,
                        "attention_reason": "infrastructure_exhausted",
                        "next_step": "Check the target branch for the approved commit and record the result before starting another run.",
                        "message": diagnostic,
                        "task_status": blocked_task.status.as_str(),
                        "run_status": failed_run.status.as_str(),
                    }),
                    actor,
                    now,
                    Some(failed_run.revision),
                )
                .await?;
                record_audit_in_tx(
                    tx,
                    actor,
                    "merge.infrastructure_blocked",
                    Some(task.project_id),
                    "run",
                    run.id,
                    json!({
                        "task_id": task.id,
                        "failure_reason": reason.as_str(),
                        "infra_attempts": blocked_task.infra_attempts,
                    }),
                )
                .await?;
                return Ok(());
            }
            let updated_task =
                record_merge_infra_attempt_in_tx(tx, &task, budget, actor, now).await?;
            let count: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM worker_commands WHERE run_id = $1 AND kind = 'merge_run'",
            )
            .bind(run.id)
            .fetch_one(tx.as_mut())
            .await?;
            let retry_key = format!("merge_run:{}:retry:{}", run.id, count.saturating_add(1));
            let target_branch = project.default_branch.trim().to_owned();
            if !merge_target_permitted(&target_branch) {
                return Err(QueueError::Conflict(
                    "Merge target branch is protected or invalid.",
                ));
            }
            let task_branch = merge_task_branch(&run, &updated_task);
            let enqueue = enqueue_approved_merge_in_tx(
                tx,
                &EnqueueMergeRunRequest {
                    run_id: run.id,
                    idempotency_key: Some(retry_key),
                    payload: merge_command_payload(
                        run.id,
                        updated_task.id,
                        &task_branch,
                        &target_branch,
                    ),
                    priority: None,
                    actor,
                    now,
                },
            )
            .await?;
            append_run_event_in_tx(
                tx,
                task.project_id,
                task.id,
                run.id,
                context.worker_id,
                "merge.retry_scheduled",
                json!({
                    "failure_reason": reason.as_str(),
                    "failure_class": "infrastructure",
                    "outcome": "merge_retry",
                    "message": diagnostic,
                    "infra_attempts": updated_task.infra_attempts,
                    "next_command_id": enqueue.command.id,
                    "task_status": updated_task.status.as_str(),
                    "run_status": run.status.as_str(),
                }),
                actor,
                now,
                Some(run.revision),
            )
            .await?;
            record_audit_in_tx(
                tx,
                actor,
                "merge.retry_scheduled",
                Some(task.project_id),
                "run",
                run.id,
                json!({
                    "task_id": task.id,
                    "failure_reason": reason.as_str(),
                    "infra_attempts": updated_task.infra_attempts,
                    "next_command_id": enqueue.command.id,
                }),
            )
            .await?;
            return Ok(());
        }
        let attention_reason = reason.as_str();
        let blocked_task = transition_task_in_tx(
            tx,
            &TaskTransitionInput {
                task_id: task.id,
                expected_status: Some(TaskStatus::Review),
                expected_revision: Some(task.revision),
                to: TaskStatus::Blocked,
                reason: Some(attention_reason.to_owned()),
                attempt_budget: None,
                actor,
                now,
            },
        )
        .await?;
        let failed_run = transition_run_in_tx(
            tx,
            &RunTransitionInput {
                run_id: run.id,
                expected_status: Some(run.status),
                expected_revision: Some(run.revision),
                to: RunStatus::Failed,
                failure_reason: Some(reason),
                failure_feedback: feedback.clone(),
                failure_message: None,
                actor,
                now,
            },
        )
        .await?;
        append_run_event_in_tx(
            tx,
            task.project_id,
            task.id,
            run.id,
            context.worker_id,
            "merge.failed",
            json!({
                "failure_reason": reason.as_str(),
                "failure_class": class.as_str(),
                "attention_reason": attention_reason,
                "provider_auth_required": false,
                "next_step": null,
                "message": diagnostic,
                "task_status": blocked_task.status.as_str(),
                "run_status": failed_run.status.as_str(),
            }),
            actor,
            now,
            Some(failed_run.revision),
        )
        .await?;
        record_audit_in_tx(
            tx,
            actor,
            "merge.failed",
            Some(task.project_id),
            "run",
            run.id,
            json!({
                "task_id": task.id,
                "failure_reason": reason.as_str(),
                "failure_class": class.as_str(),
                "attention_reason": attention_reason,
                "provider_auth_required": false,
                "task_status": blocked_task.status.as_str(),
            }),
        )
        .await?;
        Ok(())
    }
}

/// Classifies and dispatches one `run_task` failure through the shared core classifier.
///
/// Worker-proposed classifications are evidence only: core classification decides between the
/// infrastructure budget, configuration block and the review-feedback gate.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
async fn dispatch_run_task_failure_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    run: &RunRecord,
    task: &TaskRecord,
    failure_reason: FailureReason,
    configuration_kind: ConfigurationKind,
    proposed_classification: Option<&'static str>,
    escalation_evidence: Option<String>,
    reported_model: Option<&str>,
    decision_feedback: Option<String>,
    classifier_feedback: Option<String>,
    diagnostic_message: Option<String>,
    run_terminal: RunStatus,
    limits: ReviewFeedbackLimits,
    actor: QueueActor,
    context: &CompletionContext,
) -> Result<(), QueueError> {
    let now = context.recorded_at;
    let classifier_text = classifier_feedback
        .as_deref()
        .or(diagnostic_message.as_deref())
        .or(decision_feedback.as_deref());
    // Only model/configuration failures can carry provider diagnostics. In
    // particular an unrelated marker cannot override timeout or lease loss.
    let configuration_kind = match failure_reason {
        FailureReason::ConfigurationFailed
        | FailureReason::ReviewerConfigFailed
        | FailureReason::OpencodeFailed => configuration_kind.with_receipt(&context.stored_result),
        _ => ConfigurationKind::Local,
    };
    let effective_reason =
        if configuration_kind.is_global() && failure_reason == FailureReason::OpencodeFailed {
            FailureReason::ConfigurationFailed
        } else {
            failure_reason
        };
    let class = RunFailureClassifier::classify(effective_reason, classifier_text);
    // Verification evidence is a valid hypothesis source only for a genuine verification failure.
    // Failed verification output attached to a non-verification task failure (for example an agent
    // or worker error) is stale/unrelated evidence and must fail closed with `hypothesis_missing`
    // rather than creating an escalation.
    let escalation_hypothesis = (effective_reason == FailureReason::VerifyFailed
        && class.is_task_attributable())
    .then(|| {
        escalation_evidence
            .as_deref()
            .and_then(atrium_core::normalize_escalation_hypothesis)
    })
    .flatten();
    match class {
        atrium_core::FailureClass::Infrastructure => {
            apply_infrastructure_failure_in_tx(
                tx,
                run.id,
                task.id,
                failure_reason,
                classifier_text,
                diagnostic_message
                    .as_deref()
                    .or(decision_feedback.as_deref()),
                run_terminal,
                actor,
                now,
            )
            .await?;
        }
        atrium_core::FailureClass::Configuration => {
            apply_configuration_block_with_kind_in_tx(
                tx,
                run.id,
                task.id,
                effective_reason,
                diagnostic_message
                    .as_deref()
                    .or(decision_feedback.as_deref())
                    .or(classifier_text),
                configuration_kind,
                actor,
                now,
            )
            .await?;
        }
        atrium_core::FailureClass::TaskAttributable
        | atrium_core::FailureClass::ReviewRejection => {
            let failure_feedback = classifier_text.map(str::to_owned);
            let signature = SignatureEvidence {
                verdict: ReviewVerdict::Reject,
                error_code: Some(effective_reason.as_str().to_owned()),
                summary: None,
                error: diagnostic_message
                    .clone()
                    .or_else(|| decision_feedback.clone()),
                feedback: decision_feedback.clone(),
            };
            let outcome = apply_rejection_gate_in_tx(
                tx,
                RejectionGateContext {
                    run_id: run.id,
                    task_id: task.id,
                    source: ReviewDecisionSource::System,
                    actor_account_id: None,
                    decision_verdict: ReviewDecisionVerdict::Reject,
                    feedback: decision_feedback,
                    findings: Vec::new(),
                    signature,
                    failure_reason: effective_reason,
                    failure_feedback,
                    policy_snapshot: json!({
                        "decision": "system_failure",
                        "failure_reason": effective_reason.as_str(),
                        "task_kind": task.kind.as_str(),
                        "proposed_classification": proposed_classification,
                    }),
                    limits,
                    actor,
                    now,
                },
            )
            .await?;
            if class.is_task_attributable() {
                let retry_allowed =
                    outcome.resolution.is_retry() && outcome.task.status == TaskStatus::Ready;
                crate::escalation::maybe_escalate_after_failure_in_tx(
                    tx,
                    &outcome.task,
                    &outcome.run,
                    failure_reason,
                    class,
                    escalation_hypothesis.as_deref(),
                    reported_model,
                    outcome.decision.id,
                    retry_allowed,
                    outcome.next_command_id,
                    actor,
                    context,
                )
                .await?;
            }
        }
    }
    Ok(())
}

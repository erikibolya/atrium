//! Deterministic review feedback gate shared by reviewer rejections, verify/task failures and
//! human review rejections.
//!
//! The gate computes the canonical signature with [`atrium_core::ReviewFeedbackSignature`], tracks
//! automatic/human rejection history from persisted `review_decisions`, applies the core
//! [`atrium_core::AttemptBudget`] and [`atrium_core::ReviewFeedbackPolicy`], persists the review
//! decision/task review state/status transitions/run failure atomically, and enqueues the next
//! idempotent `run_task` command only when the core policy returns `Ready`.

use std::collections::BTreeSet;

use crate::feedback::{FeedbackGateEvaluationInput, gate::evaluate_with_extension};
use atrium_core::{
    FailureReason, ReviewFeedbackHistory, ReviewFeedbackInput, ReviewFeedbackLimits,
    ReviewFeedbackPolicy, ReviewFeedbackSignature, ReviewFinding, ReviewFindingSeverity,
    ReviewResolution, ReviewVerdict, RunStatus, TaskStatus,
};
use serde_json::{Value, json};
use sqlx::{Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::queue::model::{
    EnqueueRunTaskRequest, InsertReviewDecisionInput, QueueActor, ReviewDecisionRecord,
    ReviewDecisionSource, ReviewDecisionVerdict, RunRecord, RunTransitionInput, TaskRecord,
    TaskReviewStateInput, TaskTransitionInput,
};
use crate::queue::rows::{TASK_COLUMNS, map_task_row};
use crate::queue::tx::{
    append_event_in_tx, enqueue_run_task_in_tx, insert_review_decision_in_tx, lock_run_in_tx,
    lock_task_in_tx, record_audit_in_tx, transition_run_in_tx, transition_task_in_tx,
    update_task_review_state_in_tx,
};
use crate::queue::{NewEvent, QueueError};
use crate::runs::evidence::bound_identifier;

/// Structured evidence fields that feed the canonical feedback signature.
#[derive(Debug, Clone)]
pub(crate) struct SignatureEvidence {
    /// Core reviewer verdict used in the signature (`Reject` for all rejection paths).
    pub verdict: ReviewVerdict,
    /// Stable machine error code (failure reason or reviewer error code).
    pub error_code: Option<String>,
    /// Short summary text.
    pub summary: Option<String>,
    /// Error message text.
    pub error: Option<String>,
    /// Reviewer/human/failure feedback text.
    pub feedback: Option<String>,
}

/// Inputs for one rejection feedback-gate evaluation.
pub(crate) struct RejectionGateContext {
    /// Run being rejected/failed.
    pub run_id: Uuid,
    /// Task owning the run.
    pub task_id: Uuid,
    /// Source of the stored decision (`reviewer_agent`, `human` or `system`).
    pub source: ReviewDecisionSource,
    /// Human account for human decisions.
    pub actor_account_id: Option<Uuid>,
    /// Persisted decision verdict.
    pub decision_verdict: ReviewDecisionVerdict,
    /// Feedback text persisted on the decision.
    pub feedback: Option<String>,
    /// Structured findings persisted on the decision.
    pub findings: Vec<ReviewFinding>,
    /// Evidence fields for the canonical signature.
    pub signature: SignatureEvidence,
    /// Failure reason applied to the run and task budget.
    pub failure_reason: FailureReason,
    /// Optional classifier feedback text (for example verify output containing MSB lock markers).
    pub failure_feedback: Option<String>,
    /// Policy snapshot stored with the decision.
    pub policy_snapshot: Value,
    /// Review-feedback limits to apply.
    pub limits: ReviewFeedbackLimits,
    /// Actor recorded on events/audit.
    pub actor: QueueActor,
    /// Explicit service timestamp.
    pub now: OffsetDateTime,
}

/// Outcome of the transactional review feedback gate.
pub(crate) struct RejectionGateOutcome {
    /// Stored review decision.
    pub decision: ReviewDecisionRecord,
    /// Task row after status/review-state updates.
    pub task: TaskRecord,
    /// Run row transitioned to `Failed`.
    pub run: RunRecord,
    /// Deterministic review-feedback resolution.
    pub resolution: ReviewResolution,
    /// Canonical feedback signature.
    pub signature: Option<String>,
    /// Replacement `run_task` command id when the task returned to `Ready`.
    pub next_command_id: Option<Uuid>,
}

/// Loads rejection signature history for a task from persisted review decisions.
///
/// Only substantive human decisions end the automatic history. Synthetic resets
/// separate the streak while retaining distinct counts for both sources.
/// For human rejections, prior human rejection signatures are tracked newest-first so repeating
/// the same human feedback blocks instead of looping.
///
/// # Errors
///
/// Returns database errors or [`QueueError::CorruptRow`] for malformed persisted rows.
pub(crate) async fn load_feedback_history_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task_id: Uuid,
    source: ReviewDecisionSource,
) -> Result<ReviewFeedbackHistory, QueueError> {
    let rows = sqlx::query(
        "SELECT source, verdict, feedback_signature, policy_snapshot->>'action' AS action FROM review_decisions \
         WHERE task_id = $1 ORDER BY created_at DESC, id DESC",
    )
    .bind(task_id)
    .fetch_all(tx.as_mut())
    .await?;
    let mut history = ReviewFeedbackHistory::default();
    let mut before_reset = false;
    for row in rows {
        let source_raw: String = row.try_get("source")?;
        let verdict_raw: String = row.try_get("verdict")?;
        let signature: Option<String> = row.try_get("feedback_signature")?;
        let row_source = ReviewDecisionSource::parse(&source_raw)
            .ok_or(QueueError::CorruptRow("review decision source"))?;
        let signature = signature.filter(|value| !value.trim().is_empty());
        if row_source == ReviewDecisionSource::Human
            && verdict_raw == "request_changes"
            && signature.is_none()
            && row.try_get::<Option<String>, _>("action")?.as_deref() == Some("human_unblock")
        {
            before_reset = true;
            continue;
        }
        if source == ReviewDecisionSource::Human {
            if row_source != ReviewDecisionSource::Human {
                continue;
            }
            if verdict_raw == ReviewDecisionVerdict::Approve.as_str() {
                break;
            }
        } else if row_source == ReviewDecisionSource::Human {
            break;
        }
        if matches!(verdict_raw.as_str(), "reject" | "request_changes")
            && let Some(signature) = signature
        {
            if before_reset {
                history.before_reset.push(signature);
            } else {
                history.signatures.push(signature);
            }
        }
    }
    Ok(history)
}

/// Count committed recoveries. Mutating callers hold the task lock; the feedback
/// view uses a read-only projection. A grant and reset in one request count once.
pub(crate) async fn prior_recovery_unblocks<'e>(
    executor: impl sqlx::Executor<'e, Database = Postgres>,
    task_id: Uuid,
) -> Result<u32, QueueError> {
    let rows = sqlx::query(
        "SELECT metadata->>'previous_needs_attention_reason' AS reason, \
         metadata->'granted_extra_attempts' > '0'::jsonb AS granted \
         FROM audit_events WHERE target_type='task' AND target_id=$1 AND action='task.unblocked'",
    )
    .bind(task_id)
    .fetch_all(executor)
    .await?;
    let mut count = 0_u32;
    for row in rows {
        let reason: Option<String> = row.try_get("reason")?;
        if ReviewFeedbackPolicy::is_review_block(reason.as_deref())
            || row.try_get::<Option<bool>, _>("granted")?.unwrap_or(false)
        {
            count = count.saturating_add(1);
        }
    }
    Ok(count)
}

/// Counts distinct blocker-severity findings (independent blockers split/block the task).
#[must_use]
pub(crate) fn count_independent_blockers(findings: &[ReviewFinding]) -> u32 {
    let mut unique = BTreeSet::new();
    for finding in findings {
        if finding.severity == ReviewFindingSeverity::Blocker {
            unique.insert((
                finding.file.as_str(),
                finding.line,
                finding.message.as_str(),
            ));
        }
    }
    u32::try_from(unique.len()).unwrap_or(u32::MAX)
}

/// Applies the deterministic rejection feedback gate inside the caller's transaction.
///
/// # Errors
///
/// Returns validation/conflict/not-found errors, database errors, or errors from the queue
/// transition/enqueue helpers. Any error rolls back the caller's transaction.
#[allow(clippy::too_many_lines)]
pub(crate) async fn apply_rejection_gate_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    context: RejectionGateContext,
) -> Result<RejectionGateOutcome, QueueError> {
    let task = lock_task_in_tx(tx, context.task_id)
        .await?
        .ok_or(QueueError::NotFound("task"))?;
    let run = lock_run_in_tx(tx, context.run_id)
        .await?
        .ok_or(QueueError::NotFound("run"))?;
    if run.task_id != task.id {
        return Err(QueueError::Validation(
            "Review feedback run must belong to the task.",
        ));
    }
    if run.status.is_terminal() {
        return Err(QueueError::Conflict("Run already finished."));
    }
    if !matches!(task.status, TaskStatus::Running | TaskStatus::Review) {
        return Err(QueueError::Conflict(
            "Task is not awaiting review feedback.",
        ));
    }

    let signature = ReviewFeedbackSignature::compute_parts(
        Some(context.signature.verdict),
        context.signature.error_code.as_deref(),
        context.signature.summary.as_deref(),
        &context.findings,
        context.signature.error.as_deref(),
        context
            .signature
            .feedback
            .as_deref()
            .or(context.feedback.as_deref()),
    );
    let history = load_feedback_history_in_tx(tx, task.id, context.source).await?;
    let same_signature_repeat = history.same_signature_repeat(signature.as_deref().unwrap_or(""));
    let distinct_signatures = history.distinct_signature_count(signature.as_deref());
    let independent_blockers = count_independent_blockers(&context.findings);

    let prior_recovery_unblocks = prior_recovery_unblocks(tx.as_mut(), task.id).await?;
    let external = context.source == ReviewDecisionSource::ReviewerAgent
        && context
            .policy_snapshot
            .pointer("/review_diagnosis/action")
            .and_then(Value::as_str)
            == Some("external_dependency");
    let requires_human_evidence = context.failure_reason == FailureReason::ReviewRejected
        && (external
            || context.findings.iter().any(|finding| {
                finding.severity.is_significant()
                    && ReviewFeedbackPolicy::requires_human_evidence(&finding.message)
            })
            || [
                context.feedback.as_deref(),
                context.signature.summary.as_deref(),
                context.signature.feedback.as_deref(),
            ]
            .into_iter()
            .flatten()
            .any(ReviewFeedbackPolicy::requires_human_evidence));
    // A selected single-task run has a hard attempt ceiling. Keep the existing
    // progress extension policy for the ordinary project queue.
    let scoped = task.attempts_used >= task.max_attempts
        && sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM project_loops WHERE project_id=$1 AND only_task_id=$2)",
        )
        .bind(task.project_id)
        .bind(task.id)
        .fetch_one(tx.as_mut())
        .await?;
    let plan = evaluate_with_extension(
        &FeedbackGateEvaluationInput {
            review: ReviewFeedbackInput {
                signature: signature.clone(),
                same_signature_repeat,
                distinct_signatures,
                independent_blockers,
                requires_human_evidence,
                prior_recovery_unblocks,
                ..Default::default()
            },
            limits: context.limits,
            budget: task.attempt_budget(),
            failure_reason: context.failure_reason,
            feedback: context
                .failure_feedback
                .clone()
                .or_else(|| context.feedback.clone()),
            auto_split_reviewer_config_failure: false,
        },
        !scoped,
    );
    let mut resolution = plan
        .review_resolution
        .ok_or(QueueError::Internal("unexpected rejection failure class"))?;
    // Re-running a rejected immutable commit cannot address review feedback.
    let adopted = crate::queue::tx::verified_existing_head(tx, run.id)
        .await?
        .is_some();
    if adopted && resolution.is_retry() {
        resolution.action = atrium_core::ReviewFeedbackAction::Block;
        resolution.next_status = TaskStatus::Blocked;
        resolution.reason = atrium_core::ReviewFeedbackReason::ExternalDependency;
    }
    let auto_extension_max_attempts = (!adopted && plan.budget.max_attempts > task.max_attempts)
        .then_some(plan.budget.max_attempts);
    let auto_extended_attempts = auto_extension_max_attempts
        .map_or(0, |extended| extended.saturating_sub(task.max_attempts));

    let mut policy_snapshot = context.policy_snapshot;
    if !policy_snapshot.is_object() {
        policy_snapshot = json!({});
    }
    if let Some(object) = policy_snapshot.as_object_mut() {
        object.insert("action".into(), json!(resolution.action));
        object.insert("reason".into(), json!(resolution.reason));
        object.insert(
            "prior_recovery_unblocks".into(),
            json!(prior_recovery_unblocks),
        );
        object.insert(
            "requires_human_evidence".into(),
            json!(resolution.reason == atrium_core::ReviewFeedbackReason::ExternalDependency),
        );
        object.insert(
            "limits".to_owned(),
            json!({
                "same_signature_limit": context.limits.same_signature_limit,
                "max_distinct_attempts": context.limits.max_distinct_attempts,
                "multiple_blocker_limit": context.limits.multiple_blocker_limit,
            }),
        );
        object.insert(
            "source".to_owned(),
            Value::String(context.source.as_str().to_owned()),
        );
        object.insert(
            "failure_reason".to_owned(),
            Value::String(context.failure_reason.as_str().to_owned()),
        );
        object.insert(
            "same_signature_repeat".to_owned(),
            Value::from(same_signature_repeat),
        );
        object.insert(
            "distinct_signatures".to_owned(),
            Value::from(distinct_signatures),
        );
        object.insert(
            "independent_blockers".to_owned(),
            Value::from(independent_blockers),
        );
        object.insert(
            "auto_extended_attempts".to_owned(),
            Value::from(auto_extended_attempts),
        );
        if let Some(extended) = auto_extension_max_attempts {
            object.insert("max_attempts_after".to_owned(), Value::from(extended));
        }
        if let Some(signature) = &signature {
            object.insert(
                "feedback_signature".to_owned(),
                Value::String(signature.clone()),
            );
        }
    }
    let findings_wire: Vec<atrium_contracts::domain::ReviewFinding> =
        context.findings.iter().cloned().map(Into::into).collect();
    let findings_json = serde_json::to_value(&findings_wire)
        .map_err(|_| QueueError::Internal("review findings encoding"))?;

    let decision = insert_review_decision_in_tx(
        tx,
        &InsertReviewDecisionInput {
            run_id: run.id,
            task_id: task.id,
            source: context.source,
            actor_account_id: context.actor_account_id,
            verdict: context.decision_verdict,
            feedback: context.feedback.clone(),
            feedback_signature: signature.clone(),
            findings: findings_json,
            policy_snapshot,
            actor: context.actor,
            now: context.now,
        },
    )
    .await?;

    let mut current = task.clone();
    if let Some(extended) = auto_extension_max_attempts {
        current = update_task_auto_extension_in_tx(
            tx,
            &current,
            extended,
            auto_extended_attempts,
            context.actor,
            context.now,
        )
        .await?;
    }
    let preserved_branch = run
        .branch_name
        .as_deref()
        .map(str::trim)
        .filter(|branch| !branch.is_empty())
        .map(|branch| bound_identifier(branch, 256))
        .filter(|branch| !branch.is_empty())
        .map(Some);
    let review_state = update_task_review_state_in_tx(
        tx,
        &TaskReviewStateInput {
            task_id: current.id,
            expected_revision: Some(current.revision),
            last_feedback_signature: Some(signature.clone()),
            same_signature_streak: Some(resolution.same_signature_repeat),
            needs_attention_reason: None,
            branch_name: preserved_branch,
            retry_guidance: None,
            actor: context.actor,
            now: context.now,
        },
    )
    .await?;
    let transition_reason = if resolution.is_retry() {
        "review_feedback".to_owned()
    } else {
        resolution.reason.as_str().to_owned()
    };
    let mut updated_task = transition_task_in_tx(
        tx,
        &TaskTransitionInput {
            task_id: review_state.id,
            expected_status: Some(review_state.status),
            expected_revision: Some(review_state.revision),
            to: resolution.next_status,
            reason: Some(transition_reason),
            attempt_budget: Some(plan.budget),
            actor: context.actor,
            now: context.now,
        },
    )
    .await?;
    let updated_run = transition_run_in_tx(
        tx,
        &RunTransitionInput {
            run_id: run.id,
            expected_status: Some(run.status),
            expected_revision: Some(run.revision),
            to: RunStatus::Failed,
            failure_reason: Some(context.failure_reason),
            failure_feedback: context
                .failure_feedback
                .clone()
                .or_else(|| context.feedback.clone()),
            failure_message: None,
            actor: context.actor,
            now: context.now,
        },
    )
    .await?;

    let mut next_command_id = None;
    if updated_task.status == TaskStatus::Ready {
        match enqueue_run_task_in_tx(
            tx,
            &EnqueueRunTaskRequest {
                task_id: updated_task.id,
                idempotency_key: None,
                payload: json!({}),
                priority: None,
                actor: context.actor,
                now: context.now,
            },
        )
        .await
        {
            Ok(enqueue) => next_command_id = Some(enqueue.command.id),
            Err(QueueError::BudgetUnavailable(_)) => {
                // The shared budget gate already recorded the wait/block state in this
                // transaction; leave the task Ready/Blocked without an unreserved command.
                if let Some(refreshed) = lock_task_in_tx(tx, updated_task.id).await? {
                    updated_task = refreshed;
                }
            }
            Err(error) => return Err(error),
        }
    }

    let event = NewEvent::new(
        "run.event",
        Some(task.project_id),
        context.actor,
        json!({
            "event_type": "review.feedback_policy",
            "run_id": run.id,
            "task_id": task.id,
            "decision_id": decision.id,
            "source": context.source.as_str(),
            "verdict": decision.verdict.as_str(),
            "action": resolution.action.as_str(),
            "reason": resolution.reason.as_str(),
            "next_status": updated_task.status.as_str(),
            "failure_reason": context.failure_reason.as_str(),
            "feedback_signature": signature,
            "same_signature_repeat": resolution.same_signature_repeat,
            "distinct_signatures": resolution.distinct_signatures,
            "independent_blockers": resolution.independent_blockers,
            "auto_extended_attempts": auto_extended_attempts,
            "max_attempts_after": updated_task.max_attempts,
            "next_command_id": next_command_id,
        }),
        context.now,
    )
    .with_links(Some(task.id), Some(run.id), None)
    .with_resource("run", run.id.to_string(), Some(updated_run.revision));
    append_event_in_tx(tx, &event).await?;
    record_audit_in_tx(
        tx,
        context.actor,
        "review.policy_decided",
        Some(task.project_id),
        "run",
        run.id,
        json!({
            "task_id": task.id,
            "decision_id": decision.id,
            "source": context.source.as_str(),
            "action": resolution.action.as_str(),
            "reason": resolution.reason.as_str(),
            "next_status": updated_task.status.as_str(),
            "feedback_signature": signature,
            "same_signature_repeat": resolution.same_signature_repeat,
            "distinct_signatures": resolution.distinct_signatures,
            "independent_blockers": resolution.independent_blockers,
            "auto_extended_attempts": auto_extended_attempts,
            "max_attempts_after": updated_task.max_attempts,
            "next_command_id": next_command_id,
        }),
    )
    .await?;

    Ok(RejectionGateOutcome {
        decision,
        task: updated_task,
        run: updated_run,
        resolution,
        signature,
        next_command_id,
    })
}

async fn update_task_auto_extension_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    max_attempts: u32,
    granted: u32,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<TaskRecord, QueueError> {
    let max_attempts_i32 =
        i32::try_from(max_attempts).map_err(|_| QueueError::Internal("max attempts overflow"))?;
    let sql = format!(
        "UPDATE tasks SET max_attempts = $1, revision = revision + 1, \
         updated_by = COALESCE($2, updated_by), updated_at = $3 \
         WHERE id = $4 AND revision = $5 RETURNING {TASK_COLUMNS}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(max_attempts_i32)
        .bind(actor.account_id())
        .bind(now)
        .bind(task.id)
        .bind(i64::try_from(task.revision).map_err(|_| QueueError::Internal("revision overflow"))?)
        .fetch_optional(tx.as_mut())
        .await?
        .ok_or(QueueError::RevisionConflict {
            current: task.revision,
        })?;
    let updated = map_task_row(&row)?;
    let event = NewEvent::new(
        "task.updated",
        Some(task.project_id),
        actor,
        json!({
            "changed_fields": ["max_attempts"],
            "max_attempts": updated.max_attempts,
            "auto_extended_attempts": granted,
            "reason": "review_progress_extension",
        }),
        now,
    )
    .with_links(Some(task.id), None, None)
    .with_resource("task", task.id.to_string(), Some(updated.revision));
    append_event_in_tx(tx, &event).await?;
    Ok(updated)
}

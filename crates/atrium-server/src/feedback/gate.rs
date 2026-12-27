//! P3-02 feedback gate application service/hook API.
//!
//! This module does **not** duplicate the P2-06 review-feedback gate. It exposes:
//!
//! - [`evaluate_feedback_gate`]: a pure planner that composes the shared core rules
//!   ([`atrium_core::ReviewFeedbackPolicy`], [`atrium_core::ReviewFeedbackHistory`] counters from
//!   [`atrium_core::ReviewFeedbackInput`], [`atrium_core::AttemptBudget`] and
//!   [`atrium_core::RunFailureClassifier`]) and returns a typed decision for tests/orchestrators.
//!   Infrastructure-shaped failures refund the claimed agent attempt, spend the separate
//!   infrastructure budget and never consult or reset the review signature streak. Configuration
//!   failures block by default; only `ReviewerConfigFailed` may request an opt-in split when the
//!   caller explicitly enables `auto_split_reviewer_config_failure`.
//! - [`apply_feedback_gate_in_tx`] / [`FeedbackGateService`]: the transactional wrapper used by
//!   integration tests and future orchestrator hooks. It delegates review-rejection and
//!   task-attributable failures to the existing P2-06 `review::gate` implementation, and
//!   infrastructure/configuration failures to the existing P2-06 `runs::failure` helpers, so the
//!   persisted state, events and audit rows are identical to the installed completion hook.
//!
//! The next prompt/payload feedback context continues to be produced by the P2-05 renderer path
//! (`runs::load_task_feedback_for_run` + `atrium_core::prompt::render_agent_prompt`); see
//! [`crate::feedback::prompt::load_next_prompt_context`].

use atrium_core::{
    AttemptBudget, BlockReason, FailureClass, FailureReason, ReviewFeedbackAction,
    ReviewFeedbackInput, ReviewFeedbackLimits, ReviewFeedbackPolicy, ReviewFeedbackReason,
    ReviewResolution, ReviewVerdict, RunFailureClassifier, RunStatus, TaskStatus,
    progressing_review_extension_max_attempts,
};
use serde_json::{Value, json};
use sqlx::{PgPool, Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::queue::tx::{lock_run_in_tx, lock_task_in_tx};
use crate::queue::{
    QueueActor, QueueError, ReviewDecisionRecord, ReviewDecisionSource, ReviewDecisionVerdict,
    RunRecord, TaskRecord,
};
use crate::review::gate::{RejectionGateContext, SignatureEvidence, apply_rejection_gate_in_tx};
use crate::runs::failure::{
    ConfigurationKind, apply_configuration_block_in_tx, apply_infrastructure_failure_in_tx,
    configuration_attention_reason,
};

/// Pure inputs for one deterministic feedback-gate decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedbackGateEvaluationInput {
    /// Core review feedback counters/signature computed by the shared signature helpers.
    pub review: ReviewFeedbackInput,
    /// Configured review feedback limits.
    pub limits: ReviewFeedbackLimits,
    /// Attempt budget as persisted while the current attempt is claimed (`agent_attempts`
    /// includes the claimed attempt, matching `tasks.attempts_used` during completion).
    pub budget: AttemptBudget,
    /// Typed failure reason of the current attempt.
    pub failure_reason: FailureReason,
    /// Feedback/classifier text used for lock-marker reclassification.
    pub feedback: Option<String>,
    /// Explicit opt-in for reviewer-configuration-failure remediation split. The deterministic
    /// default is `false` (block for attention; never auto-split).
    pub auto_split_reviewer_config_failure: bool,
}

/// Typed outcome of [`evaluate_feedback_gate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedbackGateDecision {
    /// Shared failure class of the input failure.
    pub failure_class: FailureClass,
    /// Retry, split or block.
    pub action: ReviewFeedbackAction,
    /// Review feedback reason when the core policy produced one.
    pub reason: Option<ReviewFeedbackReason>,
    /// Next persisted task status (`Ready` or `Blocked`).
    pub next_status: TaskStatus,
    /// Persisted `needs_attention_reason` when blocked.
    pub needs_attention_reason: Option<String>,
    /// Core block reason when blocked by the attempt-budget/configuration rules.
    pub block_reason: Option<BlockReason>,
    /// Attempt budget after applying the failure (includes refunds/infrastructure spend).
    pub budget: AttemptBudget,
    /// Core review-feedback resolution when the review policy was consulted.
    pub review_resolution: Option<ReviewResolution>,
    /// True when this failure consumed a normal agent attempt.
    pub agent_attempt_consumed: bool,
    /// True when an infrastructure failure returned to `Ready` on the infrastructure budget.
    pub infrastructure_retry: bool,
    /// True when a reviewer configuration failure would be split under the explicit opt-in.
    pub configuration_split_requested: bool,
}

/// Evaluates one run/review failure through the shared core rules.
#[must_use]
pub fn evaluate_feedback_gate(input: &FeedbackGateEvaluationInput) -> FeedbackGateDecision {
    evaluate_with_extension(input, true)
}

#[allow(clippy::too_many_lines)]
pub(crate) fn evaluate_with_extension(
    input: &FeedbackGateEvaluationInput,
    allow_extension: bool,
) -> FeedbackGateDecision {
    let classifier_text = input.feedback.as_deref();
    let failure_class = RunFailureClassifier::classify(input.failure_reason, classifier_text);

    match failure_class {
        FailureClass::Infrastructure => {
            let resolution = input
                .budget
                .apply_failure(input.failure_reason, classifier_text);
            let blocked = resolution.is_blocked();
            FeedbackGateDecision {
                failure_class,
                action: if blocked {
                    ReviewFeedbackAction::Block
                } else {
                    ReviewFeedbackAction::Retry
                },
                reason: None,
                next_status: resolution.next_status,
                needs_attention_reason: blocked
                    .then(|| BlockReason::InfrastructureExhausted.as_str().to_owned()),
                block_reason: resolution.block_reason,
                budget: resolution.budget,
                review_resolution: None,
                agent_attempt_consumed: false,
                infrastructure_retry: !blocked,
                configuration_split_requested: false,
            }
        }
        FailureClass::Configuration => {
            let resolution = input
                .budget
                .apply_failure(input.failure_reason, classifier_text);
            let configuration_split_requested = input.failure_reason
                == FailureReason::ReviewerConfigFailed
                && input.auto_split_reviewer_config_failure;
            let reason = if input.failure_reason == FailureReason::BudgetExhausted {
                ReviewFeedbackReason::BudgetExhausted
            } else {
                ReviewFeedbackReason::ConfigurationFailure
            };
            let attention_reason =
                configuration_attention_reason(input.failure_reason, ConfigurationKind::Local);
            FeedbackGateDecision {
                failure_class,
                action: if configuration_split_requested {
                    ReviewFeedbackAction::Split
                } else {
                    ReviewFeedbackAction::Block
                },
                reason: Some(reason),
                next_status: TaskStatus::Blocked,
                needs_attention_reason: Some(attention_reason.to_owned()),
                block_reason: resolution.block_reason,
                budget: resolution.budget,
                review_resolution: None,
                agent_attempt_consumed: false,
                infrastructure_retry: false,
                configuration_split_requested,
            }
        }
        FailureClass::TaskAttributable | FailureClass::ReviewRejection => {
            let mut effective_budget = input.budget;
            let requires_human_evidence = failure_class == FailureClass::ReviewRejection
                && (input.review.requires_human_evidence
                    || classifier_text.is_some_and(ReviewFeedbackPolicy::requires_human_evidence));
            if allow_extension
                && input.failure_reason == FailureReason::ReviewRejected
                && !requires_human_evidence
                && !input.review.configuration_failure
                && !input.review.budget_exhausted
                && let Some(extended) = progressing_review_extension_max_attempts(
                    input.budget.agent_attempts,
                    input.budget.max_attempts,
                    input.review.same_signature_repeat,
                    input.review.distinct_signatures,
                    input.review.independent_blockers,
                    &input.limits,
                )
            {
                effective_budget.max_attempts = extended;
            }
            let budget_resolution =
                effective_budget.apply_failure(input.failure_reason, classifier_text);
            let feedback_input = ReviewFeedbackInput {
                requires_human_evidence,
                agent_budget_exhausted: budget_resolution.is_blocked(),
                ..input.review.clone()
            };
            let resolution = ReviewFeedbackPolicy::evaluate(&feedback_input, &input.limits);
            let blocked = resolution.next_status == TaskStatus::Blocked;
            let block_reason = if resolution.is_retry() {
                None
            } else {
                Some(match resolution.reason {
                    ReviewFeedbackReason::ExternalDependency => BlockReason::ExternalDependency,
                    ReviewFeedbackReason::AgentBudget => BlockReason::MaxAttempts,
                    ReviewFeedbackReason::BudgetExhausted => BlockReason::BudgetExhausted,
                    ReviewFeedbackReason::ConfigurationFailure => {
                        BlockReason::ReviewConfigurationFailure
                    }
                    ReviewFeedbackReason::NewFeedback
                    | ReviewFeedbackReason::ScopeBudgetEscalation
                    | ReviewFeedbackReason::SameSignature
                    | ReviewFeedbackReason::DistinctSignatureLimit
                    | ReviewFeedbackReason::MultipleBlockers => BlockReason::ReviewStalled,
                })
            };
            FeedbackGateDecision {
                failure_class,
                action: resolution.action,
                reason: Some(resolution.reason),
                next_status: resolution.next_status,
                needs_attention_reason: blocked.then(|| resolution.reason.as_str().to_owned()),
                block_reason,
                budget: budget_resolution.budget,
                review_resolution: Some(resolution),
                agent_attempt_consumed: true,
                infrastructure_retry: false,
                configuration_split_requested: false,
            }
        }
    }
}

/// Structured signature evidence fields for [`FeedbackGateApplyContext`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedbackSignatureInput {
    /// Reviewer verdict used in the signature (`Reject` for rejection paths).
    pub verdict: ReviewVerdict,
    /// Stable machine-readable error code (failure reason/reviewer error code).
    pub error_code: Option<String>,
    /// Short summary text.
    pub summary: Option<String>,
    /// Error message text.
    pub error: Option<String>,
    /// Reviewer/human/failure feedback text.
    pub feedback: Option<String>,
}

/// Inputs for the transactional feedback-gate application wrapper.
#[derive(Debug, Clone)]
pub struct FeedbackGateApplyContext {
    /// Task owning the run.
    pub task_id: Uuid,
    /// Run being rejected/failed.
    pub run_id: Uuid,
    /// Decision source.
    pub source: ReviewDecisionSource,
    /// Human account id for human decisions.
    pub actor_account_id: Option<Uuid>,
    /// Persisted decision verdict.
    pub decision_verdict: ReviewDecisionVerdict,
    /// Feedback text persisted on the decision.
    pub feedback: Option<String>,
    /// Structured findings persisted on the decision.
    pub findings: Vec<atrium_core::ReviewFinding>,
    /// Signature evidence.
    pub signature: FeedbackSignatureInput,
    /// Failure reason applied to the run and budget.
    pub failure_reason: FailureReason,
    /// Optional classifier feedback text (for example verify output with lock markers).
    pub failure_feedback: Option<String>,
    /// Policy snapshot stored with the decision.
    pub policy_snapshot: Value,
    /// Review-feedback limits.
    pub limits: ReviewFeedbackLimits,
    /// Actor recorded on events/audit.
    pub actor: QueueActor,
    /// Explicit service timestamp.
    pub now: OffsetDateTime,
}

/// Typed outcome of [`apply_feedback_gate_in_tx`] / [`FeedbackGateService::apply`].
#[derive(Debug, Clone)]
pub struct FeedbackGateOutcome {
    /// Task row after applying the failure.
    pub task: TaskRecord,
    /// Run row after applying the failure.
    pub run: RunRecord,
    /// Stored review decision for rejection/review gates.
    pub decision: Option<ReviewDecisionRecord>,
    /// Core review-feedback resolution for rejection/review gates.
    pub resolution: Option<ReviewResolution>,
    /// Canonical feedback signature for rejection/review gates.
    pub signature: Option<String>,
    /// Shared failure class.
    pub failure_class: FailureClass,
    /// Typed failure reason.
    pub failure_reason: FailureReason,
    /// Retry, split or block action.
    pub action: ReviewFeedbackAction,
    /// Review feedback reason when the review policy ran.
    pub reason: Option<ReviewFeedbackReason>,
    /// Next persisted task status.
    pub next_status: TaskStatus,
    /// Persisted attention reason when blocked.
    pub needs_attention_reason: Option<String>,
    /// Enqueued replacement `run_task` command id when the task returns to `Ready`.
    pub next_command_id: Option<Uuid>,
    /// Agent attempts spent after the failure.
    pub attempts_used: u32,
    /// Maximum agent attempts.
    pub max_attempts: u32,
    /// Infrastructure failures spent after the failure.
    pub infrastructure_attempts: u32,
    /// True when this failure consumed a normal agent attempt.
    pub agent_attempt_consumed: bool,
    /// True when an infrastructure failure returned to `Ready` on the infrastructure budget.
    pub infrastructure_retry: bool,
}

async fn load_task_and_run_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task_id: Uuid,
    run_id: Uuid,
) -> Result<(TaskRecord, RunRecord), QueueError> {
    let task = lock_task_in_tx(tx, task_id)
        .await?
        .ok_or(QueueError::NotFound("task"))?;
    let run = lock_run_in_tx(tx, run_id)
        .await?
        .ok_or(QueueError::NotFound("run"))?;
    Ok((task, run))
}

async fn queued_run_task_command_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task_id: Uuid,
) -> Result<Option<Uuid>, QueueError> {
    let id: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status = 'queued' ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(task_id)
    .fetch_optional(tx.as_mut())
    .await?;
    Ok(id)
}

/// Applies one failure/rejection through the existing P2-06 gate helpers inside a transaction.
///
/// Infrastructure and configuration failures call the existing P2-06 `runs::failure` helpers;
/// task-attributable/review-rejection failures call the existing P2-06 `review::gate` helper.
/// No signature normalization, history accounting or gate decision is re-implemented here.
///
/// # Errors
///
/// Returns the shared queue/validation/conflict errors; the caller's transaction must be rolled
/// back on error.
#[allow(clippy::too_many_lines)]
pub async fn apply_feedback_gate_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    context: FeedbackGateApplyContext,
) -> Result<FeedbackGateOutcome, QueueError> {
    // The standalone feedback adapter has neither the active worker lease nor
    // an artifact store. Linked implementations use the completion/review
    // handlers, which authenticate the actor and check the run fingerprint.
    let task = crate::queue::tx::lock_admission_task(tx, context.task_id, None).await?;
    if task.design_handoff_id.is_some()
        || crate::design::handoff::broken_link(tx, task.id).await?
        || crate::visual::evidence::required(tx.as_mut(), task.id).await?
    {
        return Err(QueueError::Conflict(
            "Submit feedback on Design and Capture tasks through the run review or worker result.",
        ));
    }
    let classifier_text = context
        .failure_feedback
        .as_deref()
        .or(context.feedback.as_deref());
    let failure_class = RunFailureClassifier::classify(context.failure_reason, classifier_text);
    match failure_class {
        FailureClass::Infrastructure => {
            let diagnostic = context
                .failure_feedback
                .clone()
                .or_else(|| context.feedback.clone());
            apply_infrastructure_failure_in_tx(
                tx,
                context.run_id,
                context.task_id,
                context.failure_reason,
                classifier_text,
                diagnostic.as_deref(),
                RunStatus::Failed,
                context.actor,
                context.now,
            )
            .await?;
            let (task, run) = load_task_and_run_in_tx(tx, context.task_id, context.run_id).await?;
            let next_command_id = if task.status == TaskStatus::Ready {
                queued_run_task_command_in_tx(tx, task.id).await?
            } else {
                None
            };
            let blocked = task.status == TaskStatus::Blocked;
            Ok(FeedbackGateOutcome {
                next_status: task.status,
                needs_attention_reason: task.needs_attention_reason.clone(),
                action: if blocked {
                    ReviewFeedbackAction::Block
                } else {
                    ReviewFeedbackAction::Retry
                },
                reason: None,
                decision: None,
                resolution: None,
                signature: None,
                failure_class,
                failure_reason: context.failure_reason,
                next_command_id,
                attempts_used: task.attempts_used,
                max_attempts: task.max_attempts,
                infrastructure_attempts: task.infra_attempts,
                agent_attempt_consumed: false,
                infrastructure_retry: !blocked && task.status == TaskStatus::Ready,
                task,
                run,
            })
        }
        FailureClass::Configuration => {
            let message = context
                .failure_feedback
                .clone()
                .or_else(|| context.feedback.clone());
            apply_configuration_block_in_tx(
                tx,
                context.run_id,
                context.task_id,
                context.failure_reason,
                message.as_deref(),
                context.actor,
                context.now,
            )
            .await?;
            let (task, run) = load_task_and_run_in_tx(tx, context.task_id, context.run_id).await?;
            let reason = if context.failure_reason == FailureReason::BudgetExhausted {
                ReviewFeedbackReason::BudgetExhausted
            } else {
                ReviewFeedbackReason::ConfigurationFailure
            };
            Ok(FeedbackGateOutcome {
                next_status: task.status,
                needs_attention_reason: task.needs_attention_reason.clone(),
                action: ReviewFeedbackAction::Block,
                reason: Some(reason),
                decision: None,
                resolution: None,
                signature: None,
                failure_class,
                failure_reason: context.failure_reason,
                next_command_id: None,
                attempts_used: task.attempts_used,
                max_attempts: task.max_attempts,
                infrastructure_attempts: task.infra_attempts,
                agent_attempt_consumed: false,
                infrastructure_retry: false,
                task,
                run,
            })
        }
        FailureClass::TaskAttributable | FailureClass::ReviewRejection => {
            let outcome = apply_rejection_gate_in_tx(
                tx,
                RejectionGateContext {
                    run_id: context.run_id,
                    task_id: context.task_id,
                    source: context.source,
                    actor_account_id: context.actor_account_id,
                    decision_verdict: context.decision_verdict,
                    feedback: context.feedback,
                    findings: context.findings,
                    signature: SignatureEvidence {
                        verdict: context.signature.verdict,
                        error_code: context.signature.error_code,
                        summary: context.signature.summary,
                        error: context.signature.error,
                        feedback: context.signature.feedback,
                    },
                    failure_reason: context.failure_reason,
                    failure_feedback: context.failure_feedback,
                    policy_snapshot: context.policy_snapshot,
                    limits: context.limits,
                    actor: context.actor,
                    now: context.now,
                },
            )
            .await?;
            Ok(FeedbackGateOutcome {
                next_status: outcome.task.status,
                needs_attention_reason: outcome.task.needs_attention_reason.clone(),
                action: outcome.resolution.action,
                reason: Some(outcome.resolution.reason),
                decision: Some(outcome.decision),
                resolution: Some(outcome.resolution),
                signature: outcome.signature,
                failure_class,
                failure_reason: context.failure_reason,
                next_command_id: outcome.next_command_id,
                attempts_used: outcome.task.attempts_used,
                max_attempts: outcome.task.max_attempts,
                infrastructure_attempts: outcome.task.infra_attempts,
                agent_attempt_consumed: true,
                infrastructure_retry: false,
                task: outcome.task,
                run: outcome.run,
            })
        }
    }
}

/// PostgreSQL-backed feedback-gate application service.
#[derive(Debug, Clone)]
pub struct FeedbackGateService {
    pool: PgPool,
}

impl FeedbackGateService {
    /// Creates a service around the shared pool.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Returns the underlying pool.
    #[must_use]
    pub const fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Applies one failure/rejection in its own transaction and returns the typed outcome.
    ///
    /// # Errors
    ///
    /// Returns shared queue/validation/conflict errors or database errors.
    pub async fn apply(
        &self,
        context: FeedbackGateApplyContext,
    ) -> Result<FeedbackGateOutcome, QueueError> {
        let mut tx = self.pool.begin().await?;
        let outcome = apply_feedback_gate_in_tx(&mut tx, context).await?;
        tx.commit().await?;
        Ok(outcome)
    }
}

/// Convenience wrapper creating a [`FeedbackGateService`] for one call.
///
/// # Errors
///
/// Same as [`FeedbackGateService::apply`].
pub async fn apply_feedback_gate(
    pool: &PgPool,
    context: FeedbackGateApplyContext,
) -> Result<FeedbackGateOutcome, QueueError> {
    FeedbackGateService::new(pool.clone()).apply(context).await
}

/// Returns the persisted active queued `run_task` command id for a task (test/orchestrator hook).
///
/// # Errors
///
/// Returns database errors.
pub async fn queued_run_task_command_id(
    pool: &PgPool,
    task_id: Uuid,
) -> Result<Option<Uuid>, QueueError> {
    let id: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status = 'queued' ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(task_id)
    .fetch_optional(pool)
    .await?;
    Ok(id)
}

/// Returns a compact summary of a stored review decision's signature/findings for callers.
///
/// # Errors
///
/// Returns database errors when the row cannot be loaded.
pub async fn persisted_feedback_summary(pool: &PgPool, task_id: Uuid) -> Result<Value, QueueError> {
    let row = sqlx::query(
        "SELECT last_feedback_signature, same_signature_streak, needs_attention_reason, \
         attempts_used, max_attempts, infra_attempts, max_infra_attempts \
         FROM tasks WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(task_id)
    .fetch_optional(pool)
    .await?
    .ok_or(QueueError::NotFound("task"))?;
    let last_signature: Option<String> = row.try_get("last_feedback_signature")?;
    let streak: i32 = row.try_get("same_signature_streak")?;
    let reason: Option<String> = row.try_get("needs_attention_reason")?;
    let attempts_used: i32 = row.try_get("attempts_used")?;
    let max_attempts: i32 = row.try_get("max_attempts")?;
    Ok(json!({
        "last_feedback_signature": last_signature,
        "same_signature_streak": streak.max(0),
        "needs_attention_reason": reason,
        "attempts_used": attempts_used.max(0),
        "max_attempts": max_attempts.max(0),
    }))
}

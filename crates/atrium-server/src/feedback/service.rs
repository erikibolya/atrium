//! P3-02 feedback history, retry guidance, human unblock and split goal services.
//!
//! All mutations accept a caller-owned `sqlx::Transaction` so HTTP handlers and trusted internal
//! callers can combine authorization, state changes, events, audit and idempotency deduplication in
//! one atomic unit. The module reuses the P2-01 queue/task transaction helpers and the shared
//! `atrium-core` rules (`split`, `AttemptBudget`, parent-goal derivation, redaction); it never
//! duplicates state-machine, signature or gate arithmetic.
//!
//! Idempotency for `unblock` and `split` is anchored on the append-only `events.dedupe_key`
//! column: the event payload stores a strict request fingerprint plus the response identifiers so
//! a replay returns the same result without creating duplicate tasks/commands/events. Reusing a
//! key with a different body returns `409 idempotency_conflict`.

use std::collections::BTreeSet;

use atrium_contracts::common::{CursorPage, Metadata};
use atrium_contracts::domain::ReviewFinding;
use atrium_contracts::domain::{
    ReviewFinding as WireReviewFinding, ReviewFindingSeverity as WireSeverity,
    TaskKind as WireTaskKind, TaskStatus as WireTaskStatus,
};
use atrium_contracts::feedback::{
    FeedbackDecisionView, FeedbackHistoryQuery, SplitChildDraftRequest, SplitChildEventRef,
    SplitChildView, SplitTaskRequest, SplitTaskResponse, TaskFeedbackUpdatedEventPayload,
    TaskFeedbackView, TaskSplitEventPayload, TaskUnblockedEventPayload, UnblockGuidance,
    UnblockRequest, UnblockResponse, UpdateRetryGuidanceRequest,
};
use atrium_contracts::ids::{AccountId, CommandId, ProjectId, ReviewDecisionId, RunId, TaskId};
use atrium_contracts::reviews::{
    ReviewDecisionSource as WireDecisionSource, ReviewDecisionVerdict as WireDecisionVerdict,
};
use atrium_contracts::tasks::TaskView;
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::{Validate, ValidationIssue};
use atrium_core::redaction::{RedactionConfig, bound_text};
use atrium_core::split::{
    SplitChildDraft, SplitError, SplitFinding, SplitLimits, SplitPlanInput, SplitTaskNode,
    UnblockInput, drafts_from_findings, plan_split, plan_unblock, validate_retry_guidance,
};
use atrium_core::{ReviewFeedbackPolicy, TaskKind, TaskStatus};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::types::Json;
use sqlx::{PgPool, Postgres, QueryBuilder, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::api::http::{
    CursorPosition, datetime_from_micros, datetime_micros, decode_cursor, encode_cursor,
};
use crate::feedback::error::{FeedbackError, validation_issue, validation_issues};
use crate::queue::rows::{REVIEW_COLUMNS, TASK_COLUMNS, map_review_row, map_task_row};
use crate::queue::service::TaskWrite;
use crate::queue::tx::{
    NewEvent, append_event_in_tx, create_task_in_tx, enqueue_retry_in_tx,
    insert_review_decision_in_tx, lock_task_in_tx, record_audit_in_tx, transition_task_in_tx,
    update_task_in_tx, update_task_review_state_in_tx,
};
use crate::queue::{
    CreateTaskInput, InsertReviewDecisionInput, QueueActor, ReviewDecisionRecord,
    ReviewDecisionSource, ReviewDecisionVerdict, TaskRecord, TaskReviewStateInput,
    TaskTransitionInput, UpdateTaskInput, parse_task_status,
};

/// Maximum length of an `Idempotency-Key` header value accepted by feedback routes.
pub const MAX_IDEMPOTENCY_KEY_CHARS: usize = 200;
/// Project `settings` key selecting the reviewer-configuration-failure policy.
pub const REVIEWER_CONFIG_FAILURE_POLICY_SETTING_KEY: &str = "reviewer_config_failure_policy";

async fn unblock_guidance(
    conn: &mut sqlx::PgConnection,
    task: &TaskRecord,
) -> Result<Option<UnblockGuidance>, FeedbackError> {
    let reason = task.needs_attention_reason.as_deref();
    if crate::queue::tx::exhausted_merge(conn, task).await? {
        return Ok(Some(UnblockGuidance::Evidence));
    }
    if ReviewFeedbackPolicy::requires_guidance(reason) {
        return Ok(Some(if ReviewFeedbackPolicy::requires_evidence(reason) {
            UnblockGuidance::Evidence
        } else {
            UnblockGuidance::RevisedScope
        }));
    }
    if task.status != TaskStatus::Blocked
        || crate::review::gate::prior_recovery_unblocks(conn, task.id).await?
            < ReviewFeedbackPolicy::RECOVERY_LIMIT
    {
        return Ok(None);
    }
    Ok(Some(if ReviewFeedbackPolicy::is_review_block(reason) {
        UnblockGuidance::RevisedScope
    } else {
        UnblockGuidance::ExtraAttempts
    }))
}

/// Parsed project policy for reviewer configuration failures (default: block for attention).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewerConfigFailurePolicy {
    /// Deterministic default: block the task for a human; never auto-split.
    Block,
    /// Explicit project opt-in: create diagnosed remediation children under the blocked parent.
    SplitRemediation,
}

impl ReviewerConfigFailurePolicy {
    /// Returns the stable setting value label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Block => "block",
            Self::SplitRemediation => "split",
        }
    }
}

/// Parses `projects.settings.reviewer_config_failure_policy`; anything other than an explicit
/// `"split"` keeps the deterministic `Block` default (no silent auto-split).
#[must_use]
pub fn parse_reviewer_config_failure_policy(settings: &Value) -> ReviewerConfigFailurePolicy {
    match settings
        .get(REVIEWER_CONFIG_FAILURE_POLICY_SETTING_KEY)
        .and_then(Value::as_str)
    {
        Some(value) if value.trim().eq_ignore_ascii_case("split") => {
            ReviewerConfigFailurePolicy::SplitRemediation
        }
        _ => ReviewerConfigFailurePolicy::Block,
    }
}

/// Outcome of applying the project reviewer-configuration-failure policy.
#[derive(Debug, Clone)]
pub struct ReviewerConfigFailureOutcome {
    /// Active project policy.
    pub policy: ReviewerConfigFailurePolicy,
    /// Created split when the project explicitly opted into `split`; `None` for the default
    /// block-for-attention outcome.
    pub split: Option<SplitOutcome>,
}

/// Outcome of a retry-guidance update.
#[derive(Debug, Clone)]
pub struct RetryGuidanceUpdateOutcome {
    /// Updated task row.
    pub task: TaskRecord,
    /// True when guidance is stored after the update.
    pub guidance_present: bool,
    /// Character length of stored redacted guidance (0 when cleared).
    pub guidance_chars: u32,
}

/// Outcome of a human unblock.
#[derive(Debug, Clone)]
pub struct UnblockOutcome {
    /// Task row after transitioning to `Ready`.
    pub task: TaskRecord,
    /// Whether the signature streak/chain was reset.
    pub reset_signature_streak: bool,
    /// Explicit extra attempts granted.
    pub granted_extra_attempts: u32,
    /// Enqueued `run_task` command id.
    pub next_command_id: Option<Uuid>,
    /// True when this call replayed an earlier idempotent request.
    pub replayed: bool,
}

/// Outcome of a split goal creation.
#[derive(Debug, Clone)]
pub struct SplitOutcome {
    /// Parent task row (now a goal with children).
    pub parent: TaskRecord,
    /// Status derived from children by the core parent-goal rule.
    pub parent_derived_status: TaskStatus,
    /// Persisted parent status after the split.
    pub parent_status_after: TaskStatus,
    /// Created children in deterministic stable-key order with their keys.
    pub children: Vec<(String, TaskRecord)>,
    /// True when this call replayed an earlier idempotent request.
    pub replayed: bool,
}

/// PostgreSQL-backed feedback history, retry guidance, unblock and split service.
#[derive(Debug, Clone)]
pub struct FeedbackService {
    pool: PgPool,
}

impl FeedbackService {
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

    /// Loads the task feedback summary and cursor-paginated review decision history.
    ///
    /// # Errors
    ///
    /// Returns validation/cursor/not-found errors or database errors.
    #[allow(clippy::too_many_lines)]
    pub async fn feedback_history(
        &self,
        task_id: Uuid,
        query: &FeedbackHistoryQuery,
    ) -> Result<TaskFeedbackView, FeedbackError> {
        query.validate().map_err(FeedbackError::Validation)?;
        let task = load_task_by_id(&self.pool, task_id).await?;
        let limit = query.limit.unwrap_or(50);
        let scope = format!("task_feedback:v1:task={task_id}");
        let cursor = query
            .cursor
            .as_deref()
            .map(|raw| decode_cursor(raw, &scope).map_err(|_| FeedbackError::InvalidCursor))
            .transpose()?;
        let mut builder = QueryBuilder::<Postgres>::new("SELECT ");
        builder
            .push(REVIEW_COLUMNS)
            .push(" FROM review_decisions WHERE task_id = ")
            .push_bind(task_id);
        if let Some(cursor) = cursor {
            let timestamp =
                datetime_from_micros(cursor.key).map_err(|_| FeedbackError::InvalidCursor)?;
            builder
                .push(" AND (created_at, id) < (")
                .push_bind(timestamp)
                .push(", ")
                .push_bind(cursor.id)
                .push(")");
        }
        builder
            .push(" ORDER BY created_at DESC, id DESC LIMIT ")
            .push_bind(i64::from(limit) + 1);
        let rows = builder.build().fetch_all(&self.pool).await?;
        let page_size = usize::try_from(limit).map_err(|_| FeedbackError::Internal("limit"))?;
        let has_more = rows.len() > page_size;
        let mut items = Vec::with_capacity(rows.len().min(page_size));
        let mut last_position = None;
        for row in rows.iter().take(page_size) {
            let record = map_review_row(row)?;
            last_position = Some(CursorPosition {
                key: datetime_micros(record.created_at)
                    .map_err(|_| FeedbackError::Internal("cursor timestamp"))?,
                id: record.id,
            });
            items.push(decision_view(&record)?);
        }
        let next_cursor = if has_more {
            last_position
                .map(|position| {
                    encode_cursor(&scope, position)
                        .map_err(|_| FeedbackError::Internal("cursor encode"))
                })
                .transpose()?
        } else {
            None
        };
        Ok(TaskFeedbackView {
            task_id: TaskId::from_uuid(task.id),
            project_id: ProjectId::from_uuid(task.project_id),
            task_status: WireTaskStatus::from(task.status),
            task_revision: task.revision,
            unblock_guidance: if task.status == TaskStatus::Blocked {
                unblock_guidance(&mut *self.pool.acquire().await?, &task).await?
            } else {
                None
            },
            retry_guidance: redact_optional_bounded(task.retry_guidance.as_deref(), 16_000),
            last_feedback_signature: redact_optional_bounded(
                task.last_feedback_signature.as_deref(),
                128,
            ),
            same_signature_streak: task.same_signature_streak,
            needs_attention_reason: redact_optional_bounded(
                task.needs_attention_reason.as_deref(),
                1_000,
            ),
            attempts_used: task.attempts_used,
            max_attempts: task.max_attempts,
            infrastructure_attempts: task.infra_attempts,
            max_infrastructure_attempts: task.max_infra_attempts,
            decisions: CursorPage::new(items, next_cursor),
        })
    }

    /// Updates retry guidance in its own transaction (trusted internal service path).
    ///
    /// # Errors
    ///
    /// Returns validation/not-found/conflict/revision errors or database errors.
    #[allow(clippy::too_many_arguments)]
    pub async fn update_retry_guidance(
        &self,
        task_id: Uuid,
        request: &UpdateRetryGuidanceRequest,
        actor: QueueActor,
        expected_revision: Option<u64>,
        now: OffsetDateTime,
    ) -> Result<RetryGuidanceUpdateOutcome, FeedbackError> {
        let mut tx = self.pool.begin().await?;
        let outcome = Self::update_retry_guidance_in_tx(
            &mut tx,
            task_id,
            request,
            actor,
            expected_revision,
            now,
        )
        .await?;
        tx.commit().await?;
        Ok(outcome)
    }

    /// Updates retry guidance inside the caller's transaction.
    ///
    /// # Errors
    ///
    /// Returns validation/not-found/conflict/revision errors or database errors.
    #[allow(clippy::too_many_arguments)]
    pub async fn update_retry_guidance_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        task_id: Uuid,
        request: &UpdateRetryGuidanceRequest,
        actor: QueueActor,
        expected_revision: Option<u64>,
        now: OffsetDateTime,
    ) -> Result<RetryGuidanceUpdateOutcome, FeedbackError> {
        request.validate().map_err(FeedbackError::Validation)?;
        let expected_revision = expected_revision.or(request.expected_revision);
        let Some(guidance_slot) = &request.retry_guidance else {
            return Err(validation_issue(
                "",
                "required",
                "retry_guidance must be provided (use null to clear it).",
            ));
        };
        let validated = validate_retry_guidance(guidance_slot.as_deref())
            .map_err(|error| map_split_error(&error, "children"))?;
        let task = crate::queue::tx::lock_admission_task(tx, task_id, None).await?;
        ensure_project_active_in_tx(tx, task.project_id).await?;
        if let Some(expected) = expected_revision
            && expected != task.revision
        {
            return Err(FeedbackError::RevisionConflict {
                current: task.revision,
            });
        }
        let updated = update_task_in_tx(
            tx,
            &UpdateTaskInput {
                task_id,
                expected_revision: Some(task.revision),
                title: None,
                description: None,
                priority: None,
                parent_id: None,
                team_id: None,
                required_capabilities: None,
                role_key: None,
                acceptance_criteria: None,
                retry_guidance: Some(validated.clone()),
                actor,
                now,
            },
        )
        .await?;
        let present = validated.is_some();
        let chars = validated.as_deref().map_or(0, |text| {
            u32::try_from(text.chars().count()).unwrap_or(u32::MAX)
        });
        let payload = serde_json::to_value(TaskFeedbackUpdatedEventPayload {
            task_id: TaskId::from_uuid(updated.id),
            retry_guidance_present: present,
            retry_guidance_chars: chars,
        })
        .map_err(|_| FeedbackError::Internal("feedback event encoding"))?;
        let event = NewEvent::new(
            "task.feedback_updated",
            Some(updated.project_id),
            actor,
            payload,
            now,
        )
        .with_links(Some(updated.id), None, None)
        .with_resource("task", updated.id.to_string(), Some(updated.revision));
        append_event_in_tx(tx, &event).await?;
        record_audit_in_tx(
            tx,
            actor,
            "task.feedback_updated",
            Some(updated.project_id),
            "task",
            updated.id,
            json!({
                "retry_guidance_present": present,
                "retry_guidance_chars": chars,
            }),
        )
        .await?;
        Ok(RetryGuidanceUpdateOutcome {
            task: updated,
            guidance_present: present,
            guidance_chars: chars,
        })
    }

    /// Applies an explicit human unblock in its own transaction.
    ///
    /// # Errors
    ///
    /// Returns validation/not-found/conflict/revision/idempotency errors or database errors.
    #[allow(clippy::too_many_arguments)]
    pub async fn unblock_task(
        &self,
        task_id: Uuid,
        request: &UnblockRequest,
        actor: QueueActor,
        expected_revision: Option<u64>,
        idempotency_key: Option<&str>,
        now: OffsetDateTime,
    ) -> Result<UnblockOutcome, FeedbackError> {
        let mut tx = self.pool.begin().await?;
        let outcome = Self::unblock_task_in_tx(
            &mut tx,
            task_id,
            request,
            actor,
            expected_revision,
            idempotency_key,
            now,
        )
        .await?;
        tx.commit().await?;
        Ok(outcome)
    }

    /// Applies an explicit human unblock inside the caller's transaction.
    ///
    /// # Errors
    ///
    /// Returns validation/not-found/conflict/revision/idempotency errors or database errors.
    #[allow(clippy::too_many_lines, clippy::too_many_arguments)]
    pub async fn unblock_task_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        task_id: Uuid,
        request: &UnblockRequest,
        actor: QueueActor,
        expected_revision: Option<u64>,
        idempotency_key: Option<&str>,
        now: OffsetDateTime,
    ) -> Result<UnblockOutcome, FeedbackError> {
        // A queue actor alone cannot prove session authentication (PATs are users too).
        // Without an artifact store only ordinary tasks can be admitted.
        match Self::unblock_authenticated_in_tx(
            tx,
            task_id,
            request,
            actor,
            false,
            None,
            expected_revision,
            idempotency_key,
            now,
        )
        .await?
        {
            TaskWrite::Recorded(outcome, _) => Ok(*outcome),
            TaskWrite::Reconciled(error, _) => Err(error.into()),
        }
    }

    #[allow(clippy::too_many_lines, clippy::too_many_arguments)]
    pub(super) async fn unblock_authenticated_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        task_id: Uuid,
        request: &UnblockRequest,
        actor: QueueActor,
        session: bool,
        store: Option<&crate::artifacts::ArtifactStore>,
        expected_revision: Option<u64>,
        idempotency_key: Option<&str>,
        now: OffsetDateTime,
    ) -> Result<TaskWrite<UnblockOutcome>, FeedbackError> {
        let issues = request.validation_issues();
        if !issues.is_empty() {
            return Err(validation_issues(issues));
        }
        let idempotency_key = validate_idempotency_key(idempotency_key)?;
        let expected_revision = expected_revision.or(request.expected_revision);
        let task = crate::queue::tx::lock_admission_task(tx, task_id, None).await?;
        ensure_project_active_in_tx(tx, task.project_id).await?;
        let fingerprint_value = json!({
            "reset_signature_streak": request.reset_signature_streak,
            "grant_extra_attempts": request.grant_extra_attempts,
            "reason": request.reason,
            "expected_revision": request.expected_revision,
            "effective_expected_revision": expected_revision,
        });
        let fingerprint = request_fingerprint(&fingerprint_value)?;
        let dedupe_key = idempotency_key
            .as_deref()
            .map(|key| idempotency_dedupe_key("unblock", task_id, actor, key));
        if let Some(dedupe_key) = dedupe_key.as_deref()
            && let Some((event_type, payload)) =
                find_event_by_dedupe_key_in_tx(tx, dedupe_key).await?
        {
            if event_type != "task.unblocked"
                || payload.get("request_fingerprint").and_then(Value::as_str)
                    != Some(fingerprint.as_str())
            {
                return Err(FeedbackError::IdempotencyConflict(
                    "Idempotency key was reused with a different unblock request.",
                ));
            }
            let next_command_id = payload
                .get("next_command_id")
                .and_then(Value::as_str)
                .and_then(|raw| raw.parse::<Uuid>().ok());
            return Ok(TaskWrite::Recorded(
                Box::new(UnblockOutcome {
                    task,
                    reset_signature_streak: request.reset_signature_streak,
                    granted_extra_attempts: request.grant_extra_attempts,
                    next_command_id,
                    replayed: true,
                }),
                None,
            ));
        }
        if let Some(expected) = expected_revision
            && expected != task.revision
        {
            return Err(FeedbackError::RevisionConflict {
                current: task.revision,
            });
        }
        let evidence = crate::queue::evidence::check(tx, store, &task, None, now).await?;
        if let Some(reason) = evidence.reason() {
            return Ok(TaskWrite::Reconciled(
                crate::queue::QueueError::Conflict(reason),
                evidence.guard(),
            ));
        }
        let requirement = unblock_guidance(tx.as_mut(), &task).await?.filter(|kind| {
            *kind != UnblockGuidance::ExtraAttempts || request.grant_extra_attempts > 0
        });
        let guidance = if let Some(kind) = requirement {
            let note = request
                .reason
                .as_deref()
                .and_then(|text| text.trim().strip_prefix("Guidance:"));
            let guidance =
                validate_retry_guidance(note).map_err(|error| map_split_error(&error, "reason"))?;
            if !session
                || actor.account_id().is_none()
                || expected_revision.is_none()
                || guidance.is_none()
            {
                return Err(FeedbackError::Conflict(
                    if kind == UnblockGuidance::Evidence {
                        "Evidence required. Use a reviewer session, current revision and 'Guidance: <supplied evidence>'."
                    } else {
                        "Scope/budget escalation: split remaining reviewer findings into child tasks via /split, or use a reviewer session, current revision and 'Guidance: <revised scope>'."
                    },
                ));
            }
            guidance
        } else {
            None
        };
        let plan = plan_unblock(&UnblockInput {
            status: task.status,
            kind: task.kind,
            attempts_used: task.attempts_used,
            max_attempts: task.max_attempts,
            infra_attempts: task.infra_attempts,
            max_infra_attempts: task.max_infra_attempts,
            reset_signature_streak: request.reset_signature_streak,
            grant_extra_attempts: request.grant_extra_attempts,
        })
        .map_err(|error| map_split_error(&error, "children"))?;
        let previous_reason = task
            .needs_attention_reason
            .as_deref()
            .and_then(|value| redact_optional_bounded(Some(value), 1_000));
        let reason_text = request
            .reason
            .as_deref()
            .map(|value| redact_bounded(value, 1_000))
            .filter(|value| !value.is_empty());
        let mut current = task.clone();
        if request.reset_signature_streak || guidance.is_some() {
            current = update_task_review_state_in_tx(
                tx,
                &TaskReviewStateInput {
                    task_id,
                    expected_revision: Some(current.revision),
                    last_feedback_signature: request.reset_signature_streak.then_some(None),
                    same_signature_streak: request.reset_signature_streak.then_some(0),
                    needs_attention_reason: None,
                    branch_name: None,
                    retry_guidance: guidance.map(Some),
                    actor,
                    now,
                },
            )
            .await?;
            if request.reset_signature_streak
                && let Some(account_id) = actor.account_id()
            {
                let latest_run: Option<Uuid> = sqlx::query_scalar(
                    "SELECT id FROM runs WHERE task_id = $1 \
                     ORDER BY attempt_number DESC, id DESC LIMIT 1",
                )
                .bind(task.id)
                .fetch_optional(tx.as_mut())
                .await?;
                if let Some(run_id) = latest_run {
                    insert_review_decision_in_tx(
                        tx,
                        &InsertReviewDecisionInput {
                            run_id,
                            task_id: task.id,
                            source: ReviewDecisionSource::Human,
                            actor_account_id: Some(account_id),
                            verdict: ReviewDecisionVerdict::RequestChanges,
                            feedback: Some(
                                "Human unblock reset the review feedback signature streak."
                                    .to_owned(),
                            ),
                            feedback_signature: None,
                            findings: json!([]),
                            policy_snapshot: json!({
                                "action": "human_unblock",
                                "reset_signature_streak": true,
                            }),
                            actor,
                            now,
                        },
                    )
                    .await?;
                }
            }
        }
        if plan.max_attempts_after != current.max_attempts {
            current =
                update_task_max_attempts_in_tx(tx, &current, plan.max_attempts_after, actor, now)
                    .await?;
        }
        let mut updated = crate::queue::tx::transition_unblocked_task_in_tx(
            tx,
            &TaskTransitionInput {
                task_id,
                expected_status: Some(TaskStatus::Blocked),
                expected_revision: Some(current.revision),
                to: TaskStatus::Ready,
                reason: Some("unblocked".to_owned()),
                attempt_budget: None,
                actor,
                now,
            },
        )
        .await?;
        let next_command_id = enqueue_retry_in_tx(tx, &mut updated, actor, now).await?;
        let mut payload_value = serde_json::to_value(TaskUnblockedEventPayload {
            task_id: TaskId::from_uuid(updated.id),
            from_status: WireTaskStatus::from(TaskStatus::Blocked),
            to_status: WireTaskStatus::from(updated.status),
            reset_signature_streak: request.reset_signature_streak,
            granted_extra_attempts: request.grant_extra_attempts,
            attempts_used: updated.attempts_used,
            max_attempts: updated.max_attempts,
            next_command_id: next_command_id.map(CommandId::from_uuid),
            previous_needs_attention_reason: previous_reason.clone(),
        })
        .map_err(|_| FeedbackError::Internal("unblock event encoding"))?;
        if let Some(object) = payload_value.as_object_mut() {
            object.insert("request_fingerprint".to_owned(), Value::String(fingerprint));
        }
        let mut event = NewEvent::new(
            "task.unblocked",
            Some(updated.project_id),
            actor,
            payload_value,
            now,
        )
        .with_links(Some(updated.id), None, None)
        .with_resource("task", updated.id.to_string(), Some(updated.revision));
        if let Some(dedupe_key) = dedupe_key {
            event = event.with_dedupe_key(dedupe_key);
        }
        append_event_in_tx(tx, &event).await?;
        record_audit_in_tx(
            tx,
            actor,
            "task.unblocked",
            Some(updated.project_id),
            "task",
            updated.id,
            json!({
                "task_id": updated.id,
                "from_status": "blocked",
                "to_status": updated.status.as_str(),
                "reset_signature_streak": request.reset_signature_streak,
                "granted_extra_attempts": request.grant_extra_attempts,
                "attempts_used": updated.attempts_used,
                "max_attempts": updated.max_attempts,
                "next_command_id": next_command_id,
                "previous_needs_attention_reason": previous_reason,
                "reason": reason_text,
            }),
        )
        .await?;
        Ok(TaskWrite::Recorded(
            Box::new(UnblockOutcome {
                task: updated,
                reset_signature_streak: request.reset_signature_streak,
                granted_extra_attempts: request.grant_extra_attempts,
                next_command_id,
                replayed: false,
            }),
            evidence.guard(),
        ))
    }

    /// Creates a split goal and child Backlog tasks in its own transaction.
    ///
    /// # Errors
    ///
    /// Returns validation/not-found/conflict/revision/idempotency errors or database errors.
    pub async fn split_task(
        &self,
        task_id: Uuid,
        request: &SplitTaskRequest,
        actor: QueueActor,
        expected_revision: Option<u64>,
        idempotency_key: Option<&str>,
        now: OffsetDateTime,
    ) -> Result<SplitOutcome, FeedbackError> {
        let mut tx = self.pool.begin().await?;
        let outcome = Self::split_task_in_tx(
            &mut tx,
            task_id,
            request,
            actor,
            expected_revision,
            idempotency_key,
            now,
        )
        .await?;
        tx.commit().await?;
        Ok(outcome)
    }

    /// Creates a split goal and child Backlog tasks inside the caller's transaction.
    ///
    /// # Errors
    ///
    /// Returns validation/not-found/conflict/revision/idempotency errors or database errors.
    #[allow(clippy::too_many_lines, clippy::too_many_arguments)]
    pub async fn split_task_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        task_id: Uuid,
        request: &SplitTaskRequest,
        actor: QueueActor,
        expected_revision: Option<u64>,
        idempotency_key: Option<&str>,
        now: OffsetDateTime,
    ) -> Result<SplitOutcome, FeedbackError> {
        let issues = request.validation_issues();
        if !issues.is_empty() {
            return Err(validation_issues(issues));
        }
        let idempotency_key = validate_idempotency_key(idempotency_key)?;
        let expected_revision = expected_revision.or(request.expected_revision);
        let task = crate::queue::tx::lock_admission_task(tx, task_id, None).await?;
        ensure_project_active_in_tx(tx, task.project_id).await?;
        let fingerprint = request_fingerprint(&json!({
            "request": request,
            "effective_expected_revision": expected_revision,
        }))?;
        let dedupe_key = idempotency_key
            .as_deref()
            .map(|key| idempotency_dedupe_key("split", task_id, actor, key));
        if let Some(dedupe_key) = dedupe_key.as_deref()
            && let Some((event_type, payload)) =
                find_event_by_dedupe_key_in_tx(tx, dedupe_key).await?
        {
            if event_type != "task.split"
                || payload.get("request_fingerprint").and_then(Value::as_str)
                    != Some(fingerprint.as_str())
            {
                return Err(FeedbackError::IdempotencyConflict(
                    "Idempotency key was reused with a different split request.",
                ));
            }
            return replay_split_outcome(tx, task, &payload).await;
        }
        if let Some(expected) = expected_revision
            && expected != task.revision
        {
            return Err(FeedbackError::RevisionConflict {
                current: task.revision,
            });
        }
        let source_prefix = if request.children.is_empty() {
            "findings"
        } else {
            "children"
        };
        let limits = SplitLimits::default();
        let drafts = if request.children.is_empty() {
            let findings: Vec<SplitFinding> = request
                .findings
                .iter()
                .map(|finding| SplitFinding {
                    key: None,
                    file: finding.file.clone(),
                    line: finding.line,
                    severity: finding.severity.into(),
                    message: finding.message.clone(),
                })
                .collect();
            drafts_from_findings(&findings, &limits)
                .map_err(|error| map_split_error(&error, source_prefix))?
        } else {
            request
                .children
                .iter()
                .map(split_child_draft_from_request)
                .collect()
        };
        let existing_rows = sqlx::query(sqlx::AssertSqlSafe(format!(
            "WITH RECURSIVE anc AS ( \
                 SELECT id, parent_id FROM tasks WHERE id = $2 AND deleted_at IS NULL \
                 UNION \
                 SELECT t.id, t.parent_id FROM tasks t JOIN anc a ON t.id = a.parent_id \
                 WHERE t.deleted_at IS NULL \
             ) \
             SELECT {TASK_COLUMNS} FROM tasks \
             WHERE deleted_at IS NULL \
               AND (id = $1 OR id IN (SELECT id FROM anc) OR parent_id = $1)"
        )))
        .bind(task.id)
        .bind(task.parent_id)
        .fetch_all(tx.as_mut())
        .await?;
        let mut seen_nodes = BTreeSet::new();
        let mut existing_tasks = Vec::new();
        for row in &existing_rows {
            let record = map_task_row(row)?;
            if seen_nodes.insert(record.id) {
                existing_tasks.push(to_core_split_node(&record));
            }
        }
        let parent_node = to_core_split_node(&task);
        let plan = plan_split(&SplitPlanInput {
            parent: parent_node,
            parent_priority: task.priority,
            existing_tasks,
            drafts,
            limits,
        })
        .map_err(|error| map_split_error(&error, source_prefix))?;
        let mut children = Vec::with_capacity(plan.children.len());
        for child in &plan.children {
            let record = create_task_in_tx(
                tx,
                &CreateTaskInput {
                    project_id: task.project_id,
                    parent_id: Some(task.id),
                    team_id: task.team_id,
                    required_capabilities: task.required_capabilities.clone(),
                    title: child.title.clone(),
                    description: child.description.clone(),
                    kind: child.kind,
                    priority: child.priority,
                    role_key: task.role_key.clone(),
                    acceptance_criteria: child.acceptance_criteria.clone(),
                    retry_guidance: None,
                    actor,
                    now,
                },
            )
            .await?;
            children.push((child.key.clone(), record));
        }
        let parent = if plan.parent_status_after == task.status {
            // A split changes the parent's children even when its status stays the same.
            // Advance the locked revision so a second dialog cannot repeat the split.
            // Keyed replays return above, before the optimistic revision check.
            sqlx::query(
                "UPDATE tasks SET revision=revision+1, updated_at=$2, \
                         updated_by=COALESCE($3, updated_by) WHERE id=$1",
            )
            .bind(task.id)
            .bind(now)
            .bind(actor.account_id())
            .execute(tx.as_mut())
            .await?;
            lock_task_in_tx(tx, task.id)
                .await?
                .ok_or(FeedbackError::NotFound)?
        } else {
            transition_task_in_tx(
                tx,
                &TaskTransitionInput {
                    task_id: task.id,
                    expected_status: Some(task.status),
                    expected_revision: Some(task.revision),
                    to: plan.parent_status_after,
                    reason: Some("split_goal".to_owned()),
                    attempt_budget: None,
                    actor,
                    now,
                },
            )
            .await?
        };
        let child_refs: Vec<SplitChildEventRef> = children
            .iter()
            .map(|(key, record)| SplitChildEventRef {
                key: key.clone(),
                task_id: TaskId::from_uuid(record.id),
            })
            .collect();
        let mut payload_value = serde_json::to_value(TaskSplitEventPayload {
            parent_task_id: TaskId::from_uuid(parent.id),
            parent_derived_status: WireTaskStatus::from(plan.parent_derived_status),
            parent_status_after: WireTaskStatus::from(plan.parent_status_after),
            child_count: u32::try_from(children.len()).unwrap_or(u32::MAX),
            children: child_refs,
        })
        .map_err(|_| FeedbackError::Internal("split event encoding"))?;
        if let Some(object) = payload_value.as_object_mut() {
            object.insert("request_fingerprint".to_owned(), Value::String(fingerprint));
        }
        let has_idempotency_key = dedupe_key.is_some();
        let mut event = NewEvent::new(
            "task.split",
            Some(task.project_id),
            actor,
            payload_value,
            now,
        )
        .with_links(Some(parent.id), None, None)
        .with_resource("task", parent.id.to_string(), Some(parent.revision));
        if let Some(dedupe_key) = dedupe_key {
            event = event.with_dedupe_key(dedupe_key);
        }
        append_event_in_tx(tx, &event).await?;
        let child_task_ids: Vec<Value> = children
            .iter()
            .map(|(_, record)| Value::String(record.id.to_string()))
            .collect();
        record_audit_in_tx(
            tx,
            actor,
            "task.split_created",
            Some(task.project_id),
            "task",
            parent.id,
            json!({
                "parent_task_id": parent.id,
                "child_count": children.len(),
                "child_task_ids": child_task_ids,
                "parent_derived_status": plan.parent_derived_status.as_str(),
                "parent_status_after": plan.parent_status_after.as_str(),
                "idempotency_key_present": has_idempotency_key,
            }),
        )
        .await?;
        Ok(SplitOutcome {
            parent,
            parent_derived_status: plan.parent_derived_status,
            parent_status_after: plan.parent_status_after,
            children,
            replayed: false,
        })
    }

    /// Loads the configured reviewer-configuration-failure policy for a project.
    ///
    /// # Errors
    ///
    /// Returns [`FeedbackError::NotFound`] for an unknown project or database errors.
    pub async fn reviewer_config_failure_policy(
        &self,
        project_id: Uuid,
    ) -> Result<ReviewerConfigFailurePolicy, FeedbackError> {
        let settings: Option<Json<Value>> = sqlx::query_scalar(
            "SELECT settings FROM projects WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(project_id)
        .fetch_optional(&self.pool)
        .await?;
        let settings = settings.ok_or(FeedbackError::NotFound)?;
        Ok(parse_reviewer_config_failure_policy(&settings.0))
    }

    /// Applies the project's reviewer-configuration-failure policy.
    ///
    /// The deterministic default is [`ReviewerConfigFailurePolicy::Block`] (no side effects; the
    /// task stays blocked for a human). Only when the project settings explicitly contain
    /// `"reviewer_config_failure_policy": "split"` does this create diagnosed remediation children
    /// under the blocked parent using the shared split planner.
    ///
    /// # Errors
    ///
    /// Returns validation/not-found/conflict/idempotency errors or database errors.
    pub async fn handle_reviewer_config_failure(
        &self,
        task_id: Uuid,
        diagnostic: Option<&str>,
        actor: QueueActor,
        now: OffsetDateTime,
    ) -> Result<ReviewerConfigFailureOutcome, FeedbackError> {
        let task = load_task_by_id(&self.pool, task_id).await?;
        let policy = self.reviewer_config_failure_policy(task.project_id).await?;
        match policy {
            ReviewerConfigFailurePolicy::Block => Ok(ReviewerConfigFailureOutcome {
                policy,
                split: None,
            }),
            ReviewerConfigFailurePolicy::SplitRemediation => {
                let message = diagnostic
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                    .map_or_else(
                        || {
                            "Reviewer configuration failed; repair reviewer configuration and rerun review.".to_owned()
                        },
                        |text| redact_bounded(text, 4_000),
                    );
                let request = SplitTaskRequest {
                    children: Vec::new(),
                    findings: vec![ReviewFinding {
                        file: String::new(),
                        line: None,
                        severity: WireSeverity::Blocker,
                        message,
                    }],
                    expected_revision: None,
                };
                let split = self
                    .split_task(task_id, &request, actor, None, None, now)
                    .await?;
                Ok(ReviewerConfigFailureOutcome {
                    policy,
                    split: Some(split),
                })
            }
        }
    }
}

/// Builds the wire task view for a persisted task record.
///
/// # Errors
///
/// Returns an internal error when a timestamp cannot be represented.
pub fn task_view_from_record(task: &TaskRecord) -> Result<TaskView, FeedbackError> {
    Ok(TaskView {
        id: TaskId::from_uuid(task.id),
        project_id: ProjectId::from_uuid(task.project_id),
        parent_id: task.parent_id.map(TaskId::from_uuid),
        team_id: task.team_id.map(atrium_contracts::ids::TeamId::from_uuid),
        required_capabilities: task.required_capabilities.clone(),
        depends_on_task_ids: task
            .depends_on_task_ids
            .iter()
            .copied()
            .map(TaskId::from_uuid)
            .collect(),
        title: task.title.clone(),
        description: (!task.description.is_empty()).then(|| task.description.clone()),
        kind: WireTaskKind::from(task.kind),
        status: WireTaskStatus::from(task.status),
        priority: task.priority,
        role_key: task.role_key.clone(),
        acceptance_criteria: task.acceptance_criteria.clone(),
        retry_guidance: task.retry_guidance.clone(),
        attempts_used: task.attempts_used,
        max_attempts: task.max_attempts,
        infrastructure_attempts: task.infra_attempts,
        last_feedback_signature: task.last_feedback_signature.clone(),
        same_signature_streak: task.same_signature_streak,
        needs_attention_reason: task.needs_attention_reason.clone(),
        branch_name: task.branch_name.clone(),
        autonomy_session_id: task
            .autonomy_session_id
            .map(atrium_contracts::ids::AutonomySessionId::from_uuid),
        autonomy_proposal_id: task
            .autonomy_proposal_id
            .map(atrium_contracts::ids::AutonomyProposalId::from_uuid),
        autonomy_scope: task.autonomy_scope.clone(),
        created_by: task.created_by.map(AccountId::from_uuid),
        created_by_name: None,
        pending_approver_id: task.pending_approver_id.map(AccountId::from_uuid),
        updated_by: task.updated_by.map(AccountId::from_uuid),
        revision: task.revision,
        created_at: timestamp_from_datetime(task.created_at)?,
        updated_at: timestamp_from_datetime(task.updated_at)?,
    })
}

/// Converts a service outcome into the split HTTP response.
///
/// # Errors
///
/// Returns internal/validation errors when a task view timestamp is invalid.
pub fn split_response_from_outcome(
    outcome: &SplitOutcome,
) -> Result<SplitTaskResponse, FeedbackError> {
    let children = outcome
        .children
        .iter()
        .map(|(key, record)| {
            Ok(SplitChildView {
                key: key.clone(),
                task: task_view_from_record(record)?,
            })
        })
        .collect::<Result<Vec<_>, FeedbackError>>()?;
    Ok(SplitTaskResponse {
        parent: task_view_from_record(&outcome.parent)?,
        parent_derived_status: WireTaskStatus::from(outcome.parent_derived_status),
        children,
    })
}

/// Converts a service outcome into the unblock HTTP response.
///
/// # Errors
///
/// Returns internal/validation errors when a task view timestamp is invalid.
pub fn unblock_response_from_outcome(
    outcome: &UnblockOutcome,
) -> Result<UnblockResponse, FeedbackError> {
    Ok(UnblockResponse {
        task: task_view_from_record(&outcome.task)?,
        reset_signature_streak: outcome.reset_signature_streak,
        granted_extra_attempts: outcome.granted_extra_attempts,
        next_command_id: outcome.next_command_id.map(CommandId::from_uuid),
    })
}

/// Validates and normalizes an optional `Idempotency-Key` header value.
///
/// # Errors
///
/// Returns a header validation issue when the value is blank, too long or contains control
/// characters.
pub(crate) fn validate_idempotency_key(raw: Option<&str>) -> Result<Option<String>, FeedbackError> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.chars().count() > MAX_IDEMPOTENCY_KEY_CHARS
        || trimmed.chars().any(char::is_control)
    {
        return Err(FeedbackError::Validation(vec![ValidationIssue::header(
            "/Idempotency-Key",
            "invalid_format",
            "Idempotency-Key must be 1..=200 printable characters.",
        )]));
    }
    Ok(Some(trimmed.to_owned()))
}

#[allow(clippy::too_many_lines)]
fn map_split_error(error: &SplitError, source_prefix: &'static str) -> FeedbackError {
    match error {
        SplitError::ParentKindIneligible { .. } => {
            FeedbackError::Conflict("Task kind cannot be split into remediation children.")
        }
        SplitError::ParentStatusIneligible { .. } => {
            FeedbackError::Conflict("Task status cannot be split.")
        }
        SplitError::NoChildren => validation_issue(
            format!("/{source_prefix}"),
            "required",
            "Provide at least one child draft or finding.",
        ),
        SplitError::TooManyChildren { max, .. } => validation_issue(
            format!("/{source_prefix}"),
            "too_long",
            format!("A split may create at most {max} children."),
        ),
        SplitError::DepthExceeded { max_depth } => validation_issue(
            "/parent_id",
            "out_of_range",
            format!("Split depth would exceed {max_depth}."),
        ),
        SplitError::ChildKindIneligible { index, .. } => validation_issue(
            format!("/{source_prefix}/{index}/kind"),
            "invalid_enum",
            "Design studies cannot be created as split remediation children.",
        ),
        SplitError::ProjectMismatch => validation_issue(
            "/parent_id",
            "invalid_reference",
            "Parent, lineage and children must share the same project.",
        ),
        SplitError::CycleDetected { .. } => validation_issue(
            "/parent_id",
            "cycle_detected",
            "Task lineage must not contain a cycle.",
        ),
        SplitError::SelfParent { index } => validation_issue(
            format!("/{source_prefix}/{index}"),
            "self_parent",
            "A child cannot be its own parent.",
        ),
        SplitError::InvalidParentReference { index } => validation_issue(
            format!("/{source_prefix}/{index}/parent_id"),
            "invalid_reference",
            "Child parent_id must reference the split parent task.",
        ),
        SplitError::DuplicateKey { index } => validation_issue(
            format!("/{source_prefix}/{index}/key"),
            "duplicate",
            "Child keys must be unique after normalization.",
        ),
        SplitError::InvalidKey { index } => validation_issue(
            format!("/{source_prefix}/{index}/key"),
            "invalid_format",
            "Child key must be 1..=64 lowercase letters, digits or -_.:",
        ),
        SplitError::MissingTitle { index } => validation_issue(
            format!("/{source_prefix}/{index}/title"),
            "required",
            "Child title must not be empty.",
        ),
        SplitError::TitleTooLong { index, max_chars } => validation_issue(
            format!("/{source_prefix}/{index}/title"),
            "too_long",
            format!("Child title must be at most {max_chars} characters."),
        ),
        SplitError::TextTooLong {
            index,
            field,
            max_chars,
        } => validation_issue(
            format!("/{source_prefix}/{index}/{field}"),
            "too_long",
            format!("Must be at most {max_chars} characters."),
        ),
        SplitError::InvalidPriority { index } => validation_issue(
            format!("/{source_prefix}/{index}/priority"),
            "out_of_range",
            "Priority is outside the allowed range.",
        ),
        SplitError::DuplicateDraftId { index } => validation_issue(
            format!("/{source_prefix}/{index}/draft_id"),
            "duplicate",
            "Draft ids must be unique.",
        ),
        SplitError::OrphanLineage { .. } => {
            FeedbackError::Conflict("Task lineage is incomplete or invalid.")
        }
        SplitError::EmptyFinding { index } => validation_issue(
            format!("/findings/{index}/message"),
            "required",
            "Finding message must not be empty.",
        ),
        SplitError::RetryGuidanceTooLong { max_chars } => validation_issue(
            "/retry_guidance",
            "too_long",
            format!("Retry guidance must be at most {max_chars} characters."),
        ),
        SplitError::UnblockInvalidState { .. } => {
            FeedbackError::Conflict("Task is not blocked and cannot be unblocked.")
        }
        SplitError::UnblockExtraAttemptsOutOfRange { max } => validation_issue(
            "/grant_extra_attempts",
            "out_of_range",
            format!("Extra attempts grant must be between 0 and {max}."),
        ),
        SplitError::UnblockGrantRequired { .. } => validation_issue(
            "/grant_extra_attempts",
            "required",
            "Agent attempt budget is exhausted; grant extra attempts to unblock.",
        ),
        SplitError::UnblockMaxAttemptsExceeded { max } => validation_issue(
            "/grant_extra_attempts",
            "out_of_range",
            format!("Extra attempts grant would exceed the maximum of {max} attempts."),
        ),
    }
}

fn split_child_draft_from_request(child: &SplitChildDraftRequest) -> SplitChildDraft {
    SplitChildDraft {
        key: child.key.clone(),
        title: child.title.clone(),
        description: child.description.clone(),
        acceptance_criteria: child.acceptance_criteria.clone(),
        kind: child.kind.map(TaskKind::from),
        priority: child.priority,
        parent_id: child
            .parent_id
            .map(|id| atrium_core::TaskId::new(id.as_uuid())),
        draft_id: child
            .draft_id
            .map(|id| atrium_core::TaskId::new(id.as_uuid())),
    }
}

fn to_core_split_node(record: &TaskRecord) -> SplitTaskNode {
    SplitTaskNode {
        id: atrium_core::TaskId::new(record.id),
        project_id: atrium_core::ProjectId::new(record.project_id),
        parent_id: record.parent_id.map(atrium_core::TaskId::new),
        kind: record.kind,
        status: record.status,
    }
}

async fn replay_split_outcome(
    tx: &mut Transaction<'_, Postgres>,
    parent: TaskRecord,
    payload: &Value,
) -> Result<SplitOutcome, FeedbackError> {
    let parent_derived_status = payload
        .get("parent_derived_status")
        .and_then(Value::as_str)
        .and_then(parse_task_status)
        .ok_or(FeedbackError::Internal("split replay derived status"))?;
    let parent_status_after = payload
        .get("parent_status_after")
        .and_then(Value::as_str)
        .and_then(parse_task_status)
        .ok_or(FeedbackError::Internal("split replay parent status"))?;
    let child_refs = payload
        .get("children")
        .and_then(Value::as_array)
        .ok_or(FeedbackError::Internal("split replay children"))?;
    let mut children = Vec::with_capacity(child_refs.len());
    for child_ref in child_refs {
        let key = child_ref
            .get("key")
            .and_then(Value::as_str)
            .ok_or(FeedbackError::Internal("split replay key"))?
            .to_owned();
        let id_raw = child_ref
            .get("task_id")
            .and_then(Value::as_str)
            .ok_or(FeedbackError::Internal("split replay child id"))?;
        let child_id = Uuid::parse_str(id_raw)
            .map_err(|_| FeedbackError::Internal("split replay child uuid"))?;
        let record = load_task_row_in_tx(tx, child_id)
            .await?
            .ok_or(FeedbackError::Internal("split replay missing child"))?;
        children.push((key, record));
    }
    Ok(SplitOutcome {
        parent,
        parent_derived_status,
        parent_status_after,
        children,
        replayed: true,
    })
}

async fn update_task_max_attempts_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    max_attempts: u32,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<TaskRecord, FeedbackError> {
    let max_attempts_i32 =
        i32::try_from(max_attempts).map_err(|_| FeedbackError::Internal("max attempts"))?;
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
        .bind(i64::try_from(task.revision).map_err(|_| FeedbackError::Internal("revision"))?)
        .fetch_optional(tx.as_mut())
        .await?
        .ok_or(FeedbackError::RevisionConflict {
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
        }),
        now,
    )
    .with_links(Some(task.id), None, None)
    .with_resource("task", task.id.to_string(), Some(updated.revision));
    append_event_in_tx(tx, &event).await?;
    record_audit_in_tx(
        tx,
        actor,
        "task.attempts_granted",
        Some(task.project_id),
        "task",
        task.id,
        json!({
            "task_id": task.id,
            "previous_max_attempts": task.max_attempts,
            "max_attempts": updated.max_attempts,
            "attempts_used": updated.attempts_used,
        }),
    )
    .await?;
    Ok(updated)
}

async fn load_task_by_id(pool: &PgPool, task_id: Uuid) -> Result<TaskRecord, FeedbackError> {
    let sql = format!("SELECT {TASK_COLUMNS} FROM tasks WHERE id = $1 AND deleted_at IS NULL");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(task_id)
        .fetch_optional(pool)
        .await?
        .ok_or(FeedbackError::NotFound)?;
    Ok(map_task_row(&row)?)
}

async fn load_task_row_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task_id: Uuid,
) -> Result<Option<TaskRecord>, FeedbackError> {
    let sql = format!("SELECT {TASK_COLUMNS} FROM tasks WHERE id = $1 AND deleted_at IS NULL");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(task_id)
        .fetch_optional(tx.as_mut())
        .await?;
    row.as_ref()
        .map(map_task_row)
        .transpose()
        .map_err(FeedbackError::from)
}

async fn ensure_project_active_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> Result<(), FeedbackError> {
    let status: Option<String> =
        sqlx::query_scalar("SELECT status FROM projects WHERE id = $1 AND deleted_at IS NULL")
            .bind(project_id)
            .fetch_optional(tx.as_mut())
            .await?;
    match status.as_deref() {
        Some("archived") => Err(FeedbackError::Conflict(
            "Project is archived and read-only.",
        )),
        Some(_) => Ok(()),
        None => Err(FeedbackError::NotFound),
    }
}

async fn find_event_by_dedupe_key_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    dedupe_key: &str,
) -> Result<Option<(String, Value)>, FeedbackError> {
    let row = sqlx::query("SELECT type, payload FROM events WHERE dedupe_key = $1")
        .bind(dedupe_key)
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let event_type: String = row.try_get("type")?;
    let payload: Json<Value> = row.try_get("payload")?;
    Ok(Some((event_type, payload.0)))
}

fn request_fingerprint<T: Serialize>(value: &T) -> Result<String, FeedbackError> {
    let bytes =
        serde_json::to_vec(value).map_err(|_| FeedbackError::Internal("request fingerprint"))?;
    Ok(sha256_hex(&bytes))
}

fn idempotency_dedupe_key(prefix: &str, task_id: Uuid, actor: QueueActor, key: &str) -> String {
    let hash = sha256_hex(key.as_bytes());
    format!("{prefix}:v1:{task_id}:{}:{hash}", actor.event_id())
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(output, "{byte:02x}");
    }
    output
}

fn redact_bounded(input: &str, max_chars: usize) -> String {
    let redacted = RedactionConfig::default()
        .with_max_chars(max_chars)
        .redact_text(input);
    bound_text(&redacted, max_chars)
}

fn redact_optional_bounded(input: Option<&str>, max_chars: usize) -> Option<String> {
    input
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| redact_bounded(value, max_chars))
        .filter(|value| !value.is_empty())
}

fn redact_metadata(value: &Value, max_bytes: usize) -> Metadata {
    let redacted = RedactionConfig::default().redact_json_value(value);
    let Value::Object(map) = redacted else {
        return Metadata::new();
    };
    let bytes = serde_json::to_vec(&Value::Object(map.clone())).map_or(usize::MAX, |vec| vec.len());
    if bytes <= max_bytes {
        return map;
    }
    let mut truncated = Metadata::new();
    truncated.insert("truncated".to_owned(), Value::Bool(true));
    truncated.insert(
        "bytes".to_owned(),
        Value::from(u64::try_from(bytes).unwrap_or(u64::MAX)),
    );
    truncated
}

fn timestamp_from_datetime(value: OffsetDateTime) -> Result<Timestamp, FeedbackError> {
    let millis = i64::try_from(value.unix_timestamp_nanos() / 1_000_000)
        .map_err(|_| FeedbackError::Internal("timestamp"))?;
    Timestamp::from_unix_millis(millis).map_err(|_| FeedbackError::Internal("timestamp"))
}

fn wire_decision_source(source: ReviewDecisionSource) -> WireDecisionSource {
    match source {
        ReviewDecisionSource::ReviewerAgent => WireDecisionSource::ReviewerAgent,
        ReviewDecisionSource::Human => WireDecisionSource::Human,
        ReviewDecisionSource::System => WireDecisionSource::System,
    }
}

fn wire_decision_verdict(verdict: ReviewDecisionVerdict) -> WireDecisionVerdict {
    match verdict {
        ReviewDecisionVerdict::Approve => WireDecisionVerdict::Approve,
        ReviewDecisionVerdict::Reject => WireDecisionVerdict::Reject,
        ReviewDecisionVerdict::RequestChanges => WireDecisionVerdict::RequestChanges,
    }
}

fn decision_view(record: &ReviewDecisionRecord) -> Result<FeedbackDecisionView, FeedbackError> {
    let parsed_findings: Vec<WireReviewFinding> =
        serde_json::from_value(record.findings.clone()).unwrap_or_default();
    let findings = parsed_findings
        .into_iter()
        .take(50)
        .map(|mut finding| {
            finding.file = redact_bounded(&finding.file, 512);
            finding.message = redact_bounded(&finding.message, 4_000);
            finding
        })
        .collect();
    Ok(FeedbackDecisionView {
        id: ReviewDecisionId::from_uuid(record.id),
        run_id: RunId::from_uuid(record.run_id),
        task_id: TaskId::from_uuid(record.task_id),
        source: wire_decision_source(record.source),
        actor_account_id: record.actor_account_id.map(AccountId::from_uuid),
        verdict: wire_decision_verdict(record.verdict),
        feedback: redact_optional_bounded(record.feedback.as_deref(), 16_000),
        feedback_signature: redact_optional_bounded(record.feedback_signature.as_deref(), 128),
        findings,
        policy_snapshot: redact_metadata(&record.policy_snapshot, 16 * 1024),
        created_at: timestamp_from_datetime(record.created_at)?,
    })
}

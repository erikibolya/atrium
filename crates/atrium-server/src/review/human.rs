//! Transactional human review decision service (P2-06 / P2-07 seam).
//!
//! Authorization (project role, PAT scope/read-only/project allowlist, CSRF, agent-token denial)
//! is enforced by the HTTP handler before this service is called. The service validates run/task
//! state inside the same transaction as the decision insert, merge enqueue or feedback-gate
//! transition:
//!
//! - A decision requires `task.status = review`, `run.status = waiting_for_approval`, no prior
//!   human decision on the run and no existing merge command. Otherwise the call returns a typed
//!   `409 conflict` (not awaiting review / already completed / already decided); there is no
//!   silent replay of a decision after the run moved on.
//! - `approve` for `Implementation`/`VisualTask` enqueues `merge_run` idempotently (default
//!   `merge_run:{run_id}` key) and moves the run to `running` (merge phase); the task stays in
//!   `review` until the merge result marks it `done`.
//! - `approve` for `DesignStudy` never enqueues a merge: the task completes `review -> done`
//!   directly, the run moves `waiting_for_approval -> running -> succeeded`, and the project
//!   default branch is untouched.
//! - `reject`/`request_changes` applies the deterministic core feedback gate: a new signature
//!   returns the task to `ready` with the next `run_task` command enqueued; a repeated signature,
//!   multiple blockers, exhausted attempts or distinct-signature limit blocks the task for a human.

use atrium_contracts::common::Metadata;
use atrium_contracts::domain::{
    ReviewFinding as WireFinding, RunStatus as WireRunStatus, TaskStatus as WireTaskStatus,
};
use atrium_contracts::ids::{AccountId, ReviewDecisionId, RunId, TaskId};
use atrium_contracts::reviews::{
    ReviewDecisionSource as WireReviewDecisionSource,
    ReviewDecisionVerdict as WireReviewDecisionVerdict, ReviewDecisionView, ReviewSubmitRequest,
    ReviewSubmitResponse,
};
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::Validate;
use atrium_core::{FailureReason, ReviewVerdict, RunStatus, TaskKind, TaskStatus};
use serde_json::{Value, json};
use sqlx::{PgPool, Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::audit::{AuditActor, AuditRecord, AuditRepository};
use crate::queue::tx::enqueue_approved_merge_in_tx;
use crate::queue::{
    EnqueueMergeRunRequest, InsertReviewDecisionInput, NewEvent, QueueActor, QueueError,
    ReviewDecisionRecord, ReviewDecisionSource, ReviewDecisionVerdict, RunRecord,
    RunTransitionInput, TaskRecord, TaskTransitionInput, append_event_in_tx,
    insert_review_decision_in_tx, lock_run_in_tx, transition_run_in_tx, transition_task_in_tx,
};
use crate::review::gate::{RejectionGateContext, SignatureEvidence, apply_rejection_gate_in_tx};
use crate::review::policy::{
    ReviewPolicyConfig, human_approval_merges, load_project_review_settings_in_tx,
    merge_policy_label, merge_target_permitted,
};

/// Request correlation metadata attached to human review audit rows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HumanReviewContext {
    /// Request correlation id (matches `X-Request-Id`).
    pub request_id: Option<Uuid>,
    /// Peer IP address when provided by the server transport.
    pub ip_address: Option<String>,
    /// Bounded client user agent.
    pub user_agent: Option<String>,
    /// Authenticating PAT id, when the caller used a bearer PAT.
    pub token_id: Option<Uuid>,
    /// Optional team grants to recheck under the task and run locks.
    pub allowed_team_ids: Option<Vec<Uuid>>,
}

/// Input for [`ReviewService::submit_human_review`].
#[derive(Debug, Clone)]
pub struct HumanReviewRequest {
    /// Run being reviewed.
    pub run_id: Uuid,
    /// Authenticated account submitting the decision.
    pub actor_account_id: Uuid,
    /// Contract review body (`decision`, `feedback`, `findings`).
    pub request: ReviewSubmitRequest,
    /// Optional optimistic concurrency revision (run revision / `If-Match`).
    pub expected_revision: Option<u64>,
    /// Request correlation metadata for audit rows.
    pub context: HumanReviewContext,
    /// Explicit service timestamp.
    pub now: OffsetDateTime,
}

/// Result of a committed human review decision.
#[derive(Debug, Clone)]
pub struct HumanReviewOutcome {
    /// Contract response returned by `POST /api/v1/runs/{run_id}/review`.
    pub response: ReviewSubmitResponse,
    /// Stored review decision row.
    pub decision: ReviewDecisionRecord,
    /// Run row after applying the decision.
    pub run: RunRecord,
    /// Task row after applying policy/feedback rules.
    pub task: TaskRecord,
    /// Enqueued merge command id when the decision authorized a merge.
    pub merge_command_id: Option<Uuid>,
    /// Enqueued replacement `run_task` command id when the task returned to `Ready`.
    pub next_run_command_id: Option<Uuid>,
}

type ReviewWrite = crate::queue::service::TaskWrite<HumanReviewOutcome>;

/// PostgreSQL-backed human review decision service.
#[derive(Debug, Clone)]
pub struct ReviewService {
    pool: PgPool,
    config: ReviewPolicyConfig,
    artifacts: Option<crate::artifacts::ArtifactStore>,
}

async fn lock_review_task(
    tx: &mut Transaction<'_, Postgres>,
    request: &HumanReviewRequest,
) -> Result<TaskRecord, QueueError> {
    let task_id = sqlx::query_scalar("SELECT task_id FROM runs WHERE id = $1")
        .bind(request.run_id)
        .fetch_optional(tx.as_mut())
        .await?
        .ok_or(QueueError::NotFound("run"))?;
    crate::queue::tx::lock_admission_task(tx, task_id, request.context.allowed_team_ids.as_deref())
        .await
}

impl ReviewService {
    /// Creates a review service with default core feedback limits.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            config: ReviewPolicyConfig::default(),
            artifacts: None,
        }
    }

    /// Creates a review service with explicit feedback-policy configuration.
    #[must_use]
    pub const fn with_config(pool: PgPool, config: ReviewPolicyConfig) -> Self {
        Self {
            pool,
            config,
            artifacts: None,
        }
    }

    /// Validate Design implementations against the same store as dispatch.
    #[must_use]
    pub fn with_artifact_store(mut self, store: &crate::artifacts::ArtifactStore) -> Self {
        self.artifacts = Some(store.clone());
        self
    }

    /// Returns the underlying PostgreSQL pool.
    #[must_use]
    pub const fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Applies and persists one human review decision atomically.
    ///
    /// # Errors
    ///
    /// Returns [`QueueError::Validation`] for invalid review bodies,
    /// [`QueueError::NotFound`] for an unknown run, [`QueueError::RevisionConflict`] for a stale
    /// expected revision, [`QueueError::Conflict`] when the run is not awaiting review/already
    /// merged/already decided, or database/audit errors.
    #[allow(clippy::too_many_lines)]
    pub async fn submit_human_review(
        &self,
        request: HumanReviewRequest,
    ) -> Result<HumanReviewOutcome, QueueError> {
        request
            .request
            .validate()
            .map_err(|_| QueueError::Validation("Review request failed validation."))?;
        let mut tx = self.pool.begin().await?;
        let task = lock_review_task(&mut tx, &request).await?;
        let now = request.now;
        let outcome = self
            .submit_locked_human_review(&mut tx, task, request)
            .await?;
        outcome.verify_files().await?;
        outcome.commit(tx, now).await
    }

    /// Applies one human decision from the autonomy session review surface inside the caller's
    /// transaction. The service still requires the task to be linked to the autonomy session
    /// (checked by the autonomy caller) and persists through the same single decision path.
    ///
    /// # Errors
    ///
    /// Same as [`Self::submit_human_review`].
    pub(crate) async fn submit_autonomy_review_in_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        request: HumanReviewRequest,
    ) -> Result<ReviewWrite, QueueError> {
        request
            .request
            .validate()
            .map_err(|_| QueueError::Validation("Review request failed validation."))?;
        let task = lock_review_task(tx, &request).await?;
        Box::pin(self.submit_human_review_with_surface_in_tx(tx, task, request, true)).await
    }

    /// Keep the locks used to authorize the validated request through either
    /// the decision or a committed reconciliation of missing Design evidence.
    pub(crate) async fn submit_locked_human_review(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        task: TaskRecord,
        request: HumanReviewRequest,
    ) -> Result<ReviewWrite, QueueError> {
        Box::pin(self.submit_human_review_with_surface_in_tx(tx, task, request, false)).await
    }

    #[allow(clippy::too_many_lines)]
    async fn submit_human_review_with_surface_in_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        task: TaskRecord,
        request: HumanReviewRequest,
        allow_autonomy_linked: bool,
    ) -> Result<ReviewWrite, QueueError> {
        let run = lock_run_in_tx(tx, request.run_id)
            .await?
            .filter(|run| run.task_id == task.id)
            .ok_or(QueueError::NotFound("run"))?;
        if !run.in_team_scope(&task, request.context.allowed_team_ids.as_deref()) {
            return Err(QueueError::NotFound("run"));
        }
        if task.autonomy_session_id.is_some() && !allow_autonomy_linked {
            return Err(QueueError::Conflict(
                "Autonomy-linked runs must be decided on the autonomy session review surface.",
            ));
        }
        if let Some(expected) = request.expected_revision
            && expected != run.revision
        {
            return Err(QueueError::RevisionConflict {
                current: run.revision,
            });
        }
        let project = load_project_review_settings_in_tx(tx, task.project_id).await?;
        if project.status == "archived" {
            return Err(QueueError::Conflict("Project is archived and read-only."));
        }
        if run.merge_commit.is_some() || task.status == TaskStatus::Done {
            return Err(QueueError::Conflict("Run is already completed."));
        }
        if task.status != TaskStatus::Review || run.status != RunStatus::WaitingForApproval {
            return Err(QueueError::Conflict("Run is not awaiting review."));
        }
        let human_decisions: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM review_decisions WHERE run_id = $1 AND source = 'human'",
        )
        .bind(run.id)
        .fetch_one(tx.as_mut())
        .await?;
        if human_decisions > 0 {
            return Err(QueueError::Conflict(
                "Run already has a human review decision.",
            ));
        }
        let merge_commands: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM worker_commands WHERE run_id = $1 AND kind = 'merge_run'",
        )
        .bind(run.id)
        .fetch_one(tx.as_mut())
        .await?;
        if merge_commands > 0 {
            return Err(QueueError::Conflict("Run already has a merge command."));
        }
        let evidence = crate::queue::evidence::check(
            tx,
            self.artifacts.as_ref(),
            &task,
            Some(run.id),
            request.now,
        )
        .await?;
        if let Some(reason) = evidence.reason() {
            evidence
                .reconcile_review(tx, &task, run.id, request.now)
                .await?;
            return Ok(ReviewWrite::Reconciled(
                QueueError::Conflict(reason),
                evidence.guard(),
            ));
        }

        let actor = QueueActor::User(request.actor_account_id);
        let now = request.now;
        let decision_verdict = request.request.decision;
        let findings: Vec<atrium_core::ReviewFinding> = request
            .request
            .findings
            .iter()
            .cloned()
            .map(Into::into)
            .collect();
        let findings_json = serde_json::to_value(&request.request.findings)
            .map_err(|_| QueueError::Internal("review findings encoding"))?;

        match decision_verdict {
            WireReviewDecisionVerdict::Approve => {
                let adopted = crate::queue::tx::existing_verification(tx, run.id).await?;
                if let Some((head, settings)) = &adopted
                    && (task.kind != TaskKind::Implementation
                        || crate::queue::tx::verification_settings(
                            &project.default_branch,
                            project.verify_command.as_deref(),
                        )
                        .as_ref()
                            != Some(settings)
                        || run.head_commit.as_ref() != Some(head)
                        || !run
                            .base_commit
                            .as_deref()
                            .is_some_and(atrium_contracts::worker::is_full_commit_sha)
                        || run.base_commit == run.head_commit
                        || run.base_branch.as_ref() != Some(&project.default_branch)
                        || run.branch_name.as_ref() != Some(&format!("atrium/task-{}", task.id))
                        || run.verify_exit_code != Some(0))
                {
                    return Err(QueueError::Conflict(
                        "Run no longer matches the verified commit.",
                    ));
                }
                let merge_policy = merge_policy_label(project.review_policy);
                let mut policy_snapshot = json!({
                    "review_policy": merge_policy,
                    "task_kind": task.kind.as_str(),
                    "decision": "approve",
                    "source": "human",
                    "default_branch": project.default_branch.trim(),
                    "merges": human_approval_merges(task.kind),
                    "autonomy_linked": task.autonomy_session_id.is_some(),
                    "autonomy_session_id": task.autonomy_session_id,
                });
                if let Some((head, settings)) = &adopted {
                    policy_snapshot["approved_head"] = json!(head);
                    policy_snapshot["approved_base"] = json!(run.base_commit);
                    policy_snapshot["verification_settings"] = json!(settings);
                }
                let decision = insert_review_decision_in_tx(
                    tx,
                    &InsertReviewDecisionInput {
                        run_id: run.id,
                        task_id: task.id,
                        source: ReviewDecisionSource::Human,
                        actor_account_id: Some(request.actor_account_id),
                        verdict: ReviewDecisionVerdict::Approve,
                        feedback: request.request.feedback.clone(),
                        feedback_signature: None,
                        findings: findings_json,
                        policy_snapshot,
                        actor,
                        now,
                    },
                )
                .await?;
                let mut merge_command_id = None;
                let (updated_run, updated_task) = if task.kind == TaskKind::DesignStudy {
                    // Design Studio is human-only and never merges a branch; the explicit human
                    // approval completes the study directly from Review -> Done.
                    let updated_task = transition_task_in_tx(
                        tx,
                        &TaskTransitionInput {
                            task_id: task.id,
                            expected_status: Some(TaskStatus::Review),
                            expected_revision: Some(task.revision),
                            to: TaskStatus::Done,
                            reason: Some("human_approved".to_owned()),
                            attempt_budget: None,
                            actor,
                            now,
                        },
                    )
                    .await?;
                    let running = transition_run_in_tx(
                        tx,
                        &RunTransitionInput {
                            run_id: run.id,
                            expected_status: Some(RunStatus::WaitingForApproval),
                            expected_revision: Some(run.revision),
                            to: RunStatus::Running,
                            failure_reason: None,
                            failure_feedback: None,
                            failure_message: None,
                            actor,
                            now,
                        },
                    )
                    .await?;
                    let succeeded = transition_run_in_tx(
                        tx,
                        &RunTransitionInput {
                            run_id: run.id,
                            expected_status: Some(RunStatus::Running),
                            expected_revision: Some(running.revision),
                            to: RunStatus::Succeeded,
                            failure_reason: None,
                            failure_feedback: None,
                            failure_message: None,
                            actor,
                            now,
                        },
                    )
                    .await?;
                    let event = NewEvent::new(
                        "run.event",
                        Some(task.project_id),
                        actor,
                        json!({
                            "event_type": "review.human_approved",
                            "run_id": run.id,
                            "task_id": task.id,
                            "decision_id": decision.id,
                            "verdict": "approve",
                            "task_kind": task.kind.as_str(),
                            "merge_required": false,
                        }),
                        now,
                    )
                    .with_links(Some(task.id), Some(run.id), None)
                    .with_resource(
                        "run",
                        run.id.to_string(),
                        Some(succeeded.revision),
                    );
                    append_event_in_tx(tx, &event).await?;
                    (succeeded, updated_task)
                } else if human_approval_merges(task.kind) {
                    if !merge_target_permitted(&project.default_branch) {
                        return Err(QueueError::Conflict(
                            "Merge target branch is protected and cannot be merged.",
                        ));
                    }
                    let target_branch = project.default_branch.trim().to_owned();
                    let task_branch = run
                        .branch_name
                        .clone()
                        .or_else(|| task.branch_name.clone())
                        .map(|branch| branch.trim().to_owned())
                        .filter(|branch| !branch.is_empty())
                        .unwrap_or_else(|| format!("atrium/task-{}", task.id));
                    if task_branch == target_branch
                        || atrium_contracts::worker::is_protected_branch(&task_branch)
                    {
                        return Err(QueueError::Conflict(
                            "Task branch must differ from the merge target.",
                        ));
                    }
                    let running = transition_run_in_tx(
                        tx,
                        &RunTransitionInput {
                            run_id: run.id,
                            expected_status: Some(RunStatus::WaitingForApproval),
                            expected_revision: Some(run.revision),
                            to: RunStatus::Running,
                            failure_reason: None,
                            failure_feedback: None,
                            failure_message: None,
                            actor,
                            now,
                        },
                    )
                    .await?;
                    let mut payload = json!({
                        "run_id": run.id,
                        "task_id": task.id,
                        "task_branch": task_branch,
                        "target_branch": target_branch,
                    });
                    if let Some((_, settings)) = adopted {
                        payload["verification_settings"] = json!(settings);
                    }
                    let enqueue = enqueue_approved_merge_in_tx(
                        tx,
                        &EnqueueMergeRunRequest {
                            run_id: run.id,
                            idempotency_key: None,
                            payload,
                            priority: None,
                            actor,
                            now,
                        },
                    )
                    .await?;
                    merge_command_id = Some(enqueue.command.id);
                    let event = NewEvent::new(
                        "run.event",
                        Some(task.project_id),
                        actor,
                        json!({
                            "event_type": "review.merge_authorized",
                            "run_id": run.id,
                            "task_id": task.id,
                            "decision_id": decision.id,
                            "verdict": "approve",
                            "source": "human",
                            "merge_policy": merge_policy,
                            "merge_command_id": enqueue.command.id,
                            "target_branch": target_branch,
                            "task_branch": task_branch,
                        }),
                        now,
                    )
                    .with_links(Some(task.id), Some(run.id), None)
                    .with_resource(
                        "run",
                        run.id.to_string(),
                        Some(running.revision),
                    );
                    append_event_in_tx(tx, &event).await?;
                    (running, task.clone())
                } else {
                    return Err(QueueError::Conflict(
                        "Task kind does not support review approval.",
                    ));
                };

                record_human_audit_in_tx(
                    tx,
                    &request.context,
                    request.actor_account_id,
                    task.project_id,
                    "review.human_decision",
                    decision.id,
                    task.id,
                    run.id,
                    json!({
                        "decision_id": decision.id,
                        "run_id": run.id,
                        "task_id": task.id,
                        "verdict": "approve",
                        "task_kind": task.kind.as_str(),
                        "task_status": updated_task.status.as_str(),
                        "run_status": updated_run.status.as_str(),
                        "merge_command_id": merge_command_id,
                    }),
                )
                .await?;
                let response = ReviewSubmitResponse {
                    decision: review_decision_view(&decision)?,
                    run_status: WireRunStatus::from(updated_run.status),
                    task_status: WireTaskStatus::from(updated_task.status),
                };
                Ok(ReviewWrite::Recorded(
                    Box::new(HumanReviewOutcome {
                        response,
                        decision,
                        run: updated_run,
                        task: updated_task,
                        merge_command_id,
                        next_run_command_id: None,
                    }),
                    evidence.guard(),
                ))
            }
            WireReviewDecisionVerdict::Reject | WireReviewDecisionVerdict::RequestChanges => {
                let decision_verdict = if decision_verdict == WireReviewDecisionVerdict::Reject {
                    ReviewDecisionVerdict::Reject
                } else {
                    ReviewDecisionVerdict::RequestChanges
                };
                let signature = SignatureEvidence {
                    verdict: ReviewVerdict::Reject,
                    error_code: None,
                    summary: None,
                    error: None,
                    feedback: request.request.feedback.clone(),
                };
                let gate = Box::pin(apply_rejection_gate_in_tx(
                    tx,
                    RejectionGateContext {
                        run_id: run.id,
                        task_id: task.id,
                        source: ReviewDecisionSource::Human,
                        actor_account_id: Some(request.actor_account_id),
                        decision_verdict,
                        feedback: request.request.feedback.clone(),
                        findings,
                        signature,
                        failure_reason: FailureReason::ReviewRejected,
                        failure_feedback: request.request.feedback.clone(),
                        policy_snapshot: json!({
                            "review_policy": merge_policy_label(project.review_policy),
                            "task_kind": task.kind.as_str(),
                            "decision": decision_verdict.as_str(),
                            "source": "human",
                            "default_branch": project.default_branch.trim(),
                            "autonomy_linked": task.autonomy_session_id.is_some(),
                            "autonomy_session_id": task.autonomy_session_id,
                        }),
                        limits: self.config.feedback_limits,
                        actor,
                        now,
                    },
                ))
                .await?;
                record_human_audit_in_tx(
                    tx,
                    &request.context,
                    request.actor_account_id,
                    task.project_id,
                    "review.human_decision",
                    gate.decision.id,
                    task.id,
                    run.id,
                    json!({
                        "decision_id": gate.decision.id,
                        "run_id": run.id,
                        "task_id": task.id,
                        "verdict": gate.decision.verdict.as_str(),
                        "task_kind": task.kind.as_str(),
                        "task_status": gate.task.status.as_str(),
                        "run_status": gate.run.status.as_str(),
                        "policy_action": gate.resolution.action.as_str(),
                        "policy_reason": gate.resolution.reason.as_str(),
                        "feedback_signature": gate.signature,
                        "next_run_command_id": gate.next_command_id,
                    }),
                )
                .await?;
                let response = ReviewSubmitResponse {
                    decision: review_decision_view(&gate.decision)?,
                    run_status: WireRunStatus::from(gate.run.status),
                    task_status: WireTaskStatus::from(gate.task.status),
                };
                Ok(ReviewWrite::Recorded(
                    Box::new(HumanReviewOutcome {
                        response,
                        decision: gate.decision,
                        run: gate.run,
                        task: gate.task,
                        merge_command_id: None,
                        next_run_command_id: gate.next_command_id,
                    }),
                    evidence.guard(),
                ))
            }
        }
    }
}

/// Convenience wrapper submitting one human review decision with default configuration.
///
/// # Errors
///
/// Same as [`ReviewService::submit_human_review`].
pub async fn submit_human_review(
    pool: &PgPool,
    request: HumanReviewRequest,
) -> Result<HumanReviewOutcome, QueueError> {
    ReviewService::new(pool.clone())
        .submit_human_review(request)
        .await
}

/// Converts a persisted review decision row into the contract view.
///
/// # Errors
///
/// Returns [`QueueError::Internal`] when a persisted timestamp cannot be represented.
pub fn review_decision_view(
    record: &ReviewDecisionRecord,
) -> Result<ReviewDecisionView, QueueError> {
    let findings =
        serde_json::from_value::<Vec<WireFinding>>(record.findings.clone()).unwrap_or_default();
    let policy_snapshot = match &record.policy_snapshot {
        Value::Object(map) => map.clone(),
        _ => Metadata::new(),
    };
    let source = match record.source {
        ReviewDecisionSource::ReviewerAgent => WireReviewDecisionSource::ReviewerAgent,
        ReviewDecisionSource::Human => WireReviewDecisionSource::Human,
        ReviewDecisionSource::System => WireReviewDecisionSource::System,
    };
    let verdict = match record.verdict {
        ReviewDecisionVerdict::Approve => WireReviewDecisionVerdict::Approve,
        ReviewDecisionVerdict::Reject => WireReviewDecisionVerdict::Reject,
        ReviewDecisionVerdict::RequestChanges => WireReviewDecisionVerdict::RequestChanges,
    };
    let millis = i64::try_from(record.created_at.unix_timestamp_nanos() / 1_000_000)
        .map_err(|_| QueueError::Internal("review decision timestamp"))?;
    let created_at = Timestamp::from_unix_millis(millis)
        .map_err(|_| QueueError::Internal("review timestamp"))?;
    Ok(ReviewDecisionView {
        id: ReviewDecisionId::from_uuid(record.id),
        run_id: RunId::from_uuid(record.run_id),
        task_id: TaskId::from_uuid(record.task_id),
        source,
        actor_account_id: record.actor_account_id.map(AccountId::from_uuid),
        verdict,
        feedback: record.feedback.clone(),
        feedback_signature: record.feedback_signature.clone(),
        findings,
        policy_snapshot,
        created_at,
    })
}

#[allow(clippy::too_many_arguments)]
async fn record_human_audit_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    context: &HumanReviewContext,
    actor_account_id: Uuid,
    project_id: Uuid,
    action: &'static str,
    decision_id: Uuid,
    task_id: Uuid,
    run_id: Uuid,
    metadata: Value,
) -> Result<(), QueueError> {
    let mut audit_actor = AuditActor::user(actor_account_id);
    if let Some(token_id) = context.token_id {
        audit_actor = audit_actor.with_token_id(token_id);
    }
    let mut record = AuditRecord::custom(audit_actor, action)
        .with_project_id(project_id)
        .with_target_ref("review_decision", decision_id)
        .with_metadata(json!({
            "task_id": task_id,
            "run_id": run_id,
            "details": metadata,
        }));
    if let Some(request_id) = context.request_id {
        record = record.with_request_id(request_id);
    }
    if let Some(ip_address) = context.ip_address.as_deref() {
        record = record.with_ip_address(ip_address);
    }
    if let Some(user_agent) = context.user_agent.as_deref() {
        record = record.with_user_agent(user_agent);
    }
    AuditRepository::record_in_tx(tx, &record)
        .await
        .map(|_| ())
        .map_err(QueueError::from)
}

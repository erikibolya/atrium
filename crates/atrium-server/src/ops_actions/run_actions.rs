//! Ops stuck-run recover/retry actions (P7-03).
//!
//! - `recover` reconciles a stuck active run through P2-01 lease-expiry rules
//!   (`queue::recover_run_in_tx`): expired leases and orphan active runs fail with the shared
//!   infrastructure classification, refund the claimed agent attempt, spend the infrastructure
//!   budget and requeue through the real queue; valid active leases are refused with `409`.
//! - `retry` requeues a terminal failed run through the real task/queue rules
//!   (`transition_task_in_tx` + `enqueue_run_task_in_tx`); it never resets attempt counters or
//!   fabricates a run/attempt.

use atrium_contracts::domain::{
    FailureReason as WireFailureReason, RunStatus as WireRunStatus, TaskStatus as WireTaskStatus,
};
use atrium_contracts::ids::{CommandId, ProjectId, RunId, TaskId};
use atrium_contracts::ops_actions::{OpsRunActionKind, OpsRunActionRequest, OpsRunActionResponse};
use atrium_core::{FailureReason, RunStatus, TaskStatus};
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use axum::routing::post;
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::MutationCredential;
use crate::api::http::{archived_error, database_error, parse_path_uuid, revision_conflict_error};
use crate::auth::{Principal, RequestContext};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::ops_actions::http::{
    IdempotencyClaim, IdempotencyContext, authorize_ops_or_audit, claim_idempotency,
    complete_idempotency, json_action_response, json_value_replay_response, normalize_note,
    parse_idempotency_key, read_action_body, record_ops_action_in_tx,
};
use crate::queue::service::{RunActionLocks, lock_run_action_in_tx, recover_locked_run_in_tx};
use crate::queue::tx::enqueue_admitted_run_task_in_tx;
use crate::queue::{
    EnqueueRunTaskRequest, QueueActor, QueueError, TaskTransitionInput, load_run_in_tx,
    transition_task_in_tx,
};
use crate::supervisor::WakeReason;

/// Returns the run action routes merged by the Ops actions router.
pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/ops/actions/runs/{run_id}/recover",
            post(recover_run),
        )
        .route("/api/v1/ops/actions/runs/{run_id}/retry", post(retry_run))
}

async fn lock_action(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    run_id: Uuid,
    body: &OpsRunActionRequest,
) -> ApiResult<RunActionLocks> {
    let locks = lock_run_action_in_tx(tx, run_id)
        .await
        .map_err(map_recovery_error)?;
    if body
        .expected_run_revision
        .is_some_and(|expected| expected != locks.run.revision)
    {
        return Err(revision_conflict_error(locks.run.revision));
    }
    if body
        .expected_task_revision
        .is_some_and(|expected| expected != locks.task.revision)
    {
        return Err(revision_conflict_error(locks.task.revision));
    }
    let status: Option<String> = sqlx::query_scalar("SELECT status FROM projects WHERE id = $1")
        .bind(locks.task.project_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let Some(status) = status else {
        return Err(ApiError::not_found());
    };
    if status == "archived" {
        return Err(archived_error());
    }
    Ok(locks)
}

fn map_recovery_error(error: QueueError) -> ApiError {
    match error {
        QueueError::Conflict(message) if message.contains("active lease") => ApiError::new(
            ErrorCode::Conflict,
            "Run has an active lease and cannot be recovered without force.",
        )
        .with_details(json!({ "reason_code": "active_lease" })),
        QueueError::Conflict(message) => {
            ApiError::new(ErrorCode::Conflict, message).with_details(json!({
                "reason_code": "run_not_active"
            }))
        }
        QueueError::NotFound(_) => ApiError::not_found(),
        other => ApiError::from(other),
    }
}

async fn active_run_task_command_id(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    task_id: Uuid,
) -> ApiResult<Option<Uuid>> {
    sqlx::query_scalar(
        "SELECT id FROM worker_commands \
         WHERE task_id = $1 AND kind = 'run_task' \
           AND status IN ('queued', 'claimed', 'running') \
         ORDER BY created_at ASC, id ASC LIMIT 1",
    )
    .bind(task_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))
}

#[allow(clippy::too_many_arguments)]
fn recovery_response(
    run_id: Uuid,
    task_id: Uuid,
    project_id: Uuid,
    action: OpsRunActionKind,
    run_status: RunStatus,
    failure_reason: Option<FailureReason>,
    task_status: TaskStatus,
    attempts_used: u32,
    infra_attempts: u32,
    new_command_id: Option<Uuid>,
    replayed: bool,
) -> OpsRunActionResponse {
    OpsRunActionResponse {
        run_id: RunId::from_uuid(run_id),
        task_id: TaskId::from_uuid(task_id),
        project_id: ProjectId::from_uuid(project_id),
        action,
        run_status: WireRunStatus::from(run_status),
        failure_reason: failure_reason.map(WireFailureReason::from),
        task_status: WireTaskStatus::from(task_status),
        attempts_used,
        infra_attempts,
        new_command_id: new_command_id.map(CommandId::from_uuid),
        replayed,
    }
}

#[allow(clippy::too_many_lines)]
async fn recover_run(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(run_id_raw): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let action_key = "ops.run_recovered";
    let actor = authorize_ops_or_audit(&state, &principal, &context, action_key, true).await?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let run_id = parse_path_uuid(&run_id_raw)?;
    let idem_key = parse_idempotency_key(request.headers())?;
    let route = format!("POST /api/v1/ops/actions/runs/{run_id}/recover");
    let (body, raw_body) = read_action_body::<OpsRunActionRequest>(request).await?;
    let note = normalize_note(body.note.as_deref());
    let idem = IdempotencyContext::from_request(&actor, &route, idem_key, &raw_body);
    let now = state.auth().now();
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    if let Some(idem) = &idem {
        match claim_idempotency(&mut tx, idem, now).await? {
            IdempotencyClaim::Replay(value) => {
                credential.check_global(&state, tx.as_mut()).await?;
                tx.commit().await.map_err(|error| database_error(&error))?;
                return json_value_replay_response(value);
            }
            IdempotencyClaim::Proceed => {}
        }
    }
    let locks = lock_action(&mut tx, run_id, &body).await?;
    let (run, task) = (&locks.run, &locks.task);
    let now = state.auth().now();

    let mut guard = None;
    let (response, wake, resource_revision, extra_metadata) = if matches!(
        run.status,
        RunStatus::Starting | RunStatus::Running
    ) {
        let recovered = recover_locked_run_in_tx(
            &mut tx,
            Some(state.artifact_store()),
            &locks,
            QueueActor::User(actor.account_id),
            now,
        )
        .await
        .map_err(map_recovery_error)?;
        guard = recovered.guard;
        let outcome = recovered.outcome;
        let response = recovery_response(
            outcome.run_id,
            outcome.task_id,
            outcome.project_id,
            OpsRunActionKind::Recover,
            outcome.run_status,
            Some(outcome.failure_reason),
            outcome.task_status,
            outcome.attempts_used,
            outcome.infra_attempts,
            outcome.new_command_id,
            false,
        );
        let wake = outcome.new_command_id.is_some() || outcome.task_status == TaskStatus::Blocked;
        (
            response,
            wake,
            load_run_in_tx(&mut tx, run_id)
                .await
                .map_err(ApiError::from)?
                .map(|row| row.revision),
            json!({
                "operation": "recover",
                "previous_run_status": outcome.previous_run_status.as_str(),
                "run_status": outcome.run_status.as_str(),
                "task_status": outcome.task_status.as_str(),
                "failure_reason": outcome.failure_reason.as_str(),
                "new_command_id": outcome.new_command_id.map(|id| id.to_string()),
                "attempts_used": outcome.attempts_used,
                "infra_attempts": outcome.infra_attempts,
                "lease_was_expired": outcome.lease_was_expired,
                "previous_worker_id": outcome.previous_worker_id.map(|id| id.to_string()),
            }),
        )
    } else if run.status == RunStatus::Failed
        && run
            .failure_reason
            .is_some_and(FailureReason::is_infrastructure)
        && matches!(task.status, TaskStatus::Ready | TaskStatus::Blocked)
    {
        // Semantic idempotent replay: the run was already reconciled as an infrastructure
        // failure and the task is Ready (queued or held for evidence) or Blocked.
        let active_command = if task.status == TaskStatus::Ready {
            active_run_task_command_id(&mut tx, run.task_id).await?
        } else {
            None
        };
        if task.status == TaskStatus::Ready && active_command.is_none()
                && !sqlx::query_scalar::<_,bool>(
                    "SELECT EXISTS(SELECT FROM task_evidence_holds h WHERE h.task_id=$1
                        AND $2=(SELECT id FROM runs WHERE task_id=h.task_id ORDER BY created_at DESC,id DESC LIMIT 1))")
                    .bind(run.task_id).bind(run_id).fetch_one(tx.as_mut()).await
                    .map_err(|error| database_error(&error))?
            {
                return Err(ApiError::new(
                    ErrorCode::Conflict,
                    "Run is not active and has no queued recovery command.",
                )
                .with_details(json!({ "reason_code": "run_not_active" })));
            }
        let response = recovery_response(
            run_id,
            run.task_id,
            task.project_id,
            OpsRunActionKind::Recover,
            run.status,
            run.failure_reason,
            task.status,
            task.attempts_used,
            task.infra_attempts,
            active_command,
            true,
        );
        (
            response,
            false,
            Some(run.revision),
            json!({
                "operation": "recover",
                "run_status": run.status.as_str(),
                "task_status": task.status.as_str(),
                "failure_reason": run.failure_reason.map(FailureReason::as_str),
                "new_command_id": active_command.map(|id| id.to_string()),
                "attempts_used": task.attempts_used,
                "infra_attempts": task.infra_attempts,
            }),
        )
    } else {
        return Err(ApiError::new(ErrorCode::Conflict, "Run is not active.")
            .with_details(json!({ "reason_code": "run_not_active" })));
    };

    record_ops_action_in_tx(
        &mut tx,
        &actor,
        &context,
        action_key,
        "run",
        run_id,
        Some(task.project_id),
        body.reason_code,
        note.as_deref(),
        response.replayed,
        extra_metadata,
        resource_revision,
        now,
    )
    .await?;
    if let Some(idem) = &idem {
        let value = serde_json::to_value(&response).map_err(|_| ApiError::internal_error())?;
        complete_idempotency(&mut tx, idem, &value).await?;
    }
    // Missing evidence is a valid reason to refund an expired run without
    // requeueing. A newly funded command must still have its inputs after
    // the Ops audit and idempotency writes.
    let guard = guard.unwrap_or_default();
    guard.verify_files().await?;
    guard.ensure_current(credential.check_global(&state, tx.as_mut()).await?)?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    if wake {
        crate::supervisor::wake(WakeReason::TaskReady);
    }
    json_action_response(&response)
}

#[allow(clippy::too_many_lines)]
async fn retry_run(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(run_id_raw): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let action_key = "ops.run_retried";
    let actor = authorize_ops_or_audit(&state, &principal, &context, action_key, true).await?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let run_id = parse_path_uuid(&run_id_raw)?;
    let idem_key = parse_idempotency_key(request.headers())?;
    let route = format!("POST /api/v1/ops/actions/runs/{run_id}/retry");
    let (body, raw_body) = read_action_body::<OpsRunActionRequest>(request).await?;
    let note = normalize_note(body.note.as_deref());
    let idem = IdempotencyContext::from_request(&actor, &route, idem_key, &raw_body);
    let now = state.auth().now();
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    if let Some(idem) = &idem {
        match claim_idempotency(&mut tx, idem, now).await? {
            IdempotencyClaim::Replay(value) => {
                credential.check_global(&state, tx.as_mut()).await?;
                tx.commit().await.map_err(|error| database_error(&error))?;
                return json_value_replay_response(value);
            }
            IdempotencyClaim::Proceed => {}
        }
    }
    let locks = lock_action(&mut tx, run_id, &body).await?;
    let (run, task) = (&locks.run, &locks.task);
    let now = state.auth().now();
    match run.status {
        RunStatus::Failed => {}
        RunStatus::Starting | RunStatus::Running => {
            return Err(ApiError::new(
                ErrorCode::Conflict,
                "Run is still active; recover it instead of retrying.",
            )
            .with_details(json!({ "reason_code": "run_active" })));
        }
        _ => {
            return Err(
                ApiError::new(ErrorCode::Conflict, "Only failed runs can be retried.")
                    .with_details(json!({ "reason_code": "run_not_failed" })),
            );
        }
    }
    // Roll back the idempotency claim so the same retry can succeed after repair.
    let guard = crate::queue::evidence::require(&mut tx, state.artifact_store(), task, now).await?;
    let actor_queue = QueueActor::User(actor.account_id);
    let (task_status, attempts_used, infra_attempts, new_command_id, replayed) = match task.status {
        TaskStatus::Backlog | TaskStatus::Blocked => {
            let transition = TaskTransitionInput {
                task_id: task.id,
                expected_status: Some(task.status),
                expected_revision: Some(task.revision),
                to: TaskStatus::Ready,
                reason: Some("ops_retry".to_owned()),
                attempt_budget: None,
                actor: actor_queue,
                now,
            };
            let updated = transition_task_in_tx(&mut tx, &transition)
                .await
                .map_err(ApiError::from)?;
            let enqueue = EnqueueRunTaskRequest {
                task_id: updated.id,
                idempotency_key: None,
                payload: json!({}),
                priority: Some(task.priority),
                actor: actor_queue,
                now,
            };
            let outcome = enqueue_admitted_run_task_in_tx(&mut tx, &enqueue)
                .await
                .map_err(ApiError::from)?;
            (
                updated.status,
                updated.attempts_used,
                updated.infra_attempts,
                Some(outcome.command.id),
                false,
            )
        }
        TaskStatus::Ready => {
            let enqueue = EnqueueRunTaskRequest {
                task_id: task.id,
                idempotency_key: None,
                payload: json!({}),
                priority: Some(task.priority),
                actor: actor_queue,
                now,
            };
            let outcome = enqueue_admitted_run_task_in_tx(&mut tx, &enqueue)
                .await
                .map_err(ApiError::from)?;
            (
                task.status,
                task.attempts_used,
                task.infra_attempts,
                Some(outcome.command.id),
                outcome.replayed,
            )
        }
        _ => {
            return Err(ApiError::new(
                ErrorCode::Conflict,
                "Task cannot be retried from its current status.",
            )
            .with_details(json!({ "reason_code": "task_status_conflict" })));
        }
    };
    let updated_run = load_run_in_tx(&mut tx, run_id)
        .await
        .map_err(ApiError::from)?
        .ok_or_else(ApiError::internal_error)?;
    let response = recovery_response(
        run_id,
        run.task_id,
        task.project_id,
        OpsRunActionKind::Retry,
        updated_run.status,
        updated_run.failure_reason.or(run.failure_reason),
        task_status,
        attempts_used,
        infra_attempts,
        new_command_id,
        replayed,
    );
    record_ops_action_in_tx(
        &mut tx,
        &actor,
        &context,
        action_key,
        "run",
        run_id,
        Some(task.project_id),
        body.reason_code,
        note.as_deref(),
        replayed,
        json!({
            "operation": "retry",
            "run_status": updated_run.status.as_str(),
            "failure_reason": response.failure_reason.map(WireFailureReason::as_str),
            "task_status": task_status.as_str(),
            "new_command_id": new_command_id.map(|id| id.to_string()),
            "attempts_used": attempts_used,
            "infra_attempts": infra_attempts,
        }),
        Some(updated_run.revision),
        now,
    )
    .await?;
    if let Some(idem) = &idem {
        let value = serde_json::to_value(&response).map_err(|_| ApiError::internal_error())?;
        complete_idempotency(&mut tx, idem, &value).await?;
    }
    guard.verify_files().await?;
    guard.ensure_current(credential.check_global(&state, tx.as_mut()).await?)?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    if !replayed {
        crate::supervisor::wake(WakeReason::TaskReady);
        crate::supervisor::wake(WakeReason::CommandCompleted);
    }
    json_action_response(&response)
}

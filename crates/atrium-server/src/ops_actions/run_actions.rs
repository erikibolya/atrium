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
use sqlx::Row;
use uuid::Uuid;

use crate::AppState;
use crate::api::http::{archived_error, database_error, parse_path_uuid, revision_conflict_error};
use crate::auth::{Principal, RequestContext};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::ops_actions::http::{
    IdempotencyClaim, IdempotencyContext, authorize_ops_or_audit, claim_idempotency,
    complete_idempotency, json_action_response, json_value_replay_response, normalize_note,
    parse_idempotency_key, read_action_body, record_ops_action_in_tx,
};
use crate::queue::tx::enqueue_run_task_in_tx;
use crate::queue::{
    EnqueueRunTaskRequest, QueueActor, QueueError, RunRecoveryOutcome, TaskTransitionInput,
    load_run_in_tx, load_task_in_tx, lock_task_in_tx, parse_failure_reason, parse_run_status,
    recover_run_in_tx, transition_task_in_tx,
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

struct RunRow {
    task_id: Uuid,
    status: RunStatus,
    failure_reason: Option<FailureReason>,
    revision: u64,
}

async fn load_run_row(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    run_id: Uuid,
) -> ApiResult<RunRow> {
    let row =
        sqlx::query("SELECT task_id, status, failure_reason, revision FROM runs WHERE id = $1")
            .bind(run_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?
            .ok_or_else(ApiError::not_found)?;
    let task_id: Uuid = row
        .try_get("task_id")
        .map_err(|_| ApiError::internal_error())?;
    let status_raw: String = row
        .try_get("status")
        .map_err(|_| ApiError::internal_error())?;
    let status = parse_run_status(&status_raw).ok_or_else(ApiError::internal_error)?;
    let failure_reason_raw: Option<String> = row
        .try_get("failure_reason")
        .map_err(|_| ApiError::internal_error())?;
    let failure_reason = failure_reason_raw
        .as_deref()
        .map(|raw| parse_failure_reason(raw).ok_or_else(ApiError::internal_error))
        .transpose()?;
    let revision_i64: i64 = row
        .try_get("revision")
        .map_err(|_| ApiError::internal_error())?;
    Ok(RunRow {
        task_id,
        status,
        failure_reason,
        revision: u64::try_from(revision_i64).unwrap_or(0),
    })
}

struct TaskRow {
    project_id: Uuid,
    status: TaskStatus,
    revision: u64,
    attempts_used: u32,
    infra_attempts: u32,
}

async fn load_task_row(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    task_id: Uuid,
    lock: bool,
) -> ApiResult<TaskRow> {
    let task = if lock {
        lock_task_in_tx(tx, task_id).await.map_err(ApiError::from)?
    } else {
        load_task_in_tx(tx, task_id).await.map_err(ApiError::from)?
    };
    let task = task.ok_or_else(ApiError::not_found)?;
    Ok(TaskRow {
        project_id: task.project_id,
        status: task.status,
        revision: task.revision,
        attempts_used: task.attempts_used,
        infra_attempts: task.infra_attempts,
    })
}

async fn ensure_project_active(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    project_id: Uuid,
) -> ApiResult<()> {
    let status: Option<String> = sqlx::query_scalar("SELECT status FROM projects WHERE id = $1")
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let Some(status) = status else {
        return Err(ApiError::not_found());
    };
    if status == "archived" {
        return Err(archived_error());
    }
    Ok(())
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
                tx.commit().await.map_err(|error| database_error(&error))?;
                return json_value_replay_response(value);
            }
            IdempotencyClaim::Proceed => {}
        }
    }
    let run = load_run_row(&mut tx, run_id).await?;
    if let Some(expected) = body.expected_run_revision
        && expected != run.revision
    {
        return Err(revision_conflict_error(run.revision));
    }
    let task = load_task_row(&mut tx, run.task_id, false).await?;
    if let Some(expected) = body.expected_task_revision
        && expected != task.revision
    {
        return Err(revision_conflict_error(task.revision));
    }
    ensure_project_active(&mut tx, task.project_id).await?;

    let (response, wake, resource_revision, extra_metadata) =
        if matches!(run.status, RunStatus::Starting | RunStatus::Running) {
            let outcome: RunRecoveryOutcome =
                recover_run_in_tx(&mut tx, run_id, QueueActor::User(actor.account_id), now)
                    .await
                    .map_err(map_recovery_error)?;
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
            let wake =
                outcome.new_command_id.is_some() || outcome.task_status == TaskStatus::Blocked;
            (
                response,
                wake,
                load_run_row(&mut tx, run_id)
                    .await
                    .ok()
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
            // failure and the task is Ready (with an active queued command) or Blocked.
            let active_command = if task.status == TaskStatus::Ready {
                active_run_task_command_id(&mut tx, run.task_id).await?
            } else {
                None
            };
            if task.status == TaskStatus::Ready && active_command.is_none() {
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
                tx.commit().await.map_err(|error| database_error(&error))?;
                return json_value_replay_response(value);
            }
            IdempotencyClaim::Proceed => {}
        }
    }
    let run = load_run_row(&mut tx, run_id).await?;
    if let Some(expected) = body.expected_run_revision
        && expected != run.revision
    {
        return Err(revision_conflict_error(run.revision));
    }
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
    let task_row = load_task_row(&mut tx, run.task_id, true).await?;
    if let Some(expected) = body.expected_task_revision
        && expected != task_row.revision
    {
        return Err(revision_conflict_error(task_row.revision));
    }
    ensure_project_active(&mut tx, task_row.project_id).await?;
    let task = lock_task_in_tx(&mut tx, run.task_id)
        .await
        .map_err(ApiError::from)?
        .ok_or_else(ApiError::not_found)?;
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
            let outcome = enqueue_run_task_in_tx(&mut tx, &enqueue)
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
            let outcome = enqueue_run_task_in_tx(&mut tx, &enqueue)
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
        task_row.project_id,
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
        Some(task_row.project_id),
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
    tx.commit().await.map_err(|error| database_error(&error))?;
    if !replayed {
        crate::supervisor::wake(WakeReason::TaskReady);
        crate::supervisor::wake(WakeReason::CommandCompleted);
    }
    json_action_response(&response)
}

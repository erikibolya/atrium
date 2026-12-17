//! Dynamic worker capacity override action (P9-05b).
//!
//! `POST /api/v1/ops/actions/workers/{worker_id}/capacity` persists the desired per-worker
//! `capacity_override` and `build_capacity_override`. Overrides are carried to the worker in the
//! next heartbeat/registration response and applied without a restart; the worker reports the
//! resulting effective capacity in its next heartbeat, which claims enforce. The action follows
//! the shared Ops action contract: owner/admin session+CSRF or owner/admin PAT with
//! `ops:action`/`ops:admin`, required typed reason code, optional bounded note, idempotency-key
//! replay, audit row and `ops.action_performed` event in one transaction.

use atrium_contracts::ids::WorkerId;
use atrium_contracts::ops_actions::{OpsWorkerCapacityRequest, OpsWorkerCapacityResponse};
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use axum::routing::post;
use serde_json::json;
use sqlx::Row;

use crate::AppState;
use crate::api::http::{database_error, parse_path_uuid, timestamp_from_datetime};
use crate::auth::{Principal, RequestContext};
use crate::error::{ApiError, ApiResult};
use crate::ops_actions::http::{
    IdempotencyClaim, IdempotencyContext, authorize_ops_or_audit, claim_idempotency,
    complete_idempotency, json_action_response, json_value_replay_response, normalize_note,
    parse_idempotency_key, read_action_body, record_ops_action_in_tx,
};
use crate::supervisor::WakeReason;

/// Returns the worker capacity routes merged by the Ops actions router.
pub(crate) fn router() -> Router<AppState> {
    Router::new().route(
        "/api/v1/ops/actions/workers/{worker_id}/capacity",
        post(update_worker_capacity),
    )
}

#[allow(clippy::option_option)]
fn resolve_override(
    requested: Option<Option<u32>>,
    current: Option<i32>,
) -> ApiResult<Option<i32>> {
    match requested {
        None => Ok(current),
        Some(None) => Ok(None),
        Some(Some(value)) => i32::try_from(value)
            .map(Some)
            .map_err(|_| ApiError::internal_error()),
    }
}

#[allow(clippy::too_many_lines)]
async fn update_worker_capacity(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(worker_id_raw): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let action_key = "ops.worker_capacity_updated";
    let actor = authorize_ops_or_audit(&state, &principal, &context, action_key, true).await?;
    let worker_id = parse_path_uuid(&worker_id_raw)?;
    let idem_key = parse_idempotency_key(request.headers())?;
    let route = format!("POST /api/v1/ops/actions/workers/{worker_id}/capacity");
    let (body, raw_body) = read_action_body::<OpsWorkerCapacityRequest>(request).await?;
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
    let row = sqlx::query(
        "SELECT capacity_slots, capacity_override, build_capacity_slots, build_capacity_override, \
                recommended_capacity_slots \
         FROM workers WHERE id = $1 FOR UPDATE",
    )
    .bind(worker_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?
    .ok_or_else(ApiError::not_found)?;
    let current_capacity_override: Option<i32> = row
        .try_get("capacity_override")
        .map_err(|_| ApiError::internal_error())?;
    let current_build_override: Option<i32> = row
        .try_get("build_capacity_override")
        .map_err(|_| ApiError::internal_error())?;
    let next_capacity_override =
        resolve_override(body.capacity_override, current_capacity_override)?;
    let next_build_override =
        resolve_override(body.build_capacity_override, current_build_override)?;
    let changed = next_capacity_override != current_capacity_override
        || next_build_override != current_build_override;
    let updated = sqlx::query(
        "UPDATE workers SET capacity_override = $2, build_capacity_override = $3, updated_at = $4 \
         WHERE id = $1 \
         RETURNING capacity_slots, capacity_override, build_capacity_slots, build_capacity_override, \
                   recommended_capacity_slots, updated_at",
    )
    .bind(worker_id)
    .bind(next_capacity_override)
    .bind(next_build_override)
    .bind(now)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let capacity_slots_raw: i32 = updated
        .try_get("capacity_slots")
        .map_err(|_| ApiError::internal_error())?;
    let capacity_slots = u32::try_from(capacity_slots_raw).unwrap_or(0);
    let recommended_raw: Option<i32> = updated
        .try_get("recommended_capacity_slots")
        .map_err(|_| ApiError::internal_error())?;
    let recommended_capacity_slots = recommended_raw
        .and_then(|value| u32::try_from(value).ok())
        .unwrap_or(capacity_slots);
    let build_capacity_slots_raw: i32 = updated
        .try_get("build_capacity_slots")
        .map_err(|_| ApiError::internal_error())?;
    let build_capacity_slots = u32::try_from(build_capacity_slots_raw).unwrap_or(0);
    let capacity_override = updated
        .try_get::<Option<i32>, _>("capacity_override")
        .map_err(|_| ApiError::internal_error())?
        .and_then(|value| u32::try_from(value).ok());
    let build_capacity_override = updated
        .try_get::<Option<i32>, _>("build_capacity_override")
        .map_err(|_| ApiError::internal_error())?
        .and_then(|value| u32::try_from(value).ok());
    let updated_at: time::OffsetDateTime = updated
        .try_get("updated_at")
        .map_err(|_| ApiError::internal_error())?;
    let replayed = false;
    let response = OpsWorkerCapacityResponse {
        worker_id: WorkerId::from_uuid(worker_id),
        capacity_slots,
        recommended_capacity_slots,
        build_capacity_slots,
        capacity_override,
        build_capacity_override,
        changed,
        updated_at: timestamp_from_datetime(updated_at)?,
        replayed,
    };
    record_ops_action_in_tx(
        &mut tx,
        &actor,
        &context,
        action_key,
        "worker",
        worker_id,
        None,
        body.reason_code,
        note.as_deref(),
        replayed,
        json!({
            "operation": "worker_capacity_update",
            "changed": changed,
            "previous_capacity_override": current_capacity_override,
            "capacity_override": next_capacity_override,
            "previous_build_capacity_override": current_build_override,
            "build_capacity_override": next_build_override,
            "capacity_slots": capacity_slots,
            "recommended_capacity_slots": recommended_capacity_slots,
            "build_capacity_slots": build_capacity_slots,
        }),
        None,
        now,
    )
    .await?;
    if let Some(idem) = &idem {
        let value = serde_json::to_value(&response).map_err(|_| ApiError::internal_error())?;
        complete_idempotency(&mut tx, idem, &value).await?;
    }
    tx.commit().await.map_err(|error| database_error(&error))?;
    if changed {
        crate::supervisor::wake(WakeReason::WorkerCapacity);
    }
    json_action_response(&response)
}

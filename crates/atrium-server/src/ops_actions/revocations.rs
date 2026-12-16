//! Ops worker/token/session revocation actions (P7-03).
//!
//! All revocations run inside one transaction with the Ops audit row, realtime event and
//! idempotency cache entry, and take effect immediately on the next request because auth and
//! worker routes check the persisted revocation state per request. Responses and audit metadata
//! contain ids/counts only, never token hashes or session secrets.

#![allow(clippy::single_match_else)]

use atrium_contracts::ids::{AccountId, AgentTokenId, PatId, SessionId, WorkerId};
use atrium_contracts::ops_actions::{
    OpsAccountSessionsRevokeResponse, OpsAgentTokenRevokeResponse, OpsPatRevokeResponse,
    OpsReasonedActionRequest, OpsSessionRevokeResponse, OpsWorkerRevokeResponse,
};
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use axum::routing::post;
use serde_json::json;
use sqlx::Row;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::api::http::{database_error, parse_path_uuid, timestamp_from_datetime};
use crate::auth::{Principal, RequestContext, SessionRepository};
use crate::error::{ApiError, ApiResult};
use crate::ops_actions::http::{
    IdempotencyClaim, IdempotencyContext, authorize_ops_or_audit, claim_idempotency,
    complete_idempotency, json_action_response, json_value_replay_response, map_session_repo_error,
    map_token_store_error, normalize_note, parse_idempotency_key, read_action_body,
    record_ops_action_in_tx,
};
use crate::queue::{QueueError, revoke_worker_in_tx};
use crate::supervisor::WakeReason;
use crate::tokens::TokenRepository;

/// Returns the revocation routes merged by the Ops actions router.
pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/ops/actions/workers/{worker_id}/revoke",
            post(revoke_worker),
        )
        .route(
            "/api/v1/ops/actions/pat-tokens/{token_id}/revoke",
            post(revoke_pat),
        )
        .route(
            "/api/v1/ops/actions/agent-tokens/{token_id}/revoke",
            post(revoke_agent_token),
        )
        .route(
            "/api/v1/ops/actions/sessions/{session_id}/revoke",
            post(revoke_session),
        )
        .route(
            "/api/v1/ops/actions/accounts/{account_id}/sessions/revoke",
            post(revoke_account_sessions),
        )
}

async fn revoke_worker(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(worker_id_raw): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let action_key = "ops.worker_revoked";
    let actor = authorize_ops_or_audit(&state, &principal, &context, action_key, true).await?;
    let worker_id = parse_path_uuid(&worker_id_raw)?;
    let idem_key = parse_idempotency_key(request.headers())?;
    let route = format!("POST /api/v1/ops/actions/workers/{worker_id}/revoke");
    let (body, raw_body) = read_action_body::<OpsReasonedActionRequest>(request).await?;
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
    let outcome =
        revoke_worker_in_tx(&mut tx, worker_id, now)
            .await
            .map_err(|error| match error {
                QueueError::NotFound(_) => ApiError::not_found(),
                other => ApiError::from(other),
            })?;
    let status: String = sqlx::query_scalar("SELECT status FROM workers WHERE id = $1")
        .bind(worker_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
        .ok_or_else(ApiError::internal_error)?;
    let replayed = outcome.previously_revoked && outcome.revoked_agent_token_ids.is_empty();
    let response = OpsWorkerRevokeResponse {
        worker_id: WorkerId::from_uuid(worker_id),
        revoked_at: timestamp_from_datetime(outcome.revoked_at)?,
        status: status.clone(),
        revoked_agent_tokens: u64::try_from(outcome.revoked_agent_token_ids.len()).unwrap_or(0),
        active_leases: outcome.active_leases,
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
            "operation": "worker_revoke",
            "status": status,
            "revoked_agent_tokens": response.revoked_agent_tokens,
            "active_leases": outcome.active_leases,
            "previously_revoked": outcome.previously_revoked,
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
    if !replayed {
        crate::supervisor::wake(WakeReason::WorkerCapacity);
    }
    json_action_response(&response)
}

async fn revoke_pat(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(token_id_raw): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let action_key = "ops.pat_revoked";
    let actor = authorize_ops_or_audit(&state, &principal, &context, action_key, true).await?;
    let token_id = parse_path_uuid(&token_id_raw)?;
    let idem_key = parse_idempotency_key(request.headers())?;
    let route = format!("POST /api/v1/ops/actions/pat-tokens/{token_id}/revoke");
    let (body, raw_body) = read_action_body::<OpsReasonedActionRequest>(request).await?;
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
    let owner_row = sqlx::query(
        "SELECT account_id, revoked_at FROM personal_access_tokens WHERE id = $1 FOR UPDATE",
    )
    .bind(token_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let Some(owner_row) = owner_row else {
        return Err(ApiError::not_found());
    };
    let account_id: Uuid = owner_row
        .try_get("account_id")
        .map_err(|_| ApiError::internal_error())?;
    let existing_revoked_at: Option<OffsetDateTime> = owner_row
        .try_get("revoked_at")
        .map_err(|_| ApiError::internal_error())?;
    let (revoked_at, replayed) = match existing_revoked_at {
        Some(revoked_at) => (revoked_at, true),
        None => {
            let revoked = TokenRepository::revoke_pat_in_tx(&mut tx, token_id, now)
                .await
                .map_err(|error| map_token_store_error(&error))?;
            (revoked.revoked_at.unwrap_or(now), false)
        }
    };
    let response = OpsPatRevokeResponse {
        token_id: PatId::from_uuid(token_id),
        account_id: AccountId::from_uuid(account_id),
        revoked_at: timestamp_from_datetime(revoked_at)?,
        replayed,
    };
    record_ops_action_in_tx(
        &mut tx,
        &actor,
        &context,
        action_key,
        "pat",
        token_id,
        None,
        body.reason_code,
        note.as_deref(),
        replayed,
        json!({
            "operation": "pat_revoke",
            "token_kind": "pat",
            "token_id": token_id.to_string(),
            "owner_account_id": account_id.to_string(),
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
    json_action_response(&response)
}

async fn revoke_agent_token(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(token_id_raw): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let action_key = "ops.agent_token_revoked";
    let actor = authorize_ops_or_audit(&state, &principal, &context, action_key, true).await?;
    let token_id = parse_path_uuid(&token_id_raw)?;
    let idem_key = parse_idempotency_key(request.headers())?;
    let route = format!("POST /api/v1/ops/actions/agent-tokens/{token_id}/revoke");
    let (body, raw_body) = read_action_body::<OpsReasonedActionRequest>(request).await?;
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
    let token_row =
        sqlx::query("SELECT worker_id, revoked_at FROM agent_tokens WHERE id = $1 FOR UPDATE")
            .bind(token_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
    let Some(token_row) = token_row else {
        return Err(ApiError::not_found());
    };
    let worker_id: Option<Uuid> = token_row
        .try_get("worker_id")
        .map_err(|_| ApiError::internal_error())?;
    let existing_revoked_at: Option<OffsetDateTime> = token_row
        .try_get("revoked_at")
        .map_err(|_| ApiError::internal_error())?;
    let (revoked_at, replayed) = match existing_revoked_at {
        Some(revoked_at) => (revoked_at, true),
        None => {
            let revoked = TokenRepository::revoke_agent_token_in_tx(&mut tx, token_id, now)
                .await
                .map_err(|error| map_token_store_error(&error))?;
            (revoked.revoked_at.unwrap_or(now), false)
        }
    };
    let response = OpsAgentTokenRevokeResponse {
        token_id: AgentTokenId::from_uuid(token_id),
        worker_id: worker_id.map(WorkerId::from_uuid),
        revoked_at: timestamp_from_datetime(revoked_at)?,
        replayed,
    };
    record_ops_action_in_tx(
        &mut tx,
        &actor,
        &context,
        action_key,
        "agent_token",
        token_id,
        None,
        body.reason_code,
        note.as_deref(),
        replayed,
        json!({
            "operation": "agent_token_revoke",
            "token_kind": "agent_token",
            "token_id": token_id.to_string(),
            "worker_id": worker_id.map(|id| id.to_string()),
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
    json_action_response(&response)
}

async fn revoke_session(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(session_id_raw): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let action_key = "ops.session_revoked";
    let actor = authorize_ops_or_audit(&state, &principal, &context, action_key, true).await?;
    let session_id = parse_path_uuid(&session_id_raw)?;
    let idem_key = parse_idempotency_key(request.headers())?;
    let route = format!("POST /api/v1/ops/actions/sessions/{session_id}/revoke");
    let (body, raw_body) = read_action_body::<OpsReasonedActionRequest>(request).await?;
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
    let session_row =
        sqlx::query("SELECT account_id, revoked_at FROM sessions WHERE id = $1 FOR UPDATE")
            .bind(session_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
    let Some(session_row) = session_row else {
        return Err(ApiError::not_found());
    };
    let account_id: Uuid = session_row
        .try_get("account_id")
        .map_err(|_| ApiError::internal_error())?;
    let existing_revoked_at: Option<OffsetDateTime> = session_row
        .try_get("revoked_at")
        .map_err(|_| ApiError::internal_error())?;
    let (revoked_at, replayed) = match existing_revoked_at {
        Some(revoked_at) => (revoked_at, true),
        None => {
            let changed = SessionRepository::revoke_in_tx(&mut tx, session_id, now)
                .await
                .map_err(|error| map_session_repo_error(&error))?;
            if changed {
                (now, false)
            } else {
                let current: Option<Option<OffsetDateTime>> =
                    sqlx::query_scalar("SELECT revoked_at FROM sessions WHERE id = $1")
                        .bind(session_id)
                        .fetch_optional(tx.as_mut())
                        .await
                        .map_err(|error| database_error(&error))?;
                match current.flatten() {
                    Some(revoked_at) => (revoked_at, true),
                    None => return Err(ApiError::not_found()),
                }
            }
        }
    };
    let revoked_current_session = actor.principal.session_id() == Some(session_id);
    let response = OpsSessionRevokeResponse {
        session_id: SessionId::from_uuid(session_id),
        account_id: AccountId::from_uuid(account_id),
        revoked_at: timestamp_from_datetime(revoked_at)?,
        revoked_current_session,
        replayed,
    };
    record_ops_action_in_tx(
        &mut tx,
        &actor,
        &context,
        action_key,
        "session",
        session_id,
        None,
        body.reason_code,
        note.as_deref(),
        replayed,
        json!({
            "operation": "session_revoke",
            "session_id": session_id.to_string(),
            "target_account_id": account_id.to_string(),
            "self_session_revoked": revoked_current_session,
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
    json_action_response(&response)
}

async fn revoke_account_sessions(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(account_id_raw): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let action_key = "ops.account_sessions_revoked";
    let actor = authorize_ops_or_audit(&state, &principal, &context, action_key, true).await?;
    let account_id = parse_path_uuid(&account_id_raw)?;
    let idem_key = parse_idempotency_key(request.headers())?;
    let route = format!("POST /api/v1/ops/actions/accounts/{account_id}/sessions/revoke");
    let (body, raw_body) = read_action_body::<OpsReasonedActionRequest>(request).await?;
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
    let exists: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM accounts WHERE id = $1 FOR UPDATE")
            .bind(account_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
    if exists.is_none() {
        return Err(ApiError::not_found());
    }
    let revoked_count = SessionRepository::revoke_all_for_account_in_tx(&mut tx, account_id, now)
        .await
        .map_err(|error| map_session_repo_error(&error))?;
    let replayed = revoked_count == 0;
    let includes_current_session =
        actor.principal.session_id().is_some() && actor.principal.account_id() == Some(account_id);
    let response = OpsAccountSessionsRevokeResponse {
        account_id: AccountId::from_uuid(account_id),
        revoked_count,
        includes_current_session,
        replayed,
    };
    record_ops_action_in_tx(
        &mut tx,
        &actor,
        &context,
        action_key,
        "account",
        account_id,
        None,
        body.reason_code,
        note.as_deref(),
        replayed,
        json!({
            "operation": "account_sessions_revoke",
            "target_account_id": account_id.to_string(),
            "revoked_count": revoked_count,
            "self_sessions_included": includes_current_session,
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
    json_action_response(&response)
}

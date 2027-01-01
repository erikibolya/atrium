//! Narrow Ops action that extends one existing worker's project allowlist without token rotation.
//!
//! `POST /api/v1/ops/actions/workers/{worker_id}/project-allowlist` adds exactly one
//! `agent_token_projects` row for a worker's single valid bound agent token. Only an interactive
//! global owner/admin cookie session (with CSRF enforced by the principal extractor) may call it;
//! PATs, agent tokens and ordinary accounts are denied. The worker, bound token, target project
//! and loop row are locked in one transaction. The target project must be active and its loop
//! paused or stopped; the worker's token must be unrevoked, unexpired, have no team restriction
//! and carry the `worker:claim` scope. The action never changes the token secret, scopes, expiry,
//! team grants, worker registration or target loop state, and never wakes the supervisor.

use atrium_contracts::Scope;
use atrium_contracts::ops_actions::{OpsWorkerProjectAllowRequest, OpsWorkerProjectAllowResponse};
use atrium_core::redaction::{RedactionConfig, bound_text};
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use axum::routing::post;
use serde_json::json;
use sqlx::Row;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::MutationCredential;
use crate::api::http::{database_error, parse_path_uuid};
use crate::auth::{Principal, RequestContext};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::ops_actions::http::{
    IdempotencyClaim, IdempotencyContext, authorize_ops_interactive_session_or_audit,
    claim_idempotency, complete_idempotency, json_action_response, json_value_replay_response,
    normalize_note, parse_idempotency_key, read_action_body, record_ops_action_in_tx,
};
use crate::tokens::{agent_scope_selection_valid, scopes_satisfy};

/// Stable audit/event action key for worker project allowlist extension.
const ACTION_KEY: &str = "ops.worker_project_allowed";

/// Returns the worker project-allowlist route merged by the Ops actions router.
pub(crate) fn router() -> Router<AppState> {
    Router::new().route(
        "/api/v1/ops/actions/workers/{worker_id}/project-allowlist",
        post(allow_worker_project),
    )
}

fn conflict_with_reason(message: &'static str, reason: &'static str) -> ApiError {
    ApiError::new(ErrorCode::Conflict, message).with_details(json!({ "reason_code": reason }))
}

fn safe_name(value: &str) -> String {
    bound_text(&RedactionConfig::default().redact_text(value), 200)
}

#[allow(clippy::too_many_lines)]
async fn allow_worker_project(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(worker_id_raw): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor =
        authorize_ops_interactive_session_or_audit(&state, &principal, &context, ACTION_KEY)
            .await?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let worker_id = parse_path_uuid(&worker_id_raw)?;
    let idem_key = parse_idempotency_key(request.headers())?;
    let route = format!("POST /api/v1/ops/actions/workers/{worker_id}/project-allowlist");
    let (body, raw_body) = read_action_body::<OpsWorkerProjectAllowRequest>(request).await?;
    let note = normalize_note(body.note.as_deref());
    let idem = IdempotencyContext::from_request(&actor, &route, idem_key, &raw_body);
    let claimed_at = state.auth().now();
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    if let Some(idem) = &idem {
        match claim_idempotency(&mut tx, idem, claimed_at).await? {
            IdempotencyClaim::Replay(value) => {
                credential.check_global(&state, tx.as_mut()).await?;
                tx.commit().await.map_err(|error| database_error(&error))?;
                return json_value_replay_response(value);
            }
            IdempotencyClaim::Proceed => {}
        }
    }

    // Lock the worker first, matching revocation/control lock order (worker -> bound token).
    let worker_row =
        sqlx::query("SELECT id, name, status, revoked_at FROM workers WHERE id = $1 FOR UPDATE")
            .bind(worker_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?
            .ok_or_else(ApiError::not_found)?;
    let worker_name: String = worker_row
        .try_get("name")
        .map_err(|_| ApiError::internal_error())?;
    let worker_status: String = worker_row
        .try_get("status")
        .map_err(|_| ApiError::internal_error())?;
    let worker_revoked_at: Option<time::OffsetDateTime> = worker_row
        .try_get("revoked_at")
        .map_err(|_| ApiError::internal_error())?;
    if worker_revoked_at.is_some() || worker_status == "revoked" {
        return Err(conflict_with_reason("Worker is revoked.", "worker_revoked"));
    }

    // The schema enforces at most one token per worker; still verify the count explicitly so
    // missing or ambiguous bindings are rejected instead of guessing an identity.
    let token_rows = sqlx::query(
        "SELECT id, scopes, expires_at, revoked_at FROM agent_tokens \
         WHERE worker_id = $1 ORDER BY id FOR UPDATE",
    )
    .bind(worker_id)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let token_row = match token_rows.as_slice() {
        [] => {
            return Err(conflict_with_reason(
                "Worker has no bound agent token.",
                "worker_token_binding_missing",
            ));
        }
        [row] => row,
        _ => {
            return Err(conflict_with_reason(
                "Worker has an ambiguous agent token binding.",
                "worker_token_binding_ambiguous",
            ));
        }
    };
    let token_id: Uuid = token_row
        .try_get("id")
        .map_err(|_| ApiError::internal_error())?;
    let scopes_raw: Vec<String> = token_row
        .try_get("scopes")
        .map_err(|_| ApiError::internal_error())?;
    let expires_at: Option<time::OffsetDateTime> = token_row
        .try_get("expires_at")
        .map_err(|_| ApiError::internal_error())?;
    let token_revoked_at: Option<time::OffsetDateTime> = token_row
        .try_get("revoked_at")
        .map_err(|_| ApiError::internal_error())?;
    // Read the clock only after the worker and token row locks are held.
    let now = state.auth().now();
    if token_revoked_at.is_some() {
        return Err(conflict_with_reason(
            "Bound agent token is revoked.",
            "agent_token_revoked",
        ));
    }
    if expires_at.is_some_and(|expiry| expiry <= now) {
        return Err(conflict_with_reason(
            "Bound agent token is expired.",
            "agent_token_expired",
        ));
    }
    let scopes = scopes_raw
        .iter()
        .map(|raw| Scope::parse(raw))
        .collect::<Result<Vec<_>, _>>()
        .ok()
        .filter(|scopes| agent_scope_selection_valid(scopes))
        .ok_or_else(|| {
            conflict_with_reason(
                "Bound agent token scopes are invalid.",
                "agent_token_invalid_scopes",
            )
        })?;
    if !scopes_satisfy(&scopes, "worker:claim") {
        return Err(conflict_with_reason(
            "Bound agent token lacks the worker:claim scope.",
            "agent_token_missing_claim_scope",
        ));
    }
    let team_restricted: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM agent_token_teams WHERE token_id = $1)")
            .bind(token_id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
    if team_restricted {
        return Err(conflict_with_reason(
            "Bound agent token has a team restriction.",
            "agent_token_team_restricted",
        ));
    }

    // Lock the target project and its loop row before checking state and confirmation names.
    let project_row = sqlx::query(
        "SELECT id, name, status FROM projects \
         WHERE id = $1 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(body.project_id.as_uuid())
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?
    .ok_or_else(ApiError::not_found)?;
    let project_id: Uuid = project_row
        .try_get("id")
        .map_err(|_| ApiError::internal_error())?;
    let project_name: String = project_row
        .try_get("name")
        .map_err(|_| ApiError::internal_error())?;
    let project_status: String = project_row
        .try_get("status")
        .map_err(|_| ApiError::internal_error())?;
    if project_status != "active" {
        return Err(conflict_with_reason(
            "Target project is not active.",
            "project_not_active",
        ));
    }
    let loop_row = sqlx::query("SELECT state FROM project_loops WHERE project_id = $1 FOR UPDATE")
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let loop_state = match loop_row {
        Some(row) => row
            .try_get::<String, _>("state")
            .map_err(|_| ApiError::internal_error())?,
        None => "active".to_owned(),
    };
    if !matches!(loop_state.as_str(), "paused" | "stopped") {
        return Err(conflict_with_reason(
            "Target project loop must be paused or stopped.",
            "loop_not_paused",
        ));
    }
    if body.confirm_project_name.trim() != project_name {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Project name confirmation does not match.",
        )
        .with_details(json!({
            "reason_code": "confirmation_mismatch",
            "target": "project",
        })));
    }
    if body.confirm_worker_name.trim() != worker_name {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Worker name confirmation does not match.",
        )
        .with_details(json!({
            "reason_code": "confirmation_mismatch",
            "target": "worker",
        })));
    }

    // Only one binding row may be added; existing rows and every other token/worker field stay
    // untouched. Locking the token row above serializes concurrent allow actions for this worker.
    let inserted: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO agent_token_projects (token_id, project_id, created_at) \
         VALUES ($1, $2, $3) \
         ON CONFLICT (token_id, project_id) DO NOTHING \
         RETURNING project_id",
    )
    .bind(token_id)
    .bind(project_id)
    .bind(now)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let added = inserted.is_some();
    let replayed = !added;
    let allowlist_count_raw: i64 =
        sqlx::query_scalar("SELECT count(*) FROM agent_token_projects WHERE token_id = $1")
            .bind(token_id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
    let allowlist_count = u64::try_from(allowlist_count_raw).unwrap_or(0);
    let safe_project_name = safe_name(&project_name);
    let response = OpsWorkerProjectAllowResponse {
        worker_id: atrium_contracts::ids::WorkerId::from_uuid(worker_id),
        project_id: atrium_contracts::ids::ProjectId::from_uuid(project_id),
        project_name: safe_project_name.clone(),
        added,
        allowlist_count,
        replayed,
    };
    record_ops_action_in_tx(
        &mut tx,
        &actor,
        &context,
        ACTION_KEY,
        "worker",
        worker_id,
        Some(project_id),
        body.reason_code,
        note.as_deref(),
        replayed,
        json!({
            "operation": "worker_project_allow",
            "project_id": project_id.to_string(),
            "project_name": safe_project_name,
            "added": added,
            "allowlist_count": allowlist_count,
            "loop_state": loop_state,
        }),
        None,
        now,
    )
    .await?;
    if let Some(idem) = &idem {
        let value = serde_json::to_value(&response).map_err(|_| ApiError::internal_error())?;
        complete_idempotency(&mut tx, idem, &value).await?;
    }
    // Re-check the authorizing session/account and the bound token expiry against the clock
    // after the final write so a credential that expired while waiting on locks rolls back.
    let checked_at = credential.check_global(&state, tx.as_mut()).await?;
    if expires_at.is_some_and(|expiry| expiry <= checked_at) {
        return Err(conflict_with_reason(
            "Bound agent token is expired.",
            "agent_token_expired",
        ));
    }
    tx.commit().await.map_err(|error| database_error(&error))?;
    json_action_response(&response)
}

//! Ops project loop list and pause/resume/drain actions (P7-03).
//!
//! Mutations reuse the P2-07/P3-01 persisted loop state machine
//! (`supervisor::set_project_loop_state_in_tx`) inside the same transaction as the Ops audit row,
//! realtime event and idempotency cache entry, then wake the supervisor after commit. Archived
//! projects are refused with `409 conflict`; setting the state a loop already has is an
//! idempotent no-op (`replayed: true`).

use atrium_contracts::ids::{AccountId, ProjectId};
use atrium_contracts::ops::{LoopCounts, ProjectLoopState as WireProjectLoopState};
use atrium_contracts::ops_actions::{
    OPS_LOOP_LIST_DEFAULT_LIMIT, OpsLoopActionKind, OpsLoopActionRequest, OpsLoopActionResponse,
    OpsLoopItemView, OpsLoopListView,
};
use atrium_core::redaction::{RedactionConfig, bound_text};
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use axum::routing::{get, post};
use serde_json::json;
use sqlx::{PgConnection, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::api::http::{
    CursorPosition, archived_error, database_error, decode_cursor, encode_cursor, parse_path_uuid,
    revision_conflict_error, timestamp_from_datetime,
};
use crate::auth::{Principal, RequestContext};
use crate::error::{ApiError, ApiResult};
use crate::ops_actions::http::{
    IdempotencyClaim, IdempotencyContext, authorize_ops_or_audit, claim_idempotency,
    complete_idempotency, json_action_response, json_value_replay_response, normalize_note,
    parse_idempotency_key, parse_loop_list_query, read_action_body, record_ops_action_in_tx,
    row_error,
};
use crate::queue::tx::ensure_project_loop_in_tx;
use crate::queue::{ProjectLoopState, QueueError};
use crate::supervisor::WakeReason;

const LOOP_LIST_CURSOR_SCOPE: &str = "ops_loops:v1";

/// Returns the loop action routes merged by the Ops actions router.
pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/ops/loops", get(list_loops))
        .route(
            "/api/v1/ops/actions/loops/{project_id}/pause",
            post(pause_loop),
        )
        .route(
            "/api/v1/ops/actions/loops/{project_id}/resume",
            post(resume_loop),
        )
        .route(
            "/api/v1/ops/actions/loops/{project_id}/drain",
            post(drain_loop),
        )
}

fn wire_loop_state(state: ProjectLoopState) -> WireProjectLoopState {
    match state {
        ProjectLoopState::Active => WireProjectLoopState::Active,
        ProjectLoopState::Paused => WireProjectLoopState::Paused,
        ProjectLoopState::Draining => WireProjectLoopState::Draining,
        ProjectLoopState::Stopped => WireProjectLoopState::Stopped,
    }
}

fn parse_loop_state(raw: &str) -> ApiResult<ProjectLoopState> {
    ProjectLoopState::parse(raw).ok_or_else(ApiError::internal_error)
}

fn parse_project_status(raw: &str) -> ApiResult<atrium_contracts::projects::ProjectStatus> {
    match raw {
        "active" => Ok(atrium_contracts::projects::ProjectStatus::Active),
        "archived" => Ok(atrium_contracts::projects::ProjectStatus::Archived),
        _ => Err(ApiError::internal_error()),
    }
}

fn map_queue_error(error: QueueError) -> ApiError {
    error.into()
}

async fn load_loop_counts(conn: &mut PgConnection, project_id: Uuid) -> ApiResult<LoopCounts> {
    let row = sqlx::query(
        "SELECT \
            (SELECT count(DISTINCT wc.task_id) FROM worker_commands wc \
             JOIN tasks t ON t.id = wc.task_id \
             WHERE wc.project_id = $1 AND wc.kind = 'run_task' AND wc.status = 'queued' \
               AND t.project_id = $1)::bigint AS queued, \
            (SELECT count(*) FROM tasks WHERE project_id = $1 AND deleted_at IS NULL AND status = 'ready')::bigint AS ready, \
            (SELECT count(*) FROM tasks WHERE project_id = $1 AND deleted_at IS NULL AND status = 'running')::bigint AS running, \
            (SELECT count(*) FROM tasks WHERE project_id = $1 AND deleted_at IS NULL AND status = 'blocked')::bigint AS blocked",
    )
    .bind(project_id)
    .fetch_one(conn)
    .await
    .map_err(|error| database_error(&error))?;
    let queued: i64 = row
        .try_get("queued")
        .map_err(|_| ApiError::internal_error())?;
    let ready: i64 = row
        .try_get("ready")
        .map_err(|_| ApiError::internal_error())?;
    let running: i64 = row
        .try_get("running")
        .map_err(|_| ApiError::internal_error())?;
    let blocked: i64 = row
        .try_get("blocked")
        .map_err(|_| ApiError::internal_error())?;
    Ok(LoopCounts {
        queued: u64::try_from(queued).unwrap_or(0),
        ready: u64::try_from(ready).unwrap_or(0),
        running: u64::try_from(running).unwrap_or(0),
        blocked: u64::try_from(blocked).unwrap_or(0),
    })
}

#[allow(clippy::too_many_lines)]
async fn list_loops(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    request: Request,
) -> ApiResult<Response> {
    let _actor =
        authorize_ops_or_audit(&state, &principal, &context, "ops.loops_listed", false).await?;
    let query = parse_loop_list_query(request.uri())?;
    let limit = query.limit.unwrap_or(OPS_LOOP_LIST_DEFAULT_LIMIT);
    let before = query
        .cursor
        .as_deref()
        .map(|cursor| decode_cursor(cursor, LOOP_LIST_CURSOR_SCOPE))
        .transpose()?;
    let now = state.auth().now();
    let server_time = timestamp_from_datetime(now)?;
    let cursor_id = before.map(|position| position.id);
    let fetch_limit = i64::from(limit) + 1;
    let rows = sqlx::query(
        "SELECT p.id, p.name, p.status, COALESCE(pl.state, 'active') AS loop_state, \
                COALESCE(pl.revision, 1) AS revision, pl.updated_by, \
                pl.pause_reason, pl.pause_detail, \
                COALESCE(pl.updated_at, p.created_at) AS updated_at, \
                pl.stop_reason, pl.stop_detail, pl.stopped_at, pl.deadline_at, \
            (SELECT count(DISTINCT wc.task_id) FROM worker_commands wc \
             JOIN tasks t ON t.id = wc.task_id \
             WHERE wc.project_id = p.id AND wc.kind = 'run_task' AND wc.status = 'queued' \
               AND t.project_id = p.id)::bigint AS queued, \
            (SELECT count(*) FROM tasks WHERE project_id = p.id AND deleted_at IS NULL AND status = 'ready')::bigint AS ready, \
            (SELECT count(*) FROM tasks WHERE project_id = p.id AND deleted_at IS NULL AND status = 'running')::bigint AS running, \
            (SELECT count(*) FROM tasks WHERE project_id = p.id AND deleted_at IS NULL AND status = 'blocked')::bigint AS blocked \
         FROM projects p LEFT JOIN project_loops pl ON pl.project_id = p.id \
         WHERE p.deleted_at IS NULL AND ($1::uuid IS NULL OR p.id > $1) \
         ORDER BY p.id ASC LIMIT $2",
    )
    .bind(cursor_id)
    .bind(fetch_limit)
    .fetch_all(state.pool())
    .await
    .map_err(|error| database_error(&error))?;
    let limit_usize = usize::try_from(limit).unwrap_or(usize::MAX);
    let has_more = rows.len() > limit_usize;
    let mut items = Vec::with_capacity(rows.len().min(limit_usize));
    for row in rows.iter().take(limit_usize) {
        let id: Uuid = row.try_get("id").map_err(|error| row_error(&error))?;
        let name: String = row.try_get("name").map_err(|error| row_error(&error))?;
        let status_raw: String = row.try_get("status").map_err(|error| row_error(&error))?;
        let state_raw: String = row
            .try_get("loop_state")
            .map_err(|error| row_error(&error))?;
        let revision: i64 = row.try_get("revision").map_err(|error| row_error(&error))?;
        let updated_by: Option<Uuid> = row
            .try_get("updated_by")
            .map_err(|error| row_error(&error))?;
        let pause_reason: Option<String> = row
            .try_get("pause_reason")
            .map_err(|error| row_error(&error))?;
        let pause_detail: Option<String> = row
            .try_get("pause_detail")
            .map_err(|error| row_error(&error))?;
        let updated_at: OffsetDateTime = row
            .try_get("updated_at")
            .map_err(|error| row_error(&error))?;
        let stop_reason_raw: Option<String> = row
            .try_get("stop_reason")
            .map_err(|error| row_error(&error))?;
        let stop_reason = stop_reason_raw
            .as_deref()
            .map(|raw| {
                crate::queue::ProjectLoopStopReason::parse(raw).ok_or_else(ApiError::internal_error)
            })
            .transpose()?;
        let stop_detail: Option<String> = row
            .try_get("stop_detail")
            .map_err(|error| row_error(&error))?;
        let stopped_at: Option<OffsetDateTime> = row
            .try_get("stopped_at")
            .map_err(|error| row_error(&error))?;
        let deadline_at: Option<OffsetDateTime> = row
            .try_get("deadline_at")
            .map_err(|error| row_error(&error))?;
        let queued: i64 = row.try_get("queued").map_err(|error| row_error(&error))?;
        let ready: i64 = row.try_get("ready").map_err(|error| row_error(&error))?;
        let running: i64 = row.try_get("running").map_err(|error| row_error(&error))?;
        let blocked: i64 = row.try_get("blocked").map_err(|error| row_error(&error))?;
        let safe_name = bound_text(&RedactionConfig::default().redact_text(&name), 200);
        items.push(OpsLoopItemView {
            project_id: ProjectId::from_uuid(id),
            project_name: safe_name,
            project_status: parse_project_status(&status_raw)?,
            state: wire_loop_state(parse_loop_state(&state_raw)?),
            counts: LoopCounts {
                queued: u64::try_from(queued).unwrap_or(0),
                ready: u64::try_from(ready).unwrap_or(0),
                running: u64::try_from(running).unwrap_or(0),
                blocked: u64::try_from(blocked).unwrap_or(0),
            },
            pause_reason,
            pause_detail,
            revision: u64::try_from(revision).unwrap_or(1),
            updated_by: updated_by.map(AccountId::from_uuid),
            updated_at: timestamp_from_datetime(updated_at)?,
            stop_reason,
            stop_detail,
            stopped_at: stopped_at.map(timestamp_from_datetime).transpose()?,
            deadline_at: deadline_at.map(timestamp_from_datetime).transpose()?,
        });
    }
    let next_cursor = if has_more {
        items.last().map(|last| {
            encode_cursor(
                LOOP_LIST_CURSOR_SCOPE,
                CursorPosition {
                    key: 0,
                    id: last.project_id.as_uuid(),
                },
            )
        })
    } else {
        None
    }
    .transpose()?;
    let view = OpsLoopListView {
        server_time,
        items,
        next_cursor,
        has_more,
    };
    json_action_response(&view)
}

async fn pause_loop(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    set_loop_action(
        &state,
        &principal,
        &context,
        &project_id,
        request,
        OpsLoopActionKind::Pause,
    )
    .await
}

async fn resume_loop(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    set_loop_action(
        &state,
        &principal,
        &context,
        &project_id,
        request,
        OpsLoopActionKind::Resume,
    )
    .await
}

async fn drain_loop(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    set_loop_action(
        &state,
        &principal,
        &context,
        &project_id,
        request,
        OpsLoopActionKind::Drain,
    )
    .await
}

fn loop_action_key(action: OpsLoopActionKind) -> &'static str {
    match action {
        OpsLoopActionKind::Pause => "ops.loop_paused",
        OpsLoopActionKind::Resume => "ops.loop_resumed",
        OpsLoopActionKind::Drain => "ops.loop_drained",
    }
}

#[allow(clippy::too_many_lines)]
async fn set_loop_action(
    state: &AppState,
    principal: &Principal,
    context: &RequestContext,
    project_id_raw: &str,
    request: Request,
    action: OpsLoopActionKind,
) -> ApiResult<Response> {
    let action_key = loop_action_key(action);
    let actor = authorize_ops_or_audit(state, principal, context, action_key, true).await?;
    let project_id = parse_path_uuid(project_id_raw)?;
    let idem_key = parse_idempotency_key(request.headers())?;
    let route = format!(
        "POST /api/v1/ops/actions/loops/{project_id}/{}",
        action.as_str()
    );
    let (body, raw_body) = read_action_body::<OpsLoopActionRequest>(request).await?;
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
    let project_row =
        sqlx::query("SELECT status FROM projects WHERE id = $1 AND deleted_at IS NULL FOR UPDATE")
            .bind(project_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
    let Some(project_row) = project_row else {
        return Err(ApiError::not_found());
    };
    let status_raw: String = project_row
        .try_get("status")
        .map_err(|_| ApiError::internal_error())?;
    if status_raw == "archived" {
        return Err(archived_error());
    }
    let current = ensure_project_loop_in_tx(&mut tx, project_id, now)
        .await
        .map_err(map_queue_error)?;
    if let Some(expected) = body.expected_revision
        && expected != current.revision
    {
        return Err(revision_conflict_error(current.revision));
    }
    let target = match action {
        OpsLoopActionKind::Pause => ProjectLoopState::Paused,
        OpsLoopActionKind::Resume => ProjectLoopState::Active,
        OpsLoopActionKind::Drain => ProjectLoopState::Draining,
    };
    let (record, replayed) = if current.state == target {
        (current, true)
    } else {
        let updated = crate::supervisor::set_project_loop_state_in_tx(
            &mut tx,
            project_id,
            target,
            Some(current.revision),
            Some(actor.account_id),
            now,
        )
        .await
        .map_err(ApiError::from)?;
        (updated, false)
    };
    let counts = load_loop_counts(tx.as_mut(), project_id).await?;
    record_ops_action_in_tx(
        &mut tx,
        &actor,
        context,
        action_key,
        "project_loop",
        project_id,
        Some(project_id),
        body.reason_code,
        note.as_deref(),
        replayed,
        json!({
            "operation": action.as_str(),
            "state": record.state.as_str(),
            "revision": record.revision,
        }),
        Some(record.revision),
        now,
    )
    .await?;
    let response = OpsLoopActionResponse {
        project_id: ProjectId::from_uuid(project_id),
        action,
        state: wire_loop_state(record.state),
        counts,
        revision: record.revision,
        updated_at: timestamp_from_datetime(record.updated_at)?,
        replayed,
    };
    if let Some(idem) = &idem {
        let value = serde_json::to_value(&response).map_err(|_| ApiError::internal_error())?;
        complete_idempotency(&mut tx, idem, &value).await?;
    }
    tx.commit().await.map_err(|error| database_error(&error))?;
    if !replayed {
        crate::supervisor::wake(WakeReason::LoopChanged);
    }
    json_action_response(&response)
}

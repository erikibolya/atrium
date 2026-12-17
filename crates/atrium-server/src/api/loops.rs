//! Minimal persisted project loop endpoints (`/api/v1/projects/{project_id}/loop*`).
//!
//! Loop state is claim eligibility (`active`, `paused`, `draining`, `stopped`); the queue claim
//! path honors these states and the supervisor safety gates persist `stopped` with a typed reason
//! and detail. `POST .../loop/pause|resume|drain|stop` (and the `start` alias for `resume`) are
//! manager/owner/admin actions (`Capability::ProjectLoopManage`, PAT `project:write`), persist
//! through `project_loops`, emit `loop.updated`, and write audit rows. Resume/start clears stop
//! metadata and accepts an optional `deadline_at`.

use atrium_contracts::ids::{AccountId, ProjectId};
use atrium_contracts::ops::{
    LoopActionRequest, LoopCounts, LoopStopRequest, ProjectLoopState as WireProjectLoopState,
    ProjectLoopStopReason, ProjectLoopView,
};
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use axum::routing::{get, post};
use sqlx::Row;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{
    authorize_project, lock_and_authorize_project, map_queue_error, require_actor,
};
use crate::api::http::{
    check_expected_revision, database_error, datetime_from_timestamp, json_ok, parse_if_match,
    parse_path_uuid, read_json_body_or_default, revision_conflict_error, timestamp_from_datetime,
    validate_body,
};
use crate::auth::Principal;
use crate::authz::Capability;
use crate::error::{ApiError, ApiResult};
use crate::queue::{
    ProjectLoopRecord, ProjectLoopState, ProjectLoopTransitionOptions, QueueService,
};

/// Returns the loop router merged by [`crate::api::router`].
pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/projects/{project_id}/loop", get(get_loop))
        .route("/api/v1/projects/{project_id}/loop/pause", post(pause_loop))
        .route(
            "/api/v1/projects/{project_id}/loop/resume",
            post(resume_loop),
        )
        .route(
            "/api/v1/projects/{project_id}/loop/start",
            post(resume_loop),
        )
        .route("/api/v1/projects/{project_id}/loop/drain", post(drain_loop))
        .route("/api/v1/projects/{project_id}/loop/stop", post(stop_loop))
}

fn loop_state_view(state: ProjectLoopState) -> WireProjectLoopState {
    match state {
        ProjectLoopState::Active => WireProjectLoopState::Active,
        ProjectLoopState::Paused => WireProjectLoopState::Paused,
        ProjectLoopState::Draining => WireProjectLoopState::Draining,
        ProjectLoopState::Stopped => WireProjectLoopState::Stopped,
    }
}

async fn load_loop_counts(state: &AppState, project_id: Uuid) -> ApiResult<LoopCounts> {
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
    .fetch_one(state.pool())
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

fn optional_timestamp(
    value: Option<time::OffsetDateTime>,
) -> ApiResult<Option<atrium_contracts::time::Timestamp>> {
    value.map(timestamp_from_datetime).transpose()
}

fn loop_view(record: &ProjectLoopRecord, counts: LoopCounts) -> ApiResult<ProjectLoopView> {
    Ok(ProjectLoopView {
        project_id: ProjectId::from_uuid(record.project_id),
        state: loop_state_view(record.state),
        counts,
        updated_by: record.updated_by.map(AccountId::from_uuid),
        updated_at: timestamp_from_datetime(record.updated_at)?,
        revision: record.revision,
        stop_reason: record.stop_reason,
        stop_detail: record.stop_detail.clone(),
        stopped_at: optional_timestamp(record.stopped_at)?,
        stopped_by: record.stopped_by.map(AccountId::from_uuid),
        deadline_at: optional_timestamp(record.deadline_at)?,
    })
}

async fn get_loop(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::ProjectRead,
        &["project:read"],
    )
    .await?;
    let service = QueueService::new(state.pool().clone());
    let record = match service
        .get_project_loop(project_id)
        .await
        .map_err(map_queue_error)?
    {
        Some(record) => record,
        None => service
            .ensure_project_loop(project_id, state.auth().now())
            .await
            .map_err(map_queue_error)?,
    };
    let counts = load_loop_counts(&state, project_id).await?;
    json_ok(&loop_view(&record, counts)?, Some(record.revision))
}

async fn set_loop_state(
    state: &AppState,
    principal: &Principal,
    project_id: &str,
    request: Request,
    target: ProjectLoopState,
) -> ApiResult<Response> {
    let actor = require_actor(principal)?;
    let project_id = parse_path_uuid(project_id)?;
    let if_match = parse_if_match(request.headers())?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        project_id,
        Capability::ProjectLoopManage,
        &["project:write"],
    )
    .await?;
    let body: LoopActionRequest = read_json_body_or_default(request).await?;
    let now = state.auth().now();
    let current = crate::queue::tx::ensure_project_loop_in_tx(&mut tx, project_id, now)
        .await
        .map_err(map_queue_error)?;
    check_expected_revision(body.expected_revision, if_match, current.revision)?;
    let expected = body.expected_revision.or(if_match);
    if let Some(expected) = expected
        && expected != current.revision
    {
        return Err(revision_conflict_error(current.revision));
    }
    let deadline_at = match (target, body.deadline_at) {
        (ProjectLoopState::Active, Some(value)) => Some(datetime_from_timestamp(value)?),
        _ => None,
    };
    let options = ProjectLoopTransitionOptions {
        stop_reason: None,
        stop_detail: None,
        deadline_at,
    };
    let updated = crate::supervisor::apply_project_loop_transition_in_tx(
        &mut tx,
        project_id,
        target,
        expected,
        Some(actor.account_id),
        now,
        &options,
    )
    .await
    .map_err(ApiError::from)?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    crate::supervisor::wake(crate::supervisor::WakeReason::LoopChanged);
    let counts = load_loop_counts(state, project_id).await?;
    json_ok(&loop_view(&updated, counts)?, Some(updated.revision))
}

async fn pause_loop(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    set_loop_state(
        &state,
        &principal,
        &project_id,
        request,
        ProjectLoopState::Paused,
    )
    .await
}

async fn resume_loop(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    set_loop_state(
        &state,
        &principal,
        &project_id,
        request,
        ProjectLoopState::Active,
    )
    .await
}

async fn drain_loop(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    set_loop_state(
        &state,
        &principal,
        &project_id,
        request,
        ProjectLoopState::Draining,
    )
    .await
}

async fn stop_loop(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let if_match = parse_if_match(request.headers())?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        project_id,
        Capability::ProjectLoopManage,
        &["project:write"],
    )
    .await?;
    let body: LoopStopRequest = read_json_body_or_default(request).await?;
    validate_body(&body)?;
    let now = state.auth().now();
    let current = crate::queue::tx::ensure_project_loop_in_tx(&mut tx, project_id, now)
        .await
        .map_err(map_queue_error)?;
    check_expected_revision(body.expected_revision, if_match, current.revision)?;
    let expected = body.expected_revision.or(if_match);
    if let Some(expected) = expected
        && expected != current.revision
    {
        return Err(revision_conflict_error(current.revision));
    }
    let options = ProjectLoopTransitionOptions {
        stop_reason: Some(body.reason.unwrap_or(ProjectLoopStopReason::StoppedByHuman)),
        stop_detail: body.detail,
        deadline_at: None,
    };
    let updated = crate::supervisor::apply_project_loop_transition_in_tx(
        &mut tx,
        project_id,
        ProjectLoopState::Stopped,
        expected,
        Some(actor.account_id),
        now,
        &options,
    )
    .await
    .map_err(ApiError::from)?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    crate::supervisor::wake(crate::supervisor::WakeReason::LoopChanged);
    let counts = load_loop_counts(&state, project_id).await?;
    json_ok(&loop_view(&updated, counts)?, Some(updated.revision))
}

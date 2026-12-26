//! Minimal persisted project loop endpoints (`/api/v1/projects/{project_id}/loop*`).
//!
//! Loop state is claim eligibility (`active`, `paused`, `draining`, `stopped`); the queue claim
//! path honors these states and the supervisor safety gates persist `stopped` with a typed reason
//! and detail. `POST .../loop/pause|resume|drain|stop` (and the `start` alias for `resume`) are
//! manager/owner/admin actions (`Capability::ProjectLoopManage`, PAT `project:write`), persist
//! through `project_loops`, emit `loop.updated`, and write audit rows. Resume/start clears stop
//! metadata and accepts an optional `deadline_at`.

use atrium_contracts::ids::{AccountId, ProjectId, TaskId};
use atrium_contracts::ops::{
    GenerationSelection, LoopActionRequest, LoopCounts, LoopStopRequest,
    ProjectLoopState as WireProjectLoopState, ProjectLoopStopReason, ProjectLoopView,
};
use atrium_core::{TaskKind, TaskStatus};
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use axum::routing::{get, post};
use sqlx::Row;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{
    MutationCredential, authorize_project, authorize_project_conn, check_pat_project,
    lock_and_authorize_project, map_queue_error, require_actor,
};
use crate::api::http::{
    check_expected_revision, conflict_error, database_error, datetime_from_timestamp,
    forbidden_error, json_ok, parse_if_match, parse_path_uuid, read_json_body_or_default,
    revision_conflict_error, timestamp_from_datetime, validate_body,
};
use crate::auth::{Principal, RequestContext};
use crate::authz::Capability;
use crate::design::artifacts::Inspection;
use crate::error::{ApiError, ApiResult};
use crate::queue::model::LoopSelection;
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

fn loop_view(
    record: &ProjectLoopRecord,
    counts: LoopCounts,
    principal: &Principal,
) -> ApiResult<ProjectLoopView> {
    Ok(ProjectLoopView {
        project_id: ProjectId::from_uuid(record.project_id),
        only_task_id: record
            .only_task_id
            .filter(|_| {
                principal.team_ids.is_empty()
                    && check_pat_project(principal, record.project_id, &["task:read"], false)
                        .is_ok()
            })
            .map(TaskId::from_uuid),
        only_generation_job_id: record
            .only_generation_job_id
            .filter(|_| {
                principal.team_ids.is_empty()
                    && check_pat_project(principal, record.project_id, &["design:read"], false)
                        .is_ok()
            })
            .map(atrium_contracts::design::DesignGenerationJobId::from_uuid),
        state: loop_state_view(record.state),
        counts,
        pause_reason: record.pause_reason.clone(),
        pause_detail: record.pause_detail.clone(),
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
    json_ok(
        &loop_view(&record, counts, &principal)?,
        Some(record.revision),
    )
}

async fn select_generation(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    actor: &super::access::Actor<'_>,
    project_id: Uuid,
    selection: GenerationSelection,
    inspection: &mut Inspection<'_>,
    now: time::OffsetDateTime,
) -> ApiResult<LoopSelection> {
    if actor.principal.session_id().is_none() || !actor.principal.team_ids.is_empty() {
        return Err(forbidden_error());
    }
    authorize_project_conn(
        tx.as_mut(),
        actor,
        project_id,
        Capability::DesignWrite,
        &["design:write"],
    )
    .await?;
    let id = selection.job_id.as_uuid();
    // Lock both the current study and its immutable generation plan. Fail fast
    // when dispatch or an edit holds either row in the opposite lock order.
    let study_id: Uuid = sqlx::query_scalar(
        "SELECT j.study_id \
         FROM design_generation_jobs j JOIN design_studies s ON s.id=j.study_id AND s.project_id=j.project_id \
         WHERE j.project_id=$1 AND j.id=$2 FOR UPDATE OF j,s NOWAIT",
    )
    .bind(project_id).bind(id)
    .fetch_optional(tx.as_mut()).await
    .map_err(|error| super::http::lock_error(&error))?
    .ok_or_else(ApiError::not_found)?;
    let attempts = crate::design::generation::validate_selection_in_tx(
        tx, actor, project_id, study_id, selection, inspection, now,
    )
    .await?;
    Ok(LoopSelection::Generation(id, attempts))
}

async fn select_task(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    actor: &super::access::Actor<'_>,
    current: &ProjectLoopRecord,
    task_id: Uuid,
    verify_existing: bool,
) -> ApiResult<crate::queue::TaskRecord> {
    let project_id = current.project_id;
    let task = if verify_existing {
        super::verify_existing::lock_target(tx, actor, task_id, Some(project_id)).await?
    } else {
        sqlx::query("SELECT id FROM tasks WHERE id=$1 AND project_id=$2 AND deleted_at IS NULL FOR UPDATE NOWAIT")
            .bind(task_id)
            .bind(project_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|error| super::http::lock_error(&error))?
            .ok_or_else(ApiError::not_found)?;
        crate::queue::tx::load_task_in_tx(tx, task_id)
            .await
            .map_err(map_queue_error)?
            .filter(|task| task.project_id == project_id)
            .ok_or_else(ApiError::not_found)?
    };
    // Approval leaves the task in Review until its merge finishes. Only the
    // current selection can renew that window, without a new admission.
    let renew_review = task.status == TaskStatus::Review
        && current.only_task_id == Some(task_id)
        && !verify_existing;
    if (task.status != TaskStatus::Ready && !renew_review)
        || task.kind != TaskKind::Implementation
        || !matches!(task.role_key.as_deref(), None | Some("programmer" | "qa"))
    {
        return Err(conflict_error(
            "Select a ready implementation task for a programmer or QA agent.",
        ));
    }
    Ok(task)
}

#[allow(clippy::too_many_arguments)]
async fn resume_options(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    actor: &super::access::Actor<'_>,
    current: &ProjectLoopRecord,
    body: &LoopActionRequest,
    target: ProjectLoopState,
    expected: Option<u64>,
    inspection: &mut Inspection<'_>,
    now: time::OffsetDateTime,
) -> ApiResult<(
    ProjectLoopTransitionOptions,
    Option<crate::queue::TaskRecord>,
)> {
    let project_id = current.project_id;
    let deadline_at = match (target, body.deadline_at) {
        (ProjectLoopState::Active, Some(value)) => Some(datetime_from_timestamp(value)?),
        _ => None,
    };
    if (body.only_task_id.is_some() || body.only_generation.is_some())
        && !deadline_at.is_some_and(|until| until > now && until <= now + time::Duration::days(1))
    {
        return Err(conflict_error(
            "Set a future deadline within 24 hours for the selection.",
        ));
    }
    let selection = match (
        body.only_task_id,
        body.only_generation,
        body.resume_all_tasks,
    ) {
        (None, None, false) => LoopSelection::Preserve,
        (Some(task), None, false) => LoopSelection::Only(task.as_uuid()),
        (None, None, true) => LoopSelection::All,
        (None, Some(generation), false) => {
            select_generation(tx, actor, project_id, generation, inspection, now).await?
        }
        _ => {
            return Err(conflict_error(
                "Choose one task, one generation or all tasks.",
            ));
        }
    };
    if body.verify_existing.is_some() && !matches!(selection, LoopSelection::Only(_)) {
        return Err(conflict_error(
            "Verification requires an explicit single-task resume.",
        ));
    }
    if selection != LoopSelection::Preserve {
        if target != ProjectLoopState::Active
            || expected.is_none()
            || !matches!(
                current.state,
                ProjectLoopState::Paused | ProjectLoopState::Stopped
            )
        {
            return Err(conflict_error(
                "Pause or stop the loop first and resume with the current revision.",
            ));
        }
        if !actor.principal.team_ids.is_empty()
            || ((selection == LoopSelection::All || current.only_generation_job_id.is_some())
                && actor.principal.session_id().is_none())
        {
            return Err(forbidden_error());
        }
        authorize_project_conn(
            tx.as_mut(),
            actor,
            project_id,
            Capability::TaskRead,
            &["task:read"],
        )
        .await?;
    }
    let selected = if let LoopSelection::Only(task_id) = selection {
        let task = select_task(tx, actor, current, task_id, body.verify_existing.is_some()).await?;
        if body.verify_existing.is_none() {
            let evidence = crate::design::handoff::check(
                tx,
                Some(inspection.require_store()?),
                &task,
                None,
                now,
            )
            .await
            .map_err(map_queue_error)?;
            if let Some(reason) = evidence.reason() {
                return Err(conflict_error(reason));
            }
            inspection.include_deadline(evidence.expires_at());
        }
        Some(task)
    } else {
        None
    };
    let options = ProjectLoopTransitionOptions {
        selection,
        stop_reason: None,
        stop_detail: None,
        deadline_at,
    };
    Ok((options, selected))
}

// A selected start (including an explicit switch back to all tasks) needs
// an open window through commit. An unrestricted deadline edit can set a
// past cutoff: claims respect it and the next tick records the deadline stop.
fn check_start_window(
    updated: &ProjectLoopRecord,
    selection: LoopSelection,
    checked: time::OffsetDateTime,
) -> ApiResult<()> {
    let selected_start = selection != LoopSelection::Preserve
        || updated.only_task_id.is_some()
        || updated.only_generation_job_id.is_some();
    if updated.state == ProjectLoopState::Active
        && selected_start
        && updated.deadline_at.is_none_or(|end| end <= checked)
    {
        return Err(conflict_error("The requested start window has expired."));
    }
    Ok(())
}

async fn set_loop_state(
    state: &AppState,
    principal: &Principal,
    context: &RequestContext,
    project_id: &str,
    request: Request,
    target: ProjectLoopState,
) -> ApiResult<Response> {
    let actor = require_actor(principal)?;
    let project_id = parse_path_uuid(project_id)?;
    let if_match = parse_if_match(request.headers())?;
    let credential = MutationCredential::new(principal, request.headers())?;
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
    crate::queue::tx::ensure_project_loop_in_tx(&mut tx, project_id, now)
        .await
        .map_err(map_queue_error)?;
    // A supervisor or claim can hold the loop while it needs the project or
    // a task. Fail promptly before locking any command or task in reverse order.
    sqlx::query("SELECT project_id FROM project_loops WHERE project_id=$1 FOR UPDATE NOWAIT")
        .bind(project_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| super::http::lock_error(&error))?;
    let current = crate::queue::tx::fetch_project_loop_in_tx(&mut tx, project_id)
        .await
        .map_err(map_queue_error)?
        .ok_or_else(ApiError::not_found)?;
    check_expected_revision(body.expected_revision, if_match, current.revision)?;
    let expected = body.expected_revision.or(if_match);
    let mut inspection = Inspection::locked(Some(state.artifact_store()));
    let (options, selected) = resume_options(
        &mut tx,
        &actor,
        &current,
        &body,
        target,
        expected,
        &mut inspection,
        now,
    )
    .await?;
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
    // The resumed loop is visible to us alone until the pin and its audit are
    // committed. On any failure the selection, deadline and queue stay as they were.
    let admission = if let Some((task, pin)) = selected.zip(body.verify_existing) {
        Some(
            Box::pin(super::verify_existing::admit(
                &mut tx,
                &actor,
                context,
                task,
                &pin,
                None,
                &mut inspection,
                now,
            ))
            .await?,
        )
    } else {
        None
    };
    let checked = credential
        .check(
            state,
            tx.as_mut(),
            project_id,
            Capability::ProjectLoopManage,
        )
        .await?;
    check_start_window(&updated, options.selection, checked)?;
    inspection.ensure_current(checked)?;
    if let Some(admission) = admission {
        admission.check_window(&mut tx, checked).await?;
    }
    tx.commit().await.map_err(|error| database_error(&error))?;
    crate::supervisor::wake(crate::supervisor::WakeReason::LoopChanged);
    let counts = load_loop_counts(state, project_id).await?;
    json_ok(
        &loop_view(&updated, counts, principal)?,
        Some(updated.revision),
    )
}

async fn pause_loop(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    set_loop_state(
        &state,
        &principal,
        &context,
        &project_id,
        request,
        ProjectLoopState::Paused,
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
    set_loop_state(
        &state,
        &principal,
        &context,
        &project_id,
        request,
        ProjectLoopState::Active,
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
    set_loop_state(
        &state,
        &principal,
        &context,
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
    let credential = MutationCredential::new(&principal, request.headers())?;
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
        selection: LoopSelection::Preserve,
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
    credential
        .check(
            &state,
            tx.as_mut(),
            project_id,
            Capability::ProjectLoopManage,
        )
        .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    crate::supervisor::wake(crate::supervisor::WakeReason::LoopChanged);
    let counts = load_loop_counts(&state, project_id).await?;
    json_ok(
        &loop_view(&updated, counts, &principal)?,
        Some(updated.revision),
    )
}

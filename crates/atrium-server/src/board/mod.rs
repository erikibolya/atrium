//! Read-only board projection API for goals/split children (P3-03).
//!
//! Routes:
//! - `GET /api/v1/projects/{project_id}/board` — consistent task/goal board snapshot with tab
//!   counts, goal expansion, filters, literal search and keyset pagination.
//! - `GET /api/v1/tasks/{task_id}/children` — paginated direct children of a goal in creation/id
//!   order.
//!
//! Both handlers run inside one repeatable-read read-only PostgreSQL transaction (with the
//! authorization check inside the same snapshot), load project-scoped tasks in one query and
//! delegate all placement/count/order logic to `atrium_core::board`; no projection state is
//! computed in separate queries. Auth follows the shared P1-04/P1-05 conventions: project
//! membership or global admin read, PAT allowlist and `project:read`/`task:read` scopes (read-only
//! PAT allowed), agent tokens denied by the global token policy, non-members receive `404`, and
//! archived projects remain readable. There are no mutations, no audit/event writes and no new
//! event types.

pub mod service;

use atrium_contracts::board::{BoardQuery, BoardTab};
use atrium_contracts::common::PageQuery;
use atrium_contracts::domain::{TaskKind as WireTaskKind, TaskStatus as WireTaskStatus};
use atrium_contracts::ids::TaskId;
use atrium_contracts::validation::{Validate, ValidationIssue};
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderName, HeaderValue};
use axum::response::Response;
use axum::routing::get;
use serde::Serialize;

use crate::AppState;
use crate::api::access::{authorize_project_conn, map_queue_error, require_actor};
use crate::api::http::{
    database_error, json_ok, parse_path_uuid, parse_query_pairs, query_validation_failed,
    reject_unknown_query, single_query_value, timestamp_from_datetime, validation_failed_error,
};
use crate::auth::Principal;
use crate::authz::Capability;
use crate::error::{ApiError, ApiResult};
use crate::queue::load_task_in_tx;

pub use service::{load_board_snapshot, load_board_snapshot_in_tx, load_task_children_in_tx};

/// PAT scopes accepted for read-only board/children access (handler-level check; the shared
/// project-route middleware must allow either scope for `GET /api/v1/projects/{id}/board`).
pub const BOARD_READ_SCOPES: &[&str] = &["project:read", "task:read"];

const BOARD_QUERY_PARAMS: &[&str] = &[
    "tab",
    "status",
    "kind",
    "priority",
    "team_id",
    "q",
    "expanded",
    "include_cancelled",
    "limit",
    "cursor",
];
const CHILDREN_QUERY_PARAMS: &[&str] = &["limit", "cursor"];

/// Returns the board router merged by [`crate::build_router`].
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/projects/{project_id}/board", get(get_board))
        .route("/api/v1/tasks/{task_id}/children", get(get_task_children))
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

#[allow(clippy::too_many_lines)]
async fn get_board(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    service::set_repeatable_read_read_only(&mut tx).await?;
    authorize_project_conn(
        tx.as_mut(),
        &actor,
        project_id,
        Capability::TaskRead,
        BOARD_READ_SCOPES,
    )
    .await?;
    let query = parse_board_query(request.uri())?;
    if let Some(team_id) = query.team_id
        && !actor.allows_team(Some(team_id.as_uuid()))
    {
        return Err(ApiError::not_found());
    }
    let server_time = timestamp_from_datetime(state.auth().now())?;
    let snapshot = service::scoped_board_in_tx(
        &mut tx,
        project_id,
        &query,
        server_time,
        actor.allowed_team_ids().as_deref(),
    )
    .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    snapshot_response(&snapshot, snapshot.revision, snapshot.as_of_seq)
}

async fn get_task_children(
    State(state): State<AppState>,
    principal: Principal,
    Path(task_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let task_id = parse_path_uuid(&task_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    service::set_repeatable_read_read_only(&mut tx).await?;
    let task = load_task_in_tx(&mut tx, task_id)
        .await
        .map_err(map_queue_error)?
        .ok_or_else(ApiError::not_found)?;
    authorize_project_conn(
        tx.as_mut(),
        &actor,
        task.project_id,
        Capability::TaskRead,
        BOARD_READ_SCOPES,
    )
    .await?;
    actor.require_team(task.team_id)?;
    let params = parse_query_pairs(request.uri());
    reject_unknown_query(&params, CHILDREN_QUERY_PARAMS)?;
    let limit_raw = match single_query_value(&params, "limit")? {
        Some(raw) => Some(parse_u32_query(raw, "limit")?),
        None => None,
    };
    let page_query = PageQuery {
        limit: limit_raw,
        cursor: single_query_value(&params, "cursor")?.map(str::to_owned),
    };
    let limit = page_query
        .effective_limit()
        .map_err(|issue| validation_failed_error(vec![issue]))?;
    let server_time = timestamp_from_datetime(state.auth().now())?;
    let page = service::scoped_children_in_tx(
        &mut tx,
        task.project_id,
        task_id,
        limit,
        page_query.cursor.as_deref(),
        server_time,
        actor.allowed_team_ids().as_deref(),
    )
    .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    snapshot_response(&page, page.revision, page.as_of_seq)
}

fn snapshot_response<T: Serialize>(body: &T, revision: u64, as_of_seq: u64) -> ApiResult<Response> {
    let mut response = json_ok(body, Some(revision))?;
    let value =
        HeaderValue::from_str(&as_of_seq.to_string()).map_err(|_| ApiError::internal_error())?;
    response
        .headers_mut()
        .insert(HeaderName::from_static("x-atrium-stream-seq"), value);
    Ok(response)
}

fn query_error(path: &str, code: &str, message: &str) -> ApiError {
    query_validation_failed(vec![ValidationIssue::query(path, code, message)])
}

fn parse_board_query(uri: &axum::http::Uri) -> ApiResult<BoardQuery> {
    let params = parse_query_pairs(uri);
    reject_unknown_query(&params, BOARD_QUERY_PARAMS)?;

    let tab = single_query_value(&params, "tab")?
        .map(parse_board_tab)
        .transpose()?;
    let status = match params.get("status") {
        Some(values) => values
            .iter()
            .map(|raw| parse_wire_task_status(raw))
            .collect::<ApiResult<Vec<_>>>()?,
        None => Vec::new(),
    };
    let kind = match params.get("kind") {
        Some(values) => values
            .iter()
            .map(|raw| parse_wire_task_kind(raw))
            .collect::<ApiResult<Vec<_>>>()?,
        None => Vec::new(),
    };
    let priority = single_query_value(&params, "priority")?
        .map(|raw| parse_i32_query(raw, "priority"))
        .transpose()?;
    let team_id = crate::api::http::parse_query_uuid(&params, "team_id")?
        .map(atrium_contracts::ids::TeamId::from_uuid);
    let q = match single_query_value(&params, "q")? {
        Some(raw) if !raw.trim().is_empty() => Some(raw.to_owned()),
        _ => None,
    };
    let expanded = match params.get("expanded") {
        Some(values) => values
            .iter()
            .map(|raw| parse_task_id_query(raw, "expanded"))
            .collect::<ApiResult<Vec<_>>>()?,
        None => Vec::new(),
    };
    let include_cancelled = match single_query_value(&params, "include_cancelled")? {
        None | Some("false") => false,
        Some("true") => true,
        Some(_) => {
            return Err(query_error(
                "/include_cancelled",
                "invalid_enum",
                "Must be true or false.",
            ));
        }
    };
    let limit = single_query_value(&params, "limit")?
        .map(|raw| parse_u32_query(raw, "limit"))
        .transpose()?;
    let cursor = single_query_value(&params, "cursor")?.map(str::to_owned);

    let query = BoardQuery {
        tab,
        status,
        kind,
        priority,
        team_id,
        q,
        expanded,
        include_cancelled,
        limit,
        cursor,
    };
    query.validate().map_err(query_validation_failed)?;
    Ok(query)
}

fn parse_board_tab(raw: &str) -> ApiResult<BoardTab> {
    match raw {
        "backlog" => Ok(BoardTab::Backlog),
        "queued" => Ok(BoardTab::Queued),
        "in_progress" => Ok(BoardTab::InProgress),
        "failed" => Ok(BoardTab::Failed),
        "done" => Ok(BoardTab::Done),
        "cancelled" => Ok(BoardTab::Cancelled),
        _ => Err(query_error("/tab", "invalid_enum", "Unknown board tab.")),
    }
}

fn parse_wire_task_status(raw: &str) -> ApiResult<WireTaskStatus> {
    match raw {
        "backlog" => Ok(WireTaskStatus::Backlog),
        "ready" => Ok(WireTaskStatus::Ready),
        "running" => Ok(WireTaskStatus::Running),
        "review" => Ok(WireTaskStatus::Review),
        "done" => Ok(WireTaskStatus::Done),
        "blocked" => Ok(WireTaskStatus::Blocked),
        "cancelled" => Ok(WireTaskStatus::Cancelled),
        _ => Err(query_error(
            "/status",
            "invalid_enum",
            "Unknown task status.",
        )),
    }
}

fn parse_wire_task_kind(raw: &str) -> ApiResult<WireTaskKind> {
    match raw {
        "implementation" => Ok(WireTaskKind::Implementation),
        "design_study" => Ok(WireTaskKind::DesignStudy),
        "audit" => Ok(WireTaskKind::Audit),
        "visual_task" => Ok(WireTaskKind::VisualTask),
        _ => Err(query_error("/kind", "invalid_enum", "Unknown task kind.")),
    }
}

fn parse_i32_query(raw: &str, name: &str) -> ApiResult<i32> {
    raw.trim()
        .parse::<i32>()
        .map_err(|_| query_error(&format!("/{name}"), "invalid_format", "Must be an integer."))
}

fn parse_u32_query(raw: &str, name: &str) -> ApiResult<u32> {
    raw.trim().parse::<u32>().map_err(|_| {
        query_error(
            &format!("/{name}"),
            "invalid_format",
            "Must be a non-negative integer.",
        )
    })
}

fn parse_task_id_query(raw: &str, name: &str) -> ApiResult<TaskId> {
    if raw.len() != 36 || raw != raw.to_ascii_lowercase() {
        return Err(query_error(
            &format!("/{name}"),
            "invalid_format",
            "Must be a canonical UUID.",
        ));
    }
    raw.parse::<TaskId>().map_err(|_| {
        query_error(
            &format!("/{name}"),
            "invalid_format",
            "Must be a canonical UUID.",
        )
    })
}

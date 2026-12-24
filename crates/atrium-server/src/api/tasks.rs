//! Task HTTP handlers and minimal P2 queue-driven enqueue trigger.
//!
//! Routes:
//! - `POST /api/v1/projects/{project_id}/tasks`
//! - `GET /api/v1/projects/{project_id}/tasks`
//! - `GET|PATCH|DELETE /api/v1/tasks/{task_id}`
//! - `POST /api/v1/tasks/{task_id}/queue`
//! - `POST /api/v1/tasks/{task_id}/cancel`
//! - `GET /api/v1/tasks/{task_id}/runs`
//!
//! `POST /tasks/{task_id}/queue` is the P2 minimal queue-driven enqueue trigger: it moves a
//! `Backlog`/`Blocked` task to `Ready` and enqueues the `run_task` command transactionally and
//! idempotently through [`crate::queue::QueueService::queue_task`] (P2-01). P3-01 replaces the
//! trigger with the deterministic supervisor; the HTTP contract does not change.

use std::collections::BTreeSet;

use atrium_contracts::common::CursorPage;
use atrium_contracts::domain::TaskKind as WireTaskKind;
use atrium_contracts::domain::TaskStatus as WireTaskStatus;
use atrium_contracts::ids::{AccountId, ProjectId, TaskId};
use atrium_contracts::runs::RunListQuery;
use atrium_contracts::tasks::{
    CreateTaskRequest, TaskCancelRequest, TaskCancelResponse, TaskListQuery, TaskPage,
    TaskQueueRequest, TaskQueueResponse, TaskView, UpdateTaskRequest,
};
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::{Validate, ValidationIssue};
use atrium_core::ParentGoalStatusRule;
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use axum::routing::{get, post};
use serde_json::json;
use sqlx::{Postgres, QueryBuilder, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{
    authorize_project, load_task_authorized, lock_and_authorize_project, map_queue_error,
    record_audit_in_tx, require_actor,
};
use crate::api::http::{
    CursorPosition, body_validation_failed, check_expected_revision, conflict_error,
    database_error, datetime_from_micros, datetime_from_timestamp, datetime_micros, decode_cursor,
    encode_cursor, escape_like_pattern, json_ok, parse_if_match, parse_path_uuid,
    parse_query_pairs, parse_query_u32, parse_query_uuid, query_validation_failed, read_json_body,
    read_json_body_or_default, reject_unknown_query, single_query_value, timestamp_from_datetime,
    validate_body,
};
use crate::audit::AuditRecord;
use crate::auth::{Principal, RequestContext};
use crate::authz::Capability;
use crate::error::{ApiError, ApiResult};
use crate::queue::dependencies::{hydrate_task_dependencies, remove_task_dependency_edges_in_tx};
use crate::queue::rows::{TASK_AUTHOR_JOIN, TASK_COLUMNS, map_run_row, map_task_row};
use crate::queue::{
    CancelTaskRequest, CreateTaskInput, NewEvent, QueueActor, QueueService, QueueTaskRequest,
    TaskRecord, UpdateTaskInput, append_event_in_tx, create_task_with_dependencies_in_tx,
    load_task_in_tx, lock_task_in_tx, update_task_with_dependencies_in_tx,
};

const TASK_LIST_LIMIT_DEFAULT: u32 = 50;

/// Returns the task router merged by [`crate::api::router`].
pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/projects/{project_id}/tasks",
            get(list_tasks).post(create_task),
        )
        .route(
            "/api/v1/tasks/{task_id}",
            get(get_task).patch(update_task).delete(delete_task),
        )
        .route("/api/v1/tasks/{task_id}/queue", post(queue_task))
        .route(
            "/api/v1/tasks/{task_id}/verify-existing",
            post(super::verify_existing::verify_existing),
        )
        .route("/api/v1/tasks/{task_id}/cancel", post(cancel_task))
        .route("/api/v1/tasks/{task_id}/runs", get(list_task_runs))
}

/// Converts a persisted task record into the task contract view.
pub(crate) fn task_view(task: &TaskRecord) -> ApiResult<TaskView> {
    Ok(TaskView {
        id: TaskId::from_uuid(task.id),
        project_id: ProjectId::from_uuid(task.project_id),
        parent_id: task.parent_id.map(TaskId::from_uuid),
        team_id: task.team_id.map(atrium_contracts::ids::TeamId::from_uuid),
        required_capabilities: task.required_capabilities.clone(),
        depends_on_task_ids: task
            .depends_on_task_ids
            .iter()
            .copied()
            .map(TaskId::from_uuid)
            .collect(),
        title: task.title.clone(),
        description: (!task.description.is_empty()).then(|| task.description.clone()),
        kind: WireTaskKind::from(task.kind),
        status: WireTaskStatus::from(task.status),
        priority: task.priority,
        role_key: task.role_key.clone(),
        acceptance_criteria: task.acceptance_criteria.clone(),
        retry_guidance: task.retry_guidance.clone(),
        attempts_used: task.attempts_used,
        max_attempts: task.max_attempts,
        infrastructure_attempts: task.infra_attempts,
        last_feedback_signature: task.last_feedback_signature.clone(),
        same_signature_streak: task.same_signature_streak,
        needs_attention_reason: task.needs_attention_reason.clone(),
        branch_name: task.branch_name.clone(),
        autonomy_session_id: task
            .autonomy_session_id
            .map(atrium_contracts::ids::AutonomySessionId::from_uuid),
        autonomy_proposal_id: task
            .autonomy_proposal_id
            .map(atrium_contracts::ids::AutonomyProposalId::from_uuid),
        autonomy_scope: task.autonomy_scope.clone(),
        created_by: task.created_by.map(AccountId::from_uuid),
        created_by_name: None,
        pending_approver_id: task.pending_approver_id.map(AccountId::from_uuid),
        updated_by: task.updated_by.map(AccountId::from_uuid),
        revision: task.revision,
        created_at: timestamp_from_datetime(task.created_at)?,
        updated_at: timestamp_from_datetime(task.updated_at)?,
    })
}

fn parse_wire_task_status(raw: &str) -> ApiResult<WireTaskStatus> {
    serde_json::from_value::<WireTaskStatus>(serde_json::Value::String(raw.to_owned()))
        .map_err(|_| crate::api::http::invalid_query_value("status", "Unknown task status."))
}

fn parse_wire_task_kind(raw: &str) -> ApiResult<WireTaskKind> {
    serde_json::from_value::<WireTaskKind>(serde_json::Value::String(raw.to_owned()))
        .map_err(|_| crate::api::http::invalid_query_value("kind", "Unknown task kind."))
}

fn parse_wire_run_status(raw: &str) -> ApiResult<atrium_contracts::domain::RunStatus> {
    serde_json::from_value::<atrium_contracts::domain::RunStatus>(serde_json::Value::String(
        raw.to_owned(),
    ))
    .map_err(|_| crate::api::http::invalid_query_value("status", "Unknown run status."))
}

fn parse_i32_query(raw: &str, name: &str) -> ApiResult<i32> {
    raw.trim()
        .parse::<i32>()
        .map_err(|_| crate::api::http::invalid_query_value(name, "Must be an integer."))
}

fn parse_optional_timestamp(
    params: &std::collections::BTreeMap<String, Vec<String>>,
    name: &str,
) -> ApiResult<Option<Timestamp>> {
    let Some(raw) = single_query_value(params, name)? else {
        return Ok(None);
    };
    Timestamp::parse(raw)
        .map(Some)
        .map_err(|_| crate::api::http::invalid_query_value(name, "Must be an RFC 3339 timestamp."))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TaskSortField {
    CreatedAt,
    UpdatedAt,
    Priority,
}

impl TaskSortField {
    fn column(self) -> &'static str {
        match self {
            Self::CreatedAt => "created_at",
            Self::UpdatedAt => "updated_at",
            Self::Priority => "priority",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TaskSort {
    field: TaskSortField,
    desc: bool,
}

impl TaskSort {
    const DEFAULT: Self = Self {
        field: TaskSortField::CreatedAt,
        desc: true,
    };

    fn parse(raw: Option<&str>) -> ApiResult<Self> {
        let Some(raw) = raw else {
            return Ok(Self::DEFAULT);
        };
        let Some((field, direction)) = raw.split_once(':') else {
            return Err(crate::api::http::invalid_query_value(
                "sort",
                "Sort must be <field>:asc or <field>:desc.",
            ));
        };
        let field = match field {
            "created_at" => TaskSortField::CreatedAt,
            "updated_at" => TaskSortField::UpdatedAt,
            "priority" => TaskSortField::Priority,
            _ => {
                return Err(crate::api::http::invalid_query_value(
                    "sort",
                    "Unknown sort field.",
                ));
            }
        };
        let desc = match direction {
            "asc" => false,
            "desc" => true,
            _ => {
                return Err(crate::api::http::invalid_query_value(
                    "sort",
                    "Sort direction must be asc or desc.",
                ));
            }
        };
        Ok(Self { field, desc })
    }

    fn token(self) -> &'static str {
        match (self.field, self.desc) {
            (TaskSortField::CreatedAt, true) => "created_at:desc",
            (TaskSortField::CreatedAt, false) => "created_at:asc",
            (TaskSortField::UpdatedAt, true) => "updated_at:desc",
            (TaskSortField::UpdatedAt, false) => "updated_at:asc",
            (TaskSortField::Priority, true) => "priority:desc",
            (TaskSortField::Priority, false) => "priority:asc",
        }
    }
}

fn parse_task_list_query(uri: &axum::http::Uri) -> ApiResult<(TaskListQuery, TaskSort)> {
    let params = parse_query_pairs(uri);
    reject_unknown_query(
        &params,
        &[
            "limit",
            "cursor",
            "status",
            "kind",
            "parent_id",
            "team_id",
            "priority",
            "q",
            "sort",
            "created_after",
            "created_before",
        ],
    )?;
    let statuses = match params.get("status") {
        Some(values) => values
            .iter()
            .map(|raw| parse_wire_task_status(raw))
            .collect::<ApiResult<Vec<_>>>()?,
        None => Vec::new(),
    };
    let kinds = match params.get("kind") {
        Some(values) => values
            .iter()
            .map(|raw| parse_wire_task_kind(raw))
            .collect::<ApiResult<Vec<_>>>()?,
        None => Vec::new(),
    };
    let priority = match single_query_value(&params, "priority")? {
        Some(raw) => Some(parse_i32_query(raw, "priority")?),
        None => None,
    };
    let query = TaskListQuery {
        limit: parse_query_u32(&params, "limit")?,
        cursor: single_query_value(&params, "cursor")?.map(str::to_owned),
        status: statuses,
        kind: kinds,
        parent_id: parse_query_uuid(&params, "parent_id")?.map(TaskId::from_uuid),
        team_id: parse_query_uuid(&params, "team_id")?
            .map(atrium_contracts::ids::TeamId::from_uuid),
        priority,
        q: single_query_value(&params, "q")?.map(str::to_owned),
        sort: single_query_value(&params, "sort")?.map(str::to_owned),
        created_after: parse_optional_timestamp(&params, "created_after")?,
        created_before: parse_optional_timestamp(&params, "created_before")?,
    };
    query.validate().map_err(query_validation_failed)?;
    let sort = TaskSort::parse(query.sort.as_deref())?;
    Ok((query, sort))
}

fn task_list_scope(project_id: Uuid, query: &TaskListQuery, sort: TaskSort) -> String {
    let statuses: BTreeSet<&str> = query.status.iter().map(|value| value.as_str()).collect();
    let kinds: BTreeSet<&str> = query.kind.iter().map(|value| value.as_str()).collect();
    let statuses = statuses.into_iter().collect::<Vec<_>>().join(",");
    let kinds = kinds.into_iter().collect::<Vec<_>>().join(",");
    let q = query.q.as_deref().map_or("", str::trim);
    let parent = query
        .parent_id
        .map_or_else(String::new, |id| id.as_uuid().to_string());
    let team = query
        .team_id
        .map_or_else(String::new, |id| id.as_uuid().to_string());
    let priority = query
        .priority
        .map_or_else(String::new, |value| value.to_string());
    let after = query
        .created_after
        .map_or_else(String::new, |value| value.to_string());
    let before = query
        .created_before
        .map_or_else(String::new, |value| value.to_string());
    format!(
        "tasks:v1:project={project_id}:status={statuses}:kind={kinds}:parent={parent}:\
         team={team}:priority={priority}:q={q}:sort={}:after={after}:before={before}",
        sort.token()
    )
}

#[allow(clippy::too_many_lines)]
async fn list_tasks(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::TaskRead,
        &["task:read"],
    )
    .await?;
    let (query, sort) = parse_task_list_query(request.uri())?;
    let limit = query.limit.unwrap_or(TASK_LIST_LIMIT_DEFAULT);
    let scope = task_list_scope(project_id, &query, sort);
    let cursor = query
        .cursor
        .as_deref()
        .map(|raw| decode_cursor(raw, &scope))
        .transpose()?;

    let mut builder = QueryBuilder::<Postgres>::new("SELECT ");
    builder.push(TASK_COLUMNS);
    builder
        .push(", created_by_name FROM tasks ")
        .push(TASK_AUTHOR_JOIN)
        .push(" WHERE project_id = ")
        .push_bind(project_id)
        .push(" AND deleted_at IS NULL AND kind <> 'design_study'");
    if !query.status.is_empty() {
        let values: Vec<String> = query
            .status
            .iter()
            .map(|status| status.as_str().to_owned())
            .collect();
        builder
            .push(" AND status = ANY(")
            .push_bind(values)
            .push(")");
    }
    if !query.kind.is_empty() {
        let values: Vec<String> = query
            .kind
            .iter()
            .map(|kind| kind.as_str().to_owned())
            .collect();
        builder.push(" AND kind = ANY(").push_bind(values).push(")");
    }
    if let Some(parent_id) = query.parent_id {
        if !principal.team_ids.is_empty()
            && actor
                .task_project(state.pool(), parent_id.as_uuid())
                .await?
                != project_id
        {
            return Err(ApiError::not_found());
        }
        builder
            .push(" AND parent_id = ")
            .push_bind(parent_id.as_uuid());
    }
    if let Some(team_id) = query.team_id {
        if !actor.allows_team(Some(team_id.as_uuid())) {
            return Err(ApiError::not_found());
        }
        builder.push(" AND team_id = ").push_bind(team_id.as_uuid());
    }
    if let Some(allowed) = actor.allowed_team_ids() {
        builder
            .push(" AND team_id = ANY(")
            .push_bind(allowed)
            .push(")");
    }
    if let Some(priority) = query.priority {
        builder.push(" AND priority = ").push_bind(priority);
    }
    if let Some(q) = query
        .q
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let pattern = format!("%{}%", escape_like_pattern(q));
        builder
            .push(" AND (title ILIKE ")
            .push_bind(pattern.clone())
            .push(" ESCAPE '\\' OR description ILIKE ")
            .push_bind(pattern)
            .push(" ESCAPE '\\')");
    }
    if let Some(after) = query.created_after {
        builder
            .push(" AND created_at >= ")
            .push_bind(datetime_from_timestamp(after)?);
    }
    if let Some(before) = query.created_before {
        builder
            .push(" AND created_at < ")
            .push_bind(datetime_from_timestamp(before)?);
    }
    if let Some(cursor) = cursor {
        match sort.field {
            TaskSortField::CreatedAt => {
                let value = datetime_from_micros(cursor.key)?;
                if sort.desc {
                    builder
                        .push(" AND (created_at, id) < (")
                        .push_bind(value)
                        .push(", ")
                        .push_bind(cursor.id)
                        .push(")");
                } else {
                    builder
                        .push(" AND (created_at, id) > (")
                        .push_bind(value)
                        .push(", ")
                        .push_bind(cursor.id)
                        .push(")");
                }
            }
            TaskSortField::UpdatedAt => {
                let value = datetime_from_micros(cursor.key)?;
                if sort.desc {
                    builder
                        .push(" AND (updated_at, id) < (")
                        .push_bind(value)
                        .push(", ")
                        .push_bind(cursor.id)
                        .push(")");
                } else {
                    builder
                        .push(" AND (updated_at, id) > (")
                        .push_bind(value)
                        .push(", ")
                        .push_bind(cursor.id)
                        .push(")");
                }
            }
            TaskSortField::Priority => {
                let value = i32::try_from(cursor.key).map_err(|_| {
                    ApiError::new(crate::error::ErrorCode::InvalidCursor, "Invalid cursor.")
                })?;
                if sort.desc {
                    builder
                        .push(" AND (priority, id) < (")
                        .push_bind(value)
                        .push(", ")
                        .push_bind(cursor.id)
                        .push(")");
                } else {
                    builder
                        .push(" AND (priority, id) > (")
                        .push_bind(value)
                        .push(", ")
                        .push_bind(cursor.id)
                        .push(")");
                }
            }
        }
    }
    let direction = if sort.desc { " DESC" } else { " ASC" };
    builder
        .push(" ORDER BY ")
        .push(sort.field.column())
        .push(direction)
        .push(", id")
        .push(direction)
        .push(" LIMIT ")
        .push_bind(i64::from(limit) + 1);
    let rows = builder
        .build()
        .fetch_all(state.pool())
        .await
        .map_err(|error| database_error(&error))?;
    let page_size = usize::try_from(limit).map_err(|_| ApiError::internal_error())?;
    let has_more = rows.len() > page_size;
    let mut page_tasks = rows
        .iter()
        .take(page_size)
        .map(|row| map_task_row(row).map_err(map_queue_error))
        .collect::<ApiResult<Vec<_>>>()?;
    let mut conn = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    hydrate_task_dependencies(&mut conn, &mut page_tasks)
        .await
        .map_err(map_queue_error)?;
    actor.scope_task_views(&mut conn, &mut page_tasks).await?;
    let mut items = Vec::with_capacity(page_tasks.len());
    let mut last_cursor = None;
    for (task, row) in page_tasks.into_iter().zip(&rows) {
        let key = match sort.field {
            TaskSortField::CreatedAt => datetime_micros(task.created_at)?,
            TaskSortField::UpdatedAt => datetime_micros(task.updated_at)?,
            TaskSortField::Priority => i64::from(task.priority),
        };
        last_cursor = Some(CursorPosition { key, id: task.id });
        let mut view = task_view(&task)?;
        view.created_by_name = row
            .try_get("created_by_name")
            .map_err(|error| database_error(&error))?;
        items.push(view);
    }
    let next_cursor = if has_more {
        last_cursor
            .map(|position| encode_cursor(&scope, position))
            .transpose()?
    } else {
        None
    };
    let page = TaskPage::new(items, next_cursor);
    json_ok(&page, None)
}

async fn create_task(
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
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        project_id,
        Capability::TaskWrite,
        &["task:write"],
    )
    .await?;
    let body: CreateTaskRequest = read_json_body(request).await?;
    validate_body(&body)?;
    let team_id = body.team_id.map(atrium_contracts::ids::TeamId::as_uuid);
    actor.require_team(team_id)?;
    let dependencies: Vec<Uuid> = body
        .depends_on_task_ids
        .iter()
        .map(|id| id.as_uuid())
        .collect();
    actor
        .require_task_links(
            &mut tx,
            project_id,
            body.parent_id.map(TaskId::as_uuid),
            &dependencies,
        )
        .await?;
    if let Some(parent_id) = body.parent_id {
        let parent = load_task_in_tx(&mut tx, parent_id.as_uuid())
            .await
            .map_err(map_queue_error)?;
        if parent.is_none_or(|parent| parent.project_id != project_id) {
            return Err(body_validation_failed(vec![ValidationIssue::body(
                "/parent_id",
                "invalid_reference",
                "Parent task must exist in the same project.",
            )]));
        }
    }
    let now = state.auth().now();
    let input = CreateTaskInput {
        project_id,
        parent_id: body.parent_id.map(TaskId::as_uuid),
        team_id,
        required_capabilities: body.required_capabilities,
        title: body.title,
        description: body.description,
        kind: body
            .kind
            .map_or(atrium_core::TaskKind::Implementation, Into::into),
        priority: body.priority.unwrap_or(0),
        role_key: body.role_key,
        acceptance_criteria: body.acceptance_criteria,
        retry_guidance: body.retry_guidance,
        actor: actor.queue_actor(),
        now,
    };
    let task = create_task_with_dependencies_in_tx(&mut tx, &input, &dependencies)
        .await
        .map_err(map_queue_error)?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    json_ok(&task_view(&task)?, Some(task.revision))
}

async fn get_task(
    State(state): State<AppState>,
    principal: Principal,
    Path(task_id): Path<String>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let task_id = parse_path_uuid(&task_id)?;
    let (mut task, _) = load_task_authorized(
        &state,
        &actor,
        task_id,
        Capability::TaskRead,
        &["task:read"],
    )
    .await?;
    actor.scope_task_response(state.pool(), &mut task).await?;
    let mut view = task_view(&task)?;
    if let Some(author) = task.created_by {
        view.created_by_name =
            sqlx::query_scalar("SELECT display_name FROM accounts WHERE id = $1")
                .bind(author)
                .fetch_optional(state.pool())
                .await
                .map_err(|error| database_error(&error))?;
    }
    json_ok(&view, Some(task.revision))
}

async fn update_task(
    State(state): State<AppState>,
    principal: Principal,
    Path(task_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let task_id = parse_path_uuid(&task_id)?;
    let if_match = parse_if_match(request.headers())?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    let task = lock_task_in_tx(&mut tx, task_id)
        .await
        .map_err(map_queue_error)?
        .ok_or_else(ApiError::not_found)?;
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        task.project_id,
        Capability::TaskWrite,
        &["task:write"],
    )
    .await?;
    if !actor.allows_team(task.team_id) {
        return Err(ApiError::not_found());
    }
    let body: UpdateTaskRequest = read_json_body(request).await?;
    validate_body(&body)?;
    check_expected_revision(body.expected_revision, if_match, task.revision)?;
    let dependencies = body.depends_on_task_ids.map(|value| {
        value
            .unwrap_or_default()
            .into_iter()
            .map(TaskId::as_uuid)
            .collect::<Vec<_>>()
    });
    let input = UpdateTaskInput {
        task_id,
        expected_revision: body.expected_revision.or(if_match),
        title: body.title,
        description: body.description,
        priority: body.priority,
        parent_id: body.parent_id.map(|value| value.map(TaskId::as_uuid)),
        team_id: body.team_id.map(atrium_contracts::ids::TeamId::as_uuid),
        required_capabilities: body.required_capabilities,
        role_key: body.role_key,
        acceptance_criteria: body.acceptance_criteria,
        retry_guidance: body.retry_guidance,
        actor: actor.queue_actor(),
        now: state.auth().now(),
    };
    actor.require_team(input.team_id.or(task.team_id))?;
    // Validate the links being replaced as well as their replacements. A
    // filtered response must never let a client erase an unseen prerequisite.
    if input.parent_id.is_some() || dependencies.is_some() {
        let parent = input.parent_id.and(task.parent_id);
        let old_dependencies = dependencies
            .as_ref()
            .map_or(&[][..], |_| task.depends_on_task_ids.as_slice());
        actor
            .require_task_links(&mut tx, task.project_id, parent, old_dependencies)
            .await?;
        actor
            .require_task_links(
                &mut tx,
                task.project_id,
                input.parent_id.flatten(),
                dependencies.as_deref().unwrap_or_default(),
            )
            .await?;
    }
    let mut updated = update_task_with_dependencies_in_tx(&mut tx, &input, dependencies)
        .await
        .map_err(map_queue_error)?;
    actor
        .scope_task_views(&mut tx, std::slice::from_mut(&mut updated))
        .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    json_ok(&task_view(&updated)?, Some(updated.revision))
}

/// Soft-deletes one inactive task, cleans up its artifact metadata, reconciles ancestor goal
/// statuses and emits `task.deleted` event/audit rows in the same transaction.
#[allow(clippy::too_many_lines)]
async fn delete_task(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(task_id): Path<String>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let task_id = parse_path_uuid(&task_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    let task = lock_task_in_tx(&mut tx, task_id)
        .await
        .map_err(map_queue_error)?
        .ok_or_else(ApiError::not_found)?;
    // Only global owner/admin or a project manager may delete tasks; archived projects remain
    // read-only. Reuses the manager-only archive capability so the role matrix stays central.
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        task.project_id,
        Capability::ProjectArchive,
        &["task:write"],
    )
    .await?;
    actor.require_delete_scope(&mut tx, &task).await?;
    if task.kind == atrium_core::TaskKind::DesignStudy {
        return Err(conflict_error(
            "Legacy DesignStudio tasks are preserved and cannot be deleted.",
        ));
    }
    if matches!(
        task.status,
        atrium_core::TaskStatus::Running | atrium_core::TaskStatus::Review
    ) {
        return Err(conflict_error("Tasks with active work cannot be deleted."));
    }
    let has_children: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM tasks WHERE parent_id = $1 AND deleted_at IS NULL)",
    )
    .bind(task.id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if has_children {
        return Err(conflict_error("Tasks with child tasks cannot be deleted."));
    }
    let has_active_work: bool = sqlx::query_scalar(
        "SELECT EXISTS( \
             SELECT 1 FROM worker_commands \
             WHERE task_id = $1 AND status IN ('queued', 'claimed', 'running') \
         ) OR EXISTS( \
             SELECT 1 FROM runs \
             WHERE task_id = $1 \
               AND status IN ('starting', 'running', 'waiting_for_approval') \
         )",
    )
    .bind(task.id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if has_active_work {
        return Err(conflict_error(
            "Tasks with active runs or leases cannot be deleted.",
        ));
    }

    let now = state.auth().now();
    let deleted_revision: i64 = sqlx::query_scalar(
        "UPDATE tasks SET deleted_at = $2, updated_at = $2, \
         updated_by = COALESCE($3, updated_by), revision = revision + 1 \
         WHERE id = $1 AND deleted_at IS NULL RETURNING revision",
    )
    .bind(task.id)
    .bind(now)
    .bind(actor.account_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?
    .ok_or_else(ApiError::not_found)?;

    // Soft-delete artifact metadata linked directly to the task or through its runs; the shared
    // P4-01 cleanup worker purges unreferenced content-addressed blobs after the grace window.
    let soft_deleted_artifacts = sqlx::query(
        "UPDATE artifacts SET deleted_at = $2, deleted_by = COALESCE(deleted_by, $3), \
         updated_at = $2, revision = revision + 1 \
         WHERE purged_at IS NULL AND deleted_at IS NULL \
           AND (task_id = $1 OR run_id IN (SELECT id FROM runs WHERE task_id = $1))",
    )
    .bind(task.id)
    .bind(now)
    .bind(actor.account_id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?
    .rows_affected();
    let removed_dependency_edges = remove_task_dependency_edges_in_tx(&mut tx, task.id)
        .await
        .map_err(map_queue_error)?;

    let event = NewEvent::new(
        "task.deleted",
        Some(task.project_id),
        actor.queue_actor(),
        json!({
            "task_id": task.id,
            "title": task.title,
            "status": task.status.as_str(),
            "deleted": true,
            "soft_deleted_artifacts": soft_deleted_artifacts,
            "removed_dependency_edges": removed_dependency_edges,
        }),
        now,
    )
    .with_links(Some(task.id), None, None)
    .with_resource(
        "task",
        task.id.to_string(),
        u64::try_from(deleted_revision).ok(),
    );
    append_event_in_tx(&mut tx, &event)
        .await
        .map_err(map_queue_error)?;
    let audit = AuditRecord::custom(actor.audit_actor(), "task.deleted")
        .with_project_id(task.project_id)
        .with_target_ref("task", task.id)
        .with_metadata(json!({
            "title": task.title,
            "status": task.status.as_str(),
            "deleted": true,
            "soft_deleted_artifacts": soft_deleted_artifacts,
            "removed_dependency_edges": removed_dependency_edges,
        }));
    record_audit_in_tx(&mut tx, &context, audit).await?;

    reconcile_ancestor_goals_after_delete(&mut tx, task.parent_id, task.id, &actor, now, &context)
        .await?;

    tx.commit().await.map_err(|error| database_error(&error))?;
    json_ok(&json!({ "deleted": true, "task_id": task.id }), None)
}

async fn reconcile_ancestor_goals_after_delete(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    mut parent_id: Option<Uuid>,
    deleted_task_id: Uuid,
    actor: &crate::api::access::Actor<'_>,
    now: OffsetDateTime,
    context: &RequestContext,
) -> ApiResult<()> {
    let mut depth = 0_u32;
    while let Some(id) = parent_id {
        depth += 1;
        if depth > 128 {
            return Err(ApiError::internal_error());
        }
        let Some(parent) = lock_task_in_tx(tx, id).await.map_err(map_queue_error)? else {
            break;
        };
        if parent.status == atrium_core::TaskStatus::Blocked
            && atrium_core::ReviewFeedbackPolicy::requires_guidance(
                parent.needs_attention_reason.as_deref(),
            )
        {
            break;
        }
        let status_rows: Vec<String> = sqlx::query_scalar(
            "SELECT status FROM tasks WHERE parent_id = $1 AND deleted_at IS NULL \
             ORDER BY created_at ASC, id ASC",
        )
        .bind(parent.id)
        .fetch_all(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        let mut child_statuses = Vec::with_capacity(status_rows.len());
        for raw in &status_rows {
            let status =
                crate::queue::parse_task_status(raw).ok_or_else(ApiError::internal_error)?;
            child_statuses.push(status);
        }
        let Some(next) = ParentGoalStatusRule::next(parent.status, &child_statuses) else {
            break;
        };
        let sql = format!(
            "UPDATE tasks SET status = $2, revision = revision + 1, \
             updated_by = COALESCE($3, updated_by), updated_at = $4 \
             WHERE id = $1 AND deleted_at IS NULL RETURNING {TASK_COLUMNS}"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(parent.id)
            .bind(next.as_str())
            .bind(actor.account_id)
            .bind(now)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?
            .ok_or_else(ApiError::not_found)?;
        let updated = map_task_row(&row).map_err(map_queue_error)?;
        let event = NewEvent::new(
            "task.status_changed",
            Some(updated.project_id),
            actor.queue_actor(),
            json!({
                "from_status": parent.status.as_str(),
                "to_status": next.as_str(),
                "reason": "child_deleted",
            }),
            now,
        )
        .with_links(Some(updated.id), None, None)
        .with_resource("task", updated.id.to_string(), Some(updated.revision));
        append_event_in_tx(tx, &event)
            .await
            .map_err(map_queue_error)?;
        let audit = AuditRecord::custom(actor.audit_actor(), "task.status_changed")
            .with_project_id(updated.project_id)
            .with_target_ref("task", updated.id)
            .with_metadata(json!({
                "from_status": parent.status.as_str(),
                "to_status": next.as_str(),
                "reason": "child_deleted",
                "trigger_task_id": deleted_task_id,
            }));
        record_audit_in_tx(tx, context, audit).await?;
        parent_id = updated.parent_id;
    }
    Ok(())
}

async fn queue_task(
    State(state): State<AppState>,
    principal: Principal,
    Path(task_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let task_id = parse_path_uuid(&task_id)?;
    let if_match = parse_if_match(request.headers())?;
    let (task, _) = load_task_authorized(
        &state,
        &actor,
        task_id,
        Capability::TaskQueue,
        &["task:queue"],
    )
    .await?;
    let body: TaskQueueRequest = read_json_body_or_default(request).await?;
    check_expected_revision(body.expected_revision, if_match, task.revision)?;
    let now = state.auth().now();
    let service = QueueService::new(state.pool().clone());
    let mut outcome = service
        .queue_task_scoped(
            &QueueTaskRequest {
                task_id,
                expected_revision: body.expected_revision.or(if_match),
                payload: Some(json!({})),
                priority: None,
                actor: actor.queue_actor(),
                now,
            },
            actor.allowed_team_ids().as_deref(),
        )
        .await
        .map_err(map_queue_error)?;
    actor
        .scope_task_response(state.pool(), &mut outcome.task)
        .await?;
    let response = TaskQueueResponse {
        task: task_view(&outcome.task)?,
    };
    json_ok(&response, Some(outcome.task.revision))
}

async fn cancel_task(
    State(state): State<AppState>,
    principal: Principal,
    Path(task_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let task_id = parse_path_uuid(&task_id)?;
    let if_match = parse_if_match(request.headers())?;
    let (task, _) = load_task_authorized(
        &state,
        &actor,
        task_id,
        Capability::TaskQueue,
        &["task:queue", "task:write"],
    )
    .await?;
    let body: TaskCancelRequest = read_json_body_or_default(request).await?;
    validate_body(&body)?;
    check_expected_revision(body.expected_revision, if_match, task.revision)?;
    let now = state.auth().now();
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    let locks = crate::queue::tx::lock_cancellation_in_tx(&mut tx, task_id)
        .await
        .map_err(map_queue_error)?;
    actor.require_cancel_scope(&mut tx, &locks.task).await?;
    let mut outcome = crate::queue::tx::cancel_locked_task_in_tx(
        &mut tx,
        &CancelTaskRequest {
            task_id,
            expected_revision: body.expected_revision.or(if_match),
            reason: body.reason,
            actor: actor.queue_actor(),
            now,
        },
        locks,
    )
    .await
    .map_err(map_queue_error)?;
    actor
        .scope_task_views(&mut tx, std::slice::from_mut(&mut outcome.task))
        .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let response = TaskCancelResponse {
        task: task_view(&outcome.task)?,
    };
    json_ok(&response, Some(outcome.task.revision))
}

async fn list_task_runs(
    State(state): State<AppState>,
    principal: Principal,
    Path(task_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let task_id = parse_path_uuid(&task_id)?;
    let (task, _) =
        load_task_authorized(&state, &actor, task_id, Capability::RunRead, &["run:read"]).await?;
    let params = parse_query_pairs(request.uri());
    reject_unknown_query(&params, &["limit", "cursor", "status"])?;
    let statuses = match params.get("status") {
        Some(values) => values
            .iter()
            .map(|raw| parse_wire_run_status(raw))
            .collect::<ApiResult<Vec<_>>>()?,
        None => Vec::new(),
    };
    let query = RunListQuery {
        limit: parse_query_u32(&params, "limit")?,
        cursor: single_query_value(&params, "cursor")?.map(str::to_owned),
        status: statuses,
    };
    query.validate().map_err(query_validation_failed)?;
    let limit = query.limit.unwrap_or(TASK_LIST_LIMIT_DEFAULT);
    let statuses: BTreeSet<&str> = query.status.iter().map(|status| status.as_str()).collect();
    let statuses = statuses.into_iter().collect::<Vec<_>>().join(",");
    let scope = format!("task_runs:v1:task={task_id}:status={statuses}");
    let cursor = query
        .cursor
        .as_deref()
        .map(|raw| decode_cursor(raw, &scope))
        .transpose()?;

    let mut builder = actor.runs_query(task.project_id);
    builder.push(" AND task_id = ").push_bind(task_id);
    if !query.status.is_empty() {
        let values: Vec<String> = query
            .status
            .iter()
            .map(|status| status.as_str().to_owned())
            .collect();
        builder
            .push(" AND status = ANY(")
            .push_bind(values)
            .push(")");
    }
    if let Some(cursor) = cursor {
        builder
            .push(" AND (created_at, id) < (")
            .push_bind(datetime_from_micros(cursor.key)?)
            .push(", ")
            .push_bind(cursor.id)
            .push(")");
    }
    builder
        .push(" ORDER BY created_at DESC, id DESC LIMIT ")
        .push_bind(i64::from(limit) + 1);
    let rows = builder
        .build()
        .fetch_all(state.pool())
        .await
        .map_err(|error| database_error(&error))?;
    let page_size = usize::try_from(limit).map_err(|_| ApiError::internal_error())?;
    let has_more = rows.len() > page_size;
    let mut items = Vec::with_capacity(rows.len().min(page_size));
    let mut last_cursor = None;
    for row in rows.iter().take(page_size) {
        let run = map_run_row(row).map_err(map_queue_error)?;
        last_cursor = Some(CursorPosition {
            key: datetime_micros(run.created_at)?,
            id: run.id,
        });
        items.push(crate::api::runs::run_view(&run, task.project_id)?);
    }
    actor.scope_run_views(state.pool(), &mut items).await?;
    let next_cursor = if has_more {
        last_cursor
            .map(|position| encode_cursor(&scope, position))
            .transpose()?
    } else {
        None
    };
    let page = CursorPage::new(items, next_cursor);
    json_ok(&page, None)
}

/// Reusable P2 enqueue trigger seam for callers that just transitioned a task to `Ready`.
///
/// P2-06/P3 completion hooks call this (or `QueueService::queue_task` inside their transaction)
/// when a task returns to `Ready` so the minimal queue-driven enqueue stays idempotent; it never
/// implements prompt-based "keep going" logic. Returns the active command id and whether the
/// enqueue was an idempotent replay.
///
/// # Errors
///
/// Returns the shared API error envelope when the task is not visible, not `Ready`, the project is
/// archived, or persistence fails.
pub async fn enqueue_ready_task_trigger(
    state: &AppState,
    task_id: Uuid,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<(Uuid, bool), ApiError> {
    let service = QueueService::new(state.pool().clone());
    let outcome = service
        .enqueue_run_task(&crate::queue::EnqueueRunTaskRequest {
            task_id,
            idempotency_key: None,
            payload: json!({}),
            priority: None,
            actor,
            now,
        })
        .await
        .map_err(map_queue_error)?;
    Ok((outcome.command.id, outcome.replayed))
}

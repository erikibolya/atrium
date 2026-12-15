//! Project-scoped agent instance handlers (`/api/v1/projects/{project_id}/agents`).

use atrium_contracts::common::PageQuery;
use atrium_contracts::projects::{
    AgentInstancePage, AgentInstanceView, AgentStatus, CreateAgentRequest, UpdateAgentRequest,
};
use atrium_contracts::validation::ValidationIssue;
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use axum::routing::{get, patch};
use serde_json::json;
use sqlx::types::Json;
use sqlx::{PgConnection, Postgres, QueryBuilder};
use uuid::Uuid;

use crate::AppState;
use crate::audit::{AuditAction, AuditRecord};
use crate::auth::Principal;
use crate::auth::RequestContext;
use crate::authz::Capability;
use crate::error::{ApiError, ApiResult};
use crate::projects::access::{
    authorize_read, lock_and_authorize, record_audit_in_tx, require_actor,
};
use crate::projects::http::{
    BASELINE_REVISION, CursorPosition, body_validation_failed, check_expected_revision,
    database_error, decode_cursor, encode_cursor, json_ok, parse_if_match, parse_path_uuid,
    parse_query, query_validation_failed, read_json_body, validate_body,
};
use crate::projects::store::{self, RoleRow};

fn agent_status_str(status: AgentStatus) -> &'static str {
    match status {
        AgentStatus::Active => "active",
        AgentStatus::Disabled => "disabled",
    }
}

async fn resolve_agent_role(
    connection: &mut PgConnection,
    project_id: Uuid,
    role_id: Option<Uuid>,
    role_key: Option<&str>,
) -> ApiResult<RoleRow> {
    if let Some(key) = role_key
        && (key.is_empty() || key.len() > 64)
    {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/role_key",
            "too_long",
            "Must be 1..=64 characters.",
        )]));
    }
    match (role_id, role_key) {
        (Some(role_id), key) => {
            let Some(role) = store::fetch_role(connection, project_id, role_id).await? else {
                return Err(body_validation_failed(vec![ValidationIssue::body(
                    "/role_id",
                    "not_found",
                    "Role does not exist in this project.",
                )]));
            };
            if let Some(key) = key
                && key != role.key
            {
                return Err(body_validation_failed(vec![ValidationIssue::body(
                    "/role_key",
                    "conflict",
                    "Role key does not match role_id.",
                )]));
            }
            Ok(role)
        }
        (None, Some(key)) => {
            let Some(role) = store::fetch_role_by_key(connection, project_id, key).await? else {
                return Err(body_validation_failed(vec![ValidationIssue::body(
                    "/role_key",
                    "not_found",
                    "Role does not exist in this project.",
                )]));
            };
            Ok(role)
        }
        (None, None) => Err(body_validation_failed(vec![ValidationIssue::body(
            "/role_id",
            "required",
            "Provide role_id or role_key.",
        )])),
    }
}

async fn list_agents(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    authorize_read(&mut connection, project_id, &actor, Capability::AgentRead).await?;
    let query: PageQuery = parse_query(&request)?;
    let limit = query
        .effective_limit()
        .map_err(|issue| query_validation_failed(vec![issue]))?;
    let scope = format!("agents:v1:project={project_id}");
    let cursor = query
        .cursor
        .as_deref()
        .map(|cursor| decode_cursor(cursor, &scope))
        .transpose()?;

    let mut builder = QueryBuilder::<Postgres>::new(format!(
        "SELECT {} FROM agent_instances a WHERE a.project_id = ",
        store::AGENT_COLUMNS
    ));
    builder.push_bind(project_id);
    if let Some(cursor) = cursor {
        builder
            .push(" AND (a.created_at, a.id) < (")
            .push_bind(cursor.created_at)
            .push(", ")
            .push_bind(cursor.id)
            .push(")");
    }
    let fetch_limit = i64::from(limit) + 1;
    builder
        .push(" ORDER BY a.created_at DESC, a.id DESC LIMIT ")
        .push_bind(fetch_limit);
    let rows = builder
        .build()
        .fetch_all(&mut *connection)
        .await
        .map_err(|error| database_error(&error))?;
    let page_size = usize::try_from(limit).map_err(|_| ApiError::internal_error())?;
    let has_more = rows.len() > page_size;
    let mut items = Vec::with_capacity(rows.len().min(page_size));
    let mut last_position = None;
    for row in rows.iter().take(page_size) {
        let agent = store::agent_from_row(row)?;
        last_position = Some(CursorPosition {
            created_at: agent.created_at,
            id: agent.id,
        });
        items.push(agent.to_view()?);
    }
    let next_cursor = if has_more {
        last_position
            .map(|position| encode_cursor(&scope, position))
            .transpose()?
    } else {
        None
    };
    let page = AgentInstancePage::new(items, next_cursor);
    json_ok(&page, None)
}

async fn create_agent(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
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
    lock_and_authorize(tx.as_mut(), project_id, &actor, Capability::AgentManage).await?;
    let body: CreateAgentRequest = read_json_body(request).await?;
    validate_body(&body)?;
    if body.name.trim().is_empty() {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/name",
            "required",
            "Must not be blank.",
        )]));
    }
    let role = resolve_agent_role(
        tx.as_mut(),
        project_id,
        body.role_id.map(atrium_contracts::ids::RoleId::as_uuid),
        body.role_key.as_deref(),
    )
    .await?;
    let config = body.config.clone().unwrap_or_default();
    let now = state.auth().now();
    let agent_id = Uuid::now_v7();
    let row = sqlx::query(
        "INSERT INTO agent_instances \
         (id, project_id, role_id, role_key, name, status, config, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, 'active', $6, $7, $7) \
         RETURNING id, project_id, role_id, role_key, name, status, config, created_at, updated_at",
    )
    .bind(agent_id)
    .bind(project_id)
    .bind(role.id)
    .bind(&role.key)
    .bind(&body.name)
    .bind(Json(serde_json::Value::Object(config)))
    .bind(now)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let agent = store::agent_from_row(&row)?;
    let audit = AuditRecord::new(actor.audit_actor(), AuditAction::AgentCreated)
        .with_project_id(project_id)
        .with_target_ref("agent", agent_id)
        .with_metadata(json!({
            "name": agent.name,
            "role_key": agent.role_key,
        }));
    record_audit_in_tx(&mut tx, &context, audit).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let view: AgentInstanceView = agent.to_view()?;
    json_ok(&view, Some(BASELINE_REVISION))
}

async fn update_agent(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, agent_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let agent_id = parse_path_uuid(&agent_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize(tx.as_mut(), project_id, &actor, Capability::AgentManage).await?;
    let if_match = parse_if_match(request.headers())?;
    let body: UpdateAgentRequest = read_json_body(request).await?;
    validate_body(&body)?;
    check_expected_revision(body.expected_revision, if_match, BASELINE_REVISION)?;
    if let Some(name) = body.name.as_deref()
        && name.trim().is_empty()
    {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/name",
            "required",
            "Must not be blank.",
        )]));
    }
    let Some(agent) = store::fetch_agent(tx.as_mut(), project_id, agent_id).await? else {
        return Err(ApiError::not_found());
    };
    let mut changed_fields = Vec::new();
    let mut name = agent.name.clone();
    if let Some(value) = body.name.clone() {
        name = value;
        changed_fields.push("name");
    }
    let mut role_id = agent.role_id;
    let mut role_key = agent.role_key.clone();
    if body.role_id.is_some() || body.role_key.is_some() {
        let role = resolve_agent_role(
            tx.as_mut(),
            project_id,
            body.role_id.map(atrium_contracts::ids::RoleId::as_uuid),
            body.role_key.as_deref(),
        )
        .await?;
        role_id = Some(role.id);
        role_key = Some(role.key);
        changed_fields.push("role");
    }
    let mut status = agent.status;
    if let Some(value) = body.status
        && value != agent.status
    {
        status = value;
        changed_fields.push("status");
    }
    let mut config = agent.config.clone();
    if let Some(value) = body.config.clone() {
        config = value;
        changed_fields.push("config");
    }
    let now = state.auth().now();
    let row = sqlx::query(
        "UPDATE agent_instances SET role_id = $3, role_key = $4, name = $5, status = $6, \
         config = $7, updated_at = $8 WHERE project_id = $1 AND id = $2 \
         RETURNING id, project_id, role_id, role_key, name, status, config, created_at, updated_at",
    )
    .bind(project_id)
    .bind(agent_id)
    .bind(role_id)
    .bind(&role_key)
    .bind(&name)
    .bind(agent_status_str(status))
    .bind(Json(serde_json::Value::Object(config)))
    .bind(now)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?
    .ok_or_else(ApiError::not_found)?;
    let updated = store::agent_from_row(&row)?;
    let action = if agent.status == AgentStatus::Active && status == AgentStatus::Disabled {
        AuditAction::AgentDisabled
    } else {
        AuditAction::AgentUpdated
    };
    let audit = AuditRecord::new(actor.audit_actor(), action)
        .with_project_id(project_id)
        .with_target_ref("agent", agent_id)
        .with_metadata(json!({
            "name": updated.name,
            "role_key": updated.role_key,
            "status": agent_status_str(updated.status),
            "fields": changed_fields,
        }));
    record_audit_in_tx(&mut tx, &context, audit).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let view: AgentInstanceView = updated.to_view()?;
    json_ok(&view, Some(BASELINE_REVISION))
}

pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/projects/{project_id}/agents",
            get(list_agents).post(create_agent),
        )
        .route(
            "/api/v1/projects/{project_id}/agents/{agent_id}",
            patch(update_agent),
        )
}

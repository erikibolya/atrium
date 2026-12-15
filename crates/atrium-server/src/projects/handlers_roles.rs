//! Project-scoped role definition handlers (`/api/v1/projects/{project_id}/roles`).

use atrium_contracts::common::PageQuery;
use atrium_contracts::projects::{CreateRoleRequest, RolePage, RoleView, UpdateRoleRequest};
use atrium_contracts::validation::ValidationIssue;
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use axum::routing::{get, patch};
use serde_json::json;
use sqlx::Postgres;
use sqlx::QueryBuilder;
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
    parse_query, query_validation_failed, read_json_body, validate_body, write_error,
};
use crate::projects::store;

async fn list_roles(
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
    authorize_read(&mut connection, project_id, &actor, Capability::RoleRead).await?;
    let query: PageQuery = parse_query(&request)?;
    let limit = query
        .effective_limit()
        .map_err(|issue| query_validation_failed(vec![issue]))?;
    let scope = format!("roles:v1:project={project_id}");
    let cursor = query
        .cursor
        .as_deref()
        .map(|cursor| decode_cursor(cursor, &scope))
        .transpose()?;

    let mut builder = QueryBuilder::<Postgres>::new(format!(
        "SELECT {} FROM roles r WHERE r.project_id = ",
        store::ROLE_COLUMNS
    ));
    builder
        .push_bind(project_id)
        .push(" AND r.status = 'active'");
    if let Some(cursor) = cursor {
        builder
            .push(" AND (r.created_at, r.id) < (")
            .push_bind(cursor.created_at)
            .push(", ")
            .push_bind(cursor.id)
            .push(")");
    }
    let fetch_limit = i64::from(limit) + 1;
    builder
        .push(" ORDER BY r.created_at DESC, r.id DESC LIMIT ")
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
        let role = store::role_from_row(row)?;
        last_position = Some(CursorPosition {
            created_at: role.created_at,
            id: role.id,
        });
        items.push(role.to_view()?);
    }
    let next_cursor = if has_more {
        last_position
            .map(|position| encode_cursor(&scope, position))
            .transpose()?
    } else {
        None
    };
    let page = RolePage::new(items, next_cursor);
    json_ok(&page, None)
}

async fn create_role(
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
    lock_and_authorize(tx.as_mut(), project_id, &actor, Capability::RoleManage).await?;
    let body: CreateRoleRequest = read_json_body(request).await?;
    validate_body(&body)?;
    if body.name.trim().is_empty() {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/name",
            "required",
            "Must not be blank.",
        )]));
    }
    let now = state.auth().now();
    let role_id = Uuid::now_v7();
    let description = body.description.clone().unwrap_or_default();
    let row = sqlx::query(
        "INSERT INTO roles \
         (id, project_id, key, name, description, system, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, false, 'active', $6, $6) \
         RETURNING id, project_id, key, name, description, system, created_at, updated_at",
    )
    .bind(role_id)
    .bind(project_id)
    .bind(&body.key)
    .bind(&body.name)
    .bind(&description)
    .bind(now)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| write_error(&error, "Role key already exists in this project."))?;
    let role = store::role_from_row(&row)?;
    let audit = AuditRecord::new(actor.audit_actor(), AuditAction::RoleCreated)
        .with_project_id(project_id)
        .with_target_ref("role", role_id)
        .with_metadata(json!({ "key": role.key, "name": role.name }));
    record_audit_in_tx(&mut tx, &context, audit).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let view: RoleView = role.to_view()?;
    json_ok(&view, Some(BASELINE_REVISION))
}

async fn update_role(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, role_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let role_id = parse_path_uuid(&role_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize(tx.as_mut(), project_id, &actor, Capability::RoleManage).await?;
    let if_match = parse_if_match(request.headers())?;
    let body: UpdateRoleRequest = read_json_body(request).await?;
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
    let Some(role) = store::fetch_role(tx.as_mut(), project_id, role_id).await? else {
        return Err(ApiError::not_found());
    };
    let mut changed_fields = Vec::new();
    let mut name = role.name.clone();
    if let Some(value) = body.name.clone() {
        name = value;
        changed_fields.push("name");
    }
    let mut description = role.description.clone();
    if let Some(value) = body.description.clone() {
        description = value.unwrap_or_default();
        changed_fields.push("description");
    }
    let now = state.auth().now();
    let row = sqlx::query(
        "UPDATE roles SET name = $3, description = $4, updated_at = $5 \
         WHERE project_id = $1 AND id = $2 AND status = 'active' \
         RETURNING id, project_id, key, name, description, system, created_at, updated_at",
    )
    .bind(project_id)
    .bind(role_id)
    .bind(&name)
    .bind(&description)
    .bind(now)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?
    .ok_or_else(ApiError::not_found)?;
    let updated = store::role_from_row(&row)?;
    let audit = AuditRecord::new(actor.audit_actor(), AuditAction::RoleUpdated)
        .with_project_id(project_id)
        .with_target_ref("role", role_id)
        .with_metadata(json!({
            "key": updated.key,
            "is_system": updated.system,
            "fields": changed_fields,
        }));
    record_audit_in_tx(&mut tx, &context, audit).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let view: RoleView = updated.to_view()?;
    json_ok(&view, Some(BASELINE_REVISION))
}

pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/projects/{project_id}/roles",
            get(list_roles).post(create_role),
        )
        .route(
            "/api/v1/projects/{project_id}/roles/{role_id}",
            patch(update_role),
        )
}

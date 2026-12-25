//! Project membership list/add/update/remove handlers.

use atrium_contracts::common::PageQuery;
use atrium_contracts::projects::{
    AddMembershipRequest, MembershipPage, MembershipView, ProjectRole, UpdateMembershipRequest,
};
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use axum::routing::get;
use serde_json::json;
use sqlx::Postgres;
use sqlx::QueryBuilder;

use crate::AppState;
use crate::audit::{AuditAction, AuditRecord};
use crate::auth::Principal;
use crate::auth::RequestContext;
use crate::authz::Capability;
use crate::error::{ApiError, ApiResult};
use crate::projects::access::{
    authorize_read, lock_and_authorize, project_role_str, record_audit_in_tx, require_actor,
};
use crate::projects::http::{
    CursorPosition, database_error, decode_cursor, encode_cursor, json_ok, no_content_response,
    parse_path_uuid, parse_query, query_validation_failed, read_json_body,
};
use crate::projects::store;

async fn list_memberships(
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
    authorize_read(
        &mut connection,
        project_id,
        &actor,
        Capability::MembershipRead,
    )
    .await?;
    let query: PageQuery = parse_query(&request)?;
    let limit = query
        .effective_limit()
        .map_err(|issue| query_validation_failed(vec![issue]))?;
    let scope = format!("memberships:v1:project={project_id}");
    let cursor = query
        .cursor
        .as_deref()
        .map(|cursor| decode_cursor(cursor, &scope))
        .transpose()?;

    let mut builder = QueryBuilder::<Postgres>::new(format!(
        "SELECT {} FROM project_memberships m JOIN accounts a ON a.id = m.account_id \
         WHERE m.project_id = ",
        store::MEMBERSHIP_JOINED_COLUMNS
    ));
    builder.push_bind(project_id);
    if let Some(cursor) = cursor {
        builder
            .push(" AND (m.created_at, m.account_id) < (")
            .push_bind(cursor.created_at)
            .push(", ")
            .push_bind(cursor.id)
            .push(")");
    }
    let fetch_limit = i64::from(limit) + 1;
    builder
        .push(" ORDER BY m.created_at DESC, m.account_id DESC LIMIT ")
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
        let membership = store::membership_from_joined_row(row)?;
        last_position = Some(CursorPosition {
            created_at: membership.created_at,
            id: membership.account_id,
        });
        items.push(membership.to_view()?);
    }
    let next_cursor = if has_more {
        last_position
            .map(|position| encode_cursor(&scope, position))
            .transpose()?
    } else {
        None
    };
    let page = MembershipPage::new(items, next_cursor);
    json_ok(&page, None)
}

async fn add_membership(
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
    lock_and_authorize(
        tx.as_mut(),
        project_id,
        &actor,
        Capability::MembershipManage,
    )
    .await?;
    let body: AddMembershipRequest = read_json_body(request).await?;
    let account_id = body.account_id.as_uuid();
    let Some(account) = store::fetch_account(tx.as_mut(), account_id).await? else {
        return Err(ApiError::not_found());
    };
    if store::fetch_membership_role(tx.as_mut(), project_id, account_id)
        .await?
        .is_some()
    {
        return Err(crate::projects::http::conflict_error(
            "Membership already exists.",
        ));
    }
    let now = state.auth().now();
    sqlx::query(
        "INSERT INTO project_memberships \
         (project_id, account_id, role, created_by, created_at, updated_at, task_approver_id) \
         VALUES ($1, $2, $3, $4, $5, $5, $6)",
    )
    .bind(project_id)
    .bind(account_id)
    .bind(project_role_str(body.role))
    .bind(actor.account_id)
    .bind(now)
    .bind(body.require_task_approval.then_some(actor.account_id))
    .execute(tx.as_mut())
    .await
    .map_err(|error| crate::projects::http::write_error(&error, "Membership already exists."))?;
    let membership = store::fetch_membership_with_account(tx.as_mut(), project_id, account_id)
        .await?
        .ok_or_else(ApiError::internal_error)?;
    debug_assert_eq!(
        membership.account.as_ref().map(|item| item.id),
        Some(account.id)
    );
    let audit = AuditRecord::new(actor.audit_actor(), AuditAction::MembershipAdded)
        .with_project_id(project_id)
        .with_target_ref("membership", account_id)
        .with_metadata(json!({
            "account_id": account_id,
            "role": project_role_str(membership.role),
            "task_approver_id": membership.task_approver_id,
        }));
    record_audit_in_tx(&mut tx, &context, audit).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let view: MembershipView = membership.to_view()?;
    json_ok(&view, None)
}

async fn update_membership(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, account_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let account_id = parse_path_uuid(&account_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize(
        tx.as_mut(),
        project_id,
        &actor,
        Capability::MembershipManage,
    )
    .await?;
    let body: UpdateMembershipRequest = read_json_body(request).await?;
    let Some(old_role) = store::fetch_membership_role(tx.as_mut(), project_id, account_id).await?
    else {
        return Err(ApiError::not_found());
    };
    if old_role == ProjectRole::Manager && body.role != ProjectRole::Manager {
        let remaining = store::count_managers(tx.as_mut(), project_id, Some(account_id)).await?;
        if remaining == 0 {
            return Err(crate::projects::http::conflict_error(
                "At least one project manager must remain.",
            ));
        }
    }
    let now = state.auth().now();
    let updated = sqlx::query(
        "UPDATE project_memberships SET role = $3, updated_at = $4, \
         task_approver_id = CASE WHEN $5::boolean THEN $6::uuid WHEN NOT $5 THEN NULL ELSE task_approver_id END \
         WHERE project_id = $1 AND account_id = $2",
    )
    .bind(project_id)
    .bind(account_id)
    .bind(project_role_str(body.role))
    .bind(now)
    .bind(body.require_task_approval)
    .bind(actor.account_id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if updated.rows_affected() == 0 {
        return Err(ApiError::not_found());
    }
    let membership = store::fetch_membership_with_account(tx.as_mut(), project_id, account_id)
        .await?
        .ok_or_else(ApiError::internal_error)?;
    let audit = AuditRecord::new(actor.audit_actor(), AuditAction::MembershipChanged)
        .with_project_id(project_id)
        .with_target_ref("membership", account_id)
        .with_metadata(json!({
            "account_id": account_id,
            "old_role": project_role_str(old_role),
            "new_role": project_role_str(body.role),
            "task_approver_id": membership.task_approver_id,
        }));
    record_audit_in_tx(&mut tx, &context, audit).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let view: MembershipView = membership.to_view()?;
    json_ok(&view, None)
}

async fn remove_membership(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, account_id)): Path<(String, String)>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let account_id = parse_path_uuid(&account_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize(
        tx.as_mut(),
        project_id,
        &actor,
        Capability::MembershipManage,
    )
    .await?;
    let Some(old_role) = store::fetch_membership_role(tx.as_mut(), project_id, account_id).await?
    else {
        return Err(ApiError::not_found());
    };
    if old_role == ProjectRole::Manager {
        let remaining = store::count_managers(tx.as_mut(), project_id, Some(account_id)).await?;
        if remaining == 0 {
            return Err(crate::projects::http::conflict_error(
                "At least one project manager must remain.",
            ));
        }
    }
    let deleted =
        sqlx::query("DELETE FROM project_memberships WHERE project_id = $1 AND account_id = $2")
            .bind(project_id)
            .bind(account_id)
            .execute(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
    if deleted.rows_affected() == 0 {
        return Err(ApiError::not_found());
    }
    let audit = AuditRecord::new(actor.audit_actor(), AuditAction::MembershipRemoved)
        .with_project_id(project_id)
        .with_target_ref("membership", account_id)
        .with_metadata(json!({
            "account_id": account_id,
            "role": project_role_str(old_role),
        }));
    record_audit_in_tx(&mut tx, &context, audit).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    Ok(no_content_response())
}

pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/projects/{project_id}/memberships",
            get(list_memberships).post(add_membership),
        )
        .route(
            "/api/v1/projects/{project_id}/memberships/{account_id}",
            axum::routing::patch(update_membership).delete(remove_membership),
        )
}

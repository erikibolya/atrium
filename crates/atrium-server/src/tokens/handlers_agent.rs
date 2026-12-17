//! Agent token administration handlers (`/api/v1/agent-tokens` and `/api/v1/admin/agent-tokens`).
//!
//! Creation/list/rotate/revoke are limited to global owner/admin accounts or project `manager`
//! accounts for every project in the token allowlist. Agent tokens carry only worker scopes and
//! are accepted only on `/api/v1/worker/*` routes by the policy middleware. Plaintext secrets are
//! returned once and never logged, audited or persisted in managed state.

use atrium_contracts::auth::PrincipalKind;
use atrium_contracts::common::DEFAULT_PAGE_LIMIT;
use atrium_contracts::tokens::{
    AgentTokenCreateResponse, AgentTokenListQuery, AgentTokenPage, AgentTokenRevokeResponse,
    CreateAgentTokenRequest, RotateTokenRequest,
};
use atrium_contracts::validation::ValidationIssue;
use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{delete, get, post};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::audit::{AuditAction, AuditRecord, AuditRepository};
use crate::auth::{Principal, RequestContext};
use crate::error::{ApiError, ApiResult};
use crate::tokens::access::{
    ProjectCheck, check_agent_token_projects, record_creation_denied, record_token_action_denied,
    require_token_manager, validate_token_team_allowlist,
};
use crate::tokens::http::{
    CursorPosition, audit_with_context, conflict, decode_cursor, encode_cursor, forbidden,
    internal_error, json_response, map_sqlx_error, map_store_error, map_token_generation_error,
    parse_path_uuid, parse_query, read_json_body, read_json_body_or_default, validate_contract,
    validation_failed,
};
use crate::tokens::model::{NewAgentToken, datetime_from_timestamp};
use crate::tokens::repository::TokenRepository;
use crate::tokens::secret::{TokenKind, generate_token};

/// Returns the agent token administration router merged by the tokens module.
pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/agent-tokens",
            get(list_agent_tokens).post(create_agent_token),
        )
        .route(
            "/api/v1/agent-tokens/{token_id}/rotate",
            post(rotate_agent_token),
        )
        .route(
            "/api/v1/agent-tokens/{token_id}",
            delete(revoke_agent_token),
        )
        // Prompt/legacy alias paths under /api/v1/admin/agent-tokens.
        .route(
            "/api/v1/admin/agent-tokens",
            get(list_agent_tokens).post(create_agent_token),
        )
        .route(
            "/api/v1/admin/agent-tokens/{token_id}/rotate",
            post(rotate_agent_token),
        )
        .route(
            "/api/v1/admin/agent-tokens/{token_id}",
            delete(revoke_agent_token),
        )
}

fn ensure_name_not_blank(name: &str) -> ApiResult<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(validation_failed(vec![ValidationIssue::body(
            "/name",
            "required",
            "Must not be empty.",
        )]));
    }
    Ok(trimmed.to_owned())
}

#[allow(clippy::too_many_lines)]
async fn create_agent_token(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    request: axum::extract::Request,
) -> ApiResult<Response> {
    let actor = require_token_manager(&principal, true)?;
    let body: CreateAgentTokenRequest = read_json_body(request).await?;
    validate_contract(&body)?;
    let name = ensure_name_not_blank(&body.name)?;
    let project_ids: Vec<Uuid> = body.project_ids.iter().map(|id| id.as_uuid()).collect();
    let team_ids: Vec<Uuid> = body.team_ids.iter().map(|id| id.as_uuid()).collect();
    let expires_at = body.expires_at.map(datetime_from_timestamp).transpose()?;
    // The P1-01 baseline `agent_tokens` table has no `worker_id` column. The request field is
    // accepted for forward compatibility but binding persists only once a later migration adds it.

    if actor.principal.kind == PrincipalKind::Pat {
        let parent_projects: Vec<Uuid> = actor
            .principal
            .project_ids
            .iter()
            .map(|id| id.as_uuid())
            .collect();
        if project_ids
            .iter()
            .any(|project_id| !parent_projects.contains(project_id))
        {
            record_creation_denied(
                &state,
                &actor,
                &context,
                "agent_token",
                "project_not_allowed",
                &project_ids,
            )
            .await?;
            return Err(ApiError::not_found());
        }
    }

    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let project_check = check_agent_token_projects(&mut connection, &actor, &project_ids).await;
    if matches!(project_check, Ok(ProjectCheck::Allowed)) {
        validate_token_team_allowlist(&mut connection, &project_ids, &team_ids).await?;
    }
    drop(connection);
    match project_check {
        Ok(ProjectCheck::Allowed) => {}
        Ok(ProjectCheck::NotVisible) => {
            record_creation_denied(
                &state,
                &actor,
                &context,
                "agent_token",
                "project_not_visible",
                &project_ids,
            )
            .await?;
            return Err(ApiError::not_found());
        }
        Ok(ProjectCheck::Forbidden) => {
            record_creation_denied(
                &state,
                &actor,
                &context,
                "agent_token",
                "forbidden",
                &project_ids,
            )
            .await?;
            return Err(forbidden(
                "Agent token administration requires global admin or project manager access.",
            ));
        }
        Err(error) => return Err(error),
    }

    let generated =
        generate_token(TokenKind::Agent).map_err(|error| map_token_generation_error(&error))?;
    let now = state.auth().now();
    let new_token = NewAgentToken {
        id: Uuid::now_v7(),
        name,
        token_hash: generated.token_hash.clone(),
        token_prefix: generated.token_prefix.clone(),
        scopes: body.scopes.clone(),
        expires_at,
        project_ids: project_ids.clone(),
        team_ids: team_ids.clone(),
        created_by: actor.account_id,
        created_at: now,
    };

    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let record = TokenRepository::create_agent_token_in_tx(&mut tx, &new_token)
        .await
        .map_err(|error| map_store_error(&error))?;
    let scope_strings: Vec<String> = record.scopes.iter().map(ToString::to_string).collect();
    let project_id_strings: Vec<String> = record.project_ids.iter().map(Uuid::to_string).collect();
    let audit = AuditRecord::new(actor.audit_actor(), AuditAction::TokenCreated)
        .with_target_ref("token", record.id)
        .with_metadata(json!({
            "kind": "agent_token",
            "name": record.name,
            "token_id": record.id.to_string(),
            "token_prefix": record.token_prefix,
            "scopes": scope_strings,
            "project_ids": project_id_strings,
            "created_by": record.created_by.to_string(),
            "expires_at": body.expires_at.map(|timestamp| timestamp.to_string()),
        }));
    let audit = audit_with_context(audit, &context);
    AuditRepository::record_in_tx(&mut tx, &audit)
        .await
        .map_err(|error| internal_error("token audit write failed", &error))?;
    tx.commit().await.map_err(|error| map_sqlx_error(&error))?;

    let response = AgentTokenCreateResponse {
        token: generated.token,
        agent_token: record.to_view()?,
    };
    Ok(json_response(StatusCode::OK, &response))
}

async fn list_agent_tokens(
    State(state): State<AppState>,
    principal: Principal,
    request: axum::extract::Request,
) -> ApiResult<Response> {
    let actor = require_token_manager(&principal, false)?;
    let query: AgentTokenListQuery = parse_query(&request)?;
    validate_contract(&query)?;
    let limit = query.limit.unwrap_or(DEFAULT_PAGE_LIMIT);
    let include_revoked = query.include_revoked.unwrap_or(false);
    let manager_filter = if actor.is_global_admin() {
        None
    } else {
        Some(actor.account_id)
    };
    let scope = format!(
        "agent_tokens:v1:include_revoked={include_revoked}:all={}",
        actor.is_global_admin()
    );
    let cursor = query
        .cursor
        .as_deref()
        .map(|raw| decode_cursor(raw, &scope))
        .transpose()?
        .map(|position| (position.created_at, position.id));
    let repository = TokenRepository::new(state.pool().clone());
    let (records, has_more) = repository
        .list_agent_tokens(include_revoked, cursor, limit, manager_filter)
        .await
        .map_err(|error| map_store_error(&error))?;
    let mut items = Vec::with_capacity(records.len());
    for record in &records {
        items.push(record.to_view()?);
    }
    let next_cursor = if has_more {
        records
            .last()
            .map(|record| {
                encode_cursor(
                    &scope,
                    CursorPosition {
                        created_at: record.created_at,
                        id: record.id,
                    },
                )
            })
            .transpose()?
    } else {
        None
    };
    let page = AgentTokenPage::new(items, next_cursor);
    Ok(json_response(StatusCode::OK, &page))
}

async fn authorize_existing_token(
    state: &AppState,
    actor: &crate::tokens::access::TokenActor<'_>,
    project_ids: &[Uuid],
    action: AuditAction,
    token_id: Uuid,
    context: &RequestContext,
) -> ApiResult<()> {
    if actor.principal.kind == PrincipalKind::Pat {
        let parent_projects: Vec<Uuid> = actor
            .principal
            .project_ids
            .iter()
            .map(|id| id.as_uuid())
            .collect();
        if project_ids
            .iter()
            .any(|project_id| !parent_projects.contains(project_id))
        {
            record_token_action_denied(
                state,
                actor,
                context,
                action,
                "agent_token",
                token_id,
                "project_not_allowed",
            )
            .await?;
            return Err(ApiError::not_found());
        }
    }
    if actor.is_global_admin() {
        return Ok(());
    }
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let project_check = check_agent_token_projects(&mut connection, actor, project_ids).await;
    drop(connection);
    match project_check {
        Ok(ProjectCheck::Allowed) => Ok(()),
        Ok(ProjectCheck::NotVisible) => {
            record_token_action_denied(
                state,
                actor,
                context,
                action,
                "agent_token",
                token_id,
                "not_token_admin",
            )
            .await?;
            Err(ApiError::not_found())
        }
        Ok(ProjectCheck::Forbidden) => {
            record_token_action_denied(
                state,
                actor,
                context,
                action,
                "agent_token",
                token_id,
                "not_token_admin",
            )
            .await?;
            Err(forbidden(
                "Agent token administration requires global admin or project manager access.",
            ))
        }
        Err(error) => Err(error),
    }
}

#[allow(clippy::too_many_lines)]
async fn rotate_agent_token(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(token_id): Path<String>,
    request: axum::extract::Request,
) -> ApiResult<Response> {
    let actor = require_token_manager(&principal, true)?;
    let agent_token_id = parse_path_uuid(&token_id)?;
    let _body: RotateTokenRequest = read_json_body_or_default(request).await?;
    let generated =
        generate_token(TokenKind::Agent).map_err(|error| map_token_generation_error(&error))?;
    let now = state.auth().now();
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let Some(existing) = TokenRepository::lock_agent_token_in_tx(&mut tx, agent_token_id)
        .await
        .map_err(|error| map_store_error(&error))?
    else {
        return Err(ApiError::not_found());
    };
    if existing.revoked_at.is_some() {
        return Err(conflict("Token has been revoked."));
    }
    let project_ids = existing.project_ids.clone();
    drop(tx);
    authorize_existing_token(
        &state,
        &actor,
        &project_ids,
        AuditAction::TokenRotated,
        agent_token_id,
        &context,
    )
    .await?;

    // Re-lock in a fresh transaction after authorization so the rotation remains atomic.
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let Some(existing) = TokenRepository::lock_agent_token_in_tx(&mut tx, agent_token_id)
        .await
        .map_err(|error| map_store_error(&error))?
    else {
        return Err(ApiError::not_found());
    };
    if existing.revoked_at.is_some() {
        return Err(conflict("Token has been revoked."));
    }
    let previous_prefix = existing.token_prefix.clone();
    let updated = TokenRepository::replace_agent_token_secret_in_tx(
        &mut tx,
        agent_token_id,
        &generated.token_hash,
        &generated.token_prefix,
        now,
    )
    .await
    .map_err(|error| map_store_error(&error))?;
    let audit = AuditRecord::new(actor.audit_actor(), AuditAction::TokenRotated)
        .with_target_ref("token", agent_token_id)
        .with_metadata(json!({
            "kind": "agent_token",
            "name": updated.name,
            "token_id": agent_token_id.to_string(),
            "token_prefix": generated.token_prefix,
            "previous_prefix": previous_prefix,
        }));
    let audit = audit_with_context(audit, &context);
    AuditRepository::record_in_tx(&mut tx, &audit)
        .await
        .map_err(|error| internal_error("token audit write failed", &error))?;
    tx.commit().await.map_err(|error| map_sqlx_error(&error))?;

    let response = AgentTokenCreateResponse {
        token: generated.token,
        agent_token: updated.to_view()?,
    };
    Ok(json_response(StatusCode::OK, &response))
}

#[allow(clippy::too_many_lines)]
async fn revoke_agent_token(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(token_id): Path<String>,
) -> ApiResult<Response> {
    let actor = require_token_manager(&principal, true)?;
    let agent_token_id = parse_path_uuid(&token_id)?;

    let mut probe_tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let Some(existing) = TokenRepository::lock_agent_token_in_tx(&mut probe_tx, agent_token_id)
        .await
        .map_err(|error| map_store_error(&error))?
    else {
        return Err(ApiError::not_found());
    };
    let project_ids = existing.project_ids.clone();
    drop(probe_tx);
    authorize_existing_token(
        &state,
        &actor,
        &project_ids,
        AuditAction::TokenRevoked,
        agent_token_id,
        &context,
    )
    .await?;

    let now = state.auth().now();
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let Some(existing) = TokenRepository::lock_agent_token_in_tx(&mut tx, agent_token_id)
        .await
        .map_err(|error| map_store_error(&error))?
    else {
        return Err(ApiError::not_found());
    };
    let record = if existing.revoked_at.is_some() {
        existing
    } else {
        let revoked = TokenRepository::revoke_agent_token_in_tx(&mut tx, agent_token_id, now)
            .await
            .map_err(|error| map_store_error(&error))?;
        let audit = AuditRecord::new(actor.audit_actor(), AuditAction::TokenRevoked)
            .with_target_ref("token", agent_token_id)
            .with_metadata(json!({
                "kind": "agent_token",
                "name": revoked.name,
                "token_id": agent_token_id.to_string(),
                "token_prefix": revoked.token_prefix,
            }));
        let audit = audit_with_context(audit, &context);
        AuditRepository::record_in_tx(&mut tx, &audit)
            .await
            .map_err(|error| internal_error("token audit write failed", &error))?;
        revoked
    };
    tx.commit().await.map_err(|error| map_sqlx_error(&error))?;
    let response = AgentTokenRevokeResponse {
        agent_token: record.to_view()?,
    };
    Ok(json_response(StatusCode::OK, &response))
}

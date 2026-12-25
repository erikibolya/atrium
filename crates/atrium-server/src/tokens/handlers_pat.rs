//! Personal access token self-service handlers (`/api/v1/tokens` and `/api/v1/me/tokens`).
//!
//! Plaintext PAT secrets are returned only in create/rotate responses and are never logged,
//! audited or persisted in managed state; storage keeps only the SHA-256 hash and display prefix.
//! Mutations are transactional with their `token.created`/`token.rotated`/`token.revoked` audit
//! rows. Revocation is idempotent and rotation replaces the stored hash atomically.

use atrium_contracts::auth::PrincipalKind;
use atrium_contracts::common::DEFAULT_PAGE_LIMIT;
use atrium_contracts::tokens::{
    CreateTokenRequest, PatCreateResponse, PatListQuery, PatPage, PatRevokeResponse,
    RotateTokenRequest,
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
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::tokens::access::{
    TokenActor, ensure_projects_visible, record_creation_denied, require_token_manager,
    validate_token_team_allowlist,
};
use crate::tokens::http::{
    CursorPosition, audit_with_context, conflict, decode_cursor, encode_cursor, forbidden,
    internal_error, json_response, map_sqlx_error, map_store_error, map_token_generation_error,
    parse_path_uuid, parse_query, read_json_body, read_json_body_or_default, validate_contract,
    validation_failed,
};
use crate::tokens::model::{NewPat, datetime_from_timestamp};
use crate::tokens::repository::TokenRepository;
use crate::tokens::scopes::scopes_satisfy;
use crate::tokens::secret::{TokenKind, generate_token};

/// Returns the PAT self-service router merged by the tokens module.
pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/tokens", get(list_pats).post(create_pat))
        .route("/api/v1/tokens/{token_id}/rotate", post(rotate_pat))
        .route("/api/v1/tokens/{token_id}", delete(revoke_pat))
        // Prompt/legacy alias paths under /api/v1/me/tokens.
        .route("/api/v1/me/tokens", get(list_pats).post(create_pat))
        .route("/api/v1/me/tokens/{token_id}/rotate", post(rotate_pat))
        .route("/api/v1/me/tokens/{token_id}", delete(revoke_pat))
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
async fn create_pat(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    request: axum::extract::Request,
) -> ApiResult<Response> {
    let actor = require_token_manager(&principal, true)?;
    let body: CreateTokenRequest = read_json_body(request).await?;
    validate_contract(&body)?;
    let name = ensure_name_not_blank(&body.name)?;
    let project_ids: Vec<Uuid> = body.project_ids.iter().map(|id| id.as_uuid()).collect();
    let team_ids: Vec<Uuid> = body.team_ids.iter().map(|id| id.as_uuid()).collect();
    let expires_at = body.expires_at.map(datetime_from_timestamp).transpose()?;
    if body
        .scopes
        .iter()
        .any(|scope| scope.as_str() == "acceptance:verify")
        && (actor.global_role != atrium_contracts::auth::GlobalRole::Owner
            || actor.principal.kind != PrincipalKind::Session
            || body.scopes.len() != 1
            || project_ids.len() != 1
            || body.read_only == Some(true))
    {
        record_creation_denied(
            &state,
            &actor,
            &context,
            "pat",
            "forbidden_scope",
            &project_ids,
        )
        .await?;
        return Err(forbidden(
            "A verifier requires an interactive owner, one project and only acceptance:verify.",
        ));
    }

    if !actor.is_global_admin()
        && body
            .scopes
            .iter()
            .any(|scope| matches!(scope.resource(), "ops" | "audit"))
    {
        record_creation_denied(
            &state,
            &actor,
            &context,
            "pat",
            "forbidden_scope",
            &project_ids,
        )
        .await?;
        return Err(forbidden(
            "Administrator scopes require a global owner or admin account.",
        ));
    }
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
                "pat",
                "project_not_allowed",
                &project_ids,
            )
            .await?;
            return Err(ApiError::not_found());
        }
        if !body
            .scopes
            .iter()
            .all(|scope| scopes_satisfy(&actor.principal.scopes, scope.as_str()))
        {
            record_creation_denied(
                &state,
                &actor,
                &context,
                "pat",
                "scope_exceeds_parent",
                &project_ids,
            )
            .await?;
            return Err(crate::tokens::http::insufficient_scope(
                "Token scopes cannot exceed the authenticating token.",
            ));
        }
    }

    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let visibility = ensure_projects_visible(&mut connection, &actor, &project_ids).await;
    if visibility.is_ok() {
        validate_token_team_allowlist(&mut connection, &project_ids, &team_ids).await?;
    }
    drop(connection);
    if let Err(error) = visibility {
        if error.code() == ErrorCode::NotFound {
            record_creation_denied(
                &state,
                &actor,
                &context,
                "pat",
                "project_not_visible",
                &project_ids,
            )
            .await?;
        }
        return Err(error);
    }

    let generated =
        generate_token(TokenKind::Pat).map_err(|error| map_token_generation_error(&error))?;
    let now = state.auth().now();
    let new_pat = NewPat {
        id: Uuid::now_v7(),
        account_id: actor.account_id,
        name,
        token_hash: generated.token_hash.clone(),
        token_prefix: generated.token_prefix.clone(),
        scopes: body.scopes.clone(),
        read_only: body.read_only.unwrap_or(false),
        expires_at,
        project_ids: project_ids.clone(),
        team_ids: team_ids.clone(),
        created_at: now,
    };

    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let record = TokenRepository::create_pat_in_tx(&mut tx, &new_pat)
        .await
        .map_err(|error| map_store_error(&error))?;
    let scope_strings: Vec<String> = record.scopes.iter().map(ToString::to_string).collect();
    let project_id_strings: Vec<String> = record.project_ids.iter().map(Uuid::to_string).collect();
    let audit = AuditRecord::new(actor.audit_actor(), AuditAction::TokenCreated)
        .with_target_ref("token", record.id)
        .with_metadata(json!({
            "kind": "pat",
            "name": record.name,
            "token_id": record.id.to_string(),
            "token_prefix": record.token_prefix,
            "scopes": scope_strings,
            "project_ids": project_id_strings,
            "read_only": record.read_only,
            "expires_at": body.expires_at.map(|timestamp| timestamp.to_string()),
        }));
    let audit = audit_with_context(audit, &context);
    AuditRepository::record_in_tx(&mut tx, &audit)
        .await
        .map_err(|error| internal_error("token audit write failed", &error))?;
    tx.commit().await.map_err(|error| map_sqlx_error(&error))?;

    let response = PatCreateResponse {
        token: generated.token,
        pat: record.to_view()?,
    };
    Ok(json_response(StatusCode::OK, &response))
}

async fn list_pats(
    State(state): State<AppState>,
    principal: Principal,
    request: axum::extract::Request,
) -> ApiResult<Response> {
    let actor: TokenActor<'_> = require_token_manager(&principal, false)?;
    let query: PatListQuery = parse_query(&request)?;
    validate_contract(&query)?;
    let limit = query.limit.unwrap_or(DEFAULT_PAGE_LIMIT);
    let include_revoked = query.include_revoked.unwrap_or(false);
    let scope = format!("pat:v1:include_revoked={include_revoked}");
    let cursor = query
        .cursor
        .as_deref()
        .map(|raw| decode_cursor(raw, &scope))
        .transpose()?
        .map(|position| (position.created_at, position.id));
    let repository = TokenRepository::new(state.pool().clone());
    let (records, has_more) = repository
        .list_pats_for_account(actor.account_id, include_revoked, cursor, limit)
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
    let page = PatPage::new(items, next_cursor);
    Ok(json_response(StatusCode::OK, &page))
}

#[allow(clippy::too_many_lines)]
async fn rotate_pat(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(token_id): Path<String>,
    request: axum::extract::Request,
) -> ApiResult<Response> {
    let actor = require_token_manager(&principal, true)?;
    let pat_id = parse_path_uuid(&token_id)?;
    let _body: RotateTokenRequest = read_json_body_or_default(request).await?;
    let generated =
        generate_token(TokenKind::Pat).map_err(|error| map_token_generation_error(&error))?;
    let now = state.auth().now();
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let Some(existing) =
        TokenRepository::lock_pat_for_account_in_tx(&mut tx, pat_id, actor.account_id)
            .await
            .map_err(|error| map_store_error(&error))?
    else {
        return Err(ApiError::not_found());
    };
    if existing
        .scopes
        .iter()
        .any(|scope| scope.as_str() == "acceptance:verify")
        && (actor.principal.kind != PrincipalKind::Session
            || actor.global_role != atrium_contracts::auth::GlobalRole::Owner)
    {
        return Err(forbidden(
            "Only an interactive owner can rotate verifier credentials.",
        ));
    }
    if existing.revoked_at.is_some() {
        return Err(conflict("Token has been revoked."));
    }
    let previous_prefix = existing.token_prefix;
    let updated = TokenRepository::replace_pat_secret_in_tx(
        &mut tx,
        pat_id,
        &generated.token_hash,
        &generated.token_prefix,
        now,
    )
    .await
    .map_err(|error| map_store_error(&error))?;
    let audit = AuditRecord::new(actor.audit_actor(), AuditAction::TokenRotated)
        .with_target_ref("token", pat_id)
        .with_metadata(json!({
            "kind": "pat",
            "name": updated.name,
            "token_id": pat_id.to_string(),
            "token_prefix": generated.token_prefix,
            "previous_prefix": previous_prefix,
        }));
    let audit = audit_with_context(audit, &context);
    AuditRepository::record_in_tx(&mut tx, &audit)
        .await
        .map_err(|error| internal_error("token audit write failed", &error))?;
    tx.commit().await.map_err(|error| map_sqlx_error(&error))?;

    let response = PatCreateResponse {
        token: generated.token,
        pat: updated.to_view()?,
    };
    Ok(json_response(StatusCode::OK, &response))
}

#[allow(clippy::too_many_lines)]
async fn revoke_pat(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(token_id): Path<String>,
) -> ApiResult<Response> {
    let actor = require_token_manager(&principal, true)?;
    let pat_id = parse_path_uuid(&token_id)?;
    let now = state.auth().now();
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let Some(existing) =
        TokenRepository::lock_pat_for_account_in_tx(&mut tx, pat_id, actor.account_id)
            .await
            .map_err(|error| map_store_error(&error))?
    else {
        return Err(ApiError::not_found());
    };
    let record = if existing.revoked_at.is_some() {
        existing
    } else {
        let revoked = TokenRepository::revoke_pat_in_tx(&mut tx, pat_id, now)
            .await
            .map_err(|error| map_store_error(&error))?;
        let audit = AuditRecord::new(actor.audit_actor(), AuditAction::TokenRevoked)
            .with_target_ref("token", pat_id)
            .with_metadata(json!({
                "kind": "pat",
                "name": revoked.name,
                "token_id": pat_id.to_string(),
                "token_prefix": revoked.token_prefix,
            }));
        let audit = audit_with_context(audit, &context);
        AuditRepository::record_in_tx(&mut tx, &audit)
            .await
            .map_err(|error| internal_error("token audit write failed", &error))?;
        revoked
    };
    tx.commit().await.map_err(|error| map_sqlx_error(&error))?;
    let response = PatRevokeResponse {
        pat: record.to_view()?,
    };
    Ok(json_response(StatusCode::OK, &response))
}

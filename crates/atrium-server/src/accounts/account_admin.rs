//! Account administration HTTP handlers (`/api/v1/accounts`).
//!
//! Implements listing/filtering with opaque keyset pagination, reading, creating active accounts
//! and patching display name/global role/status with owner rules and last-active-owner/self-lockout
//! protections. Every mutation and audit row commits or rolls back together.

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::Response;
use serde_json::json;
use uuid::Uuid;

use atrium_contracts::auth::{
    AccountListQuery, AccountPage, AccountStatus, AccountView, CreateAccountRequest, GlobalRole,
    UpdateAccountRequest,
};
use atrium_contracts::validation::Validate;
use sqlx::{Postgres, QueryBuilder};

use crate::AppState;
use crate::audit::{AuditAction, AuditActor, AuditRecord};
use crate::auth::{Principal, RequestContext, SessionRepository};
use crate::error::{ApiError, ApiResult, ErrorCode};

use super::authz::require_admin;
use super::cursor::{decode_cursor, encode_cursor};
use super::http::{
    ApiJson, ApiQuery, account_json_response, audit_with_context, conflict, constraint_name,
    forbidden, json_response, map_password_error, map_sqlx_error, normalize_display_name,
    normalize_email, validate_contract, validate_password, validation_failed,
};
use super::model::{ACCOUNT_REVISION, AccountRow, account_status_str, global_role_str};

fn parse_id(raw: &str) -> ApiResult<Uuid> {
    Uuid::parse_str(raw.trim()).map_err(|_| ApiError::not_found())
}

fn revision_conflict(current: u64) -> ApiError {
    ApiError::new(
        ErrorCode::RevisionConflict,
        "Resource revision does not match.",
    )
    .with_details(json!({ "revision": current }))
}

fn check_account_preconditions(headers: &HeaderMap, expected: Option<u64>) -> ApiResult<()> {
    if let Some(expected) = expected
        && expected != ACCOUNT_REVISION
    {
        return Err(revision_conflict(ACCOUNT_REVISION));
    }
    if let Some(raw) = headers.get(header::IF_MATCH) {
        let text = raw
            .to_str()
            .map_err(|_| revision_conflict(ACCOUNT_REVISION))?
            .trim();
        let value = text.strip_prefix("W/").unwrap_or(text).trim_matches('"');
        let parsed = value
            .parse::<u64>()
            .map_err(|_| revision_conflict(ACCOUNT_REVISION))?;
        if parsed != ACCOUNT_REVISION {
            return Err(revision_conflict(ACCOUNT_REVISION));
        }
    }
    Ok(())
}

fn accounts_scope(
    status: Option<AccountStatus>,
    role: Option<GlobalRole>,
    q: Option<&str>,
) -> String {
    format!("accounts|status={status:?}|role={role:?}|q={q:?}")
}

/// Lists accounts with optional status/role/search filters and keyset pagination.
async fn list_accounts(
    State(state): State<AppState>,
    principal: Principal,
    ApiQuery(query): ApiQuery<AccountListQuery>,
) -> ApiResult<Response> {
    let _actor = require_admin(&principal, false)?;
    validate_contract(&query)?;
    let auth = state.auth();
    let limit = query
        .limit
        .unwrap_or(atrium_contracts::common::DEFAULT_PAGE_LIMIT);
    let q_search = query
        .q
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_ascii_lowercase);
    let scope = accounts_scope(query.status, query.global_role, q_search.as_deref());
    let cursor = query
        .cursor
        .as_deref()
        .map(|raw| decode_cursor("accounts", &scope, raw))
        .transpose()?;

    let mut builder = QueryBuilder::<Postgres>::new(
        "SELECT id, email, display_name, global_role, status, created_at, updated_at          FROM accounts WHERE TRUE",
    );
    if let Some(status) = query.status {
        builder
            .push(" AND status = ")
            .push_bind(account_status_str(status));
    }
    if let Some(role) = query.global_role {
        builder
            .push(" AND global_role = ")
            .push_bind(global_role_str(role));
    }
    if let Some(search) = q_search.as_deref() {
        builder
            .push(" AND (strpos(lower(email), ")
            .push_bind(search.to_owned())
            .push(") > 0 OR strpos(lower(display_name), ")
            .push_bind(search.to_owned())
            .push(") > 0)");
    }
    if let Some(position) = cursor {
        builder
            .push(" AND (created_at, id) < (")
            .push_bind(position.created_at)
            .push(", ")
            .push_bind(position.id)
            .push(")");
    }
    builder
        .push(" ORDER BY created_at DESC, id DESC LIMIT ")
        .push_bind(i64::from(limit) + 1);

    let mut connection = auth
        .pool()
        .acquire()
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let rows = builder
        .build()
        .fetch_all(&mut *connection)
        .await
        .map_err(|error| map_sqlx_error(&error))?;

    let limit_usize = usize::try_from(limit).map_err(|_| ApiError::internal_error())?;
    let has_more = rows.len() > limit_usize;
    let mut accounts = Vec::with_capacity(rows.len().min(limit_usize));
    for row in rows.iter().take(limit_usize) {
        accounts.push(AccountRow::from_row(row)?);
    }
    let next_cursor = if has_more {
        accounts
            .last()
            .map(|last| encode_cursor("accounts", &scope, last.created_at, last.id))
            .transpose()?
    } else {
        None
    };
    let items = accounts
        .iter()
        .map(AccountRow::to_view)
        .collect::<ApiResult<Vec<AccountView>>>()?;
    let page = AccountPage::new(items, next_cursor);
    Ok(json_response(StatusCode::OK, &page))
}

/// Creates an active account directly with an initial password.
async fn create_account(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    ApiJson(request): ApiJson<CreateAccountRequest>,
) -> ApiResult<Response> {
    let actor = require_admin(&principal, true)?;
    let role = request.global_role.unwrap_or(GlobalRole::Member);
    if role == GlobalRole::Owner {
        return Err(forbidden(
            "The owner role can only be created through bootstrap.",
        ));
    }
    if role == GlobalRole::Admin && !actor.is_owner() {
        return Err(forbidden("Only owners can create administrator accounts."));
    }

    let auth = state.auth();
    let mut issues = request.validation_issues();
    let display_name = match normalize_display_name(&request.display_name) {
        Ok(value) => value,
        Err(issue) => {
            issues.push(issue);
            String::new()
        }
    };
    if let Some(issue) = validate_password(auth.password_policy(), &request.password, "/password") {
        issues.push(issue);
    }
    if !issues.is_empty() {
        return Err(validation_failed(issues));
    }
    let email = normalize_email(&request.email);
    let password_hash = auth
        .password_hasher()
        .hash(&request.password)
        .map_err(map_password_error)?;
    let now = auth.now();
    let account_id = Uuid::now_v7();

    let mut tx = auth
        .pool()
        .begin()
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let email_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM accounts WHERE lower(email) = $1)")
            .bind(&email)
            .fetch_one(tx.as_mut())
            .await
            .map_err(|error| map_sqlx_error(&error))?;
    if email_exists {
        return Err(conflict("An account with this email already exists."));
    }
    let insert_sql = "INSERT INTO accounts (id, email, display_name, password_hash, \
                      global_role, status, created_at, updated_at) \
                      VALUES ($1, $2, $3, $4, $5, 'active', $6, $6) \
                      RETURNING id, email, display_name, global_role, status, created_at, \
                      updated_at";
    let insert = sqlx::query(insert_sql)
        .bind(account_id)
        .bind(&email)
        .bind(&display_name)
        .bind(&password_hash)
        .bind(global_role_str(role))
        .bind(now)
        .fetch_one(tx.as_mut())
        .await;
    let row = match insert {
        Ok(row) => row,
        Err(error) => {
            return match constraint_name(&error).as_deref() {
                Some("accounts_email_lower_key") => {
                    Err(conflict("An account with this email already exists."))
                }
                Some("accounts_single_active_owner_key") => {
                    Err(conflict("An active owner already exists."))
                }
                _ => Err(map_sqlx_error(&error)),
            };
        }
    };
    let account = AccountRow::from_row(&row)?;
    let audit = AuditRecord::new(
        AuditActor::user(actor.account_id),
        AuditAction::AccountCreated,
    )
    .with_target_ref("account", account.id)
    .with_metadata(json!({
        "global_role": global_role_str(account.global_role),
        "status": account_status_str(account.status),
    }));
    let audit = audit_with_context(audit, &context);
    auth.record_audit_in_tx(&mut tx, &audit).await?;
    tx.commit().await.map_err(|error| map_sqlx_error(&error))?;

    let view = account.to_view()?;
    account_json_response(StatusCode::OK, &view, ACCOUNT_REVISION)
}

/// Returns one account by id.
async fn get_account(
    State(state): State<AppState>,
    principal: Principal,
    Path(account_id): Path<String>,
) -> ApiResult<Response> {
    let _actor = require_admin(&principal, false)?;
    let account_id = parse_id(&account_id)?;
    let row = sqlx::query(
        "SELECT id, email, display_name, global_role, status, created_at, updated_at          FROM accounts WHERE id = $1",
    )
    .bind(account_id)
        .fetch_optional(state.auth().pool())
        .await
        .map_err(|error| map_sqlx_error(&error))?
        .ok_or_else(ApiError::not_found)?;
    let account = AccountRow::from_row(&row)?;
    let view = account.to_view()?;
    account_json_response(StatusCode::OK, &view, ACCOUNT_REVISION)
}

/// Updates display name, global role and/or status of an account.
#[allow(clippy::too_many_lines)]
async fn update_account(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(account_id): Path<String>,
    headers: HeaderMap,
    ApiJson(request): ApiJson<UpdateAccountRequest>,
) -> ApiResult<Response> {
    let actor = require_admin(&principal, true)?;
    let account_id = parse_id(&account_id)?;
    let auth = state.auth();

    let mut issues = request.validation_issues();
    let display_name = match request.display_name.as_deref() {
        Some(raw) => match normalize_display_name(raw) {
            Ok(value) => Some(value),
            Err(issue) => {
                issues.push(issue);
                None
            }
        },
        None => None,
    };
    if !issues.is_empty() {
        return Err(validation_failed(issues));
    }
    check_account_preconditions(&headers, request.expected_revision)?;

    let now = auth.now();
    let mut tx = auth
        .pool()
        .begin()
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let row = sqlx::query(
        "SELECT id, email, display_name, global_role, status, created_at, updated_at          FROM accounts WHERE id = $1 FOR UPDATE",
    )
    .bind(account_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| map_sqlx_error(&error))?
        .ok_or_else(ApiError::not_found)?;
    let target = AccountRow::from_row(&row)?;

    if !actor.is_owner() {
        if !matches!(target.global_role, GlobalRole::Member) {
            return Err(forbidden("Only owners can manage administrator accounts."));
        }
        if request.global_role.is_some() {
            return Err(forbidden("Only owners can change global roles."));
        }
    }

    let new_display_name = display_name.unwrap_or_else(|| target.display_name.clone());
    let new_role = request.global_role.unwrap_or(target.global_role);
    let new_status = request.status.unwrap_or(target.status);
    let display_changed = request.display_name.is_some() && new_display_name != target.display_name;
    let role_changed = new_role != target.global_role;
    let status_changed = new_status != target.status;

    if status_changed && new_status == AccountStatus::Disabled && target.id == actor.account_id {
        return Err(conflict("You cannot disable your own account."));
    }
    if target.global_role == GlobalRole::Owner
        && target.status == AccountStatus::Active
        && (new_role != GlobalRole::Owner || new_status != AccountStatus::Active)
    {
        return Err(conflict("Cannot remove or disable the last active owner."));
    }
    if role_changed && new_role == GlobalRole::Owner {
        return Err(conflict(
            "The owner role can only be created through bootstrap.",
        ));
    }

    let update = sqlx::query(
        "UPDATE accounts SET display_name = $2, global_role = $3, status = $4, updated_at = $5 \
         WHERE id = $1 RETURNING id, email, display_name, global_role, status, created_at, \
         updated_at",
    )
    .bind(target.id)
    .bind(&new_display_name)
    .bind(global_role_str(new_role))
    .bind(account_status_str(new_status))
    .bind(now)
    .fetch_one(tx.as_mut())
    .await;
    let updated_row = match update {
        Ok(row) => row,
        Err(error) => {
            return match constraint_name(&error).as_deref() {
                Some("accounts_single_active_owner_key") => {
                    Err(conflict("An active owner already exists."))
                }
                _ => Err(map_sqlx_error(&error)),
            };
        }
    };
    let updated = AccountRow::from_row(&updated_row)?;

    let mut revoked_sessions = 0_u64;
    let mut revoked_password_resets = 0_u64;
    if status_changed && new_status == AccountStatus::Disabled {
        revoked_sessions = SessionRepository::revoke_all_for_account_in_tx(&mut tx, target.id, now)
            .await
            .map_err(|_| ApiError::internal_error())?;
        let result = sqlx::query(
            "UPDATE password_resets SET revoked_at = $2, updated_at = $2 \
             WHERE account_id = $1 AND used_at IS NULL AND revoked_at IS NULL",
        )
        .bind(target.id)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(|error| map_sqlx_error(&error))?;
        revoked_password_resets = result.rows_affected();
    } else if role_changed {
        revoked_sessions = SessionRepository::revoke_all_for_account_in_tx(&mut tx, target.id, now)
            .await
            .map_err(|_| ApiError::internal_error())?;
    }

    if status_changed {
        let action = if new_status == AccountStatus::Disabled {
            AuditAction::AccountDisabled
        } else {
            AuditAction::AccountEnabled
        };
        let audit = AuditRecord::new(AuditActor::user(actor.account_id), action)
            .with_target_ref("account", target.id)
            .with_metadata(json!({
                "global_role": global_role_str(new_role),
                "revoked_sessions": revoked_sessions,
                "revoked_password_resets": revoked_password_resets,
                "display_name_changed": display_changed,
                "global_role_changed": role_changed,
            }));
        let audit = audit_with_context(audit, &context);
        auth.record_audit_in_tx(&mut tx, &audit).await?;
    }
    if display_changed || role_changed {
        let mut changed_fields = Vec::new();
        if display_changed {
            changed_fields.push("display_name");
        }
        if role_changed {
            changed_fields.push("global_role");
        }
        let audit = AuditRecord::new(
            AuditActor::user(actor.account_id),
            AuditAction::AccountUpdated,
        )
        .with_target_ref("account", target.id)
        .with_metadata(json!({
            "changed_fields": changed_fields,
            "global_role": global_role_str(new_role),
            "revoked_sessions": revoked_sessions,
        }));
        let audit = audit_with_context(audit, &context);
        auth.record_audit_in_tx(&mut tx, &audit).await?;
    }
    tx.commit().await.map_err(|error| map_sqlx_error(&error))?;

    let view = updated.to_view()?;
    account_json_response(StatusCode::OK, &view, ACCOUNT_REVISION)
}

/// Router registration for account endpoints (merged by the module router).
pub(crate) fn router() -> axum::Router<AppState> {
    use axum::routing::{get, post};
    axum::Router::new()
        .route("/api/v1/accounts", get(list_accounts).post(create_account))
        .route(
            "/api/v1/accounts/{account_id}",
            get(get_account).patch(update_account),
        )
        .route(
            "/api/v1/accounts/{account_id}/password-reset",
            post(super::resets::admin_issue_reset),
        )
        .route(
            "/api/v1/accounts/{account_id}/password-resets",
            get(super::resets::list_account_resets),
        )
        .route(
            "/api/v1/accounts/{account_id}/password-resets/{reset_id}",
            axum::routing::delete(super::resets::admin_revoke_reset),
        )
}

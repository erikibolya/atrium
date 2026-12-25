//! Password reset handlers: admin issuance/list/revocation, enumeration-safe self-service
//! request and public single-use token redemption.
//!
//! Reset tokens are 256-bit CSPRNG values; only their SHA-256 hash is stored. Redemption locks
//! the account and reset row, checks status/expiry, updates the Argon2id hash, revokes all
//! sessions and every outstanding reset token for the account, and records the completion audit
//! in one transaction. Public responses never set cookies.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Response;
use serde_json::json;
use time::Duration;
use uuid::Uuid;

use atrium_contracts::auth::{
    AcceptedResponse, AccountStatus, ForgotPasswordRequest, GlobalRole,
    PasswordResetCompleteResponse, PasswordResetCreateRequest, PasswordResetCreatedResponse,
    PasswordResetRequest, PasswordResetView,
};
use atrium_contracts::common::{CursorPage, PageQuery};
use atrium_contracts::validation::Validate;
use sqlx::{Postgres, QueryBuilder, Row};

use crate::AppState;
use crate::audit::{AuditAction, AuditActor, AuditOutcome, AuditRecord, redact_log_message};
use crate::auth::{Principal, RateLimitPolicy, RequestContext, SessionRepository, hash_secret};
use crate::error::{ApiError, ApiResult};

use super::authz::require_admin;
use super::cursor::{decode_cursor, encode_cursor};
use super::http::{
    ApiJson, ApiQuery, audit_with_context, build_one_time_link, check_rate_limits,
    clear_rate_limits, conflict, forbidden, generate_one_time_token, invalid_one_time_token_error,
    json_response, map_password_error, map_sqlx_error, map_token_error, normalize_email,
    rate_limited_error, record_rate_limit_events, resolve_expiry, validate_contract,
    validate_password, validation_failed,
};
use super::model::{AccountRow, PasswordResetRow};

/// Default password reset lifetime (30 minutes).
pub const DEFAULT_PASSWORD_RESET_TTL: Duration = Duration::minutes(30);
/// Sliding-window policy for self-service forgot-password requests (IP and email keys).
pub const PASSWORD_FORGOT_RATE_LIMIT: RateLimitPolicy =
    RateLimitPolicy::new(10, Duration::minutes(15));
/// Sliding-window policy for reset redemption failures (IP and token-hash prefix keys).
pub const PASSWORD_RESET_RATE_LIMIT: RateLimitPolicy =
    RateLimitPolicy::new(10, Duration::minutes(15));

fn parse_id(raw: &str) -> ApiResult<Uuid> {
    Uuid::parse_str(raw.trim()).map_err(|_| ApiError::not_found())
}

fn map_session_error(error: &crate::auth::SessionError) -> ApiError {
    tracing::error!(
        error = %redact_log_message(&error.to_string()),
        "session repository operation failed"
    );
    ApiError::internal_error()
}

fn client_ip(context: &RequestContext) -> &str {
    context.ip_address.as_deref().unwrap_or("unknown")
}

fn reset_token_rate_key(token_hash: &str) -> String {
    let prefix: String = token_hash.chars().take(16).collect();
    format!("password_reset:token:{prefix}")
}

async fn record_reset_failure(
    auth: &crate::auth::AuthState,
    context: &RequestContext,
    reason: &str,
    reset_id: Option<Uuid>,
    account_id: Option<Uuid>,
) -> ApiResult<()> {
    let mut actor = AuditActor::anonymous();
    if let Some(account_id) = account_id {
        actor = actor.with_account_id(account_id);
    }
    let mut record = AuditRecord::new(actor, AuditAction::PasswordResetCompleted)
        .with_outcome(AuditOutcome::Failure)
        .with_metadata(json!({ "reason": reason }));
    if let Some(reset_id) = reset_id {
        record = record.with_target_ref("password_reset", reset_id);
    }
    let record = audit_with_context(record, context);
    auth.record_audit(&record).await
}

/// Admin-issued password reset; returns the one-time token and link once.
#[allow(clippy::too_many_lines)]
pub(crate) async fn admin_issue_reset(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(account_id): Path<String>,
    ApiJson(request): ApiJson<PasswordResetCreateRequest>,
) -> ApiResult<Response> {
    let actor = require_admin(&principal, true)?;
    let account_id = parse_id(&account_id)?;
    validate_contract(&request)?;
    let auth = state.auth();
    let now = auth.now();
    let expires_at = resolve_expiry(
        now,
        request.expires_in_ms,
        DEFAULT_PASSWORD_RESET_TTL,
        "/expires_in_ms",
    )?;

    let mut tx = auth
        .pool()
        .begin()
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let select_sql = "SELECT id, email, display_name, global_role, status, created_at, \
                      updated_at FROM accounts WHERE id = $1 FOR UPDATE";
    let account_row = sqlx::query(select_sql)
        .bind(account_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| map_sqlx_error(&error))?
        .ok_or_else(ApiError::not_found)?;
    let account = AccountRow::from_row(&account_row)?;
    if !actor.is_owner() && !matches!(account.global_role, GlobalRole::Member) {
        return Err(forbidden("Only owners can manage administrator accounts."));
    }
    if account.status != AccountStatus::Active {
        return Err(conflict("Account is disabled."));
    }

    let token = generate_one_time_token().map_err(|error| map_token_error(&error))?;
    let token_hash = hash_secret(&token);
    let reset_id = Uuid::now_v7();
    let insert_sql = "INSERT INTO password_resets (id, account_id, token_hash, expires_at, \
                      created_by, created_at, updated_at) \
                      VALUES ($1, $2, $3, $4, $5, $6, $6) \
                      RETURNING id, account_id, expires_at, used_at, revoked_at, created_by, \
                      created_at";
    let row = sqlx::query(insert_sql)
        .bind(reset_id)
        .bind(account.id)
        .bind(&token_hash)
        .bind(expires_at)
        .bind(actor.account_id)
        .bind(now)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let reset = PasswordResetRow::from_row(&row)?;
    let audit = AuditRecord::new(
        AuditActor::user(actor.account_id),
        AuditAction::PasswordResetRequested,
    )
    .with_target_ref("password_reset", reset.id)
    .with_metadata(json!({
        "account_id": account.id.to_string(),
        "expires_at": super::model::to_timestamp(expires_at)?.to_string(),
        "source": "admin",
    }));
    let audit = audit_with_context(audit, &context);
    auth.record_audit_in_tx(&mut tx, &audit).await?;
    tx.commit().await.map_err(|error| map_sqlx_error(&error))?;

    let view = reset.to_view(now)?;
    let reset_url = build_one_time_link(state.config().public_url(), "/reset/", &token);
    let response = PasswordResetCreatedResponse {
        password_reset: view,
        token,
        reset_url,
    };
    Ok(json_response(StatusCode::OK, &response))
}

/// Lists reset records for one account (admin/owner), without token material.
pub(crate) async fn list_account_resets(
    State(state): State<AppState>,
    principal: Principal,
    Path(account_id): Path<String>,
    ApiQuery(query): ApiQuery<PageQuery>,
) -> ApiResult<Response> {
    let _actor = require_admin(&principal, false)?;
    let account_id = parse_id(&account_id)?;
    let limit = query
        .effective_limit()
        .map_err(|issue| validation_failed(vec![issue]))?;
    let auth = state.auth();
    let now = auth.now();

    let account_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM accounts WHERE id = $1)")
            .bind(account_id)
            .fetch_one(auth.pool())
            .await
            .map_err(|error| map_sqlx_error(&error))?;
    if !account_exists {
        return Err(ApiError::not_found());
    }

    let scope = format!("password_resets|account={account_id}");
    let cursor = query
        .cursor
        .as_deref()
        .map(|raw| decode_cursor("password_resets", &scope, raw))
        .transpose()?;
    let mut builder = QueryBuilder::<Postgres>::new(
        "SELECT id, account_id, expires_at, used_at, revoked_at, created_by, created_at          FROM password_resets WHERE account_id = ",
    );
    builder.push_bind(account_id);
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
    let mut resets = Vec::with_capacity(rows.len().min(limit_usize));
    for row in rows.iter().take(limit_usize) {
        let reset = PasswordResetRow::from_row(row)?;
        resets.push(reset);
    }
    let next_cursor = if has_more {
        resets
            .last()
            .map(|last| encode_cursor("password_resets", &scope, last.created_at, last.id))
            .transpose()?
    } else {
        None
    };
    let items = resets
        .iter()
        .map(|reset| reset.to_view(now))
        .collect::<ApiResult<Vec<PasswordResetView>>>()?;
    let page = CursorPage::new(items, next_cursor);
    Ok(json_response(StatusCode::OK, &page))
}

/// Revokes an unused reset record (admin/owner).
pub(crate) async fn admin_revoke_reset(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((account_id, reset_id)): Path<(String, String)>,
) -> ApiResult<Response> {
    let actor = require_admin(&principal, true)?;
    let account_id = parse_id(&account_id)?;
    let reset_id = parse_id(&reset_id)?;
    let auth = state.auth();
    let now = auth.now();
    let mut tx = auth
        .pool()
        .begin()
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let row = sqlx::query(
        "SELECT id, account_id, expires_at, used_at, revoked_at, created_by, created_at \
         FROM password_resets WHERE id = $1 AND account_id = $2 FOR UPDATE",
    )
    .bind(reset_id)
    .bind(account_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| map_sqlx_error(&error))?
    .ok_or_else(ApiError::not_found)?;
    let reset = PasswordResetRow::from_row(&row)?;
    if reset.used_at.is_some() {
        return Err(conflict("Password reset has already been used."));
    }
    if reset.revoked_at.is_some() {
        let view = reset.to_view(now)?;
        return Ok(json_response(StatusCode::OK, &view));
    }
    let updated_row = sqlx::query(
        "UPDATE password_resets SET revoked_at = $2, updated_at = $2 \
         WHERE id = $1 RETURNING id, account_id, expires_at, used_at, revoked_at, created_by, \
         created_at",
    )
    .bind(reset.id)
    .bind(now)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| map_sqlx_error(&error))?;
    let updated = PasswordResetRow::from_row(&updated_row)?;
    let audit = AuditRecord::custom(AuditActor::user(actor.account_id), "password_reset.revoked")
        .with_target_ref("password_reset", updated.id)
        .with_metadata(json!({ "account_id": account_id.to_string() }));
    let audit = audit_with_context(audit, &context);
    auth.record_audit_in_tx(&mut tx, &audit).await?;
    tx.commit().await.map_err(|error| map_sqlx_error(&error))?;
    let view = updated.to_view(now)?;
    Ok(json_response(StatusCode::OK, &view))
}

/// Enumeration-safe self-service forgot-password request (always generic `202` for valid email).
#[allow(clippy::too_many_lines)]
async fn forgot_password(
    State(state): State<AppState>,
    context: RequestContext,
    ApiJson(request): ApiJson<ForgotPasswordRequest>,
) -> ApiResult<Response> {
    validate_contract(&request)?;
    let auth = state.auth();
    let now = auth.now();
    let email = normalize_email(&request.email);
    let rate_keys = vec![
        format!("password_forgot:ip:{}", client_ip(&context)),
        format!("password_forgot:email:{email}"),
    ];
    if let Err(exceeded) = check_rate_limits(auth, &rate_keys, PASSWORD_FORGOT_RATE_LIMIT, now) {
        return Err(rate_limited_error(auth, &context, "password_forgot", exceeded).await?);
    }
    record_rate_limit_events(auth, &rate_keys, PASSWORD_FORGOT_RATE_LIMIT, now);

    if let Some(account) = auth
        .sessions()
        .find_account_by_email(&email)
        .await
        .map_err(|error| map_session_error(&error))?
        && account.status == AccountStatus::Active
    {
        let token = generate_one_time_token().map_err(|error| map_token_error(&error))?;
        let token_hash = hash_secret(&token);
        let reset_id = Uuid::now_v7();
        let expires_at = resolve_expiry(now, None, DEFAULT_PASSWORD_RESET_TTL, "/email")?;
        let mut tx = auth
            .pool()
            .begin()
            .await
            .map_err(|error| map_sqlx_error(&error))?;
        let insert_sql = "INSERT INTO password_resets (id, account_id, token_hash, expires_at, \
                          requested_by, created_at, updated_at) \
                          VALUES ($1, $2, $3, $4, $5, $6, $6)";
        sqlx::query(insert_sql)
            .bind(reset_id)
            .bind(account.id)
            .bind(&token_hash)
            .bind(expires_at)
            .bind(account.id)
            .bind(now)
            .execute(tx.as_mut())
            .await
            .map_err(|error| map_sqlx_error(&error))?;
        let audit = AuditRecord::new(
            AuditActor::anonymous().with_account_id(account.id),
            AuditAction::PasswordResetRequested,
        )
        .with_target_ref("account", account.id)
        .with_metadata(json!({
            "account_id": account.id.to_string(),
            "source": "self_service",
        }));
        let audit = audit_with_context(audit, &context);
        auth.record_audit_in_tx(&mut tx, &audit).await?;
        tx.commit().await.map_err(|error| map_sqlx_error(&error))?;
    }

    // Generic response for known, unknown, disabled or duplicate requests; no token or cookies.
    let response = AcceptedResponse { accepted: true };
    Ok(json_response(StatusCode::ACCEPTED, &response))
}

/// Public single-use reset redemption; revokes all sessions and outstanding reset tokens.
#[allow(clippy::too_many_lines)]
async fn reset_password(
    State(state): State<AppState>,
    context: RequestContext,
    ApiJson(request): ApiJson<PasswordResetRequest>,
) -> ApiResult<Response> {
    let auth = state.auth();
    let now = auth.now();
    let token_hash = hash_secret(&request.token);
    let rate_keys = vec![
        format!("password_reset:ip:{}", client_ip(&context)),
        reset_token_rate_key(&token_hash),
    ];
    if let Err(exceeded) = check_rate_limits(auth, &rate_keys, PASSWORD_RESET_RATE_LIMIT, now) {
        return Err(rate_limited_error(auth, &context, "password_reset", exceeded).await?);
    }

    let mut issues = request.validation_issues();
    if let Some(issue) = validate_password(
        auth.password_policy(),
        &request.new_password,
        "/new_password",
    ) {
        issues.push(issue);
    }
    if !issues.is_empty() {
        return Err(validation_failed(issues));
    }

    let password_hash = auth
        .password_hasher()
        .hash(&request.new_password)
        .map_err(map_password_error)?;

    let mut tx = auth
        .pool()
        .begin()
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let lookup: Option<(Uuid, Uuid)> =
        sqlx::query_as("SELECT id, account_id FROM password_resets WHERE token_hash = $1")
            .bind(&token_hash)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|error| map_sqlx_error(&error))?;
    let Some((reset_id, account_id)) = lookup else {
        drop(tx);
        record_rate_limit_events(auth, &rate_keys, PASSWORD_RESET_RATE_LIMIT, now);
        record_reset_failure(auth, &context, "invalid_token", None, None).await?;
        return Err(invalid_one_time_token_error("/token"));
    };

    let account_lock = sqlx::query("SELECT id, status FROM accounts WHERE id = $1 FOR UPDATE")
        .bind(account_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let Some(account_lock) = account_lock else {
        drop(tx);
        record_rate_limit_events(auth, &rate_keys, PASSWORD_RESET_RATE_LIMIT, now);
        record_reset_failure(auth, &context, "invalid_token", Some(reset_id), None).await?;
        return Err(invalid_one_time_token_error("/token"));
    };
    let account_status: String = account_lock
        .try_get("status")
        .map_err(|error| map_sqlx_error(&error))?;
    if account_status != "active" {
        drop(tx);
        record_rate_limit_events(auth, &rate_keys, PASSWORD_RESET_RATE_LIMIT, now);
        record_reset_failure(
            auth,
            &context,
            "account_disabled",
            Some(reset_id),
            Some(account_id),
        )
        .await?;
        return Err(invalid_one_time_token_error("/token"));
    }

    let reset_row = sqlx::query(
        "SELECT id, account_id, expires_at, used_at, revoked_at, created_by, created_at          FROM password_resets WHERE id = $1 FOR UPDATE",
    )
    .bind(reset_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let Some(reset_row) = reset_row else {
        drop(tx);
        record_rate_limit_events(auth, &rate_keys, PASSWORD_RESET_RATE_LIMIT, now);
        record_reset_failure(auth, &context, "invalid_token", Some(reset_id), None).await?;
        return Err(invalid_one_time_token_error("/token"));
    };
    let reset = PasswordResetRow::from_row(&reset_row)?;
    let invalid_reason = if reset.used_at.is_some() {
        Some("already_used")
    } else if reset.revoked_at.is_some() {
        Some("revoked")
    } else if reset.expires_at <= now {
        Some("expired")
    } else {
        None
    };
    if let Some(reason) = invalid_reason {
        drop(tx);
        record_rate_limit_events(auth, &rate_keys, PASSWORD_RESET_RATE_LIMIT, now);
        record_reset_failure(auth, &context, reason, Some(reset.id), Some(account_id)).await?;
        return Err(invalid_one_time_token_error("/token"));
    }

    let account_update = sqlx::query(
        "UPDATE accounts SET password_hash = $2, updated_at = $3 \
         WHERE id = $1 AND status = 'active'",
    )
    .bind(account_id)
    .bind(&password_hash)
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| map_sqlx_error(&error))?;
    if account_update.rows_affected() != 1 {
        drop(tx);
        record_rate_limit_events(auth, &rate_keys, PASSWORD_RESET_RATE_LIMIT, now);
        record_reset_failure(
            auth,
            &context,
            "account_unavailable",
            Some(reset.id),
            Some(account_id),
        )
        .await?;
        return Err(invalid_one_time_token_error("/token"));
    }
    let revoked_sessions =
        SessionRepository::revoke_all_for_account_in_tx(&mut tx, account_id, now)
            .await
            .map_err(|error| map_session_error(&error))?;
    let revoked_other = sqlx::query(
        "UPDATE password_resets SET revoked_at = $2, updated_at = $2 \
         WHERE account_id = $1 AND id <> $3 AND used_at IS NULL AND revoked_at IS NULL",
    )
    .bind(account_id)
    .bind(now)
    .bind(reset.id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| map_sqlx_error(&error))?
    .rows_affected();
    let used = sqlx::query(
        "UPDATE password_resets SET used_at = $2, updated_at = $2 \
         WHERE id = $1 AND used_at IS NULL AND revoked_at IS NULL",
    )
    .bind(reset.id)
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| map_sqlx_error(&error))?;
    if used.rows_affected() != 1 {
        return Err(invalid_one_time_token_error("/token"));
    }

    let audit = AuditRecord::new(
        AuditActor::user(account_id),
        AuditAction::PasswordResetCompleted,
    )
    .with_target_ref("password_reset", reset.id)
    .with_metadata(json!({
        "account_id": account_id.to_string(),
        "revoked_sessions": revoked_sessions,
        "revoked_other_resets": revoked_other,
    }));
    let audit = audit_with_context(audit, &context);
    auth.record_audit_in_tx(&mut tx, &audit).await?;
    tx.commit().await.map_err(|error| map_sqlx_error(&error))?;
    clear_rate_limits(auth, &rate_keys);

    let response = PasswordResetCompleteResponse { ok: true };
    Ok(json_response(StatusCode::OK, &response))
}

/// Router registration for public reset/forgot endpoints (merged by the module router).
pub(crate) fn router() -> axum::Router<AppState> {
    use axum::routing::post;
    axum::Router::new()
        .route("/api/v1/auth/password/forgot", post(forgot_password))
        .route("/api/v1/auth/password/reset", post(reset_password))
}

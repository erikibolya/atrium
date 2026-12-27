//! P1-02 auth HTTP handlers and JSON error-envelope adapter.
//!
//! Routes mounted under `/api/v1/auth`:
//! - `POST /api/v1/auth/login`
//! - `POST /api/v1/auth/logout`
//! - `GET /api/v1/auth/me` (and contract alias `GET /api/v1/auth/session`)
//! - `POST /api/v1/auth/change-password` (contract alias `POST /api/v1/auth/password/change`)
//!
//! Handlers reuse the shared `atrium-contracts` DTOs and the server error envelope. All mutations
//! are audited through `AuditRepository`; passwords, session tokens and CSRF secrets are never
//! logged or placed in audit metadata.

use axum::Router;
use axum::body::to_bytes;
use axum::extract::{FromRequest, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use time::OffsetDateTime;
use uuid::Uuid;

use atrium_contracts::COOKIE_CSRF;
use atrium_contracts::auth::{
    AccountStatus, AccountView, AuthSessionView, ChangePasswordRequest, LoginRequest,
    LogoutRequest, LogoutResponse, ProjectAccessView,
};
use atrium_contracts::ids::{AccountId, ProjectId, SessionId};
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::{Validate, ValidationIssue, sort_issues};

use crate::AppState;
use crate::audit::{AuditAction, AuditActor, AuditOutcome, AuditRecord, redact_log_message};
use crate::auth::config::{AuthState, map_session_error, map_sqlx_error};
use crate::auth::cookies::{
    clear_csrf_cookie_header, clear_session_cookie_header, cookie_value, csrf_cookie_header,
    session_cookie_header,
};
use crate::auth::extractor::{Principal, session_expired_error};
use crate::auth::password::{PasswordError, PasswordVerification};
use crate::auth::rate_limit::{
    RateLimitExceeded, login_account_key, login_ip_key, password_change_key,
};
use crate::auth::request::{RequestContext, audit_record_with_context, request_context_middleware};
use crate::auth::session::{NewSession, SessionRepository, SessionWithAccount};
use crate::auth::token::{
    TokenError, generate_csrf_token, generate_session_token, hash_secret, verify_hashed_secret,
};
use crate::error::{ApiError, ApiResult, ErrorCode};

/// Maximum JSON request body accepted by auth endpoints (64 KiB).
pub const MAX_AUTH_JSON_BODY_BYTES: usize = 64 * 1024;
/// Placeholder account revision while the baseline `accounts` table has no revision column.
const ACCOUNT_REVISION_PLACEHOLDER: u64 = 1;

pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/auth/login", post(login))
        .route("/api/v1/auth/logout", post(logout))
        .route("/api/v1/auth/me", get(me))
        .route("/api/v1/auth/session", get(me))
        .route("/api/v1/auth/change-password", post(change_password))
        .route("/api/v1/auth/password/change", post(change_password))
        .layer(axum::middleware::from_fn(request_context_middleware))
}

fn is_json_content_type(headers: &HeaderMap) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            value
                .split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .eq_ignore_ascii_case("application/json")
        })
}

fn unsupported_media_type_error() -> ApiError {
    ApiError::new(
        ErrorCode::UnsupportedMediaType,
        "Content-Type must be application/json.",
    )
}

fn payload_too_large_error() -> ApiError {
    ApiError::new(ErrorCode::PayloadTooLarge, "Request payload is too large.")
        .with_details(json!({ "max_bytes": MAX_AUTH_JSON_BODY_BYTES }))
}

/// Strict JSON body extractor that maps rejections to the contract error envelope.
pub(crate) struct ApiJson<T>(pub T);

impl<T> FromRequest<AppState> for ApiJson<T>
where
    T: DeserializeOwned,
{
    type Rejection = ApiError;

    async fn from_request(request: Request, _state: &AppState) -> Result<Self, Self::Rejection> {
        if !is_json_content_type(request.headers()) {
            return Err(unsupported_media_type_error());
        }
        let bytes = to_bytes(request.into_body(), MAX_AUTH_JSON_BODY_BYTES)
            .await
            .map_err(|_| payload_too_large_error())?;
        serde_json::from_slice::<T>(&bytes)
            .map(ApiJson)
            .map_err(|_| malformed_body_error())
    }
}

/// Logout accepts either an empty body or the contract `{}` JSON object.
///
/// Non-empty bodies must be `application/json` and deserialize as [`LogoutRequest`] (strict,
/// unknown fields rejected); empty bodies are accepted for simplicity across HTTP clients.
pub(crate) struct LogoutPayload;

impl FromRequest<AppState> for LogoutPayload {
    type Rejection = ApiError;

    async fn from_request(request: Request, _state: &AppState) -> Result<Self, Self::Rejection> {
        let is_json = is_json_content_type(request.headers());
        let bytes = to_bytes(request.into_body(), MAX_AUTH_JSON_BODY_BYTES)
            .await
            .map_err(|_| payload_too_large_error())?;
        if bytes.iter().all(u8::is_ascii_whitespace) {
            return Ok(Self);
        }
        if !is_json {
            return Err(unsupported_media_type_error());
        }
        serde_json::from_slice::<LogoutRequest>(&bytes).map_err(|_| malformed_body_error())?;
        Ok(Self)
    }
}

fn malformed_body_error() -> ApiError {
    let issue = ValidationIssue::body(
        "",
        "invalid_body",
        "Request body does not match the expected schema.",
    );
    ApiError::new(ErrorCode::MalformedRequest, "Malformed request.")
        .with_details(json!({ "issues": [issue] }))
}

fn validation_failed(issues: Vec<ValidationIssue>) -> ApiError {
    let mut issues = issues;
    sort_issues(&mut issues);
    ApiError::new(ErrorCode::ValidationFailed, "Request validation failed.")
        .with_details(json!({ "issues": issues }))
}

fn invalid_credentials_error() -> ApiError {
    ApiError::new(ErrorCode::InvalidCredentials, "Invalid email or password.")
}

fn rate_limited_error(retry_after_ms: u64) -> ApiError {
    ApiError::new(ErrorCode::RateLimited, "Too many requests. Retry later.")
        .with_retry_after_ms(retry_after_ms)
}

fn map_token_error(error: &TokenError) -> ApiError {
    tracing::error!(
        error = %redact_log_message(&error.to_string()),
        "secure token generation failed"
    );
    ApiError::internal_error()
}

fn map_password_error(error: PasswordError) -> ApiError {
    tracing::error!(
        error = %redact_log_message(&error.to_string()),
        "password hashing operation failed"
    );
    ApiError::internal_error()
}

fn timestamp_from_datetime(value: OffsetDateTime) -> ApiResult<Timestamp> {
    let millis = i64::try_from(value.unix_timestamp_nanos() / 1_000_000)
        .map_err(|_| ApiError::internal_error())?;
    Timestamp::from_unix_millis(millis).map_err(|_| ApiError::internal_error())
}

fn account_view(account: &crate::auth::session::AccountIdentity) -> ApiResult<AccountView> {
    Ok(AccountView {
        id: AccountId::from_uuid(account.id),
        email: account.email.clone(),
        display_name: account.display_name.clone(),
        global_role: account.global_role,
        status: account.status,
        revision: ACCOUNT_REVISION_PLACEHOLDER,
        created_at: timestamp_from_datetime(account.created_at)?,
        updated_at: timestamp_from_datetime(account.updated_at)?,
    })
}

async fn session_view(
    state: &AppState,
    principal: &Principal,
    csrf_token: Option<String>,
    now: OffsetDateTime,
) -> ApiResult<AuthSessionView> {
    let account = principal.account().ok_or_else(|| {
        ApiError::new(
            ErrorCode::InsufficientScope,
            "Principal has no account context.",
        )
    })?;
    let session = principal.session();
    // Both clients use this projection to determine their current project
    // role. A token can only discover names and roles within its read grants.
    let mut available_projects = Vec::new();
    if session.is_some() || crate::tokens::principal_has_scope(principal, "project:read") {
        use crate::authz::{AccessPolicy, ProjectListScope};
        let all =
            AccessPolicy::project_list_scope(account.global_role) == ProjectListScope::AllProjects;
        let rows = sqlx::query_as::<_, (Uuid, String, String, String, Option<String>)>(
            "SELECT p.id, p.name, p.slug, p.status, m.role FROM projects p \
             LEFT JOIN project_memberships m ON m.project_id=p.id AND m.account_id=$1 \
             WHERE p.deleted_at IS NULL AND ($2 OR m.account_id IS NOT NULL) \
             AND ($3::uuid[] IS NULL OR p.id=ANY($3)) ORDER BY p.name,p.id",
        )
        .bind(account.id)
        .bind(all)
        .bind(principal.allowed_project_ids())
        .fetch_all(state.pool())
        .await
        .map_err(|error| map_sqlx_error(&error))?;
        for (id, name, slug, status, role) in rows {
            available_projects.push(ProjectAccessView {
                id: ProjectId::from_uuid(id),
                name,
                slug,
                status: crate::projects::parse_project_status(&status)
                    .ok_or_else(ApiError::internal_error)?,
                role: role
                    .as_deref()
                    .map(|value| {
                        crate::projects::parse_project_role(value)
                            .ok_or_else(ApiError::internal_error)
                    })
                    .transpose()?,
            });
        }
    }
    Ok(AuthSessionView {
        account: account_view(account)?,
        principal: principal.to_principal_view(),
        csrf_token,
        available_projects,
        session_id: session.map(|session| SessionId::from_uuid(session.session_id)),
        expires_at: session
            .map(|session| timestamp_from_datetime(session.expires_at))
            .transpose()?,
        server_time: timestamp_from_datetime(now)?,
    })
}

fn json_response<T: Serialize>(
    status: StatusCode,
    body: &T,
    set_cookies: &[String],
) -> ApiResult<Response> {
    let mut response = (status, axum::Json(body)).into_response();
    for cookie in set_cookies {
        let value = HeaderValue::from_str(cookie).map_err(|_| ApiError::internal_error())?;
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

fn check_login_limits(
    auth: &AuthState,
    account_key: &str,
    ip_key: Option<&str>,
    now: OffsetDateTime,
) -> Result<(), (&'static str, RateLimitExceeded)> {
    if let Err(exceeded) =
        auth.rate_limiter()
            .check(account_key, auth.config().login_account_limit, now)
    {
        return Err(("account", exceeded));
    }
    if let Some(ip_key) = ip_key
        && let Err(exceeded) = auth
            .rate_limiter()
            .check(ip_key, auth.config().login_ip_limit, now)
    {
        return Err(("ip", exceeded));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn record_login_failure(
    auth: &AuthState,
    context: &RequestContext,
    account: Option<&crate::auth::session::AccountRecord>,
    reason: &str,
    account_key: &str,
    ip_key: Option<&str>,
    now: OffsetDateTime,
) -> ApiResult<()> {
    auth.rate_limiter()
        .record_failure(account_key, auth.config().login_account_limit, now);
    if let Some(ip_key) = ip_key {
        auth.rate_limiter()
            .record_failure(ip_key, auth.config().login_ip_limit, now);
    }
    let actor = account.map_or_else(AuditActor::anonymous, |account| {
        AuditActor::anonymous().with_account_id(account.id)
    });
    let mut record = AuditRecord::new(actor, AuditAction::AuthLoginFailed)
        .with_outcome(AuditOutcome::Failure)
        .with_metadata(json!({ "reason": reason }));
    if let Some(account) = account {
        record = record.with_target_ref("account", account.id);
    }
    let record = audit_record_with_context(record, context);
    auth.record_audit(&record).await
}

#[allow(clippy::too_many_lines)]
async fn login(
    State(state): State<AppState>,
    context: RequestContext,
    ApiJson(request): ApiJson<LoginRequest>,
) -> ApiResult<Response> {
    let auth = state.auth();
    if let Err(issues) = request.validate() {
        return Err(validation_failed(issues));
    }
    let normalized_email = request.email.trim().to_ascii_lowercase();
    let now = auth.now();
    let account_key = login_account_key(&normalized_email);
    let ip_key = context.ip_address.as_deref().map(login_ip_key);

    if let Err((scope, exceeded)) = check_login_limits(auth, &account_key, ip_key.as_deref(), now) {
        let retry_after_ms = exceeded.retry_after_ms();
        let record = AuditRecord::new(AuditActor::anonymous(), AuditAction::AuthRateLimited)
            .with_outcome(AuditOutcome::Denied)
            .with_metadata(json!({
                "scope": scope,
                "retry_after_ms": retry_after_ms,
            }));
        let record = audit_record_with_context(record, &context);
        auth.record_audit(&record).await?;
        return Err(rate_limited_error(retry_after_ms));
    }

    let Some(account) = auth
        .sessions()
        .find_account_by_email(&normalized_email)
        .await
        .map_err(|error| map_session_error(&error))?
    else {
        let _ = auth
            .password_hasher()
            .verify(&request.password, auth.dummy_password_hash());
        record_login_failure(
            auth,
            &context,
            None,
            "unknown_account",
            &account_key,
            ip_key.as_deref(),
            now,
        )
        .await?;
        return Err(invalid_credentials_error());
    };

    let verification = if let Some(stored_hash) = account.password_hash.as_deref() {
        auth.password_hasher()
            .verify(&request.password, stored_hash)
            .unwrap_or_else(|error| {
                tracing::warn!(
                    error = %redact_log_message(&error.to_string()),
                    "stored password hash verification failed"
                );
                PasswordVerification::failed()
            })
    } else {
        let _ = auth
            .password_hasher()
            .verify(&request.password, auth.dummy_password_hash());
        PasswordVerification::failed()
    };
    if !verification.verified || account.status != AccountStatus::Active {
        let reason = if verification.verified {
            "account_disabled"
        } else if account.password_hash.is_none() {
            "password_unset"
        } else {
            "invalid_password"
        };
        record_login_failure(
            auth,
            &context,
            Some(&account),
            reason,
            &account_key,
            ip_key.as_deref(),
            now,
        )
        .await?;
        return Err(invalid_credentials_error());
    }

    let rehash = if verification.needs_rehash {
        match auth.password_hasher().hash(&request.password) {
            Ok(hash) => Some(hash),
            Err(error) => {
                tracing::warn!(
                    error = %redact_log_message(&error.to_string()),
                    "transparent password rehash failed"
                );
                None
            }
        }
    } else {
        None
    };

    let session_token = generate_session_token().map_err(|error| map_token_error(&error))?;
    let csrf_token = generate_csrf_token().map_err(|error| map_token_error(&error))?;
    let new_session = NewSession {
        id: Uuid::now_v7(),
        account_id: account.id,
        token_hash: hash_secret(&session_token),
        csrf_token_hash: hash_secret(&csrf_token),
        expires_at: now + auth.config().session_ttl,
        last_seen_at: now,
        ip_address: context.ip_address.clone(),
        user_agent: context.user_agent.clone(),
        created_at: now,
    };

    let mut tx = auth
        .pool()
        .begin()
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    if let Some(hash) = rehash.as_deref() {
        sqlx::query("UPDATE accounts SET password_hash = $2 WHERE id = $1")
            .bind(account.id)
            .bind(hash)
            .execute(tx.as_mut())
            .await
            .map_err(|error| map_sqlx_error(&error))?;
    }
    let session = SessionRepository::create_in_tx(&mut tx, &new_session)
        .await
        .map_err(|error| map_session_error(&error))?;
    let audit = AuditRecord::new(
        AuditActor::user(account.id),
        AuditAction::AuthLoginSucceeded,
    )
    .with_target_ref("account", account.id)
    .with_metadata(json!({
        "session_id": session.id,
        "rehashed": rehash.is_some(),
    }));
    let audit = audit_record_with_context(audit, &context);
    auth.record_audit_in_tx(&mut tx, &audit).await?;
    tx.commit().await.map_err(|error| map_sqlx_error(&error))?;
    auth.rate_limiter().clear(&account_key);

    let record = SessionWithAccount { session, account };
    let principal = Principal::from_session(&record);
    let view = session_view(&state, &principal, Some(csrf_token.clone()), now).await?;
    let secure = auth.config().cookie_secure;
    let cookies = vec![
        session_cookie_header(&session_token, secure),
        csrf_cookie_header(&csrf_token, secure),
    ];
    json_response(StatusCode::OK, &view, &cookies)
}

async fn logout(
    State(state): State<AppState>,
    context: RequestContext,
    principal: Principal,
    _body: LogoutPayload,
) -> ApiResult<Response> {
    let auth = state.auth();
    let Some(session_id) = principal.session_id() else {
        return Err(session_expired_error());
    };
    let Some(account_id) = principal.account_id() else {
        return Err(session_expired_error());
    };
    let now = auth.now();
    let mut tx = auth
        .pool()
        .begin()
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let revoked = SessionRepository::revoke_in_tx(&mut tx, session_id, now)
        .await
        .map_err(|error| map_session_error(&error))?;
    let audit = AuditRecord::new(AuditActor::user(account_id), AuditAction::AuthLogout)
        .with_target_ref("session", session_id)
        .with_metadata(json!({ "revoked": revoked }));
    let audit = audit_record_with_context(audit, &context);
    auth.record_audit_in_tx(&mut tx, &audit).await?;
    tx.commit().await.map_err(|error| map_sqlx_error(&error))?;

    let secure = auth.config().cookie_secure;
    let body = LogoutResponse { logged_out: true };
    json_response(
        StatusCode::OK,
        &body,
        &[
            clear_session_cookie_header(secure),
            clear_csrf_cookie_header(secure),
        ],
    )
}

async fn me(
    State(state): State<AppState>,
    principal: Principal,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let auth = state.auth();
    let now = auth.now();
    let mut set_cookies = Vec::new();
    let csrf_token = if let Some(session) = principal.session() {
        let existing = cookie_value(&headers, COOKIE_CSRF).filter(|value| !value.is_empty());
        if let Some(token) =
            existing.filter(|token| verify_hashed_secret(token, &session.csrf_token_hash))
        {
            Some(token)
        } else {
            let token = generate_csrf_token().map_err(|error| map_token_error(&error))?;
            let updated = auth
                .sessions()
                .update_csrf_hash(session.session_id, &hash_secret(&token))
                .await
                .map_err(|error| map_session_error(&error))?;
            if !updated {
                return Err(session_expired_error());
            }
            set_cookies.push(csrf_cookie_header(&token, auth.config().cookie_secure));
            Some(token)
        }
    } else {
        None
    };
    let view = session_view(&state, &principal, csrf_token, now).await?;
    json_response(StatusCode::OK, &view, &set_cookies)
}

#[allow(clippy::too_many_lines)]
async fn change_password(
    State(state): State<AppState>,
    context: RequestContext,
    principal: Principal,
    ApiJson(request): ApiJson<ChangePasswordRequest>,
) -> ApiResult<Response> {
    let auth = state.auth();
    if principal.session_id().is_none() {
        return Err(ApiError::new(
            ErrorCode::InsufficientScope,
            "Session authentication is required.",
        ));
    }
    let Some(account_identity) = principal.account().cloned() else {
        return Err(ApiError::new(
            ErrorCode::InsufficientScope,
            "Principal has no account context.",
        ));
    };
    if let Err(issues) = request.validate() {
        return Err(validation_failed(issues));
    }
    if let Err(violation) = auth.password_policy().validate(&request.new_password) {
        return Err(validation_failed(vec![violation.into_validation_issue()]));
    }

    let now = auth.now();
    let account_id = account_identity.id;
    let limit_key = password_change_key(account_id);
    let limit_policy = auth.config().password_change_limit;
    if let Err(exceeded) = auth.rate_limiter().check(&limit_key, limit_policy, now) {
        let retry_after_ms = exceeded.retry_after_ms();
        let audit = AuditRecord::new(AuditActor::user(account_id), AuditAction::AuthRateLimited)
            .with_outcome(AuditOutcome::Denied)
            .with_metadata(json!({
                "scope": "password_change",
                "retry_after_ms": retry_after_ms,
            }));
        let audit = audit_record_with_context(audit, &context);
        auth.record_audit(&audit).await?;
        return Err(rate_limited_error(retry_after_ms));
    }

    let Some(account) = auth
        .sessions()
        .find_account_by_id(account_id)
        .await
        .map_err(|error| map_session_error(&error))?
    else {
        return Err(session_expired_error());
    };
    if account.status != AccountStatus::Active {
        return Err(session_expired_error());
    }
    let Some(stored_hash) = account.password_hash.as_deref() else {
        auth.rate_limiter()
            .record_failure(&limit_key, limit_policy, now);
        let audit = AuditRecord::new(
            AuditActor::user(account_id),
            AuditAction::AuthPasswordChanged,
        )
        .with_outcome(AuditOutcome::Failure)
        .with_target_ref("account", account_id)
        .with_metadata(json!({ "reason": "password_unset" }));
        let audit = audit_record_with_context(audit, &context);
        auth.record_audit(&audit).await?;
        return Err(ApiError::new(
            ErrorCode::InvalidCredentials,
            "Current password is incorrect.",
        ));
    };
    let verification = auth
        .password_hasher()
        .verify(&request.current_password, stored_hash)
        .unwrap_or_else(|error| {
            tracing::warn!(
                error = %redact_log_message(&error.to_string()),
                "stored password hash verification failed"
            );
            PasswordVerification::failed()
        });
    if !verification.verified {
        auth.rate_limiter()
            .record_failure(&limit_key, limit_policy, now);
        let audit = AuditRecord::new(
            AuditActor::user(account_id),
            AuditAction::AuthPasswordChanged,
        )
        .with_outcome(AuditOutcome::Failure)
        .with_target_ref("account", account_id)
        .with_metadata(json!({ "reason": "invalid_current_password" }));
        let audit = audit_record_with_context(audit, &context);
        auth.record_audit(&audit).await?;
        return Err(ApiError::new(
            ErrorCode::InvalidCredentials,
            "Current password is incorrect.",
        ));
    }

    let new_hash = auth
        .password_hasher()
        .hash(&request.new_password)
        .map_err(map_password_error)?;
    let new_session_token = generate_session_token().map_err(|error| map_token_error(&error))?;
    let new_csrf_token = generate_csrf_token().map_err(|error| map_token_error(&error))?;
    let new_session = NewSession {
        id: Uuid::now_v7(),
        account_id,
        token_hash: hash_secret(&new_session_token),
        csrf_token_hash: hash_secret(&new_csrf_token),
        expires_at: now + auth.config().session_ttl,
        last_seen_at: now,
        ip_address: context.ip_address.clone(),
        user_agent: context.user_agent.clone(),
        created_at: now,
    };

    let mut tx = auth
        .pool()
        .begin()
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let updated = sqlx::query(
        "UPDATE accounts SET password_hash = $2, updated_at = $3 \
         WHERE id = $1 AND status = 'active'",
    )
    .bind(account_id)
    .bind(&new_hash)
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| map_sqlx_error(&error))?;
    if updated.rows_affected() == 0 {
        return Err(session_expired_error());
    }
    let revoked_count = SessionRepository::revoke_all_for_account_in_tx(&mut tx, account_id, now)
        .await
        .map_err(|error| map_session_error(&error))?;
    let session = SessionRepository::create_in_tx(&mut tx, &new_session)
        .await
        .map_err(|error| map_session_error(&error))?;
    let audit = AuditRecord::new(
        AuditActor::user(account_id),
        AuditAction::AuthPasswordChanged,
    )
    .with_target_ref("account", account_id)
    .with_metadata(json!({
        "revoked_sessions": revoked_count,
        "session_id": session.id,
    }));
    let audit = audit_record_with_context(audit, &context);
    auth.record_audit_in_tx(&mut tx, &audit).await?;
    tx.commit().await.map_err(|error| map_sqlx_error(&error))?;
    auth.rate_limiter().clear(&limit_key);

    let record = SessionWithAccount {
        session,
        account: crate::auth::session::AccountRecord {
            password_hash: Some(new_hash),
            updated_at: now,
            ..account
        },
    };
    let principal = Principal::from_session(&record);
    let view = session_view(&state, &principal, Some(new_csrf_token.clone()), now).await?;
    let secure = auth.config().cookie_secure;
    let cookies = vec![
        session_cookie_header(&new_session_token, secure),
        csrf_cookie_header(&new_csrf_token, secure),
    ];
    json_response(StatusCode::OK, &view, &cookies)
}

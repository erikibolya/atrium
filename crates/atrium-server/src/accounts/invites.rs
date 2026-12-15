//! Invite lifecycle handlers: create/list/revoke by owner/admin and public single-use acceptance.
//!
//! Invite tokens are 256-bit CSPRNG values returned once in the create response; only their
//! SHA-256 hash is persisted. Acceptance locks the invite row, validates status/expiry inside a
//! single transaction, creates an active account and marks the invite accepted exactly once.
//! Accept responses never set cookies and never contain the invite token.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Response;
use serde_json::json;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use atrium_contracts::auth::{
    AccountView, GlobalRole, InviteAcceptRequest, InviteAcceptResponse, InviteCreateRequest,
    InviteCreatedResponse, InviteListQuery, InvitePage, InviteStatus, InviteView,
};
use atrium_contracts::common::{DEFAULT_PAGE_LIMIT, MAX_PAGE_LIMIT};
use atrium_contracts::validation::{Validate, ValidationIssue};
use sqlx::{Postgres, QueryBuilder};

use crate::AppState;
use crate::audit::{AuditAction, AuditActor, AuditOutcome, AuditRecord};
use crate::auth::{Principal, RateLimitPolicy, RequestContext, hash_secret};
use crate::error::{ApiError, ApiResult};

use super::authz::require_admin;
use super::cursor::{decode_cursor, encode_cursor};
use super::http::{
    ApiJson, ApiQuery, audit_with_context, build_one_time_link, clear_rate_limits, conflict,
    constraint_name, forbidden, generate_one_time_token, invalid_one_time_token_error,
    json_response, map_password_error, map_sqlx_error, map_token_error, normalize_display_name,
    normalize_email, rate_limited_error, record_rate_limit_events, resolve_expiry,
    validate_contract, validate_password, validation_failed,
};
use super::model::{AccountRow, InviteRow, global_role_str};

/// Default invite lifetime (7 days).
pub const DEFAULT_INVITE_TTL: Duration = Duration::days(7);
/// Sliding-window policy for public invite acceptance failures, keyed by trusted peer IP.
pub const INVITE_ACCEPT_RATE_LIMIT: RateLimitPolicy =
    RateLimitPolicy::new(10, Duration::minutes(15));

fn invite_ip_key(context: &RequestContext) -> String {
    let ip = context.ip_address.as_deref().unwrap_or("unknown");
    format!("invite_accept:ip:{ip}")
}

fn invites_scope(status: Option<InviteStatus>) -> String {
    format!("invites|status={status:?}")
}

fn push_status_filter(
    builder: &mut QueryBuilder<Postgres>,
    status: InviteStatus,
    now: OffsetDateTime,
) {
    match status {
        InviteStatus::Pending => {
            builder
                .push(" AND accepted_at IS NULL AND revoked_at IS NULL AND expires_at > ")
                .push_bind(now);
        }
        InviteStatus::Accepted => {
            builder.push(" AND accepted_at IS NOT NULL");
        }
        InviteStatus::Revoked => {
            builder.push(" AND accepted_at IS NULL AND revoked_at IS NOT NULL");
        }
        InviteStatus::Expired => {
            builder
                .push(" AND accepted_at IS NULL AND revoked_at IS NULL AND expires_at <= ")
                .push_bind(now);
        }
    }
}

/// Creates an invite and returns its one-time token and link once.
#[allow(clippy::too_many_lines)]
async fn create_invite(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    ApiJson(request): ApiJson<InviteCreateRequest>,
) -> ApiResult<Response> {
    let actor = require_admin(&principal, true)?;
    let role = request.global_role.unwrap_or(GlobalRole::Member);
    if role == GlobalRole::Owner {
        return Err(forbidden(
            "The owner role can only be created through bootstrap.",
        ));
    }
    if role == GlobalRole::Admin && !actor.is_owner() {
        return Err(forbidden("Only owners can invite administrators."));
    }
    validate_contract(&request)?;
    let auth = state.auth();
    let now = auth.now();
    let expires_at = resolve_expiry(
        now,
        request.expires_in_ms,
        DEFAULT_INVITE_TTL,
        "/expires_in_ms",
    )?;
    let email = normalize_email(&request.email);
    let token = generate_one_time_token().map_err(|error| map_token_error(&error))?;
    let token_hash = hash_secret(&token);
    let invite_id = Uuid::now_v7();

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
    let insert_sql = "INSERT INTO invites (id, email, token_hash, global_role, expires_at, \
                      created_by, created_at, updated_at) \
                      VALUES ($1, $2, $3, $4, $5, $6, $7, $7) \
                      RETURNING id, email, global_role, expires_at, accepted_at, accepted_by, \
                      revoked_at, created_by, created_at, updated_at";
    let row = sqlx::query(insert_sql)
        .bind(invite_id)
        .bind(&email)
        .bind(&token_hash)
        .bind(global_role_str(role))
        .bind(expires_at)
        .bind(actor.account_id)
        .bind(now)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let invite = InviteRow::from_row(&row)?;
    let audit = AuditRecord::new(
        AuditActor::user(actor.account_id),
        AuditAction::InviteCreated,
    )
    .with_target_ref("invite", invite.id)
    .with_metadata(json!({
        "global_role": global_role_str(role),
        "expires_at": super::model::to_timestamp(expires_at)?.to_string(),
    }));
    let audit = audit_with_context(audit, &context);
    auth.record_audit_in_tx(&mut tx, &audit).await?;
    tx.commit().await.map_err(|error| map_sqlx_error(&error))?;

    let view = invite.to_view(now)?;
    let accept_url = build_one_time_link(state.config().public_url(), "/invite/", &token);
    let response = InviteCreatedResponse {
        invite: view,
        token,
        accept_url,
    };
    Ok(json_response(StatusCode::OK, &response))
}

/// Lists invites with optional status filter and keyset pagination.
async fn list_invites(
    State(state): State<AppState>,
    principal: Principal,
    ApiQuery(query): ApiQuery<InviteListQuery>,
) -> ApiResult<Response> {
    let _actor = require_admin(&principal, false)?;
    let limit = query.limit.unwrap_or(DEFAULT_PAGE_LIMIT);
    if limit == 0 || limit > MAX_PAGE_LIMIT {
        return Err(validation_failed(vec![ValidationIssue::query(
            "/limit",
            "out_of_range",
            format!("Must be between 1 and {MAX_PAGE_LIMIT}."),
        )]));
    }
    let auth = state.auth();
    let now = auth.now();
    let scope = invites_scope(query.status);
    let cursor = query
        .cursor
        .as_deref()
        .map(|raw| decode_cursor("invites", &scope, raw))
        .transpose()?;

    let mut builder = QueryBuilder::<Postgres>::new(
        "SELECT id, email, global_role, expires_at, accepted_at, accepted_by, revoked_at,          created_by, created_at, updated_at FROM invites WHERE TRUE",
    );
    if let Some(status) = query.status {
        push_status_filter(&mut builder, status, now);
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
    let mut invites = Vec::with_capacity(rows.len().min(limit_usize));
    for row in rows.iter().take(limit_usize) {
        invites.push(InviteRow::from_row(row)?);
    }
    let next_cursor = if has_more {
        invites
            .last()
            .map(|last| encode_cursor("invites", &scope, last.created_at, last.id))
            .transpose()?
    } else {
        None
    };
    let items = invites
        .iter()
        .map(|invite| invite.to_view(now))
        .collect::<ApiResult<Vec<InviteView>>>()?;
    let page = InvitePage::new(items, next_cursor);
    Ok(json_response(StatusCode::OK, &page))
}

/// Revokes a pending invite.
async fn revoke_invite(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(invite_id): Path<String>,
) -> ApiResult<Response> {
    let actor = require_admin(&principal, true)?;
    let invite_id = Uuid::parse_str(invite_id.trim()).map_err(|_| ApiError::not_found())?;
    let auth = state.auth();
    let now = auth.now();
    let mut tx = auth
        .pool()
        .begin()
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let row = sqlx::query(
        "SELECT id, email, global_role, expires_at, accepted_at, accepted_by, revoked_at,          created_by, created_at, updated_at FROM invites WHERE id = $1 FOR UPDATE",
    )
    .bind(invite_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| map_sqlx_error(&error))?
        .ok_or_else(ApiError::not_found)?;
    let invite = InviteRow::from_row(&row)?;
    if invite.accepted_at.is_some() {
        return Err(conflict("Invite has already been accepted."));
    }
    if invite.revoked_at.is_some() {
        let view = invite.to_view(now)?;
        return Ok(json_response(StatusCode::OK, &view));
    }
    if invite.expires_at <= now {
        return Err(conflict("Invite has already expired."));
    }
    let update = sqlx::query(
        "UPDATE invites SET revoked_at = $2, updated_at = $2 \
         WHERE id = $1 AND accepted_at IS NULL AND revoked_at IS NULL \
         RETURNING id, email, global_role, expires_at, accepted_at, accepted_by, revoked_at, \
         created_by, created_at, updated_at",
    )
    .bind(invite.id)
    .bind(now)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| map_sqlx_error(&error))?;
    let revoked = InviteRow::from_row(&update)?;
    let audit = AuditRecord::new(
        AuditActor::user(actor.account_id),
        AuditAction::InviteRevoked,
    )
    .with_target_ref("invite", revoked.id)
    .with_metadata(json!({ "email": revoked.email }));
    let audit = audit_with_context(audit, &context);
    auth.record_audit_in_tx(&mut tx, &audit).await?;
    tx.commit().await.map_err(|error| map_sqlx_error(&error))?;
    let view = revoked.to_view(now)?;
    Ok(json_response(StatusCode::OK, &view))
}

async fn record_accept_failure(
    auth: &crate::auth::AuthState,
    context: &RequestContext,
    reason: &str,
    invite_id: Option<Uuid>,
) -> ApiResult<()> {
    let mut record = AuditRecord::new(AuditActor::anonymous(), AuditAction::InviteAccepted)
        .with_outcome(AuditOutcome::Failure)
        .with_metadata(json!({ "reason": reason }));
    if let Some(invite_id) = invite_id {
        record = record.with_target_ref("invite", invite_id);
    }
    let record = audit_with_context(record, context);
    auth.record_audit(&record).await
}

/// Public single-use invite acceptance; creates an active account without issuing cookies.
#[allow(clippy::too_many_lines)]
async fn accept_invite(
    State(state): State<AppState>,
    context: RequestContext,
    ApiJson(request): ApiJson<InviteAcceptRequest>,
) -> ApiResult<Response> {
    let auth = state.auth();
    let now = auth.now();
    let rate_keys = vec![invite_ip_key(&context)];
    if let Err(exceeded) =
        super::http::check_rate_limits(auth, &rate_keys, INVITE_ACCEPT_RATE_LIMIT, now)
    {
        return Err(rate_limited_error(auth, &context, "invite_accept", exceeded).await?);
    }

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

    let password_hash = auth
        .password_hasher()
        .hash(&request.password)
        .map_err(map_password_error)?;
    let token_hash = hash_secret(&request.token);
    let account_id = Uuid::now_v7();

    let mut tx = auth
        .pool()
        .begin()
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let row = sqlx::query(
        "SELECT id, email, global_role, expires_at, accepted_at, accepted_by, revoked_at,          created_by, created_at, updated_at FROM invites WHERE token_hash = $1 FOR UPDATE",
    )
    .bind(&token_hash)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| map_sqlx_error(&error))?;
    let Some(row) = row else {
        drop(tx);
        record_rate_limit_events(auth, &rate_keys, INVITE_ACCEPT_RATE_LIMIT, now);
        record_accept_failure(auth, &context, "invalid_token", None).await?;
        return Err(invalid_one_time_token_error("/token"));
    };
    let invite = InviteRow::from_row(&row)?;
    let invalid_reason = if invite.accepted_at.is_some() {
        Some("already_accepted")
    } else if invite.revoked_at.is_some() {
        Some("revoked")
    } else if invite.expires_at <= now {
        Some("expired")
    } else {
        None
    };
    if let Some(reason) = invalid_reason {
        let invite_id = invite.id;
        drop(tx);
        record_rate_limit_events(auth, &rate_keys, INVITE_ACCEPT_RATE_LIMIT, now);
        record_accept_failure(auth, &context, reason, Some(invite_id)).await?;
        return Err(invalid_one_time_token_error("/token"));
    }

    let email = normalize_email(&invite.email);
    let email_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM accounts WHERE lower(email) = $1)")
            .bind(&email)
            .fetch_one(tx.as_mut())
            .await
            .map_err(|error| map_sqlx_error(&error))?;
    if email_exists {
        let invite_id = invite.id;
        drop(tx);
        record_rate_limit_events(auth, &rate_keys, INVITE_ACCEPT_RATE_LIMIT, now);
        record_accept_failure(auth, &context, "email_exists", Some(invite_id)).await?;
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
        .bind(global_role_str(invite.global_role))
        .bind(now)
        .fetch_one(tx.as_mut())
        .await;
    let account_row = match insert {
        Ok(row) => row,
        Err(error) => {
            let constraint = constraint_name(&error);
            if let Some(reason) = match constraint.as_deref() {
                Some("accounts_email_lower_key") => Some("email_exists"),
                Some("accounts_single_active_owner_key") => Some("owner_exists"),
                _ => None,
            } {
                let invite_id = invite.id;
                drop(tx);
                record_rate_limit_events(auth, &rate_keys, INVITE_ACCEPT_RATE_LIMIT, now);
                record_accept_failure(auth, &context, reason, Some(invite_id)).await?;
                return Err(conflict("An account with this email already exists."));
            }
            return Err(map_sqlx_error(&error));
        }
    };
    let accepted = sqlx::query(
        "UPDATE invites SET accepted_at = $2, accepted_by = $3, updated_at = $2 \
         WHERE id = $1 AND accepted_at IS NULL",
    )
    .bind(invite.id)
    .bind(now)
    .bind(account_id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| map_sqlx_error(&error))?;
    if accepted.rows_affected() != 1 {
        let invite_id = invite.id;
        drop(tx);
        record_rate_limit_events(auth, &rate_keys, INVITE_ACCEPT_RATE_LIMIT, now);
        record_accept_failure(auth, &context, "already_accepted", Some(invite_id)).await?;
        return Err(invalid_one_time_token_error("/token"));
    }

    let accept_audit = AuditRecord::new(AuditActor::user(account_id), AuditAction::InviteAccepted)
        .with_target_ref("invite", invite.id)
        .with_metadata(json!({
            "account_id": account_id.to_string(),
            "global_role": global_role_str(invite.global_role),
        }));
    let accept_audit = audit_with_context(accept_audit, &context);
    auth.record_audit_in_tx(&mut tx, &accept_audit).await?;
    let account_audit = AuditRecord::new(AuditActor::user(account_id), AuditAction::AccountCreated)
        .with_target_ref("account", account_id)
        .with_metadata(json!({
            "global_role": global_role_str(invite.global_role),
            "status": "active",
            "source": "invite",
        }));
    let account_audit = audit_with_context(account_audit, &context);
    auth.record_audit_in_tx(&mut tx, &account_audit).await?;
    tx.commit().await.map_err(|error| map_sqlx_error(&error))?;
    clear_rate_limits(auth, &rate_keys);

    let account_row = AccountRow::from_row(&account_row)?;
    let account: AccountView = account_row.to_view()?;
    let response = InviteAcceptResponse { account };
    Ok(json_response(StatusCode::OK, &response))
}

/// Router registration for invite endpoints (merged by the module router).
pub(crate) fn router() -> axum::Router<AppState> {
    use axum::routing::{delete, get, post};
    axum::Router::new()
        .route("/api/v1/invites", get(list_invites).post(create_invite))
        .route("/api/v1/invites/{invite_id}", delete(revoke_invite))
        .route("/api/v1/auth/invite/accept", post(accept_invite))
}

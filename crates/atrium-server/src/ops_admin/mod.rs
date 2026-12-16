//! Read-only Atrium Ops admin metadata API (P7-02).
//!
//! Routes (all GET-only, owner/admin sessions or PATs owned by an owner/admin account with
//! `ops:read`/`ops:admin`; read-only PATs allowed; agent tokens rejected):
//!
//! - `GET /api/v1/ops/admin/accounts` — safe account lookup (no password hashes)
//! - `GET /api/v1/ops/admin/pats` — paginated PAT metadata across accounts (no hashes/tokens)
//! - `GET /api/v1/ops/admin/agent-tokens` — paginated agent-token metadata (no hashes/secrets)
//! - `GET /api/v1/ops/admin/sessions` — paginated session metadata (no token/CSRF hashes)
//! - `GET /api/v1/ops/admin/audit-events` — redacted audit event read over P1-08 repository
//!
//! These endpoints are strictly read-only: no mutation, audit or event rows are written. Auth
//! and role checks reuse [`crate::api::access::require_actor`], [`crate::authz::AccessPolicy`]
//! and the shared PAT scope helpers from P1-05. Audit reads reuse
//! [`crate::audit::AuditRepository`]. The existing P1 token/session repositories do not expose
//! cross-account keyset listings, so the admin projections live here; they select only safe
//! metadata columns and never `token_hash`/`csrf_token_hash`/`password_hash`. All returned text
//! and metadata are defensively redacted and bounded before serialization.

use std::collections::HashMap;

use atrium_contracts::auth::{AccountStatus, GlobalRole, PrincipalKind};
use atrium_contracts::common::DEFAULT_PAGE_LIMIT;
use atrium_contracts::ops::OpsProjectAllowlistView;
use atrium_contracts::ops_admin::{
    OpsAdminAccountListQuery, OpsAdminAccountPage, OpsAdminAccountView,
    OpsAdminAgentTokenListQuery, OpsAdminAgentTokenPage, OpsAdminAgentTokenView,
    OpsAdminAuditActorType, OpsAdminAuditEventListQuery, OpsAdminAuditEventPage,
    OpsAdminAuditEventView, OpsAdminAuditOutcome, OpsAdminPatListQuery, OpsAdminPatPage,
    OpsAdminPatView, OpsAdminSessionListQuery, OpsAdminSessionPage, OpsAdminSessionState,
    OpsAdminSessionView, OpsAdminTokenState,
};
use atrium_contracts::projects::ProjectStatus;
use atrium_contracts::scopes::Scope;
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::{Validate, ValidationIssue};
use axum::Router;
use axum::extract::{Request, State};
use axum::http::Uri;
use axum::response::Response;
use axum::routing::get;
use sha2::{Digest, Sha256};
use sqlx::postgres::PgRow;
use sqlx::{PgPool, Postgres, QueryBuilder, Row};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::AppState;
use crate::api::access::require_actor;
use crate::api::http::{
    CursorPosition, database_error, datetime_from_micros, datetime_from_timestamp, decode_cursor,
    encode_cursor, forbidden_error, insufficient_scope_error, internal_error, json_ok,
    parse_query_pairs, parse_query_u32, parse_query_uuid, query_validation_failed,
    reject_unknown_query, single_query_value, timestamp_from_datetime,
};
use crate::audit::{AuditError, AuditOutcome, AuditQuery, AuditRepository};
use crate::auth::Principal;
use crate::authz::{AccessPolicy, GlobalCapability};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::tokens::principal_has_any_scope;

/// PAT scopes accepted for read-only Ops admin metadata routes.
pub const OPS_ADMIN_READ_SCOPES: &[&str] = &["ops:read", "ops:admin"];

const ACCOUNT_QUERY_PARAMS: &[&str] = &["limit", "cursor", "q", "status", "global_role"];
const TOKEN_QUERY_PARAMS: &[&str] = &["limit", "cursor", "status", "account_id"];
const SESSION_QUERY_PARAMS: &[&str] = &["limit", "cursor", "status", "account_id"];
const AUDIT_QUERY_PARAMS: &[&str] = &[
    "limit",
    "cursor",
    "account_id",
    "action",
    "project_id",
    "outcome",
    "created_after",
    "created_before",
];

/// Returns the Ops admin metadata router merged by [`crate::build_router`].
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/ops/admin/accounts", get(list_accounts))
        .route("/api/v1/ops/admin/pats", get(list_pats))
        .route("/api/v1/ops/admin/agent-tokens", get(list_agent_tokens))
        .route("/api/v1/ops/admin/sessions", get(list_sessions))
        .route("/api/v1/ops/admin/audit-events", get(list_audit_events))
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

fn require_ops_reader(principal: &Principal) -> ApiResult<()> {
    let actor = require_actor(principal)?;
    if matches!(principal.kind, PrincipalKind::AgentToken) {
        return Err(insufficient_scope_error(
            "Agent tokens are restricted to worker routes.",
        ));
    }
    if !AccessPolicy::allows_global(actor.global_role, GlobalCapability::ViewWorkers) {
        return Err(forbidden_error());
    }
    if matches!(principal.kind, PrincipalKind::Pat)
        && !principal_has_any_scope(principal, OPS_ADMIN_READ_SCOPES)
    {
        return Err(insufficient_scope_error(
            "Token lacks the required ops:read scope.",
        ));
    }
    Ok(())
}

async fn list_accounts(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    require_ops_reader(&principal)?;
    let query = parse_account_query(request.uri())?;
    let page = load_accounts(state.pool(), &query).await?;
    json_ok(&page, None)
}

async fn list_pats(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    require_ops_reader(&principal)?;
    let query = parse_pat_query(request.uri())?;
    let page = load_pats(state.pool(), &query, state.auth().now()).await?;
    json_ok(&page, None)
}

async fn list_agent_tokens(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    require_ops_reader(&principal)?;
    let query = parse_agent_token_query(request.uri())?;
    let page = load_agent_tokens(state.pool(), &query, state.auth().now()).await?;
    json_ok(&page, None)
}

async fn list_sessions(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    require_ops_reader(&principal)?;
    let query = parse_session_query(request.uri())?;
    let now = state.auth().now();
    let idle_timeout = state.auth().config().session_idle_timeout;
    let page = load_sessions(
        state.pool(),
        &query,
        now,
        idle_timeout,
        principal.session_id(),
    )
    .await?;
    json_ok(&page, None)
}

async fn list_audit_events(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    require_ops_reader(&principal)?;
    let query = parse_audit_query(request.uri())?;
    let page = load_audit_events(state.pool(), &query).await?;
    json_ok(&page, None)
}

// ---------------------------------------------------------------------------
// Query parsing (strict, unknown params rejected with 400 malformed_request)
// ---------------------------------------------------------------------------

fn parse_account_query(uri: &Uri) -> ApiResult<OpsAdminAccountListQuery> {
    let params = parse_query_pairs(uri);
    reject_unknown_query(&params, ACCOUNT_QUERY_PARAMS)?;
    let limit = parse_query_u32(&params, "limit")?;
    let cursor = single_query_value(&params, "cursor")?.map(str::to_owned);
    let q = single_query_value(&params, "q")?.map(str::to_owned);
    let status = single_query_value(&params, "status")?
        .map(|raw| parse_account_status_query(raw, "status"))
        .transpose()?;
    let global_role = single_query_value(&params, "global_role")?
        .map(|raw| parse_global_role_query(raw, "global_role"))
        .transpose()?;
    let query = OpsAdminAccountListQuery {
        limit,
        cursor,
        q,
        status,
        global_role,
    };
    query.validate().map_err(query_validation_failed)?;
    Ok(query)
}

fn parse_pat_query(uri: &Uri) -> ApiResult<OpsAdminPatListQuery> {
    let params = parse_query_pairs(uri);
    reject_unknown_query(&params, TOKEN_QUERY_PARAMS)?;
    let limit = parse_query_u32(&params, "limit")?;
    let cursor = single_query_value(&params, "cursor")?.map(str::to_owned);
    let status = single_query_value(&params, "status")?
        .map(parse_token_state_query)
        .transpose()?;
    let account_id =
        parse_query_uuid(&params, "account_id")?.map(atrium_contracts::ids::AccountId::from_uuid);
    let query = OpsAdminPatListQuery {
        limit,
        cursor,
        status,
        account_id,
    };
    query.validate().map_err(query_validation_failed)?;
    Ok(query)
}

fn parse_agent_token_query(uri: &Uri) -> ApiResult<OpsAdminAgentTokenListQuery> {
    let params = parse_query_pairs(uri);
    reject_unknown_query(&params, TOKEN_QUERY_PARAMS)?;
    let limit = parse_query_u32(&params, "limit")?;
    let cursor = single_query_value(&params, "cursor")?.map(str::to_owned);
    let status = single_query_value(&params, "status")?
        .map(parse_token_state_query)
        .transpose()?;
    let account_id =
        parse_query_uuid(&params, "account_id")?.map(atrium_contracts::ids::AccountId::from_uuid);
    let query = OpsAdminAgentTokenListQuery {
        limit,
        cursor,
        status,
        account_id,
    };
    query.validate().map_err(query_validation_failed)?;
    Ok(query)
}

fn parse_session_query(uri: &Uri) -> ApiResult<OpsAdminSessionListQuery> {
    let params = parse_query_pairs(uri);
    reject_unknown_query(&params, SESSION_QUERY_PARAMS)?;
    let limit = parse_query_u32(&params, "limit")?;
    let cursor = single_query_value(&params, "cursor")?.map(str::to_owned);
    let status = single_query_value(&params, "status")?
        .map(parse_session_state_query)
        .transpose()?;
    let account_id =
        parse_query_uuid(&params, "account_id")?.map(atrium_contracts::ids::AccountId::from_uuid);
    let query = OpsAdminSessionListQuery {
        limit,
        cursor,
        status,
        account_id,
    };
    query.validate().map_err(query_validation_failed)?;
    Ok(query)
}

fn parse_audit_query(uri: &Uri) -> ApiResult<OpsAdminAuditEventListQuery> {
    let params = parse_query_pairs(uri);
    reject_unknown_query(&params, AUDIT_QUERY_PARAMS)?;
    let limit = parse_query_u32(&params, "limit")?;
    let cursor = single_query_value(&params, "cursor")?.map(str::to_owned);
    let account_id =
        parse_query_uuid(&params, "account_id")?.map(atrium_contracts::ids::AccountId::from_uuid);
    let action = single_query_value(&params, "action")?.map(str::to_owned);
    let project_id =
        parse_query_uuid(&params, "project_id")?.map(atrium_contracts::ids::ProjectId::from_uuid);
    let outcome = single_query_value(&params, "outcome")?
        .map(parse_audit_outcome_query)
        .transpose()?;
    let created_after = single_query_value(&params, "created_after")?
        .map(|raw| parse_timestamp_query(raw, "created_after"))
        .transpose()?;
    let created_before = single_query_value(&params, "created_before")?
        .map(|raw| parse_timestamp_query(raw, "created_before"))
        .transpose()?;
    let query = OpsAdminAuditEventListQuery {
        limit,
        cursor,
        account_id,
        action: action.map(|value| value.trim().to_owned()),
        project_id,
        outcome,
        created_after,
        created_before,
    };
    query.validate().map_err(query_validation_failed)?;
    if query.action.as_deref().is_some_and(str::is_empty) {
        return Err(query_validation_failed(vec![ValidationIssue::query(
            "/action",
            "invalid_format",
            "Must not be blank.",
        )]));
    }
    Ok(query)
}

fn parse_account_status_query(raw: &str, name: &str) -> ApiResult<AccountStatus> {
    match raw.trim() {
        "active" => Ok(AccountStatus::Active),
        "disabled" => Ok(AccountStatus::Disabled),
        _ => Err(query_validation_failed(vec![ValidationIssue::query(
            format!("/{name}"),
            "invalid_enum",
            "Must be one of: active, disabled.",
        )])),
    }
}

fn parse_global_role_query(raw: &str, name: &str) -> ApiResult<GlobalRole> {
    match raw.trim() {
        "owner" => Ok(GlobalRole::Owner),
        "admin" => Ok(GlobalRole::Admin),
        "member" => Ok(GlobalRole::Member),
        _ => Err(query_validation_failed(vec![ValidationIssue::query(
            format!("/{name}"),
            "invalid_enum",
            "Must be one of: owner, admin, member.",
        )])),
    }
}

fn parse_token_state_query(raw: &str) -> ApiResult<OpsAdminTokenState> {
    OpsAdminTokenState::parse(raw.trim()).ok_or_else(|| {
        query_validation_failed(vec![ValidationIssue::query(
            "/status",
            "invalid_enum",
            "Must be one of: active, revoked, expired.",
        )])
    })
}

fn parse_session_state_query(raw: &str) -> ApiResult<OpsAdminSessionState> {
    OpsAdminSessionState::parse(raw.trim()).ok_or_else(|| {
        query_validation_failed(vec![ValidationIssue::query(
            "/status",
            "invalid_enum",
            "Must be one of: active, idle_expired, expired, revoked, account_disabled.",
        )])
    })
}

fn parse_audit_outcome_query(raw: &str) -> ApiResult<OpsAdminAuditOutcome> {
    OpsAdminAuditOutcome::parse(raw.trim()).ok_or_else(|| {
        query_validation_failed(vec![ValidationIssue::query(
            "/outcome",
            "invalid_enum",
            "Must be one of: success, failure, denied.",
        )])
    })
}

fn parse_timestamp_query(raw: &str, name: &str) -> ApiResult<Timestamp> {
    Timestamp::parse(raw.trim()).map_err(|_| {
        query_validation_failed(vec![ValidationIssue::query(
            format!("/{name}"),
            "invalid_format",
            "Must be a UTC RFC 3339 timestamp with millisecond precision (YYYY-MM-DDTHH:MM:SS.sssZ).",
        )])
    })
}

fn cursor_scope<T: serde::Serialize>(name: &str, query: &T) -> String {
    let canonical = serde_json::to_vec(query).unwrap_or_default();
    let digest = Sha256::digest(&canonical);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }
    format!("ops_admin:{name}:v1:{hex}")
}

fn decode_time_cursor(cursor: &str, scope: &str) -> ApiResult<(OffsetDateTime, Uuid)> {
    let position = decode_cursor(cursor, scope)?;
    let created_at = datetime_from_micros(position.key)?;
    Ok((created_at, position.id))
}

fn encode_time_cursor(scope: &str, created_at: OffsetDateTime, id: Uuid) -> ApiResult<String> {
    encode_cursor(
        scope,
        CursorPosition {
            key: crate::api::http::datetime_micros(created_at)?,
            id,
        },
    )
}

// ---------------------------------------------------------------------------
// Safe projection helpers
// ---------------------------------------------------------------------------

fn redact_bounded(input: &str, max_chars: usize) -> String {
    let redacted = atrium_core::redaction::RedactionConfig::new().redact_text(input);
    atrium_core::redaction::bound_text(&redacted, max_chars)
}

fn redact_optional(input: Option<String>, max_chars: usize) -> Option<String> {
    input.and_then(|value| {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(redact_bounded(trimmed, max_chars))
        }
    })
}

fn account_status_str(status: AccountStatus) -> &'static str {
    match status {
        AccountStatus::Active => "active",
        AccountStatus::Disabled => "disabled",
    }
}

fn global_role_str(role: GlobalRole) -> &'static str {
    match role {
        GlobalRole::Owner => "owner",
        GlobalRole::Admin => "admin",
        GlobalRole::Member => "member",
    }
}

fn parse_account_status(raw: &str) -> ApiResult<AccountStatus> {
    match raw {
        "active" => Ok(AccountStatus::Active),
        "disabled" => Ok(AccountStatus::Disabled),
        _ => Err(internal_error(
            "stored account status is malformed",
            &"account status enum",
        )),
    }
}

fn parse_global_role(raw: &str) -> ApiResult<GlobalRole> {
    match raw {
        "owner" => Ok(GlobalRole::Owner),
        "admin" => Ok(GlobalRole::Admin),
        "member" => Ok(GlobalRole::Member),
        _ => Err(internal_error(
            "stored global role is malformed",
            &"global role enum",
        )),
    }
}

fn parse_project_status(raw: &str) -> ApiResult<ProjectStatus> {
    match raw {
        "active" => Ok(ProjectStatus::Active),
        "archived" => Ok(ProjectStatus::Archived),
        _ => Err(internal_error(
            "stored project status is malformed",
            &"project status enum",
        )),
    }
}

fn parse_scopes(raw: Vec<String>) -> ApiResult<Vec<Scope>> {
    raw.into_iter()
        .map(|value| {
            Scope::parse(&value).map_err(|_| {
                internal_error("stored token scopes are malformed", &"token scope syntax")
            })
        })
        .collect()
}

fn token_state(
    revoked_at: Option<OffsetDateTime>,
    expires_at: Option<OffsetDateTime>,
    now: OffsetDateTime,
) -> OpsAdminTokenState {
    if revoked_at.is_some() {
        OpsAdminTokenState::Revoked
    } else if expires_at.is_some_and(|expires| expires <= now) {
        OpsAdminTokenState::Expired
    } else {
        OpsAdminTokenState::Active
    }
}

async fn load_project_allowlists(
    pool: &PgPool,
    table: &str,
    token_ids: &[Uuid],
) -> ApiResult<HashMap<Uuid, Vec<OpsProjectAllowlistView>>> {
    let mut map: HashMap<Uuid, Vec<OpsProjectAllowlistView>> = HashMap::new();
    if token_ids.is_empty() {
        return Ok(map);
    }
    let sql = format!(
        "SELECT tp.token_id, p.id, p.name, p.status \
         FROM {table} tp JOIN projects p ON p.id = tp.project_id \
         WHERE tp.token_id = ANY($1) ORDER BY p.id ASC"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(token_ids)
        .fetch_all(pool)
        .await
        .map_err(|error| database_error(&error))?;
    for row in &rows {
        let token_id: Uuid = row.try_get("token_id").map_err(|e| database_error(&e))?;
        let project_id: Uuid = row.try_get("id").map_err(|e| database_error(&e))?;
        let name: String = row.try_get("name").map_err(|e| database_error(&e))?;
        let status_raw: String = row.try_get("status").map_err(|e| database_error(&e))?;
        map.entry(token_id)
            .or_default()
            .push(OpsProjectAllowlistView {
                project_id: atrium_contracts::ids::ProjectId::from_uuid(project_id),
                name: redact_bounded(&name, 200),
                status: parse_project_status(&status_raw)?,
            });
    }
    Ok(map)
}

// ---------------------------------------------------------------------------
// Accounts
// ---------------------------------------------------------------------------

async fn load_accounts(
    pool: &PgPool,
    query: &OpsAdminAccountListQuery,
) -> ApiResult<OpsAdminAccountPage> {
    let limit = query.limit.unwrap_or(DEFAULT_PAGE_LIMIT);
    let mut scoped = query.clone();
    scoped.limit = None;
    scoped.cursor = None;
    let scope = cursor_scope("accounts", &scoped);
    let cursor = query
        .cursor
        .as_deref()
        .map(|raw| decode_time_cursor(raw, &scope))
        .transpose()?;

    let mut builder = QueryBuilder::<Postgres>::new(
        "SELECT id, email, display_name, global_role, status, created_at, updated_at \
         FROM accounts WHERE TRUE",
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
    if let Some(search) = query
        .q
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_ascii_lowercase)
    {
        builder
            .push(" AND (strpos(lower(email), ")
            .push_bind(search.clone())
            .push(") > 0 OR strpos(lower(display_name), ")
            .push_bind(search)
            .push(") > 0)");
    }
    if let Some((created_at, id)) = cursor {
        builder
            .push(" AND (created_at, id) < (")
            .push_bind(created_at)
            .push(", ")
            .push_bind(id)
            .push(")");
    }
    builder
        .push(" ORDER BY created_at DESC, id DESC LIMIT ")
        .push_bind(i64::from(limit) + 1);
    let rows = builder
        .build()
        .fetch_all(pool)
        .await
        .map_err(|error| database_error(&error))?;
    let page_size = usize::try_from(limit).map_err(|_| ApiError::internal_error())?;
    let has_more = rows.len() > page_size;
    let mut items = Vec::with_capacity(rows.len().min(page_size));
    for row in rows.iter().take(page_size) {
        items.push(map_account_row(row)?);
    }
    let next_cursor = if has_more {
        rows.get(page_size.saturating_sub(1))
            .map(|row| {
                let created_at: OffsetDateTime =
                    row.try_get("created_at").map_err(|e| database_error(&e))?;
                let id: Uuid = row.try_get("id").map_err(|e| database_error(&e))?;
                encode_time_cursor(&scope, created_at, id)
            })
            .transpose()?
    } else {
        None
    };
    Ok(OpsAdminAccountPage::new(items, next_cursor))
}

fn map_account_row(row: &PgRow) -> ApiResult<OpsAdminAccountView> {
    let id: Uuid = row.try_get("id").map_err(|e| database_error(&e))?;
    let email: String = row.try_get("email").map_err(|e| database_error(&e))?;
    let display_name: String = row
        .try_get("display_name")
        .map_err(|e| database_error(&e))?;
    let role_raw: String = row.try_get("global_role").map_err(|e| database_error(&e))?;
    let status_raw: String = row.try_get("status").map_err(|e| database_error(&e))?;
    let created_at: OffsetDateTime = row.try_get("created_at").map_err(|e| database_error(&e))?;
    let updated_at: OffsetDateTime = row.try_get("updated_at").map_err(|e| database_error(&e))?;
    Ok(OpsAdminAccountView {
        id: atrium_contracts::ids::AccountId::from_uuid(id),
        email: redact_bounded(&email, 254),
        display_name: redact_bounded(&display_name, 120),
        global_role: parse_global_role(&role_raw)?,
        status: parse_account_status(&status_raw)?,
        created_at: timestamp_from_datetime(created_at)?,
        updated_at: timestamp_from_datetime(updated_at)?,
    })
}

// ---------------------------------------------------------------------------
// Personal access tokens
// ---------------------------------------------------------------------------

async fn load_pats(
    pool: &PgPool,
    query: &OpsAdminPatListQuery,
    now: OffsetDateTime,
) -> ApiResult<OpsAdminPatPage> {
    let limit = query.limit.unwrap_or(DEFAULT_PAGE_LIMIT);
    let mut scoped = query.clone();
    scoped.limit = None;
    scoped.cursor = None;
    let scope = cursor_scope("pats", &scoped);
    let cursor = query
        .cursor
        .as_deref()
        .map(|raw| decode_time_cursor(raw, &scope))
        .transpose()?;

    let mut builder = QueryBuilder::<Postgres>::new(
        "SELECT t.id, t.account_id, a.email AS account_email, \
         a.display_name AS account_display_name, a.global_role AS account_global_role, \
         t.name, t.token_prefix, t.scopes, t.read_only, t.expires_at, t.last_used_at, \
         t.revoked_at, t.created_at, t.updated_at \
         FROM personal_access_tokens t JOIN accounts a ON a.id = t.account_id WHERE TRUE",
    );
    if let Some(account_id) = query.account_id {
        builder
            .push(" AND t.account_id = ")
            .push_bind(account_id.as_uuid());
    }
    push_token_state_filter(&mut builder, query.status, now, "t");
    if let Some((created_at, id)) = cursor {
        builder
            .push(" AND (t.created_at, t.id) < (")
            .push_bind(created_at)
            .push(", ")
            .push_bind(id)
            .push(")");
    }
    builder
        .push(" ORDER BY t.created_at DESC, t.id DESC LIMIT ")
        .push_bind(i64::from(limit) + 1);
    let rows = builder
        .build()
        .fetch_all(pool)
        .await
        .map_err(|error| database_error(&error))?;
    let page_size = usize::try_from(limit).map_err(|_| ApiError::internal_error())?;
    let has_more = rows.len() > page_size;
    let mut token_ids = Vec::with_capacity(rows.len().min(page_size));
    for row in rows.iter().take(page_size) {
        let id: Uuid = row.try_get("id").map_err(|e| database_error(&e))?;
        token_ids.push(id);
    }
    let allowlists =
        load_project_allowlists(pool, "personal_access_token_projects", &token_ids).await?;
    let mut items = Vec::with_capacity(token_ids.len());
    for row in rows.iter().take(page_size) {
        let id: Uuid = row.try_get("id").map_err(|e| database_error(&e))?;
        let projects = allowlists.get(&id).cloned().unwrap_or_default();
        items.push(map_pat_row(row, projects, now)?);
    }
    let next_cursor = if has_more {
        rows.get(page_size.saturating_sub(1))
            .map(|row| {
                let created_at: OffsetDateTime =
                    row.try_get("created_at").map_err(|e| database_error(&e))?;
                let id: Uuid = row.try_get("id").map_err(|e| database_error(&e))?;
                encode_time_cursor(&scope, created_at, id)
            })
            .transpose()?
    } else {
        None
    };
    Ok(OpsAdminPatPage::new(items, next_cursor))
}

fn push_token_state_filter(
    builder: &mut QueryBuilder<Postgres>,
    status: Option<OpsAdminTokenState>,
    now: OffsetDateTime,
    alias: &str,
) {
    match status {
        Some(OpsAdminTokenState::Active) => {
            builder
                .push(format!(" AND {alias}.revoked_at IS NULL AND ({alias}.expires_at IS NULL OR {alias}.expires_at > "))
                .push_bind(now)
                .push(")");
        }
        Some(OpsAdminTokenState::Revoked) => {
            builder.push(format!(" AND {alias}.revoked_at IS NOT NULL"));
        }
        Some(OpsAdminTokenState::Expired) => {
            builder
                .push(format!(" AND {alias}.revoked_at IS NULL AND {alias}.expires_at IS NOT NULL AND {alias}.expires_at <= "))
                .push_bind(now);
        }
        None => {}
    }
}

fn map_pat_row(
    row: &PgRow,
    projects: Vec<OpsProjectAllowlistView>,
    now: OffsetDateTime,
) -> ApiResult<OpsAdminPatView> {
    let id: Uuid = row.try_get("id").map_err(|e| database_error(&e))?;
    let account_id: Uuid = row.try_get("account_id").map_err(|e| database_error(&e))?;
    let account_email: String = row
        .try_get("account_email")
        .map_err(|e| database_error(&e))?;
    let account_display_name: String = row
        .try_get("account_display_name")
        .map_err(|e| database_error(&e))?;
    let role_raw: String = row
        .try_get("account_global_role")
        .map_err(|e| database_error(&e))?;
    let name: String = row.try_get("name").map_err(|e| database_error(&e))?;
    let token_prefix: String = row
        .try_get("token_prefix")
        .map_err(|e| database_error(&e))?;
    let scopes_raw: Vec<String> = row.try_get("scopes").map_err(|e| database_error(&e))?;
    let read_only: bool = row.try_get("read_only").map_err(|e| database_error(&e))?;
    let expires_at: Option<OffsetDateTime> =
        row.try_get("expires_at").map_err(|e| database_error(&e))?;
    let last_used_at: Option<OffsetDateTime> = row
        .try_get("last_used_at")
        .map_err(|e| database_error(&e))?;
    let revoked_at: Option<OffsetDateTime> =
        row.try_get("revoked_at").map_err(|e| database_error(&e))?;
    let created_at: OffsetDateTime = row.try_get("created_at").map_err(|e| database_error(&e))?;
    let updated_at: OffsetDateTime = row.try_get("updated_at").map_err(|e| database_error(&e))?;
    let project_ids = projects.iter().map(|project| project.project_id).collect();
    Ok(OpsAdminPatView {
        id: atrium_contracts::ids::PatId::from_uuid(id),
        account_id: atrium_contracts::ids::AccountId::from_uuid(account_id),
        account_email: redact_bounded(&account_email, 254),
        account_display_name: redact_bounded(&account_display_name, 120),
        account_global_role: parse_global_role(&role_raw)?,
        name: redact_bounded(&name, 120),
        token_prefix,
        scopes: parse_scopes(scopes_raw)?,
        read_only,
        state: token_state(revoked_at, expires_at, now),
        project_ids,
        projects,
        expires_at: expires_at.map(timestamp_from_datetime).transpose()?,
        last_used_at: last_used_at.map(timestamp_from_datetime).transpose()?,
        revoked_at: revoked_at.map(timestamp_from_datetime).transpose()?,
        created_at: timestamp_from_datetime(created_at)?,
        updated_at: timestamp_from_datetime(updated_at)?,
    })
}

// ---------------------------------------------------------------------------
// Agent tokens
// ---------------------------------------------------------------------------

async fn load_agent_tokens(
    pool: &PgPool,
    query: &OpsAdminAgentTokenListQuery,
    now: OffsetDateTime,
) -> ApiResult<OpsAdminAgentTokenPage> {
    let limit = query.limit.unwrap_or(DEFAULT_PAGE_LIMIT);
    let mut scoped = query.clone();
    scoped.limit = None;
    scoped.cursor = None;
    let scope = cursor_scope("agent-tokens", &scoped);
    let cursor = query
        .cursor
        .as_deref()
        .map(|raw| decode_time_cursor(raw, &scope))
        .transpose()?;

    let mut builder = QueryBuilder::<Postgres>::new(
        "SELECT t.id, t.name, t.token_prefix, t.scopes, t.expires_at, t.last_used_at, \
         t.revoked_at, t.created_by, t.created_at, t.updated_at, t.worker_id, \
         a.email AS creator_email, a.display_name AS creator_display_name \
         FROM agent_tokens t JOIN accounts a ON a.id = t.created_by WHERE TRUE",
    );
    if let Some(account_id) = query.account_id {
        builder
            .push(" AND t.created_by = ")
            .push_bind(account_id.as_uuid());
    }
    push_token_state_filter(&mut builder, query.status, now, "t");
    if let Some((created_at, id)) = cursor {
        builder
            .push(" AND (t.created_at, t.id) < (")
            .push_bind(created_at)
            .push(", ")
            .push_bind(id)
            .push(")");
    }
    builder
        .push(" ORDER BY t.created_at DESC, t.id DESC LIMIT ")
        .push_bind(i64::from(limit) + 1);
    let rows = builder
        .build()
        .fetch_all(pool)
        .await
        .map_err(|error| database_error(&error))?;
    let page_size = usize::try_from(limit).map_err(|_| ApiError::internal_error())?;
    let has_more = rows.len() > page_size;
    let mut token_ids = Vec::with_capacity(rows.len().min(page_size));
    for row in rows.iter().take(page_size) {
        let id: Uuid = row.try_get("id").map_err(|e| database_error(&e))?;
        token_ids.push(id);
    }
    let allowlists = load_project_allowlists(pool, "agent_token_projects", &token_ids).await?;
    let mut items = Vec::with_capacity(token_ids.len());
    for row in rows.iter().take(page_size) {
        let id: Uuid = row.try_get("id").map_err(|e| database_error(&e))?;
        let projects = allowlists.get(&id).cloned().unwrap_or_default();
        items.push(map_agent_token_row(row, projects, now)?);
    }
    let next_cursor = if has_more {
        rows.get(page_size.saturating_sub(1))
            .map(|row| {
                let created_at: OffsetDateTime =
                    row.try_get("created_at").map_err(|e| database_error(&e))?;
                let id: Uuid = row.try_get("id").map_err(|e| database_error(&e))?;
                encode_time_cursor(&scope, created_at, id)
            })
            .transpose()?
    } else {
        None
    };
    Ok(OpsAdminAgentTokenPage::new(items, next_cursor))
}

fn map_agent_token_row(
    row: &PgRow,
    projects: Vec<OpsProjectAllowlistView>,
    now: OffsetDateTime,
) -> ApiResult<OpsAdminAgentTokenView> {
    let id: Uuid = row.try_get("id").map_err(|e| database_error(&e))?;
    let name: String = row.try_get("name").map_err(|e| database_error(&e))?;
    let token_prefix: String = row
        .try_get("token_prefix")
        .map_err(|e| database_error(&e))?;
    let scopes_raw: Vec<String> = row.try_get("scopes").map_err(|e| database_error(&e))?;
    let expires_at: Option<OffsetDateTime> =
        row.try_get("expires_at").map_err(|e| database_error(&e))?;
    let last_used_at: Option<OffsetDateTime> = row
        .try_get("last_used_at")
        .map_err(|e| database_error(&e))?;
    let revoked_at: Option<OffsetDateTime> =
        row.try_get("revoked_at").map_err(|e| database_error(&e))?;
    let created_by: Uuid = row.try_get("created_by").map_err(|e| database_error(&e))?;
    let created_at: OffsetDateTime = row.try_get("created_at").map_err(|e| database_error(&e))?;
    let updated_at: OffsetDateTime = row.try_get("updated_at").map_err(|e| database_error(&e))?;
    let worker_id: Option<Uuid> = row.try_get("worker_id").map_err(|e| database_error(&e))?;
    let creator_email: String = row
        .try_get("creator_email")
        .map_err(|e| database_error(&e))?;
    let creator_display_name: String = row
        .try_get("creator_display_name")
        .map_err(|e| database_error(&e))?;
    let project_ids = projects.iter().map(|project| project.project_id).collect();
    Ok(OpsAdminAgentTokenView {
        id: atrium_contracts::ids::AgentTokenId::from_uuid(id),
        name: redact_bounded(&name, 120),
        token_prefix,
        scopes: parse_scopes(scopes_raw)?,
        state: token_state(revoked_at, expires_at, now),
        worker_id: worker_id.map(atrium_contracts::ids::WorkerId::from_uuid),
        project_ids,
        projects,
        created_by: atrium_contracts::ids::AccountId::from_uuid(created_by),
        created_by_email: redact_bounded(&creator_email, 254),
        created_by_display_name: redact_bounded(&creator_display_name, 120),
        expires_at: expires_at.map(timestamp_from_datetime).transpose()?,
        last_used_at: last_used_at.map(timestamp_from_datetime).transpose()?,
        revoked_at: revoked_at.map(timestamp_from_datetime).transpose()?,
        created_at: timestamp_from_datetime(created_at)?,
        updated_at: timestamp_from_datetime(updated_at)?,
    })
}

// ---------------------------------------------------------------------------
// Sessions
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn push_session_state_filter(
    builder: &mut QueryBuilder<Postgres>,
    status: Option<OpsAdminSessionState>,
    now: OffsetDateTime,
    idle_cutoff: OffsetDateTime,
) {
    match status {
        Some(OpsAdminSessionState::Revoked) => {
            builder.push(" AND s.revoked_at IS NOT NULL");
        }
        Some(OpsAdminSessionState::Expired) => {
            builder
                .push(" AND s.revoked_at IS NULL AND s.expires_at <= ")
                .push_bind(now);
        }
        Some(OpsAdminSessionState::IdleExpired) => {
            builder
                .push(" AND s.revoked_at IS NULL AND s.expires_at > ")
                .push_bind(now)
                .push(" AND s.last_seen_at <= ")
                .push_bind(idle_cutoff);
        }
        Some(OpsAdminSessionState::AccountDisabled) => {
            builder
                .push(" AND s.revoked_at IS NULL AND s.expires_at > ")
                .push_bind(now)
                .push(" AND s.last_seen_at > ")
                .push_bind(idle_cutoff)
                .push(" AND a.status <> 'active'");
        }
        Some(OpsAdminSessionState::Active) => {
            builder
                .push(" AND s.revoked_at IS NULL AND s.expires_at > ")
                .push_bind(now)
                .push(" AND s.last_seen_at > ")
                .push_bind(idle_cutoff)
                .push(" AND a.status = 'active'");
        }
        None => {}
    }
}

fn session_state(
    revoked_at: Option<OffsetDateTime>,
    expires_at: OffsetDateTime,
    last_seen_at: OffsetDateTime,
    account_status: AccountStatus,
    now: OffsetDateTime,
    idle_timeout: Duration,
) -> OpsAdminSessionState {
    if revoked_at.is_some() {
        OpsAdminSessionState::Revoked
    } else if now >= expires_at {
        OpsAdminSessionState::Expired
    } else if now - last_seen_at >= idle_timeout {
        OpsAdminSessionState::IdleExpired
    } else if account_status != AccountStatus::Active {
        OpsAdminSessionState::AccountDisabled
    } else {
        OpsAdminSessionState::Active
    }
}

#[allow(clippy::too_many_lines)]
async fn load_sessions(
    pool: &PgPool,
    query: &OpsAdminSessionListQuery,
    now: OffsetDateTime,
    idle_timeout: Duration,
    current_session_id: Option<Uuid>,
) -> ApiResult<OpsAdminSessionPage> {
    let limit = query.limit.unwrap_or(DEFAULT_PAGE_LIMIT);
    let mut scoped = query.clone();
    scoped.limit = None;
    scoped.cursor = None;
    let scope = cursor_scope("sessions", &scoped);
    let cursor = query
        .cursor
        .as_deref()
        .map(|raw| decode_time_cursor(raw, &scope))
        .transpose()?;
    let idle_cutoff = now - idle_timeout;

    let mut builder = QueryBuilder::<Postgres>::new(
        "SELECT s.id, s.account_id, a.email AS account_email, \
         a.display_name AS account_display_name, a.global_role AS account_global_role, \
         a.status AS account_status, s.created_at, s.expires_at, s.last_seen_at, \
         s.revoked_at, s.ip_address, s.user_agent \
         FROM sessions s JOIN accounts a ON a.id = s.account_id WHERE TRUE",
    );
    if let Some(account_id) = query.account_id {
        builder
            .push(" AND s.account_id = ")
            .push_bind(account_id.as_uuid());
    }
    push_session_state_filter(&mut builder, query.status, now, idle_cutoff);
    if let Some((created_at, id)) = cursor {
        builder
            .push(" AND (s.created_at, s.id) < (")
            .push_bind(created_at)
            .push(", ")
            .push_bind(id)
            .push(")");
    }
    builder
        .push(" ORDER BY s.created_at DESC, s.id DESC LIMIT ")
        .push_bind(i64::from(limit) + 1);
    let rows = builder
        .build()
        .fetch_all(pool)
        .await
        .map_err(|error| database_error(&error))?;
    let page_size = usize::try_from(limit).map_err(|_| ApiError::internal_error())?;
    let has_more = rows.len() > page_size;
    let mut items = Vec::with_capacity(rows.len().min(page_size));
    for row in rows.iter().take(page_size) {
        items.push(map_session_row(row, now, idle_timeout, current_session_id)?);
    }
    let next_cursor = if has_more {
        rows.get(page_size.saturating_sub(1))
            .map(|row| {
                let created_at: OffsetDateTime =
                    row.try_get("created_at").map_err(|e| database_error(&e))?;
                let id: Uuid = row.try_get("id").map_err(|e| database_error(&e))?;
                encode_time_cursor(&scope, created_at, id)
            })
            .transpose()?
    } else {
        None
    };
    Ok(OpsAdminSessionPage::new(items, next_cursor))
}

fn map_session_row(
    row: &PgRow,
    now: OffsetDateTime,
    idle_timeout: Duration,
    current_session_id: Option<Uuid>,
) -> ApiResult<OpsAdminSessionView> {
    let id: Uuid = row.try_get("id").map_err(|e| database_error(&e))?;
    let account_id: Uuid = row.try_get("account_id").map_err(|e| database_error(&e))?;
    let account_email: String = row
        .try_get("account_email")
        .map_err(|e| database_error(&e))?;
    let account_display_name: String = row
        .try_get("account_display_name")
        .map_err(|e| database_error(&e))?;
    let role_raw: String = row
        .try_get("account_global_role")
        .map_err(|e| database_error(&e))?;
    let status_raw: String = row
        .try_get("account_status")
        .map_err(|e| database_error(&e))?;
    let created_at: OffsetDateTime = row.try_get("created_at").map_err(|e| database_error(&e))?;
    let expires_at: OffsetDateTime = row.try_get("expires_at").map_err(|e| database_error(&e))?;
    let last_seen_at: OffsetDateTime = row
        .try_get("last_seen_at")
        .map_err(|e| database_error(&e))?;
    let revoked_at: Option<OffsetDateTime> =
        row.try_get("revoked_at").map_err(|e| database_error(&e))?;
    let ip_address: Option<String> = row.try_get("ip_address").map_err(|e| database_error(&e))?;
    let user_agent: Option<String> = row.try_get("user_agent").map_err(|e| database_error(&e))?;
    let account_status = parse_account_status(&status_raw)?;
    Ok(OpsAdminSessionView {
        id: atrium_contracts::ids::SessionId::from_uuid(id),
        account_id: atrium_contracts::ids::AccountId::from_uuid(account_id),
        account_email: redact_bounded(&account_email, 254),
        account_display_name: redact_bounded(&account_display_name, 120),
        account_global_role: parse_global_role(&role_raw)?,
        account_status,
        state: session_state(
            revoked_at,
            expires_at,
            last_seen_at,
            account_status,
            now,
            idle_timeout,
        ),
        current: current_session_id == Some(id),
        ip_address: redact_optional(ip_address, 128),
        user_agent: redact_optional(user_agent, 512),
        created_at: timestamp_from_datetime(created_at)?,
        last_seen_at: timestamp_from_datetime(last_seen_at)?,
        expires_at: timestamp_from_datetime(expires_at)?,
        revoked_at: revoked_at.map(timestamp_from_datetime).transpose()?,
    })
}

// ---------------------------------------------------------------------------
// Audit events
// ---------------------------------------------------------------------------

async fn load_audit_events(
    pool: &PgPool,
    query: &OpsAdminAuditEventListQuery,
) -> ApiResult<OpsAdminAuditEventPage> {
    let limit = query.limit.unwrap_or(DEFAULT_PAGE_LIMIT);
    let mut scoped = query.clone();
    scoped.limit = None;
    scoped.cursor = None;
    let scope = cursor_scope("audit-events", &scoped);
    let before_seq = query
        .cursor
        .as_deref()
        .map(|raw| {
            let position = decode_cursor(raw, &scope)?;
            if position.id != Uuid::nil() || position.key <= 0 {
                return Err(ApiError::new(ErrorCode::InvalidCursor, "Invalid cursor."));
            }
            Ok(position.key)
        })
        .transpose()?;

    let repository = AuditRepository::new(pool.clone());
    let audit_query = AuditQuery {
        project_id: query
            .project_id
            .map(atrium_contracts::ids::ProjectId::as_uuid),
        actor_account_id: query
            .account_id
            .map(atrium_contracts::ids::AccountId::as_uuid),
        action: query.action.clone(),
        outcome: query.outcome.map(|outcome| match outcome {
            OpsAdminAuditOutcome::Success => AuditOutcome::Success,
            OpsAdminAuditOutcome::Failure => AuditOutcome::Failure,
            OpsAdminAuditOutcome::Denied => AuditOutcome::Denied,
        }),
        created_after: query
            .created_after
            .map(datetime_from_timestamp)
            .transpose()?,
        created_before: query
            .created_before
            .map(datetime_from_timestamp)
            .transpose()?,
        before_seq,
        limit: Some(limit),
        ..AuditQuery::default()
    };
    let page = repository
        .list(&audit_query)
        .await
        .map_err(map_audit_error)?;
    let mut items = Vec::with_capacity(page.events.len());
    for row in &page.events {
        items.push(map_audit_row(row)?);
    }
    let next_cursor = if page.has_more {
        page.next_before_seq
            .map(|seq| {
                encode_cursor(
                    &scope,
                    CursorPosition {
                        key: seq,
                        id: Uuid::nil(),
                    },
                )
            })
            .transpose()?
    } else {
        None
    };
    Ok(OpsAdminAuditEventPage::new(items, next_cursor))
}

fn map_audit_error(error: AuditError) -> ApiError {
    match error {
        AuditError::InvalidRecord(message) | AuditError::InvalidQuery(message) => {
            ApiError::new(ErrorCode::ValidationFailed, "Request validation failed.").with_details(
                serde_json::json!({
                    "issues": [ValidationIssue::query("", "invalid_format", message)]
                }),
            )
        }
        AuditError::CorruptRow => internal_error("audit row is malformed", &"audit row decode"),
        AuditError::Database(error) => database_error(&error),
    }
}

fn map_audit_row(row: &crate::audit::AuditEventRow) -> ApiResult<OpsAdminAuditEventView> {
    let actor_type = match row.actor_type {
        crate::audit::AuditActorType::User => OpsAdminAuditActorType::User,
        crate::audit::AuditActorType::Agent => OpsAdminAuditActorType::Agent,
        crate::audit::AuditActorType::Worker => OpsAdminAuditActorType::Worker,
        crate::audit::AuditActorType::System => OpsAdminAuditActorType::System,
        crate::audit::AuditActorType::Anonymous => OpsAdminAuditActorType::Anonymous,
    };
    let outcome = match row.outcome {
        AuditOutcome::Success => OpsAdminAuditOutcome::Success,
        AuditOutcome::Failure => OpsAdminAuditOutcome::Failure,
        AuditOutcome::Denied => OpsAdminAuditOutcome::Denied,
    };
    let target = match (&row.target_type, row.target_id) {
        (Some(kind), Some(id)) => Some(atrium_contracts::ops::AuditTarget {
            kind: redact_bounded(kind, 100),
            id: id.to_string(),
        }),
        _ => None,
    };
    let sanitized = atrium_core::redaction::RedactionConfig::new()
        .with_max_chars(512)
        .redact_json_value(&row.metadata);
    let metadata = match sanitized {
        serde_json::Value::Object(map) => map,
        _ => serde_json::Map::new(),
    };
    let seq = u64::try_from(row.seq).map_err(|_| ApiError::internal_error())?;
    Ok(OpsAdminAuditEventView {
        id: atrium_contracts::ids::AuditEventId::from_uuid(row.id),
        seq,
        actor_type,
        actor_id: row.actor_id.map(|id| id.to_string()),
        account_id: row
            .actor_account_id
            .map(atrium_contracts::ids::AccountId::from_uuid),
        actor_token_id: row.actor_token_id.map(|id| id.to_string()),
        project_id: row
            .project_id
            .map(atrium_contracts::ids::ProjectId::from_uuid),
        action: redact_bounded(&row.action, 200),
        target,
        outcome,
        metadata,
        ip_address: redact_optional(row.ip_address.clone(), 128),
        user_agent: redact_optional(row.user_agent.clone(), 512),
        request_id: row
            .request_id
            .map(atrium_contracts::ids::RequestId::from_uuid),
        created_at: timestamp_from_datetime(row.created_at)?,
    })
}

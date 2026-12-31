//! Shared HTTP glue for Ops admin actions: admin/scope authorization, strict JSON parsing,
//! database-backed idempotency (`knowledge_idempotency_keys` reuse) and transactional audit/event
//! emission.

use atrium_contracts::auth::PrincipalKind;
use atrium_contracts::common::{HEADER_IDEMPOTENCY_KEY, HEADER_IDEMPOTENT_REPLAY};
use atrium_contracts::ops_actions::{OPS_IDEMPOTENCY_KEY_MAX_CHARS, OpsActionReasonCode};
use atrium_contracts::validation::{Validate, ValidationIssue};
use axum::body::to_bytes;
use axum::extract::Request;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::types::Json;
use sqlx::{Postgres, Row, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{Actor, require_actor, with_request_context};
use crate::api::http::{
    database_error, forbidden_error, insufficient_scope_error, internal_error,
    is_json_content_type, malformed_body_error, payload_too_large_error,
    unsupported_media_type_error, validate_body,
};
use crate::audit::{AuditOutcome, AuditRecord, AuditRepository, redact_log_message};
use crate::auth::{Principal, RequestContext};
use crate::authz::{AccessPolicy, GlobalCapability};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::queue::QueueActor;
use crate::queue::tx::{NewEvent, append_event_in_tx};
use crate::tokens::principal_has_any_scope;

/// PAT scopes accepted on Ops read/action routes for mutating actions.
pub(crate) const OPS_ACTION_SCOPES: &[&str] = &["ops:action", "ops:admin"];
/// PAT scopes accepted on read-only Ops action-adjacent routes (loop listing).
pub(crate) const OPS_READ_SCOPES: &[&str] = &["ops:read", "ops:admin"];

/// Maximum JSON body accepted by Ops action routes (64 KiB).
pub(crate) const MAX_ACTION_BODY_BYTES: usize = 64 * 1024;
/// Realtime event type emitted for every accepted Ops action.
pub(crate) const OPS_ACTION_EVENT_TYPE: &str = "ops.action_performed";
/// Idempotency cache TTL (24 hours per CONTRACTS §1.4).
const IDEMPOTENCY_TTL: Duration = Duration::hours(24);

/// Authorizes an Ops admin principal for reads (`mutation = false`) or actions (`mutation = true`).
///
/// - active account-backed session or PAT only (agent tokens denied);
/// - global `owner`/`admin` accounts only;
/// - read-only PATs are rejected on mutations;
/// - mutations require PAT `ops:action` or `ops:admin`; reads require `ops:read` or `ops:admin`.
///
/// # Errors
///
/// Returns typed `403 forbidden` / `403 insufficient_scope` errors without resource details.
pub(crate) fn authorize_ops(principal: &Principal, mutation: bool) -> ApiResult<()> {
    let actor = require_actor(principal)?;
    if actor.principal.kind == PrincipalKind::AgentToken {
        return Err(insufficient_scope_error(
            "Agent tokens are restricted to worker routes.",
        ));
    }
    if !AccessPolicy::allows_global(actor.global_role, GlobalCapability::ViewWorkers) {
        return Err(forbidden_error());
    }
    if actor.principal.kind == PrincipalKind::Pat {
        if mutation && actor.principal.read_only {
            return Err(insufficient_scope_error("Token is read-only."));
        }
        let scopes = if mutation {
            OPS_ACTION_SCOPES
        } else {
            OPS_READ_SCOPES
        };
        if !principal_has_any_scope(actor.principal, scopes) {
            return Err(insufficient_scope_error(if mutation {
                "Token lacks the required ops:action scope."
            } else {
                "Token lacks the required ops:read scope."
            }));
        }
    }
    Ok(())
}

/// Like [`authorize_ops`], but records a best-effort `ops.action_denied` audit row on denial.
///
/// # Errors
///
/// Returns the same typed authorization error as [`authorize_ops`].
pub(crate) async fn authorize_ops_or_audit<'a>(
    state: &AppState,
    principal: &'a Principal,
    context: &RequestContext,
    action_name: &str,
    mutation: bool,
) -> ApiResult<Actor<'a>> {
    match authorize_ops(principal, mutation) {
        Ok(()) => require_actor(principal),
        Err(error) => {
            audit_denied(
                state,
                principal,
                context,
                action_name,
                error.code().as_str(),
            )
            .await;
            Err(error)
        }
    }
}

/// Authorizes an interactive global owner/admin cookie session for a narrow Ops action.
///
/// PATs (including `ops:admin`), agent tokens and ordinary member accounts are denied. Cookie
/// mutations are already CSRF-checked by the principal extractor before this helper runs.
pub(crate) fn authorize_ops_interactive_session(principal: &Principal) -> ApiResult<()> {
    let actor = require_actor(principal)?;
    if actor.principal.kind == PrincipalKind::AgentToken {
        return Err(insufficient_scope_error(
            "Agent tokens are restricted to worker routes.",
        ));
    }
    if !AccessPolicy::allows_global(actor.global_role, GlobalCapability::ViewWorkers) {
        return Err(forbidden_error());
    }
    if actor.principal.kind != PrincipalKind::Session || actor.principal.session_id().is_none() {
        return Err(insufficient_scope_error(
            "Interactive owner or admin session is required.",
        ));
    }
    Ok(())
}

/// Interactive-session variant of [`authorize_ops_or_audit`] that records denied attempts.
///
/// # Errors
///
/// Returns the same typed authorization errors as [`authorize_ops_interactive_session`].
pub(crate) async fn authorize_ops_interactive_session_or_audit<'a>(
    state: &AppState,
    principal: &'a Principal,
    context: &RequestContext,
    action_name: &str,
) -> ApiResult<Actor<'a>> {
    match authorize_ops_interactive_session(principal) {
        Ok(()) => require_actor(principal),
        Err(error) => {
            audit_denied(
                state,
                principal,
                context,
                action_name,
                error.code().as_str(),
            )
            .await;
            Err(error)
        }
    }
}

async fn audit_denied(
    state: &AppState,
    principal: &Principal,
    context: &RequestContext,
    action_name: &str,
    reason: &str,
) {
    let mut record = AuditRecord::custom(denied_actor(principal), "ops.action_denied")
        .with_outcome(AuditOutcome::Denied)
        .with_metadata(json!({
            "attempted_action": action_name,
            "reason": reason,
            "method": "action",
        }));
    if let Some(token_id) = principal.token_id {
        record = record.with_target_ref("token", token_id.as_uuid());
    } else if let Some(token_id) = principal.agent_token_id {
        record = record.with_target_ref("token", token_id.as_uuid());
    }
    let record = with_request_context(record, context);
    if let Err(error) = state.auth().audit().record(&record).await {
        tracing::error!(
            error = %redact_log_message(&error.to_string()),
            "failed to write ops action denied audit event"
        );
    }
}

fn denied_actor(principal: &Principal) -> crate::audit::AuditActor {
    match principal.kind {
        PrincipalKind::Session => principal.account().map_or_else(
            || crate::audit::AuditActor::new(crate::audit::AuditActorType::User),
            |account| crate::audit::AuditActor::user(account.id),
        ),
        PrincipalKind::Pat => {
            let account_id = principal.account_id().unwrap_or_else(Uuid::nil);
            let mut actor = crate::audit::AuditActor::user(account_id);
            if let Some(token_id) = principal.token_id {
                actor = actor.with_token_id(token_id.as_uuid());
            }
            actor
        }
        PrincipalKind::AgentToken => principal.agent_token_id.map_or_else(
            || crate::audit::AuditActor::new(crate::audit::AuditActorType::Agent),
            |token_id| crate::audit::AuditActor::agent_token(token_id.as_uuid()),
        ),
    }
}

/// Normalizes an optional note: trims whitespace and treats blank as absent.
pub(crate) fn normalize_note(note: Option<&str>) -> Option<String> {
    note.map(str::trim)
        .filter(|note| !note.is_empty())
        .map(str::to_owned)
}

/// Strict JSON body reader returning both the parsed value and the raw bytes used for request
/// hashing/idempotency.
pub(crate) async fn read_action_body<T: DeserializeOwned + Validate>(
    request: Request,
) -> ApiResult<(T, Vec<u8>)> {
    if !is_json_content_type(request.headers()) {
        return Err(unsupported_media_type_error());
    }
    let bytes = to_bytes(request.into_body(), MAX_ACTION_BODY_BYTES)
        .await
        .map_err(|_| payload_too_large_error(MAX_ACTION_BODY_BYTES as u64))?;
    let value: T = serde_json::from_slice(&bytes).map_err(|_| malformed_body_error())?;
    validate_body(&value)?;
    Ok((value, bytes.to_vec()))
}

/// Parses an optional `Idempotency-Key` header.
///
/// # Errors
///
/// Returns `422 validation_failed` with a `/Idempotency-Key` header issue for malformed values.
pub(crate) fn parse_idempotency_key(headers: &HeaderMap) -> ApiResult<Option<String>> {
    let Some(value) = headers.get(HEADER_IDEMPOTENCY_KEY) else {
        return Ok(None);
    };
    let text = value.to_str().map_err(|_| idempotency_key_error())?;
    if text.is_empty()
        || text.chars().count() > OPS_IDEMPOTENCY_KEY_MAX_CHARS
        || text.chars().any(char::is_control)
    {
        return Err(idempotency_key_error());
    }
    Ok(Some(text.to_owned()))
}

fn idempotency_key_error() -> ApiError {
    ApiError::new(ErrorCode::ValidationFailed, "Request validation failed.").with_details(json!({
        "issues": [ValidationIssue::header(
            "/Idempotency-Key",
            "invalid_format",
            format!(
                "Idempotency-Key must be 1..={OPS_IDEMPOTENCY_KEY_MAX_CHARS} printable characters."
            ),
        )]
    }))
}

/// Canonical idempotency context for one action request.
#[derive(Debug, Clone)]
pub(crate) struct IdempotencyContext {
    actor_key: String,
    route: String,
    key: String,
    request_hash: String,
}

impl IdempotencyContext {
    /// Builds an idempotency context when the request carries an `Idempotency-Key` header.
    #[must_use]
    pub(crate) fn from_request(
        actor: &Actor<'_>,
        route: &str,
        key: Option<String>,
        raw_body: &[u8],
    ) -> Option<Self> {
        let key = key?;
        let actor_key = format!("account:{}", actor.account_id);
        Some(Self {
            actor_key,
            route: route.to_owned(),
            key,
            request_hash: action_request_hash(route, raw_body),
        })
    }
}

fn action_request_hash(route: &str, raw_body: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(route.as_bytes());
    hasher.update(b"\n");
    hasher.update(raw_body);
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(71);
    hex.push_str("sha256:");
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// Result of claiming an idempotency key in the action transaction.
pub(crate) enum IdempotencyClaim {
    /// New claim; execute the action and complete the row in this transaction.
    Proceed,
    /// Previously completed identical request; return the stored response verbatim.
    Replay(Value),
}

/// Claims `key` or returns the stored response; expired rows are removed first.
///
/// # Errors
///
/// Returns `409 idempotency_conflict` for a reused key with a different request hash or an
/// internal error for corrupt cache rows/database failures.
pub(crate) async fn claim_idempotency(
    tx: &mut Transaction<'_, Postgres>,
    context: &IdempotencyContext,
    now: OffsetDateTime,
) -> ApiResult<IdempotencyClaim> {
    let expired_before = now - IDEMPOTENCY_TTL;
    sqlx::query(
        "DELETE FROM knowledge_idempotency_keys \
         WHERE actor_key = $1 AND route = $2 AND idempotency_key = $3 AND created_at <= $4",
    )
    .bind(&context.actor_key)
    .bind(&context.route)
    .bind(&context.key)
    .bind(expired_before)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let inserted: Option<String> = sqlx::query_scalar(
        "INSERT INTO knowledge_idempotency_keys \
            (actor_key, route, idempotency_key, request_hash, created_at) \
         VALUES ($1, $2, $3, $4, $5) \
         ON CONFLICT (actor_key, route, idempotency_key) DO NOTHING \
         RETURNING idempotency_key",
    )
    .bind(&context.actor_key)
    .bind(&context.route)
    .bind(&context.key)
    .bind(&context.request_hash)
    .bind(now)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if inserted.is_some() {
        return Ok(IdempotencyClaim::Proceed);
    }
    let row = sqlx::query(
        "SELECT request_hash, response_status, response_body FROM knowledge_idempotency_keys \
         WHERE actor_key = $1 AND route = $2 AND idempotency_key = $3 FOR UPDATE",
    )
    .bind(&context.actor_key)
    .bind(&context.route)
    .bind(&context.key)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Err(internal_error(
            "idempotency cache row missing",
            &"ops_action",
        ));
    };
    let stored_hash: String = row
        .try_get("request_hash")
        .map_err(|_| ApiError::internal_error())?;
    if stored_hash != context.request_hash {
        return Err(ApiError::new(
            ErrorCode::IdempotencyConflict,
            "Idempotency key was reused with a different request payload.",
        ));
    }
    let status: Option<i32> = row
        .try_get("response_status")
        .map_err(|_| ApiError::internal_error())?;
    let body: Option<Json<Value>> = row
        .try_get("response_body")
        .map_err(|_| ApiError::internal_error())?;
    match (status, body) {
        (Some(_), Some(body)) => Ok(IdempotencyClaim::Replay(body.0)),
        _ => Err(internal_error(
            "idempotency cache row incomplete",
            &"ops_action",
        )),
    }
}

/// Completes a claimed idempotency row with the serialized response object.
///
/// # Errors
///
/// Returns an internal error when serialization fails or the row was not claimed exactly once.
pub(crate) async fn complete_idempotency(
    tx: &mut Transaction<'_, Postgres>,
    context: &IdempotencyContext,
    response: &Value,
) -> ApiResult<()> {
    let updated = sqlx::query(
        "UPDATE knowledge_idempotency_keys \
         SET response_status = 200, response_body = $4 \
         WHERE actor_key = $1 AND route = $2 AND idempotency_key = $3 \
           AND request_hash = $5 AND response_status IS NULL",
    )
    .bind(&context.actor_key)
    .bind(&context.route)
    .bind(&context.key)
    .bind(Json(response))
    .bind(&context.request_hash)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if updated.rows_affected() != 1 {
        return Err(internal_error(
            "idempotency cache row completion failed",
            &"ops_action",
        ));
    }
    Ok(())
}

/// Builds an Ops audit record inside the caller's transaction and appends the matching realtime
/// `ops.action_performed` event. The note is passed through the audit repository's redaction.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn record_ops_action_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    actor: &Actor<'_>,
    context: &RequestContext,
    action_key: &'static str,
    target_kind: &'static str,
    target_id: Uuid,
    project_id: Option<Uuid>,
    reason_code: OpsActionReasonCode,
    note: Option<&str>,
    replayed: bool,
    extra_metadata: Value,
    resource_revision: Option<u64>,
    now: OffsetDateTime,
) -> ApiResult<()> {
    let mut metadata = json!({
        "action": action_key,
        "reason_code": reason_code.as_str(),
        "replayed": replayed,
    });
    if let Some(note) = note {
        metadata["note"] = Value::String(note.to_owned());
    }
    if let Some(object) = metadata.as_object_mut()
        && let Some(extra) = extra_metadata.as_object()
    {
        for (key, value) in extra {
            object.insert(key.clone(), value.clone());
        }
    }
    let mut record = AuditRecord::custom(actor.audit_actor(), action_key)
        .with_outcome(AuditOutcome::Success)
        .with_target_ref(target_kind, target_id)
        .with_metadata(metadata.clone());
    if let Some(project_id) = project_id {
        record = record.with_project_id(project_id);
    }
    let record = with_request_context(record, context);
    AuditRepository::record_in_tx(tx, &record)
        .await
        .map_err(|error| crate::api::http::audit_error(&error))?;

    let payload = json!({
        "action": action_key,
        "target_kind": target_kind,
        "target_id": target_id.to_string(),
        "reason_code": reason_code.as_str(),
        "note": note,
        "replayed": replayed,
    });
    let event = NewEvent::new(
        OPS_ACTION_EVENT_TYPE,
        project_id,
        QueueActor::User(actor.account_id),
        payload,
        now,
    )
    .with_links(None, None, (target_kind == "worker").then_some(target_id))
    .with_resource(target_kind, target_id.to_string(), resource_revision);
    append_event_in_tx(tx, &event)
        .await
        .map_err(ApiError::from)?;
    Ok(())
}

/// Builds a JSON success response with `Cache-Control: no-store`.
#[allow(clippy::unnecessary_wraps)]
pub(crate) fn json_action_response<T: Serialize>(body: &T) -> ApiResult<Response> {
    let mut response = (StatusCode::OK, axum::Json(body)).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

/// Builds a JSON success response marking an idempotency-cache replay.
#[allow(clippy::unnecessary_wraps)]
pub(crate) fn json_replay_response<T: Serialize>(body: &T) -> ApiResult<Response> {
    let mut response = json_action_response(body)?;
    response
        .headers_mut()
        .insert(HEADER_IDEMPOTENT_REPLAY, HeaderValue::from_static("true"));
    Ok(response)
}

/// Builds a JSON response from an already serialized value (idempotency replay path).
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn json_value_replay_response(value: Value) -> ApiResult<Response> {
    json_replay_response(&value)
}

/// Parses strict query pairs for the bounded loops listing.
///
/// # Errors
///
/// Returns `400 malformed_request` for unknown/repeated parameters and `422 validation_failed`
/// for invalid values.
pub(crate) fn parse_loop_list_query(
    uri: &axum::http::Uri,
) -> ApiResult<atrium_contracts::ops_actions::OpsLoopListQuery> {
    let params = crate::api::http::parse_query_pairs(uri);
    crate::api::http::reject_unknown_query(&params, &["limit", "cursor"])?;
    let limit = crate::api::http::parse_query_u32(&params, "limit")?;
    let cursor = crate::api::http::single_query_value(&params, "cursor")?.map(str::to_owned);
    let query = atrium_contracts::ops_actions::OpsLoopListQuery { limit, cursor };
    query
        .validate()
        .map_err(crate::api::http::query_validation_failed)?;
    Ok(query)
}

/// Converts a database row read error into a redacted internal error.
pub(crate) fn row_error(error: &sqlx::Error) -> ApiError {
    database_error(error)
}

/// Maps a token repository error to a redacted internal error.
pub(crate) fn map_token_store_error(error: &crate::tokens::TokenStoreError) -> ApiError {
    match error {
        crate::tokens::TokenStoreError::Database(source) => {
            tracing::error!(
                error = %redact_log_message(&source.to_string()),
                "ops token revocation database operation failed"
            );
            ApiError::internal_error()
        }
        crate::tokens::TokenStoreError::CorruptRow => {
            tracing::error!("stored token data is malformed");
            ApiError::internal_error()
        }
    }
}

/// Maps a session repository error to a redacted internal error.
pub(crate) fn map_session_repo_error(error: &crate::auth::SessionError) -> ApiError {
    match error {
        crate::auth::SessionError::Database(source) => {
            tracing::error!(
                error = %redact_log_message(&source.to_string()),
                "ops session revocation database operation failed"
            );
            ApiError::internal_error()
        }
        crate::auth::SessionError::CorruptRow => {
            tracing::error!("stored session data is malformed");
            ApiError::internal_error()
        }
    }
}

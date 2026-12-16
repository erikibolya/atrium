//! HTTP handlers and router for the knowledge proposal/approval/read API.
//!
//! Routes mounted under `/api/v1/projects/{project_id}/knowledge`:
//! - `GET` list (default Active; explicit status filters; Proposed/Rejected visibility restricted
//!   to managers/global admins or the proposer);
//! - `POST /knowledge` and `POST /knowledge/proposals` propose a `Proposed` document;
//! - `GET /knowledge/active` bounded active slice for prompts/reads;
//! - `GET /knowledge/{document_id}` read one document;
//! - `GET /knowledge/{document_id}/history` version/supersede chain and immutable history;
//! - `POST /knowledge/{document_id}/approve|reject` human-only session+CSRF decisions.
//!
//! The trusted auto-curator is intentionally absent from this router: no HTTP/MCP/agent route can
//! activate or edit allowlisted guideline documents.

use std::collections::BTreeSet;

use atrium_contracts::auth::PrincipalKind;
use atrium_contracts::common::weak_etag;
use atrium_contracts::knowledge::{
    KnowledgeDecisionRequest, KnowledgeDocumentStatus, KnowledgeDocumentView, KnowledgeHistoryView,
    KnowledgePage, KnowledgeScope as WireScope, ProposeKnowledgeRequest,
};
use atrium_contracts::validation::{Validate, ValidationIssue};
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde_json::Value;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{Actor, authorize_project, require_actor};
use crate::api::http::{
    CursorPosition, body_validation_failed, database_error, datetime_from_micros, datetime_micros,
    decode_cursor, encode_cursor, invalid_query_value, parse_if_match, parse_path_uuid,
    parse_query_pairs, parse_query_u32, query_validation_failed, read_json_body,
    read_json_body_or_default, reject_unknown_query, revision_conflict_error, single_query_value,
    validation_failed_error,
};
use crate::auth::{Principal, RequestContext};
use crate::authz::{AccessPolicy, Capability};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::knowledge::model::KnowledgeServiceError;
use crate::knowledge::provider::ActiveKnowledgeProvider;
use crate::knowledge::service::{
    DecisionContext, IdempotencyContext, KnowledgeKeysetPosition, KnowledgeRequestMeta,
    KnowledgeService, ListKnowledgeFilter, ProposalContext, WriteOutcome, request_fingerprint,
};
use atrium_core::knowledge::{
    DocumentStatus, KnowledgeError, is_canonical_role_key, is_valid_stable_key,
};

/// Returns the knowledge router merged by [`crate::build_router`].
pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/projects/{project_id}/knowledge",
            get(list_knowledge).post(propose_knowledge),
        )
        .route(
            "/api/v1/projects/{project_id}/knowledge/proposals",
            post(propose_knowledge),
        )
        .route(
            "/api/v1/projects/{project_id}/knowledge/active",
            get(get_active_slice),
        )
        .route(
            "/api/v1/projects/{project_id}/knowledge/{document_id}",
            get(get_knowledge),
        )
        .route(
            "/api/v1/projects/{project_id}/knowledge/{document_id}/history",
            get(get_knowledge_history),
        )
        .route(
            "/api/v1/projects/{project_id}/knowledge/{document_id}/approve",
            post(approve_knowledge),
        )
        .route(
            "/api/v1/projects/{project_id}/knowledge/{document_id}/reject",
            post(reject_knowledge),
        )
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

fn core_issue(error: &KnowledgeError) -> ValidationIssue {
    ValidationIssue::body(error.path(), error.code(), error.message())
}

fn map_service_error(error: KnowledgeServiceError) -> ApiError {
    match error {
        KnowledgeServiceError::Validation(errors) => {
            validation_failed_error(errors.iter().map(core_issue).collect())
        }
        KnowledgeServiceError::Core(error) => validation_failed_error(vec![core_issue(&error)]),
        KnowledgeServiceError::NotFound => ApiError::not_found(),
        KnowledgeServiceError::Conflict(message) => ApiError::new(ErrorCode::Conflict, message),
        KnowledgeServiceError::Archived => {
            ApiError::new(ErrorCode::Conflict, "Project is archived and read-only.")
        }
        KnowledgeServiceError::RevisionConflict { current } => revision_conflict_error(current),
        KnowledgeServiceError::IdempotencyConflict => ApiError::new(
            ErrorCode::IdempotencyConflict,
            "Idempotency key was reused with a different request.",
        ),
        KnowledgeServiceError::CorruptRow(context) => {
            tracing::error!(context, "stored knowledge row is malformed");
            ApiError::internal_error()
        }
        KnowledgeServiceError::Internal(context) => {
            tracing::error!(context, "knowledge operation failed");
            ApiError::internal_error()
        }
        KnowledgeServiceError::Database(error) => database_error(&error),
    }
}

fn insufficient_scope_message(message: &'static str) -> ApiError {
    ApiError::new(ErrorCode::InsufficientScope, message)
}

async fn manager_view(state: &AppState, actor: &Actor<'_>, project_id: Uuid) -> ApiResult<bool> {
    if AccessPolicy::is_global_admin(actor.global_role) {
        return Ok(true);
    }
    let role: Option<String> = sqlx::query_scalar(
        "SELECT role FROM project_memberships WHERE project_id = $1 AND account_id = $2",
    )
    .bind(project_id)
    .bind(actor.account_id)
    .fetch_optional(state.pool())
    .await
    .map_err(|error| database_error(&error))?;
    Ok(role.as_deref() == Some("manager"))
}

fn request_meta(context: &RequestContext) -> KnowledgeRequestMeta {
    KnowledgeRequestMeta {
        request_id: Some(context.request_id),
        ip_address: context.ip_address.clone(),
        user_agent: context.user_agent.clone(),
    }
}

fn parse_idempotency_key(headers: &HeaderMap) -> ApiResult<Option<String>> {
    let Some(value) = headers.get(atrium_contracts::HEADER_IDEMPOTENCY_KEY) else {
        return Ok(None);
    };
    let raw = value.to_str().map_err(|_| {
        validation_failed_error(vec![ValidationIssue::header(
            "/Idempotency-Key",
            "invalid_format",
            "Idempotency-Key must be a printable header value of at most 200 characters.",
        )])
    })?;
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 200 || trimmed.chars().any(char::is_control)
    {
        return Err(validation_failed_error(vec![ValidationIssue::header(
            "/Idempotency-Key",
            "invalid_format",
            "Idempotency-Key must be a printable header value of at most 200 characters.",
        )]));
    }
    Ok(Some(trimmed.to_owned()))
}

fn build_idempotency(
    actor: &Actor<'_>,
    route: &str,
    headers: &HeaderMap,
    canonical_body: &[u8],
) -> ApiResult<Option<IdempotencyContext>> {
    let Some(key) = parse_idempotency_key(headers)? else {
        return Ok(None);
    };
    let if_match = headers
        .get(header::IF_MATCH)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    let request_hash =
        request_fingerprint(&[route.as_bytes(), canonical_body, if_match.as_bytes()]);
    Ok(Some(IdempotencyContext {
        actor_key: format!("user:{}", actor.account_id),
        route: route.to_owned(),
        key,
        request_hash,
    }))
}

fn canonical_body<T: serde::Serialize>(body: &T) -> ApiResult<Vec<u8>> {
    serde_json::to_vec(body).map_err(|_| ApiError::internal_error())
}

fn json_value_response(
    status: StatusCode,
    body: Value,
    revision: Option<u64>,
    replay: bool,
) -> ApiResult<Response> {
    let mut response = (status, axum::Json(body)).into_response();
    if let Some(revision) = revision {
        let etag =
            HeaderValue::from_str(&weak_etag(revision)).map_err(|_| ApiError::internal_error())?;
        response.headers_mut().insert(header::ETAG, etag);
    }
    if replay {
        response.headers_mut().insert(
            atrium_contracts::HEADER_IDEMPOTENT_REPLAY,
            HeaderValue::from_static("true"),
        );
    }
    Ok(response)
}

fn write_outcome_response(
    outcome: WriteOutcome<KnowledgeDocumentView>,
    applied_status: StatusCode,
) -> ApiResult<Response> {
    match outcome {
        WriteOutcome::Applied(view) => {
            let revision = view.revision;
            let body = serde_json::to_value(view).map_err(|_| ApiError::internal_error())?;
            json_value_response(applied_status, body, Some(revision), false)
        }
        WriteOutcome::Replayed { status, body } => {
            let status = StatusCode::from_u16(status).map_err(|_| ApiError::internal_error())?;
            let revision = body.get("revision").and_then(Value::as_u64);
            json_value_response(status, body, revision, true)
        }
    }
}

fn json_ok_with_etag<T: serde::Serialize>(body: &T, revision: Option<u64>) -> ApiResult<Response> {
    let mut response = (StatusCode::OK, axum::Json(body)).into_response();
    if let Some(revision) = revision {
        let etag =
            HeaderValue::from_str(&weak_etag(revision)).map_err(|_| ApiError::internal_error())?;
        response.headers_mut().insert(header::ETAG, etag);
    }
    Ok(response)
}

fn parse_wire_scope(raw: &str) -> ApiResult<WireScope> {
    match raw {
        "project" => Ok(WireScope::Project),
        "role" => Ok(WireScope::Role),
        _ => Err(invalid_query_value(
            "scope",
            "Scope must be project or role.",
        )),
    }
}

fn parse_status_filter(
    params: &std::collections::BTreeMap<String, Vec<String>>,
) -> ApiResult<Vec<DocumentStatus>> {
    let Some(values) = params.get("status") else {
        return Ok(Vec::new());
    };
    let mut statuses = Vec::new();
    for raw in values {
        let status = KnowledgeDocumentStatus::parse(raw)
            .ok_or_else(|| invalid_query_value("status", "Unknown knowledge document status."))?;
        let core: DocumentStatus = status.into();
        if !statuses.contains(&core) {
            statuses.push(core);
        }
    }
    if statuses.len() > KnowledgeDocumentStatus::ALL.len() {
        return Err(query_validation_failed(vec![ValidationIssue::query(
            "/status",
            "out_of_range",
            "Too many status filters.",
        )]));
    }
    Ok(statuses)
}

fn knowledge_list_scope(
    project_id: Uuid,
    statuses: &[DocumentStatus],
    scope: Option<WireScope>,
    role_key: Option<&str>,
    stable_key: Option<&str>,
) -> String {
    let statuses: BTreeSet<&str> = statuses.iter().map(|status| status.as_str()).collect();
    let statuses = statuses.into_iter().collect::<Vec<_>>().join(",");
    let scope = match scope {
        Some(WireScope::Project) => "project",
        Some(WireScope::Role) => "role",
        None => "",
    };
    format!(
        "knowledge:v1:project={project_id}:status={statuses}:scope={scope}:\
         role={}:stable={}",
        role_key.unwrap_or(""),
        stable_key.unwrap_or("")
    )
}

#[allow(clippy::too_many_lines)]
async fn list_knowledge(
    State(state): State<AppState>,
    principal: Principal,
    _context: RequestContext,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::KnowledgeRead,
        &["knowledge:read"],
    )
    .await?;
    let manager_view = manager_view(&state, &actor, project_id).await?;

    let params = parse_query_pairs(request.uri());
    reject_unknown_query(
        &params,
        &[
            "limit",
            "cursor",
            "status",
            "scope",
            "role_key",
            "stable_key",
        ],
    )?;
    let limit = parse_query_u32(&params, "limit")?.unwrap_or(50);
    if !(1..=200).contains(&limit) {
        return Err(query_validation_failed(vec![ValidationIssue::query(
            "/limit",
            "out_of_range",
            "Must be between 1 and 200.",
        )]));
    }
    let statuses = parse_status_filter(&params)?;
    let scope = single_query_value(&params, "scope")?
        .map(parse_wire_scope)
        .transpose()?;
    let role_key = single_query_value(&params, "role_key")?.map(str::to_owned);
    if let Some(role_key) = role_key.as_deref()
        && !is_canonical_role_key(role_key)
    {
        return Err(invalid_query_value(
            "role_key",
            "Role key must be programmer, reviewer or orchestrator.",
        ));
    }
    let stable_key = single_query_value(&params, "stable_key")?.map(str::to_owned);
    if let Some(stable_key) = stable_key.as_deref()
        && !is_valid_stable_key(stable_key)
    {
        return Err(invalid_query_value(
            "stable_key",
            "Stable key must be 1-64 lowercase letters, digits and single hyphens.",
        ));
    }
    let scope_token = knowledge_list_scope(
        project_id,
        &statuses,
        scope,
        role_key.as_deref(),
        stable_key.as_deref(),
    );
    let cursor = single_query_value(&params, "cursor")?
        .map(|raw| decode_cursor(raw, &scope_token))
        .transpose()?
        .map(|position| {
            Ok::<KnowledgeKeysetPosition, ApiError>(KnowledgeKeysetPosition {
                created_at: datetime_from_micros(position.key)?,
                id: position.id,
            })
        })
        .transpose()?;

    let service = KnowledgeService::new(state.pool().clone());
    let page = service
        .list(&ListKnowledgeFilter {
            project_id,
            account_id: actor.account_id,
            manager_view,
            statuses,
            scope: scope.map(Into::into),
            role_key,
            stable_key,
            limit,
            cursor,
        })
        .await
        .map_err(map_service_error)?;
    let mut items = Vec::with_capacity(page.items.len());
    for record in &page.items {
        items.push(record.to_view().map_err(map_service_error)?);
    }
    let next_cursor = page
        .next_cursor
        .map(|position| {
            encode_cursor(
                &scope_token,
                CursorPosition {
                    key: datetime_micros(position.created_at)?,
                    id: position.id,
                },
            )
        })
        .transpose()?;
    let response = KnowledgePage::new(items, next_cursor);
    json_ok_with_etag(&response, None)
}

async fn propose_knowledge(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::KnowledgePropose,
        &["knowledge:propose"],
    )
    .await?;
    let headers = request.headers().clone();
    let body: ProposeKnowledgeRequest = read_json_body(request).await?;
    let canonical = canonical_body(&body)?;
    let route = format!("POST /api/v1/projects/{project_id}/knowledge/proposals");
    let idempotency = build_idempotency(&actor, &route, &headers, &canonical)?;
    let draft = body.to_core_draft();
    let service = KnowledgeService::new(state.pool().clone());
    let outcome = service
        .propose(
            &ProposalContext {
                project_id,
                account_id: actor.account_id,
                token_id: actor
                    .principal
                    .token_id
                    .map(atrium_contracts::PatId::as_uuid),
                now: state.auth().now(),
                idempotency,
                request_meta: request_meta(&context),
            },
            &draft,
        )
        .await
        .map_err(map_service_error)?;
    write_outcome_response(outcome, StatusCode::OK)
}

async fn decide_knowledge(
    state: &AppState,
    principal: &Principal,
    context: &RequestContext,
    project_id: &str,
    document_id: &str,
    request: Request,
    approve: bool,
) -> ApiResult<Response> {
    let actor = require_actor(principal)?;
    if actor.principal.kind != PrincipalKind::Session {
        return Err(insufficient_scope_message(
            "Knowledge approval requires an interactive session.",
        ));
    }
    let project_id = parse_path_uuid(project_id)?;
    let document_id = parse_path_uuid(document_id)?;
    authorize_project(
        state,
        &actor,
        project_id,
        Capability::KnowledgeApprove,
        &["ops:admin"],
    )
    .await?;
    let headers = request.headers().clone();
    let if_match = parse_if_match(&headers)?;
    let body: KnowledgeDecisionRequest = read_json_body_or_default(request).await?;
    body.validate().map_err(body_validation_failed)?;
    let canonical = canonical_body(&body)?;
    let action = if approve { "approve" } else { "reject" };
    let route = format!("POST /api/v1/projects/{project_id}/knowledge/{document_id}/{action}");
    let idempotency = build_idempotency(&actor, &route, &headers, &canonical)?;
    let decision = DecisionContext {
        project_id,
        document_id,
        account_id: actor.account_id,
        now: state.auth().now(),
        expected_revision: body.expected_revision,
        if_match,
        note: body.note,
        idempotency,
        request_meta: request_meta(context),
    };
    let service = KnowledgeService::new(state.pool().clone());
    let outcome = if approve {
        service.approve(&decision).await
    } else {
        service.reject(&decision).await
    }
    .map_err(map_service_error)?;
    write_outcome_response(outcome, StatusCode::OK)
}

async fn approve_knowledge(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, document_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    decide_knowledge(
        &state,
        &principal,
        &context,
        &project_id,
        &document_id,
        request,
        true,
    )
    .await
}

async fn reject_knowledge(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, document_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    decide_knowledge(
        &state,
        &principal,
        &context,
        &project_id,
        &document_id,
        request,
        false,
    )
    .await
}

async fn get_knowledge(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, document_id)): Path<(String, String)>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let document_id = parse_path_uuid(&document_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::KnowledgeRead,
        &["knowledge:read"],
    )
    .await?;
    let manager_view = manager_view(&state, &actor, project_id).await?;
    let service = KnowledgeService::new(state.pool().clone());
    let record = service
        .get(project_id, document_id, actor.account_id, manager_view)
        .await
        .map_err(map_service_error)?;
    let view = record.to_view().map_err(map_service_error)?;
    json_ok_with_etag(&view, Some(view.revision))
}

async fn get_knowledge_history(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, document_id)): Path<(String, String)>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let document_id = parse_path_uuid(&document_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::KnowledgeRead,
        &["knowledge:read"],
    )
    .await?;
    let manager_view = manager_view(&state, &actor, project_id).await?;
    let service = KnowledgeService::new(state.pool().clone());
    let result = service
        .history(project_id, document_id, actor.account_id, manager_view)
        .await
        .map_err(map_service_error)?;
    let version_views = result
        .versions
        .iter()
        .map(|record| record.to_view().map_err(map_service_error))
        .collect::<ApiResult<Vec<_>>>()?;
    let history_views = result
        .history
        .iter()
        .map(|record| record.to_view().map_err(map_service_error))
        .collect::<ApiResult<Vec<_>>>()?;
    let target = result.document;
    let view = KnowledgeHistoryView {
        document_id: atrium_contracts::ids::KnowledgeDocumentId::from_uuid(target.id),
        project_id: atrium_contracts::ids::ProjectId::from_uuid(target.project_id),
        stable_key: target.stable_key.clone(),
        scope: WireScope::from(target.scope),
        role_key: target.role_key.clone(),
        versions: version_views,
        history: history_views,
    };
    json_ok_with_etag(&view, None)
}

async fn get_active_slice(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::KnowledgeRead,
        &["knowledge:read"],
    )
    .await?;
    let params = parse_query_pairs(request.uri());
    reject_unknown_query(&params, &["role_key"])?;
    let role_key = single_query_value(&params, "role_key")?.map(str::to_owned);
    if let Some(role_key) = role_key.as_deref()
        && !is_canonical_role_key(role_key)
    {
        return Err(invalid_query_value(
            "role_key",
            "Role key must be programmer, reviewer or orchestrator.",
        ));
    }
    let provider = ActiveKnowledgeProvider::new(state.pool().clone());
    let slice = provider
        .load_slice_view(project_id, role_key.as_deref())
        .await
        .map_err(map_service_error)?;
    json_ok_with_etag(&slice, None)
}

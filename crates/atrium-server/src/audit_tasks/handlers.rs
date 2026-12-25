//! HTTP routes for audit report reads and remediation task generation (P3-06).
//!
//! Routes:
//! - `GET /api/v1/projects/{project_id}/audit-reports` — paginated/filterable report list;
//! - `GET /api/v1/audit-reports/{report_id}` — report detail with findings/links;
//! - `GET /api/v1/tasks/{task_id}/audit-reports` — reports for one task;
//! - `GET /api/v1/runs/{run_id}/audit-reports` — reports for one run;
//! - `POST /api/v1/audit-reports/{report_id}/remediation-tasks` — explicit selected/all finding
//!   remediation task generation (idempotent, member+ `task:write`, CSRF for cookie sessions).
//!
//! Reads allow project members/viewers/testers/managers/owners and read-only PATs with any of
//! `task:read`, `run:read` or `project:read`; non-members and non-allowlisted PATs receive `404`;
//! agent tokens are rejected globally by the token policy middleware. Every read is bounded and
//! redacted; report artifact refs download through the existing authenticated artifact route.

use std::collections::BTreeMap;

use atrium_contracts::audit_tasks::{
    AuditFindingSeverity, AuditReportListQuery, AuditReportPage, AuditReportView,
    AuditRequestListQuery, AuditRequestPage, AuditRequestStartRequest,
    CreateRemediationTasksRequest, CreateRemediationTasksResponse, DismissFindingRequest,
    RestoreFindingRequest,
};
use atrium_contracts::ids::{RunId, TaskId};
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::{Validate, ValidationIssue, ValidationLocation};
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{
    authorize_project, load_run_authorized, load_task_authorized, require_actor,
};
use crate::api::http::{
    CursorPosition, database_error, datetime_from_micros, datetime_from_timestamp, datetime_micros,
    decode_cursor, encode_cursor, invalid_query_value, json_ok, parse_path_uuid, parse_query_pairs,
    parse_query_u32, parse_query_uuid, query_validation_failed, read_json_body,
    reject_unknown_query, single_query_value,
};
use crate::audit_tasks::model::{AuditReportRecord, AuditTaskError};
use crate::audit_tasks::requests::{
    AuditRequestCreateContext, AuditRequestWriteOutcome, ListAuditRequestsFilter,
    create_audit_request as create_audit_request_service,
    list_audit_requests as list_audit_request_rows,
};
use crate::audit_tasks::service::{
    AuditRequestMeta, AuditTaskService, FindingActionContext, FindingStatusWriteOutcome,
    ListReportsFilter, RemediationContext, RemediationIdempotency, RemediationWriteOutcome,
};
use crate::auth::{Principal, RequestContext};
use crate::authz::Capability;
use crate::error::{ApiError, ApiResult, ErrorCode};

/// PAT scopes accepted for read-only audit report access.
pub const AUDIT_REPORT_READ_SCOPES: &[&str] = &["task:read", "run:read", "project:read"];

const DEFAULT_LIMIT: u32 = 50;

/// Returns the audit tasks router merged by [`crate::build_router`].
pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/projects/{project_id}/audit-reports",
            get(list_project_reports),
        )
        .route("/api/v1/audit-reports/{report_id}", get(get_report))
        .route(
            "/api/v1/tasks/{task_id}/audit-reports",
            get(list_task_reports),
        )
        .route("/api/v1/runs/{run_id}/audit-reports", get(list_run_reports))
        .route(
            "/api/v1/audit-reports/{report_id}/remediation-tasks",
            post(create_remediation_tasks),
        )
        .route(
            "/api/v1/audit-reports/{report_id}/findings/{finding_key}/dismiss",
            post(dismiss_finding),
        )
        .route(
            "/api/v1/audit-reports/{report_id}/findings/{finding_key}/restore",
            post(restore_finding),
        )
        .route(
            "/api/v1/projects/{project_id}/audit-requests",
            get(list_audit_requests).post(create_audit_request),
        )
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

fn map_audit_error(error: AuditTaskError) -> ApiError {
    match error {
        AuditTaskError::Validation(issues) => crate::api::http::validation_failed_error(issues),
        AuditTaskError::NotFound => ApiError::not_found(),
        AuditTaskError::Archived => {
            ApiError::new(ErrorCode::Conflict, "Project is archived and read-only.")
        }
        AuditTaskError::IdempotencyConflict => ApiError::new(
            ErrorCode::IdempotencyConflict,
            "Idempotency key was reused with a different request.",
        ),
        AuditTaskError::Conflict(message) => ApiError::new(ErrorCode::Conflict, message),
        AuditTaskError::CorruptRow(context) => {
            tracing::error!(context, "stored audit row is malformed");
            ApiError::internal_error()
        }
        AuditTaskError::Internal(context) => {
            tracing::error!(context, "audit task operation failed");
            ApiError::internal_error()
        }
        AuditTaskError::Database(error) => database_error(&error),
    }
}

fn report_view(record: &AuditReportRecord) -> ApiResult<AuditReportView> {
    record.to_view().map_err(map_audit_error)
}

fn parse_optional_timestamp(
    params: &BTreeMap<String, Vec<String>>,
    name: &str,
) -> ApiResult<Option<Timestamp>> {
    let Some(raw) = single_query_value(params, name)? else {
        return Ok(None);
    };
    Timestamp::parse(raw)
        .map(Some)
        .map_err(|_| invalid_query_value(name, "Must be an RFC 3339 UTC millisecond timestamp."))
}

fn parse_list_query(
    uri: &axum::http::Uri,
    fixed_task_id: Option<Uuid>,
    fixed_run_id: Option<Uuid>,
    allow_task_run_filters: bool,
) -> ApiResult<AuditReportListQuery> {
    let params = parse_query_pairs(uri);
    let mut allowed = vec![
        "limit",
        "cursor",
        "severity",
        "created_after",
        "created_before",
    ];
    if allow_task_run_filters {
        allowed.push("task_id");
        allowed.push("run_id");
    }
    reject_unknown_query(&params, &allowed)?;
    let task_id = if allow_task_run_filters {
        parse_query_uuid(&params, "task_id")?.map(TaskId::from_uuid)
    } else {
        fixed_task_id.map(TaskId::from_uuid)
    };
    let run_id = if allow_task_run_filters {
        parse_query_uuid(&params, "run_id")?.map(RunId::from_uuid)
    } else {
        fixed_run_id.map(RunId::from_uuid)
    };
    let severity = match params.get("severity") {
        Some(values) => {
            let mut parsed = Vec::new();
            for raw in values {
                let value = AuditFindingSeverity::parse(raw).ok_or_else(|| {
                    invalid_query_value("severity", "Unknown audit finding severity.")
                })?;
                if !parsed.contains(&value) {
                    parsed.push(value);
                }
            }
            parsed
        }
        None => Vec::new(),
    };
    let query = AuditReportListQuery {
        limit: parse_query_u32(&params, "limit")?,
        cursor: single_query_value(&params, "cursor")?.map(str::to_owned),
        task_id,
        run_id,
        severity,
        created_after: parse_optional_timestamp(&params, "created_after")?,
        created_before: parse_optional_timestamp(&params, "created_before")?,
    };
    let mut issues = query.validation_issues();
    for issue in &mut issues {
        issue.location = ValidationLocation::Query;
    }
    if !issues.is_empty() {
        return Err(query_validation_failed(issues));
    }
    Ok(query)
}

fn severity_scope(values: &[AuditFindingSeverity]) -> String {
    let mut names: Vec<&str> = values.iter().map(|value| value.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    names.join(",")
}

fn list_scope(project_id: Uuid, query: &AuditReportListQuery, limit: u32) -> String {
    format!(
        "audit_reports:v1:project={project_id}:task={}:run={}:severity={}:after={}:before={}:limit={limit}",
        query.task_id.map_or_else(String::new, |id| id.to_string()),
        query.run_id.map_or_else(String::new, |id| id.to_string()),
        severity_scope(&query.severity),
        query
            .created_after
            .map_or_else(String::new, |value| value.to_string()),
        query
            .created_before
            .map_or_else(String::new, |value| value.to_string()),
    )
}

async fn list_reports_response(
    state: &AppState,
    project_id: Uuid,
    query: AuditReportListQuery,
) -> ApiResult<Response> {
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    let scope = list_scope(project_id, &query, limit);
    let cursor_position = query
        .cursor
        .as_deref()
        .map(|raw| decode_cursor(raw, &scope))
        .transpose()?;
    let cursor = cursor_position
        .map(|position| -> ApiResult<(OffsetDateTime, Uuid)> {
            Ok((datetime_from_micros(position.key)?, position.id))
        })
        .transpose()?;
    let filter = ListReportsFilter {
        project_id,
        task_id: query.task_id.map(TaskId::as_uuid),
        run_id: query.run_id.map(RunId::as_uuid),
        severity: query.severity.clone(),
        created_after: query
            .created_after
            .map(datetime_from_timestamp)
            .transpose()?,
        created_before: query
            .created_before
            .map(datetime_from_timestamp)
            .transpose()?,
        cursor,
        limit,
    };
    let service = AuditTaskService::new(state.pool().clone());
    let records = service
        .list_reports(&filter)
        .await
        .map_err(map_audit_error)?;
    let page_size = usize::try_from(limit).map_err(|_| ApiError::internal_error())?;
    let has_more = records.len() > page_size;
    let mut items = Vec::with_capacity(records.len().min(page_size));
    let mut last_cursor = None;
    for record in records.iter().take(page_size) {
        last_cursor = Some(CursorPosition {
            key: datetime_micros(record.created_at)?,
            id: record.id,
        });
        items.push(report_view(record)?);
    }
    let next_cursor = if has_more {
        last_cursor
            .map(|position| encode_cursor(&scope, position))
            .transpose()?
    } else {
        None
    };
    let page = AuditReportPage::new(items, next_cursor);
    json_ok(&page, None)
}

async fn list_project_reports(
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
        Capability::TaskRead,
        AUDIT_REPORT_READ_SCOPES,
    )
    .await?;
    let query = parse_list_query(request.uri(), None, None, true)?;
    list_reports_response(&state, project_id, query).await
}

async fn list_task_reports(
    State(state): State<AppState>,
    principal: Principal,
    Path(task_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let task_id = parse_path_uuid(&task_id)?;
    let (task, _) = load_task_authorized(
        &state,
        &actor,
        task_id,
        Capability::TaskRead,
        AUDIT_REPORT_READ_SCOPES,
    )
    .await?;
    let query = parse_list_query(request.uri(), Some(task.id), None, false)?;
    list_reports_response(&state, task.project_id, query).await
}

async fn list_run_reports(
    State(state): State<AppState>,
    principal: Principal,
    Path(run_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let run_id = parse_path_uuid(&run_id)?;
    let access = load_run_authorized(
        &state,
        &actor,
        run_id,
        Capability::RunRead,
        AUDIT_REPORT_READ_SCOPES,
    )
    .await?;
    let query = parse_list_query(request.uri(), None, Some(access.run.id), false)?;
    list_reports_response(&state, access.task.project_id, query).await
}

async fn get_report(
    State(state): State<AppState>,
    principal: Principal,
    Path(report_id): Path<String>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let report_id = parse_path_uuid(&report_id)?;
    let service = AuditTaskService::new(state.pool().clone());
    let record = service
        .get_report(report_id)
        .await
        .map_err(map_audit_error)?
        .ok_or_else(ApiError::not_found)?;
    authorize_project(
        &state,
        &actor,
        record.project_id,
        Capability::TaskRead,
        AUDIT_REPORT_READ_SCOPES,
    )
    .await?;
    json_ok(&report_view(&record)?, None)
}

fn parse_idempotency_key(headers: &HeaderMap) -> ApiResult<Option<String>> {
    let Some(value) = headers.get(atrium_contracts::HEADER_IDEMPOTENCY_KEY) else {
        return Ok(None);
    };
    let raw = value.to_str().map_err(|_| {
        crate::api::http::validation_failed_error(vec![ValidationIssue::header(
            "/Idempotency-Key",
            "invalid_format",
            "Idempotency-Key must be 1..=200 printable characters.",
        )])
    })?;
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 200 || trimmed.chars().any(char::is_control)
    {
        return Err(crate::api::http::validation_failed_error(vec![
            ValidationIssue::header(
                "/Idempotency-Key",
                "invalid_format",
                "Idempotency-Key must be 1..=200 printable characters.",
            ),
        ]));
    }
    Ok(Some(trimmed.to_owned()))
}

fn hex_lower(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(&mut output, "{byte:02x}");
    }
    output
}

fn request_fingerprint<T: serde::Serialize>(route: &str, body: &T) -> ApiResult<String> {
    let canonical = serde_json::to_vec(body).map_err(|_| ApiError::internal_error())?;
    let mut hasher = Sha256::new();
    hasher.update(route.as_bytes());
    hasher.update([0u8]);
    hasher.update(canonical);
    Ok(format!("sha256:{}", hex_lower(&hasher.finalize())))
}

fn finding_status_response(outcome: FindingStatusWriteOutcome) -> ApiResult<Response> {
    let (view, replay): (AuditReportView, bool) = match outcome {
        FindingStatusWriteOutcome::Applied(view) => (view, false),
        FindingStatusWriteOutcome::Replayed(view) => (view, true),
    };
    let body = serde_json::to_value(&view).map_err(|_| ApiError::internal_error())?;
    let mut response = (StatusCode::OK, axum::Json(body)).into_response();
    if replay {
        response.headers_mut().insert(
            HeaderName::from_static("x-atrium-idempotent-replay"),
            HeaderValue::from_static("true"),
        );
    }
    Ok(response)
}

fn remediation_response(outcome: RemediationWriteOutcome) -> ApiResult<Response> {
    let (response, replay): (CreateRemediationTasksResponse, bool) = match outcome {
        RemediationWriteOutcome::Applied(response) => (response, false),
        RemediationWriteOutcome::Replayed(response) => (response, true),
    };
    let body = serde_json::to_value(&response).map_err(|_| ApiError::internal_error())?;
    let mut response = (StatusCode::OK, axum::Json(body)).into_response();
    if replay {
        response.headers_mut().insert(
            HeaderName::from_static("x-atrium-idempotent-replay"),
            HeaderValue::from_static("true"),
        );
    }
    Ok(response)
}

async fn create_remediation_tasks(
    State(state): State<AppState>,
    principal: Principal,
    request_context: RequestContext,
    Path(report_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let report_id = parse_path_uuid(&report_id)?;
    let service = AuditTaskService::new(state.pool().clone());
    let record = service
        .get_report(report_id)
        .await
        .map_err(map_audit_error)?
        .ok_or_else(ApiError::not_found)?;
    authorize_project(
        &state,
        &actor,
        record.project_id,
        Capability::TaskWrite,
        &["task:write"],
    )
    .await?;
    let idempotency_key = parse_idempotency_key(request.headers())?;
    let body: CreateRemediationTasksRequest = read_json_body(request).await?;
    let route = format!("POST /api/v1/audit-reports/{report_id}/remediation-tasks");
    let idempotency = match idempotency_key {
        Some(key) => Some(RemediationIdempotency {
            actor_key: format!("user:{}", actor.account_id),
            route: route.clone(),
            key,
            request_hash: request_fingerprint(&route, &body)?,
        }),
        None => None,
    };
    let context = RemediationContext {
        report_id,
        actor_account_id: actor.account_id,
        token_id: actor
            .principal
            .token_id
            .map(atrium_contracts::ids::PatId::as_uuid),
        now: state.auth().now(),
        idempotency,
        request_meta: AuditRequestMeta {
            request_id: Some(request_context.request_id),
            ip_address: request_context.ip_address.clone(),
            user_agent: request_context.user_agent.clone(),
        },
    };
    let outcome = service
        .create_remediation_tasks(&context, &body)
        .await
        .map_err(map_audit_error)?;
    remediation_response(outcome)
}

async fn finding_action_response(
    state: &AppState,
    principal: &Principal,
    request_context: RequestContext,
    report_id: &str,
    finding_key: &str,
    request: Request,
    action: FindingAction,
) -> ApiResult<Response> {
    let actor = require_actor(principal)?;
    let report_id = parse_path_uuid(report_id)?;
    let service = AuditTaskService::new(state.pool().clone());
    let record = service
        .get_report(report_id)
        .await
        .map_err(map_audit_error)?
        .ok_or_else(ApiError::not_found)?;
    authorize_project(
        state,
        &actor,
        record.project_id,
        Capability::TaskWrite,
        &["task:write"],
    )
    .await?;
    let idempotency_key = parse_idempotency_key(request.headers())?;
    let route = format!(
        "POST /api/v1/audit-reports/{report_id}/findings/{finding_key}/{}",
        action.route_segment()
    );
    let request_meta = AuditRequestMeta {
        request_id: Some(request_context.request_id),
        ip_address: request_context.ip_address.clone(),
        user_agent: request_context.user_agent.clone(),
    };
    let now = state.auth().now();
    let token_id = actor
        .principal
        .token_id
        .map(atrium_contracts::ids::PatId::as_uuid);
    let outcome = match action {
        FindingAction::Dismiss => {
            let body: DismissFindingRequest = read_json_body(request).await?;
            let idempotency = match idempotency_key {
                Some(key) => Some(RemediationIdempotency {
                    actor_key: format!("user:{}", actor.account_id),
                    route: route.clone(),
                    key,
                    request_hash: request_fingerprint(&route, &body)?,
                }),
                None => None,
            };
            let context = FindingActionContext {
                report_id,
                finding_key: finding_key.to_owned(),
                actor_account_id: actor.account_id,
                token_id,
                now,
                idempotency,
                request_meta,
            };
            service
                .dismiss_finding(&context, &body)
                .await
                .map_err(map_audit_error)?
        }
        FindingAction::Restore => {
            let body: RestoreFindingRequest = read_json_body(request).await?;
            let idempotency = match idempotency_key {
                Some(key) => Some(RemediationIdempotency {
                    actor_key: format!("user:{}", actor.account_id),
                    route: route.clone(),
                    key,
                    request_hash: request_fingerprint(&route, &body)?,
                }),
                None => None,
            };
            let context = FindingActionContext {
                report_id,
                finding_key: finding_key.to_owned(),
                actor_account_id: actor.account_id,
                token_id,
                now,
                idempotency,
                request_meta,
            };
            service
                .restore_finding(&context, &body)
                .await
                .map_err(map_audit_error)?
        }
    };
    finding_status_response(outcome)
}

#[derive(Clone, Copy)]
enum FindingAction {
    Dismiss,
    Restore,
}

impl FindingAction {
    const fn route_segment(self) -> &'static str {
        match self {
            Self::Dismiss => "dismiss",
            Self::Restore => "restore",
        }
    }
}

async fn dismiss_finding(
    State(state): State<AppState>,
    principal: Principal,
    request_context: RequestContext,
    Path((report_id, finding_key)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    finding_action_response(
        &state,
        &principal,
        request_context,
        &report_id,
        &finding_key,
        request,
        FindingAction::Dismiss,
    )
    .await
}

async fn restore_finding(
    State(state): State<AppState>,
    principal: Principal,
    request_context: RequestContext,
    Path((report_id, finding_key)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    finding_action_response(
        &state,
        &principal,
        request_context,
        &report_id,
        &finding_key,
        request,
        FindingAction::Restore,
    )
    .await
}

async fn create_audit_request(
    State(state): State<AppState>,
    principal: Principal,
    request_context: RequestContext,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::TaskWrite,
        &["task:write"],
    )
    .await?;
    let idempotency_key = parse_idempotency_key(request.headers())?;
    let body: AuditRequestStartRequest = read_json_body(request).await?;
    let route = format!("POST /api/v1/projects/{project_id}/audit-requests");
    let idempotency = match idempotency_key {
        Some(key) => Some(RemediationIdempotency {
            actor_key: format!("user:{}", actor.account_id),
            route: route.clone(),
            key,
            request_hash: request_fingerprint(&route, &body)?,
        }),
        None => None,
    };
    let context = AuditRequestCreateContext {
        project_id,
        actor_account_id: actor.account_id,
        token_id: actor
            .principal
            .token_id
            .map(atrium_contracts::ids::PatId::as_uuid),
        now: state.auth().now(),
        idempotency,
        request_meta: AuditRequestMeta {
            request_id: Some(request_context.request_id),
            ip_address: request_context.ip_address.clone(),
            user_agent: request_context.user_agent.clone(),
        },
    };
    let outcome = create_audit_request_service(state.pool(), &context, &body)
        .await
        .map_err(map_audit_error)?;
    let (view, replay) = match outcome {
        AuditRequestWriteOutcome::Applied(view) => (view, false),
        AuditRequestWriteOutcome::Replayed(view) => (view, true),
    };
    let body = serde_json::to_value(&view).map_err(|_| ApiError::internal_error())?;
    let status = if replay {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    let mut response = (status, axum::Json(body)).into_response();
    if replay {
        response.headers_mut().insert(
            HeaderName::from_static("x-atrium-idempotent-replay"),
            HeaderValue::from_static("true"),
        );
    }
    Ok(response)
}

async fn list_audit_requests(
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
        Capability::TaskRead,
        AUDIT_REPORT_READ_SCOPES,
    )
    .await?;
    let params = parse_query_pairs(request.uri());
    reject_unknown_query(&params, &["limit", "cursor"])?;
    let query = AuditRequestListQuery {
        limit: parse_query_u32(&params, "limit")?,
        cursor: single_query_value(&params, "cursor")?.map(str::to_owned),
    };
    let mut issues = query.validation_issues();
    for issue in &mut issues {
        issue.location = ValidationLocation::Query;
    }
    if !issues.is_empty() {
        return Err(query_validation_failed(issues));
    }
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    let scope = format!("audit_requests:v1:project={project_id}:limit={limit}");
    let cursor_position = query
        .cursor
        .as_deref()
        .map(|raw| decode_cursor(raw, &scope))
        .transpose()?;
    let cursor = cursor_position
        .map(|position| -> ApiResult<(OffsetDateTime, Uuid)> {
            Ok((datetime_from_micros(position.key)?, position.id))
        })
        .transpose()?;
    let records = list_audit_request_rows(
        state.pool(),
        &ListAuditRequestsFilter {
            project_id,
            cursor,
            limit,
        },
    )
    .await
    .map_err(map_audit_error)?;
    let page_size = usize::try_from(limit).map_err(|_| ApiError::internal_error())?;
    let has_more = records.len() > page_size;
    let mut items = Vec::with_capacity(records.len().min(page_size));
    let mut last_cursor = None;
    for record in records.iter().take(page_size) {
        last_cursor = Some(CursorPosition {
            key: datetime_micros(record.created_at)?,
            id: record.id,
        });
        items.push(record.to_view().map_err(map_audit_error)?);
    }
    let next_cursor = if has_more {
        last_cursor
            .map(|position| encode_cursor(&scope, position))
            .transpose()?
    } else {
        None
    };
    let page = AuditRequestPage::new(items, next_cursor);
    json_ok(&page, None)
}

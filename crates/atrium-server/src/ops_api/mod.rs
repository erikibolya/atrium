//! Admin-only Atrium Ops observability read API (P7-01).
//!
//! Routes (all require owner/admin account sessions or PATs with `ops:read`/`ops:admin`, and
//! reject agent tokens through the global token policy and handler checks):
//!
//! - `GET /api/v1/ops/overview` — consistent service/readiness/worker/queue/run/storage/alert
//!   snapshot;
//! - `GET /api/v1/ops/version` — honest version/build/migration/uptime/config summary;
//! - `GET /api/v1/ops/logs` — bounded redacted in-process ring query with filters/cursor;
//! - `GET /api/v1/ops/alerts` — deterministic alert states with stable `since`/`last_changed`;
//! - `GET /api/v1/ops/runs` — bounded active/stuck/awaiting-review/recent-failed run snapshot;
//! - `GET /api/v1/ops/storage` — artifact usage/quota/retention/backup verification snapshot;
//! - `GET /api/v1/ops/workers/{worker_id}` — safe worker detail (capabilities/toolchains/allowlist).
//!
//! `GET /api/v1/ops/metrics`, `/api/v1/ops/workers` and `/api/v1/ops/queue` remain served by the
//! P3-08 metrics module and reuse the same read models. P7-01 is read-only: no handler mutates
//! domain state, events or audit rows (cookie-method CSRF is therefore not required for GETs;
//! future unsafe Ops endpoints must use `ops:admin` + CSRF per the P7 phase contract).

use atrium_contracts::auth::PrincipalKind;
use atrium_contracts::ids::ProjectId;
use atrium_contracts::ops::{
    OPS_LOG_DEFAULT_LIMIT, OpsLogLevel, OpsLogListQuery, OpsLogsView, OpsRunCategory,
    OpsRunListQuery, OpsStorageQuery,
};
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::{Validate, ValidationIssue};
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::http::Uri;
use axum::response::Response;
use axum::routing::get;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::AppState;
use crate::api::access::require_actor;
use crate::api::http::{
    CursorPosition, decode_cursor, encode_cursor, forbidden_error, insufficient_scope_error,
    json_ok, parse_path_uuid, parse_query_pairs, parse_query_u32, parse_query_uuid,
    query_validation_failed, reject_unknown_query, single_query_value, timestamp_from_datetime,
    unknown_query_param,
};
use crate::auth::Principal;
use crate::authz::{AccessPolicy, GlobalCapability};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::observability::logging::global_log_store;
use crate::observability::snapshot::ObservabilityService;
use crate::observability::version::process_started_at_or;
use crate::tokens::principal_has_any_scope;

/// PAT scopes accepted for read-only Ops observability routes.
pub const OPS_READ_SCOPES: &[&str] = &["ops:read", "ops:admin"];

const LOG_QUERY_PARAMS: &[&str] = &[
    "level",
    "target",
    "request_id",
    "project_id",
    "worker_id",
    "actor_id",
    "q",
    "since",
    "limit",
    "cursor",
];
const RUN_QUERY_PARAMS: &[&str] = &["category", "project_id", "limit", "cursor"];
const STORAGE_QUERY_PARAMS: &[&str] = &["limit"];

/// Returns the Ops observability router merged by [`crate::build_router`].
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/ops/overview", get(get_overview))
        .route("/api/v1/ops/version", get(get_version))
        .route("/api/v1/ops/logs", get(get_logs))
        .route("/api/v1/ops/alerts", get(get_alerts))
        .route("/api/v1/ops/runs", get(get_runs))
        .route("/api/v1/ops/storage", get(get_storage))
        .route("/api/v1/ops/workers/{worker_id}", get(get_worker_detail))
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
        && !principal_has_any_scope(principal, OPS_READ_SCOPES)
    {
        return Err(insufficient_scope_error(
            "Token lacks the required ops:read scope.",
        ));
    }
    Ok(())
}

fn service_for(state: &AppState, now_ts: Timestamp) -> ObservabilityService {
    ObservabilityService::new(
        state.pool().clone(),
        state.config().clone(),
        state.artifact_store().clone(),
        process_started_at_or(now_ts),
    )
}

async fn get_overview(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    require_ops_reader(&principal)?;
    reject_all_query_params(request.uri())?;
    let now = state.auth().now();
    let now_ts = timestamp_from_datetime(now)?;
    let view = service_for(&state, now_ts).load_overview(now).await?;
    json_ok(&view, None)
}

async fn get_version(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    require_ops_reader(&principal)?;
    reject_all_query_params(request.uri())?;
    let now = state.auth().now();
    let now_ts = timestamp_from_datetime(now)?;
    let view = service_for(&state, now_ts).load_version(now).await?;
    json_ok(&view, None)
}

async fn get_alerts(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    require_ops_reader(&principal)?;
    reject_all_query_params(request.uri())?;
    let now = state.auth().now();
    let now_ts = timestamp_from_datetime(now)?;
    let view = service_for(&state, now_ts).load_alerts(now).await?;
    json_ok(&view, None)
}

async fn get_runs(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    require_ops_reader(&principal)?;
    let query = parse_run_query(request.uri())?;
    let now = state.auth().now();
    let now_ts = timestamp_from_datetime(now)?;
    let view = service_for(&state, now_ts).load_runs(&query, now).await?;
    json_ok(&view, None)
}

async fn get_storage(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    require_ops_reader(&principal)?;
    let query = parse_storage_query(request.uri())?;
    let now = state.auth().now();
    let now_ts = timestamp_from_datetime(now)?;
    let view = service_for(&state, now_ts)
        .load_storage(&query, now)
        .await?;
    json_ok(&view, None)
}

async fn get_worker_detail(
    State(state): State<AppState>,
    principal: Principal,
    Path(worker_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    require_ops_reader(&principal)?;
    reject_all_query_params(request.uri())?;
    let worker_id = parse_path_uuid(&worker_id)?;
    let now = state.auth().now();
    let now_ts = timestamp_from_datetime(now)?;
    let view = service_for(&state, now_ts)
        .load_worker_detail(worker_id, now)
        .await?;
    json_ok(&view, None)
}

async fn get_logs(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    require_ops_reader(&principal)?;
    let parsed = parse_log_query(request.uri())?;
    let now = state.auth().now();
    let now_ts = timestamp_from_datetime(now)?;
    let scope = logs_cursor_scope(&parsed.query);
    let before_seq = parsed
        .before_seq
        .as_deref()
        .map(|cursor| decode_log_cursor(cursor, &scope))
        .transpose()?;
    let result = global_log_store().query(&parsed.query, before_seq, parsed.limit, now_ts);
    let next_cursor = result
        .next_seq
        .map(|seq| encode_log_cursor(&scope, seq))
        .transpose()?;
    let view = OpsLogsView {
        server_time: now_ts,
        as_of: now_ts,
        items: result.items,
        next_cursor,
        has_more: result.has_more,
        retention: result.retention,
    };
    json_ok(&view, None)
}

struct ParsedLogQuery {
    query: OpsLogListQuery,
    limit: u32,
    before_seq: Option<String>,
}

fn parse_log_query(uri: &Uri) -> ApiResult<ParsedLogQuery> {
    let params = parse_query_pairs(uri);
    reject_unknown_query(&params, LOG_QUERY_PARAMS)?;
    let level = single_query_value(&params, "level")?
        .map(parse_log_level)
        .transpose()?;
    let target = single_query_value(&params, "target")?.map(str::to_owned);
    let request_id = single_query_value(&params, "request_id")?.map(str::to_owned);
    let project_id_raw = single_query_value(&params, "project_id")?;
    let project_id = project_id_raw
        .map(|raw| {
            ProjectId::parse(raw.trim()).map_err(|_| {
                query_validation_failed(vec![ValidationIssue::query(
                    "/project_id",
                    "invalid_format",
                    "Must be a canonical UUIDv7 project id.",
                )])
            })
        })
        .transpose()?;
    let worker_id = single_query_value(&params, "worker_id")?.map(str::to_owned);
    let actor_id = single_query_value(&params, "actor_id")?.map(str::to_owned);
    let q = single_query_value(&params, "q")?.map(str::to_owned);
    let since = single_query_value(&params, "since")?
        .map(|raw| parse_timestamp_query(raw, "since"))
        .transpose()?;
    let limit = parse_query_u32(&params, "limit")?;
    let cursor = single_query_value(&params, "cursor")?.map(str::to_owned);
    let query = OpsLogListQuery {
        level,
        target,
        request_id,
        project_id,
        worker_id,
        actor_id,
        q,
        since,
        limit,
        cursor: cursor.clone(),
    };
    query.validate().map_err(query_validation_failed)?;
    Ok(ParsedLogQuery {
        limit: limit.unwrap_or(OPS_LOG_DEFAULT_LIMIT),
        before_seq: cursor,
        query,
    })
}

fn parse_run_query(uri: &Uri) -> ApiResult<OpsRunListQuery> {
    let params = parse_query_pairs(uri);
    reject_unknown_query(&params, RUN_QUERY_PARAMS)?;
    let category = single_query_value(&params, "category")?
        .map(parse_run_category)
        .transpose()?;
    let project_id = parse_query_uuid(&params, "project_id")?.map(ProjectId::from_uuid);
    let limit = parse_query_u32(&params, "limit")?;
    let cursor = single_query_value(&params, "cursor")?.map(str::to_owned);
    let query = OpsRunListQuery {
        category,
        project_id,
        limit,
        cursor,
    };
    query.validate().map_err(query_validation_failed)?;
    Ok(query)
}

fn parse_storage_query(uri: &Uri) -> ApiResult<OpsStorageQuery> {
    let params = parse_query_pairs(uri);
    reject_unknown_query(&params, STORAGE_QUERY_PARAMS)?;
    let limit = parse_query_u32(&params, "limit")?;
    let query = OpsStorageQuery { limit };
    query.validate().map_err(query_validation_failed)?;
    Ok(query)
}

fn reject_all_query_params(uri: &Uri) -> ApiResult<()> {
    let params = parse_query_pairs(uri);
    if let Some(name) = params.keys().next() {
        return Err(unknown_query_param(name));
    }
    Ok(())
}

fn parse_log_level(raw: &str) -> ApiResult<OpsLogLevel> {
    OpsLogLevel::parse(raw.trim()).ok_or_else(|| {
        query_validation_failed(vec![ValidationIssue::query(
            "/level",
            "invalid_enum",
            "Must be one of: trace, debug, info, warn, error.",
        )])
    })
}

fn parse_run_category(raw: &str) -> ApiResult<OpsRunCategory> {
    OpsRunCategory::parse(raw.trim()).ok_or_else(|| {
        query_validation_failed(vec![ValidationIssue::query(
            "/category",
            "invalid_enum",
            "Must be one of: active, stuck, awaiting_review, recent_failed.",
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

fn logs_cursor_scope(query: &OpsLogListQuery) -> String {
    let mut filter = query.clone();
    filter.limit = None;
    filter.cursor = None;
    let canonical = serde_json::to_vec(&filter).unwrap_or_default();
    let digest = Sha256::digest(&canonical);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }
    format!("ops_logs:v1:{hex}")
}

fn encode_log_cursor(scope: &str, seq: u64) -> ApiResult<String> {
    let key = i64::try_from(seq).map_err(|_| ApiError::internal_error())?;
    encode_cursor(
        scope,
        CursorPosition {
            key,
            id: Uuid::nil(),
        },
    )
}

fn decode_log_cursor(cursor: &str, scope: &str) -> ApiResult<u64> {
    let position = decode_cursor(cursor, scope)?;
    if position.id != Uuid::nil() {
        return Err(ApiError::new(ErrorCode::InvalidCursor, "Invalid cursor."));
    }
    u64::try_from(position.key)
        .ok()
        .filter(|seq| *seq > 0)
        .ok_or_else(|| ApiError::new(ErrorCode::InvalidCursor, "Invalid cursor."))
}

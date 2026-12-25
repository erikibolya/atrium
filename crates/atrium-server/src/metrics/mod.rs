//! Read-only metrics and Ops health snapshot endpoints (P3-08).
//!
//! Routes:
//! - `GET /api/v1/projects/{project_id}/metrics` — project-scoped run/throughput/cost/failure/
//!   review/task/loop read model in one repeatable-read, read-only PostgreSQL snapshot.
//! - `GET /api/v1/ops/metrics` — global run/throughput/cost/failure aggregates plus worker/queue
//!   health summaries and per-project loop/queue summaries (owner/admin or PAT `ops:read`/`ops:admin`).
//! - `GET /api/v1/ops/workers` — global worker health snapshot with safe fields only.
//! - `GET /api/v1/ops/queue` — global queue/lease/task health snapshot plus per-project summaries.
//!
//! Project metrics accepts project members/global admins with any read membership role through
//! the shared [`crate::authz::AccessPolicy`] (`Capability::RunRead`), PAT scopes `project:read` or
//! `run:read` with the token project allowlist enforced (read-only PATs allowed), and rejects
//! agent tokens. Non-members receive `404 not_found`; archived projects stay readable.
//!
//! Ops endpoints require a global owner/admin session or a PAT owned by a global owner/admin with
//! `ops:read` or `ops:admin` (read-only PATs allowed on these GET-only routes). Non-admin sessions
//! and non-admin PATs receive `403 forbidden`; agent tokens are rejected with
//! `403 insufficient_scope`. No reads mutate domain state or emit events/audit rows.
//!
//! Query filters (`from`, `to`, `bucket`) are strict: unknown query params return
//! `400 malformed_request`; invalid timestamp/bucket/range values return `422 validation_failed`
//! with query-location issues. Responses carry `server_time`, `as_of` and `as_of_seq`.

pub mod pure;
pub mod service;

use atrium_contracts::metrics::{MetricsBucket, MetricsQuery};
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::{Validate, ValidationIssue};
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::http::Uri;
use axum::response::Response;
use axum::routing::get;

use crate::AppState;
use crate::api::access::{authorize_project_conn, require_actor};
use crate::api::http::{
    database_error, forbidden_error, insufficient_scope_error, json_ok, parse_path_uuid,
    parse_query_pairs, query_validation_failed, reject_unknown_query, single_query_value,
    unknown_query_param,
};
use crate::auth::Principal;
use crate::authz::{AccessPolicy, Capability, GlobalCapability};
use crate::error::{ApiError, ApiResult};
use crate::tokens::principal_has_any_scope;

pub use service::MetricsService;

/// PAT scopes accepted for read-only project metrics access.
pub const PROJECT_METRICS_READ_SCOPES: &[&str] = &["project:read", "run:read"];
/// PAT scopes accepted for read-only Ops endpoints.
pub const OPS_METRICS_READ_SCOPES: &[&str] = &["ops:read", "ops:admin"];

const METRICS_QUERY_PARAMS: &[&str] = &["from", "to", "bucket"];
const PROJECT_METRICS_QUERY_PARAMS: &[&str] = &["from", "to", "bucket", "role_key", "team_id"];

/// Returns the metrics router merged by [`crate::build_router`].
pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/projects/{project_id}/metrics",
            get(get_project_metrics),
        )
        .route("/api/v1/ops/metrics", get(get_ops_metrics))
        .route("/api/v1/ops/workers", get(get_ops_workers))
        .route("/api/v1/ops/queue", get(get_ops_queue))
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

fn metrics_service_for(state: &AppState) -> MetricsService {
    MetricsService::new(state.pool().clone()).with_expected_commit(state.config().expected_commit())
}

async fn get_project_metrics(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    service::set_repeatable_read_read_only(&mut tx).await?;
    authorize_project_conn(
        tx.as_mut(),
        &actor,
        project_id,
        Capability::RunRead,
        PROJECT_METRICS_READ_SCOPES,
    )
    .await?;
    let (query, role_key) = parse_metrics_query_with_role(request.uri(), true)?;
    if !actor.allows_team(query.team_id.map(atrium_contracts::ids::TeamId::as_uuid)) {
        return Err(ApiError::not_found());
    }
    let now = state.auth().now();
    let service = metrics_service_for(&state).with_team_grants(actor.allowed_team_ids());
    let view = service
        .load_project_metrics_in_tx(&mut tx, project_id, &query, now)
        .await?;
    let role_metrics = service
        .load_project_role_metrics_in_tx(&mut tx, project_id, &query, role_key.as_deref(), now)
        .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let mut value = serde_json::to_value(&view).map_err(|_| ApiError::internal_error())?;
    if let Some(object) = value.as_object_mut() {
        object.insert(
            "role_metrics".to_owned(),
            serde_json::to_value(&role_metrics).map_err(|_| ApiError::internal_error())?,
        );
        if let Some(role_key) = role_key.as_deref() {
            object.insert(
                "role_filter".to_owned(),
                serde_json::Value::String(role_key.to_owned()),
            );
        }
    }
    json_ok(&value, None)
}

async fn get_ops_metrics(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    require_ops_reader(&principal)?;
    let (query, _) = parse_metrics_query_with_role(request.uri(), false)?;
    let now = state.auth().now();
    let view = metrics_service_for(&state)
        .load_ops_metrics(&query, now)
        .await?;
    json_ok(&view, None)
}

async fn get_ops_workers(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    require_ops_reader(&principal)?;
    reject_all_query_params(request.uri())?;
    let now = state.auth().now();
    let view = metrics_service_for(&state).load_ops_workers(now).await?;
    json_ok(&view, None)
}

async fn get_ops_queue(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    require_ops_reader(&principal)?;
    reject_all_query_params(request.uri())?;
    let now = state.auth().now();
    let view = metrics_service_for(&state).load_ops_queue(now).await?;
    json_ok(&view, None)
}

fn require_ops_reader(principal: &Principal) -> ApiResult<()> {
    let actor = require_actor(principal)?;
    if !AccessPolicy::allows_global(actor.global_role, GlobalCapability::ViewWorkers) {
        return Err(forbidden_error());
    }
    if principal.kind == atrium_contracts::auth::PrincipalKind::Pat
        && !principal_has_any_scope(principal, OPS_METRICS_READ_SCOPES)
    {
        return Err(insufficient_scope_error(
            "Token lacks the required ops:read scope.",
        ));
    }
    Ok(())
}

fn parse_metrics_query_with_role(
    uri: &Uri,
    allow_role_key: bool,
) -> ApiResult<(MetricsQuery, Option<String>)> {
    let params = parse_query_pairs(uri);
    reject_unknown_query(
        &params,
        if allow_role_key {
            PROJECT_METRICS_QUERY_PARAMS
        } else {
            METRICS_QUERY_PARAMS
        },
    )?;
    let from = single_query_value(&params, "from")?
        .map(|raw| parse_timestamp_query(raw, "from"))
        .transpose()?;
    let to = single_query_value(&params, "to")?
        .map(|raw| parse_timestamp_query(raw, "to"))
        .transpose()?;
    let bucket = single_query_value(&params, "bucket")?
        .map(parse_bucket_query)
        .transpose()?;
    let team_id = if allow_role_key {
        crate::api::http::parse_query_uuid(&params, "team_id")?
            .map(atrium_contracts::ids::TeamId::from_uuid)
    } else {
        None
    };
    let role_key = if allow_role_key {
        let raw = single_query_value(&params, "role_key")?;
        match raw {
            None => None,
            Some(value) => {
                let trimmed = value.trim();
                if trimmed.is_empty() || trimmed.chars().count() > 64 {
                    return Err(query_validation_failed(vec![ValidationIssue::query(
                        "/role_key",
                        "invalid_format",
                        "role_key must be 1..=64 characters.",
                    )]));
                }
                Some(trimmed.to_owned())
            }
        }
    } else {
        None
    };
    let query = MetricsQuery {
        from,
        to,
        bucket,
        team_id,
    };
    query.validate().map_err(query_validation_failed)?;
    Ok((query, role_key))
}

fn reject_all_query_params(uri: &Uri) -> ApiResult<()> {
    let params = parse_query_pairs(uri);
    if let Some(name) = params.keys().next() {
        return Err(unknown_query_param(name));
    }
    Ok(())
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

fn parse_bucket_query(raw: &str) -> ApiResult<MetricsBucket> {
    match raw.trim() {
        "hour" => Ok(MetricsBucket::Hour),
        "day" => Ok(MetricsBucket::Day),
        _ => Err(query_validation_failed(vec![ValidationIssue::query(
            "/bucket",
            "invalid_enum",
            "Must be one of: hour, day.",
        )])),
    }
}

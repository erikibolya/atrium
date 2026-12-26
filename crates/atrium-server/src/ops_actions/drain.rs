//! Deploy-wide maintenance drain endpoints (`/api/v1/ops/drain*`).
//!
//! Reuses the persisted P3-01 deploy drain state machine (`SupervisorService`), which is
//! inherently idempotent (start while active is a no-op; resume while inactive is a no-op) and
//! already emits audit (`supervisor.deploy_drain_started`/`resumed`) and global realtime events.
//! Owner/admin sessions (cookie+CSRF) or owner/admin PATs with `ops:action`/`ops:admin` may call
//! the mutations; reads accept `ops:read`/`ops:admin`.

use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::ValidationIssue;
use axum::Router;
use axum::extract::{Request, State};
use axum::response::Response;
use axum::routing::{get, post};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::AppState;
use crate::api::http::{
    body_validation_failed, json_ok, read_json_body_or_default, timestamp_from_datetime,
};
use crate::auth::{Principal, RequestContext};
use crate::error::{ApiError, ApiResult};
use crate::ops_actions::http::{authorize_ops_or_audit, json_action_response};
use crate::supervisor::model::DeployDrainStatus;
use crate::supervisor::service::SupervisorService;

/// Deploy-wide drain status JSON view.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeployDrainView {
    /// True while deploy-wide drain is active (new claims/enqueues stopped).
    pub active: bool,
    /// True when active leases reached zero during the active drain.
    pub drained: bool,
    /// True when the bounded timeout elapsed before active leases drained.
    pub timed_out: bool,
    /// Deploy drain revision (increments on start/resume transitions).
    pub revision: u64,
    /// Drain start time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<Timestamp>,
    /// Time active leases reached zero.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drained_at: Option<Timestamp>,
    /// Time the bounded timeout elapsed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timed_out_at: Option<Timestamp>,
    /// Time the drain was last resumed/aborted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resumed_at: Option<Timestamp>,
    /// Configured timeout in milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u32>,
    /// Bounded reason.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Active leases preventing drain completion.
    pub active_leases: u64,
    /// Distinct projects with active leases.
    pub active_projects: u64,
    /// Active workers reporting capacity.
    pub active_workers: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartDrainRequest {
    /// Optional bounded reason.
    #[serde(default)]
    pub reason: Option<String>,
    /// Optional bounded timeout in milliseconds.
    #[serde(default)]
    pub timeout_ms: Option<u32>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrainWaitRequest {
    /// Maximum time to wait for drain completion (default 5000 ms).
    #[serde(default)]
    pub timeout_ms: Option<u32>,
}

fn drain_view(status: &DeployDrainStatus) -> ApiResult<DeployDrainView> {
    Ok(DeployDrainView {
        active: status.active,
        drained: status.drained,
        timed_out: status.timed_out,
        revision: status.revision,
        started_at: status.started_at.map(timestamp_from_datetime).transpose()?,
        drained_at: status.drained_at.map(timestamp_from_datetime).transpose()?,
        timed_out_at: status
            .timed_out_at
            .map(timestamp_from_datetime)
            .transpose()?,
        resumed_at: status.resumed_at.map(timestamp_from_datetime).transpose()?,
        timeout_ms: status.timeout_ms,
        reason: status.reason.clone(),
        active_leases: status.active_leases,
        active_projects: status.active_projects,
        active_workers: status.active_workers,
    })
}

fn service_for(state: &AppState) -> SupervisorService {
    let config = crate::supervisor::SupervisorConfig::from_server_config(state.config());
    SupervisorService::with_config(state.pool().clone(), config)
        .with_artifact_store(state.artifact_store())
}

/// Returns the deploy drain router merged by the Ops actions router.
pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/ops/drain", get(get_drain))
        .route("/api/v1/ops/drain/start", post(start_drain))
        .route("/api/v1/ops/drain/wait", post(wait_drain))
        .route("/api/v1/ops/drain/resume", post(resume_drain))
        .route("/api/v1/ops/drain/abort", post(resume_drain))
}

async fn get_drain(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
) -> ApiResult<Response> {
    let _actor =
        authorize_ops_or_audit(&state, &principal, &context, "ops.drain.status", false).await?;
    let now = state.auth().now();
    let status = service_for(&state)
        .deploy_drain_status(now)
        .await
        .map_err(ApiError::from)?;
    json_ok(&drain_view(&status)?, None)
}

async fn start_drain(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    request: Request,
) -> ApiResult<Response> {
    let actor =
        authorize_ops_or_audit(&state, &principal, &context, "ops.drain.start", true).await?;
    let body: StartDrainRequest = read_json_body_or_default(request).await?;
    if let Some(reason) = body.reason.as_deref()
        && reason.chars().count() > 500
    {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/reason",
            "too_long",
            "Must be at most 500 characters.",
        )]));
    }
    if body.timeout_ms == Some(0) {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/timeout_ms",
            "out_of_range",
            "Must be positive.",
        )]));
    }
    let now = state.auth().now();
    let status = service_for(&state)
        .start_deploy_drain(
            now,
            body.timeout_ms,
            body.reason.as_deref(),
            Some(actor.account_id),
        )
        .await
        .map_err(ApiError::from)?;
    json_action_response(&drain_view(&status)?)
}

async fn wait_drain(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    request: Request,
) -> ApiResult<Response> {
    let _actor =
        authorize_ops_or_audit(&state, &principal, &context, "ops.drain.wait", true).await?;
    let body: DrainWaitRequest = read_json_body_or_default(request).await?;
    let timeout_ms = body.timeout_ms.unwrap_or(5_000);
    if timeout_ms == 0 || timeout_ms > 300_000 {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/timeout_ms",
            "out_of_range",
            "Must be between 1 and 300000 milliseconds.",
        )]));
    }
    let now = state.auth().now();
    let status = service_for(&state)
        .wait_for_deploy_drain(
            now,
            std::time::Duration::from_millis(u64::from(timeout_ms)),
            std::time::Duration::from_millis(25),
        )
        .await
        .map_err(ApiError::from)?;
    json_action_response(&drain_view(&status)?)
}

async fn resume_drain(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    request: Request,
) -> ApiResult<Response> {
    let actor =
        authorize_ops_or_audit(&state, &principal, &context, "ops.drain.resume", true).await?;
    let _body: serde_json::Value = read_json_body_or_default(request).await?;
    let now = state.auth().now();
    let status = service_for(&state)
        .resume_deploy_drain(now, Some(actor.account_id))
        .await
        .map_err(ApiError::from)?;
    json_action_response(&drain_view(&status)?)
}

#[allow(dead_code)]
fn _timestamp_now(now: OffsetDateTime) -> ApiResult<Timestamp> {
    timestamp_from_datetime(now)
}

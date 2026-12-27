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
use axum::http::HeaderMap;
use axum::response::Response;
use axum::routing::{get, post};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::api::access::MutationCredential;
use crate::api::http::{
    body_validation_failed, database_error, json_ok, parse_if_match, read_json_body_or_default,
    timestamp_from_datetime,
};
use crate::auth::{Principal, RequestContext};
use crate::error::{ApiError, ApiResult};
use crate::ops_actions::http::{authorize_ops_or_audit, json_action_response};
use crate::supervisor::model::DeployDrainStatus;
use crate::supervisor::service::{DrainAction, SupervisorService, wait_for_drain};
use crate::supervisor::{WakeReason, wake_supervisor};

/// Deploy-wide drain status JSON view.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeployDrainView {
    /// True while deploy-wide drain is active (new claims/enqueues stopped).
    pub active: bool,
    /// True once leases and in-flight automatic delivery transactions have drained.
    pub drained: bool,
    /// True when the deadline elapsed before completion was confirmed.
    pub timed_out: bool,
    /// Deploy drain revision (increments on start/resume transitions).
    pub revision: u64,
    /// Drain start time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<Timestamp>,
    /// Time the drain completed.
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

struct DrainRequest<'a> {
    state: &'a AppState,
    service: SupervisorService,
    credential: MutationCredential<'a>,
    expected: Option<u64>,
    account: Uuid,
}

impl<'a> DrainRequest<'a> {
    async fn authorize(
        state: &'a AppState,
        principal: &'a Principal,
        context: &RequestContext,
        headers: &HeaderMap,
        action: &'static str,
    ) -> ApiResult<Self> {
        let actor = authorize_ops_or_audit(state, principal, context, action, true).await?;
        Ok(Self {
            state,
            service: service_for(state),
            credential: MutationCredential::new(principal, headers)?,
            expected: parse_if_match(headers)?,
            account: actor.account_id,
        })
    }

    async fn apply(&self, action: DrainAction<'_>) -> ApiResult<DeployDrainStatus> {
        let mut tx = self
            .state
            .pool()
            .begin()
            .await
            .map_err(|e| database_error(&e))?;
        let change = !matches!(action, DrainAction::Evaluate);
        let status = self
            .service
            .drain_action_in_tx(
                &mut tx,
                || self.state.auth().now(),
                change.then_some(self.account),
                action,
                self.expected,
            )
            .await?;
        self.credential
            .check_global(self.state, tx.as_mut())
            .await?;
        tx.commit().await.map_err(|e| database_error(&e))?;
        if change {
            wake_supervisor(WakeReason::DeployDrain);
        }
        Ok(status)
    }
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
    let operator = DrainRequest::authorize(
        &state,
        &principal,
        &context,
        request.headers(),
        "ops.drain.start",
    )
    .await?;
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
    let status = operator
        .apply(DrainAction::Start {
            timeout_ms: body.timeout_ms,
            reason: body.reason.as_deref(),
        })
        .await?;
    json_action_response(&drain_view(&status)?)
}

async fn wait_drain(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    request: Request,
) -> ApiResult<Response> {
    let operator = DrainRequest::authorize(
        &state,
        &principal,
        &context,
        request.headers(),
        "ops.drain.wait",
    )
    .await?;
    let body: DrainWaitRequest = read_json_body_or_default(request).await?;
    let timeout_ms = body.timeout_ms.unwrap_or(5_000);
    if timeout_ms == 0 || timeout_ms > 300_000 {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/timeout_ms",
            "out_of_range",
            "Must be between 1 and 300000 milliseconds.",
        )]));
    }
    let status = wait_for_drain(
        std::time::Duration::from_millis(u64::from(timeout_ms)),
        std::time::Duration::from_millis(25),
        || operator.apply(DrainAction::Evaluate),
    )
    .await?;
    json_action_response(&drain_view(&status)?)
}

async fn resume_drain(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    request: Request,
) -> ApiResult<Response> {
    let operator = DrainRequest::authorize(
        &state,
        &principal,
        &context,
        request.headers(),
        "ops.drain.resume",
    )
    .await?;
    let _body: serde_json::Value = read_json_body_or_default(request).await?;
    let status = operator.apply(DrainAction::Resume).await?;
    json_action_response(&drain_view(&status)?)
}

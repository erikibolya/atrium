//! HTTP read endpoint for Project Ready-queue idle-wait diagnostics (AT-S04).
//!
//! Route:
//! - `GET /api/v1/projects/{project_id}/supervisor/ready-wait`
//!
//! The handler authorizes project read access (membership + PAT scope/allowlist), evaluates the
//! deterministic Ready-wait check at the server clock and returns the explanation/recommendation
//! plus persisted incident history. It is strictly read-only: it never reconciles/creates and
//! never updates/resolves incident rows, never appends events/audit rows, and never enqueues or
//! mutates tasks/runs/commands.

use axum::Router;
use axum::extract::{Path, State};
use axum::response::Response;
use axum::routing::get;

use crate::AppState;
use crate::api::access::{authorize_project, require_actor};
use crate::api::http::{json_ok, parse_path_uuid};
use crate::auth::Principal;
use crate::authz::Capability;
use crate::error::{ApiError, ApiResult};
use crate::supervisor::{SupervisorConfig, SupervisorService};

/// Returns the supervisor Ready-wait router merged by [`crate::build_router`].
pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/projects/{project_id}/supervisor/ready-wait",
            get(get_ready_wait),
        )
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

async fn get_ready_wait(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::ProjectRead,
        &["project:read"],
    )
    .await?;
    let config = SupervisorConfig::from_server_config(state.config());
    let service = SupervisorService::with_config(state.pool().clone(), config)
        .with_artifact_store(state.artifact_store());
    let now = state.auth().now();
    let view = service
        .project_ready_wait(project_id, now)
        .await
        .map_err(ApiError::from)?;
    json_ok(&view, None)
}

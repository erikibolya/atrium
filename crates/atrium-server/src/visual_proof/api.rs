//! Read-only HTTP handlers for visual proof comparison (P5-06).
//!
//! Authorization uses the shared [`AccessPolicy`](crate::authz::AccessPolicy) capability matrix
//! (`Capability::RunRead`, PAT scopes `task:read` / `run:read` / `capture:read`), the token policy
//! middleware rejects agent tokens on non-worker routes, non-members receive `404 not_found`, and
//! archived projects remain readable.

use axum::Router;
use axum::extract::{Path, State};
use axum::response::Response;
use axum::routing::get;

use crate::AppState;
use crate::api::access::{authorize_project, require_actor};
use crate::api::http::{json_ok, parse_path_uuid};
use crate::auth::Principal;
use crate::authz::Capability;
use crate::error::ApiResult;
use crate::visual_proof::service;

/// Returns the visual proof read router.
pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/tasks/{task_id}/visual-proof",
            get(get_task_visual_proof),
        )
        .route(
            "/api/v1/projects/{project_id}/visual-proof",
            get(get_project_visual_proof),
        )
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

async fn get_task_visual_proof(
    State(state): State<AppState>,
    principal: Principal,
    Path(task_id_raw): Path<String>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let task_id = parse_path_uuid(&task_id_raw)?;
    let project_id = service::task_project_id(&state, task_id).await?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::RunRead,
        &["task:read", "run:read", "capture:read"],
    )
    .await?;
    let now = state.auth().now();
    let view = service::load_task_proof_compare(&state, task_id, now).await?;
    let revision = view.revision;
    json_ok(&view, Some(revision))
}

async fn get_project_visual_proof(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id_raw): Path<String>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id_raw)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::RunRead,
        &["task:read", "run:read", "capture:read"],
    )
    .await?;
    let now = state.auth().now();
    let view = service::load_project_visual_proof(&state, project_id, now).await?;
    json_ok(&view, None)
}

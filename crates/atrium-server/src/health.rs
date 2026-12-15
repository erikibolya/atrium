//! Health endpoints. Responses expose no secrets or internal details.

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;

use crate::AppState;
use crate::db;
use crate::error::ApiError;

/// Returns the health router (`GET /health/live`, `GET /health/ready`).
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/health/live", get(live))
        .route("/health/ready", get(ready))
}

#[derive(Serialize)]
struct HealthBody {
    status: &'static str,
}

async fn live() -> Json<HealthBody> {
    Json(HealthBody { status: "ok" })
}

async fn ready(State(state): State<AppState>) -> Result<Json<HealthBody>, ApiError> {
    match db::health::check(state.pool()).await {
        Ok(()) => {}
        Err(error) => {
            tracing::warn!(%error, "readiness check failed");
            return Err(ApiError::dependency_unavailable());
        }
    }
    if let Err(error) = state.artifact_store().check_writable() {
        tracing::warn!(
            error = %crate::audit::redact_log_message(&error.to_string()),
            "artifact root readiness check failed"
        );
        return Err(ApiError::dependency_unavailable());
    }
    Ok(Json(HealthBody { status: "ready" }))
}

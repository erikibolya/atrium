//! Server module placeholder for P3 `audit_tasks` (owned by its P3 task).

use axum::Router;

use crate::AppState;

/// Placeholder router; replaced by the owning P3 task.
pub fn router() -> Router<AppState> {
    Router::new()
}

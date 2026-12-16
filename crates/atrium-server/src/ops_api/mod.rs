//! Server module placeholder for `ops_api` (owned by its P4/P5/P7 task).

use axum::Router;

use crate::AppState;

/// Placeholder router; replaced by the owning task.
pub fn router() -> Router<AppState> {
    Router::new()
}

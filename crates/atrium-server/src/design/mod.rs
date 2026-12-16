//! Server module placeholder for P4/P5 `design` (owned by its task).

use axum::Router;

use crate::AppState;

/// Placeholder router; replaced by the owning task.
pub fn router() -> Router<AppState> {
    Router::new()
}

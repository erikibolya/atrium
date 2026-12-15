//! Atrium control-plane server library.
//!
//! The server is the only durable authority for Atrium: PostgreSQL persistence, authentication,
//! audit, artifacts, queue/leases and realtime delivery all live here. This crate exposes the
//! application composition point ([`build_router`] / [`AppState`]) so domain modules owned by
//! later P1/P2 tasks can contribute routers without duplicating server setup.

#![forbid(unsafe_code)]

pub mod accounts;
pub mod audit;
pub mod auth;
pub mod authz;
pub mod config;
pub mod db;
pub mod error;
pub mod health;
pub mod projects;
pub mod queue;
pub mod tokens;

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::Request;
use sqlx::PgPool;
use tower_http::trace::TraceLayer;

pub use config::{ConfigError, ServerConfig};
pub use error::{ApiError, ApiResult, ErrorCode};

/// Shared application state passed to Axum handlers.
#[derive(Clone)]
pub struct AppState {
    pool: PgPool,
    config: Arc<ServerConfig>,
    auth: Arc<auth::AuthState>,
}

impl AppState {
    /// Creates application state from a database pool and validated configuration.
    #[must_use]
    pub fn new(pool: PgPool, config: ServerConfig) -> Self {
        let auth_config = auth::AuthConfig::from_server_config(&config);
        Self::with_auth(pool, config, auth_config, Arc::new(auth::SystemClock))
    }

    /// Creates application state with explicit auth configuration and injectable clock.
    ///
    /// Integration tests use this to inject fast test-only Argon2 parameters and a manual clock;
    /// production uses [`AppState::new`] with production defaults and `ATRIUM_DEV_INSECURE_COOKIES`.
    #[must_use]
    pub fn with_auth(
        pool: PgPool,
        config: ServerConfig,
        auth_config: auth::AuthConfig,
        clock: Arc<dyn auth::Clock>,
    ) -> Self {
        let auth = Arc::new(auth::AuthState::new(pool.clone(), auth_config, clock));
        Self {
            pool,
            config: Arc::new(config),
            auth,
        }
    }

    /// Returns the shared PostgreSQL pool.
    #[must_use]
    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Returns the validated server configuration.
    #[must_use]
    pub fn config(&self) -> &ServerConfig {
        &self.config
    }

    /// Returns the shared authentication state (password hashing, sessions, audit, rate limits).
    #[must_use]
    pub fn auth(&self) -> &auth::AuthState {
        &self.auth
    }
}

/// Builds the complete HTTP router.
///
/// This is the single app-composition point. Later tasks add their module routers here (or via
/// `Router::merge` in the orchestrator) and must keep the JSON fallback error envelope.
pub fn build_router(state: AppState) -> Router {
    let trace_layer = TraceLayer::new_for_http().make_span_with(|request: &Request<Body>| {
        tracing::info_span!(
            "http.request",
            method = %request.method(),
            path = %request.uri().path(),
        )
    });

    Router::new()
        .merge(health::router())
        .merge(auth::router())
        .merge(accounts::router())
        .merge(projects::router())
        .merge(tokens::router())
        .fallback(fallback_not_found)
        .layer(trace_layer)
        .with_state(state)
}

async fn fallback_not_found() -> ApiError {
    ApiError::not_found()
}

/// Initializes structured `tracing` logging using the configured filter.
///
/// Call once at process startup. Invalid filters fall back to `info`; initialization errors (for
/// example a previously installed subscriber) are ignored.
pub fn init_tracing(log_filter: &str) {
    use tracing_subscriber::EnvFilter;

    let filter = EnvFilter::try_new(log_filter).unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
}

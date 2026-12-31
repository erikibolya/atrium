//! Atrium control-plane server library.
//!
//! The server is the only durable authority for Atrium: PostgreSQL persistence, authentication,
//! audit, artifacts, queue/leases and realtime delivery all live here. This crate exposes the
//! application composition point ([`build_router`] / [`AppState`]) so domain modules owned by
//! later P1/P2 tasks can contribute routers without duplicating server setup.

#![forbid(unsafe_code)]

mod acceptance;
pub mod accounts;
pub mod ai;
pub mod api;
pub mod artifacts;
pub mod audit;
pub mod audit_tasks;
pub mod auth;
pub mod authz;
pub mod autonomy;
pub mod board;
pub mod brief;
pub mod brief_links;
pub mod budgets;
pub mod config;
pub mod db;
pub mod design;
pub mod environments;
pub mod error;
pub mod escalation;
pub mod events_api;
pub mod feedback;
pub mod health;
pub mod intake;
pub mod knowledge;
pub mod lifecycle;
pub mod mcp;
pub mod metrics;
mod migration;
pub mod model_defaults;
pub mod observability;
mod openai_signin;
pub mod ops_actions;
pub mod ops_admin;
pub mod ops_api;
pub mod ops_ui;
pub mod orchestrator_completion;
pub mod preferences;
pub mod preview;
pub mod projects;
pub mod queue;
mod quota;
pub mod remediation_chat;
pub mod review;
pub mod runs;
pub mod schedule;
pub mod supervisor;
pub mod teams;
pub mod temporary_boosts;
pub mod tokens;
pub mod updates;
pub mod visual;
pub mod visual_proof;
pub mod worker_api;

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
    artifacts: Arc<artifacts::ArtifactStore>,
    sse_config: events_api::SseConfig,
    openai_signins: Arc<openai_signin::SignIns>,
    worker_completion_hook: Arc<dyn queue::CommandCompletionHook>,
    environment_providers: Arc<environments::EnvironmentProviderRegistry>,
    gitea_pull_requests: Arc<updates::GiteaPullRequestClient>,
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
        // P1-05 bearer integration point: install the database-backed PAT/agent-token
        // authenticator on the shared auth state so every `Principal` extraction resolves
        // `Authorization: Bearer` credentials (tests may replace it explicitly).
        let bearer = Arc::new(tokens::DbBearerTokenAuthenticator::new(
            pool.clone(),
            auth.rate_limiter().clone(),
        ));
        auth.install_bearer_authenticator(bearer);
        Self {
            pool,
            config: Arc::new(config),
            auth,
            artifacts: Arc::new(artifacts::ArtifactStore::from_env()),
            sse_config: events_api::SseConfig::from_env(),
            openai_signins: Arc::default(),
            worker_completion_hook: Arc::new(
                orchestrator_completion::OrchestratorCompletionHook::new(),
            ),
            environment_providers: Arc::new(environments::EnvironmentProviderRegistry::default()),
            gitea_pull_requests: Arc::default(),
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

    /// Returns the minimal P2 artifact store (configuration + local content-addressed storage).
    #[must_use]
    pub fn artifact_store(&self) -> &artifacts::ArtifactStore {
        &self.artifacts
    }

    /// Returns the SSE timing configuration used for new streams.
    #[must_use]
    pub fn sse_config(&self) -> &events_api::SseConfig {
        &self.sse_config
    }

    /// Replaces the artifact store (tests use a temporary root and small size cap).
    #[must_use]
    pub fn with_artifact_store(mut self, store: artifacts::ArtifactStore) -> Self {
        self.artifacts = Arc::new(store);
        self
    }

    /// Replaces SSE timing configuration (tests use short keepalive/poll intervals).
    #[must_use]
    pub const fn with_sse_config(mut self, sse_config: events_api::SseConfig) -> Self {
        self.sse_config = sse_config;
        self
    }

    /// Returns the completion hook invoked transactionally when a worker result is first stored.
    #[must_use]
    pub fn worker_completion_hook(&self) -> &dyn queue::CommandCompletionHook {
        self.worker_completion_hook.as_ref()
    }

    /// Returns the isolated deployment provider registry used for environment deployments.
    #[must_use]
    pub fn environment_providers(&self) -> &environments::EnvironmentProviderRegistry {
        self.environment_providers.as_ref()
    }

    /// Replaces the deployment provider registry (tests use deterministic fake/Gitea fixtures).
    #[must_use]
    pub fn with_environment_providers(
        mut self,
        providers: environments::EnvironmentProviderRegistry,
    ) -> Self {
        self.environment_providers = Arc::new(providers);
        self
    }

    /// Returns the server-side Gitea client used for protected integration.
    #[must_use]
    pub fn gitea_pull_requests(&self) -> &updates::GiteaPullRequestClient {
        &self.gitea_pull_requests
    }

    /// Replaces the Gitea client for isolated HTTP tests.
    #[must_use]
    pub fn with_gitea_pull_requests(mut self, client: updates::GiteaPullRequestClient) -> Self {
        self.gitea_pull_requests = Arc::new(client);
        self
    }

    /// Installs the P2-06 run/review completion hook (tests may inject a stub hook).
    #[must_use]
    pub fn with_worker_completion_hook(
        mut self,
        hook: Arc<dyn queue::CommandCompletionHook>,
    ) -> Self {
        self.worker_completion_hook = hook;
        self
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
    let policy_state = state.clone();

    Router::new()
        .merge(health::router())
        .merge(auth::router())
        .merge(accounts::router())
        .merge(projects::router())
        .merge(teams::router())
        .merge(schedule::router())
        .merge(supervisor::router())
        .merge(autonomy::router())
        .merge(tokens::router())
        .merge(api::router())
        .merge(intake::router())
        .merge(events_api::router())
        .merge(worker_api::router())
        .merge(board::router())
        .merge(brief::router())
        .merge(brief_links::router())
        .merge(budgets::router())
        .merge(quota::router())
        .merge(temporary_boosts::router())
        .merge(feedback::router())
        .merge(lifecycle::router())
        .merge(knowledge::router())
        .merge(audit_tasks::router())
        .merge(remediation_chat::router())
        .merge(metrics::router())
        .merge(updates::router())
        .merge(environments::router())
        .merge(mcp::router())
        .merge(design::router())
        .merge(visual::router())
        .merge(preferences::router())
        .merge(model_defaults::router())
        .merge(preview::router())
        .merge(visual_proof::router())
        .merge(ops_api::router())
        .merge(ops_actions::router())
        .merge(ops_admin::router())
        .merge(migration::router())
        .merge(ops_ui::router())
        .fallback(fallback_not_found)
        // P1-05 token policy enforcement: bearer PAT/agent-token restrictions are applied ahead
        // of every module router; session-authenticated requests pass through untouched.
        .layer(axum::middleware::from_fn_with_state(
            policy_state,
            tokens::token_policy_middleware,
        ))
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

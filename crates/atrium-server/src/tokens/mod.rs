//! Personal access tokens and agent tokens, plus bearer authentication extraction (P1-05).
//!
//! ## Endpoints
//!
//! Canonical P1-07 contract routes:
//! - `GET /api/v1/tokens`, `POST /api/v1/tokens`, `POST /api/v1/tokens/{token_id}/rotate`,
//!   `DELETE /api/v1/tokens/{token_id}` — PAT self-service (session or PAT with `token:manage`/
//!   `ops:admin`; read-only PATs cannot mutate).
//! - `GET /api/v1/agent-tokens`, `POST /api/v1/agent-tokens`,
//!   `POST /api/v1/agent-tokens/{token_id}/rotate`, `DELETE /api/v1/agent-tokens/{token_id}` —
//!   agent-token administration (global owner/admin or project manager of every allowlisted
//!   project).
//!
//! Compatibility aliases for the prompt-level paths are also mounted:
//! `/api/v1/me/tokens*` (PAT self-service) and `/api/v1/admin/agent-tokens*` (agent-token admin).
//!
//! ## Security model
//!
//! - Secrets are 256-bit CSPRNG values with prefixes `atr_pat_`/`atr_agt_`; only the SHA-256 hash
//!   and a short non-secret display prefix are stored. Plaintext appears once in create/rotate
//!   responses and is never logged, audited or echoed in errors.
//! - [`DbBearerTokenAuthenticator`] verifies hashes in constant time, enforces revocation, expiry
//!   and account status (PATs inherit the owning account status), updates `last_used_at` and
//!   audits `token.auth_failed`/rate limits without secret leakage.
//! - [`token_policy_middleware`] is installed in `build_router`: agent tokens are accepted only on
//!   `/api/v1/worker/*`, PAT scopes/read-only/project allowlists apply to project and management
//!   routes (invisible/non-allowlisted projects return `404`), and session requests are untouched.
//!
//! ## Baseline schema note
//!
//! The P1-01 baseline `agent_tokens` table has no `worker_id` column. The optional P1-07 request
//! field is accepted, views/principals report `worker_id: None`, and worker binding awaits a later
//! forward migration (recorded in the P1-05 handoff).

mod access;
mod auth;
pub(crate) mod grant;
mod handlers_agent;
mod handlers_pat;
mod http;
mod model;
mod policy;
mod repository;
mod scopes;
mod secret;

use axum::Router;

use crate::AppState;

pub use auth::{
    DbBearerTokenAuthenticator, TOKEN_AUTH_IP_MAX_FAILURES, TOKEN_AUTH_TOKEN_MAX_FAILURES,
    TOKEN_AUTH_WINDOW,
};
pub use model::{AgentTokenRecord, NewAgentToken, NewPat, PatAuthRecord, PatRecord};
pub use policy::{PolicyDecision, token_policy_middleware};
pub use repository::{TokenRepository, TokenStoreError};
pub use scopes::{
    agent_scope_selection_valid, pat_scope_selection_valid, principal_has_any_scope,
    principal_has_scope, scopes_satisfy, scopes_satisfy_any,
};
pub use secret::{
    AGENT_TOKEN_PREFIX, DISPLAY_PREFIX_RANDOM_CHARS, GeneratedToken, PAT_TOKEN_PREFIX,
    TOKEN_HASH_HEX_LEN, TOKEN_RANDOM_BYTES, TOKEN_RANDOM_CHARS, TokenKind, constant_time_equals,
    generate_token, hash_token, parse_token_kind, token_matches_kind, verify_token_hash,
};

/// Returns the PAT/agent-token management router merged by `build_router`.
pub fn router() -> Router<AppState> {
    Router::new()
        .merge(handlers_pat::router())
        .merge(handlers_agent::router())
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

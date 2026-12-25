//! Accounts, owner bootstrap, invites and password reset routes (P1-03).
//!
//! P1-03 owns this module and mounts its routes through [`router`]. Shared server wiring lives in
//! `lib.rs` and must not be edited concurrently by this module's owner.
//!
//! ## Endpoints
//!
//! - Owner bootstrap library entry: [`bootstrap_owner`] / [`bootstrap_owner_with_state`]
//!   (transactional one-time single active owner; add a server subcommand/CLI wrapper reading the
//!   password from a no-echo stdin prompt and call this library entry).
//! - Accounts (owner/admin; session + CSRF or PAT with `ops:admin`):
//!   `GET /api/v1/accounts`, `POST /api/v1/accounts`, `GET /api/v1/accounts/{account_id}`,
//!   `PATCH /api/v1/accounts/{account_id}`.
//! - Admin password resets: `POST /api/v1/accounts/{account_id}/password-reset`,
//!   `GET /api/v1/accounts/{account_id}/password-resets`,
//!   `DELETE /api/v1/accounts/{account_id}/password-resets/{reset_id}`.
//! - Invites: `POST /api/v1/invites` (one-time token/link returned once), `GET /api/v1/invites`,
//!   `DELETE /api/v1/invites/{invite_id}`.
//! - Public auth flows (rate limited, no cookies): `POST /api/v1/auth/invite/accept`,
//!   `POST /api/v1/auth/password/forgot` (enumeration-safe generic `202`),
//!   `POST /api/v1/auth/password/reset`.
//!
//! ## Security decisions and contracts notes
//!
//! - Invite and reset tokens are 256-bit CSPRNG URL-safe values; only their SHA-256 hex digest is
//!   stored. Plaintext appears only in the create/issue response (invite accept/reset responses
//!   never contain the token and never set cookies). Tokens, passwords and hashes are never
//!   logged, audited or placed in error messages.
//! - Invite acceptance and reset redemption are single-use under concurrency via row locks and
//!   transactional status checks. Reset redemption revokes all sessions and other outstanding
//!   reset tokens; it does not issue a new session (binding `atrium-contracts` response shape and
//!   P1-03 "no cookies on public accept/reset responses").
//! - `AccountView.revision` remains the placeholder `1` because the baseline `accounts` table has
//!   no revision column; `expected_revision`/`If-Match` compare against `1` and stale values
//!   return `409 revision_conflict` with `details.revision = 1`.
//! - The admin password-reset list/revoke routes are additive to the P1-07 endpoint table and
//!   are documented here for OpenAPI/contracts follow-up by the integration owner.

mod account_admin;
mod authz;
mod bootstrap;
mod cursor;
mod http;
mod invites;
mod model;
mod resets;

use axum::Router;

use crate::AppState;

pub use bootstrap::{
    BootstrapOwnerError, BootstrapOwnerInput, bootstrap_owner, bootstrap_owner_with_state,
};
pub use http::MAX_ACCOUNTS_JSON_BODY_BYTES;
pub use invites::DEFAULT_INVITE_TTL;
pub use resets::DEFAULT_PASSWORD_RESET_TTL;

/// Returns the accounts/invites/reset router merged into the application by `build_router`.
pub fn router() -> Router<AppState> {
    Router::new()
        .merge(account_admin::router())
        .merge(invites::router())
        .merge(resets::router())
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

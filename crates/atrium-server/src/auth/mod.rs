//! Authentication core (P1-02): Argon2id passwords, hashed sessions, CSRF, rate limiting, audit
//! hooks, the shared principal extractor foundation and `/api/v1/auth/*` routes.
//!
//! ## Endpoints
//!
//! - `POST /api/v1/auth/login` — email + password -> `atrium_session`/`atrium_csrf` cookies and
//!   `AuthSessionView` JSON including the CSRF token for the new session.
//! - `POST /api/v1/auth/logout` — cookie session + CSRF -> revoke session, clear cookies, audit.
//! - `GET /api/v1/auth/me` (alias `GET /api/v1/auth/session`) — current principal/account and CSRF
//!   token for session principals; bearer principals plug in through P1-05.
//! - `POST /api/v1/auth/change-password` (alias `POST /api/v1/auth/password/change`) — cookie
//!   session + CSRF + current password; verifies the current password, enforces the password
//!   policy, revokes all sessions and rotates the current session/CSRF token in one transaction
//!   with audit.
//!
//! ## Integration points for P1-03/P1-04/P1-05
//!
//! - `AppState::auth()` exposes shared [`AuthState`]: [`PasswordHasher`]/[`PasswordPolicy`] for
//!   account/invite/reset flows, [`SessionRepository`] for session persistence, [`AuditRepository`]
//!   and the [`SlidingWindowRateLimiter`].
//! - [`Principal`] is the authenticated-principal context and implements
//!   `FromRequestParts<AppState>`; route handlers take `principal: Principal` to enforce
//!   authentication and cookie CSRF automatically. P1-04 uses `principal.account()`/global role;
//!   P1-05 installs a [`BearerTokenAuthenticator`] with
//!   `state.auth().install_bearer_authenticator(...)` and returns [`Principal::bearer`] carrying
//!   scopes/project allowlist/read-only/token ids.
//! - Routers are merged in `build_router`; `auth::router()` is already merged under `/api/v1`.
//!
//! ## Decisions and known contract notes
//!
//! - The binding contracts baseline (`docs/CONTRACTS.md` §3.1 and `atrium-contracts`) defines the
//!   CSRF header as `X-CSRF-Token` and cookie `atrium_csrf`; that is used here (the older P1-02
//!   task wording `X-Atrium-CSRF` is superseded).
//! - CSRF is enforced on unsafe cookie-authenticated methods (`POST/PUT/PATCH/DELETE`). Login is
//!   unauthenticated and does not require a pre-session CSRF cookie; login issues the session-bound
//!   CSRF cookie + token. Logout and password change (and all future cookie mutations through the
//!   extractor) require the double-submit pair and origin policy.
//! - The `sessions` schema stores only `csrf_token_hash`. `GET /auth/me` returns the existing CSRF
//!   token when the `atrium_csrf` cookie matches the stored hash; otherwise it rotates a fresh
//!   CSRF token (never adopting an attacker-supplied cookie value) and sets the cookie.
//! - Rate limiting is single-process in-memory sliding-window storage (acceptable for the initial
//!   single-server deployment; restarts reset windows and multiple instances do not share limits).
//!   Per-IP limiting uses trusted `ConnectInfo<SocketAddr>` only; `X-Forwarded-For` is never trusted.
//!   `main.rs` serves the router with `into_make_service_with_connect_info`, so production requests
//!   carry the peer socket address; tower `oneshot` tests without `ConnectInfo` still run with only
//!   the account/email key enforced.
//! - Error envelopes use the existing server `ApiError` shape and the `atrium-contracts` DTOs.
//!   A request-id middleware in `auth/request.rs` aligns `error.request_id`, `X-Request-Id` and
//!   audit `request_id`; client-supplied ids are honored when they are valid UUIDs because the
//!   baseline `audit_events.request_id` column is `uuid`.
//! - `WWW-Authenticate: Bearer realm="atrium", error="invalid_token"` is attached to auth-router
//!   `invalid_token` error responses; P1-05 should apply the same header on bearer-auth failures
//!   for other routers.
//! - `AccountView.revision` is populated as `1` because the P1-01 `accounts` table has no revision
//!   column; this is a baseline contract gap shared with P1-03.
//! - Cookie sessions include visible projects and their current membership roles.

mod clock;
mod config;
mod cookies;
mod csrf;
mod extractor;
mod handlers;
mod password;
mod rate_limit;
mod request;
mod session;
mod token;

use axum::Router;

use crate::AppState;

pub use atrium_contracts::{COOKIE_CSRF, COOKIE_SESSION, HEADER_CSRF_TOKEN};
pub use clock::{Clock, ManualClock, SystemClock};
pub use config::{
    AuthConfig, AuthState, DEFAULT_LOGIN_ACCOUNT_MAX_FAILURES, DEFAULT_LOGIN_IP_MAX_FAILURES,
    DEFAULT_LOGIN_WINDOW, DEFAULT_PASSWORD_CHANGE_MAX_FAILURES, DEFAULT_SESSION_IDLE_TIMEOUT,
    DEFAULT_SESSION_TOUCH_INTERVAL, DEFAULT_SESSION_TTL, app_state_with_auth,
};
pub use cookies::{
    CSRF_COOKIE_NAME, SESSION_COOKIE_NAME, clear_csrf_cookie_header, clear_session_cookie_header,
    cookie_value, csrf_cookie_header, session_cookie_header,
};
pub use csrf::{CsrfFailure, method_requires_csrf, validate_csrf};
pub use extractor::{BearerAuthFuture, BearerTokenAuthenticator, Principal, SessionDetails};
pub(crate) use extractor::{bearer_digest, invalid_token_error, session_expired_error};
pub use handlers::MAX_AUTH_JSON_BODY_BYTES;
pub use password::{
    Argon2Config, DEFAULT_MIN_PASSWORD_CHARS, PasswordError, PasswordHasher, PasswordPolicy,
    PasswordPolicyViolation, PasswordVerification, is_common_password,
};
pub use rate_limit::{
    RateLimitExceeded, RateLimitPolicy, SlidingWindowRateLimiter, login_account_key, login_ip_key,
    password_change_key,
};
pub use request::{RequestContext, request_context_middleware};
pub use session::{
    AccountIdentity, AccountRecord, NewSession, SessionError, SessionRecord, SessionRepository,
    SessionWithAccount,
};
pub use token::{
    CSRF_TOKEN_BYTES, SESSION_TOKEN_BYTES, TOKEN_HASH_HEX_LEN, TokenError, constant_time_eq,
    generate_csrf_token, generate_session_token, hash_secret, verify_hashed_secret,
};

/// Returns the authentication router mounted under `/api/v1/auth/*`.
///
/// The router carries the request-id/audit-correlation middleware. Compose it with other module
/// routers in `build_router` before `.with_state(state)`.
pub fn router() -> Router<AppState> {
    handlers::router()
}

//! Shared authenticated-principal context and Axum extractor foundation.
//!
//! The extractor resolves credentials in a fixed precedence order: an `Authorization` header is
//! treated as a Bearer credential when present (never combined with cookies); otherwise the
//! opaque `atrium_session` cookie is resolved against the `sessions` table. Cookie-authenticated
//! unsafe methods require the double-submit CSRF token and origin policy, while Bearer requests
//! bypass cookie CSRF.
//!
//! P1-05 extends this extractor by installing a [`BearerTokenAuthenticator`] on
//! [`crate::auth::AuthState`] via `AppState::auth().install_bearer_authenticator(...)`. The
//! [`Principal`] shape already carries PAT/agent-token ids, scopes, project allowlist and
//! read-only flag so P1-04/P1-05 can authorize without duplicating session/CSRF logic.

use std::fmt;
use std::future::Future;
use std::pin::Pin;

use axum::extract::FromRequestParts;
use axum::http::header;
use axum::http::request::Parts;
use serde_json::json;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use atrium_contracts::auth::{AccountStatus, GlobalRole, PrincipalKind, PrincipalView};
use atrium_contracts::ids::{AccountId, AgentTokenId, PatId, ProjectId, WorkerId};
use atrium_contracts::scopes::Scope;

use crate::AppState;
use crate::audit::{AuditAction, AuditActor, AuditOutcome, AuditRecord};
use crate::auth::config::{AuthState, map_session_error};
use crate::auth::cookies::{SESSION_COOKIE_NAME, cookie_value};
use crate::auth::csrf::{method_requires_csrf, validate_csrf};
use crate::auth::request::{RequestContext, audit_record_with_context};
use crate::auth::session::{AccountIdentity, SessionRecord, SessionWithAccount};
use crate::auth::token::hash_secret;
use crate::error::{ApiError, ApiResult, ErrorCode};

/// Boxed future returned by [`BearerTokenAuthenticator::authenticate`].
pub type BearerAuthFuture<'a> = Pin<Box<dyn Future<Output = ApiResult<Principal>> + Send + 'a>>;

/// Extension point implemented by P1-05 for `Authorization: Bearer` PAT/agent-token auth.
///
/// Implementations must verify hashed token state, account status and expiry server-side and
/// return a typed error envelope (typically `invalid_token` 401 or `insufficient_scope` 403) with
/// no secret leakage. They must not consult cookies or CSRF state.
pub trait BearerTokenAuthenticator: Send + Sync {
    /// Authenticates the raw bearer token at `now` and returns the principal.
    fn authenticate<'a>(&'a self, token: &'a str, now: OffsetDateTime) -> BearerAuthFuture<'a>;

    /// Context-aware variant called by the extractor. The default delegates to
    /// [`Self::authenticate`]; P1-05 may override it to attach `request_id`, IP and user agent to
    /// `token.auth_failed` / route-denial audit records.
    fn authenticate_in_context<'a>(
        &'a self,
        token: &'a str,
        _context: &'a RequestContext,
        now: OffsetDateTime,
    ) -> BearerAuthFuture<'a> {
        self.authenticate(token, now)
    }
}

/// Session-specific details attached to a cookie-authenticated [`Principal`].
#[derive(Clone, PartialEq, Eq)]
pub struct SessionDetails {
    /// Session id (`sessions.id`).
    pub session_id: Uuid,
    /// Absolute session expiry.
    pub expires_at: OffsetDateTime,
    /// Last activity timestamp.
    pub last_seen_at: OffsetDateTime,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
    pub(crate) csrf_token_hash: String,
}

impl fmt::Debug for SessionDetails {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SessionDetails")
            .field("session_id", &self.session_id)
            .field("expires_at", &self.expires_at)
            .field("last_seen_at", &self.last_seen_at)
            .field("created_at", &self.created_at)
            .field("csrf_token_hash", &"<redacted>")
            .finish()
    }
}

impl SessionDetails {}

/// Authenticated principal for session cookies today and PAT/agent tokens after P1-05.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Principal {
    /// Authentication method.
    pub kind: PrincipalKind,
    /// Owning account for sessions and PATs; `None` for agent tokens.
    pub account: Option<AccountIdentity>,
    /// Effective token scopes (empty for sessions).
    pub scopes: Vec<Scope>,
    /// Token project allowlist (empty for sessions).
    pub project_ids: Vec<ProjectId>,
    /// Token team allowlist (empty means all teams in allowed projects).
    pub team_ids: Vec<atrium_contracts::ids::TeamId>,
    /// True when the credential is read-only.
    pub read_only: bool,
    /// PAT metadata id when authenticated with a PAT.
    pub token_id: Option<PatId>,
    /// Agent token metadata id when authenticated with an agent token.
    pub agent_token_id: Option<AgentTokenId>,
    /// Bound worker id for agent tokens.
    pub worker_id: Option<WorkerId>,
    /// Session details for cookie-authenticated principals; `None` for bearer credentials.
    pub session: Option<SessionDetails>,
}

impl Principal {
    /// Retain the identity of the authenticating secret across a delayed write
    /// or stream without keeping the original request headers.
    pub(crate) fn credential_digest(&self, headers: &axum::http::HeaderMap) -> ApiResult<String> {
        match self.kind {
            PrincipalKind::Session => Ok(hash_secret(
                &cookie_value(headers, SESSION_COOKIE_NAME).ok_or_else(session_expired_error)?,
            )),
            PrincipalKind::Pat | PrincipalKind::AgentToken => bearer_digest(headers),
        }
    }

    /// Only interactive sessions have no project allowlist. An empty token
    /// allowlist grants no project access, including for a global administrator.
    pub(crate) fn allowed_project_ids(&self) -> Option<Vec<Uuid>> {
        (self.kind != PrincipalKind::Session).then(|| {
            self.project_ids
                .iter()
                .map(|project| project.as_uuid())
                .collect()
        })
    }

    /// SQL allowlist for a team-restricted credential. Absence means project scope.
    pub(crate) fn allowed_team_ids(&self) -> Option<Vec<Uuid>> {
        (!self.team_ids.is_empty())
            .then(|| self.team_ids.iter().map(|team| team.as_uuid()).collect())
    }

    /// A project-wide or unassigned resource cannot satisfy a team grant.
    pub(crate) fn allows_team(&self, team: Option<Uuid>) -> bool {
        self.team_ids.is_empty()
            || team.is_some_and(|id| self.team_ids.iter().any(|grant| grant.as_uuid() == id))
    }

    /// Builds a session principal from a loaded session/account pair.
    #[must_use]
    pub fn from_session(record: &SessionWithAccount) -> Self {
        let SessionWithAccount { session, account } = record;
        Self {
            kind: PrincipalKind::Session,
            account: Some(account.identity()),
            scopes: Vec::new(),
            project_ids: Vec::new(),
            team_ids: Vec::new(),
            read_only: false,
            token_id: None,
            agent_token_id: None,
            worker_id: None,
            session: Some(session_details(session)),
        }
    }

    /// Builds a bearer principal from a pat/agent token; provided for P1-05.
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn bearer(
        kind: PrincipalKind,
        account: Option<AccountIdentity>,
        scopes: Vec<Scope>,
        project_ids: Vec<ProjectId>,
        read_only: bool,
        token_id: Option<PatId>,
        agent_token_id: Option<AgentTokenId>,
        worker_id: Option<WorkerId>,
    ) -> Self {
        Self {
            kind,
            account,
            scopes,
            project_ids,
            team_ids: Vec::new(),
            read_only,
            token_id,
            agent_token_id,
            worker_id,
            session: None,
        }
    }

    /// Applies an optional token team allowlist.
    #[must_use]
    pub fn with_team_ids(mut self, team_ids: Vec<atrium_contracts::ids::TeamId>) -> Self {
        self.team_ids = team_ids;
        self
    }

    /// Returns the owning account identity when present.
    #[must_use]
    pub const fn account(&self) -> Option<&AccountIdentity> {
        self.account.as_ref()
    }

    /// Returns the owning account id when present.
    #[must_use]
    pub fn account_id(&self) -> Option<Uuid> {
        self.account.as_ref().map(|account| account.id)
    }

    /// Returns the owning account's global role when present.
    #[must_use]
    pub fn global_role(&self) -> Option<GlobalRole> {
        self.account.as_ref().map(|account| account.global_role)
    }

    /// Returns the account status when present (always active for resolved sessions).
    #[must_use]
    pub fn account_status(&self) -> Option<AccountStatus> {
        self.account.as_ref().map(|account| account.status)
    }

    /// Returns session details for cookie-authenticated principals.
    #[must_use]
    pub const fn session(&self) -> Option<&SessionDetails> {
        self.session.as_ref()
    }

    /// Returns the session id for cookie-authenticated principals.
    #[must_use]
    pub fn session_id(&self) -> Option<Uuid> {
        self.session.as_ref().map(|session| session.session_id)
    }

    /// Converts to the wire principal view used by `/auth/me` and session responses.
    #[must_use]
    pub fn to_principal_view(&self) -> PrincipalView {
        PrincipalView {
            kind: self.kind,
            account_id: self.account_id().map(AccountId::from_uuid),
            global_role: self.global_role(),
            scopes: self.scopes.clone(),
            project_ids: self.project_ids.clone(),
            read_only: self.read_only,
            token_id: self.token_id,
            agent_token_id: self.agent_token_id,
            worker_id: self.worker_id,
        }
    }
}

fn session_details(session: &SessionRecord) -> SessionDetails {
    SessionDetails {
        session_id: session.id,
        expires_at: session.expires_at,
        last_seen_at: session.last_seen_at,
        created_at: session.created_at,
        csrf_token_hash: session.csrf_token_hash.clone(),
    }
}

impl FromRequestParts<AppState> for Principal {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let context = parts
            .extensions
            .get::<RequestContext>()
            .cloned()
            .unwrap_or_else(|| RequestContext::from_parts(parts));
        state.auth().resolve_principal(parts, &context).await
    }
}

impl AuthState {
    pub(crate) async fn resolve_principal(
        &self,
        parts: &Parts,
        context: &RequestContext,
    ) -> ApiResult<Principal> {
        let now = self.now();
        if let Some(authorization) = parts.headers.get(header::AUTHORIZATION) {
            let token = parse_bearer_header(authorization).ok_or_else(invalid_token_error)?;
            let Some(authenticator) = self.bearer_authenticator() else {
                return Err(invalid_token_error());
            };
            return authenticator
                .authenticate_in_context(&token, context, now)
                .await;
        }

        let session_token = cookie_value(&parts.headers, SESSION_COOKIE_NAME)
            .filter(|value| !value.is_empty())
            .ok_or_else(auth_required_error)?;
        let token_hash = hash_secret(&session_token);
        let record = self
            .sessions()
            .find_by_token_hash(&token_hash)
            .await
            .map_err(|error| map_session_error(&error))?;
        let Some(record) =
            record.filter(|record| record.is_active(now, self.config().session_idle_timeout))
        else {
            return Err(session_expired_error());
        };

        if method_requires_csrf(&parts.method)
            && let Err(failure) = validate_csrf(
                &parts.headers,
                &record.session.csrf_token_hash,
                &self.config().allowed_origins,
            )
        {
            let record_audit = AuditRecord::new(
                AuditActor::user(record.account.id),
                AuditAction::AuthCsrfRejected,
            )
            .with_outcome(AuditOutcome::Denied)
            .with_target_ref("session", record.session.id)
            .with_metadata(json!({
                "reason": failure.reason(),
                "method": parts.method.as_str(),
            }));
            let record_audit = audit_record_with_context(record_audit, context);
            self.record_audit(&record_audit).await?;
            return Err(ApiError::new(
                ErrorCode::CsrfFailed,
                "CSRF validation failed.",
            ));
        }

        let touch_interval = self.config().session_touch_interval;
        let should_touch =
            touch_interval <= Duration::ZERO || now - record.session.last_seen_at >= touch_interval;
        if should_touch && let Err(error) = self.sessions().mark_seen(record.session.id, now).await
        {
            tracing::warn!(
                error = %crate::audit::redact_log_message(&error.to_string()),
                "failed to update session last_seen_at"
            );
        }
        Ok(Principal::from_session(&record))
    }
}

fn parse_bearer_header(value: &axum::http::HeaderValue) -> Option<String> {
    let text = value.to_str().ok()?.trim();
    let (scheme, token) = text.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("bearer") {
        return None;
    }
    let token = token.trim();
    if token.is_empty() || token.chars().any(char::is_whitespace) {
        return None;
    }
    Some(token.to_owned())
}

/// Bind a delayed operation to the credential that passed authentication.
/// Rotation replaces the secret without changing the token identifier.
pub(crate) fn bearer_digest(headers: &axum::http::HeaderMap) -> ApiResult<String> {
    let bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(parse_bearer_header)
        .ok_or_else(invalid_token_error)?;
    Ok(crate::tokens::hash_token(&bearer))
}

pub(crate) fn auth_required_error() -> ApiError {
    ApiError::new(ErrorCode::AuthRequired, "Authentication required.")
}

pub(crate) fn session_expired_error() -> ApiError {
    ApiError::new(ErrorCode::SessionExpired, "Session expired or invalid.")
}

pub(crate) fn invalid_token_error() -> ApiError {
    ApiError::new(ErrorCode::InvalidToken, "Invalid or expired token.")
}

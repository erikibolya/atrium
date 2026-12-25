//! Authentication configuration and shared authentication state.
//!
//! [`AuthConfig`] carries password hashing/policy, session lifetime, rate-limit policies and
//! cookie/origin settings. [`AuthState`] bundles the configuration with the injected clock,
//! PostgreSQL session/audit repositories, process-local rate limiter and the extension point for
//! P1-05 bearer-token authentication.

use std::fmt;
use std::sync::{Arc, PoisonError, RwLock};

use atrium_core::redaction::RedactionConfig;
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};

use crate::AppState;
use crate::ServerConfig;
use crate::audit::{AuditError, AuditRecord, AuditRepository, redact_log_message};
use crate::auth::clock::Clock;
use crate::auth::extractor::BearerTokenAuthenticator;
use crate::auth::password::{PasswordHasher, PasswordPolicy};
use crate::auth::rate_limit::{RateLimitPolicy, SlidingWindowRateLimiter};
use crate::auth::session::SessionRepository;
use crate::error::{ApiError, ApiResult};

/// Default absolute session lifetime (7 days).
pub const DEFAULT_SESSION_TTL: Duration = Duration::days(7);
/// Default idle session timeout (24 hours without activity).
pub const DEFAULT_SESSION_IDLE_TIMEOUT: Duration = Duration::hours(24);
/// Default `last_seen_at` write throttle: zero means every authenticated request updates it.
pub const DEFAULT_SESSION_TOUCH_INTERVAL: Duration = Duration::seconds(0);
/// Default login failure limit per account/email identifier.
pub const DEFAULT_LOGIN_ACCOUNT_MAX_FAILURES: usize = 5;
/// Default login failure limit per peer IP address.
pub const DEFAULT_LOGIN_IP_MAX_FAILURES: usize = 5;
/// Default login failure sliding window (15 minutes).
pub const DEFAULT_LOGIN_WINDOW: Duration = Duration::minutes(15);
/// Default password-change verification failure limit per account.
pub const DEFAULT_PASSWORD_CHANGE_MAX_FAILURES: usize = 5;

/// Dummy password hashed at startup to equalize verification time for unknown/disabled accounts.
const DUMMY_PASSWORD: &str = "atrium-dummy-password-not-a-real-credential";

/// Configuration for the authentication core.
#[derive(Debug, Clone)]
pub struct AuthConfig {
    /// Argon2id password hasher (production defaults; tests inject fast parameters explicitly).
    pub password_hasher: PasswordHasher,
    /// Policy validated for new passwords on change/create/invite/reset.
    pub password_policy: PasswordPolicy,
    /// Absolute session lifetime used for `sessions.expires_at`.
    pub session_ttl: Duration,
    /// Idle timeout based on `sessions.last_seen_at`.
    pub session_idle_timeout: Duration,
    /// Minimum interval between `last_seen_at` writes; zero updates on every lookup.
    pub session_touch_interval: Duration,
    /// Login failure policy keyed by normalized email/account identifier.
    pub login_account_limit: RateLimitPolicy,
    /// Login failure policy keyed by trusted peer IP (when available).
    pub login_ip_limit: RateLimitPolicy,
    /// Password-change current-password verification failure policy keyed by account id.
    pub password_change_limit: RateLimitPolicy,
    /// Emit `Secure` on cookies; false only when `ATRIUM_DEV_INSECURE_COOKIES=1` is explicit.
    pub cookie_secure: bool,
    /// Allowed browser origins derived from `ATRIUM_PUBLIC_URL` for CSRF `Origin`/`Referer`
    /// validation. Empty disables origin matching (CSRF double-submit still required).
    pub allowed_origins: Vec<String>,
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            password_hasher: PasswordHasher::production(),
            password_policy: PasswordPolicy::default(),
            session_ttl: DEFAULT_SESSION_TTL,
            session_idle_timeout: DEFAULT_SESSION_IDLE_TIMEOUT,
            session_touch_interval: DEFAULT_SESSION_TOUCH_INTERVAL,
            login_account_limit: RateLimitPolicy::new(
                DEFAULT_LOGIN_ACCOUNT_MAX_FAILURES,
                DEFAULT_LOGIN_WINDOW,
            ),
            login_ip_limit: RateLimitPolicy::new(
                DEFAULT_LOGIN_IP_MAX_FAILURES,
                DEFAULT_LOGIN_WINDOW,
            ),
            password_change_limit: RateLimitPolicy::new(
                DEFAULT_PASSWORD_CHANGE_MAX_FAILURES,
                DEFAULT_LOGIN_WINDOW,
            ),
            cookie_secure: true,
            allowed_origins: Vec::new(),
        }
    }
}

impl AuthConfig {
    /// Builds production auth configuration from the validated server config.
    ///
    /// Cookie security follows `ATRIUM_DEV_INSECURE_COOKIES` (default secure); allowed origins are
    /// derived from `ATRIUM_PUBLIC_URL` when configured.
    #[must_use]
    pub fn from_server_config(config: &ServerConfig) -> Self {
        let allowed_origins = config
            .public_url()
            .map_or_else(Vec::new, |url| vec![url.origin().ascii_serialization()]);
        Self {
            cookie_secure: config.cookie_secure(),
            allowed_origins,
            ..Self::default()
        }
    }

    /// Replaces the password hasher (for example a test-only fast hasher).
    #[must_use]
    pub fn with_password_hasher(mut self, password_hasher: PasswordHasher) -> Self {
        self.password_hasher = password_hasher;
        self
    }

    /// Replaces the password policy used for new passwords.
    #[must_use]
    pub const fn with_password_policy(mut self, password_policy: PasswordPolicy) -> Self {
        self.password_policy = password_policy;
        self
    }

    /// Sets the absolute session lifetime.
    #[must_use]
    pub const fn with_session_ttl(mut self, session_ttl: Duration) -> Self {
        self.session_ttl = session_ttl;
        self
    }

    /// Sets the idle session timeout.
    #[must_use]
    pub const fn with_session_idle_timeout(mut self, idle_timeout: Duration) -> Self {
        self.session_idle_timeout = idle_timeout;
        self
    }

    /// Sets the `last_seen_at` write throttle interval.
    #[must_use]
    pub const fn with_session_touch_interval(mut self, interval: Duration) -> Self {
        self.session_touch_interval = interval;
        self
    }

    /// Sets the login account and IP failure policies.
    #[must_use]
    pub const fn with_login_limits(
        mut self,
        account_limit: RateLimitPolicy,
        ip_limit: RateLimitPolicy,
    ) -> Self {
        self.login_account_limit = account_limit;
        self.login_ip_limit = ip_limit;
        self
    }

    /// Sets the password-change verification failure policy.
    #[must_use]
    pub const fn with_password_change_limit(mut self, limit: RateLimitPolicy) -> Self {
        self.password_change_limit = limit;
        self
    }

    /// Sets whether cookies carry `Secure`.
    #[must_use]
    pub const fn with_cookie_secure(mut self, cookie_secure: bool) -> Self {
        self.cookie_secure = cookie_secure;
        self
    }

    /// Sets the allowed browser origins for CSRF origin checks.
    #[must_use]
    pub fn with_allowed_origins(mut self, allowed_origins: Vec<String>) -> Self {
        self.allowed_origins = allowed_origins;
        self
    }
}

/// Shared authentication state stored in [`AppState`].
pub struct AuthState {
    pub(crate) pool: PgPool,
    config: AuthConfig,
    clock: Arc<dyn Clock>,
    sessions: SessionRepository,
    audit: AuditRepository,
    rate_limiter: Arc<SlidingWindowRateLimiter>,
    bearer_authenticator: RwLock<Option<Arc<dyn BearerTokenAuthenticator>>>,
    dummy_password_hash: String,
}

impl fmt::Debug for AuthState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let bearer_installed = self
            .bearer_authenticator
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some();
        formatter
            .debug_struct("AuthState")
            .field("config", &self.config)
            .field("clock", &self.clock)
            .field("rate_limiter", &self.rate_limiter)
            .field("bearer_authenticator_installed", &bearer_installed)
            .finish_non_exhaustive()
    }
}

impl AuthState {
    /// Creates authentication state over the shared pool, configuration and clock.
    #[must_use]
    pub fn new(pool: PgPool, config: AuthConfig, clock: Arc<dyn Clock>) -> Self {
        let dummy_password_hash =
            config
                .password_hasher
                .hash(DUMMY_PASSWORD)
                .unwrap_or_else(|error| {
                    tracing::warn!(
                        error = %redact_log_message(&error.to_string()),
                        "failed to initialize dummy password hash"
                    );
                    String::new()
                });
        Self {
            sessions: SessionRepository::new(pool.clone()),
            audit: AuditRepository::new(pool.clone()),
            pool,
            config,
            clock,
            rate_limiter: Arc::new(SlidingWindowRateLimiter::new()),
            bearer_authenticator: RwLock::new(None),
            dummy_password_hash,
        }
    }

    /// Returns the shared PostgreSQL pool.
    #[must_use]
    pub const fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Returns the auth configuration.
    #[must_use]
    pub const fn config(&self) -> &AuthConfig {
        &self.config
    }

    /// Returns the injected clock.
    #[must_use]
    pub const fn clock(&self) -> &Arc<dyn Clock> {
        &self.clock
    }

    /// Returns the current UTC time from the injected clock.
    #[must_use]
    pub fn now(&self) -> OffsetDateTime {
        self.clock.now()
    }

    /// Returns the configured password hasher (reused by P1-03 invite/reset/bootstrap).
    #[must_use]
    pub const fn password_hasher(&self) -> &PasswordHasher {
        &self.config.password_hasher
    }

    /// Returns the configured new-password policy.
    #[must_use]
    pub const fn password_policy(&self) -> PasswordPolicy {
        self.config.password_policy
    }

    /// Returns the session repository (reused by P1-03/P1-05).
    #[must_use]
    pub const fn sessions(&self) -> &SessionRepository {
        &self.sessions
    }

    /// Returns the audit repository.
    #[must_use]
    pub const fn audit(&self) -> &AuditRepository {
        &self.audit
    }

    /// Returns the shared process-local rate limiter.
    #[must_use]
    pub const fn rate_limiter(&self) -> &Arc<SlidingWindowRateLimiter> {
        &self.rate_limiter
    }

    /// Installs the P1-05 bearer-token authenticator used by the shared principal extractor.
    ///
    /// Bearer authentication takes precedence over cookies and is not subject to cookie CSRF.
    pub fn install_bearer_authenticator(&self, authenticator: Arc<dyn BearerTokenAuthenticator>) {
        *self
            .bearer_authenticator
            .write()
            .unwrap_or_else(PoisonError::into_inner) = Some(authenticator);
    }

    /// Removes any installed bearer-token authenticator.
    pub fn clear_bearer_authenticator(&self) {
        *self
            .bearer_authenticator
            .write()
            .unwrap_or_else(PoisonError::into_inner) = None;
    }

    pub(crate) fn bearer_authenticator(&self) -> Option<Arc<dyn BearerTokenAuthenticator>> {
        self.bearer_authenticator
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(crate) fn dummy_password_hash(&self) -> &str {
        &self.dummy_password_hash
    }

    pub(crate) async fn record_audit(&self, record: &AuditRecord) -> ApiResult<()> {
        self.audit
            .record_with_config(record, &RedactionConfig::default())
            .await
            .map(|_| ())
            .map_err(|error| map_audit_error(&error))
    }

    pub(crate) async fn record_audit_in_tx(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        record: &AuditRecord,
    ) -> ApiResult<()> {
        AuditRepository::record_in_tx_with_config(tx, record, &RedactionConfig::default())
            .await
            .map(|_| ())
            .map_err(|error| map_audit_error(&error))
    }
}

fn map_audit_error(error: &AuditError) -> ApiError {
    tracing::error!(
        error = %redact_log_message(&error.to_string()),
        "audit event write failed"
    );
    ApiError::internal_error()
}

pub(crate) fn map_session_error(error: &crate::auth::session::SessionError) -> ApiError {
    tracing::error!(
        error = %redact_log_message(&error.to_string()),
        "session repository operation failed"
    );
    ApiError::internal_error()
}

pub(crate) fn map_sqlx_error(error: &sqlx::Error) -> ApiError {
    tracing::error!(
        error = %redact_log_message(&error.to_string()),
        "database operation failed"
    );
    ApiError::internal_error()
}

/// Allows tests to construct an [`AppState`] with custom auth configuration and clock.
#[must_use]
pub fn app_state_with_auth(
    pool: PgPool,
    server_config: ServerConfig,
    auth_config: AuthConfig,
    clock: Arc<dyn Clock>,
) -> AppState {
    AppState::with_auth(pool, server_config, auth_config, clock)
}

//! Database-backed bearer-token authenticator for PATs and agent tokens.
//!
//! Resolves `Authorization: Bearer atr_pat_...`/`atr_agt_...` credentials by SHA-256 hash,
//! verifies the digest in constant time, enforces revocation/expiry/account status, updates
//! `last_used_at` cheaply, and audits `token.auth_failed` / rate-limit events without ever
//! persisting or logging the secret.

use std::fmt;
use std::sync::Arc;
use std::time::Duration as StdDuration;

use atrium_contracts::auth::{AccountStatus, PrincipalKind};
use atrium_contracts::ids::{AgentTokenId, PatId, ProjectId, WorkerId};
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::audit::{
    AuditAction, AuditActor, AuditOutcome, AuditRecord, AuditRepository, redact_log_message,
};
use crate::auth::{
    BearerAuthFuture, BearerTokenAuthenticator, Principal, RateLimitPolicy, RequestContext,
    SlidingWindowRateLimiter,
};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::tokens::model::{AgentTokenRecord, PatAuthRecord};
use crate::tokens::repository::TokenRepository;
use crate::tokens::scopes::{agent_scope_selection_valid, pat_scope_selection_valid};
use crate::tokens::secret::{TokenKind, hash_token, parse_token_kind, verify_token_hash};

/// Maximum failed bearer token attempts per token fingerprint inside the sliding window.
pub const TOKEN_AUTH_TOKEN_MAX_FAILURES: usize = 10;
/// Maximum failed bearer token attempts per trusted peer IP inside the sliding window.
pub const TOKEN_AUTH_IP_MAX_FAILURES: usize = 20;
/// Sliding window for bearer token authentication failures.
pub const TOKEN_AUTH_WINDOW: Duration = Duration::minutes(15);

const TOKEN_AUTH_TOKEN_POLICY: RateLimitPolicy =
    RateLimitPolicy::new(TOKEN_AUTH_TOKEN_MAX_FAILURES, TOKEN_AUTH_WINDOW);
const TOKEN_AUTH_IP_POLICY: RateLimitPolicy =
    RateLimitPolicy::new(TOKEN_AUTH_IP_MAX_FAILURES, TOKEN_AUTH_WINDOW);

/// Database-backed `BearerTokenAuthenticator` installed on `AuthState` by application
/// composition.
#[derive(Clone)]
pub struct DbBearerTokenAuthenticator {
    repository: TokenRepository,
    audit: AuditRepository,
    rate_limiter: Arc<SlidingWindowRateLimiter>,
    touch_interval: StdDuration,
}

impl fmt::Debug for DbBearerTokenAuthenticator {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DbBearerTokenAuthenticator")
            .field("touch_interval", &self.touch_interval)
            .finish_non_exhaustive()
    }
}

impl DbBearerTokenAuthenticator {
    /// Creates the authenticator over the shared pool and rate limiter.
    #[must_use]
    pub fn new(pool: PgPool, rate_limiter: Arc<SlidingWindowRateLimiter>) -> Self {
        Self {
            repository: TokenRepository::new(pool.clone()),
            audit: AuditRepository::new(pool),
            rate_limiter,
            touch_interval: StdDuration::ZERO,
        }
    }

    /// Sets the minimum interval between `last_used_at` writes (zero updates on every use).
    ///
    /// Token records do not carry a process-local last-write timestamp, so the default zero
    /// always performs the cheap indexed update on successful authentication. The setter exists
    /// for a future in-memory throttle.
    #[must_use]
    pub const fn with_touch_interval(mut self, interval: StdDuration) -> Self {
        self.touch_interval = interval;
        self
    }

    async fn authenticate_with_context(
        &self,
        token: &str,
        context: &RequestContext,
        now: OffsetDateTime,
    ) -> ApiResult<Principal> {
        let token_key = token_auth_key(token);
        let ip_key = context
            .ip_address
            .as_deref()
            .map(|ip| format!("token_auth:ip:{ip}"));

        if let Some(exceeded) = self.check_rate_limits(&token_key, ip_key.as_deref(), now) {
            let retry_after_ms = exceeded.retry_after_ms();
            let record = AuditRecord::new(AuditActor::anonymous(), AuditAction::AuthRateLimited)
                .with_outcome(AuditOutcome::Denied)
                .with_metadata(serde_json::json!({
                    "scope": "token_auth",
                    "retry_after_ms": retry_after_ms,
                }));
            self.record_audit_best_effort(record, context).await;
            return Err(
                ApiError::new(ErrorCode::RateLimited, "Too many requests. Retry later.")
                    .with_retry_after_ms(retry_after_ms),
            );
        }

        let Some(kind) = parse_token_kind(token) else {
            self.record_failure(
                &token_key,
                ip_key.as_deref(),
                context,
                now,
                "malformed_token",
                None,
                None,
                None,
            )
            .await;
            return Err(invalid_token_error());
        };

        let token_hash = hash_token(token);
        match kind {
            TokenKind::Pat => {
                let lookup = self.repository.find_pat_by_hash(&token_hash).await;
                let Some(record) = self
                    .handle_lookup_result(lookup, kind, &token_key, ip_key.as_deref(), context, now)
                    .await?
                else {
                    return Err(invalid_token_error());
                };
                self.verify_pat(token, &record, &token_key, ip_key.as_deref(), context, now)
                    .await
            }
            TokenKind::Agent => {
                let lookup = self.repository.find_agent_token_by_hash(&token_hash).await;
                let Some(record) = self
                    .handle_lookup_result(lookup, kind, &token_key, ip_key.as_deref(), context, now)
                    .await?
                else {
                    return Err(invalid_token_error());
                };
                self.verify_agent_token(token, &record, &token_key, ip_key.as_deref(), context, now)
                    .await
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn handle_lookup_result<T>(
        &self,
        lookup: Result<Option<T>, crate::tokens::repository::TokenStoreError>,
        kind: TokenKind,
        token_key: &str,
        ip_key: Option<&str>,
        context: &RequestContext,
        now: OffsetDateTime,
    ) -> ApiResult<Option<T>> {
        match lookup {
            Ok(Some(record)) => Ok(Some(record)),
            Ok(None) => {
                self.record_failure(
                    token_key,
                    ip_key,
                    context,
                    now,
                    "unknown_token",
                    Some(kind),
                    None,
                    None,
                )
                .await;
                Ok(None)
            }
            Err(error) => {
                tracing::error!(
                    error = %redact_log_message(&error.to_string()),
                    "bearer token lookup failed"
                );
                Err(ApiError::internal_error())
            }
        }
    }

    async fn verify_pat(
        &self,
        token: &str,
        record: &PatAuthRecord,
        token_key: &str,
        ip_key: Option<&str>,
        context: &RequestContext,
        now: OffsetDateTime,
    ) -> ApiResult<Principal> {
        let prefix = record.pat.token_prefix.clone();
        if !verify_token_hash(token, &record.pat.token_hash) {
            self.record_failure(
                token_key,
                ip_key,
                context,
                now,
                "hash_mismatch",
                Some(TokenKind::Pat),
                Some((record.pat.id, record.pat.account_id)),
                Some(&prefix),
            )
            .await;
            return Err(invalid_token_error());
        }
        let check = if record.pat.revoked_at.is_some() {
            Some("revoked")
        } else if record
            .pat
            .expires_at
            .is_some_and(|expires_at| now >= expires_at)
        {
            Some("expired")
        } else if record.account.status != AccountStatus::Active {
            Some("account_disabled")
        } else if !pat_scope_selection_valid(&record.pat.scopes) {
            Some("invalid_scopes")
        } else {
            None
        };
        if let Some(reason) = check {
            self.record_failure(
                token_key,
                ip_key,
                context,
                now,
                reason,
                Some(TokenKind::Pat),
                Some((record.pat.id, record.pat.account_id)),
                Some(&prefix),
            )
            .await;
            return Err(invalid_token_error());
        }

        if let Err(error) = self.repository.mark_pat_last_used(record.pat.id, now).await {
            tracing::warn!(
                error = %redact_log_message(&error.to_string()),
                "failed to update PAT last_used_at"
            );
        }
        self.rate_limiter.clear(token_key);
        let project_ids = record
            .pat
            .project_ids
            .iter()
            .copied()
            .map(ProjectId::from_uuid)
            .collect();
        let team_ids = record
            .pat
            .team_ids
            .iter()
            .copied()
            .map(atrium_contracts::ids::TeamId::from_uuid)
            .collect();
        Ok(Principal::bearer(
            PrincipalKind::Pat,
            Some(record.account.clone()),
            record.pat.scopes.clone(),
            project_ids,
            record.pat.read_only,
            Some(PatId::from_uuid(record.pat.id)),
            None,
            None,
        )
        .with_team_ids(team_ids))
    }

    async fn verify_agent_token(
        &self,
        token: &str,
        record: &AgentTokenRecord,
        token_key: &str,
        ip_key: Option<&str>,
        context: &RequestContext,
        now: OffsetDateTime,
    ) -> ApiResult<Principal> {
        let prefix = record.token_prefix.clone();
        if !verify_token_hash(token, &record.token_hash) {
            self.record_failure(
                token_key,
                ip_key,
                context,
                now,
                "hash_mismatch",
                Some(TokenKind::Agent),
                Some((record.id, record.created_by)),
                Some(&prefix),
            )
            .await;
            return Err(invalid_token_error());
        }
        let check = if record.revoked_at.is_some() {
            Some("revoked")
        } else if record
            .expires_at
            .is_some_and(|expires_at| now >= expires_at)
        {
            Some("expired")
        } else if !agent_scope_selection_valid(&record.scopes) {
            Some("invalid_scopes")
        } else {
            None
        };
        if let Some(reason) = check {
            self.record_failure(
                token_key,
                ip_key,
                context,
                now,
                reason,
                Some(TokenKind::Agent),
                Some((record.id, record.created_by)),
                Some(&prefix),
            )
            .await;
            return Err(invalid_token_error());
        }

        if let Err(error) = self
            .repository
            .mark_agent_token_last_used(record.id, now)
            .await
        {
            tracing::warn!(
                error = %redact_log_message(&error.to_string()),
                "failed to update agent token last_used_at"
            );
        }
        let bound_worker_id: Option<Uuid> =
            sqlx::query_scalar("SELECT worker_id FROM agent_tokens WHERE id = $1")
                .bind(record.id)
                .fetch_one(self.repository.pool())
                .await
                .map_err(|error| {
                    tracing::error!(
                        error = %redact_log_message(&error.to_string()),
                        "agent token worker binding lookup failed"
                    );
                    ApiError::internal_error()
                })?;
        self.rate_limiter.clear(token_key);
        let project_ids = record
            .project_ids
            .iter()
            .copied()
            .map(ProjectId::from_uuid)
            .collect();
        let team_ids = record
            .team_ids
            .iter()
            .copied()
            .map(atrium_contracts::ids::TeamId::from_uuid)
            .collect();
        Ok(Principal::bearer(
            PrincipalKind::AgentToken,
            None,
            record.scopes.clone(),
            project_ids,
            false,
            None,
            Some(AgentTokenId::from_uuid(record.id)),
            bound_worker_id.map(WorkerId::from_uuid),
        )
        .with_team_ids(team_ids))
    }

    fn check_rate_limits(
        &self,
        token_key: &str,
        ip_key: Option<&str>,
        now: OffsetDateTime,
    ) -> Option<crate::auth::RateLimitExceeded> {
        if let Err(exceeded) = self
            .rate_limiter
            .check(token_key, TOKEN_AUTH_TOKEN_POLICY, now)
        {
            return Some(exceeded);
        }
        if let Some(ip_key) = ip_key
            && let Err(exceeded) = self.rate_limiter.check(ip_key, TOKEN_AUTH_IP_POLICY, now)
        {
            return Some(exceeded);
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    async fn record_failure(
        &self,
        token_key: &str,
        ip_key: Option<&str>,
        context: &RequestContext,
        now: OffsetDateTime,
        reason: &'static str,
        kind: Option<TokenKind>,
        identity: Option<(Uuid, Uuid)>,
        token_prefix: Option<&str>,
    ) {
        self.rate_limiter
            .record_failure(token_key, TOKEN_AUTH_TOKEN_POLICY, now);
        if let Some(ip_key) = ip_key {
            self.rate_limiter
                .record_failure(ip_key, TOKEN_AUTH_IP_POLICY, now);
        }

        let mut metadata = serde_json::Map::new();
        metadata.insert("reason".to_owned(), reason.into());
        if let Some(kind) = kind {
            metadata.insert("kind".to_owned(), kind.as_str().into());
        }
        let actor = if let Some((token_id, account_id)) = identity {
            metadata.insert("token_id".to_owned(), token_id.to_string().into());
            if let Some(prefix) = token_prefix {
                metadata.insert("token_prefix".to_owned(), prefix.into());
            }
            match kind {
                Some(TokenKind::Pat) => AuditActor::user(account_id).with_token_id(token_id),
                Some(TokenKind::Agent) => {
                    AuditActor::agent_token(token_id).with_account_id(account_id)
                }
                None => AuditActor::anonymous(),
            }
        } else {
            AuditActor::anonymous()
        };
        let mut record = AuditRecord::new(actor, AuditAction::TokenAuthFailed)
            .with_outcome(AuditOutcome::Failure)
            .with_metadata(serde_json::Value::Object(metadata));
        if let Some((token_id, _)) = identity {
            record = record.with_target_ref("token", token_id);
        }
        self.record_audit_best_effort(record, context).await;
    }

    async fn record_audit_best_effort(&self, record: AuditRecord, context: &RequestContext) {
        let record = crate::tokens::http::audit_with_context(record, context);
        if let Err(error) = self.audit.record(&record).await {
            tracing::error!(
                error = %redact_log_message(&error.to_string()),
                "failed to write token audit event"
            );
        }
    }
}

impl BearerTokenAuthenticator for DbBearerTokenAuthenticator {
    fn authenticate<'a>(&'a self, token: &'a str, now: OffsetDateTime) -> BearerAuthFuture<'a> {
        Box::pin(async move {
            let context = RequestContext {
                request_id: Uuid::now_v7(),
                ip_address: None,
                user_agent: None,
            };
            self.authenticate_with_context(token, &context, now).await
        })
    }

    fn authenticate_in_context<'a>(
        &'a self,
        token: &'a str,
        context: &'a RequestContext,
        now: OffsetDateTime,
    ) -> BearerAuthFuture<'a> {
        Box::pin(self.authenticate_with_context(token, context, now))
    }
}

fn invalid_token_error() -> ApiError {
    ApiError::new(ErrorCode::InvalidToken, "Invalid or expired token.")
}

fn token_auth_key(token: &str) -> String {
    let digest = hash_token(token);
    format!("token_auth:token:{}", &digest[..24])
}

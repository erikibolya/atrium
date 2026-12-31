//! PostgreSQL session repository and account lookup helpers.
//!
//! Sessions are opaque 256-bit tokens; only the SHA-256 hex digest of the session token and CSRF
//! token is persisted in `sessions.token_hash` / `sessions.csrf_token_hash`. Expiry (absolute and
//! idle), revocation and account status are checked on every lookup; `last_seen_at` is updated by
//! [`SessionRepository::mark_seen`] from the authenticated extractor.

use std::fmt;

use atrium_contracts::auth::{AccountStatus, GlobalRole};
use sqlx::postgres::PgRow;
use sqlx::{PgConnection, PgPool, Postgres, Row, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::auth::token::hash_secret;

const SELECT_SESSION_WITH_ACCOUNT_SQL: &str = concat!(
    "SELECT s.id, a.id AS account_id, s.token_hash, s.csrf_token_hash, s.expires_at, ",
    "s.last_seen_at, s.revoked_at, s.ip_address, s.user_agent, ",
    "s.created_at AS session_created_at, ",
    "a.email, a.display_name, a.global_role, a.status, a.password_hash, ",
    "a.created_at AS account_created_at, a.updated_at AS account_updated_at ",
    "FROM sessions s JOIN accounts a ON a.id = s.account_id ",
    "WHERE s.token_hash = $1"
);

const INSERT_SESSION_SQL: &str = concat!(
    "INSERT INTO sessions (",
    "id, account_id, token_hash, csrf_token_hash, expires_at, last_seen_at, ",
    "ip_address, user_agent, created_at",
    ") VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) ",
    "RETURNING id, account_id, token_hash, csrf_token_hash, expires_at, last_seen_at, ",
    "revoked_at, ip_address, user_agent, created_at"
);

const SELECT_ACCOUNT_SQL: &str = concat!(
    "SELECT id AS account_id, email, display_name, global_role, status, password_hash, ",
    "created_at AS account_created_at, updated_at AS account_updated_at ",
    "FROM accounts"
);

/// Session repository errors with fixed, secret-free messages.
#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    /// PostgreSQL rejected or failed the query.
    #[error("failed to access sessions")]
    Database(#[source] sqlx::Error),
    /// A stored row contained an unexpected enum value or missing column type.
    #[error("stored session data is malformed")]
    CorruptRow,
}

impl From<sqlx::Error> for SessionError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

/// Full account row loaded for authentication decisions.
///
/// `Debug` redacts the password hash. Never expose `password_hash` in API views or logs.
#[derive(Clone, PartialEq, Eq)]
pub struct AccountRecord {
    /// Account id.
    pub id: Uuid,
    /// Stored email.
    pub email: String,
    /// Display name.
    pub display_name: String,
    /// Global role.
    pub global_role: GlobalRole,
    /// Account status.
    pub status: AccountStatus,
    /// Argon2id PHC hash; absent until a password is set.
    pub password_hash: Option<String>,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
    /// Last update timestamp.
    pub updated_at: OffsetDateTime,
}

impl fmt::Debug for AccountRecord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AccountRecord")
            .field("id", &self.id)
            .field("email", &self.email)
            .field("display_name", &self.display_name)
            .field("global_role", &self.global_role)
            .field("status", &self.status)
            .field(
                "password_hash",
                &self.password_hash.as_ref().map(|_| "<redacted>"),
            )
            .field("created_at", &self.created_at)
            .field("updated_at", &self.updated_at)
            .finish()
    }
}

impl AccountRecord {
    /// Returns the secret-free account identity used by principals and API views.
    #[must_use]
    pub fn identity(&self) -> AccountIdentity {
        AccountIdentity {
            id: self.id,
            email: self.email.clone(),
            display_name: self.display_name.clone(),
            global_role: self.global_role,
            status: self.status,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

/// Secret-free account identity carried in authenticated principals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountIdentity {
    /// Account id.
    pub id: Uuid,
    /// Stored email.
    pub email: String,
    /// Display name.
    pub display_name: String,
    /// Global role.
    pub global_role: GlobalRole,
    /// Account status.
    pub status: AccountStatus,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
    /// Last update timestamp.
    pub updated_at: OffsetDateTime,
}

/// Stored session row (hashes redacted from `Debug`).
#[derive(Clone, PartialEq, Eq)]
pub struct SessionRecord {
    /// Session id.
    pub id: Uuid,
    /// Owning account id.
    pub account_id: Uuid,
    /// SHA-256 hex digest of the opaque session token.
    pub token_hash: String,
    /// SHA-256 hex digest of the session-bound CSRF token.
    pub csrf_token_hash: String,
    /// Absolute expiry timestamp.
    pub expires_at: OffsetDateTime,
    /// Last activity timestamp.
    pub last_seen_at: OffsetDateTime,
    /// Revocation timestamp, if revoked.
    pub revoked_at: Option<OffsetDateTime>,
    /// Optional client IP recorded at login.
    pub ip_address: Option<String>,
    /// Optional client user agent recorded at login.
    pub user_agent: Option<String>,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
}

impl fmt::Debug for SessionRecord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SessionRecord")
            .field("id", &self.id)
            .field("account_id", &self.account_id)
            .field("token_hash", &"<redacted>")
            .field("csrf_token_hash", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .field("last_seen_at", &self.last_seen_at)
            .field("revoked_at", &self.revoked_at)
            .field("ip_address", &self.ip_address)
            .field("user_agent", &self.user_agent)
            .field("created_at", &self.created_at)
            .finish()
    }
}

/// Session joined with its owning account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionWithAccount {
    /// Stored session row.
    pub session: SessionRecord,
    /// Owning account row (with redacted `Debug` password hash).
    pub account: AccountRecord,
}

impl SessionWithAccount {
    /// Returns true when the session is unrevoked, unexpired (absolute and idle) and the owning
    /// account is active.
    #[must_use]
    pub fn is_active(&self, now: OffsetDateTime, idle_timeout: Duration) -> bool {
        self.session.revoked_at.is_none()
            && now < self.session.expires_at
            && now - self.session.last_seen_at < idle_timeout
            && self.account.status == AccountStatus::Active
    }
}

/// Input for inserting a new session row.
#[derive(Clone, PartialEq, Eq)]
pub struct NewSession {
    /// Session id (application-generated `UUIDv7`).
    pub id: Uuid,
    /// Owning account id.
    pub account_id: Uuid,
    /// SHA-256 hex digest of the opaque session token.
    pub token_hash: String,
    /// SHA-256 hex digest of the session-bound CSRF token.
    pub csrf_token_hash: String,
    /// Absolute expiry timestamp.
    pub expires_at: OffsetDateTime,
    /// Initial last-seen timestamp.
    pub last_seen_at: OffsetDateTime,
    /// Optional client IP.
    pub ip_address: Option<String>,
    /// Optional client user agent.
    pub user_agent: Option<String>,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
}

impl fmt::Debug for NewSession {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("NewSession")
            .field("id", &self.id)
            .field("account_id", &self.account_id)
            .field("token_hash", &"<redacted>")
            .field("csrf_token_hash", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .field("last_seen_at", &self.last_seen_at)
            .field("ip_address", &self.ip_address)
            .field("user_agent", &self.user_agent)
            .field("created_at", &self.created_at)
            .finish()
    }
}

/// PostgreSQL-backed session repository.
#[derive(Debug, Clone)]
pub struct SessionRepository {
    pool: PgPool,
}

impl SessionRepository {
    /// Creates a repository over the shared connection pool.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Returns the underlying pool.
    #[must_use]
    pub const fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Inserts a new session row using the pool.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] when PostgreSQL rejects the insert.
    pub async fn create(&self, new_session: &NewSession) -> Result<SessionRecord, SessionError> {
        let mut connection = self.pool.acquire().await?;
        insert_session(&mut connection, new_session).await
    }

    /// Inserts a new session row inside the caller's transaction.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] when PostgreSQL rejects the insert.
    pub async fn create_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        new_session: &NewSession,
    ) -> Result<SessionRecord, SessionError> {
        insert_session(tx.as_mut(), new_session).await
    }

    /// Looks up a session and its account by the stored token hash.
    ///
    /// This does not filter revoked/expired/disabled state; callers use [`SessionWithAccount`]
    /// with [`SessionWithAccount::is_active`] or [`Self::find_active_by_token`].
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] when PostgreSQL fails or a stored enum value is corrupt.
    pub async fn find_by_token_hash(
        &self,
        token_hash: &str,
    ) -> Result<Option<SessionWithAccount>, SessionError> {
        let row = sqlx::query(SELECT_SESSION_WITH_ACCOUNT_SQL)
            .bind(token_hash)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(map_session_with_account).transpose()
    }

    /// Hashes `token` with SHA-256 and returns the session if it is currently active.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] when PostgreSQL fails or a stored enum value is corrupt.
    pub async fn find_active_by_token(
        &self,
        token: &str,
        now: OffsetDateTime,
        idle_timeout: Duration,
    ) -> Result<Option<SessionWithAccount>, SessionError> {
        let token_hash = hash_secret(token);
        Ok(self
            .find_by_token_hash(&token_hash)
            .await?
            .filter(|record| record.is_active(now, idle_timeout)))
    }

    /// Looks up an account by normalized (lowercase) email.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] when PostgreSQL fails or a stored enum value is corrupt.
    pub async fn find_account_by_email(
        &self,
        normalized_email: &str,
    ) -> Result<Option<AccountRecord>, SessionError> {
        let query = format!("{SELECT_ACCOUNT_SQL} WHERE lower(email) = $1 LIMIT 1");
        let row = sqlx::query(sqlx::AssertSqlSafe(query))
            .bind(normalized_email.to_ascii_lowercase())
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(map_account).transpose()
    }

    /// Looks up an account by id.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] when PostgreSQL fails or a stored enum value is corrupt.
    pub async fn find_account_by_id(
        &self,
        account_id: Uuid,
    ) -> Result<Option<AccountRecord>, SessionError> {
        let query = format!("{SELECT_ACCOUNT_SQL} WHERE id = $1 LIMIT 1");
        let row = sqlx::query(sqlx::AssertSqlSafe(query))
            .bind(account_id)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(map_account).transpose()
    }

    /// Wait only for an in-flight activity write before the final credential
    /// check. Revocation and CSRF changes never take this advisory lock: the
    /// caller still checks and locks the actual session row with NOWAIT.
    pub(crate) async fn finish_activity(
        conn: &mut PgConnection,
        session_id: Uuid,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("SELECT pg_advisory_xact_lock_shared(hashtextextended($1, 0))")
            .bind(format!("session.activity:{session_id}"))
            .execute(conn)
            .await?;
        Ok(())
    }

    /// Advances `last_seen_at` for an unrevoked session. An older request
    /// cannot rewind activity. Return false for a stale or contended touch.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] when PostgreSQL fails.
    pub async fn mark_seen(
        &self,
        session_id: Uuid,
        seen_at: OffsetDateTime,
    ) -> Result<bool, SessionError> {
        // This is a standalone, best-effort write. Do not wait on a session
        // writer while holding the activity lock: it could itself be waiting
        // on a project or task locked by a publishing transaction.
        let result = sqlx::query(
            "UPDATE sessions SET last_seen_at = $2
             WHERE id = (
                 SELECT id FROM sessions
                 WHERE id = $1 AND revoked_at IS NULL AND last_seen_at < $2 AND expires_at > $2
                   AND pg_try_advisory_xact_lock(hashtextextended($3, 0))
                 FOR NO KEY UPDATE SKIP LOCKED
             )",
        )
        .bind(session_id)
        .bind(seen_at)
        .bind(format!("session.activity:{session_id}"))
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    /// Replaces the stored CSRF token hash for an unrevoked session.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] when PostgreSQL fails.
    pub async fn update_csrf_hash(
        &self,
        session_id: Uuid,
        csrf_token_hash: &str,
    ) -> Result<bool, SessionError> {
        let result = sqlx::query(
            "UPDATE sessions SET csrf_token_hash = $2 WHERE id = $1 AND revoked_at IS NULL",
        )
        .bind(session_id)
        .bind(csrf_token_hash)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    /// Revokes one session if it is still active.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] when PostgreSQL fails.
    pub async fn revoke(
        &self,
        session_id: Uuid,
        revoked_at: OffsetDateTime,
    ) -> Result<bool, SessionError> {
        let mut connection = self.pool.acquire().await?;
        revoke_session(&mut connection, session_id, revoked_at).await
    }

    /// Revokes one session inside the caller's transaction.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] when PostgreSQL fails.
    pub async fn revoke_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        session_id: Uuid,
        revoked_at: OffsetDateTime,
    ) -> Result<bool, SessionError> {
        revoke_session(tx.as_mut(), session_id, revoked_at).await
    }

    /// Revokes every active session for an account inside the caller's transaction.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] when PostgreSQL fails.
    pub async fn revoke_all_for_account_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        account_id: Uuid,
        revoked_at: OffsetDateTime,
    ) -> Result<u64, SessionError> {
        let result = sqlx::query(
            "UPDATE sessions SET revoked_at = $2 WHERE account_id = $1 AND revoked_at IS NULL",
        )
        .bind(account_id)
        .bind(revoked_at)
        .execute(tx.as_mut())
        .await?;
        Ok(result.rows_affected())
    }

    /// Revokes every active session for an account except `keep_session_id`.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] when PostgreSQL fails.
    pub async fn revoke_other_for_account_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        account_id: Uuid,
        keep_session_id: Uuid,
        revoked_at: OffsetDateTime,
    ) -> Result<u64, SessionError> {
        let result = sqlx::query(
            "UPDATE sessions SET revoked_at = $3 \
             WHERE account_id = $1 AND id <> $2 AND revoked_at IS NULL",
        )
        .bind(account_id)
        .bind(keep_session_id)
        .bind(revoked_at)
        .execute(tx.as_mut())
        .await?;
        Ok(result.rows_affected())
    }
}

async fn insert_session(
    connection: &mut PgConnection,
    new_session: &NewSession,
) -> Result<SessionRecord, SessionError> {
    let row = sqlx::query(INSERT_SESSION_SQL)
        .bind(new_session.id)
        .bind(new_session.account_id)
        .bind(&new_session.token_hash)
        .bind(&new_session.csrf_token_hash)
        .bind(new_session.expires_at)
        .bind(new_session.last_seen_at)
        .bind(&new_session.ip_address)
        .bind(&new_session.user_agent)
        .bind(new_session.created_at)
        .fetch_one(connection)
        .await?;
    map_session_record(&row)
}

async fn revoke_session(
    connection: &mut PgConnection,
    session_id: Uuid,
    revoked_at: OffsetDateTime,
) -> Result<bool, SessionError> {
    let result =
        sqlx::query("UPDATE sessions SET revoked_at = $2 WHERE id = $1 AND revoked_at IS NULL")
            .bind(session_id)
            .bind(revoked_at)
            .execute(connection)
            .await?;
    Ok(result.rows_affected() > 0)
}

fn map_session_record(row: &PgRow) -> Result<SessionRecord, SessionError> {
    Ok(SessionRecord {
        id: row.try_get("id")?,
        account_id: row.try_get("account_id")?,
        token_hash: row.try_get("token_hash")?,
        csrf_token_hash: row.try_get("csrf_token_hash")?,
        expires_at: row.try_get("expires_at")?,
        last_seen_at: row.try_get("last_seen_at")?,
        revoked_at: row.try_get("revoked_at")?,
        ip_address: row.try_get("ip_address")?,
        user_agent: row.try_get("user_agent")?,
        created_at: row.try_get("created_at")?,
    })
}

fn map_session_with_account(row: &PgRow) -> Result<SessionWithAccount, SessionError> {
    let session = SessionRecord {
        id: row.try_get("id")?,
        account_id: row.try_get("account_id")?,
        token_hash: row.try_get("token_hash")?,
        csrf_token_hash: row.try_get("csrf_token_hash")?,
        expires_at: row.try_get("expires_at")?,
        last_seen_at: row.try_get("last_seen_at")?,
        revoked_at: row.try_get("revoked_at")?,
        ip_address: row.try_get("ip_address")?,
        user_agent: row.try_get("user_agent")?,
        created_at: row.try_get("session_created_at")?,
    };
    let account = map_account(row)?;
    Ok(SessionWithAccount { session, account })
}

fn map_account(row: &PgRow) -> Result<AccountRecord, SessionError> {
    let global_role_raw: String = row.try_get("global_role")?;
    let global_role = match global_role_raw.as_str() {
        "owner" => GlobalRole::Owner,
        "admin" => GlobalRole::Admin,
        "member" => GlobalRole::Member,
        _ => return Err(SessionError::CorruptRow),
    };
    let status_raw: String = row.try_get("status")?;
    let status = match status_raw.as_str() {
        "active" => AccountStatus::Active,
        "disabled" => AccountStatus::Disabled,
        _ => return Err(SessionError::CorruptRow),
    };
    Ok(AccountRecord {
        id: row.try_get("account_id")?,
        email: row.try_get("email")?,
        display_name: row.try_get("display_name")?,
        global_role,
        status,
        password_hash: row.try_get("password_hash")?,
        created_at: row.try_get("account_created_at")?,
        updated_at: row.try_get("account_updated_at")?,
    })
}

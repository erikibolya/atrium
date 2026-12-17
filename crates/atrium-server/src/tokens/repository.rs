//! PostgreSQL repository for personal access tokens and agent tokens.
//!
//! Only SHA-256 token hashes, non-secret display prefixes, scopes, allowlist rows and lifecycle
//! timestamps are stored. Project allowlists live in `personal_access_token_projects` and
//! `agent_token_projects`. Mutations that need atomic audit use the `*_in_tx` variants inside the
//! caller's transaction.

use atrium_contracts::auth::{AccountStatus, GlobalRole};
use sqlx::postgres::PgRow;
use sqlx::{PgConnection, PgPool, Postgres, QueryBuilder, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::auth::AccountIdentity;
use crate::tokens::model::{
    AgentTokenRecord, NewAgentToken, NewPat, PatAuthRecord, PatRecord, parse_stored_scopes,
    scopes_to_storage,
};

const PAT_COLUMNS: &str = concat!(
    "t.id, t.account_id, t.name, t.token_hash, t.token_prefix, t.scopes, t.read_only, ",
    "t.expires_at, t.last_used_at, t.revoked_at, t.created_at, t.updated_at"
);

const AGENT_TOKEN_COLUMNS: &str = concat!(
    "t.id, t.name, t.token_hash, t.token_prefix, t.scopes, t.expires_at, t.last_used_at, ",
    "t.revoked_at, t.created_by, t.created_at, t.updated_at"
);

/// Token repository errors with fixed, secret-free messages.
#[derive(Debug, thiserror::Error)]
pub enum TokenStoreError {
    /// PostgreSQL rejected or failed the operation.
    #[error("failed to access token storage")]
    Database(#[source] sqlx::Error),
    /// A stored row contained malformed scopes or enum values.
    #[error("stored token data is malformed")]
    CorruptRow,
}

impl From<sqlx::Error> for TokenStoreError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

/// PostgreSQL-backed PAT and agent-token repository.
#[derive(Debug, Clone)]
pub struct TokenRepository {
    pool: PgPool,
}

impl TokenRepository {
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

    /// Inserts a PAT and its project allowlist using a standalone transaction.
    ///
    /// # Errors
    ///
    /// Returns [`TokenStoreError`] when PostgreSQL rejects the insert.
    pub async fn create_pat(&self, new_pat: &NewPat) -> Result<PatRecord, TokenStoreError> {
        let mut tx = self.pool.begin().await?;
        let record = Self::create_pat_in_tx(&mut tx, new_pat).await?;
        tx.commit().await?;
        Ok(record)
    }

    /// Inserts a PAT and its project allowlist inside the caller's transaction.
    ///
    /// # Errors
    ///
    /// Returns [`TokenStoreError`] when PostgreSQL rejects an insert.
    pub async fn create_pat_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        new_pat: &NewPat,
    ) -> Result<PatRecord, TokenStoreError> {
        let scopes = scopes_to_storage(&new_pat.scopes);
        let row = sqlx::query(
            "INSERT INTO personal_access_tokens \
             (id, account_id, name, token_hash, token_prefix, scopes, read_only, expires_at, \
              created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $9) \
             RETURNING id, account_id, name, token_hash, token_prefix, scopes, read_only, \
              expires_at, last_used_at, revoked_at, created_at, updated_at",
        )
        .bind(new_pat.id)
        .bind(new_pat.account_id)
        .bind(&new_pat.name)
        .bind(&new_pat.token_hash)
        .bind(&new_pat.token_prefix)
        .bind(&scopes)
        .bind(new_pat.read_only)
        .bind(new_pat.expires_at)
        .bind(new_pat.created_at)
        .fetch_one(tx.as_mut())
        .await?;
        let mut project_ids = new_pat.project_ids.clone();
        project_ids.sort_unstable();
        for project_id in &project_ids {
            sqlx::query(
                "INSERT INTO personal_access_token_projects (token_id, project_id, created_at) \
                 VALUES ($1, $2, $3)",
            )
            .bind(new_pat.id)
            .bind(project_id)
            .bind(new_pat.created_at)
            .execute(tx.as_mut())
            .await?;
        }
        let mut team_ids = new_pat.team_ids.clone();
        team_ids.sort_unstable();
        for team_id in &team_ids {
            sqlx::query(
                "INSERT INTO personal_access_token_teams (token_id, team_id, created_at) \
                 VALUES ($1, $2, $3)",
            )
            .bind(new_pat.id)
            .bind(team_id)
            .bind(new_pat.created_at)
            .execute(tx.as_mut())
            .await?;
        }
        let mut record = map_pat_row(&row)?;
        record.project_ids = project_ids;
        record.team_ids = team_ids;
        Ok(record)
    }

    /// Inserts an agent token and its project allowlist using a standalone transaction.
    ///
    /// # Errors
    ///
    /// Returns [`TokenStoreError`] when PostgreSQL rejects the insert.
    pub async fn create_agent_token(
        &self,
        new_token: &NewAgentToken,
    ) -> Result<AgentTokenRecord, TokenStoreError> {
        let mut tx = self.pool.begin().await?;
        let record = Self::create_agent_token_in_tx(&mut tx, new_token).await?;
        tx.commit().await?;
        Ok(record)
    }

    /// Inserts an agent token and its project allowlist inside the caller's transaction.
    ///
    /// # Errors
    ///
    /// Returns [`TokenStoreError`] when PostgreSQL rejects an insert.
    pub async fn create_agent_token_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        new_token: &NewAgentToken,
    ) -> Result<AgentTokenRecord, TokenStoreError> {
        let scopes = scopes_to_storage(&new_token.scopes);
        let row = sqlx::query(
            "INSERT INTO agent_tokens \
             (id, name, token_hash, token_prefix, scopes, expires_at, created_by, created_at, \
              updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8) \
             RETURNING id, name, token_hash, token_prefix, scopes, expires_at, last_used_at, \
              revoked_at, created_by, created_at, updated_at",
        )
        .bind(new_token.id)
        .bind(&new_token.name)
        .bind(&new_token.token_hash)
        .bind(&new_token.token_prefix)
        .bind(&scopes)
        .bind(new_token.expires_at)
        .bind(new_token.created_by)
        .bind(new_token.created_at)
        .fetch_one(tx.as_mut())
        .await?;
        let mut project_ids = new_token.project_ids.clone();
        project_ids.sort_unstable();
        for project_id in &project_ids {
            sqlx::query(
                "INSERT INTO agent_token_projects (token_id, project_id, created_at) \
                 VALUES ($1, $2, $3)",
            )
            .bind(new_token.id)
            .bind(project_id)
            .bind(new_token.created_at)
            .execute(tx.as_mut())
            .await?;
        }
        let mut team_ids = new_token.team_ids.clone();
        team_ids.sort_unstable();
        for team_id in &team_ids {
            sqlx::query(
                "INSERT INTO agent_token_teams (token_id, team_id, created_at) \
                 VALUES ($1, $2, $3)",
            )
            .bind(new_token.id)
            .bind(team_id)
            .bind(new_token.created_at)
            .execute(tx.as_mut())
            .await?;
        }
        let mut record = map_agent_token_row(&row)?;
        record.project_ids = project_ids;
        record.team_ids = team_ids;
        Ok(record)
    }

    /// Looks up a PAT and its owning account by stored token hash.
    ///
    /// Revocation, expiry, account status and constant-time hash verification are enforced by
    /// the bearer authenticator; this method only loads the stored state.
    ///
    /// # Errors
    ///
    /// Returns [`TokenStoreError`] when PostgreSQL fails or stored data is malformed.
    pub async fn find_pat_by_hash(
        &self,
        token_hash: &str,
    ) -> Result<Option<PatAuthRecord>, TokenStoreError> {
        let row = sqlx::query(concat!(
            "SELECT t.id, t.account_id, t.name, t.token_hash, t.token_prefix, t.scopes, ",
            "t.read_only, t.expires_at, t.last_used_at, t.revoked_at, t.created_at, ",
            "t.updated_at, a.email, a.display_name, a.global_role, a.status, ",
            "a.created_at AS account_created_at, a.updated_at AS account_updated_at ",
            "FROM personal_access_tokens t JOIN accounts a ON a.id = t.account_id ",
            "WHERE t.token_hash = $1"
        ))
        .bind(token_hash)
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let mut pat = map_pat_row(&row)?;
        let mut connection = self.pool.acquire().await?;
        pat.project_ids = fetch_pat_project_ids(&mut connection, pat.id).await?;
        pat.team_ids = fetch_pat_team_ids(&mut connection, pat.id).await?;
        let account = map_account_identity(&row)?;
        Ok(Some(PatAuthRecord { pat, account }))
    }

    /// Looks up an agent token by stored token hash.
    ///
    /// # Errors
    ///
    /// Returns [`TokenStoreError`] when PostgreSQL fails or stored data is malformed.
    pub async fn find_agent_token_by_hash(
        &self,
        token_hash: &str,
    ) -> Result<Option<AgentTokenRecord>, TokenStoreError> {
        let row = sqlx::query(concat!(
            "SELECT t.id, t.name, t.token_hash, t.token_prefix, t.scopes, t.expires_at, ",
            "t.last_used_at, t.revoked_at, t.created_by, t.created_at, t.updated_at ",
            "FROM agent_tokens t WHERE t.token_hash = $1"
        ))
        .bind(token_hash)
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let mut record = map_agent_token_row(&row)?;
        let mut connection = self.pool.acquire().await?;
        record.project_ids = fetch_agent_project_ids(&mut connection, record.id).await?;
        record.team_ids = fetch_agent_team_ids(&mut connection, record.id).await?;
        Ok(Some(record))
    }

    /// Lists PATs owned by `account_id`, newest-first with keyset pagination.
    ///
    /// # Errors
    ///
    /// Returns [`TokenStoreError`] when PostgreSQL fails or stored data is malformed.
    pub async fn list_pats_for_account(
        &self,
        account_id: Uuid,
        include_revoked: bool,
        cursor: Option<(OffsetDateTime, Uuid)>,
        limit: u32,
    ) -> Result<(Vec<PatRecord>, bool), TokenStoreError> {
        let mut builder = QueryBuilder::<Postgres>::new(format!(
            "SELECT {PAT_COLUMNS} FROM personal_access_tokens t WHERE t.account_id = "
        ));
        builder.push_bind(account_id);
        if !include_revoked {
            builder.push(" AND t.revoked_at IS NULL");
        }
        if let Some((created_at, id)) = cursor {
            builder
                .push(" AND (t.created_at, t.id) < (")
                .push_bind(created_at)
                .push(", ")
                .push_bind(id)
                .push(")");
        }
        let fetch_limit = i64::from(limit) + 1;
        builder
            .push(" ORDER BY t.created_at DESC, t.id DESC LIMIT ")
            .push_bind(fetch_limit);
        let mut connection = self.pool.acquire().await?;
        let rows = builder.build().fetch_all(&mut *connection).await?;
        let page_size = usize::try_from(limit).map_err(|_| TokenStoreError::CorruptRow)?;
        let has_more = rows.len() > page_size;
        let mut records = Vec::with_capacity(rows.len().min(page_size));
        for row in rows.iter().take(page_size) {
            let mut record = map_pat_row(row)?;
            record.project_ids = fetch_pat_project_ids(&mut connection, record.id).await?;
            record.team_ids = fetch_pat_team_ids(&mut connection, record.id).await?;
            records.push(record);
        }
        Ok((records, has_more))
    }

    /// Lists agent tokens, optionally restricted to tokens whose entire project allowlist is
    /// managed by `manager_account_id`.
    ///
    /// # Errors
    ///
    /// Returns [`TokenStoreError`] when PostgreSQL fails or stored data is malformed.
    pub async fn list_agent_tokens(
        &self,
        include_revoked: bool,
        cursor: Option<(OffsetDateTime, Uuid)>,
        limit: u32,
        manager_account_id: Option<Uuid>,
    ) -> Result<(Vec<AgentTokenRecord>, bool), TokenStoreError> {
        let mut builder = QueryBuilder::<Postgres>::new(format!(
            "SELECT {AGENT_TOKEN_COLUMNS} FROM agent_tokens t WHERE TRUE"
        ));
        if !include_revoked {
            builder.push(" AND t.revoked_at IS NULL");
        }
        if let Some(account_id) = manager_account_id {
            builder
                .push(" AND EXISTS (SELECT 1 FROM agent_token_projects tp2 WHERE tp2.token_id = t.id)")
                .push(
                    " AND NOT EXISTS (SELECT 1 FROM agent_token_projects tp \
                     LEFT JOIN project_memberships m \
                       ON m.project_id = tp.project_id AND m.account_id = ",
                )
                .push_bind(account_id)
                .push(
                    " WHERE tp.token_id = t.id AND (m.role IS NULL OR m.role <> 'manager'))",
                );
        }
        if let Some((created_at, id)) = cursor {
            builder
                .push(" AND (t.created_at, t.id) < (")
                .push_bind(created_at)
                .push(", ")
                .push_bind(id)
                .push(")");
        }
        let fetch_limit = i64::from(limit) + 1;
        builder
            .push(" ORDER BY t.created_at DESC, t.id DESC LIMIT ")
            .push_bind(fetch_limit);
        let mut connection = self.pool.acquire().await?;
        let rows = builder.build().fetch_all(&mut *connection).await?;
        let page_size = usize::try_from(limit).map_err(|_| TokenStoreError::CorruptRow)?;
        let has_more = rows.len() > page_size;
        let mut records = Vec::with_capacity(rows.len().min(page_size));
        for row in rows.iter().take(page_size) {
            let mut record = map_agent_token_row(row)?;
            record.project_ids = fetch_agent_project_ids(&mut connection, record.id).await?;
            record.team_ids = fetch_agent_team_ids(&mut connection, record.id).await?;
            records.push(record);
        }
        Ok((records, has_more))
    }

    /// Locks a PAT row owned by `account_id` inside a transaction.
    ///
    /// # Errors
    ///
    /// Returns [`TokenStoreError`] when PostgreSQL fails or stored data is malformed.
    pub async fn lock_pat_for_account_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        pat_id: Uuid,
        account_id: Uuid,
    ) -> Result<Option<PatRecord>, TokenStoreError> {
        let row = sqlx::query(concat!(
            "SELECT t.id, t.account_id, t.name, t.token_hash, t.token_prefix, t.scopes, ",
            "t.read_only, t.expires_at, t.last_used_at, t.revoked_at, t.created_at, ",
            "t.updated_at FROM personal_access_tokens t ",
            "WHERE t.id = $1 AND t.account_id = $2 FOR UPDATE"
        ))
        .bind(pat_id)
        .bind(account_id)
        .fetch_optional(tx.as_mut())
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let mut record = map_pat_row(&row)?;
        record.project_ids = fetch_pat_project_ids(tx.as_mut(), pat_id).await?;
        record.team_ids = fetch_pat_team_ids(tx.as_mut(), pat_id).await?;
        Ok(Some(record))
    }

    /// Locks an agent token row inside a transaction.
    ///
    /// # Errors
    ///
    /// Returns [`TokenStoreError`] when PostgreSQL fails or stored data is malformed.
    pub async fn lock_agent_token_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        token_id: Uuid,
    ) -> Result<Option<AgentTokenRecord>, TokenStoreError> {
        let row = sqlx::query(concat!(
            "SELECT t.id, t.name, t.token_hash, t.token_prefix, t.scopes, t.expires_at, ",
            "t.last_used_at, t.revoked_at, t.created_by, t.created_at, t.updated_at ",
            "FROM agent_tokens t WHERE t.id = $1 FOR UPDATE"
        ))
        .bind(token_id)
        .fetch_optional(tx.as_mut())
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let mut record = map_agent_token_row(&row)?;
        record.project_ids = fetch_agent_project_ids(tx.as_mut(), token_id).await?;
        record.team_ids = fetch_agent_team_ids(tx.as_mut(), token_id).await?;
        Ok(Some(record))
    }

    /// Replaces a PAT's secret hash and display prefix inside the caller's transaction.
    ///
    /// # Errors
    ///
    /// Returns [`TokenStoreError`] when PostgreSQL fails.
    pub async fn replace_pat_secret_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        pat_id: Uuid,
        token_hash: &str,
        token_prefix: &str,
        now: OffsetDateTime,
    ) -> Result<PatRecord, TokenStoreError> {
        let row = sqlx::query(
            "UPDATE personal_access_tokens SET token_hash = $2, token_prefix = $3, updated_at = $4 \
             WHERE id = $1 RETURNING id, account_id, name, token_hash, token_prefix, scopes, \
              read_only, expires_at, last_used_at, revoked_at, created_at, updated_at",
        )
        .bind(pat_id)
        .bind(token_hash)
        .bind(token_prefix)
        .bind(now)
        .fetch_one(tx.as_mut())
        .await?;
        let mut record = map_pat_row(&row)?;
        record.project_ids = fetch_pat_project_ids(tx.as_mut(), pat_id).await?;
        record.team_ids = fetch_pat_team_ids(tx.as_mut(), pat_id).await?;
        Ok(record)
    }

    /// Marks a PAT revoked inside the caller's transaction.
    ///
    /// # Errors
    ///
    /// Returns [`TokenStoreError`] when PostgreSQL fails.
    pub async fn revoke_pat_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        pat_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<PatRecord, TokenStoreError> {
        let row = sqlx::query(
            "UPDATE personal_access_tokens SET revoked_at = $2, updated_at = $2 \
             WHERE id = $1 RETURNING id, account_id, name, token_hash, token_prefix, scopes, \
              read_only, expires_at, last_used_at, revoked_at, created_at, updated_at",
        )
        .bind(pat_id)
        .bind(now)
        .fetch_one(tx.as_mut())
        .await?;
        let mut record = map_pat_row(&row)?;
        record.project_ids = fetch_pat_project_ids(tx.as_mut(), pat_id).await?;
        record.team_ids = fetch_pat_team_ids(tx.as_mut(), pat_id).await?;
        Ok(record)
    }

    /// Replaces an agent token's secret hash and display prefix inside the caller's transaction.
    ///
    /// # Errors
    ///
    /// Returns [`TokenStoreError`] when PostgreSQL fails.
    pub async fn replace_agent_token_secret_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        token_id: Uuid,
        token_hash: &str,
        token_prefix: &str,
        now: OffsetDateTime,
    ) -> Result<AgentTokenRecord, TokenStoreError> {
        let row = sqlx::query(
            "UPDATE agent_tokens SET token_hash = $2, token_prefix = $3, updated_at = $4 \
             WHERE id = $1 RETURNING id, name, token_hash, token_prefix, scopes, expires_at, \
              last_used_at, revoked_at, created_by, created_at, updated_at",
        )
        .bind(token_id)
        .bind(token_hash)
        .bind(token_prefix)
        .bind(now)
        .fetch_one(tx.as_mut())
        .await?;
        let mut record = map_agent_token_row(&row)?;
        record.project_ids = fetch_agent_project_ids(tx.as_mut(), token_id).await?;
        record.team_ids = fetch_agent_team_ids(tx.as_mut(), token_id).await?;
        Ok(record)
    }

    /// Marks an agent token revoked inside the caller's transaction.
    ///
    /// # Errors
    ///
    /// Returns [`TokenStoreError`] when PostgreSQL fails.
    pub async fn revoke_agent_token_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        token_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<AgentTokenRecord, TokenStoreError> {
        let row = sqlx::query(
            "UPDATE agent_tokens SET revoked_at = $2, updated_at = $2 \
             WHERE id = $1 RETURNING id, name, token_hash, token_prefix, scopes, expires_at, \
              last_used_at, revoked_at, created_by, created_at, updated_at",
        )
        .bind(token_id)
        .bind(now)
        .fetch_one(tx.as_mut())
        .await?;
        let mut record = map_agent_token_row(&row)?;
        record.project_ids = fetch_agent_project_ids(tx.as_mut(), token_id).await?;
        record.team_ids = fetch_agent_team_ids(tx.as_mut(), token_id).await?;
        Ok(record)
    }

    /// Updates `last_used_at` for an unrevoked PAT.
    ///
    /// # Errors
    ///
    /// Returns [`TokenStoreError`] when PostgreSQL fails.
    pub async fn mark_pat_last_used(
        &self,
        pat_id: Uuid,
        used_at: OffsetDateTime,
    ) -> Result<bool, TokenStoreError> {
        let result = sqlx::query(
            "UPDATE personal_access_tokens SET last_used_at = $2 \
             WHERE id = $1 AND revoked_at IS NULL",
        )
        .bind(pat_id)
        .bind(used_at)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    /// Updates `last_used_at` for an unrevoked agent token.
    ///
    /// # Errors
    ///
    /// Returns [`TokenStoreError`] when PostgreSQL fails.
    pub async fn mark_agent_token_last_used(
        &self,
        token_id: Uuid,
        used_at: OffsetDateTime,
    ) -> Result<bool, TokenStoreError> {
        let result = sqlx::query(
            "UPDATE agent_tokens SET last_used_at = $2 WHERE id = $1 AND revoked_at IS NULL",
        )
        .bind(token_id)
        .bind(used_at)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }
}

fn map_pat_row(row: &PgRow) -> Result<PatRecord, TokenStoreError> {
    let scopes_raw: Vec<String> = row
        .try_get("scopes")
        .map_err(|_| TokenStoreError::CorruptRow)?;
    let scopes = parse_stored_scopes(scopes_raw)?;
    Ok(PatRecord {
        id: row.try_get("id").map_err(|_| TokenStoreError::CorruptRow)?,
        account_id: row
            .try_get("account_id")
            .map_err(|_| TokenStoreError::CorruptRow)?,
        name: row
            .try_get("name")
            .map_err(|_| TokenStoreError::CorruptRow)?,
        token_hash: row
            .try_get("token_hash")
            .map_err(|_| TokenStoreError::CorruptRow)?,
        token_prefix: row
            .try_get("token_prefix")
            .map_err(|_| TokenStoreError::CorruptRow)?,
        scopes,
        read_only: row
            .try_get("read_only")
            .map_err(|_| TokenStoreError::CorruptRow)?,
        expires_at: row
            .try_get("expires_at")
            .map_err(|_| TokenStoreError::CorruptRow)?,
        last_used_at: row
            .try_get("last_used_at")
            .map_err(|_| TokenStoreError::CorruptRow)?,
        revoked_at: row
            .try_get("revoked_at")
            .map_err(|_| TokenStoreError::CorruptRow)?,
        created_at: row
            .try_get("created_at")
            .map_err(|_| TokenStoreError::CorruptRow)?,
        updated_at: row
            .try_get("updated_at")
            .map_err(|_| TokenStoreError::CorruptRow)?,
        project_ids: Vec::new(),
        team_ids: Vec::new(),
    })
}

fn map_agent_token_row(row: &PgRow) -> Result<AgentTokenRecord, TokenStoreError> {
    let scopes_raw: Vec<String> = row
        .try_get("scopes")
        .map_err(|_| TokenStoreError::CorruptRow)?;
    let scopes = parse_stored_scopes(scopes_raw)?;
    Ok(AgentTokenRecord {
        id: row.try_get("id").map_err(|_| TokenStoreError::CorruptRow)?,
        name: row
            .try_get("name")
            .map_err(|_| TokenStoreError::CorruptRow)?,
        token_hash: row
            .try_get("token_hash")
            .map_err(|_| TokenStoreError::CorruptRow)?,
        token_prefix: row
            .try_get("token_prefix")
            .map_err(|_| TokenStoreError::CorruptRow)?,
        scopes,
        expires_at: row
            .try_get("expires_at")
            .map_err(|_| TokenStoreError::CorruptRow)?,
        last_used_at: row
            .try_get("last_used_at")
            .map_err(|_| TokenStoreError::CorruptRow)?,
        revoked_at: row
            .try_get("revoked_at")
            .map_err(|_| TokenStoreError::CorruptRow)?,
        created_by: row
            .try_get("created_by")
            .map_err(|_| TokenStoreError::CorruptRow)?,
        created_at: row
            .try_get("created_at")
            .map_err(|_| TokenStoreError::CorruptRow)?,
        updated_at: row
            .try_get("updated_at")
            .map_err(|_| TokenStoreError::CorruptRow)?,
        project_ids: Vec::new(),
        team_ids: Vec::new(),
    })
}

fn map_account_identity(row: &PgRow) -> Result<AccountIdentity, TokenStoreError> {
    let global_role_raw: String = row
        .try_get("global_role")
        .map_err(|_| TokenStoreError::CorruptRow)?;
    let global_role = match global_role_raw.as_str() {
        "owner" => GlobalRole::Owner,
        "admin" => GlobalRole::Admin,
        "member" => GlobalRole::Member,
        _ => return Err(TokenStoreError::CorruptRow),
    };
    let status_raw: String = row
        .try_get("status")
        .map_err(|_| TokenStoreError::CorruptRow)?;
    let status = match status_raw.as_str() {
        "active" => AccountStatus::Active,
        "disabled" => AccountStatus::Disabled,
        _ => return Err(TokenStoreError::CorruptRow),
    };
    Ok(AccountIdentity {
        id: row
            .try_get("account_id")
            .map_err(|_| TokenStoreError::CorruptRow)?,
        email: row
            .try_get("email")
            .map_err(|_| TokenStoreError::CorruptRow)?,
        display_name: row
            .try_get("display_name")
            .map_err(|_| TokenStoreError::CorruptRow)?,
        global_role,
        status,
        created_at: row
            .try_get("account_created_at")
            .map_err(|_| TokenStoreError::CorruptRow)?,
        updated_at: row
            .try_get("account_updated_at")
            .map_err(|_| TokenStoreError::CorruptRow)?,
    })
}

async fn fetch_pat_project_ids(
    connection: &mut PgConnection,
    token_id: Uuid,
) -> Result<Vec<Uuid>, TokenStoreError> {
    let rows = sqlx::query(
        "SELECT project_id FROM personal_access_token_projects \
         WHERE token_id = $1 ORDER BY project_id",
    )
    .bind(token_id)
    .fetch_all(connection)
    .await?;
    rows.iter()
        .map(|row| row.try_get("project_id").map_err(Into::into))
        .collect()
}

async fn fetch_agent_project_ids(
    connection: &mut PgConnection,
    token_id: Uuid,
) -> Result<Vec<Uuid>, TokenStoreError> {
    let rows = sqlx::query(
        "SELECT project_id FROM agent_token_projects WHERE token_id = $1 ORDER BY project_id",
    )
    .bind(token_id)
    .fetch_all(connection)
    .await?;
    rows.iter()
        .map(|row| row.try_get("project_id").map_err(Into::into))
        .collect()
}

async fn fetch_pat_team_ids(
    connection: &mut PgConnection,
    token_id: Uuid,
) -> Result<Vec<Uuid>, TokenStoreError> {
    let rows = sqlx::query(
        "SELECT team_id FROM personal_access_token_teams WHERE token_id = $1 ORDER BY team_id",
    )
    .bind(token_id)
    .fetch_all(connection)
    .await?;
    rows.iter()
        .map(|row| row.try_get("team_id").map_err(Into::into))
        .collect()
}

async fn fetch_agent_team_ids(
    connection: &mut PgConnection,
    token_id: Uuid,
) -> Result<Vec<Uuid>, TokenStoreError> {
    let rows =
        sqlx::query("SELECT team_id FROM agent_token_teams WHERE token_id = $1 ORDER BY team_id")
            .bind(token_id)
            .fetch_all(connection)
            .await?;
    rows.iter()
        .map(|row| row.try_get("team_id").map_err(Into::into))
        .collect()
}

//! Stored token rows, insert inputs and wire-view conversion helpers.

use std::fmt;

use atrium_contracts::ids::{AccountId, AgentTokenId, PatId, ProjectId, TeamId};
use atrium_contracts::scopes::Scope;
use atrium_contracts::time::Timestamp;
use atrium_contracts::tokens::{AgentTokenView, PersonalAccessTokenView};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::auth::AccountIdentity;
use crate::error::{ApiError, ApiResult};

/// Converts a PostgreSQL timestamp to the canonical wire timestamp.
pub(crate) fn timestamp_from_datetime(value: OffsetDateTime) -> ApiResult<Timestamp> {
    let millis = i64::try_from(value.unix_timestamp_nanos() / 1_000_000)
        .map_err(|_| ApiError::internal_error())?;
    Timestamp::from_unix_millis(millis).map_err(|_| ApiError::internal_error())
}

/// Converts a canonical wire timestamp to a PostgreSQL timestamp.
pub(crate) fn datetime_from_timestamp(value: Timestamp) -> ApiResult<OffsetDateTime> {
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(value.unix_millis()) * 1_000_000)
        .map_err(|_| ApiError::internal_error())
}

/// Stored personal access token row with its project allowlist.
#[derive(Clone, PartialEq, Eq)]
pub struct PatRecord {
    /// Token metadata id.
    pub id: Uuid,
    /// Owning account id.
    pub account_id: Uuid,
    /// Display name.
    pub name: String,
    /// SHA-256 hex digest of the plaintext token.
    pub token_hash: String,
    /// Non-secret display prefix.
    pub token_prefix: String,
    /// Validated scopes.
    pub scopes: Vec<Scope>,
    /// Read-only flag.
    pub read_only: bool,
    /// Optional expiry.
    pub expires_at: Option<OffsetDateTime>,
    /// Last successful use.
    pub last_used_at: Option<OffsetDateTime>,
    /// Revocation timestamp.
    pub revoked_at: Option<OffsetDateTime>,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
    /// Last update timestamp.
    pub updated_at: OffsetDateTime,
    /// Project allowlist.
    pub project_ids: Vec<Uuid>,
    /// Team allowlist (empty means all teams in allowed projects).
    pub team_ids: Vec<Uuid>,
}

impl fmt::Debug for PatRecord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PatRecord")
            .field("id", &self.id)
            .field("account_id", &self.account_id)
            .field("name", &self.name)
            .field("token_hash", &"<redacted>")
            .field("token_prefix", &self.token_prefix)
            .field("scopes", &self.scopes)
            .field("read_only", &self.read_only)
            .field("expires_at", &self.expires_at)
            .field("last_used_at", &self.last_used_at)
            .field("revoked_at", &self.revoked_at)
            .field("created_at", &self.created_at)
            .field("updated_at", &self.updated_at)
            .field("project_ids", &self.project_ids)
            .field("team_ids", &self.team_ids)
            .finish()
    }
}

impl PatRecord {
    /// Converts the stored row to the secret-free wire view.
    ///
    /// # Errors
    ///
    /// Returns an internal error when a timestamp is out of wire range.
    pub fn to_view(&self) -> ApiResult<PersonalAccessTokenView> {
        Ok(PersonalAccessTokenView {
            id: PatId::from_uuid(self.id),
            account_id: AccountId::from_uuid(self.account_id),
            name: self.name.clone(),
            token_prefix: self.token_prefix.clone(),
            scopes: self.scopes.clone(),
            project_ids: self
                .project_ids
                .iter()
                .copied()
                .map(ProjectId::from_uuid)
                .collect(),
            team_ids: self
                .team_ids
                .iter()
                .copied()
                .map(TeamId::from_uuid)
                .collect(),
            read_only: self.read_only,
            expires_at: self.expires_at.map(timestamp_from_datetime).transpose()?,
            last_used_at: self.last_used_at.map(timestamp_from_datetime).transpose()?,
            revoked_at: self.revoked_at.map(timestamp_from_datetime).transpose()?,
            created_at: timestamp_from_datetime(self.created_at)?,
            updated_at: timestamp_from_datetime(self.updated_at)?,
        })
    }
}

/// Input for inserting a new personal access token and its allowlist.
#[derive(Clone, PartialEq, Eq)]
pub struct NewPat {
    /// Token metadata id (`UUIDv7`).
    pub id: Uuid,
    /// Owning account id.
    pub account_id: Uuid,
    /// Display name.
    pub name: String,
    /// SHA-256 hex digest of the plaintext token.
    pub token_hash: String,
    /// Non-secret display prefix.
    pub token_prefix: String,
    /// Validated scopes.
    pub scopes: Vec<Scope>,
    /// Read-only flag.
    pub read_only: bool,
    /// Optional expiry.
    pub expires_at: Option<OffsetDateTime>,
    /// Project allowlist (non-empty).
    pub project_ids: Vec<Uuid>,
    /// Team allowlist (empty means all teams in allowed projects).
    pub team_ids: Vec<Uuid>,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
}

impl fmt::Debug for NewPat {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("NewPat")
            .field("id", &self.id)
            .field("account_id", &self.account_id)
            .field("name", &self.name)
            .field("token_hash", &"<redacted>")
            .field("token_prefix", &self.token_prefix)
            .field("scopes", &self.scopes)
            .field("read_only", &self.read_only)
            .field("expires_at", &self.expires_at)
            .field("project_ids", &self.project_ids)
            .field("team_ids", &self.team_ids)
            .field("created_at", &self.created_at)
            .finish()
    }
}

/// Stored agent token row with its project allowlist.
#[derive(Clone, PartialEq, Eq)]
pub struct AgentTokenRecord {
    /// Token metadata id.
    pub id: Uuid,
    /// Display name.
    pub name: String,
    /// SHA-256 hex digest of the plaintext token.
    pub token_hash: String,
    /// Non-secret display prefix.
    pub token_prefix: String,
    /// Validated worker scopes.
    pub scopes: Vec<Scope>,
    /// Optional expiry.
    pub expires_at: Option<OffsetDateTime>,
    /// Last successful use.
    pub last_used_at: Option<OffsetDateTime>,
    /// Revocation timestamp.
    pub revoked_at: Option<OffsetDateTime>,
    /// Account that created the token.
    pub created_by: Uuid,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
    /// Last update timestamp.
    pub updated_at: OffsetDateTime,
    /// Project allowlist.
    pub project_ids: Vec<Uuid>,
    /// Team allowlist (empty means all teams in allowed projects).
    pub team_ids: Vec<Uuid>,
}

impl fmt::Debug for AgentTokenRecord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AgentTokenRecord")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("token_hash", &"<redacted>")
            .field("token_prefix", &self.token_prefix)
            .field("scopes", &self.scopes)
            .field("expires_at", &self.expires_at)
            .field("last_used_at", &self.last_used_at)
            .field("revoked_at", &self.revoked_at)
            .field("created_by", &self.created_by)
            .field("created_at", &self.created_at)
            .field("updated_at", &self.updated_at)
            .field("project_ids", &self.project_ids)
            .field("team_ids", &self.team_ids)
            .finish()
    }
}

impl AgentTokenRecord {
    /// Converts the stored row to the secret-free wire view.
    ///
    /// # Errors
    ///
    /// Returns an internal error when a timestamp is out of wire range.
    pub fn to_view(&self) -> ApiResult<AgentTokenView> {
        // The P1-01 baseline `agent_tokens` table has no `worker_id` column; worker binding is
        // carried by the optional P1-07 contract field but remains `None` until a forward
        // migration adds the binding (recorded in the P1-05 handoff).
        Ok(AgentTokenView {
            id: AgentTokenId::from_uuid(self.id),
            name: self.name.clone(),
            token_prefix: self.token_prefix.clone(),
            scopes: self.scopes.clone(),
            project_ids: self
                .project_ids
                .iter()
                .copied()
                .map(ProjectId::from_uuid)
                .collect(),
            team_ids: self
                .team_ids
                .iter()
                .copied()
                .map(TeamId::from_uuid)
                .collect(),
            worker_id: None,
            expires_at: self.expires_at.map(timestamp_from_datetime).transpose()?,
            last_used_at: self.last_used_at.map(timestamp_from_datetime).transpose()?,
            revoked_at: self.revoked_at.map(timestamp_from_datetime).transpose()?,
            created_by: AccountId::from_uuid(self.created_by),
            created_at: timestamp_from_datetime(self.created_at)?,
            updated_at: timestamp_from_datetime(self.updated_at)?,
        })
    }
}

/// Input for inserting a new agent token and its allowlist.
#[derive(Clone, PartialEq, Eq)]
pub struct NewAgentToken {
    /// Token metadata id (`UUIDv7`).
    pub id: Uuid,
    /// Display name.
    pub name: String,
    /// SHA-256 hex digest of the plaintext token.
    pub token_hash: String,
    /// Non-secret display prefix.
    pub token_prefix: String,
    /// Validated worker scopes.
    pub scopes: Vec<Scope>,
    /// Optional expiry.
    pub expires_at: Option<OffsetDateTime>,
    /// Project allowlist (non-empty).
    pub project_ids: Vec<Uuid>,
    /// Team allowlist (empty means all teams in allowed projects).
    pub team_ids: Vec<Uuid>,
    /// Account that creates the token.
    pub created_by: Uuid,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
}

impl fmt::Debug for NewAgentToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("NewAgentToken")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("token_hash", &"<redacted>")
            .field("token_prefix", &self.token_prefix)
            .field("scopes", &self.scopes)
            .field("expires_at", &self.expires_at)
            .field("project_ids", &self.project_ids)
            .field("team_ids", &self.team_ids)
            .field("created_by", &self.created_by)
            .field("created_at", &self.created_at)
            .finish()
    }
}

/// PAT lookup joined with its owning account identity for authentication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatAuthRecord {
    /// Stored token row.
    pub pat: PatRecord,
    /// Secret-free account identity.
    pub account: AccountIdentity,
}

/// Parses stored scope strings into validated [`Scope`] values.
pub(crate) fn parse_stored_scopes(
    raw: Vec<String>,
) -> Result<Vec<Scope>, crate::tokens::repository::TokenStoreError> {
    raw.into_iter()
        .map(|value| {
            Scope::parse(&value).map_err(|_| crate::tokens::repository::TokenStoreError::CorruptRow)
        })
        .collect()
}

/// Converts a slice of scopes into stored strings.
pub(crate) fn scopes_to_storage(scopes: &[Scope]) -> Vec<String> {
    scopes
        .iter()
        .map(|scope| scope.as_str().to_owned())
        .collect()
}

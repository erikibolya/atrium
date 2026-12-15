//! Database row models and conversions to wire views for accounts, invites and resets.
//!
//! These mappings never read or expose password hashes or one-time token hashes. Token code
//! columns are only used in dedicated lookup queries and are never placed in views, audit rows,
//! logs or error messages.

use atrium_contracts::auth::{
    AccountStatus, AccountView, GlobalRole, InviteStatus, InviteView, PasswordResetStatus,
    PasswordResetView,
};
use atrium_contracts::ids::{AccountId, InviteId, PasswordResetId};
use atrium_contracts::time::Timestamp;
use sqlx::Row;
use sqlx::postgres::PgRow;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};

/// Placeholder account revision while the P1-01 baseline `accounts` table has no revision column.
pub(crate) const ACCOUNT_REVISION: u64 = 1;

/// Converts an internal timestamp to the canonical wire timestamp (UTC milliseconds, `Z`).
pub(crate) fn to_timestamp(value: OffsetDateTime) -> ApiResult<Timestamp> {
    let millis = i64::try_from(value.unix_timestamp_nanos() / 1_000_000)
        .map_err(|_| ApiError::internal_error())?;
    Timestamp::from_unix_millis(millis).map_err(|_| ApiError::internal_error())
}

/// Parses a normalized `snake_case` global role string stored in Postgres.
pub(crate) fn parse_global_role(value: &str) -> ApiResult<GlobalRole> {
    match value {
        "owner" => Ok(GlobalRole::Owner),
        "admin" => Ok(GlobalRole::Admin),
        "member" => Ok(GlobalRole::Member),
        _ => Err(ApiError::internal_error()),
    }
}

/// Returns the database/wire string for a global role.
pub(crate) const fn global_role_str(role: GlobalRole) -> &'static str {
    match role {
        GlobalRole::Owner => "owner",
        GlobalRole::Admin => "admin",
        GlobalRole::Member => "member",
    }
}

/// Parses a `snake_case` account status string stored in Postgres.
pub(crate) fn parse_account_status(value: &str) -> ApiResult<AccountStatus> {
    match value {
        "active" => Ok(AccountStatus::Active),
        "disabled" => Ok(AccountStatus::Disabled),
        _ => Err(ApiError::internal_error()),
    }
}

/// Returns the database/wire string for an account status.
pub(crate) const fn account_status_str(status: AccountStatus) -> &'static str {
    match status {
        AccountStatus::Active => "active",
        AccountStatus::Disabled => "disabled",
    }
}

/// Secret-free account row selected for administrative APIs.
#[derive(Debug, Clone)]
pub(crate) struct AccountRow {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub global_role: GlobalRole,
    pub status: AccountStatus,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

impl AccountRow {
    /// Maps a row selected with `id, email, display_name, global_role, status, created_at,
    /// updated_at`.
    pub(crate) fn from_row(row: &PgRow) -> ApiResult<Self> {
        let role_raw: String = row.try_get("global_role").map_err(db_row_error)?;
        let status_raw: String = row.try_get("status").map_err(db_row_error)?;
        Ok(Self {
            id: row.try_get("id").map_err(db_row_error)?,
            email: row.try_get("email").map_err(db_row_error)?,
            display_name: row.try_get("display_name").map_err(db_row_error)?,
            global_role: parse_global_role(&role_raw)?,
            status: parse_account_status(&status_raw)?,
            created_at: row.try_get("created_at").map_err(db_row_error)?,
            updated_at: row.try_get("updated_at").map_err(db_row_error)?,
        })
    }

    /// Converts the row to the public account view (never includes password hash).
    pub(crate) fn to_view(&self) -> ApiResult<AccountView> {
        Ok(AccountView {
            id: AccountId::from_uuid(self.id),
            email: self.email.clone(),
            display_name: self.display_name.clone(),
            global_role: self.global_role,
            status: self.status,
            revision: ACCOUNT_REVISION,
            created_at: to_timestamp(self.created_at)?,
            updated_at: to_timestamp(self.updated_at)?,
        })
    }
}

/// Secret-free invite row. `token_hash` is deliberately not part of this struct.
#[derive(Debug, Clone)]
pub(crate) struct InviteRow {
    pub id: Uuid,
    pub email: String,
    pub global_role: GlobalRole,
    pub expires_at: OffsetDateTime,
    pub accepted_at: Option<OffsetDateTime>,
    pub accepted_by: Option<Uuid>,
    pub revoked_at: Option<OffsetDateTime>,
    pub created_by: Option<Uuid>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

impl InviteRow {
    /// Maps a row selected with the standard invite columns.
    pub(crate) fn from_row(row: &PgRow) -> ApiResult<Self> {
        let role_raw: String = row.try_get("global_role").map_err(db_row_error)?;
        Ok(Self {
            id: row.try_get("id").map_err(db_row_error)?,
            email: row.try_get("email").map_err(db_row_error)?,
            global_role: parse_global_role(&role_raw)?,
            expires_at: row.try_get("expires_at").map_err(db_row_error)?,
            accepted_at: row.try_get("accepted_at").map_err(db_row_error)?,
            accepted_by: row.try_get("accepted_by").map_err(db_row_error)?,
            revoked_at: row.try_get("revoked_at").map_err(db_row_error)?,
            created_by: row.try_get("created_by").map_err(db_row_error)?,
            created_at: row.try_get("created_at").map_err(db_row_error)?,
            updated_at: row.try_get("updated_at").map_err(db_row_error)?,
        })
    }

    /// Derives the invite lifecycle status at `now`.
    pub(crate) fn status_at(&self, now: OffsetDateTime) -> InviteStatus {
        if self.accepted_at.is_some() {
            InviteStatus::Accepted
        } else if self.revoked_at.is_some() {
            InviteStatus::Revoked
        } else if self.expires_at <= now {
            InviteStatus::Expired
        } else {
            InviteStatus::Pending
        }
    }

    /// Converts the row to the public invite view (never includes token or token hash).
    pub(crate) fn to_view(&self, now: OffsetDateTime) -> ApiResult<InviteView> {
        Ok(InviteView {
            id: InviteId::from_uuid(self.id),
            email: self.email.clone(),
            global_role: self.global_role,
            status: self.status_at(now),
            created_by: self.created_by.map(AccountId::from_uuid),
            expires_at: to_timestamp(self.expires_at)?,
            accepted_at: self.accepted_at.map(to_timestamp).transpose()?,
            accepted_by: self.accepted_by.map(AccountId::from_uuid),
            revoked_at: self.revoked_at.map(to_timestamp).transpose()?,
            created_at: to_timestamp(self.created_at)?,
            updated_at: to_timestamp(self.updated_at)?,
        })
    }
}

/// Secret-free password reset row. `token_hash` is deliberately not part of this struct.
#[derive(Debug, Clone)]
pub(crate) struct PasswordResetRow {
    pub id: Uuid,
    pub account_id: Uuid,
    pub expires_at: OffsetDateTime,
    pub used_at: Option<OffsetDateTime>,
    pub revoked_at: Option<OffsetDateTime>,
    pub created_by: Option<Uuid>,
    pub created_at: OffsetDateTime,
}

impl PasswordResetRow {
    /// Maps a row selected with `id, account_id, expires_at, used_at, revoked_at, created_by,
    /// created_at`.
    pub(crate) fn from_row(row: &PgRow) -> ApiResult<Self> {
        Ok(Self {
            id: row.try_get("id").map_err(db_row_error)?,
            account_id: row.try_get("account_id").map_err(db_row_error)?,
            expires_at: row.try_get("expires_at").map_err(db_row_error)?,
            used_at: row.try_get("used_at").map_err(db_row_error)?,
            revoked_at: row.try_get("revoked_at").map_err(db_row_error)?,
            created_by: row.try_get("created_by").map_err(db_row_error)?,
            created_at: row.try_get("created_at").map_err(db_row_error)?,
        })
    }

    /// Derives the reset lifecycle status at `now`.
    pub(crate) fn status_at(&self, now: OffsetDateTime) -> PasswordResetStatus {
        if self.used_at.is_some() {
            PasswordResetStatus::Used
        } else if self.revoked_at.is_some() {
            PasswordResetStatus::Revoked
        } else if self.expires_at <= now {
            PasswordResetStatus::Expired
        } else {
            PasswordResetStatus::Pending
        }
    }

    /// Converts the row to the public reset view (never includes token or token hash).
    pub(crate) fn to_view(&self, now: OffsetDateTime) -> ApiResult<PasswordResetView> {
        Ok(PasswordResetView {
            id: PasswordResetId::from_uuid(self.id),
            account_id: AccountId::from_uuid(self.account_id),
            status: self.status_at(now),
            created_by: self.created_by.map(AccountId::from_uuid),
            expires_at: to_timestamp(self.expires_at)?,
            used_at: self.used_at.map(to_timestamp).transpose()?,
            revoked_at: self.revoked_at.map(to_timestamp).transpose()?,
            created_at: to_timestamp(self.created_at)?,
        })
    }
}

/// Maps a `sqlx::Error` raised while reading a row column to an opaque internal error.
pub(crate) fn db_row_error(_error: sqlx::Error) -> ApiError {
    ApiError::internal_error()
}

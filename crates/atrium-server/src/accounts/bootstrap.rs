//! One-time owner bootstrap entry point.
//!
//! The server binary/CLI owns the interactive password prompt (stdin with no echo); this module
//! exposes the reusable transactional library entry so P2-07 CLI or a future server subcommand
//! does not duplicate the rule. The password is never logged, echoed in errors or written to
//! audit metadata.
//!
//! The bootstrap transaction takes a PostgreSQL advisory transaction lock, refuses when any
//! owner row already exists, relies on the partial unique index
//! `accounts_single_active_owner_key` as a second line of defence, hashes the password with the
//! shared Argon2id helper, inserts an active `owner` account and records
//! `account.owner_bootstrapped` in the same transaction.

use atrium_contracts::auth::{AccountView, CreateAccountRequest, GlobalRole};
use atrium_contracts::validation::{Validate, ValidationIssue, sort_issues};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::audit::{AuditAction, AuditActor, AuditRecord, AuditRepository};
use crate::auth::{PasswordHasher, PasswordPolicy};

use super::http::{normalize_display_name, normalize_email, validate_password};
use super::model::{AccountRow, account_status_str, global_role_str};

/// Advisory transaction lock key serializing concurrent owner bootstrap attempts.
const BOOTSTRAP_OWNER_LOCK_KEY: i64 = 0x4154_5249_554d_0001;

/// Input for the one-time owner bootstrap path.
#[derive(Clone)]
pub struct BootstrapOwnerInput {
    /// Owner email (validated and normalized to lowercase).
    pub email: String,
    /// Owner display name (validated and trimmed).
    pub display_name: String,
    /// Owner password (validated by policy and hashed with Argon2id; never logged).
    pub password: String,
}

impl std::fmt::Debug for BootstrapOwnerInput {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("BootstrapOwnerInput")
            .field("email", &self.email)
            .field("display_name", &self.display_name)
            .field("password", &"<redacted>")
            .finish()
    }
}

impl BootstrapOwnerInput {
    /// Creates bootstrap input.
    #[must_use]
    pub fn new(
        email: impl Into<String>,
        display_name: impl Into<String>,
        password: impl Into<String>,
    ) -> Self {
        Self {
            email: email.into(),
            display_name: display_name.into(),
            password: password.into(),
        }
    }
}

/// Errors returned by [`bootstrap_owner`]. Messages never include the password or hash.
#[derive(Debug, thiserror::Error)]
pub enum BootstrapOwnerError {
    /// Input failed contract or password-policy validation.
    #[error("bootstrap input is invalid")]
    Validation(Vec<ValidationIssue>),
    /// An owner account already exists; bootstrap is one-time only.
    #[error("an owner account already exists")]
    OwnerAlreadyExists,
    /// An account with the same email already exists.
    #[error("an account with this email already exists")]
    DuplicateEmail,
    /// Password hashing failed.
    #[error("password hashing failed")]
    PasswordHashing,
    /// Password hashing failed.
    #[error("database operation failed")]
    Database(#[source] sqlx::Error),
    /// Audit persistence failed; the transaction is rolled back.
    #[error("audit persistence failed")]
    Audit(#[source] crate::audit::AuditError),
    /// The inserted account row could not be converted into a wire view.
    #[error("stored account row is invalid")]
    CorruptRow,
}

impl BootstrapOwnerError {
    /// Returns the validation issues when the input was invalid.
    #[must_use]
    pub fn validation_issues(&self) -> Option<&[ValidationIssue]> {
        match self {
            Self::Validation(issues) => Some(issues),
            _ => None,
        }
    }
}

/// Validates bootstrap input and returns normalized fields or deterministic validation issues.
fn validate_input(
    policy: PasswordPolicy,
    input: &BootstrapOwnerInput,
) -> Result<(String, String), Vec<ValidationIssue>> {
    let mut issues = CreateAccountRequest {
        email: input.email.clone(),
        display_name: input.display_name.clone(),
        password: input.password.clone(),
        global_role: None,
    }
    .validation_issues();

    if !input.password.is_empty()
        && let Some(issue) = validate_password(policy, &input.password, "/password")
    {
        issues.push(issue);
    }

    let display_name = match normalize_display_name(&input.display_name) {
        Ok(value) => value,
        Err(issue) => {
            if !issues
                .iter()
                .any(|existing| existing.path == issue.path && existing.code == issue.code)
            {
                issues.push(issue);
            }
            input.display_name.trim().to_owned()
        }
    };
    if issues.is_empty() {
        Ok((normalize_email(&input.email), display_name))
    } else {
        sort_issues(&mut issues);
        Err(issues)
    }
}

fn map_insert_error(error: sqlx::Error) -> BootstrapOwnerError {
    if let sqlx::Error::Database(database_error) = &error {
        match database_error.constraint() {
            Some("accounts_single_active_owner_key") => {
                return BootstrapOwnerError::OwnerAlreadyExists;
            }
            Some("accounts_email_lower_key") => return BootstrapOwnerError::DuplicateEmail,
            _ => {}
        }
    }
    BootstrapOwnerError::Database(error)
}

/// Transactionally creates the single active owner when none exists.
///
/// Refuses to run when any `owner` row already exists (active or otherwise), rejects weak
/// passwords/duplicate emails, stores an Argon2id hash and writes the
/// `account.owner_bootstrapped` audit event in the same transaction. Concurrent calls serialize
/// on a transaction-scoped advisory lock and the partial unique index; exactly one can win.
///
/// # Errors
///
/// Returns [`BootstrapOwnerError`] for validation failures, existing owner, duplicate email,
/// hashing/DB/audit failures. The password never appears in any error or log output.
pub async fn bootstrap_owner(
    pool: &PgPool,
    hasher: &PasswordHasher,
    policy: PasswordPolicy,
    input: &BootstrapOwnerInput,
) -> Result<AccountView, BootstrapOwnerError> {
    let (email, display_name) =
        validate_input(policy, input).map_err(BootstrapOwnerError::Validation)?;
    let password_hash = hasher
        .hash(&input.password)
        .map_err(|_| BootstrapOwnerError::PasswordHashing)?;
    let now = OffsetDateTime::now_utc();
    let account_id = Uuid::now_v7();

    let mut tx = pool.begin().await.map_err(BootstrapOwnerError::Database)?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(BOOTSTRAP_OWNER_LOCK_KEY)
        .execute(tx.as_mut())
        .await
        .map_err(BootstrapOwnerError::Database)?;

    let owner_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM accounts WHERE global_role = 'owner')")
            .fetch_one(tx.as_mut())
            .await
            .map_err(BootstrapOwnerError::Database)?;
    if owner_exists {
        return Err(BootstrapOwnerError::OwnerAlreadyExists);
    }

    let email_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM accounts WHERE lower(email) = $1)")
            .bind(&email)
            .fetch_one(tx.as_mut())
            .await
            .map_err(BootstrapOwnerError::Database)?;
    if email_exists {
        return Err(BootstrapOwnerError::DuplicateEmail);
    }

    let row = sqlx::query(
        "INSERT INTO accounts (id, email, display_name, password_hash, global_role, status, \
         created_at, updated_at) VALUES ($1, $2, $3, $4, 'owner', 'active', $5, $5) \
         RETURNING id, email, display_name, global_role, status, created_at, updated_at",
    )
    .bind(account_id)
    .bind(&email)
    .bind(&display_name)
    .bind(&password_hash)
    .bind(now)
    .fetch_one(tx.as_mut())
    .await
    .map_err(map_insert_error)?;

    let audit = AuditRecord::new(AuditActor::system(), AuditAction::AccountOwnerBootstrapped)
        .with_target_ref("account", account_id)
        .with_metadata(serde_json::json!({
            "global_role": global_role_str(GlobalRole::Owner),
            "status": account_status_str(atrium_contracts::auth::AccountStatus::Active),
        }));
    AuditRepository::record_in_tx(&mut tx, &audit)
        .await
        .map_err(BootstrapOwnerError::Audit)?;
    tx.commit().await.map_err(BootstrapOwnerError::Database)?;

    let account = AccountRow::from_row(&row).map_err(|_| BootstrapOwnerError::CorruptRow)?;
    account
        .to_view()
        .map_err(|_| BootstrapOwnerError::CorruptRow)
}

/// Convenience bootstrap entry using the shared [`AppState`] auth hasher/policy.
///
/// # Errors
///
/// Returns [`BootstrapOwnerError`] with the same rules as [`bootstrap_owner`].
pub async fn bootstrap_owner_with_state(
    state: &AppState,
    input: &BootstrapOwnerInput,
) -> Result<AccountView, BootstrapOwnerError> {
    let auth = state.auth();
    bootstrap_owner(
        state.pool(),
        auth.password_hasher(),
        auth.password_policy(),
        input,
    )
    .await
}

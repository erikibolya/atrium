//! Database readiness checks used by `/health/ready`.

use std::collections::HashSet;

use sqlx::PgPool;
use thiserror::Error;

use super::migrations::MIGRATOR;

/// Reason a database readiness check failed.
#[derive(Debug, Error)]
pub enum ReadinessError {
    /// The database could not be reached or a readiness query failed.
    #[error("database is unavailable")]
    Database(#[source] sqlx::Error),
    /// The schema is missing migrations, has failed migrations, or is behind the binary.
    #[error("database migrations are not current")]
    MigrationsPending,
}

impl ReadinessError {
    /// True when the database is reachable but schema migrations are not current.
    #[must_use]
    pub const fn is_migrations_pending(&self) -> bool {
        matches!(self, Self::MigrationsPending)
    }
}

/// Checks that PostgreSQL is reachable and all embedded migrations have been applied cleanly.
///
/// # Errors
///
/// Returns [`ReadinessError::Database`] when PostgreSQL cannot be queried, or
/// [`ReadinessError::MigrationsPending`] when `_sqlx_migrations` is missing, contains a failed
/// migration, or lacks an embedded migration version.
pub async fn check(pool: &PgPool) -> Result<(), ReadinessError> {
    sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(pool)
        .await
        .map_err(ReadinessError::Database)?;

    let applied = match sqlx::query_as::<_, (i64, bool)>(
        "SELECT version, success FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(pool)
    .await
    {
        Ok(rows) => rows,
        Err(error) if is_undefined_table(&error) => return Err(ReadinessError::MigrationsPending),
        Err(error) => return Err(ReadinessError::Database(error)),
    };

    if applied.iter().any(|(_, success)| !success) {
        return Err(ReadinessError::MigrationsPending);
    }

    let applied_versions: HashSet<i64> = applied
        .iter()
        .filter_map(|(version, success)| success.then_some(*version))
        .collect();
    let expected_versions: Vec<i64> = MIGRATOR.iter().map(|migration| migration.version).collect();
    if expected_versions
        .iter()
        .any(|version| !applied_versions.contains(version))
    {
        return Err(ReadinessError::MigrationsPending);
    }

    Ok(())
}

fn is_undefined_table(error: &sqlx::Error) -> bool {
    matches!(
        error,
        sqlx::Error::Database(database_error)
            if database_error.code().as_deref() == Some("42P01")
    )
}

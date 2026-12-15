//! Embedded `SQLx` migrations for the control-plane schema.
//!
//! The migration directory is compiled into the binary; schema changes are forward-only and
//! every migration must have an upgrade test from a clean database (see `docs/TESTING.md`).

use sqlx::PgPool;
use sqlx::migrate::MigrateError;

/// Embedded migrator compiled from `crates/atrium-server/migrations`.
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Runs all pending embedded migrations against `pool`.
///
/// Running this function again on an up-to-date database is a no-op.
///
/// # Errors
///
/// Returns a [`MigrateError`] when a migration fails, a checksum differs, or migration metadata
/// cannot be updated.
pub async fn run(pool: &PgPool) -> Result<(), MigrateError> {
    MIGRATOR.run(pool).await
}

/// Returns the versions of the embedded migrations in ascending order.
#[must_use]
pub fn embedded_versions() -> Vec<i64> {
    let mut versions: Vec<i64> = MIGRATOR.iter().map(|migration| migration.version).collect();
    versions.sort_unstable();
    versions
}

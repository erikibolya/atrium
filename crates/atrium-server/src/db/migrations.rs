//! Embedded `SQLx` migrations for the control-plane schema.
//!
//! The migration directory is compiled into the binary; schema changes are forward-only and
//! every migration must have an upgrade test from a clean database (see `docs/TESTING.md`).

use sqlx::migrate::{MigrateError, Migration, Migrator};
use sqlx::{PgConnection, PgPool, SqlSafeStr};

/// Embedded migrator compiled from `crates/atrium-server/migrations`.
pub static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

// The Windows build of the released server embedded CRLF only for 0027–0032. Keep the
// original checksum in its database. SQLx still compares every byte, including for these
// six migrations: the only other accepted input is the embedded SQL with CRLF endings.
async fn released_migrator(conn: &mut PgConnection) -> Result<Option<Migrator>, MigrateError> {
    let installed: bool = sqlx::query_scalar("SELECT to_regclass('_sqlx_migrations') IS NOT NULL")
        .fetch_one(&mut *conn)
        .await?;
    if !installed {
        return Ok(None);
    }
    let rows: Vec<(i64, Vec<u8>)> = sqlx::query_as(
        "SELECT version, checksum FROM _sqlx_migrations WHERE success AND version BETWEEN 27 AND 32",
    )
    .fetch_all(conn)
    .await?;
    let mut compatible = None;
    for (version, checksum) in rows {
        let Some((index, original)) = MIGRATOR
            .iter()
            .enumerate()
            .find(|(_, m)| m.version == version)
        else {
            return Err(MigrateError::VersionMissing(version));
        };
        if original.checksum.as_ref() == checksum {
            continue;
        }
        let sql = original.sql.as_str().replace('\n', "\r\n");
        let released = Migration::new(
            version,
            original.description.clone(),
            original.migration_type,
            sqlx::AssertSqlSafe(sql).into_sql_str(),
            original.no_tx,
        );
        if released.checksum.as_ref() != checksum {
            return Err(MigrateError::VersionMismatch(version));
        }
        let migrations =
            compatible.get_or_insert_with(|| MIGRATOR.iter().cloned().collect::<Vec<_>>());
        migrations[index] = released;
    }
    Ok(compatible.map(Migrator::with_migrations))
}

/// Runs all pending embedded migrations against `pool`.
///
/// Running this function again on an up-to-date database is a no-op.
///
/// # Errors
///
/// Returns a [`MigrateError`] when a migration fails, a checksum differs, or migration metadata
/// cannot be updated.
pub async fn run(pool: &PgPool) -> Result<(), MigrateError> {
    let mut connection = pool.acquire().await?;
    let compatible = released_migrator(&mut connection).await?;
    let result = compatible
        .as_ref()
        .unwrap_or(&MIGRATOR)
        .run(&mut *connection)
        .await;
    if result.is_err() {
        // SQLx can return early while holding a session-level migration lock.
        connection.close_on_drop();
    }
    result
}

/// Returns the versions of the embedded migrations in ascending order.
#[must_use]
pub fn embedded_versions() -> Vec<i64> {
    let mut versions: Vec<i64> = MIGRATOR.iter().map(|migration| migration.version).collect();
    versions.sort_unstable();
    versions
}

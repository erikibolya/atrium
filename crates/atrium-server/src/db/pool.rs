//! PostgreSQL connection pool creation.

use std::time::Duration;

use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

/// Default maximum number of pooled connections.
pub const DEFAULT_MAX_CONNECTIONS: u32 = 10;
/// Default time to wait for a pooled connection.
pub const DEFAULT_ACQUIRE_TIMEOUT: Duration = Duration::from_secs(5);

/// Connects to PostgreSQL using the default pool limits.
///
/// # Errors
///
/// Returns a `sqlx::Error` when the URL is invalid, the server is unreachable, or
/// authentication fails.
pub async fn connect(database_url: &str) -> Result<PgPool, sqlx::Error> {
    connect_with(
        database_url,
        DEFAULT_MAX_CONNECTIONS,
        DEFAULT_ACQUIRE_TIMEOUT,
    )
    .await
}

/// Connects to PostgreSQL with explicit pool limits.
///
/// # Errors
///
/// Returns a `sqlx::Error` when the URL is invalid, the server is unreachable, or
/// authentication fails.
pub async fn connect_with(
    database_url: &str,
    max_connections: u32,
    acquire_timeout: Duration,
) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(max_connections)
        .acquire_timeout(acquire_timeout)
        .connect(database_url)
        .await
}

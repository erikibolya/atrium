//! Reusable real-PostgreSQL test fixture.
//!
//! Each [`TestDatabase`] creates a uniquely named database from the admin connection expressed by
//! `TEST_DATABASE_URL` (falling back to `DATABASE_URL`), applies embedded migrations when
//! requested, and drops the database on cleanup. Tests are isolated across parallel test threads
//! because every fixture owns its own database; no SQL is mocked or simulated.
//!
//! When neither environment variable is set (for example local Windows runs without Postgres),
//! the `*_or_skip` helpers print a clear skip message and return `None`. CI sets both variables
//! against PostgreSQL 17 and runs the full suite.

use std::env;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use atrium_server::db::migrations;
use sqlx::postgres::PgPoolOptions;
use sqlx::{PgPool, migrate::MigrateError};
use thiserror::Error;
use url::Url;
use uuid::Uuid;

const TEST_DATABASE_URL_ENV: &str = "TEST_DATABASE_URL";
const DATABASE_URL_ENV: &str = "DATABASE_URL";
const ADMIN_POOL_SIZE: u32 = 1;
const TEST_POOL_SIZE: u32 = 5;
const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(5);

/// Errors returned while creating, migrating, or cleaning up a test database.
#[derive(Debug, Error)]
pub enum TestDatabaseError {
    /// Neither `TEST_DATABASE_URL` nor `DATABASE_URL` is set to a non-empty value.
    #[error("neither TEST_DATABASE_URL nor DATABASE_URL is set")]
    NoDatabaseUrl,
    /// The configured database URL could not be parsed.
    #[error("test database URL is invalid")]
    InvalidUrl,
    /// A PostgreSQL operation against the admin or test database failed.
    #[error("test database operation failed: {0}")]
    Database(#[from] sqlx::Error),
    /// Applying embedded migrations failed.
    #[error("test database migration failed: {0}")]
    Migration(#[from] MigrateError),
}

/// An isolated PostgreSQL database owned by one test.
pub struct TestDatabase {
    admin_url: String,
    db_name: String,
    url: String,
    pool: PgPool,
    cleaned: Arc<AtomicBool>,
}

impl TestDatabase {
    /// Creates a new isolated database without applying migrations.
    ///
    /// # Errors
    ///
    /// Returns [`TestDatabaseError`] when no database URL is configured, the URL is invalid,
    /// PostgreSQL cannot be reached, or `CREATE DATABASE` fails.
    pub async fn create() -> Result<Self, TestDatabaseError> {
        let admin_url = base_database_url().ok_or(TestDatabaseError::NoDatabaseUrl)?;
        let db_name = format!("atrium_test_{}", Uuid::now_v7().simple());
        let url = url_for_database(&admin_url, &db_name)?;

        let admin_pool = PgPoolOptions::new()
            .max_connections(ADMIN_POOL_SIZE)
            .acquire_timeout(ACQUIRE_TIMEOUT)
            .connect(&admin_url)
            .await?;
        let create_sql = format!("CREATE DATABASE {}", quote_identifier(&db_name));
        // The identifier is generated from a UUID and quoted; no user input is interpolated.
        sqlx::query(sqlx::AssertSqlSafe(create_sql))
            .execute(&admin_pool)
            .await?;
        admin_pool.close().await;

        let pool = PgPoolOptions::new()
            .max_connections(TEST_POOL_SIZE)
            .acquire_timeout(ACQUIRE_TIMEOUT)
            .connect(&url)
            .await?;

        Ok(Self {
            admin_url,
            db_name,
            url,
            pool,
            cleaned: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Creates a new isolated database and applies all embedded migrations.
    ///
    /// # Errors
    ///
    /// Returns [`TestDatabaseError`] when database creation or migration fails.
    pub async fn create_migrated() -> Result<Self, TestDatabaseError> {
        let db = Self::create().await?;
        if let Err(error) = migrations::run(&db.pool).await {
            let _ = db.cleanup().await;
            return Err(error.into());
        }
        Ok(db)
    }

    /// Applies all pending embedded migrations to this database.
    ///
    /// # Errors
    ///
    /// Returns [`MigrateError`] when a migration fails or migration metadata is inconsistent.
    pub async fn run_migrations(&self) -> Result<(), MigrateError> {
        migrations::run(&self.pool).await
    }

    /// Returns the pool connected to the isolated test database.
    #[must_use]
    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Returns the connection URL for the isolated test database.
    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Returns the unique database name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.db_name
    }

    /// Closes the pool and drops the isolated database.
    ///
    /// # Errors
    ///
    /// Returns [`TestDatabaseError`] when the admin connection or `DROP DATABASE` fails.
    pub async fn cleanup(self) -> Result<(), TestDatabaseError> {
        self.pool.close().await;
        let result = drop_database(&self.admin_url, &self.db_name).await;
        self.cleaned.store(true, Ordering::SeqCst);
        result
    }
}

impl Drop for TestDatabase {
    fn drop(&mut self) {
        if self.cleaned.swap(true, Ordering::SeqCst) {
            return;
        }
        let admin_url = self.admin_url.clone();
        let db_name = self.db_name.clone();
        let _ = std::thread::Builder::new()
            .name("atrium-test-db-cleanup".to_owned())
            .spawn(move || {
                if let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    let _ = runtime.block_on(drop_database(&admin_url, &db_name));
                }
            });
    }
}

/// Returns the configured admin database URL (`TEST_DATABASE_URL` first, then `DATABASE_URL`).
#[must_use]
pub fn base_database_url() -> Option<String> {
    [TEST_DATABASE_URL_ENV, DATABASE_URL_ENV]
        .into_iter()
        .filter_map(|name| env::var(name).ok())
        .map(|value| value.trim().to_owned())
        .find(|value| !value.is_empty())
}

/// Creates a migrated isolated database, or prints a clear skip message when no DB URL is set.
///
/// # Panics
///
/// Panics when a database URL is configured but database creation or migration fails.
pub async fn migrated_test_db_or_skip(test_name: &str) -> Option<TestDatabase> {
    handle_fixture_result(test_name, TestDatabase::create_migrated().await)
}

/// Creates an empty isolated database, or prints a clear skip message when no DB URL is set.
///
/// # Panics
///
/// Panics when a database URL is configured but database creation fails.
pub async fn empty_test_db_or_skip(test_name: &str) -> Option<TestDatabase> {
    handle_fixture_result(test_name, TestDatabase::create().await)
}

fn handle_fixture_result(
    test_name: &str,
    result: Result<TestDatabase, TestDatabaseError>,
) -> Option<TestDatabase> {
    match result {
        Ok(db) => Some(db),
        Err(TestDatabaseError::NoDatabaseUrl) => {
            eprintln!(
                "SKIP {test_name}: set TEST_DATABASE_URL or DATABASE_URL to run real-Postgres tests"
            );
            None
        }
        Err(error) => panic!("{test_name}: failed to create test database: {error}"),
    }
}

fn url_for_database(admin_url: &str, db_name: &str) -> Result<String, TestDatabaseError> {
    let mut url = Url::parse(admin_url).map_err(|_| TestDatabaseError::InvalidUrl)?;
    url.set_path(&format!("/{db_name}"));
    Ok(url.to_string())
}

fn quote_identifier(identifier: &str) -> String {
    format!("\"{}\"", identifier.replace('"', "\"\""))
}

async fn drop_database(admin_url: &str, db_name: &str) -> Result<(), TestDatabaseError> {
    let admin_pool = PgPoolOptions::new()
        .max_connections(ADMIN_POOL_SIZE)
        .acquire_timeout(ACQUIRE_TIMEOUT)
        .connect(admin_url)
        .await?;
    let drop_sql = format!(
        "DROP DATABASE IF EXISTS {} WITH (FORCE)",
        quote_identifier(db_name)
    );
    // The identifier is generated from a UUID and quoted; no user input is interpolated.
    let result = sqlx::query(sqlx::AssertSqlSafe(drop_sql))
        .execute(&admin_pool)
        .await;
    admin_pool.close().await;
    result.map(|_| ()).map_err(TestDatabaseError::Database)
}

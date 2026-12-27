//! Reusable real-PostgreSQL test fixture.
//!
//! Each [`TestDatabase`] creates a uniquely named database from the admin connection expressed by
//! `TEST_DATABASE_URL` (falling back to `DATABASE_URL`) and drops the database on cleanup.
//! Overlapping migrated fixtures copy a closed database prepared by the embedded migrator.
//! Clean-install and upgrade tests start with an empty database.
//!
//! When neither environment variable is set (for example local Windows runs without Postgres),
//! the `*_or_skip` helpers print a clear skip message and return `None`. CI sets both variables
//! against PostgreSQL 17 and runs the full suite.

use std::env;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;

use atrium_server::db::migrations;
use sqlx::PgPool;
use sqlx::migrate::MigrateError;
use sqlx::pool::PoolConnection;
use sqlx::postgres::{PgPoolOptions, Postgres};
use thiserror::Error;
use tokio::sync::Mutex;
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
    // Keep the template alive until this copy has been dropped, including on panic.
    _template: Option<Arc<Self>>,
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
        Self::create_from(admin_url, None).await
    }

    async fn create_from(
        admin_url: String,
        template: Option<Arc<Self>>,
    ) -> Result<Self, TestDatabaseError> {
        let db_name = format!("atrium_test_{}", Uuid::now_v7().simple());
        let url = url_for_database(&admin_url, &db_name)?;
        let pool = PgPoolOptions::new()
            .max_connections(TEST_POOL_SIZE)
            .acquire_timeout(ACQUIRE_TIMEOUT)
            .connect_lazy(&url)?;
        let admin = admin_pool(&admin_url).await?;
        // Both identifiers are quoted, locally generated UUID names.
        let name = quote_identifier(&db_name);
        let create_sql = match &template {
            Some(source) => format!(
                "CREATE DATABASE {name} TEMPLATE {} STRATEGY WAL_LOG",
                quote_identifier(source.name())
            ),
            None => format!("CREATE DATABASE {name}"),
        };
        sqlx::query(sqlx::AssertSqlSafe(create_sql))
            .execute(&admin)
            .await?;
        // Install the cleanup guard before opening the first connection to the new database.
        let db = Self {
            admin_url,
            db_name,
            url,
            pool,
            cleaned: Arc::new(AtomicBool::new(false)),
            _template: template,
        };
        admin.close().await;
        drop(db.pool.acquire().await?);
        Ok(db)
    }

    /// Creates an isolated copy of a database with all embedded migrations applied.
    ///
    /// # Errors
    ///
    /// Returns [`TestDatabaseError`] when database creation or migration fails.
    pub async fn create_migrated() -> Result<Self, TestDatabaseError> {
        let admin_url = base_database_url().ok_or(TestDatabaseError::NoDatabaseUrl)?;
        let template = Self::migrated_template(&admin_url).await?;
        Self::create_from(admin_url, Some(template)).await
    }

    async fn migrated_template(admin_url: &str) -> Result<Arc<Self>, TestDatabaseError> {
        // Only initialization is serialized. The weak reference holds no database open
        // between tests, and no active connection crosses a test's Tokio runtime.
        static LAST: Mutex<Weak<TestDatabase>> = Mutex::const_new(Weak::new());
        let mut last = LAST.lock().await;
        if let Some(db) = last.upgrade().filter(|db| db.admin_url == admin_url) {
            return Ok(db);
        }

        let db = Arc::new(Self::create_from(admin_url.to_owned(), None).await?);
        db.run_migrations().await?;
        db.pool.close().await;
        let admin = admin_pool(admin_url).await?;
        let seal = format!(
            "ALTER DATABASE {} ALLOW_CONNECTIONS false",
            quote_identifier(db.name())
        );
        sqlx::query(sqlx::AssertSqlSafe(seal))
            .execute(&admin)
            .await?;
        admin.close().await;
        *last = Arc::downgrade(&db);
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
        // The last test can terminate the binary before a detached cleanup thread
        // connects. Join a dedicated runtime: Drop also runs inside Tokio and on
        // unwinding, where blocking on the current runtime would be unsafe.
        let cleanup = std::thread::Builder::new()
            .name("atrium-test-db-cleanup".to_owned())
            .spawn(move || {
                tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .is_ok_and(|runtime| {
                        runtime
                            .block_on(drop_database(&admin_url, &db_name))
                            .is_ok()
                    })
            });
        if !cleanup.is_ok_and(|thread| thread.join().unwrap_or(false)) {
            eprintln!("Failed to clean up isolated test database {}", self.db_name);
            assert!(std::thread::panicking(), "test database cleanup failed");
        }
    }
}

/// Recreate a pre-bootstrap roster fixture. Scope the cleanup switch to this transaction;
/// the same connection must still enforce the singleton guard outside it.
pub async fn clear_bootstrap_roster(pool: &PgPool, project: Uuid) {
    let mut tx = pool.begin().await.expect("begin fixture transaction");
    sqlx::query("SET LOCAL atrium.allow_system_orchestrator_cleanup = 'on'")
        .execute(&mut *tx)
        .await
        .expect("enable fixture cleanup for this transaction");
    sqlx::query("DELETE FROM agent_instances WHERE project_id = $1")
        .bind(project)
        .execute(&mut *tx)
        .await
        .expect("clear the bootstrap roster");
    tx.commit().await.expect("close fixture transaction");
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

async fn admin_pool(admin_url: &str) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(ADMIN_POOL_SIZE)
        .acquire_timeout(ACQUIRE_TIMEOUT)
        .connect(admin_url)
        .await
}

async fn drop_database(admin_url: &str, db_name: &str) -> Result<(), TestDatabaseError> {
    let admin_pool = admin_pool(admin_url).await?;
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

/// Waits until another backend in the current test database is blocked on a lock whose query
/// text contains `query_fragment`. `advisory_only` restricts to advisory-lock waits (`Some(true)`),
/// excludes them (`Some(false)`) or accepts any lock wait (`None`). No sleeps are used.
pub async fn wait_for_lock_wait(
    pool: &PgPool,
    query_fragment: &str,
    advisory_only: Option<bool>,
    context: &str,
) {
    let pattern = format!("%{query_fragment}%");
    tokio::time::timeout(std::time::Duration::from_secs(30), async {
        loop {
            let waiting: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM pg_stat_activity \
                 WHERE datname = current_database() \
                   AND pid <> pg_backend_pid() \
                   AND state = 'active' \
                   AND wait_event_type = 'Lock' \
                   AND query ILIKE $1 \
                   AND ($2::bool IS NULL OR (wait_event = 'advisory') = $2))",
            )
            .bind(&pattern)
            .bind(advisory_only)
            .fetch_one(pool)
            .await
            .expect("observe lock wait");
            if waiting {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for {context}"));
}

/// When the only write lock held here is on a fixture row, identify the
/// actual waiter by blocker PID. This also covers a query through a view
/// and statements longer than PostgreSQL's activity text buffer.
pub async fn wait_for_row_waiter(tx: &mut sqlx::Transaction<'_, Postgres>, context: &str) {
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let waiting: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT FROM pg_locks
                 WHERE NOT granted AND locktype IN ('transactionid','tuple')
                   AND pg_backend_pid() = ANY(pg_blocking_pids(pid)))",
            )
            .fetch_one(tx.as_mut())
            .await
            .expect("observe the row lock's waiter");
            if waiting {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for {context}"));
}

/// Let evidence expire during a real write, after it was read under a
/// shared lock. Neither a background sweeper nor a racing UPDATE is needed.
pub async fn expire_during_write<T>(
    pool: &PgPool,
    clock: &atrium_server::auth::ManualClock,
    artifact: Uuid,
    table: &'static str,
    action: impl std::future::Future<Output = T>,
) -> T {
    let expiry = clock.current() + time::Duration::seconds(3);
    sqlx::query("UPDATE artifacts SET retention_until=$2 WHERE id=$1 RETURNING id")
        .bind(artifact)
        .bind(expiry)
        .fetch_one(pool)
        .await
        .unwrap();
    during_write(pool, table, action, async {
        clock.set(expiry);
    })
    .await
}

/// Pause the request on its actual SQL write, then change another input
/// before PostgreSQL lets the request proceed.
pub async fn during_write<T>(
    pool: &PgPool,
    table: &'static str,
    action: impl std::future::Future<Output = T>,
    change: impl std::future::Future<Output = ()>,
) -> T {
    let mut blocker = pool.begin().await.unwrap();
    let lock = format!("LOCK TABLE {} IN SHARE MODE", quote_identifier(table));
    sqlx::query(sqlx::AssertSqlSafe(lock))
        .execute(blocker.as_mut())
        .await
        .unwrap();
    tokio::pin!(action);
    tokio::select! {
        _=&mut action => panic!("request finished before writing {table}"),
        ()=wait_for_lock_wait(pool,table,Some(false),"delayed evidence publication") => {}
    }
    tokio::time::timeout(Duration::from_secs(5), change)
        .await
        .expect("unrelated change was blocked");
    blocker.commit().await.unwrap();
    action.await
}

/// Keep the fixture's normal pool and server middleware. With all but one
/// connection checked out, an accidental nested acquire cannot complete.
pub async fn with_one_connection<T>(
    pool: &PgPool,
    action: impl std::future::Future<Output = T>,
) -> T {
    let mut held = Vec::new();
    for _ in 1..pool.options().get_max_connections() {
        held.push(pool.acquire().await.unwrap());
    }
    tokio::time::timeout(Duration::from_secs(5), action)
        .await
        .expect("HTTP request needed a second PostgreSQL connection")
}

/// A pending admission needs a project write lock. While it waits for an
/// existing reader, a budget writer must still be able to reconcile the
/// task, run and reservations without waiting for the admission.
pub async fn with_project_reader<T>(
    pool: &PgPool,
    project: Uuid,
    task: Uuid,
    action: impl std::future::Future<Output = T>,
) -> T {
    let mut reader = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM projects WHERE id=$1 FOR SHARE")
        .bind(project)
        .fetch_one(reader.as_mut())
        .await
        .unwrap();
    tokio::pin!(action);
    tokio::select! {
        _=&mut action => panic!("admission completed without serializing with project pricing"),
        ()=wait_for_lock_wait(pool,"projects",Some(false),"admission project lock") => {}
    }
    sqlx::query("SELECT id FROM tasks WHERE id=$1 FOR UPDATE NOWAIT")
        .bind(task)
        .fetch_one(reader.as_mut())
        .await
        .expect("admission locked the task before the project");
    sqlx::query("SELECT id FROM runs WHERE task_id=$1 FOR UPDATE NOWAIT")
        .bind(task)
        .fetch_all(reader.as_mut())
        .await
        .expect("admission locked the run before the project");
    sqlx::query("SELECT id FROM budget_reservations WHERE task_id=$1 FOR UPDATE NOWAIT")
        .bind(task)
        .fetch_all(reader.as_mut())
        .await
        .expect("admission locked reservations before the project");
    reader.commit().await.unwrap();
    action.await
}

/// Recovery runs ahead of unrelated claims. A concurrent mutation may hold
/// any one of these rows, in which case recovery must leave the lease intact.
pub async fn assert_busy_expiry_deferred(
    pool: &PgPool,
    command: Uuid,
    now: time::OffsetDateTime,
    locks: &[&'static str],
) {
    let queue = atrium_server::queue::QueueService::new(pool.clone());
    for sql in locks {
        let mut editor = pool.begin().await.unwrap();
        let rows = sqlx::query(sqlx::AssertSqlSafe(*sql))
            .bind(command)
            .fetch_all(editor.as_mut())
            .await
            .unwrap();
        assert!(!rows.is_empty(), "fixture has no rows for {sql}");
        tokio::time::timeout(Duration::from_secs(5), queue.recover_expired(now))
            .await
            .unwrap_or_else(|_| panic!("expiry waited on {sql}"))
            .unwrap();
        let unchanged: bool = sqlx::query_scalar(
            "SELECT status='running' AND result IS NULL AND finished_at IS NULL
               AND NOT EXISTS(SELECT FROM budget_reservations
                  WHERE (run_id=c.run_id OR capture_command_id=c.id OR design_generation_job_id IN
                    (SELECT id FROM design_generation_jobs WHERE command_id=c.id))
                    AND status<>'active')
             FROM worker_commands c WHERE id=$1",
        )
        .bind(command)
        .fetch_one(editor.as_mut())
        .await
        .unwrap();
        assert!(unchanged, "partial expiry under {sql}");
        editor.rollback().await.unwrap();
    }
}

/// Installs a test-only trigger that pauses any update changing a reservation's expiry on an
/// advisory lock. Returns the generated cluster-unique lock key used by the trigger. Callers hold
/// that advisory lock in a control session to deterministically pause an authorization after it
/// has locked/extended its reservation, then release it after a competing admission blocks.
pub async fn install_reservation_expiry_pause_trigger(pool: &PgPool) -> Result<i64, sqlx::Error> {
    let bytes = Uuid::now_v7().into_bytes();
    let key = i64::from_be_bytes(bytes[..8].try_into().expect("8 bytes"));
    let function_sql = format!(
        "CREATE OR REPLACE FUNCTION atrium_test_pause_reservation_expiry() RETURNS trigger \
         AS $fn$ BEGIN PERFORM pg_advisory_xact_lock({key}); RETURN NEW; END; $fn$ \
         LANGUAGE plpgsql"
    );
    sqlx::query(sqlx::AssertSqlSafe(function_sql))
        .execute(pool)
        .await?;
    sqlx::query(
        "DROP TRIGGER IF EXISTS atrium_test_pause_reservation_expiry ON budget_reservations",
    )
    .execute(pool)
    .await?;
    sqlx::query(
        "CREATE TRIGGER atrium_test_pause_reservation_expiry \
         BEFORE UPDATE ON budget_reservations \
         FOR EACH ROW \
         WHEN (NEW.expires_at IS DISTINCT FROM OLD.expires_at) \
         EXECUTE FUNCTION atrium_test_pause_reservation_expiry()",
    )
    .execute(pool)
    .await?;
    Ok(key)
}

/// Installs a test-only trigger that pauses any update consuming an active reservation on an
/// advisory lock. Returns the generated cluster-unique lock key used by the trigger. Callers hold
/// that advisory lock in a control session to deterministically pause settlement after it has
/// taken its serialization lock and recorded spend but before the consuming update commits, then
/// release it after a competing admission blocks.
pub async fn install_reservation_consumption_pause_trigger(
    pool: &PgPool,
) -> Result<i64, sqlx::Error> {
    let bytes = Uuid::now_v7().into_bytes();
    let key = i64::from_be_bytes(bytes[..8].try_into().expect("8 bytes"));
    let function_sql = format!(
        "CREATE OR REPLACE FUNCTION atrium_test_pause_reservation_consumption() RETURNS trigger \
         AS $fn$ BEGIN PERFORM pg_advisory_xact_lock({key}); RETURN NEW; END; $fn$ \
         LANGUAGE plpgsql"
    );
    sqlx::query(sqlx::AssertSqlSafe(function_sql))
        .execute(pool)
        .await?;
    sqlx::query(
        "DROP TRIGGER IF EXISTS atrium_test_pause_reservation_consumption ON budget_reservations",
    )
    .execute(pool)
    .await?;
    sqlx::query(
        "CREATE TRIGGER atrium_test_pause_reservation_consumption \
         BEFORE UPDATE ON budget_reservations \
         FOR EACH ROW \
         WHEN (OLD.status = 'active' AND NEW.status = 'consumed') \
         EXECUTE FUNCTION atrium_test_pause_reservation_consumption()",
    )
    .execute(pool)
    .await?;
    Ok(key)
}

/// Acquires a session advisory lock on a dedicated pooled connection.
pub async fn acquire_advisory_lock(
    pool: &PgPool,
    key: i64,
) -> Result<PoolConnection<Postgres>, sqlx::Error> {
    let mut conn = pool.acquire().await?;
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(key)
        .fetch_one(conn.as_mut())
        .await?;
    Ok(conn)
}

/// Releases a previously acquired session advisory lock.
pub async fn release_advisory_lock(
    conn: &mut PoolConnection<Postgres>,
    key: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(key)
        .fetch_one(conn.as_mut())
        .await?;
    Ok(())
}

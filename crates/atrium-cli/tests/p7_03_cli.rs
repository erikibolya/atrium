//! P7-03 CLI/tooling tests: backup manifest/hash/count verification, tamper/extra/missing
//! detection, redaction/no secrets, tool-blocked exit codes, disposable-DB restore drill when
//! PostgreSQL client tools are available, and runbook/script safety checks.

#![allow(clippy::too_many_lines)]

use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use atrium_contracts::Validate;
use atrium_contracts::ids::Sha256Hash;
use atrium_contracts::ops_actions::{
    OPS_BACKUP_DUMP_FILE_NAME, OPS_BACKUP_FORMAT_VERSION, OPS_BACKUP_MANIFEST_FILE_NAME,
    OpsBackupArtifactEntry, OpsBackupCreateResult, OpsBackupFileEntry, OpsBackupManifest,
    OpsBackupVerifyResult, OpsRestoreDrillResult,
};
use atrium_server::artifacts::{ArtifactConfig, ArtifactStore, sha256_hex};
use atrium_server::ops_actions::load_backup_database_summary;
use serde_json::Value;
use sqlx::postgres::PgPoolOptions;
use sqlx::{PgPool, migrate::MigrateError};
use url::Url;
use uuid::Uuid;

const PASSWORD: &str = "TEST_P703_Cli_Password!Value";

struct TestDatabase {
    admin_url: String,
    db_name: String,
    url: String,
    pool: PgPool,
}

impl TestDatabase {
    async fn create_migrated() -> Result<Self, String> {
        let admin_url = [
            env::var("TEST_DATABASE_URL").ok(),
            env::var("DATABASE_URL").ok(),
        ]
        .into_iter()
        .flatten()
        .map(|value| value.trim().to_owned())
        .find(|value| !value.is_empty())
        .ok_or_else(|| "SKIP: no TEST_DATABASE_URL/DATABASE_URL".to_owned())?;
        let db_name = format!("atrium_p703_cli_{}", Uuid::now_v7().simple());
        let mut url = Url::parse(&admin_url).map_err(|_| "invalid database url".to_owned())?;
        url.set_path(&format!("/{db_name}"));
        let admin_pool = PgPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(Duration::from_secs(5))
            .connect(&admin_url)
            .await
            .map_err(|error| format!("connect admin failed: {error}"))?;
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "CREATE DATABASE \"{db_name}\""
        )))
        .execute(&admin_pool)
        .await
        .map_err(|error| format!("create database failed: {error}"))?;
        admin_pool.close().await;
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .acquire_timeout(Duration::from_secs(5))
            .connect(url.as_str())
            .await
            .map_err(|error| format!("connect test db failed: {error}"))?;
        atrium_server::db::migrations::run(&pool)
            .await
            .map_err(|error: MigrateError| format!("migrate failed: {error}"))?;
        Ok(Self {
            admin_url,
            db_name,
            url: url.to_string(),
            pool,
        })
    }

    fn url(&self) -> &str {
        &self.url
    }

    async fn cleanup(self) {
        self.pool.close().await;
        if let Ok(admin_pool) = PgPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(Duration::from_secs(5))
            .connect(&self.admin_url)
            .await
        {
            let drop_sql = format!("DROP DATABASE IF EXISTS \"{}\" WITH (FORCE)", self.db_name);
            let _ = sqlx::query(sqlx::AssertSqlSafe(drop_sql))
                .execute(&admin_pool)
                .await;
            admin_pool.close().await;
        }
    }
}

struct CliResult {
    status: Option<i32>,
    stdout: String,
    stderr: String,
}

impl CliResult {
    fn json(&self) -> Value {
        serde_json::from_str(&self.stdout).unwrap_or_else(|_| {
            panic!(
                "stdout is not JSON: status={:?} stdout={} stderr={}",
                self.status, self.stdout, self.stderr
            )
        })
    }
}

fn cli_binary() -> &'static str {
    env!("CARGO_BIN_EXE_atrium-cli")
}

fn run_cli(args: &[&str], envs: &[(&str, &str)]) -> CliResult {
    let mut command = Command::new(cli_binary());
    command
        .args(args)
        .env_remove("ATRIUM_TOKEN")
        .env_remove("ATRIUM_TOKEN_FILE")
        .env_remove("ATRIUM_SERVER_URL")
        .env_remove("ATRIUM_PASSWORD")
        .env_remove("ATRIUM_BOOTSTRAP_PASSWORD")
        .env_remove("DATABASE_URL")
        .env_remove("TEST_DATABASE_URL")
        .env_remove("ATRIUM_ARTIFACT_ROOT")
        .env_remove("ATRIUM_BACKUP_ROOT")
        .env_remove("ATRIUM_PG_DUMP")
        .env_remove("ATRIUM_PG_RESTORE")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (name, value) in envs {
        command.env(name, value);
    }
    let Output {
        status,
        stdout,
        stderr,
    } = command.output().expect("run atrium-cli");
    CliResult {
        status: status.code(),
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
    }
}

fn sha256_prefixed(bytes: &[u8]) -> Sha256Hash {
    let hex = sha256_hex(bytes);
    Sha256Hash::parse(&format!("sha256:{hex}")).expect("hash")
}

struct BackupFixture {
    backup_dir: PathBuf,
    blob_key: String,
    blob_hex: String,
    dump_bytes: Vec<u8>,
    manifest: OpsBackupManifest,
}

async fn seed_backup_fixture(db: &TestDatabase, label: &str) -> BackupFixture {
    let account_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name, global_role, status) \
         VALUES ($1, $2, 'P703 Backup User', 'owner', 'active')",
    )
    .bind(account_id)
    .bind(format!("p703-{label}@example.test"))
    .execute(&db.pool)
    .await
    .expect("account");
    let project_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, default_branch, created_by) \
         VALUES ($1, $2, $3, 'dev', $4)",
    )
    .bind(project_id)
    .bind(format!("P703 {label}"))
    .bind(format!("p703-{label}"))
    .bind(account_id)
    .execute(&db.pool)
    .await
    .expect("project");
    let backing_root = env::temp_dir().join(format!("atrium-p703-source-{}", Uuid::now_v7()));
    let store = ArtifactStore::new(ArtifactConfig::new(backing_root.clone(), 1024 * 1024));
    let blob_bytes = format!("p703 cli artifact payload {label}").into_bytes();
    let blob_hex = sha256_hex(&blob_bytes);
    let storage_key = store
        .store_blob(&blob_hex, &blob_bytes)
        .expect("store source blob");
    let artifact_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO artifacts (id, project_id, filename, mime, size_bytes, sha256, \
         storage_key, kind, created_at, source) \
         VALUES ($1, $2, 'p703.txt', 'text/plain', $3, 'sha256:' || $4, $5, 'log', now(), 'upload')",
    )
    .bind(artifact_id)
    .bind(project_id)
    .bind(i64::try_from(blob_bytes.len()).unwrap_or(0))
    .bind(&blob_hex)
    .bind(&storage_key)
    .execute(&db.pool)
    .await
    .expect("artifact");
    let backup_dir = env::temp_dir().join(format!("atrium-p703-backup-{}", Uuid::now_v7()));
    let artifact_dest = backup_dir.join("artifacts").join(&storage_key);
    std::fs::create_dir_all(artifact_dest.parent().expect("parent")).expect("mk dirs");
    std::fs::write(&artifact_dest, &blob_bytes).expect("write backup blob");
    let dump_bytes = format!("TEST-P703-DUMP-{label}").into_bytes();
    std::fs::write(backup_dir.join(OPS_BACKUP_DUMP_FILE_NAME), &dump_bytes).expect("write dump");
    let database = load_backup_database_summary(&db.pool)
        .await
        .expect("summary");
    let manifest = OpsBackupManifest {
        format_version: OPS_BACKUP_FORMAT_VERSION,
        created_at: atrium_contracts::time::Timestamp::parse("2026-12-16T10:00:00.000Z")
            .expect("ts"),
        database,
        dump: OpsBackupFileEntry {
            file: OPS_BACKUP_DUMP_FILE_NAME.to_owned(),
            sha256: sha256_prefixed(&dump_bytes),
            size_bytes: u64::try_from(dump_bytes.len()).unwrap_or(0),
        },
        artifacts: vec![OpsBackupArtifactEntry {
            storage_key: storage_key.clone(),
            sha256: sha256_prefixed(&blob_bytes),
            size_bytes: u64::try_from(blob_bytes.len()).unwrap_or(0),
        }],
    };
    manifest.validate().expect("manifest valid");
    write_manifest(&backup_dir, &manifest);
    let _ = std::fs::remove_dir_all(&backing_root);
    BackupFixture {
        backup_dir,
        blob_key: storage_key,
        blob_hex,
        dump_bytes,
        manifest,
    }
}

fn write_manifest(backup_dir: &Path, manifest: &OpsBackupManifest) {
    let mut bytes = serde_json::to_vec_pretty(manifest).expect("manifest json");
    bytes.push(b'\n');
    std::fs::write(backup_dir.join(OPS_BACKUP_MANIFEST_FILE_NAME), bytes).expect("write manifest");
}

fn pg_tool_available(tool: &str, env_var: &str) -> Option<String> {
    let configured = env::var(env_var)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    let candidate = configured.unwrap_or_else(|| tool.to_owned());
    let output = Command::new(&candidate).arg("--version").output().ok()?;
    output.status.success().then_some(candidate)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cli_backup_verify_manifest_hashes_counts_tamper_and_redaction() {
    let db = match TestDatabase::create_migrated().await {
        Ok(db) => db,
        Err(message) if message.starts_with("SKIP") => {
            eprintln!("{message}");
            return;
        }
        Err(error) => panic!("test db: {error}"),
    };
    let fixture = seed_backup_fixture(&db, "verify").await;
    let backup_dir = fixture.backup_dir.to_string_lossy().into_owned();
    let db_env = [("TEST_P703_DB_URL", db.url())];

    // Valid backup + source DB verification.
    let valid = run_cli(
        &[
            "--json",
            "ops",
            "backup",
            "verify",
            "--backup-dir",
            &backup_dir,
            "--database-url-env",
            "TEST_P703_DB_URL",
        ],
        &db_env,
    );
    assert_eq!(
        valid.status,
        Some(0),
        "stdout={} stderr={}",
        valid.stdout,
        valid.stderr
    );
    let report: OpsBackupVerifyResult =
        serde_json::from_value(valid.json()).expect("verify result");
    assert!(report.valid);
    assert!(report.manifest_valid);
    assert!(report.dump.present && report.dump.size_ok && report.dump.sha256_ok);
    assert_eq!(report.artifacts.expected, 1);
    assert_eq!(report.artifacts.verified, 1);
    assert_eq!(report.artifacts.missing, 0);
    assert_eq!(report.artifacts.corrupt, 0);
    assert_eq!(report.artifacts.extra, 0);
    assert!(report.database.checked);
    assert!(report.database.table_counts_match);
    assert!(report.database.metadata_digest_matches);
    assert!(report.database.artifacts_healthy);
    assert!(report.issues.is_empty(), "issues: {:?}", report.issues);
    assert!(!valid.stdout.contains("postgres://"));
    assert!(!valid.stderr.contains("postgres://"));
    assert!(!valid.stdout.contains(&backup_dir));
    assert!(!valid.stdout.contains(&fixture.blob_hex));

    // Without a DB URL, artifact/manifest verification still passes with database.checked=false.
    let no_db = run_cli(
        &[
            "--json",
            "ops",
            "backup",
            "verify",
            "--backup-dir",
            &backup_dir,
        ],
        &[],
    );
    assert_eq!(no_db.status, Some(0), "{}", no_db.stderr);
    let report: OpsBackupVerifyResult = serde_json::from_value(no_db.json()).expect("no db report");
    assert!(report.valid);
    assert!(!report.database.checked);
    assert!(report.database.verification.is_none());

    let blob_path = fixture.backup_dir.join("artifacts").join(&fixture.blob_key);
    let original_blob = std::fs::read(&blob_path).expect("blob bytes");
    let dump_path = fixture.backup_dir.join(OPS_BACKUP_DUMP_FILE_NAME);
    let manifest_path = fixture.backup_dir.join(OPS_BACKUP_MANIFEST_FILE_NAME);

    // Corrupt artifact -> exit 6 artifact_corrupt.
    let mut corrupted = original_blob.clone();
    corrupted[0] ^= 0x33;
    std::fs::write(&blob_path, &corrupted).expect("corrupt blob");
    let result = run_cli(
        &[
            "--json",
            "ops",
            "backup",
            "verify",
            "--backup-dir",
            &backup_dir,
            "--database-url-env",
            "TEST_P703_DB_URL",
        ],
        &db_env,
    );
    assert_eq!(
        result.status,
        Some(6),
        "stdout={} stderr={}",
        result.stdout,
        result.stderr
    );
    let report: OpsBackupVerifyResult = serde_json::from_value(result.json()).expect("corrupt");
    assert!(!report.valid);
    assert_eq!(report.artifacts.corrupt, 1);
    assert!(
        report
            .issues
            .iter()
            .any(|issue| issue == "artifact_corrupt")
    );
    assert!(!result.stdout.contains(&backup_dir));
    std::fs::write(&blob_path, &original_blob).expect("restore blob");

    // Missing artifact -> missing=1.
    std::fs::remove_file(&blob_path).expect("remove blob");
    let result = run_cli(
        &[
            "--json",
            "ops",
            "backup",
            "verify",
            "--backup-dir",
            &backup_dir,
        ],
        &[],
    );
    assert_eq!(result.status, Some(6));
    let report: OpsBackupVerifyResult = serde_json::from_value(result.json()).expect("missing");
    assert_eq!(report.artifacts.missing, 1);
    assert!(
        report
            .issues
            .iter()
            .any(|issue| issue == "artifact_missing")
    );
    std::fs::write(&blob_path, &original_blob).expect("restore blob");

    // Extra file under artifact root -> extra=1.
    let extra_key = format!("sha256/ff/ee/{}", "ff".repeat(31) + "ee");
    let extra_path = fixture.backup_dir.join("artifacts").join(&extra_key);
    std::fs::create_dir_all(extra_path.parent().unwrap()).unwrap();
    std::fs::write(&extra_path, b"extra").expect("extra file");
    let result = run_cli(
        &[
            "--json",
            "ops",
            "backup",
            "verify",
            "--backup-dir",
            &backup_dir,
        ],
        &[],
    );
    assert_eq!(result.status, Some(6));
    let report: OpsBackupVerifyResult = serde_json::from_value(result.json()).expect("extra");
    assert_eq!(report.artifacts.extra, 1);
    assert!(report.issues.iter().any(|issue| issue == "artifact_extra"));
    std::fs::remove_file(&extra_path).expect("remove extra");

    // Corrupt dump -> dump hash mismatch.
    let original_dump = std::fs::read(&dump_path).expect("dump");
    let mut bad_dump = original_dump.clone();
    bad_dump[0] ^= 0x11;
    std::fs::write(&dump_path, &bad_dump).expect("corrupt dump");
    let result = run_cli(
        &[
            "--json",
            "ops",
            "backup",
            "verify",
            "--backup-dir",
            &backup_dir,
        ],
        &[],
    );
    assert_eq!(result.status, Some(6));
    let report: OpsBackupVerifyResult = serde_json::from_value(result.json()).expect("dump");
    assert!(report.dump.present && report.dump.size_ok && !report.dump.sha256_ok);
    assert!(
        report
            .issues
            .iter()
            .any(|issue| issue == "dump_sha256_mismatch")
    );
    std::fs::write(&dump_path, &original_dump).expect("restore dump");

    // Manifest with unknown field / path traversal -> manifest_invalid exit 6.
    std::fs::write(
        &manifest_path,
        br#"{"format_version":1,"host_path":"/etc/shadow"}"#,
    )
    .expect("bad manifest");
    let result = run_cli(
        &[
            "--json",
            "ops",
            "backup",
            "verify",
            "--backup-dir",
            &backup_dir,
        ],
        &[],
    );
    assert_eq!(result.status, Some(6));
    let report: OpsBackupVerifyResult = serde_json::from_value(result.json()).expect("manifest");
    assert!(!report.manifest_valid);
    assert!(
        report
            .issues
            .iter()
            .any(|issue| issue == "manifest_invalid")
    );
    write_manifest(&fixture.backup_dir, &fixture.manifest);

    // DB count mismatch after manifest snapshot -> table_count_mismatch:accounts.
    let late_account = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name, global_role, status) \
         VALUES ($1, 'p703-late@example.test', 'Late User', 'member', 'active')",
    )
    .bind(late_account)
    .execute(&db.pool)
    .await
    .expect("late account");
    let result = run_cli(
        &[
            "--json",
            "ops",
            "backup",
            "verify",
            "--backup-dir",
            &backup_dir,
            "--database-url-env",
            "TEST_P703_DB_URL",
        ],
        &db_env,
    );
    assert_eq!(result.status, Some(6));
    let report: OpsBackupVerifyResult = serde_json::from_value(result.json()).expect("counts");
    assert!(report.database.checked);
    assert!(!report.database.table_counts_match);
    assert!(
        report
            .issues
            .iter()
            .any(|issue| issue == "table_count_mismatch:accounts")
    );
    sqlx::query("DELETE FROM accounts WHERE id = $1")
        .bind(late_account)
        .execute(&db.pool)
        .await
        .expect("cleanup late account");

    // DB digest mismatch: tamper artifact metadata sha256.
    let artifact_id: Uuid = sqlx::query_scalar("SELECT id FROM artifacts LIMIT 1")
        .fetch_one(&db.pool)
        .await
        .expect("artifact id");
    let original_sha: String = sqlx::query_scalar("SELECT sha256 FROM artifacts WHERE id = $1")
        .bind(artifact_id)
        .fetch_one(&db.pool)
        .await
        .expect("sha");
    sqlx::query("UPDATE artifacts SET sha256 = $2 WHERE id = $1")
        .bind(artifact_id)
        .bind(format!("sha256:{}", "ab".repeat(32)))
        .execute(&db.pool)
        .await
        .expect("tamper sha");
    let result = run_cli(
        &[
            "--json",
            "ops",
            "backup",
            "verify",
            "--backup-dir",
            &backup_dir,
            "--database-url-env",
            "TEST_P703_DB_URL",
        ],
        &db_env,
    );
    assert_eq!(result.status, Some(6));
    let report: OpsBackupVerifyResult = serde_json::from_value(result.json()).expect("digest");
    assert!(!report.database.metadata_digest_matches);
    assert!(
        report
            .issues
            .iter()
            .any(|issue| issue == "metadata_digest_mismatch")
    );
    sqlx::query("UPDATE artifacts SET sha256 = $2 WHERE id = $1")
        .bind(artifact_id)
        .bind(original_sha)
        .execute(&db.pool)
        .await
        .expect("restore sha");

    // Secrets never appear in output/errors; argv URL flags are rejected.
    let secret_url = "postgres://user:TEST_P703_FAKE_SECRET@127.0.0.1:1/nope";
    let failed_conn = run_cli(
        &[
            "--json",
            "ops",
            "backup",
            "verify",
            "--backup-dir",
            &backup_dir,
            "--database-url-env",
            "TEST_P703_URL",
        ],
        &[("TEST_P703_URL", secret_url)],
    );
    assert_eq!(failed_conn.status, Some(6), "stderr={}", failed_conn.stderr);
    assert!(!failed_conn.stdout.contains("TEST_P703_FAKE_SECRET"));
    assert!(!failed_conn.stderr.contains("TEST_P703_FAKE_SECRET"));
    assert!(!failed_conn.stdout.contains(secret_url));
    let argv_secret = run_cli(
        &[
            "ops",
            "backup",
            "verify",
            "--backup-dir",
            &backup_dir,
            "--database-url",
            secret_url,
        ],
        &[],
    );
    assert_eq!(argv_secret.status, Some(2));
    assert!(!argv_secret.stderr.contains("TEST_P703_FAKE_SECRET"));
    assert!(
        argv_secret
            .stderr
            .contains("never accepted on the command line")
    );
    let missing_env = run_cli(
        &[
            "ops",
            "backup",
            "verify",
            "--backup-dir",
            &backup_dir,
            "--database-url-env",
            "TEST_P703_UNSET_ENV",
        ],
        &[],
    );
    assert_eq!(missing_env.status, Some(3));
    assert!(missing_env.stderr.contains("TEST_P703_UNSET_ENV"));
    assert!(!missing_env.stderr.contains("TEST_P703_UNSET_ENV="));

    // restore-drill with a missing tool exits 7 and cleans up its disposable DB entirely.
    let blocked_drill = run_restore_drill(
        &db,
        &[
            "ops",
            "backup",
            "restore-drill",
            "--backup-dir",
            &backup_dir,
            "--admin-database-url-env",
            "TEST_P703_DB_URL",
            "--pg-restore-tool",
            "definitely-not-a-real-pg-restore-binary-p703",
        ],
        &db_env,
    )
    .await;
    assert_eq!(
        blocked_drill.status,
        Some(7),
        "stdout={} stderr={}",
        blocked_drill.stdout,
        blocked_drill.stderr
    );
    assert!(blocked_drill.stderr.contains("pg_restore is not available"));
    assert!(!blocked_drill.stderr.contains("postgres://"));

    let _ = fixture.dump_bytes;
    let _ = std::fs::remove_dir_all(&fixture.backup_dir);
    db.cleanup().await;
}

async fn drill_databases(pool: &PgPool) -> Vec<i64> {
    sqlx::query_scalar(
        "SELECT oid::bigint FROM pg_database
         WHERE starts_with(datname::text, 'atrium_restore_drill_') ORDER BY oid",
    )
    .fetch_all(pool)
    .await
    .expect("list drill databases")
}

async fn run_restore_drill(db: &TestDatabase, args: &[&str], envs: &[(&str, &str)]) -> CliResult {
    // pg_database spans the whole cluster. Lock on the common admin database:
    // advisory locks on the two private fixture databases would never contend.
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&db.admin_url)
        .await
        .expect("connect to shared test admin database");
    let mut guard = admin.begin().await.expect("begin drill inventory check");
    sqlx::query("SET LOCAL lock_timeout = '60s'")
        .execute(&mut *guard)
        .await
        .unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('atrium:test:restore-drill',0))")
        .execute(&mut *guard)
        .await
        .expect("lock restore-drill inventory");
    let before = drill_databases(&db.pool).await;
    assert_drill_is_exclusive(db).await;
    let result = run_cli(args, envs);
    assert_eq!(drill_databases(&db.pool).await, before);
    guard.commit().await.expect("release restore-drill lock");
    admin.close().await;
    result
}

// A second test process using the same admin database must not be able to
// start its drill between the two observations, even with its own fixture DB.
async fn assert_drill_is_exclusive(db: &TestDatabase) {
    let other = PgPoolOptions::new()
        .max_connections(1)
        .connect(&db.admin_url)
        .await
        .expect("second admin connection");
    let available: bool = sqlx::query_scalar(
        "SELECT pg_try_advisory_xact_lock(hashtextextended('atrium:test:restore-drill',0))",
    )
    .fetch_one(&other)
    .await
    .expect("probe concurrent drill");
    other.close().await;
    assert!(
        !available,
        "concurrent drill could change the cleanup inventory"
    );
}

#[test]
fn required_restore_drill_rejects_missing_clients_before_database_setup() {
    for key in ["ATRIUM_PG_DUMP", "ATRIUM_PG_RESTORE"] {
        let output = Command::new(env::current_exe().unwrap())
            .args([
                "--exact",
                "cli_backup_create_blocked_and_restore_drill_when_pg_tools_available",
            ])
            .env_remove("TEST_DATABASE_URL")
            .env_remove("DATABASE_URL")
            .env("ATRIUM_REQUIRE_PG_TOOLS", "1")
            .env(key, env::temp_dir().join(Uuid::now_v7().to_string()))
            .output()
            .unwrap();
        let log = String::from_utf8_lossy(&output.stdout);
        assert!(!output.status.success() && log.contains(key), "{log}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cli_backup_create_blocked_and_restore_drill_when_pg_tools_available() {
    let required = env::var("ATRIUM_REQUIRE_PG_TOOLS").as_deref() == Ok("1");
    let pg_dump = pg_tool_available("pg_dump", "ATRIUM_PG_DUMP");
    let pg_restore = pg_tool_available("pg_restore", "ATRIUM_PG_RESTORE");
    if required {
        let missing: Vec<_> = [
            ("ATRIUM_PG_DUMP", &pg_dump),
            ("ATRIUM_PG_RESTORE", &pg_restore),
        ]
        .into_iter()
        .filter_map(|(key, tool)| tool.is_none().then_some(key))
        .collect();
        assert!(
            missing.is_empty(),
            "Required clients unavailable: {missing:?}"
        );
    }
    let db = match TestDatabase::create_migrated().await {
        Ok(db) => db,
        Err(message) if !required && message.starts_with("SKIP") => {
            eprintln!("{message}");
            return;
        }
        Err(error) => panic!("test db: {error}"),
    };
    // Seed a source artifact root and metadata row.
    let account_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name, global_role, status) \
         VALUES ($1, 'p703-create@example.test', 'P703 Create', 'owner', 'active')",
    )
    .bind(account_id)
    .execute(&db.pool)
    .await
    .expect("account");
    let project_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, default_branch, created_by) \
         VALUES ($1, 'P703 Create', 'p703-create', 'dev', $2)",
    )
    .bind(project_id)
    .bind(account_id)
    .execute(&db.pool)
    .await
    .expect("project");
    let source_root = env::temp_dir().join(format!("atrium-p703-create-root-{}", Uuid::now_v7()));
    let store = ArtifactStore::new(ArtifactConfig::new(source_root.clone(), 1024 * 1024));
    let bytes = b"p703 create artifact payload";
    let hex = sha256_hex(bytes);
    let storage_key = store.store_blob(&hex, bytes).expect("store blob");
    let artifact_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO artifacts (id, project_id, filename, mime, size_bytes, sha256, \
         storage_key, kind, created_at, source) \
         VALUES ($1, $2, 'create.txt', 'text/plain', $3, 'sha256:' || $4, $5, 'log', now(), 'upload')",
    )
    .bind(artifact_id)
    .bind(project_id)
    .bind(i64::try_from(bytes.len()).unwrap_or(0))
    .bind(&hex)
    .bind(&storage_key)
    .execute(&db.pool)
    .await
    .expect("artifact");
    let db_env = [("TEST_P703_DB_URL", db.url())];

    // Missing pg_dump fails honestly with exit 7 and leaves no backup directory.
    let blocked_dir = env::temp_dir().join(format!("atrium-p703-blocked-{}", Uuid::now_v7()));
    let blocked = run_cli(
        &[
            "ops",
            "backup",
            "create",
            "--backup-dir",
            &blocked_dir.to_string_lossy(),
            "--artifact-root",
            &source_root.to_string_lossy(),
            "--database-url-env",
            "TEST_P703_DB_URL",
            "--pg-dump-tool",
            "definitely-not-a-real-pg-dump-binary-p703",
        ],
        &db_env,
    );
    assert_eq!(
        blocked.status,
        Some(7),
        "stdout={} stderr={}",
        blocked.stdout,
        blocked.stderr
    );
    assert!(blocked.stderr.contains("pg_dump is not available"));
    assert!(!blocked.stderr.contains("postgres://"));
    assert!(
        !blocked_dir.exists(),
        "failed create must clean the new backup dir"
    );

    let (Some(pg_dump), Some(pg_restore)) = (pg_dump, pg_restore) else {
        eprintln!(
            "BLOCKED (honest): pg_dump/pg_restore client tools are unavailable in PATH; \
             live backup create + restore drill execution skipped. Tool-blocked exit 7, \
             manifest/artifact/DB verification and cleanup paths are covered above."
        );
        let _ = std::fs::remove_dir_all(&source_root);
        db.cleanup().await;
        return;
    };

    // Real create + verify + restore drill into a disposable database when tools exist.
    let backup_dir = env::temp_dir().join(format!("atrium-p703-created-{}", Uuid::now_v7()));
    let created = run_cli(
        &[
            "--json",
            "ops",
            "backup",
            "create",
            "--backup-dir",
            &backup_dir.to_string_lossy(),
            "--artifact-root",
            &source_root.to_string_lossy(),
            "--database-url-env",
            "TEST_P703_DB_URL",
            "--pg-dump-tool",
            &pg_dump,
        ],
        &db_env,
    );
    assert_eq!(
        created.status,
        Some(0),
        "stdout={} stderr={}",
        created.stdout,
        created.stderr
    );
    let create_result: OpsBackupCreateResult =
        serde_json::from_value(created.json()).expect("create result");
    assert_eq!(create_result.artifacts_copied, 1);
    assert_eq!(create_result.database.total_artifacts, 1);
    assert!(backup_dir.join(OPS_BACKUP_MANIFEST_FILE_NAME).is_file());
    assert!(backup_dir.join(OPS_BACKUP_DUMP_FILE_NAME).is_file());

    let verified = run_cli(
        &[
            "--json",
            "ops",
            "backup",
            "verify",
            "--backup-dir",
            &backup_dir.to_string_lossy(),
            "--database-url-env",
            "TEST_P703_DB_URL",
        ],
        &db_env,
    );
    assert_eq!(
        verified.status,
        Some(0),
        "stdout={} stderr={}",
        verified.stdout,
        verified.stderr
    );
    let verify_result: OpsBackupVerifyResult =
        serde_json::from_value(verified.json()).expect("verify result");
    assert!(verify_result.valid && verify_result.database.artifacts_healthy);
    assert_eq!(verify_result.artifacts.verified, 1);

    let drilled = run_restore_drill(
        &db,
        &[
            "--json",
            "ops",
            "backup",
            "restore-drill",
            "--backup-dir",
            &backup_dir.to_string_lossy(),
            "--admin-database-url-env",
            "TEST_P703_DB_URL",
            "--pg-restore-tool",
            &pg_restore,
        ],
        &db_env,
    )
    .await;
    assert_eq!(
        drilled.status,
        Some(0),
        "stdout={} stderr={}",
        drilled.stdout,
        drilled.stderr
    );
    let drill_result: OpsRestoreDrillResult =
        serde_json::from_value(drilled.json()).expect("drill result");
    assert!(drill_result.completed, "issues: {:?}", drill_result.issues);
    assert!(drill_result.restored_clean_database);
    assert!(drill_result.table_counts_match);
    assert!(drill_result.metadata_digest_matches);
    assert!(drill_result.cleanup_completed);
    assert_eq!(drill_result.artifacts_copied, 1);
    let verification = drill_result.verification.expect("verification");
    assert!(verification.healthy);
    assert_eq!(verification.verified_blobs, 1);
    assert_eq!(verification.missing_blobs, 0);
    assert_eq!(verification.hash_mismatches, 0);
    assert!(!drilled.stdout.contains("postgres://"));
    assert!(
        !drilled
            .stdout
            .contains(&backup_dir.to_string_lossy().to_string())
    );
    assert!(!drilled.stderr.contains("postgres://"));

    let _ = std::fs::remove_dir_all(&backup_dir);
    let _ = std::fs::remove_dir_all(&source_root);
    db.cleanup().await;
    let _ = PASSWORD;
}

#[test]
fn backup_runbook_deploy_templates_and_handoff_are_safe_and_complete() {
    let runbook = include_str!("../../../docs/runbooks/backup-restore.md");
    let handoff = include_str!("../../../docs/runbooks/p7-03-actions-handoff.md");
    let deploy_readme = include_str!("../../../deploy/backup/README.md");
    let env_example = include_str!("../../../deploy/backup/atrium-backup.env.example");
    let backup_script = include_str!("../../../deploy/backup/backup.sh");
    let drill_script = include_str!("../../../deploy/backup/restore-drill.sh");
    let checklist = include_str!("../../../deploy/backup/restore-live-checklist.md");

    for needle in [
        "pg_dump",
        "pg_restore",
        "ATRIUM_ARTIFACT_ROOT",
        "manifest.json",
        "sha256",
        "verify_backup",
        "backup_metadata_digest",
        "encrypted",
        "0700",
        "retention",
        "deploy drain",
        "owner approval",
        "restore drill",
        "clean disposable PostgreSQL database",
        "never commit",
        "agentatrium-db",
        "Idempotency-Key",
        "ops:action",
        "atrium-cli ops backup verify",
        "atrium-cli ops backup restore-drill",
        "umask 077",
        "--database-url-env",
        "--admin-database-url-env",
        "artifact.cleanup",
    ] {
        assert!(runbook.contains(needle), "runbook missing {needle}");
    }
    for needle in [
        "ops:action",
        "ops.action_performed",
        "ops.worker_revoked",
        "ops.run_recovered",
        "ops.backup_verified",
        "Idempotency-Key",
        "ReasonedActionDialog",
        "revoked_current_session",
        "active_lease",
    ] {
        assert!(handoff.contains(needle), "handoff missing {needle}");
    }
    for needle in [
        "pg_dump",
        "pg_restore",
        "secret material",
        "backup.sh",
        "restore-drill.sh",
        "restore-live-checklist.md",
        "agentatrium-db",
        "umask 077",
        "ATRIUM_PG_DUMP",
        "ATRIUM_PG_RESTORE",
    ] {
        assert!(
            deploy_readme.contains(needle),
            "deploy README missing {needle}"
        );
    }
    for needle in [
        "umask 077",
        "ops backup create",
        "ops backup verify",
        "ops backup restore-drill",
        "--database-url-env",
        "--admin-database-url-env",
        "ATRIUM_BACKUP_ROOT",
        "ATRIUM_RESTORE_DRILL_CONFIRM",
        "disposable-only",
    ] {
        assert!(
            backup_script.contains(needle) || drill_script.contains(needle),
            "scripts missing {needle}"
        );
    }
    assert!(backup_script.contains("umask 077"));
    assert!(drill_script.contains("umask 077"));
    assert!(drill_script.contains("ATRIUM_RESTORE_DRILL_CONFIRM"));
    assert!(!backup_script.contains("docker "));
    assert!(!drill_script.contains("docker "));
    assert!(!backup_script.contains("--password"));
    assert!(!drill_script.contains("--password"));
    assert!(!backup_script.contains("--database-url="));
    assert!(!drill_script.contains("--admin-database-url="));
    for doc in [
        runbook,
        handoff,
        deploy_readme,
        env_example,
        backup_script,
        drill_script,
        checklist,
    ] {
        assert!(
            !doc.contains("atr_pat_TEST"),
            "doc contains fake PAT token literal"
        );
        assert!(
            !doc.contains("atr_agt_TEST"),
            "doc contains fake agent token literal"
        );
        assert!(!doc.contains("BEGIN PRIVATE KEY"));
        assert!(!doc.contains("C:\\Users\\"));
        assert!(!doc.contains("D:\\dev\\"));
        assert!(!doc.contains("/mnt/d/"));
    }
    for needle in [
        "Owner approval",
        "Deploy drain sequence",
        "rollback backup",
        "clean",
        "verify_backup",
        "agentatrium-db",
        "owner approval",
    ] {
        assert!(checklist.contains(needle), "checklist missing {needle}");
    }
    assert!(env_example.contains("CHANGE_ME"));
    assert!(!env_example.contains("atr_pat_"));
    assert!(!env_example.contains("postgres://atrium:atrium@"));
}

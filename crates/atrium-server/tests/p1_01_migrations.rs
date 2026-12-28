//! P1-01 real-PostgreSQL migration, constraint and fixture tests.
//!
//! These tests require PostgreSQL 17 via `TEST_DATABASE_URL` or `DATABASE_URL`. When neither is
//! set they print a skip message and return; they never simulate or mock SQL.

mod support;

use std::collections::{BTreeMap, BTreeSet};

use atrium_server::db::migrations;
use sqlx::postgres::PgPoolOptions;
use sqlx::{PgPool, Row};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use support::db::{empty_test_db_or_skip, migrated_test_db_or_skip};

fn new_id() -> Uuid {
    Uuid::now_v7()
}

async fn insert_account(pool: &PgPool, email: &str) -> Uuid {
    let id = new_id();
    sqlx::query("INSERT INTO accounts (id, email, display_name) VALUES ($1, $2, 'Test User')")
        .bind(id)
        .bind(email)
        .execute(pool)
        .await
        .expect("insert account");
    id
}

async fn insert_owner(pool: &PgPool, email: &str) -> Uuid {
    let id = new_id();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name, global_role)
         VALUES ($1, $2, 'Test Owner', 'owner')",
    )
    .bind(id)
    .bind(email)
    .execute(pool)
    .await
    .expect("insert owner");
    id
}

async fn insert_project(pool: &PgPool, created_by: Uuid, slug: &str) -> Uuid {
    let id = new_id();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, created_by) VALUES ($1, 'Test Project', $2, $3)",
    )
    .bind(id)
    .bind(slug)
    .bind(created_by)
    .execute(pool)
    .await
    .expect("insert project");
    id
}

async fn insert_session(pool: &PgPool, account_id: Uuid, token_hash: &str) -> Uuid {
    let id = new_id();
    let expires_at = OffsetDateTime::now_utc() + Duration::hours(1);
    sqlx::query(
        "INSERT INTO sessions (id, account_id, token_hash, csrf_token_hash, expires_at)
         VALUES ($1, $2, $3, 'csrf-hash', $4)",
    )
    .bind(id)
    .bind(account_id)
    .bind(token_hash)
    .bind(expires_at)
    .execute(pool)
    .await
    .expect("insert session");
    id
}

async fn insert_pat(pool: &PgPool, account_id: Uuid, token_hash: &str) -> Uuid {
    let id = new_id();
    sqlx::query(
        "INSERT INTO personal_access_tokens
            (id, account_id, name, token_hash, token_prefix, scopes)
         VALUES ($1, $2, 'Test PAT', $3, 'atr_pat_TESTprefix', ARRAY['project:read'])",
    )
    .bind(id)
    .bind(account_id)
    .bind(token_hash)
    .execute(pool)
    .await
    .expect("insert personal access token");
    id
}

async fn insert_agent_token(pool: &PgPool, created_by: Uuid, token_hash: &str) -> Uuid {
    let id = new_id();
    sqlx::query(
        "INSERT INTO agent_tokens
            (id, name, token_hash, token_prefix, scopes, created_by)
         VALUES ($1, 'Test Agent Token', $2, 'atr_agt_TESTprefix',
                 ARRAY['worker:claim'], $3)",
    )
    .bind(id)
    .bind(token_hash)
    .bind(created_by)
    .execute(pool)
    .await
    .expect("insert agent token");
    id
}

fn database_error_code(error: &sqlx::Error) -> Option<String> {
    match error {
        sqlx::Error::Database(database_error) => {
            database_error.code().map(std::borrow::Cow::into_owned)
        }
        _ => None,
    }
}

fn assert_db_error<T>(result: Result<T, sqlx::Error>, expected_code: &str) {
    match result {
        Ok(_) => panic!("statement unexpectedly succeeded; expected SQLSTATE {expected_code}"),
        Err(error) => {
            let code = database_error_code(&error);
            assert_eq!(
                code.as_deref(),
                Some(expected_code),
                "unexpected database error: {error}"
            );
        }
    }
}

#[allow(clippy::too_many_lines)]
fn expected_columns() -> BTreeMap<&'static str, BTreeSet<&'static str>> {
    let mut tables = BTreeMap::new();
    tables.insert(
        "accounts",
        BTreeSet::from([
            "id",
            "email",
            "display_name",
            "password_hash",
            "global_role",
            "status",
            "created_at",
            "updated_at",
        ]),
    );
    tables.insert(
        "sessions",
        BTreeSet::from([
            "id",
            "account_id",
            "token_hash",
            "csrf_token_hash",
            "expires_at",
            "last_seen_at",
            "revoked_at",
            "ip_address",
            "user_agent",
            "created_at",
        ]),
    );
    tables.insert(
        "invites",
        BTreeSet::from([
            "id",
            "email",
            "token_hash",
            "global_role",
            "expires_at",
            "accepted_at",
            "accepted_by",
            "revoked_at",
            "created_by",
            "created_at",
            "updated_at",
        ]),
    );
    tables.insert(
        "password_resets",
        BTreeSet::from([
            "id",
            "account_id",
            "token_hash",
            "expires_at",
            "used_at",
            "revoked_at",
            "created_by",
            "requested_by",
            "created_at",
            "updated_at",
        ]),
    );
    tables.insert(
        "projects",
        BTreeSet::from([
            "id",
            "name",
            "slug",
            "description",
            "status",
            "archived_at",
            "default_branch",
            "repository_url",
            "verify_command",
            "review_policy",
            "settings",
            "created_by",
            "created_at",
            "updated_at",
            // Added additively by forward migration 0019_lifecycle.sql (soft-delete lifecycle).
            "deleted_at",
            // Added additively by forward migration 0031_permanent_delete_lifecycle.sql (P9-08).
            "permanently_deleted_at",
            // 0099_project_revisions.sql: optimistic concurrency for project lifecycle changes.
            "revision",
        ]),
    );
    tables.insert(
        "personal_access_tokens",
        BTreeSet::from([
            "id",
            "account_id",
            "name",
            "token_hash",
            "token_prefix",
            "scopes",
            "read_only",
            "expires_at",
            "last_used_at",
            "revoked_at",
            "created_at",
            "updated_at",
        ]),
    );
    tables.insert(
        "personal_access_token_projects",
        BTreeSet::from(["token_id", "project_id", "created_at"]),
    );
    tables.insert(
        "agent_tokens",
        BTreeSet::from([
            "id",
            "name",
            "token_hash",
            "token_prefix",
            "scopes",
            "expires_at",
            "last_used_at",
            "revoked_at",
            "created_by",
            "created_at",
            "updated_at",
            // Added additively by forward migration 0004_worker_protocol.sql (P2-02).
            "worker_id",
        ]),
    );
    tables.insert(
        "agent_token_projects",
        BTreeSet::from(["token_id", "project_id", "created_at"]),
    );
    tables.insert(
        "project_memberships",
        BTreeSet::from([
            "project_id",
            "account_id",
            "role",
            "task_approver_id",
            "created_by",
            "created_at",
            "updated_at",
        ]),
    );
    tables.insert(
        "roles",
        BTreeSet::from([
            "id",
            "project_id",
            "key",
            "name",
            "description",
            "system",
            "status",
            "created_at",
            "updated_at",
            // Added additively by forward migration 0020_teams.sql (team-scoped role authoring).
            "team_id",
            "agent_name",
            "model",
            "prompt",
            "permissions",
            // Added additively by forward migration 0033_team_runtime_capabilities.sql (P9-05).
            "required_capabilities",
        ]),
    );
    tables.insert(
        "agent_instances",
        BTreeSet::from([
            "id",
            "project_id",
            "role_id",
            "role_key",
            "name",
            "status",
            "config",
            "created_at",
            "updated_at",
            // Added additively by forward migration 0020_teams.sql (team/roster parity).
            "team_id",
            "desk_index",
            "model",
            "avatar",
            // Added additively by forward migration 0049_designer_orchestrator_singleton.sql.
            "system_managed",
        ]),
    );
    tables.insert(
        "workers",
        BTreeSet::from([
            "id",
            "worker_key",
            "name",
            "version",
            "build_commit",
            "opencode_version",
            "platform",
            "arch",
            "protocol_version",
            "capabilities",
            "toolchains",
            "capacity_slots",
            "status",
            "last_heartbeat_at",
            "registered_at",
            "updated_at",
            "revoked_at",
            // Added additively by forward migration 0004_worker_protocol.sql (P2-02).
            "stale_build",
            // Added additively by forward migration 0032_worker_capacity_control.sql (P9-05b).
            "capacity_override",
            "build_capacity_slots",
            "build_capacity_override",
            "recommended_capacity_slots",
            // Added additively by forward migration 0033_team_runtime_capabilities.sql (P9-05).
            "capability_tags",
        ]),
    );
    tables.insert(
        "audit_events",
        BTreeSet::from([
            "id",
            "seq",
            "actor_type",
            "actor_id",
            "actor_account_id",
            "actor_token_id",
            "project_id",
            "action",
            "target_type",
            "target_id",
            "outcome",
            "request_id",
            "metadata",
            "ip_address",
            "user_agent",
            "created_at",
        ]),
    );
    tables
}

type ColumnInfo = (String, String, String, Option<String>);
type ColumnMap = BTreeMap<String, BTreeMap<String, ColumnInfo>>;

async fn assert_schema_columns(pool: &PgPool) {
    let rows = sqlx::query(
        "SELECT table_name::text, column_name::text, data_type::text, udt_name::text,
                is_nullable::text, column_default
         FROM information_schema.columns
         WHERE table_schema = 'public'
         ORDER BY table_name, ordinal_position",
    )
    .fetch_all(pool)
    .await
    .expect("query information_schema.columns");

    let mut actual: ColumnMap = BTreeMap::new();
    for row in rows {
        let table: String = row.get(0);
        let column: String = row.get(1);
        let data_type: String = row.get(2);
        let udt_name: String = row.get(3);
        let is_nullable: String = row.get(4);
        let default: Option<String> = row.get(5);
        actual
            .entry(table)
            .or_default()
            .insert(column, (data_type, udt_name, is_nullable, default));
    }

    let expected = expected_columns();
    let expected_tables: BTreeSet<&str> = expected
        .keys()
        .copied()
        .chain(["_sqlx_migrations"])
        .collect();
    let actual_tables: BTreeSet<&str> = actual.keys().map(String::as_str).collect();
    // Forward migrations add runtime tables; every baseline table must still exist with its exact
    // baseline columns. Extra tables belong to later migrations and are covered by their own tests.
    for table in &expected_tables {
        assert!(
            actual_tables.contains(table),
            "baseline table {table} is missing from migrated schema"
        );
    }

    for (table, expected_columns) in &expected {
        let columns = actual.get(*table).expect("table exists");
        let actual_columns: BTreeSet<&str> = columns.keys().map(String::as_str).collect();
        assert_eq!(actual_columns, *expected_columns, "columns for {table}");
        if let Some((data_type, _, _, _)) = columns.get("id") {
            assert_eq!(data_type, "uuid", "id type for {table}");
        }
        for (column, (data_type, _, is_nullable, default)) in columns {
            let timestamp_column = matches!(
                column.as_str(),
                "created_at"
                    | "updated_at"
                    | "registered_at"
                    | "last_seen_at"
                    | "expires_at"
                    | "revoked_at"
                    | "accepted_at"
                    | "used_at"
                    | "last_used_at"
                    | "last_heartbeat_at"
                    | "archived_at"
            );
            if timestamp_column {
                assert_eq!(
                    data_type, "timestamp with time zone",
                    "{table}.{column} must be timestamptz"
                );
            }
            let default_now = matches!(
                column.as_str(),
                "created_at" | "updated_at" | "registered_at" | "last_seen_at"
            );
            if default_now {
                assert_eq!(is_nullable, "NO", "{table}.{column} is not nullable");
                let default = default.as_deref().unwrap_or_default();
                assert!(
                    default.contains("now()"),
                    "{table}.{column} default should be now(), got {default}"
                );
            }
        }
    }

    let scopes = actual
        .get("personal_access_tokens")
        .and_then(|columns| columns.get("scopes"))
        .expect("personal_access_tokens.scopes exists");
    assert_eq!(scopes.0, "ARRAY");
    assert_eq!(scopes.1, "_text");
    let revision = &actual["projects"]["revision"];
    assert_eq!(revision.0, "bigint");
    assert_eq!(revision.2, "NO");
    assert_eq!(revision.3.as_deref(), Some("1"));
    let settings = actual
        .get("projects")
        .and_then(|columns| columns.get("settings"))
        .expect("projects.settings exists");
    assert_eq!(settings.0, "jsonb");
    let password_hash = actual
        .get("accounts")
        .and_then(|columns| columns.get("password_hash"))
        .expect("accounts.password_hash exists");
    assert_eq!(password_hash.2, "YES");
}

async fn assert_schema_indexes(pool: &PgPool) {
    let index_names: Vec<String> =
        sqlx::query_scalar("SELECT indexname::text FROM pg_indexes WHERE schemaname = 'public'")
            .fetch_all(pool)
            .await
            .expect("query pg_indexes");
    let index_names: BTreeSet<String> = index_names.into_iter().collect();
    let expected = [
        "accounts_email_lower_key",
        "accounts_single_active_owner_key",
        "projects_slug_lower_key",
        "projects_created_by_idx",
        "sessions_account_id_idx",
        "sessions_expires_at_idx",
        "invites_email_idx",
        "invites_created_by_idx",
        "invites_accepted_by_idx",
        "invites_expires_at_idx",
        "password_resets_account_id_idx",
        "password_resets_created_by_idx",
        "password_resets_requested_by_idx",
        "personal_access_tokens_account_id_idx",
        "personal_access_tokens_account_created_idx",
        "personal_access_token_projects_project_id_idx",
        "agent_tokens_created_by_idx",
        "agent_token_projects_project_id_idx",
        "project_memberships_account_id_idx",
        "project_memberships_created_by_idx",
        "roles_project_status_idx",
        "roles_project_team_key_key",
        "agent_instances_project_id_idx",
        "agent_instances_role_id_idx",
        "workers_worker_key_key",
        "workers_status_idx",
        "workers_last_heartbeat_at_idx",
        "audit_events_project_created_idx",
        "audit_events_created_idx",
        "audit_events_actor_account_idx",
        "audit_events_actor_idx",
        "audit_events_actor_token_idx",
        "audit_events_action_idx",
        "audit_events_request_id_idx",
    ];
    for name in expected {
        assert!(index_names.contains(name), "missing index {name}");
    }
}

async fn assert_schema_foreign_keys(pool: &PgPool) {
    let rows = sqlx::query(
        "SELECT conrelid::regclass::text, confrelid::regclass::text
         FROM pg_constraint
         WHERE contype = 'f'",
    )
    .fetch_all(pool)
    .await
    .expect("query foreign keys");
    let pairs: BTreeSet<(String, String)> = rows
        .into_iter()
        .map(|row| (row.get::<String, _>(0), row.get::<String, _>(1)))
        .collect();
    let expected = [
        ("sessions", "accounts"),
        ("invites", "accounts"),
        ("password_resets", "accounts"),
        ("personal_access_tokens", "accounts"),
        ("personal_access_token_projects", "personal_access_tokens"),
        ("personal_access_token_projects", "projects"),
        ("agent_tokens", "accounts"),
        ("agent_token_projects", "agent_tokens"),
        ("agent_token_projects", "projects"),
        ("projects", "accounts"),
        ("project_memberships", "projects"),
        ("project_memberships", "accounts"),
        ("roles", "projects"),
        ("agent_instances", "projects"),
        ("agent_instances", "roles"),
        ("audit_events", "accounts"),
        ("audit_events", "projects"),
    ];
    for (child, parent) in expected {
        assert!(
            pairs.contains(&(child.to_owned(), parent.to_owned())),
            "missing foreign key {child} -> {parent}"
        );
    }
}

async fn assert_audit_triggers(pool: &PgPool) {
    let triggers: Vec<String> = sqlx::query_scalar(
        "SELECT tgname::text FROM pg_trigger
         WHERE NOT tgisinternal AND tgrelid = 'audit_events'::regclass",
    )
    .fetch_all(pool)
    .await
    .expect("query audit triggers");
    let triggers: BTreeSet<String> = triggers.into_iter().collect();
    assert!(triggers.contains("audit_events_forbid_mutation"));
    assert!(triggers.contains("audit_events_forbid_truncate"));
}

#[tokio::test]
async fn baseline_migration_applies_from_clean_database_and_is_idempotent() {
    let Some(db) =
        empty_test_db_or_skip("baseline_migration_applies_from_clean_database_and_is_idempotent")
            .await
    else {
        return;
    };
    let pool = db.pool();

    let before: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('public._sqlx_migrations')::text")
            .fetch_one(pool)
            .await
            .expect("query to_regclass");
    assert!(
        before.is_none(),
        "fresh database must not have migration metadata"
    );

    db.run_migrations().await.expect("apply baseline migration");
    let applied: Vec<(i64, bool, String)> = sqlx::query_as(
        "SELECT version, success, description FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(pool)
    .await
    .expect("read migration metadata");
    let embedded = migrations::embedded_versions();
    assert!(
        embedded.starts_with(&[1]),
        "baseline migration 0001 must remain the first embedded migration"
    );
    assert_eq!(
        applied.len(),
        embedded.len(),
        "all embedded migrations must be applied on a clean database"
    );
    for (index, version) in embedded.iter().enumerate() {
        assert_eq!(applied[index].0, *version);
        assert!(
            applied[index].1,
            "embedded migration {version} must succeed"
        );
    }
    assert_eq!(applied[0].2, "baseline");

    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name::text FROM information_schema.tables
         WHERE table_schema = 'public' AND table_type = 'BASE TABLE'
         ORDER BY table_name",
    )
    .fetch_all(pool)
    .await
    .expect("list public tables");
    let actual_tables: BTreeSet<String> = tables.into_iter().collect();
    let expected_tables: BTreeSet<String> = expected_columns()
        .keys()
        .map(|table| (*table).to_owned())
        .chain(["_sqlx_migrations".to_owned()])
        .collect();
    for table in &expected_tables {
        assert!(
            actual_tables.contains(table),
            "baseline table {table} is missing after migrations"
        );
    }

    db.run_migrations()
        .await
        .expect("rerun migrations is a no-op");
    let applied_again: Vec<(i64, bool, String)> = sqlx::query_as(
        "SELECT version, success, description FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(pool)
    .await
    .expect("read migration metadata again");
    assert_eq!(applied_again, applied);

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn baseline_schema_tables_columns_constraints_and_indexes_exist() {
    let Some(db) =
        migrated_test_db_or_skip("baseline_schema_tables_columns_constraints_and_indexes_exist")
            .await
    else {
        return;
    };
    let pool = db.pool();

    assert_schema_columns(pool).await;
    assert_schema_indexes(pool).await;
    assert_schema_foreign_keys(pool).await;
    assert_audit_triggers(pool).await;

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn account_and_project_checks_reject_invalid_values() {
    let Some(db) =
        migrated_test_db_or_skip("account_and_project_checks_reject_invalid_values").await
    else {
        return;
    };
    let pool = db.pool();
    let account = insert_account(pool, "checks@example.test").await;

    assert_db_error(
        sqlx::query(
            "INSERT INTO accounts (id, email, display_name, global_role)
             VALUES ($1, 'bad-role@example.test', 'Bad', 'superuser')",
        )
        .bind(new_id())
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO accounts (id, email, display_name, status)
             VALUES ($1, 'bad-status@example.test', 'Bad', 'locked')",
        )
        .bind(new_id())
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO invites (id, email, token_hash, global_role, created_by, expires_at)
             VALUES ($1, 'invite@example.test', 'invite-hash-bad-role', 'superuser', $2, now() + interval '1 hour')",
        )
        .bind(new_id())
        .bind(account)
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO projects (id, name, slug, status, created_by)
             VALUES ($1, 'Bad Project', 'bad-status-project', 'paused', $2)",
        )
        .bind(new_id())
        .bind(account)
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO projects (id, name, slug, review_policy, created_by)
             VALUES ($1, 'Bad Policy', 'bad-policy-project', 'automerge', $2)",
        )
        .bind(new_id())
        .bind(account)
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO projects (id, name, slug, status, created_by)
             VALUES ($1, 'Archived Missing Timestamp', 'archived-no-at', 'archived', $2)",
        )
        .bind(new_id())
        .bind(account)
        .execute(pool)
        .await,
        "23514",
    );
    let project = insert_project(pool, account, "valid-project").await;
    assert_db_error(
        sqlx::query(
            "INSERT INTO project_memberships (project_id, account_id, role, created_by)
             VALUES ($1, $2, 'owner', $2)",
        )
        .bind(project)
        .bind(account)
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO roles (id, project_id, key, name)
             VALUES ($1, $2, 'Orchestrator', 'Orchestrator')",
        )
        .bind(new_id())
        .bind(project)
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO agent_instances (id, project_id, name, status)
             VALUES ($1, $2, 'Agent', 'paused')",
        )
        .bind(new_id())
        .bind(project)
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO agent_instances (id, project_id, name) VALUES ($1, $2, 'No Role')",
        )
        .bind(new_id())
        .bind(project)
        .execute(pool)
        .await,
        "23514",
    );

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn token_worker_and_audit_checks_reject_invalid_values() {
    let Some(db) =
        migrated_test_db_or_skip("token_worker_and_audit_checks_reject_invalid_values").await
    else {
        return;
    };
    let pool = db.pool();
    let account = insert_account(pool, "checks2@example.test").await;

    assert_db_error(
        sqlx::query(
            "INSERT INTO personal_access_tokens (id, account_id, name, token_hash, token_prefix)
             VALUES ($1, $2, 'Bad Prefix', 'pat-bad-prefix-hash', 'pat_bad')",
        )
        .bind(new_id())
        .bind(account)
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO personal_access_tokens
                (id, account_id, name, token_hash, token_prefix, scopes)
             VALUES ($1, $2, 'Empty Scope', 'pat-empty-scope-hash',
                     'atr_pat_TESTprefix', ARRAY[''])",
        )
        .bind(new_id())
        .bind(account)
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO agent_tokens (id, name, token_hash, token_prefix, created_by)
             VALUES ($1, 'Bad Prefix', 'agt-bad-prefix-hash', 'atr_pat_wrongprefix', $2)",
        )
        .bind(new_id())
        .bind(account)
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO workers (id, worker_key, name, status)
             VALUES ($1, 'worker-bad-status', 'Worker', 'online')",
        )
        .bind(new_id())
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO workers (id, worker_key, name, protocol_version)
             VALUES ($1, 'worker-bad-protocol', 'Worker', 0)",
        )
        .bind(new_id())
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO workers (id, worker_key, name, capacity_slots)
             VALUES ($1, 'worker-bad-capacity', 'Worker', 0)",
        )
        .bind(new_id())
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO audit_events (id, actor_type, action)
             VALUES ($1, 'root', 'test.action')",
        )
        .bind(new_id())
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO audit_events (id, actor_type, action, outcome)
             VALUES ($1, 'system', 'test.action', 'unknown')",
        )
        .bind(new_id())
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO audit_events (id, actor_type, action, metadata)
             VALUES ($1, 'system', 'test.action', '[]'::jsonb)",
        )
        .bind(new_id())
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO audit_events (id, actor_type, action, target_id)
             VALUES ($1, 'system', 'test.action', $2)",
        )
        .bind(new_id())
        .bind(new_id())
        .execute(pool)
        .await,
        "23514",
    );

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn email_slug_and_token_hash_uniqueness_is_enforced() {
    let Some(db) =
        migrated_test_db_or_skip("email_slug_and_token_hash_uniqueness_is_enforced").await
    else {
        return;
    };
    let pool = db.pool();

    let account = insert_account(pool, "alice@example.test").await;
    assert_db_error(
        sqlx::query(
            "INSERT INTO accounts (id, email, display_name)
             VALUES ($1, 'alice@example.test', 'Duplicate')",
        )
        .bind(new_id())
        .execute(pool)
        .await,
        "23505",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO accounts (id, email, display_name)
             VALUES ($1, 'ALICE@EXAMPLE.TEST', 'Duplicate Case')",
        )
        .bind(new_id())
        .execute(pool)
        .await,
        "23505",
    );

    insert_project(pool, account, "alpha-project").await;
    assert_db_error(
        sqlx::query(
            "INSERT INTO projects (id, name, slug, created_by)
             VALUES ($1, 'Duplicate Slug', 'ALPHA-PROJECT', $2)",
        )
        .bind(new_id())
        .bind(account)
        .execute(pool)
        .await,
        "23505",
    );

    insert_session(pool, account, "duplicate-token-hash").await;
    assert_db_error(
        sqlx::query(
            "INSERT INTO sessions (id, account_id, token_hash, csrf_token_hash, expires_at)
             VALUES ($1, $2, 'duplicate-token-hash', 'csrf', now() + interval '1 hour')",
        )
        .bind(new_id())
        .bind(account)
        .execute(pool)
        .await,
        "23505",
    );

    insert_pat(pool, account, "duplicate-pat-hash").await;
    assert_db_error(
        sqlx::query(
            "INSERT INTO personal_access_tokens
                (id, account_id, name, token_hash, token_prefix)
             VALUES ($1, $2, 'Duplicate PAT', 'duplicate-pat-hash', 'atr_pat_TESTprefix')",
        )
        .bind(new_id())
        .bind(account)
        .execute(pool)
        .await,
        "23505",
    );

    insert_agent_token(pool, account, "duplicate-agent-hash").await;
    assert_db_error(
        sqlx::query(
            "INSERT INTO agent_tokens (id, name, token_hash, token_prefix, created_by)
             VALUES ($1, 'Duplicate Agent', 'duplicate-agent-hash', 'atr_agt_TESTprefix', $2)",
        )
        .bind(new_id())
        .bind(account)
        .execute(pool)
        .await,
        "23505",
    );

    sqlx::query(
        "INSERT INTO invites (id, email, token_hash, created_by, expires_at)
         VALUES ($1, 'invite@example.test', 'duplicate-invite-hash', $2, now() + interval '1 hour')",
    )
    .bind(new_id())
    .bind(account)
    .execute(pool)
    .await
    .expect("insert invite");
    assert_db_error(
        sqlx::query(
            "INSERT INTO invites (id, email, token_hash, created_by, expires_at)
             VALUES ($1, 'invite2@example.test', 'duplicate-invite-hash', $2, now() + interval '1 hour')",
        )
        .bind(new_id())
        .bind(account)
        .execute(pool)
        .await,
        "23505",
    );

    sqlx::query(
        "INSERT INTO password_resets (id, account_id, token_hash, expires_at)
         VALUES ($1, $2, 'duplicate-reset-hash', now() + interval '1 hour')",
    )
    .bind(new_id())
    .bind(account)
    .execute(pool)
    .await
    .expect("insert password reset");
    assert_db_error(
        sqlx::query(
            "INSERT INTO password_resets (id, account_id, token_hash, expires_at)
             VALUES ($1, $2, 'duplicate-reset-hash', now() + interval '1 hour')",
        )
        .bind(new_id())
        .bind(account)
        .execute(pool)
        .await,
        "23505",
    );

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn single_active_owner_is_enforced_by_partial_unique_index() {
    let Some(db) =
        migrated_test_db_or_skip("single_active_owner_is_enforced_by_partial_unique_index").await
    else {
        return;
    };
    let pool = db.pool();

    let first_owner = insert_owner(pool, "owner1@example.test").await;
    assert_db_error(
        sqlx::query(
            "INSERT INTO accounts (id, email, display_name, global_role)
             VALUES ($1, 'owner2@example.test', 'Second Owner', 'owner')",
        )
        .bind(new_id())
        .execute(pool)
        .await,
        "23505",
    );

    let disabled_owner = new_id();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name, global_role, status)
         VALUES ($1, 'owner3@example.test', 'Disabled Owner', 'owner', 'disabled')",
    )
    .bind(disabled_owner)
    .execute(pool)
    .await
    .expect("disabled owner may coexist with active owner");

    sqlx::query("UPDATE accounts SET status = 'disabled' WHERE id = $1")
        .bind(first_owner)
        .execute(pool)
        .await
        .expect("disable first owner");

    let replacement = insert_owner(pool, "owner4@example.test").await;
    let active_owners: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM accounts WHERE global_role = 'owner' AND status = 'active'",
    )
    .fetch_one(pool)
    .await
    .expect("count active owners");
    assert_eq!(active_owners, 1);

    assert_db_error(
        sqlx::query(
            "INSERT INTO accounts (id, email, display_name, global_role)
             VALUES ($1, 'owner5@example.test', 'Another Active Owner', 'owner')",
        )
        .bind(new_id())
        .execute(pool)
        .await,
        "23505",
    );
    assert_ne!(replacement, disabled_owner);

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn foreign_key_cascade_and_restrict_behaviour_is_enforced() {
    let Some(db) =
        migrated_test_db_or_skip("foreign_key_cascade_and_restrict_behaviour_is_enforced").await
    else {
        return;
    };
    let pool = db.pool();
    let creator = insert_account(pool, "creator@example.test").await;
    let project = insert_project(pool, creator, "fk-project").await;

    // Account-owned sessions, PATs, allowlists and resets cascade on account deletion.
    let disposable = insert_account(pool, "disposable@example.test").await;
    let pat = insert_pat(pool, disposable, "disposable-pat-hash").await;
    sqlx::query(
        "INSERT INTO personal_access_token_projects (token_id, project_id) VALUES ($1, $2)",
    )
    .bind(pat)
    .bind(project)
    .execute(pool)
    .await
    .expect("insert PAT project allowlist");
    insert_session(pool, disposable, "disposable-session-hash").await;
    sqlx::query(
        "INSERT INTO password_resets (id, account_id, token_hash, expires_at)
         VALUES ($1, $2, 'disposable-reset-hash', now() + interval '1 hour')",
    )
    .bind(new_id())
    .bind(disposable)
    .execute(pool)
    .await
    .expect("insert disposable reset");

    sqlx::query("DELETE FROM accounts WHERE id = $1")
        .bind(disposable)
        .execute(pool)
        .await
        .expect("delete disposable account");
    let remaining_sessions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM sessions WHERE account_id = $1")
            .bind(disposable)
            .fetch_one(pool)
            .await
            .expect("count sessions");
    let remaining_pats: i64 =
        sqlx::query_scalar("SELECT count(*) FROM personal_access_tokens WHERE account_id = $1")
            .bind(disposable)
            .fetch_one(pool)
            .await
            .expect("count PATs");
    let remaining_resets: i64 =
        sqlx::query_scalar("SELECT count(*) FROM password_resets WHERE account_id = $1")
            .bind(disposable)
            .fetch_one(pool)
            .await
            .expect("count resets");
    let remaining_allowlist: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM personal_access_token_projects WHERE token_id = $1",
    )
    .bind(pat)
    .fetch_one(pool)
    .await
    .expect("count allowlist rows");
    assert_eq!(remaining_sessions, 0);
    assert_eq!(remaining_pats, 0);
    assert_eq!(remaining_resets, 0);
    assert_eq!(remaining_allowlist, 0);

    // Project children cascade when a project row is removed directly (archiving is the app path).
    let member = insert_account(pool, "member@example.test").await;
    sqlx::query(
        "INSERT INTO project_memberships (project_id, account_id, role, created_by)
         VALUES ($1, $2, 'member', $3)",
    )
    .bind(project)
    .bind(member)
    .bind(creator)
    .execute(pool)
    .await
    .expect("insert membership");
    sqlx::query("INSERT INTO agent_instances (id, project_id, role_key, name) VALUES ($1, $2, 'programmer', 'Agent')")
        .bind(new_id())
        .bind(project)
        .execute(pool)
        .await
        .expect("insert agent instance");
    let project_pat = insert_pat(pool, creator, "project-pat-hash").await;
    sqlx::query(
        "INSERT INTO personal_access_token_projects (token_id, project_id) VALUES ($1, $2)",
    )
    .bind(project_pat)
    .bind(project)
    .execute(pool)
    .await
    .expect("insert project PAT allowlist");
    let project_agent = insert_agent_token(pool, creator, "project-agent-hash").await;
    sqlx::query("INSERT INTO agent_token_projects (token_id, project_id) VALUES ($1, $2)")
        .bind(project_agent)
        .bind(project)
        .execute(pool)
        .await
        .expect("insert agent allowlist");

    sqlx::query("DELETE FROM projects WHERE id = $1")
        .bind(project)
        .execute(pool)
        .await
        .expect("delete project");
    for (table, sql) in [
        (
            "project_memberships",
            "SELECT count(*) FROM project_memberships WHERE project_id = $1",
        ),
        ("roles", "SELECT count(*) FROM roles WHERE project_id = $1"),
        (
            "agent_instances",
            "SELECT count(*) FROM agent_instances WHERE project_id = $1",
        ),
        (
            "personal_access_token_projects",
            "SELECT count(*) FROM personal_access_token_projects WHERE project_id = $1",
        ),
        (
            "agent_token_projects",
            "SELECT count(*) FROM agent_token_projects WHERE project_id = $1",
        ),
    ] {
        let count: i64 = sqlx::query_scalar(sql)
            .bind(project)
            .fetch_one(pool)
            .await
            .expect("count project children");
        assert_eq!(count, 0, "{table} rows should cascade");
    }

    // Referenced project roles and audit rows restrict hard deletion.
    let restrict_project = insert_project(pool, creator, "restrict-project").await;
    let restrict_role: Uuid =
        sqlx::query_scalar("SELECT id FROM roles WHERE project_id = $1 AND key = 'reviewer'")
            .bind(restrict_project)
            .fetch_one(pool)
            .await
            .expect("seeded reviewer role");
    sqlx::query(
        "INSERT INTO agent_instances (id, project_id, role_id, name)
         VALUES ($1, $2, $3, 'Role-bound Agent')",
    )
    .bind(new_id())
    .bind(restrict_project)
    .bind(restrict_role)
    .execute(pool)
    .await
    .expect("insert role-bound agent");
    assert_db_error(
        sqlx::query("DELETE FROM roles WHERE id = $1")
            .bind(restrict_role)
            .execute(pool)
            .await,
        "23503",
    );

    sqlx::query(
        "INSERT INTO audit_events (id, actor_type, actor_account_id, project_id, action)
         VALUES ($1, 'user', $2, $3, 'test.created')",
    )
    .bind(new_id())
    .bind(creator)
    .bind(restrict_project)
    .execute(pool)
    .await
    .expect("insert audit event");
    assert_db_error(
        sqlx::query("DELETE FROM projects WHERE id = $1")
            .bind(restrict_project)
            .execute(pool)
            .await,
        "23503",
    );
    assert_db_error(
        sqlx::query("DELETE FROM accounts WHERE id = $1")
            .bind(creator)
            .execute(pool)
            .await,
        "23503",
    );

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn project_created_by_restricts_account_deletion() {
    let Some(db) = migrated_test_db_or_skip("project_created_by_restricts_account_deletion").await
    else {
        return;
    };
    let pool = db.pool();
    let creator = insert_account(pool, "owner-of-project@example.test").await;
    insert_project(pool, creator, "owned-project").await;
    assert_db_error(
        sqlx::query("DELETE FROM accounts WHERE id = $1")
            .bind(creator)
            .execute(pool)
            .await,
        "23503",
    );
    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn audit_events_is_append_only() {
    let Some(db) = migrated_test_db_or_skip("audit_events_is_append_only").await else {
        return;
    };
    let pool = db.pool();
    let account = insert_account(pool, "audit@example.test").await;
    let project = insert_project(pool, account, "audit-project").await;
    let event_id = new_id();
    sqlx::query(
        "INSERT INTO audit_events (id, actor_type, actor_account_id, project_id, action)
         VALUES ($1, 'user', $2, $3, 'test.action')",
    )
    .bind(event_id)
    .bind(account)
    .bind(project)
    .execute(pool)
    .await
    .expect("insert audit event");

    assert_db_error(
        sqlx::query("UPDATE audit_events SET action = 'tampered' WHERE id = $1")
            .bind(event_id)
            .execute(pool)
            .await,
        "42501",
    );
    assert_db_error(
        sqlx::query("DELETE FROM audit_events WHERE id = $1")
            .bind(event_id)
            .execute(pool)
            .await,
        "42501",
    );
    assert_db_error(
        sqlx::query("TRUNCATE TABLE audit_events")
            .execute(pool)
            .await,
        "42501",
    );

    let row = sqlx::query(
        "SELECT action, metadata::text AS metadata, actor_type, outcome
         FROM audit_events WHERE id = $1",
    )
    .bind(event_id)
    .fetch_one(pool)
    .await
    .expect("read audit event");
    assert_eq!(row.get::<String, _>("action"), "test.action");
    assert_eq!(row.get::<String, _>("metadata"), "{}");
    assert_eq!(row.get::<String, _>("actor_type"), "user");
    assert_eq!(row.get::<String, _>("outcome"), "success");

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn timestamps_default_to_utc() {
    let Some(db) = migrated_test_db_or_skip("timestamps_default_to_utc").await else {
        return;
    };
    let pool = db.pool();
    let before = OffsetDateTime::now_utc();
    let account = insert_account(pool, "timestamps@example.test").await;
    let after = OffsetDateTime::now_utc();
    let (created_at, updated_at): (OffsetDateTime, OffsetDateTime) =
        sqlx::query_as("SELECT created_at, updated_at FROM accounts WHERE id = $1")
            .bind(account)
            .fetch_one(pool)
            .await
            .expect("read account timestamps");
    assert!(created_at >= before - Duration::seconds(60));
    assert!(created_at <= after + Duration::seconds(60));
    assert!(updated_at >= created_at);
    let column_type: String =
        sqlx::query_scalar("SELECT pg_typeof(created_at)::text FROM accounts WHERE id = $1")
            .bind(account)
            .fetch_one(pool)
            .await
            .expect("read pg_typeof");
    assert_eq!(column_type, "timestamp with time zone");

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn fixture_drop_finishes_cleanup_before_the_test_process_exits() {
    let Some(observer) = empty_test_db_or_skip("fixture_drop_observer").await else {
        return;
    };
    let db = empty_test_db_or_skip("fixture_drop_target").await.unwrap();
    let name = db.name().to_owned();
    let exists = async || {
        sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT FROM pg_database WHERE datname=$1)")
            .bind(&name)
            .fetch_one(observer.pool())
            .await
            .unwrap()
    };
    assert!(exists().await);
    drop(db);
    assert!(
        !exists().await,
        "last test left its temporary database behind"
    );
    observer.cleanup().await.unwrap();
}

#[tokio::test]
async fn fixture_isolates_parallel_databases_and_cleans_up() {
    let (first, second) = tokio::join!(
        migrated_test_db_or_skip("fixture_isolates_parallel_databases_and_cleans_up"),
        migrated_test_db_or_skip("fixture_isolates_parallel_databases_and_cleans_up"),
    );
    let (Some(first), Some(second)) = (first, second) else {
        return;
    };
    assert_ne!(first.name(), second.name());
    assert_ne!(first.url(), second.url());

    insert_account(first.pool(), "isolated@example.test").await;
    let first_count: i64 = sqlx::query_scalar("SELECT count(*) FROM accounts")
        .fetch_one(first.pool())
        .await
        .expect("count first database accounts");
    let second_count: i64 = sqlx::query_scalar("SELECT count(*) FROM accounts")
        .fetch_one(second.pool())
        .await
        .expect("count second database accounts");
    assert_eq!(first_count, 1);
    assert_eq!(second_count, 0);

    let first_name = first.name().to_owned();
    let admin_url = support::db::base_database_url().expect("base database URL is set");
    first.cleanup().await.expect("cleanup first database");
    let admin_pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&admin_url)
        .await
        .expect("connect admin database");
    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM pg_database WHERE datname = $1)")
            .bind(&first_name)
            .fetch_one(&admin_pool)
            .await
            .expect("check dropped database");
    assert!(!exists, "cleanup must drop the isolated database");
    admin_pool.close().await;

    second.cleanup().await.expect("cleanup second database");
}

#[tokio::test]
async fn overlapping_fixtures_copy_one_migration_history_and_keep_writes_private() {
    async fn history(pool: &PgPool) -> (i64, Vec<String>) {
        let oid = sqlx::query_scalar("SELECT 'public._sqlx_migrations'::regclass::oid::bigint")
            .fetch_one(pool)
            .await
            .expect("migration table identity");
        let rows = sqlx::query_scalar(
            "SELECT row_to_json(m)::text FROM _sqlx_migrations m ORDER BY version",
        )
        .fetch_all(pool)
        .await
        .expect("complete SQLx history");
        (oid, rows)
    }

    let Some(first) = migrated_test_db_or_skip("first migrated fixture").await else {
        return;
    };
    let (oid, rows) = history(first.pool()).await;
    assert_eq!(rows.len(), migrations::embedded_versions().len());
    insert_account(first.pool(), "private@example.test").await;
    sqlx::query("DELETE FROM _sqlx_migrations WHERE version=1")
        .execute(first.pool())
        .await
        .expect("alter only the first copy");

    let second = migrated_test_db_or_skip("second migrated fixture")
        .await
        .unwrap();
    assert_ne!(first.name(), second.name());
    let (other_oid, other_rows) = history(second.pool()).await;
    // PostgreSQL copies relation OIDs and exact installation times from a template.
    assert_eq!(
        oid, other_oid,
        "overlapping fixtures repeated the migration work"
    );
    assert_eq!(rows, other_rows);
    first.cleanup().await.expect("drop the first copy");

    let third = migrated_test_db_or_skip("third migrated fixture")
        .await
        .unwrap();
    assert_ne!(second.name(), third.name());
    drop(second);
    third.run_migrations().await.expect("validate checksums");
    assert_eq!(history(third.pool()).await, (oid, rows));
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM accounts")
        .fetch_one(third.pool())
        .await
        .expect("count accounts in the last copy");
    assert_eq!(count, 0);
    third.cleanup().await.expect("drop the last copy");
}

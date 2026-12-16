//! P6-03 migration `0014_preferences.sql`: clean apply, upgrade over existing accounts,
//! idempotent raw re-apply, per-account uniqueness/foreign key, jsonb caps and revision/schema
//! constraints.

#![allow(clippy::too_many_lines)]

mod support;

use std::collections::BTreeSet;

use atrium_server::db::migrations;
use sqlx::{PgPool, Row};
use uuid::Uuid;

use support::db::empty_test_db_or_skip;

fn sqlstate(error: &sqlx::Error) -> Option<String> {
    match error {
        sqlx::Error::Database(database_error) => {
            database_error.code().map(std::borrow::Cow::into_owned)
        }
        _ => None,
    }
}

async fn insert_account(pool: &PgPool, email: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO accounts (id, email, display_name) VALUES ($1, $2, 'Prefs User')")
        .bind(id)
        .bind(email)
        .execute(pool)
        .await
        .expect("insert account");
    id
}

async fn insert_prefs(
    pool: &PgPool,
    account_id: Uuid,
    preferences: serde_json::Value,
    revision: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO account_preferences (account_id, schema_version, theme_schema_version, \
         preferences, revision, updated_at) VALUES ($1, 1, 1, $2, $3, now())",
    )
    .bind(account_id)
    .bind(sqlx::types::Json(preferences))
    .bind(revision)
    .execute(pool)
    .await
    .map(|_| ())
}

#[tokio::test]
async fn preferences_migration_applies_cleanly_after_prior_migrations_and_reruns_idempotently() {
    let Some(db) = empty_test_db_or_skip(
        "preferences_migration_applies_cleanly_after_prior_migrations_and_reruns_idempotently",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    db.run_migrations()
        .await
        .expect("apply embedded migrations");
    let applied: Vec<(i64, bool, String)> = sqlx::query_as(
        "SELECT version, success, description FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(pool)
    .await
    .expect("read migrations");
    let embedded = migrations::embedded_versions();
    assert_eq!(applied.len(), embedded.len());
    assert!(
        embedded.contains(&14),
        "preferences migration 0014 must be embedded"
    );
    let migration = applied
        .iter()
        .find(|(version, _, _)| *version == 14)
        .expect("0014 applied");
    assert!(migration.1);
    assert_eq!(migration.2, "preferences");

    db.run_migrations()
        .await
        .expect("migrator rerun is a no-op");
    let applied_again: Vec<(i64, bool, String)> = sqlx::query_as(
        "SELECT version, success, description FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(pool)
    .await
    .expect("read migrations again");
    assert_eq!(applied_again, applied);

    let columns: BTreeSet<String> = sqlx::query_scalar::<_, String>(
        "SELECT column_name::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'account_preferences'",
    )
    .fetch_all(pool)
    .await
    .expect("columns")
    .into_iter()
    .collect();
    for column in [
        "account_id",
        "schema_version",
        "theme_schema_version",
        "preferences",
        "revision",
        "updated_at",
    ] {
        assert!(columns.contains(column), "missing column {column}");
    }
    let indexes: BTreeSet<String> = sqlx::query_scalar::<_, String>(
        "SELECT indexname::text FROM pg_indexes WHERE schemaname = 'public'",
    )
    .fetch_all(pool)
    .await
    .expect("indexes")
    .into_iter()
    .collect();
    assert!(indexes.contains("account_preferences_pkey"));
    assert!(indexes.contains("account_preferences_updated_at_idx"));

    // Raw re-apply preserves existing rows.
    let account = insert_account(pool, "p603-reapply@example.test").await;
    insert_prefs(
        pool,
        account,
        serde_json::json!({ "theme_id": "atrium-dark", "schema_version": 1 }),
        3,
    )
    .await
    .expect("insert existing row");
    sqlx::raw_sql(include_str!("../migrations/0014_preferences.sql"))
        .execute(pool)
        .await
        .expect("reapply 0014 raw");
    let row = sqlx::query("SELECT revision, preferences->>'theme_id' AS theme FROM account_preferences WHERE account_id = $1")
        .bind(account)
        .fetch_one(pool)
        .await
        .expect("row preserved");
    assert_eq!(row.get::<i64, _>("revision"), 3);
    assert_eq!(row.get::<String, _>("theme"), "atrium-dark");
}

#[tokio::test]
async fn preferences_migration_upgrades_existing_accounts_and_enforces_constraints() {
    let Some(db) = empty_test_db_or_skip("preferences_migration_upgrades_existing_accounts").await
    else {
        return;
    };
    let pool = db.pool();
    sqlx::raw_sql(include_str!("../migrations/0001_baseline.sql"))
        .execute(pool)
        .await
        .expect("apply baseline");
    let preexisting = insert_account(pool, "p603-upgrade@example.test").await;
    sqlx::raw_sql(include_str!("../migrations/0014_preferences.sql"))
        .execute(pool)
        .await
        .expect("apply 0014 over existing accounts");
    let preserved: i64 = sqlx::query_scalar("SELECT count(*) FROM accounts WHERE id = $1")
        .bind(preexisting)
        .fetch_one(pool)
        .await
        .expect("account preserved");
    assert_eq!(preserved, 1);

    // A second account works independently.
    let other = insert_account(pool, "p603-other@example.test").await;
    insert_prefs(
        pool,
        preexisting,
        serde_json::json!({
            "schema_version": 1,
            "theme_id": "atrium-brand",
            "locale": "cs",
            "custom_themes": []
        }),
        1,
    )
    .await
    .expect("insert prefs");
    insert_prefs(
        pool,
        other,
        serde_json::json!({ "theme_id": "atrium-dark", "custom_themes": [] }),
        1,
    )
    .await
    .expect("insert second prefs");

    // Duplicate account PK fails with unique violation.
    let duplicate = insert_prefs(
        pool,
        preexisting,
        serde_json::json!({ "theme_id": "atrium-dark" }),
        1,
    )
    .await
    .expect_err("duplicate PK");
    assert_eq!(sqlstate(&duplicate).as_deref(), Some("23505"));

    // Missing account FK fails.
    let missing = insert_prefs(
        pool,
        Uuid::now_v7(),
        serde_json::json!({ "theme_id": "atrium-dark" }),
        1,
    )
    .await
    .expect_err("missing account");
    assert_eq!(sqlstate(&missing).as_deref(), Some("23503"));

    // Non-object preferences, oversized document, too many themes, revision/schema bounds.
    for bad in [
        serde_json::json!(["not", "object"]),
        serde_json::json!({ "blob": "x".repeat(66_000) }),
        serde_json::json!({
            "theme_id": "atrium-dark",
            "custom_themes": (0..13).map(|i| serde_json::json!({ "id": format!("c-{i}") })).collect::<Vec<_>>()
        }),
    ] {
        let fresh =
            insert_account(pool, &format!("p603-bad-{}@example.test", Uuid::now_v7())).await;
        let error = insert_prefs(pool, fresh, bad, 1)
            .await
            .expect_err("check violation");
        assert_eq!(sqlstate(&error).as_deref(), Some("23514"));
    }

    for (revision, schema_version, theme_schema_version) in
        [(0_i64, 1_i64, 1_i64), (1, 2, 1), (1, 1, 2)]
    {
        let fresh = insert_account(
            pool,
            &format!("p603-bounds-{}@example.test", Uuid::now_v7()),
        )
        .await;
        let error = sqlx::query(
            "INSERT INTO account_preferences (account_id, schema_version, theme_schema_version, \
             preferences, revision, updated_at) VALUES ($1, $2, $3, '{}'::jsonb, $4, now())",
        )
        .bind(fresh)
        .bind(schema_version)
        .bind(theme_schema_version)
        .bind(revision)
        .execute(pool)
        .await
        .expect_err("constraint violation");
        assert_eq!(sqlstate(&error).as_deref(), Some("23514"));
    }

    // Deleting the account cascades to its preferences row.
    sqlx::query("DELETE FROM accounts WHERE id = $1")
        .bind(other)
        .execute(pool)
        .await
        .expect("delete account");
    let remaining: i64 =
        sqlx::query_scalar("SELECT count(*) FROM account_preferences WHERE account_id = $1")
            .bind(other)
            .fetch_one(pool)
            .await
            .expect("count remaining");
    assert_eq!(remaining, 0);
    let preserved: i64 =
        sqlx::query_scalar("SELECT count(*) FROM account_preferences WHERE account_id = $1")
            .bind(preexisting)
            .fetch_one(pool)
            .await
            .expect("count preserved");
    assert_eq!(preserved, 1);
}

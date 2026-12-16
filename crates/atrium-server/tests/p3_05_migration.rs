//! P3-05 migration `0006_knowledge.sql`: clean apply after prior migrations, baseline upgrade,
//! idempotent rerun/re-apply, constraints, partial unique active key, append-only history and
//! content immutability triggers.

#![allow(clippy::too_many_lines)]

mod support;

use std::collections::BTreeSet;

use atrium_server::db::migrations;
use sqlx::{PgPool, Row};
use uuid::Uuid;

use support::db::{empty_test_db_or_skip, migrated_test_db_or_skip};

fn new_id() -> Uuid {
    Uuid::now_v7()
}

fn sqlstate(error: &sqlx::Error) -> Option<String> {
    match error {
        sqlx::Error::Database(database_error) => {
            database_error.code().map(std::borrow::Cow::into_owned)
        }
        _ => None,
    }
}

async fn insert_account(pool: &PgPool, email: &str) -> Uuid {
    let id = new_id();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name) VALUES ($1, $2, 'Knowledge Migration User')",
    )
    .bind(id)
    .bind(email)
    .execute(pool)
    .await
    .expect("insert account");
    id
}

async fn insert_project(pool: &PgPool, created_by: Uuid, slug: &str) -> Uuid {
    let id = new_id();
    sqlx::query("INSERT INTO projects (id, name, slug, created_by) VALUES ($1, $2, $3, $4)")
        .bind(id)
        .bind(format!("Project {slug}"))
        .bind(slug)
        .bind(created_by)
        .execute(pool)
        .await
        .expect("insert project");
    id
}

struct InsertDoc<'a> {
    project_id: Uuid,
    stable_key: Option<&'a str>,
    scope: &'a str,
    role_key: Option<&'a str>,
    status: &'a str,
    origin: &'a str,
    created_by: Option<Uuid>,
    approved_at_now: bool,
    superseded_by: Option<Uuid>,
}

impl Default for InsertDoc<'_> {
    fn default() -> Self {
        Self {
            project_id: Uuid::nil(),
            stable_key: None,
            scope: "project",
            role_key: None,
            status: "proposed",
            origin: "proposal",
            created_by: None,
            approved_at_now: false,
            superseded_by: None,
        }
    }
}

async fn insert_document(pool: &PgPool, spec: InsertDoc<'_>) -> Result<Uuid, sqlx::Error> {
    let id = new_id();
    let hash = format!("sha256:{}", "a".repeat(64));
    let provenance = (spec.origin == "curator")
        .then(|| serde_json::json!({"actor":"orchestrator","source":"auto_curator"}));
    let approved_at_expr = if spec.approved_at_now {
        "now()"
    } else {
        "NULL"
    };
    let sql = format!(
        "INSERT INTO knowledge_documents ( \
            id, project_id, stable_key, scope, role_key, status, origin, title, body, citations, \
            content_bytes, content_hash, caps, version, superseded_by, created_by, approved_at, \
            curation_provenance, revision, created_at, updated_at \
         ) VALUES ( \
            $1, $2, $3, $4, $5, $6, $7, 'Title', 'Body', '[]'::jsonb, 9, $8, '{{}}'::jsonb, 1, \
            $9, $10, {approved_at_expr}, $11, 1, now(), now() \
         ) RETURNING id"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(spec.project_id)
        .bind(spec.stable_key)
        .bind(spec.scope)
        .bind(spec.role_key)
        .bind(spec.status)
        .bind(spec.origin)
        .bind(hash)
        .bind(spec.superseded_by)
        .bind(spec.created_by)
        .bind(provenance)
        .fetch_one(pool)
        .await?;
    row.try_get("id")
}

#[tokio::test]
async fn knowledge_migration_applies_cleanly_after_prior_migrations_and_reruns_idempotently() {
    let Some(db) = empty_test_db_or_skip(
        "knowledge_migration_applies_cleanly_after_prior_migrations_and_reruns_idempotently",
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
    assert!(embedded.starts_with(&[1, 2, 3, 4]));
    assert!(
        embedded.contains(&6),
        "knowledge migration 0006 must be embedded"
    );
    let knowledge_migration = applied
        .iter()
        .find(|(version, _, _)| *version == 6)
        .expect("0006 applied");
    assert!(knowledge_migration.1);
    assert_eq!(knowledge_migration.2, "knowledge");

    // SQLx rerun is a no-op.
    db.run_migrations().await.expect("migrator rerun");
    let applied_again: Vec<(i64, bool, String)> = sqlx::query_as(
        "SELECT version, success, description FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(pool)
    .await
    .expect("read migrations again");
    assert_eq!(applied_again, applied);

    // The guarded DDL itself can be re-applied without destroying existing data.
    let account = insert_account(pool, "reapply@example.test").await;
    let project = insert_project(pool, account, "reapply-project").await;
    let existing = insert_document(
        pool,
        InsertDoc {
            project_id: project,
            stable_key: Some("code-style"),
            created_by: Some(account),
            ..InsertDoc::default()
        },
    )
    .await
    .expect("insert existing document");
    sqlx::raw_sql(include_str!("../migrations/0006_knowledge.sql"))
        .execute(pool)
        .await
        .expect("re-apply 0006 SQL");
    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM knowledge_documents WHERE id = $1")
        .bind(existing)
        .fetch_one(pool)
        .await
        .expect("count existing document");
    assert_eq!(stored, 1);

    let columns: BTreeSet<String> = sqlx::query_scalar::<_, String>(
        "SELECT column_name::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'knowledge_documents'",
    )
    .fetch_all(pool)
    .await
    .expect("document columns")
    .into_iter()
    .collect();
    for column in [
        "id",
        "project_id",
        "stable_key",
        "scope",
        "role_key",
        "status",
        "origin",
        "title",
        "summary",
        "body",
        "citations",
        "content_bytes",
        "content_hash",
        "caps",
        "version",
        "supersedes_id",
        "superseded_by",
        "created_by",
        "approved_by",
        "approved_at",
        "rejected_by",
        "rejected_at",
        "decision_note",
        "curation_provenance",
        "curation_idempotency_key",
        "revision",
        "created_at",
        "updated_at",
    ] {
        assert!(
            columns.contains(column),
            "missing knowledge_documents column {column}"
        );
    }

    let indexes: BTreeSet<String> = sqlx::query_scalar::<_, String>(
        "SELECT indexname::text FROM pg_indexes WHERE schemaname = 'public'",
    )
    .fetch_all(pool)
    .await
    .expect("indexes")
    .into_iter()
    .collect();
    for index in [
        "knowledge_documents_active_stable_key_key",
        "knowledge_documents_curator_idempotency_key",
        "knowledge_documents_project_created_idx",
        "knowledge_documents_project_status_scope_idx",
        "knowledge_documents_project_stable_key_idx",
        "knowledge_document_history_document_idx",
        "knowledge_document_history_project_idx",
    ] {
        assert!(indexes.contains(index), "missing knowledge index {index}");
    }

    let triggers: BTreeSet<String> = sqlx::query_scalar::<_, String>(
        "SELECT tgname::text FROM pg_trigger WHERE NOT tgisinternal",
    )
    .fetch_all(pool)
    .await
    .expect("triggers")
    .into_iter()
    .collect();
    for trigger in [
        "knowledge_documents_forbid_delete",
        "knowledge_documents_forbid_truncate",
        "knowledge_documents_guard_update",
        "knowledge_document_history_forbid_mutation",
        "knowledge_document_history_forbid_truncate",
    ] {
        assert!(triggers.contains(trigger), "missing trigger {trigger}");
    }

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn knowledge_migration_upgrades_baseline_database_with_existing_projects() {
    let Some(db) = empty_test_db_or_skip(
        "knowledge_migration_upgrades_baseline_database_with_existing_projects",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    sqlx::raw_sql(include_str!("../migrations/0001_baseline.sql"))
        .execute(pool)
        .await
        .expect("apply baseline SQL");
    let account = insert_account(pool, "baseline@example.test").await;
    let project = insert_project(pool, account, "baseline-project").await;
    let before: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('public.knowledge_documents')::text")
            .fetch_one(pool)
            .await
            .expect("to_regclass before");
    assert!(before.is_none());

    sqlx::raw_sql(include_str!("../migrations/0006_knowledge.sql"))
        .execute(pool)
        .await
        .expect("apply knowledge SQL on baseline");
    let project_name: String = sqlx::query_scalar("SELECT name FROM projects WHERE id = $1")
        .bind(project)
        .fetch_one(pool)
        .await
        .expect("existing project intact");
    assert_eq!(project_name, "Project baseline-project");
    let inserted = insert_document(
        pool,
        InsertDoc {
            project_id: project,
            stable_key: Some("baseline-guideline"),
            created_by: Some(account),
            ..InsertDoc::default()
        },
    )
    .await
    .expect("insert document after upgrade");
    let stored: Option<String> =
        sqlx::query_scalar("SELECT scope FROM knowledge_documents WHERE id = $1")
            .bind(inserted)
            .fetch_one(pool)
            .await
            .expect("stored document");
    assert_eq!(stored.as_deref(), Some("project"));
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn knowledge_schema_constraints_unique_active_and_immutability_are_enforced() {
    let Some(db) = migrated_test_db_or_skip(
        "knowledge_schema_constraints_unique_active_and_immutability_are_enforced",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let account = insert_account(pool, "schema@example.test").await;
    let project = insert_project(pool, account, "schema-project").await;
    let other_project = insert_project(pool, account, "schema-project-2").await;

    // Invalid enum/scope/status-field combinations fail CHECK constraints.
    let error = insert_document(
        pool,
        InsertDoc {
            project_id: project,
            status: "archived",
            created_by: Some(account),
            ..InsertDoc::default()
        },
    )
    .await
    .expect_err("bad status");
    assert_eq!(sqlstate(&error).as_deref(), Some("23514"));

    let error = insert_document(
        pool,
        InsertDoc {
            project_id: project,
            scope: "project",
            role_key: Some("programmer"),
            created_by: Some(account),
            ..InsertDoc::default()
        },
    )
    .await
    .expect_err("project scope role");
    assert_eq!(sqlstate(&error).as_deref(), Some("23514"));

    let error = insert_document(
        pool,
        InsertDoc {
            project_id: project,
            scope: "role",
            role_key: None,
            created_by: Some(account),
            ..InsertDoc::default()
        },
    )
    .await
    .expect_err("role scope missing key");
    assert_eq!(sqlstate(&error).as_deref(), Some("23514"));

    let error = insert_document(
        pool,
        InsertDoc {
            project_id: project,
            status: "active",
            created_by: Some(account),
            approved_at_now: false,
            ..InsertDoc::default()
        },
    )
    .await
    .expect_err("active without approved_at");
    assert_eq!(sqlstate(&error).as_deref(), Some("23514"));

    let error = insert_document(
        pool,
        InsertDoc {
            project_id: project,
            status: "active",
            origin: "curator",
            created_by: Some(account),
            approved_at_now: true,
            ..InsertDoc::default()
        },
    )
    .await
    .expect_err("curator with created_by");
    assert_eq!(sqlstate(&error).as_deref(), Some("23514"));

    // Partial unique index: one active document per project/scope/role/stable key.
    let first_active = insert_document(
        pool,
        InsertDoc {
            project_id: project,
            stable_key: Some("shared-key"),
            status: "active",
            created_by: Some(account),
            approved_at_now: true,
            ..InsertDoc::default()
        },
    )
    .await
    .expect("first active");
    let duplicate = insert_document(
        pool,
        InsertDoc {
            project_id: project,
            stable_key: Some("shared-key"),
            status: "active",
            created_by: Some(account),
            approved_at_now: true,
            ..InsertDoc::default()
        },
    )
    .await
    .expect_err("duplicate active stable key");
    assert_eq!(sqlstate(&duplicate).as_deref(), Some("23505"));

    // Proposed/superseded rows can share the key and other projects have an independent index.
    let proposed = insert_document(
        pool,
        InsertDoc {
            project_id: project,
            stable_key: Some("shared-key"),
            status: "proposed",
            created_by: Some(account),
            ..InsertDoc::default()
        },
    )
    .await
    .expect("proposed same key allowed");
    let other_active = insert_document(
        pool,
        InsertDoc {
            project_id: other_project,
            stable_key: Some("shared-key"),
            status: "active",
            created_by: Some(account),
            approved_at_now: true,
            ..InsertDoc::default()
        },
    )
    .await
    .expect("other project active same key allowed");
    assert_ne!(first_active, other_active);
    assert_ne!(first_active, proposed);

    // Content columns are immutable; delete/truncate are rejected.
    let content_tamper = sqlx::query(
        "UPDATE knowledge_documents SET body = 'tampered', revision = revision + 1 WHERE id = $1",
    )
    .bind(proposed)
    .execute(pool)
    .await
    .expect_err("content update");
    assert_eq!(sqlstate(&content_tamper).as_deref(), Some("42501"));

    let stale_revision = sqlx::query(
        "UPDATE knowledge_documents SET status = 'rejected', rejected_by = $1, rejected_at = now() \
         WHERE id = $2",
    )
    .bind(account)
    .bind(proposed)
    .execute(pool)
    .await
    .expect_err("revision must increase");
    assert_eq!(sqlstate(&stale_revision).as_deref(), Some("23514"));

    let delete_doc = sqlx::query("DELETE FROM knowledge_documents WHERE id = $1")
        .bind(proposed)
        .execute(pool)
        .await
        .expect_err("delete document");
    assert_eq!(sqlstate(&delete_doc).as_deref(), Some("42501"));
    let truncate_docs = sqlx::query("TRUNCATE TABLE knowledge_documents CASCADE")
        .execute(pool)
        .await
        .expect_err("truncate documents");
    let truncate_state = sqlstate(&truncate_docs);
    assert!(
        matches!(truncate_state.as_deref(), Some("42501" | "0A000")),
        "unexpected truncate error state {truncate_state:?}"
    );

    // History rows are append-only and cannot be deleted/truncated.
    let history_id = new_id();
    sqlx::query(
        "INSERT INTO knowledge_document_history ( \
            id, document_id, project_id, action, status_after, version, actor_type, actor_id, \
            actor_account_id, provenance \
         ) VALUES ($1, $2, $3, 'proposed', 'proposed', 1, 'user', $4, $5, '{}'::jsonb)",
    )
    .bind(history_id)
    .bind(proposed)
    .bind(project)
    .bind(account.to_string())
    .bind(account)
    .execute(pool)
    .await
    .expect("insert history");
    let history_update =
        sqlx::query("UPDATE knowledge_document_history SET action = 'approved' WHERE id = $1")
            .bind(history_id)
            .execute(pool)
            .await
            .expect_err("update history");
    assert_eq!(sqlstate(&history_update).as_deref(), Some("42501"));
    let history_delete = sqlx::query("DELETE FROM knowledge_document_history WHERE id = $1")
        .bind(history_id)
        .execute(pool)
        .await
        .expect_err("delete history");
    assert_eq!(sqlstate(&history_delete).as_deref(), Some("42501"));
    let history_truncate = sqlx::query("TRUNCATE TABLE knowledge_document_history")
        .execute(pool)
        .await
        .expect_err("truncate history");
    assert_eq!(sqlstate(&history_truncate).as_deref(), Some("42501"));

    db.cleanup().await.expect("cleanup");
}

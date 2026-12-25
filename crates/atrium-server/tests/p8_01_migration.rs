//! P8 migration `0018_brief.sql`: clean apply, idempotent re-apply, immutable revisions,
//! append-only reviews and same-project node link constraints (real Postgres).

#![allow(clippy::too_many_lines)]

mod support;

use std::collections::BTreeSet;

use atrium_server::db::migrations;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use support::db::migrated_test_db_or_skip;

fn sqlstate(error: &sqlx::Error) -> Option<String> {
    match error {
        sqlx::Error::Database(database_error) => {
            database_error.code().map(std::borrow::Cow::into_owned)
        }
        _ => None,
    }
}

async fn seed_base(pool: &PgPool) -> (Uuid, Uuid, Uuid, Uuid) {
    let account = Uuid::now_v7();
    sqlx::query("INSERT INTO accounts (id, email, display_name) VALUES ($1, 'p8-migration@example.test', 'P8 User')")
        .bind(account)
        .execute(pool)
        .await
        .expect("account");
    let project = Uuid::now_v7();
    sqlx::query("INSERT INTO projects (id, name, slug, created_by) VALUES ($1, 'Brief Project', 'p8-brief', $2)")
        .bind(project)
        .bind(account)
        .execute(pool)
        .await
        .expect("project");
    let task = Uuid::now_v7();
    sqlx::query("INSERT INTO tasks (id, project_id, title) VALUES ($1, $2, 'Existing task')")
        .bind(task)
        .bind(project)
        .execute(pool)
        .await
        .expect("task");
    let other_project = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, created_by) VALUES ($1, 'Other', 'p8-other', $2)",
    )
    .bind(other_project)
    .bind(account)
    .execute(pool)
    .await
    .expect("other project");
    (account, project, task, other_project)
}

#[tokio::test]
async fn brief_primary_is_unique_per_project_and_excludes_references() {
    let Some(db) = migrated_test_db_or_skip("brief_primary").await else {
        return;
    };
    let pool = db.pool();
    let (_, project, _, other) = seed_base(pool).await;
    let insert = "INSERT INTO brief_documents (id, project_id, title, is_primary, is_reference)
                  VALUES ($1, $2, 'Read-only', true, $3)";
    for id in [project, other] {
        sqlx::query(insert)
            .bind(Uuid::now_v7())
            .bind(id)
            .bind(false)
            .execute(pool)
            .await
            .unwrap();
    }
    for (reference, code) in [(false, "23505"), (true, "23514")] {
        let error = sqlx::query(insert)
            .bind(Uuid::now_v7())
            .bind(project)
            .bind(reference)
            .execute(pool)
            .await
            .unwrap_err();
        assert_eq!(
            error.as_database_error().unwrap().code().as_deref(),
            Some(code)
        );
    }
}

#[tokio::test]
async fn brief_migration_applies_cleanly_and_is_immutable_and_guarded() {
    let Some(db) = migrated_test_db_or_skip("brief_migration_applies_cleanly").await else {
        return;
    };
    let pool = db.pool();
    let applied: Vec<(i64, bool, String)> = sqlx::query_as(
        "SELECT version, success, description FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(pool)
    .await
    .expect("migrations");
    assert_eq!(applied.len(), migrations::embedded_versions().len());
    assert!(
        applied
            .iter()
            .any(|(v, ok, desc)| *v == 18 && *ok && desc == "brief")
    );

    let tables: BTreeSet<String> = sqlx::query_scalar(
        "SELECT table_name::text FROM information_schema.tables WHERE table_schema = 'public'",
    )
    .fetch_all(pool)
    .await
    .expect("tables")
    .into_iter()
    .collect();
    for table in [
        "brief_documents",
        "brief_revisions",
        "brief_node_links",
        "brief_links",
        "brief_reviews",
    ] {
        assert!(tables.contains(table), "missing table {table}");
    }
    let indexes: BTreeSet<String> =
        sqlx::query_scalar("SELECT indexname::text FROM pg_indexes WHERE schemaname = 'public'")
            .fetch_all(pool)
            .await
            .expect("indexes")
            .into_iter()
            .collect();
    for index in [
        "brief_revisions_brief_revision_key",
        "brief_node_links_brief_revision_node_key",
        "brief_links_brief_revision_target_key",
        "brief_documents_project_status_idx",
    ] {
        assert!(indexes.contains(index), "missing index {index}");
    }

    let (account, project, task, other_project) = seed_base(pool).await;
    let brief = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO brief_documents (id, project_id, title, description, graph, sketches, created_by, updated_by) \
         VALUES ($1, $2, 'Draft', 'Plain', $3, '[]'::jsonb, $4, $4)",
    )
    .bind(brief)
    .bind(project)
    .bind(json!({"nodes":[],"edges":[]}))
    .bind(account)
    .execute(pool)
    .await
    .expect("brief insert");
    let revision = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO brief_revisions (id, brief_id, project_id, revision, status, title, graph, sketches) \
         VALUES ($1, $2, $3, 1, 'draft', 'Draft', $4, '[]'::jsonb)",
    )
    .bind(revision)
    .bind(brief)
    .bind(project)
    .bind(json!({"nodes":[],"edges":[]}))
    .execute(pool)
    .await
    .expect("revision insert");

    // Immutable revision rejects UPDATE.
    let error = sqlx::query("UPDATE brief_revisions SET title = 'changed' WHERE id = $1")
        .bind(revision)
        .execute(pool)
        .await
        .expect_err("revision update rejected");
    assert_eq!(sqlstate(&error).as_deref(), Some("42501"));

    // Unique brief+revision.
    let error = sqlx::query(
        "INSERT INTO brief_revisions (id, brief_id, project_id, revision, status, title, graph, sketches) \
         VALUES ($1, $2, $3, 1, 'draft', 'Dup', $4, '[]'::jsonb)",
    )
    .bind(Uuid::now_v7())
    .bind(brief)
    .bind(project)
    .bind(json!({"nodes":[],"edges":[]}))
    .execute(pool)
    .await
    .expect_err("duplicate revision");
    assert_eq!(sqlstate(&error).as_deref(), Some("23505"));

    // Approved status requires approval fields.
    let error = sqlx::query("UPDATE brief_documents SET status = 'approved' WHERE id = $1")
        .bind(brief)
        .execute(pool)
        .await
        .expect_err("approved fields check");
    assert_eq!(sqlstate(&error).as_deref(), Some("23514"));

    // Node links reject cross-project task and allow same-project task.
    let link_id = Uuid::now_v7();
    let error = sqlx::query(
        "INSERT INTO brief_node_links (id, brief_id, project_id, revision, node_id, task_id, created_by) \
         VALUES ($1, $2, $3, 1, 'n1', $4, $5)",
    )
    .bind(Uuid::now_v7())
    .bind(brief)
    .bind(other_project)
    .bind(task)
    .bind(account)
    .execute(pool)
    .await
    .expect_err("cross-project brief link rejected");
    assert_eq!(sqlstate(&error).as_deref(), Some("23514"));
    sqlx::query(
        "INSERT INTO brief_node_links (id, brief_id, project_id, revision, node_id, task_id, created_by) \
         VALUES ($1, $2, $3, 1, 'n1', $4, $5)",
    )
    .bind(link_id)
    .bind(brief)
    .bind(project)
    .bind(task)
    .bind(account)
    .execute(pool)
    .await
    .expect("same-project node link");
    let error = sqlx::query(
        "INSERT INTO brief_node_links (id, brief_id, project_id, revision, node_id, task_id, created_by) \
         VALUES ($1, $2, $3, 1, 'n1', $4, $5)",
    )
    .bind(Uuid::now_v7())
    .bind(brief)
    .bind(project)
    .bind(task)
    .bind(account)
    .execute(pool)
    .await
    .expect_err("duplicate node link");
    assert_eq!(sqlstate(&error).as_deref(), Some("23505"));

    // Reviews require feedback for changes_requested and are append-only.
    let error = sqlx::query(
        "INSERT INTO brief_reviews (id, brief_id, project_id, revision, action, actor_account_id) \
         VALUES ($1, $2, $3, 1, 'changes_requested', $4)",
    )
    .bind(Uuid::now_v7())
    .bind(brief)
    .bind(project)
    .bind(account)
    .execute(pool)
    .await
    .expect_err("feedback required");
    assert_eq!(sqlstate(&error).as_deref(), Some("23514"));
    let review = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO brief_reviews (id, brief_id, project_id, revision, action, feedback, actor_account_id) \
         VALUES ($1, $2, $3, 1, 'changes_requested', 'Please clarify scope', $4)",
    )
    .bind(review)
    .bind(brief)
    .bind(project)
    .bind(account)
    .execute(pool)
    .await
    .expect("review insert");
    let error = sqlx::query("UPDATE brief_reviews SET feedback = 'changed' WHERE id = $1")
        .bind(review)
        .execute(pool)
        .await
        .expect_err("review update rejected");
    assert_eq!(sqlstate(&error).as_deref(), Some("42501"));

    // Re-applying 0018 SQL is idempotent and preserves data.
    sqlx::raw_sql(include_str!("../migrations/0018_brief.sql"))
        .execute(pool)
        .await
        .expect("reapply 0018");
    let title: String = sqlx::query_scalar("SELECT title FROM brief_documents WHERE id = $1")
        .bind(brief)
        .fetch_one(pool)
        .await
        .expect("brief preserved");
    assert_eq!(title, "Draft");
    db.run_migrations().await.expect("rerun no-op");
    db.cleanup().await.expect("cleanup");
}

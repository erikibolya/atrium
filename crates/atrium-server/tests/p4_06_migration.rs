//! P4-06 migration tests: clean apply, idempotent rerun, human-only decision constraint,
//! append-only decision trigger, render job idempotency/active uniqueness and command-kind
//! extension preserving P2/P3 kinds.

#![allow(clippy::too_many_lines)]

mod support;

use atrium_server::db::migrations;
use sqlx::Row;
use uuid::Uuid;

use support::db::migrated_test_db_or_skip;

const DESIGN_MIGRATION_SQL: &str = include_str!("../migrations/0012_design.sql");

async fn seed_account(pool: &sqlx::PgPool, email: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name, global_role, status) \
         VALUES ($1, $2, 'P406 Migration User', 'member', 'active')",
    )
    .bind(id)
    .bind(email)
    .execute(pool)
    .await
    .expect("insert account");
    id
}

async fn seed_project(pool: &sqlx::PgPool, slug: &str, created_by: Uuid) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, default_branch, created_by) \
         VALUES ($1, $2, $3, 'dev', $4)",
    )
    .bind(id)
    .bind(format!("Project {slug}"))
    .bind(slug)
    .bind(created_by)
    .execute(pool)
    .await
    .expect("insert project");
    id
}

async fn seed_study(
    pool: &sqlx::PgPool,
    project: Uuid,
    account: Uuid,
    slug: &str,
) -> (Uuid, Uuid, Uuid) {
    let task_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, kind, status) \
         VALUES ($1, $2, $3, 'design_study', 'backlog')",
    )
    .bind(task_id)
    .bind(project)
    .bind(format!("Design task {slug}"))
    .execute(pool)
    .await
    .expect("insert design task");
    let study_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO design_studies \
         (id, project_id, task_id, title, brief, status, state, created_by) \
         VALUES ($1, $2, $3, 'Checkout', 'Cleaner checkout', 'draft', 'draft', $4)",
    )
    .bind(study_id)
    .bind(project)
    .bind(task_id)
    .bind(account)
    .execute(pool)
    .await
    .expect("insert study");
    let round_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO design_rounds \
         (id, study_id, round_number, brief_snapshot, adapter, adapter_config, state, created_by) \
         VALUES ($1, $2, 1, 'Cleaner checkout', 'static-html', '{}'::jsonb, 'draft', $3)",
    )
    .bind(round_id)
    .bind(study_id)
    .bind(account)
    .execute(pool)
    .await
    .expect("insert round");
    (study_id, task_id, round_id)
}

#[tokio::test]
async fn design_migration_clean_rerun_and_constraints() {
    let Some(db) = migrated_test_db_or_skip("design_migration_clean_rerun_and_constraints").await
    else {
        return;
    };
    let versions = migrations::embedded_versions();
    assert!(versions.contains(&12), "0012_design must be embedded");
    // Clean apply via fixture; now replay 0012 verbatim to prove upgrade/rerun safety.
    sqlx::raw_sql(DESIGN_MIGRATION_SQL)
        .execute(db.pool())
        .await
        .expect("rerun 0012_design is idempotent");
    // Re-run the embedded migrator as well (no-op).
    migrations::run(db.pool()).await.expect("migrator rerun");

    let account = seed_account(db.pool(), "p406-mig@example.test").await;
    let project = seed_project(db.pool(), "p406-migration", account).await;
    let (study_id, _task_id, round_id) = seed_study(db.pool(), project, account, "a").await;

    // Decision human actor constraint: actor account required and actor_kind=user only.
    let decision_id = Uuid::now_v7();
    let reject_non_human = sqlx::query(
        "INSERT INTO design_decisions \
         (id, project_id, study_id, round_id, decision, verdict, actor_kind, actor_account_id, policy_snapshot) \
         VALUES ($1, $2, $3, $4, 'approve_brief', 'approve', 'agent', $5, '{}'::jsonb)",
    )
    .bind(decision_id)
    .bind(project)
    .bind(study_id)
    .bind(round_id)
    .bind(account)
    .execute(db.pool())
    .await;
    assert!(
        reject_non_human.is_err(),
        "non-human design decision must fail"
    );

    let reject_null_actor = sqlx::query(
        "INSERT INTO design_decisions \
         (id, project_id, study_id, round_id, decision, verdict, actor_account_id) \
         VALUES ($1, $2, $3, $4, 'approve_brief', 'approve', NULL)",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .bind(study_id)
    .bind(round_id)
    .execute(db.pool())
    .await;
    assert!(reject_null_actor.is_err(), "null human actor must fail");

    // Valid human decision inserts; UPDATE/DELETE/TRUNCATE are rejected by triggers.
    sqlx::query(
        "INSERT INTO design_decisions \
         (id, project_id, study_id, round_id, decision, verdict, actor_kind, actor_account_id, policy_snapshot) \
         VALUES ($1, $2, $3, $4, 'approve_brief', 'approve', 'user', $5, '{\"human_only\":true}'::jsonb)",
    )
    .bind(decision_id)
    .bind(project)
    .bind(study_id)
    .bind(round_id)
    .bind(account)
    .execute(db.pool())
    .await
    .expect("human decision insert");
    let update = sqlx::query("UPDATE design_decisions SET feedback = 'mutated' WHERE id = $1")
        .bind(decision_id)
        .execute(db.pool())
        .await;
    assert!(update.is_err(), "design_decisions must be immutable");
    let delete = sqlx::query("DELETE FROM design_decisions WHERE id = $1")
        .bind(decision_id)
        .execute(db.pool())
        .await;
    assert!(delete.is_err(), "design_decisions must not hard-delete");

    // Unique partial index: at most one approve_brief per study.
    let duplicate = sqlx::query(
        "INSERT INTO design_decisions \
         (id, project_id, study_id, round_id, decision, verdict, actor_kind, actor_account_id) \
         VALUES ($1, $2, $3, $4, 'approve_brief', 'approve', 'user', $5)",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .bind(study_id)
    .bind(round_id)
    .bind(account)
    .execute(db.pool())
    .await;
    assert!(duplicate.is_err(), "duplicate brief approval must fail");

    // Render job active uniqueness + idempotency key uniqueness + validation caps.
    let job_id = Uuid::now_v7();
    let insert_job = |id: Uuid, key: String, state: &'static str| {
        let pool = db.pool().clone();
        async move {
            sqlx::query(
                "INSERT INTO design_render_jobs \
                 (id, project_id, study_id, round_id, task_id, idempotency_key, plan_hash, request_id, \
                  study_revision, adapter, adapter_config, source_ref, variants, limits, output_prefix, \
                  state, created_by, finished_at) \
                 VALUES ($1, $2, $3, $4, (SELECT task_id FROM design_studies WHERE id = $3), $5, $6, $7, \
                         1, 'static-html', '{}'::jsonb, 'dev', '[{}]'::jsonb, '{}'::jsonb, 'out', $8, $9, \
                         CASE WHEN $8 IN ('succeeded','failed','cancelled') THEN now() ELSE NULL END)",
            )
            .bind(id)
            .bind(project)
            .bind(study_id)
            .bind(round_id)
            .bind(key)
            .bind("a".repeat(64))
            .bind(Uuid::now_v7())
            .bind(state)
            .bind(account)
            .execute(&pool)
            .await
        }
    };
    insert_job(job_id, "key-1".to_owned(), "queued")
        .await
        .expect("queued job insert");
    let duplicate_active = insert_job(Uuid::now_v7(), "key-2".to_owned(), "running").await;
    // queued job is active; second active job must be rejected by partial unique index.
    assert!(duplicate_active.is_err(), "only one active job per study");
    // Replaying same idempotency key fails unique constraint.
    let duplicate_key = insert_job(Uuid::now_v7(), "key-1".to_owned(), "failed").await;
    assert!(duplicate_key.is_err(), "idempotency key must be unique");

    // Migration widened/preserved worker command kinds including design.render and run_task.
    let constraints: Vec<String> = sqlx::query_scalar(
        "SELECT pg_get_constraintdef(oid) FROM pg_constraint \
         WHERE conname = 'worker_commands_kind_check' AND conrelid = 'worker_commands'::regclass",
    )
    .fetch_all(db.pool())
    .await
    .expect("kind constraint");
    assert_eq!(constraints.len(), 1);
    let definition = &constraints[0];
    for kind in [
        "'run_task'",
        "'merge_run'",
        "'opencode'",
        "'command'",
        "'git'",
        "'design.render'",
        "'worker.update'",
        "'checkout.sync'",
    ] {
        assert!(
            definition.contains(kind),
            "missing command kind {kind}: {definition}"
        );
    }

    // Read back study/round counts and clean up.
    let row = sqlx::query(
        "SELECT (SELECT count(*) FROM design_studies) AS studies, \
                (SELECT count(*) FROM design_rounds) AS rounds, \
                (SELECT count(*) FROM design_render_jobs) AS jobs",
    )
    .fetch_one(db.pool())
    .await
    .expect("counts");
    assert_eq!(row.get::<i64, _>("studies"), 1);
    assert_eq!(row.get::<i64, _>("rounds"), 1);
    assert_eq!(row.get::<i64, _>("jobs"), 1);
    let _ = round_id;
    db.cleanup().await.expect("cleanup");
}

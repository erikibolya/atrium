//! P5 migration `0013_visual.sql`: clean apply, upgrade from baseline/runtime/artifacts schema
//! with existing data, idempotent re-apply, constraints, immutability triggers and link checks.

#![allow(clippy::too_many_lines, clippy::type_complexity)]

mod support;

use std::collections::BTreeSet;

use atrium_server::db::migrations;
use serde_json::json;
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

async fn insert_base_rows(pool: &PgPool) -> (Uuid, Uuid, Uuid, Uuid, Uuid) {
    let account = new_id();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name) VALUES ($1, 'visual-migration@example.test', 'Visual User')",
    )
    .bind(account)
    .execute(pool)
    .await
    .expect("account");
    let project = new_id();
    sqlx::query("INSERT INTO projects (id, name, slug, created_by) VALUES ($1, 'Visual Project', 'visual-project', $2)")
        .bind(project)
        .bind(account)
        .execute(pool)
        .await
        .expect("project");
    let task = new_id();
    sqlx::query("INSERT INTO tasks (id, project_id, title) VALUES ($1, $2, 'Visual task')")
        .bind(task)
        .bind(project)
        .execute(pool)
        .await
        .expect("task");
    let run = new_id();
    sqlx::query("INSERT INTO runs (id, task_id, attempt_number) VALUES ($1, $2, 1)")
        .bind(run)
        .bind(task)
        .execute(pool)
        .await
        .expect("run");
    let artifact =
        insert_artifact(pool, project, Some(task), Some(run), account, "image/png").await;
    (account, project, task, run, artifact)
}

async fn insert_artifact(
    pool: &PgPool,
    project: Uuid,
    task: Option<Uuid>,
    run: Option<Uuid>,
    account: Uuid,
    mime: &str,
) -> Uuid {
    let id = new_id();
    let hex = format!("{:064x}", id.as_u128());
    let filename = match mime {
        "application/json" => "capture-trace.json",
        "video/mp4" => "capture.mp4",
        "image/png" => "capture.png",
        _ => "artifact.bin",
    };
    sqlx::query(
        "INSERT INTO artifacts (id, project_id, task_id, run_id, uploaded_by, filename, mime, \
         size_bytes, sha256, storage_key, kind, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, 32, $8, $9, 'capture_media', now())",
    )
    .bind(id)
    .bind(project)
    .bind(task)
    .bind(run)
    .bind(account)
    .bind(filename)
    .bind(mime)
    .bind(format!("sha256:{hex}"))
    .bind(format!("sha256/{}/{}/{}", &hex[0..2], &hex[2..4], hex))
    .execute(pool)
    .await
    .expect("insert artifact");
    id
}

#[allow(clippy::too_many_arguments)]
async fn insert_capture_and_round(
    pool: &PgPool,
    project: Uuid,
    task: Option<Uuid>,
    run: Option<Uuid>,
    account: Uuid,
    artifact: Uuid,
    kind: &str,
    round_kind: &str,
    round_number: i32,
    previous_round_id: Option<Uuid>,
) -> Result<(Uuid, Uuid), sqlx::Error> {
    let capture_id = new_id();
    let round_id = new_id();
    let mut tx = pool.begin().await?;
    let media_width = 1440;
    let media_height = 900;
    let duration = (kind == "video").then_some(5000_i64);
    sqlx::query(
        "INSERT INTO visual_captures (id, project_id, task_id, run_id, round_id, kind, source, \
         url, page_title, viewport_width, viewport_height, device_scale_factor, scroll_x, \
         scroll_y, media_artifact_id, media_width, media_height, duration_ms, fps, frame_count, \
         summary, source_client, created_by_kind, created_by_id, created_by_account_id, \
         created_at, submitted_at) \
         VALUES ($1, $2, $3, $4, $5, $6, 'extension', 'https://example.test', 'Page', 1440, 900, \
         1.0, 0.0, 0.0, $7, $8, $9, $10, $11, $12, 'summary', 'test', 'user', $13, $14, now(), now())",
    )
    .bind(capture_id)
    .bind(project)
    .bind(task)
    .bind(run)
    .bind(round_id)
    .bind(kind)
    .bind(artifact)
    .bind(media_width)
    .bind(media_height)
    .bind(duration)
    .bind(duration.map(|_| 30.0_f64))
    .bind(duration.map(|_| 150_i64))
    .bind(account.to_string())
    .bind(account)
    .execute(tx.as_mut())
    .await?;
    sqlx::query(
        "INSERT INTO visual_rounds (id, project_id, task_id, run_id, capture_id, kind, \
         round_number, previous_round_id, summary, status, source_client, created_by_kind, \
         created_by_id, created_by_account_id, created_at, submitted_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'round summary', 'submitted', 'test', 'user', \
         $9, $10, now(), now())",
    )
    .bind(round_id)
    .bind(project)
    .bind(task)
    .bind(run)
    .bind(capture_id)
    .bind(round_kind)
    .bind(round_number)
    .bind(previous_round_id)
    .bind(account.to_string())
    .bind(account)
    .execute(tx.as_mut())
    .await?;
    tx.commit().await?;
    Ok((capture_id, round_id))
}

async fn insert_annotation(
    pool: &PgPool,
    capture_id: Uuid,
    round_id: Uuid,
    ordinal: i32,
    geometry: serde_json::Value,
) -> Result<Uuid, sqlx::Error> {
    let id = new_id();
    sqlx::query(
        "INSERT INTO visual_annotations (id, capture_id, round_id, ordinal, shape_type, geometry, \
         style, note, author_kind, author_id, created_at) \
         VALUES ($1, $2, $3, $4, 'rectangle', $5, \
         '{\"color\":\"#14B8A6\",\"stroke_width\":0.003,\"opacity\":1}'::jsonb, 'note', 'user', \
         '00000000-0000-7000-8000-000000000001', now())",
    )
    .bind(id)
    .bind(capture_id)
    .bind(round_id)
    .bind(ordinal)
    .bind(geometry)
    .execute(pool)
    .await?;
    Ok(id)
}

#[tokio::test]
async fn upgrade_from_0088_retains_intake_and_proof_without_inventing_a_source_or_manifest() {
    let Some(db) = empty_test_db_or_skip("visual_upgrade_sources_0088").await else {
        return;
    };
    let pool = db.pool();
    let legacy = sqlx::migrate::Migrator::with_migrations(
        migrations::MIGRATOR
            .iter()
            .take_while(|m| m.version <= 88)
            .cloned()
            .collect(),
    );
    legacy.run(pool).await.unwrap();
    let (owner, project, task, run, _) = insert_base_rows(pool).await;
    let media = insert_artifact(pool, project, None, None, owner, "image/png").await;
    let (capture, original) = insert_capture_and_round(
        pool,
        project,
        None,
        None,
        owner,
        media,
        "screenshot",
        "intake",
        1,
        None,
    )
    .await
    .unwrap();
    let intake = new_id();
    let proof = new_id();
    sqlx::query(
        "INSERT INTO visual_rounds
          (id,project_id,task_id,capture_id,kind,round_number,created_by_kind,created_by_id,created_by_account_id)
         VALUES ($1,$2,$3,$4,'intake',1,'user',$5::uuid::text,$5)",
    )
    .bind(intake).bind(project).bind(task).bind(capture).bind(owner)
    .execute(pool).await.unwrap();
    sqlx::query(
        "INSERT INTO visual_task_links
          (id,project_id,task_id,capture_id,round_id,kind,created_by_account_id)
         VALUES ($1,$2,$3,$4,$5,'created_task',$6)",
    )
    .bind(new_id())
    .bind(project)
    .bind(task)
    .bind(capture)
    .bind(intake)
    .bind(owner)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO visual_rounds
          (id,project_id,task_id,capture_id,kind,round_number,run_id,previous_round_id,created_by_kind,created_by_id)
         VALUES ($1,$2,$3,$4,'proof',2,$5,$6,'worker',$7)",
    )
    .bind(proof).bind(project).bind(task).bind(capture).bind(run).bind(intake)
    .bind(new_id().to_string()).execute(pool).await.unwrap();
    sqlx::query(
        "INSERT INTO visual_proof_round_metadata(round_id,project_id,task_id,run_id) VALUES ($1,$2,$3,$4)",
    )
    .bind(proof).bind(project).bind(task).bind(run)
    .execute(pool).await.unwrap();
    for _ in 0..2 {
        migrations::run(pool).await.unwrap();
        let preserved: bool = sqlx::query_scalar(
            "SELECT c.round_id=$1 AND c.media_artifact_id=$2 AND l.source_round_id IS NULL
               AND p.artifact_refs IS NULL AND p.submission_sha256 IS NULL
               AND r.capture_review_sha256 IS NULL AND r.merge_evidence_held_at IS NULL
               AND (SELECT count(*) FROM task_capture_inputs i WHERE i.task_id=l.task_id)=1
               AND NOT EXISTS(SELECT FROM task_evidence_holds h WHERE h.task_id=l.task_id)
             FROM visual_captures c JOIN visual_task_links l ON l.capture_id=c.id
             JOIN visual_proof_round_metadata p ON p.task_id=l.task_id
             JOIN runs r ON r.id=p.run_id
             WHERE l.round_id=$3 AND p.round_id=$4 AND r.id=$5",
        )
        .bind(original)
        .bind(media)
        .bind(intake)
        .bind(proof)
        .bind(run)
        .fetch_one(pool)
        .await
        .unwrap();
        assert!(preserved);
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn visual_migration_applies_cleanly_and_data_is_immutable() {
    let Some(db) =
        migrated_test_db_or_skip("visual_migration_applies_cleanly_and_data_is_immutable").await
    else {
        return;
    };
    let pool = db.pool();
    let applied: Vec<(i64, bool, String)> = sqlx::query_as(
        "SELECT version, success, description FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(pool)
    .await
    .expect("migrations");
    let embedded = migrations::embedded_versions();
    assert_eq!(applied.len(), embedded.len());
    assert!(
        applied
            .iter()
            .any(|(version, success, description)| *version == 13
                && *success
                && description == "visual")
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
        "visual_captures",
        "visual_rounds",
        "visual_annotations",
        "visual_round_artifacts",
        "visual_trace_metadata",
        "visual_derived_artifacts",
        "visual_comments",
        "visual_confirmations",
        "visual_task_links",
        "visual_idempotency_keys",
        "notifications",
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
        "visual_rounds_task_round_number_key",
        "visual_captures_project_created_idx",
        "visual_annotations_ordinal_key",
        "notifications_account_dedupe_key",
    ] {
        assert!(indexes.contains(index), "missing index {index}");
    }

    let (account, project, task, run, artifact) = insert_base_rows(pool).await;
    let (capture_id, round_id) = insert_capture_and_round(
        pool,
        project,
        Some(task),
        None,
        account,
        artifact,
        "screenshot",
        "intake",
        1,
        None,
    )
    .await
    .expect("insert capture + round");
    let annotation_id = insert_annotation(
        pool,
        capture_id,
        round_id,
        0,
        json!({"type": "rectangle", "x": 0.1, "y": 0.2, "width": 0.3, "height": 0.4}),
    )
    .await
    .expect("insert annotation");
    sqlx::query(
        "INSERT INTO visual_round_artifacts (round_id, ordinal, kind, artifact_id) \
         VALUES ($1, 0, 'screenshot', $2)",
    )
    .bind(round_id)
    .bind(artifact)
    .execute(pool)
    .await
    .expect("round artifact");

    // Submitted captures/rounds/annotations reject UPDATE.
    let error = sqlx::query("UPDATE visual_captures SET summary = 'changed' WHERE id = $1")
        .bind(capture_id)
        .execute(pool)
        .await
        .expect_err("capture update rejected");
    assert_eq!(sqlstate(&error).as_deref(), Some("42501"));
    let error = sqlx::query("UPDATE visual_rounds SET summary = 'changed' WHERE id = $1")
        .bind(round_id)
        .execute(pool)
        .await
        .expect_err("round update rejected");
    assert_eq!(sqlstate(&error).as_deref(), Some("42501"));
    let error = sqlx::query("UPDATE visual_annotations SET note = 'changed' WHERE id = $1")
        .bind(annotation_id)
        .execute(pool)
        .await
        .expect_err("annotation update rejected");
    assert_eq!(sqlstate(&error).as_deref(), Some("42501"));

    // Annotation geometry bounds are enforced by DB trigger.
    let error = insert_annotation(
        pool,
        capture_id,
        round_id,
        1,
        json!({"type": "rectangle", "x": 0.9, "y": 0.2, "width": 0.5, "height": 0.4}),
    )
    .await
    .expect_err("out of bounds annotation rejected");
    assert_eq!(sqlstate(&error).as_deref(), Some("23514"));
    let error = insert_annotation(
        pool,
        capture_id,
        round_id,
        1,
        json!({"type": "rectangle", "x": 0.0, "y": 0.0, "width": 0.0, "height": 0.4}),
    )
    .await
    .expect_err("zero-size annotation rejected");
    assert_eq!(sqlstate(&error).as_deref(), Some("23514"));

    // Duplicate annotation id rejected; duplicate round number per task rejected.
    let duplicate_id = new_id();
    let _ = duplicate_id;
    let error = sqlx::query(
        "INSERT INTO visual_annotations (id, capture_id, round_id, ordinal, shape_type, geometry, \
         style, author_kind, author_id) VALUES ($1, $2, $3, 5, 'rectangle', $4, \
         '{\"color\":\"#14B8A6\",\"stroke_width\":0.003,\"opacity\":1}'::jsonb, 'user', 'u')",
    )
    .bind(annotation_id)
    .bind(capture_id)
    .bind(round_id)
    .bind(json!({"type": "rectangle", "x": 0.1, "y": 0.1, "width": 0.2, "height": 0.2}))
    .execute(pool)
    .await
    .expect_err("duplicate annotation id");
    assert_eq!(sqlstate(&error).as_deref(), Some("23505"));

    let artifact2 = insert_artifact(pool, project, Some(task), None, account, "image/png").await;
    let error = insert_capture_and_round(
        pool,
        project,
        Some(task),
        None,
        account,
        artifact2,
        "screenshot",
        "revision",
        1,
        None,
    )
    .await
    .expect_err("duplicate round number");
    assert_eq!(sqlstate(&error).as_deref(), Some("23505"));

    // Cross-project task/capture link rejected.
    let other_project = new_id();
    sqlx::query("INSERT INTO projects (id, name, slug, created_by) VALUES ($1, 'Other', 'other-visual', $2)")
        .bind(other_project)
        .bind(account)
        .execute(pool)
        .await
        .expect("other project");
    let other_artifact =
        insert_artifact(pool, other_project, None, None, account, "image/png").await;
    let error = insert_capture_and_round(
        pool,
        other_project,
        Some(task),
        None,
        account,
        other_artifact,
        "screenshot",
        "intake",
        1,
        None,
    )
    .await
    .expect_err("cross-project task link rejected");
    assert_eq!(sqlstate(&error).as_deref(), Some("23514"));

    // Proof round requires task_id and run_id; valid proof round chains after round 1.
    let video_artifact =
        insert_artifact(pool, project, Some(task), Some(run), account, "video/mp4").await;
    let error = insert_capture_and_round(
        pool,
        project,
        Some(task),
        Some(run),
        account,
        video_artifact,
        "video",
        "proof",
        2,
        Some(round_id),
    )
    .await;
    // Capture run_id set, task matches; video capture media is video; proof round links run.
    assert!(error.is_ok(), "valid proof round chain failed: {error:?}");

    // Check comments target consistency and notification dedupe.
    let comment_id = new_id();
    sqlx::query(
        "INSERT INTO visual_comments (id, project_id, target_kind, target_id, author_account_id, body, created_at, updated_at) \
         VALUES ($1, $2, 'task', $3, $4, 'hello', now(), now())",
    )
    .bind(comment_id)
    .bind(project)
    .bind(task)
    .bind(account)
    .execute(pool)
    .await
    .expect("insert comment");
    let error = sqlx::query(
        "INSERT INTO visual_comments (id, project_id, target_kind, target_id, author_account_id, body) \
         VALUES ($1, $2, 'task', $3, $4, 'cross')",
    )
    .bind(new_id())
    .bind(other_project)
    .bind(task)
    .bind(account)
    .execute(pool)
    .await
    .expect_err("cross-project comment target rejected");
    assert_eq!(sqlstate(&error).as_deref(), Some("23514"));

    let notification_id = new_id();
    sqlx::query(
        "INSERT INTO notifications (id, account_id, project_id, kind, title, summary, dedupe_key) \
         VALUES ($1, $2, $3, 'proof_ready', 'Proof ready', 'Summary', 'proof:1')",
    )
    .bind(notification_id)
    .bind(account)
    .bind(project)
    .execute(pool)
    .await
    .expect("insert notification");
    let error = sqlx::query(
        "INSERT INTO notifications (id, account_id, project_id, kind, title, summary, dedupe_key) \
         VALUES ($1, $2, $3, 'proof_ready', 'Proof ready', 'Summary', 'proof:1')",
    )
    .bind(new_id())
    .bind(account)
    .bind(project)
    .execute(pool)
    .await
    .expect_err("notification dedupe");
    assert_eq!(sqlstate(&error).as_deref(), Some("23505"));

    // Re-applying 0013 SQL is idempotent and preserves data.
    sqlx::raw_sql(include_str!("../migrations/0013_visual.sql"))
        .execute(pool)
        .await
        .expect("reapply visual migration");
    let title: String = sqlx::query_scalar("SELECT page_title FROM visual_captures WHERE id = $1")
        .bind(capture_id)
        .fetch_one(pool)
        .await
        .expect("capture preserved");
    assert_eq!(title, "Page");
    let note: Option<String> = sqlx::query_scalar("SELECT body FROM visual_comments WHERE id = $1")
        .bind(comment_id)
        .fetch_one(pool)
        .await
        .expect("comment preserved");
    assert_eq!(note.as_deref(), Some("hello"));
    db.run_migrations().await.expect("migration rerun no-op");

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn visual_migration_upgrades_existing_artifact_schema() {
    let Some(db) =
        empty_test_db_or_skip("visual_migration_upgrades_existing_artifact_schema").await
    else {
        return;
    };
    let pool = db.pool();
    sqlx::raw_sql(include_str!("../migrations/0001_baseline.sql"))
        .execute(pool)
        .await
        .expect("baseline");
    sqlx::raw_sql(include_str!("../migrations/0002_runtime.sql"))
        .execute(pool)
        .await
        .expect("runtime");
    sqlx::raw_sql(include_str!("../migrations/0003_artifacts.sql"))
        .execute(pool)
        .await
        .expect("artifacts");
    let before: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('public.visual_captures')::text")
            .fetch_one(pool)
            .await
            .expect("to_regclass");
    assert!(before.is_none());
    let (account, project, task, run, artifact) = insert_base_rows(pool).await;
    // Apply additive 0013 alone on top of baseline/runtime/artifacts.
    sqlx::raw_sql(include_str!("../migrations/0013_visual.sql"))
        .execute(pool)
        .await
        .expect("apply 0013 visual SQL");
    let after: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('public.visual_captures')::text")
            .fetch_one(pool)
            .await
            .expect("to_regclass after");
    assert!(after.is_some());
    let task_title: String = sqlx::query_scalar("SELECT title FROM tasks WHERE id = $1")
        .bind(task)
        .fetch_one(pool)
        .await
        .expect("task preserved");
    assert_eq!(task_title, "Visual task");
    let run_attempt: i32 = sqlx::query_scalar("SELECT attempt_number FROM runs WHERE id = $1")
        .bind(run)
        .fetch_one(pool)
        .await
        .expect("run preserved");
    assert_eq!(run_attempt, 1);
    let (capture_id, _) = insert_capture_and_round(
        pool,
        project,
        Some(task),
        None,
        account,
        artifact,
        "screenshot",
        "intake",
        1,
        None,
    )
    .await
    .expect("capture after upgrade");
    let row = sqlx::query("SELECT project_id, kind FROM visual_captures WHERE id = $1")
        .bind(capture_id)
        .fetch_one(pool)
        .await
        .expect("capture row");
    let row_project: Uuid = row.try_get("project_id").unwrap();
    assert_eq!(row_project, project);
    // Re-apply 0013 to verify upgrade idempotency.
    sqlx::raw_sql(include_str!("../migrations/0013_visual.sql"))
        .execute(pool)
        .await
        .expect("reapply 0013");
    db.cleanup().await.expect("cleanup");
}

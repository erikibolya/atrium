//! A row lock keeps the evidence stable but cannot stop the retention clock.
use super::*;
use atrium_server::auth::ManualClock;
use std::sync::Arc;
use support::db::{during_write, expire_during_write};

#[tokio::test]
async fn completed_rebuild_rechecks_its_files_on_one_connection() {
    completed_rebuild(false).await;
}

#[tokio::test]
async fn preview_expiring_during_completed_rebuild_replay_cannot_close_a_new_request() {
    completed_rebuild(true).await;
}

async fn completed_rebuild(expire: bool) {
    let Some(db) = migrated_test_db_or_skip("completed_rebuild_recheck").await else {
        return;
    };
    let clock = Arc::new(ManualClock::new(OffsetDateTime::now_utc()));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock.clone());
    let work = Work::create(&app).await;
    work.restore(&app, true).await;
    let post = async || {
        send_rebuild(
            &app,
            with_idem(work.admin.mutation_headers(), "another-rebuild"),
            work.project,
            work.rendered.variant_id,
        )
        .await
    };
    if expire {
        let current: Uuid =
            sqlx::query_scalar("SELECT preview_artifact_id FROM design_variants WHERE id=$1")
                .bind(work.rendered.variant_id)
                .fetch_one(&app.pool)
                .await
                .unwrap();
        let response = expire_during_write(
            &app.pool,
            &clock,
            current,
            "preview_rebuild_idempotency_keys",
            post(),
        )
        .await;
        assert_eq!(response.status, StatusCode::CONFLICT);
        assert_eq!(
            capture::count_rows(&app.pool, "preview_rebuild_idempotency_keys").await,
            0
        );
    }
    let response = support::db::with_one_connection(&app.pool, post()).await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["replayed"], !expire);
    assert_eq!(
        preview_job_count(&app, work.rendered.variant_id).await,
        if expire { 2 } else { 1 }
    );
    assert_eq!(
        capture::count_rows(&app.pool, "preview_rebuild_idempotency_keys").await,
        1
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn completed_rebuild_cannot_hide_a_lost_screenshot_link() {
    let Some(db) = migrated_test_db_or_skip("completed_rebuild_link").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    work.restore(&app, true).await;
    sqlx::query("UPDATE design_variants SET screenshot_artifact_id=NULL WHERE id=$1")
        .bind(work.rendered.variant_id)
        .execute(&app.pool)
        .await
        .unwrap();
    assert!(work.claim(&app, "run_task").await.is_none());
    // The full original file list is still available in the receipt. A new
    // request must actually restore the live links before re-admission.
    work.restore(&app, true).await;
    assert_eq!(preview_job_count(&app, work.rendered.variant_id).await, 2);
    let current: Uuid =
        sqlx::query_scalar("SELECT screenshot_artifact_id FROM design_variants WHERE id=$1")
            .bind(work.rendered.variant_id)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    let command = work.claim(&app, "run_task").await.unwrap();
    assert!(
        command["payload"]["agent_prompt"]["text"]
            .as_str()
            .unwrap()
            .contains(&current.to_string())
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn explicit_handoff_replay_yields_to_a_locked_implementation_or_handoff() {
    let Some(db) = migrated_test_db_or_skip("handoff_replay_lock").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let path = p406::study_child_url(work.project, work.rendered.study_id, "/decision-handoff");
    let post = async || {
        send_json(
            &app,
            Method::POST,
            &path,
            p406::with_idempotency(work.admin.mutation_headers(), "handoff-replay"),
            Some(&json!({})),
        )
        .await
    };
    for (index, lock) in [
        "SELECT id FROM tasks WHERE id=$1 FOR UPDATE",
        "SELECT id FROM design_handoffs WHERE implementation_task_id=$1 FOR UPDATE",
    ]
    .into_iter()
    .enumerate()
    {
        let mut writer = app.pool.begin().await.unwrap();
        sqlx::query(lock)
            .bind(work.task)
            .fetch_one(writer.as_mut())
            .await
            .unwrap();
        let response = tokio::time::timeout(std::time::Duration::from_secs(3), post())
            .await
            .expect("handoff replay waited in reverse lock order");
        assert_eq!(response.status, StatusCode::CONFLICT, "{}", response.text);
        assert!(response.body.get("implementation_task").is_none());
        assert_eq!(
            capture::count_rows(&app.pool, "design_handoff_idempotency_keys").await,
            i64::try_from(index).unwrap()
        );
        let read = send_json(&app, Method::GET, &path, work.admin.read_headers(), None).await;
        assert_eq!(read.status, StatusCode::OK, "{}", read.text);
        assert_eq!(read.body["handoff"]["pending_rebuild"], false);
        writer.rollback().await.unwrap();
        let response = post().await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(response.body["implementation_task"]["id"], json!(work.task));
    }
    assert_eq!(
        capture::count_rows(&app.pool, "design_handoff_idempotency_keys").await,
        1
    );
    assert!(work.claim(&app, "run_task").await.is_some());
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn preview_removed_during_ops_recovery_cannot_commit_a_refunded_retry_or_receipt() {
    let Some(db) = migrated_test_db_or_skip("ops_recovery_refresh").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let owner = p207::login(&app, "p406-owner@example.test").await;
    let command = work.claim(&app, "run_task").await.unwrap();
    let run: Uuid = serde_json::from_value(command["run_id"].clone()).unwrap();
    sqlx::query(
        "UPDATE worker_commands SET status='failed',finished_at=now() WHERE run_id=$1 RETURNING id",
    )
    .bind(run)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    let post = async || {
        send_json(
            &app,
            Method::POST,
            &format!("/api/v1/ops/actions/runs/{run}/recover"),
            with_idem(owner.mutation_headers(), "ops-recovery-evidence"),
            Some(&json!({"reason_code":"incident","note":"restore an interrupted run"})),
        )
        .await
    };
    let mut restore = None;
    // The orphan transition writes its own audit before re-admission.
    // Pause on insertion of the replacement command, after checking inputs.
    let response = during_write(&app.pool, "worker_commands", post(), async {
        restore = Some(app.lose_blob(work.rendered.preview_artifact_id).await);
    })
    .await;
    assert_eq!(response.status, StatusCode::CONFLICT, "{}", response.text);
    let rolled_back:bool=sqlx::query_scalar(
        "SELECT t.status='running' AND t.attempts_used=1 AND t.infra_attempts=0 AND
          r.status IN ('running','starting') AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=t.id AND status='queued')
          AND NOT EXISTS(SELECT FROM audit_events WHERE action='ops.run_recovered')
         FROM tasks t JOIN runs r ON r.task_id=t.id WHERE r.id=$1")
        .bind(run).fetch_one(&app.pool).await.unwrap();
    assert!(rolled_back);
    restore.unwrap()();
    let fresh = post().await;
    assert_eq!(fresh.status, StatusCode::OK, "{}", fresh.text);
    assert_eq!(fresh.body["replayed"], false);
    assert_eq!(fresh.body["attempts_used"], 0);
    assert_eq!(fresh.body["infra_attempts"], 1);
    assert!(fresh.body["new_command_id"].is_string());
    assert_eq!(post().await.body, fresh.body);
    assert!(work.claim(&app, "run_task").await.is_some());
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn delayed_recovery_scan_cannot_report_or_dispatch_after_manager_demotion() {
    let Some(db) = migrated_test_db_or_skip("delayed_design_scan").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    work.lose_preview(&app).await;
    let response = during_write(&app.pool, "audit_events",
        send_scan(&app,work.admin.mutation_headers(),work.project),async {
            sqlx::query("UPDATE project_memberships SET role='member' WHERE project_id=$1 AND role='manager' RETURNING account_id")
                .bind(work.project).fetch_one(&app.pool).await.unwrap();
        }).await;
    assert_eq!(response.status, StatusCode::FORBIDDEN);
    let clean:bool = sqlx::query_scalar(
        "SELECT NOT EXISTS(SELECT FROM preview_rebuild_jobs)
           AND NOT EXISTS(SELECT FROM events WHERE type='preview.artifact.missing_detected')
           AND NOT EXISTS(SELECT FROM audit_events WHERE action='preview.artifact.missing_detected')")
        .fetch_one(&app.pool).await.unwrap();
    assert!(clean);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn preview_expiring_during_explicit_handoff_does_not_save_a_stale_receipt() {
    delayed_handoff(false).await;
}

#[tokio::test]
async fn preview_removed_during_explicit_handoff_does_not_save_a_stale_receipt() {
    delayed_handoff(true).await;
}

async fn delayed_handoff(remove: bool) {
    let Some(db) = migrated_test_db_or_skip("expiring_design_receipt").await else {
        return;
    };
    let clock = Arc::new(ManualClock::new(OffsetDateTime::now_utc()));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock.clone());
    let work = Work::create(&app).await;
    let url = p406::study_child_url(work.project, work.rendered.study_id, "/decision-handoff");
    let post = async || {
        send_json(
            &app,
            Method::POST,
            &url,
            p406::with_idempotency(work.admin.mutation_headers(), "explicit-handoff"),
            Some(&json!({})),
        )
        .await
    };
    let response = if remove {
        during_write(
            &app.pool,
            "design_handoff_idempotency_keys",
            post(),
            work.lose_preview(&app),
        )
        .await
    } else {
        expire_during_write(
            &app.pool,
            &clock,
            work.rendered.preview_artifact_id,
            "design_handoff_idempotency_keys",
            post(),
        )
        .await
    };
    assert_eq!(response.status, StatusCode::CONFLICT);
    assert_eq!(
        capture::count_rows(&app.pool, "design_handoff_idempotency_keys").await,
        0
    );
    // On a fresh request the expired file is already missing. Return the
    // existing implementation with a rebuild warning, including on replay.
    for _ in 0..2 {
        let response = post().await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(response.body["handoff"]["pending_rebuild"], true);
        assert_eq!(response.body["implementation_task"]["id"], json!(work.task));
    }
    assert_eq!(
        capture::count_rows(&app.pool, "design_handoff_idempotency_keys").await,
        1
    );
    assert_eq!(capture::count_rows(&app.pool, "design_handoffs").await, 1);
    assert!(work.claim(&app, "run_task").await.is_none());
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_expiring_during_rebuild_acknowledgement_rolls_back_dispatch() {
    let Some(db) = migrated_test_db_or_skip("expiring_rebuild_capture").await else {
        return;
    };
    let clock = Arc::new(ManualClock::new(OffsetDateTime::now_utc()));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock.clone());
    let work = Work::create(&app).await;
    let upload = capture::upload_capture(
        &app,
        work.project,
        &work.admin.mutation_headers(),
        &capture::screenshot_metadata(320, 200, vec![]),
        Some(&capture::png_bytes(320, 200, 0)),
        None,
        None,
        "required.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(upload.status, StatusCode::OK, "{}", upload.text);
    let source = &upload.body["capture"];
    let asset: Uuid = serde_json::from_value(source["media"]["artifact_id"].clone()).unwrap();
    sqlx::query("UPDATE design_studies SET source_capture_id=$2,source_round_id=$3 WHERE id=$1")
        .bind(work.rendered.study_id)
        .bind(serde_json::from_value::<Uuid>(source["id"].clone()).unwrap())
        .bind(serde_json::from_value::<Uuid>(source["round_id"].clone()).unwrap())
        .execute(&app.pool)
        .await
        .unwrap();
    let post = async || {
        send_rebuild(
            &app,
            with_idem(work.admin.mutation_headers(), "expiring-rebuild"),
            work.project,
            work.rendered.variant_id,
        )
        .await
    };
    let response = expire_during_write(
        &app.pool,
        &clock,
        asset,
        "preview_rebuild_idempotency_keys",
        post(),
    )
    .await;
    assert_eq!(response.status, StatusCode::CONFLICT);
    assert_eq!(
        capture::count_rows(&app.pool, "preview_rebuild_idempotency_keys").await,
        0
    );
    assert_eq!(preview_job_count(&app, work.rendered.variant_id).await, 0);
    assert_eq!(
        worker_command_count_for_project(&app, work.project).await,
        1
    );
    let original:bool=sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM worker_commands WHERE kind='run_task' AND task_id=$1 AND status='queued')=1
           AND (SELECT count(*) FROM budget_reservations WHERE task_id=$1 AND status='active')=1
           AND NOT EXISTS(SELECT FROM audit_events WHERE action LIKE 'preview.rebuild.%')
           AND NOT EXISTS(SELECT FROM events WHERE type LIKE 'preview.rebuild.%')")
        .bind(work.task).fetch_one(&app.pool).await.unwrap();
    assert!(original);
    assert_eq!(post().await.status, StatusCode::NOT_FOUND);
    sqlx::query("UPDATE artifacts SET retention_until=NULL WHERE id=$1")
        .bind(asset)
        .execute(&app.pool)
        .await
        .unwrap();
    for replay in [false, true] {
        let response = post().await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(response.body["replayed"], replay);
        assert_eq!(preview_job_count(&app, work.rendered.variant_id).await, 1);
        assert_eq!(
            worker_command_count_for_project(&app, work.project).await,
            2
        );
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn delayed_rebuild_requires_the_original_active_session_before_acknowledgement() {
    delayed_receipt(true).await;
}

#[tokio::test]
async fn delayed_explicit_handoff_requires_the_original_active_session_before_returning_task_data()
{
    delayed_receipt(false).await;
}

async fn delayed_receipt(rebuild: bool) {
    let Some(db) = migrated_test_db_or_skip("delayed_design_receipt").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let (path, table) = if rebuild {
        (
            rebuild_url(work.project, work.rendered.variant_id),
            "preview_rebuild_idempotency_keys",
        )
    } else {
        (
            p406::study_child_url(work.project, work.rendered.study_id, "/decision-handoff"),
            "design_handoff_idempotency_keys",
        )
    };
    let headers = p406::with_idempotency(work.admin.mutation_headers(), "delayed-design-receipt");
    let body = json!({});
    let response = during_write(
        &app.pool,
        table,
        send_json(&app, Method::POST, &path, headers, Some(&body)),
        async {
            sqlx::query("UPDATE sessions SET revoked_at=now() WHERE revoked_at IS NULL")
                .execute(&app.pool)
                .await
                .unwrap();
        },
    )
    .await;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    assert!(response.body.get("implementation_task").is_none());
    let intact:bool = sqlx::query_scalar(
        "SELECT NOT EXISTS(SELECT FROM preview_rebuild_idempotency_keys)
            AND NOT EXISTS(SELECT FROM preview_rebuild_jobs)
            AND NOT EXISTS(SELECT FROM design_handoff_idempotency_keys)
            AND NOT EXISTS(SELECT FROM worker_commands WHERE kind='design.render' AND status='queued')
            AND EXISTS(SELECT FROM budget_reservations WHERE task_id=$1 AND status='active')")
        .bind(work.task).fetch_one(&app.pool).await.unwrap();
    assert!(intact);
    assert!(work.claim(&app, "run_task").await.is_some());
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn upload_expiring_during_rebuild_preserves_the_original_publication() {
    let Some(db) = migrated_test_db_or_skip("expiring_rebuild_output").await else {
        return;
    };
    let clock = Arc::new(ManualClock::new(OffsetDateTime::now_utc()));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock.clone());
    let work = Work::create(&app).await;
    let variant = &work.rendered;
    let original = async || {
        sqlx::query_as::<_,(Value,Value,Value)>(
            "SELECT to_jsonb(v),h.selected_snapshot,t.design_review_refs FROM design_variants v
             JOIN design_handoffs h ON h.variant_id=v.id JOIN tasks t ON t.id=h.implementation_task_id WHERE t.id=$1")
            .bind(work.task).fetch_one(&app.pool).await.unwrap()
    };
    let before = original().await;
    let started = send_rebuild(
        &app,
        work.admin.mutation_headers(),
        work.project,
        variant.variant_id,
    )
    .await;
    assert_eq!(started.status, StatusCode::OK, "{}", started.text);
    let command = p406::claim_design_render(&app, &variant.token, variant.worker_id).await;
    let result = p407::upload_rebuild(
        &app,
        &variant.token,
        &command,
        b"<html>Replacement</html>",
        &variant.screenshot_png,
        &[],
    )
    .await;
    let id: Uuid = serde_json::from_value(command["command_id"].clone()).unwrap();
    let output: Uuid = sqlx::query_scalar(
        "SELECT id FROM artifacts WHERE worker_command_id=$1 AND kind='screenshot'",
    )
    .bind(id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    for replay in [false, true] {
        let request = p406::send_command_result(
            &app,
            &variant.token,
            variant.worker_id,
            &command,
            "succeeded",
            Some(result.clone()),
            None,
        );
        let response = if replay {
            request.await
        } else {
            expire_during_write(&app.pool, &clock, output, "design_variants", request).await
        };
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(
            response.header("x-atrium-idempotent-replay"),
            replay.then_some("true")
        );
        assert_eq!(original().await, before);
    }
    let saved: bool = sqlx::query_scalar(
        "SELECT c.status='failed' AND c.result->>'status'='succeeded' AND b.state='failed'
             AND b.failure_code='artifact_io_failed' AND b.failure_class='infrastructure'
             AND b.attempt=1 AND b.retryable AND b.content_hash_equivalent IS NULL
             AND NOT EXISTS(SELECT FROM events WHERE type='preview.rebuild.succeeded')
         FROM worker_commands c JOIN preview_rebuild_jobs b ON b.command_id=c.id WHERE c.id=$1",
    )
    .bind(id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(saved);
    assert!(work.claim(&app, "run_task").await.is_some());
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn preview_removed_during_claim_must_not_reach_either_model() {
    let Some(db) = migrated_test_db_or_skip("design_disappearing_claim").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let response = during_write(
        &app.pool,
        "audit_events",
        work.claim(&app, "run_task"),
        work.lose_preview(&app),
    )
    .await;
    assert!(response.is_none());
    let intact: bool = sqlx::query_scalar(
        "SELECT t.attempts_used=0 AND c.status='queued' AND c.run_id IS NULL
            AND NOT EXISTS(SELECT FROM runs WHERE task_id=t.id)
        FROM tasks t JOIN worker_commands c ON c.task_id=t.id AND c.kind='run_task'
        WHERE t.id=$1",
    )
    .bind(work.task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(intact);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn preview_removed_during_publication_preserves_the_receipt_and_usage_only() {
    let Some(db) = migrated_test_db_or_skip("design_disappearing_result").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let command = work.claim(&app, "run_task").await.unwrap();
    during_write(
        &app.pool,
        "review_decisions",
        work.finish(&app, &command),
        work.lose_preview(&app),
    )
    .await;
    let refunded:bool=sqlx::query_scalar("SELECT t.attempts_used=0 AND t.infra_attempts=1 AND t.status='ready'
          AND r.status='failed' AND r.failure_reason='artifact_io_failed'
          AND c.status='failed' AND c.result->>'status'='succeeded'
          AND (SELECT count(*) FROM spend_ledger WHERE run_id=r.id)=1
          AND NOT EXISTS(SELECT FROM review_decisions WHERE run_id=r.id)
          AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=t.id AND status='queued')
          AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')
         FROM tasks t JOIN runs r ON r.task_id=t.id JOIN worker_commands c ON c.run_id=r.id AND c.kind='run_task'
         WHERE t.id=$1").bind(work.task).fetch_one(&app.pool).await.unwrap();
    assert!(refunded);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn preview_expiring_during_task_selection_rolls_back_the_resume() {
    delayed_admission(false).await;
}

#[tokio::test]
async fn preview_expiring_during_verification_admission_cannot_pin_the_command() {
    delayed_admission(true).await;
}

async fn delayed_admission(pin: bool) {
    let Some(db) = migrated_test_db_or_skip("expiring_task_admission").await else {
        return;
    };
    let clock = Arc::new(ManualClock::new(OffsetDateTime::now_utc()));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock.clone());
    let work = Work::create(&app).await;
    let owner = p207::login(&app, "p406-owner@example.test").await;
    let revision: i64 =
        sqlx::query_scalar("UPDATE tasks SET role_key='programmer' WHERE id=$1 RETURNING revision")
            .bind(work.task)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    sqlx::query(
        "UPDATE worker_commands SET payload='{}' WHERE task_id=$1 AND status='queued' RETURNING id",
    )
    .bind(work.task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    let base = format!("/api/v1/projects/{}/loop", work.project);
    let (url, body, expected) = if pin {
        (
            format!("/api/v1/tasks/{}/verify-existing", work.task),
            json!({"expected_revision":revision,"commit_sha":"a".repeat(40),"evidence_ref":"ticket:123"}),
            "active",
        )
    } else {
        let paused = send_json(
            &app,
            Method::POST,
            &format!("{base}/pause"),
            owner.mutation_headers(),
            Some(&json!({})),
        )
        .await;
        assert_eq!(paused.status, StatusCode::OK, "{}", paused.text);
        let deadline = atrium_contracts::time::Timestamp::from_unix_millis(
            (clock.current().unix_timestamp() + 1800) * 1000,
        )
        .unwrap();
        (
            format!("{base}/resume"),
            json!({"expected_revision":paused.body["revision"],"only_task_id":work.task,"deadline_at":deadline}),
            "paused",
        )
    };
    let request = send_json(
        &app,
        Method::POST,
        &url,
        owner.mutation_headers(),
        Some(&body),
    );
    let rejected = expire_during_write(
        &app.pool,
        &clock,
        work.rendered.preview_artifact_id,
        "audit_events",
        request,
    )
    .await;
    assert_eq!(rejected.status, StatusCode::CONFLICT, "{}", rejected.text);
    let intact:bool=sqlx::query_scalar(
        "SELECT l.state=$2 AND l.only_task_id IS NULL AND t.revision=$3 AND c.payload='{}'
             AND c.status='queued' AND c.attempt=0
             AND NOT EXISTS(SELECT FROM audit_events WHERE action='task.verify_existing')
         FROM tasks t JOIN worker_commands c ON c.task_id=t.id JOIN project_loops l ON l.project_id=t.project_id
         WHERE t.id=$1")
        .bind(work.task).bind(expected).bind(revision).fetch_one(&app.pool).await.unwrap();
    assert!(intact);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn proof_expiring_during_review_preserves_the_run_receipt_and_refunds_the_attempt() {
    let Some(db) = migrated_test_db_or_skip("expiring_implementation_proof").await else {
        return;
    };
    let clock = Arc::new(ManualClock::new(OffsetDateTime::now_utc()));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock.clone());
    let work = Work::create(&app).await;
    let command = work.claim(&app, "run_task").await.unwrap();
    expire_during_write(
        &app.pool,
        &clock,
        work.rendered.preview_artifact_id,
        "review_decisions",
        work.finish(&app, &command),
    )
    .await;
    let refunded:bool=sqlx::query_scalar(
        "SELECT h.pending_rebuild AND t.attempts_used=0 AND t.infra_attempts=1
            AND r.status='failed' AND r.failure_reason='artifact_io_failed'
            AND c.status='failed' AND c.result->>'status'='succeeded'
            AND (SELECT count(*) FROM spend_ledger WHERE run_id=r.id)=1
            AND NOT EXISTS(SELECT FROM review_decisions WHERE run_id=r.id)
            AND NOT EXISTS(SELECT FROM worker_commands WHERE run_id=r.id AND kind='merge_run')
            AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')
         FROM tasks t JOIN design_handoffs h ON h.id=t.design_handoff_id
           JOIN runs r ON r.task_id=t.id JOIN worker_commands c ON c.run_id=r.id AND c.kind='run_task'
         WHERE t.id=$1")
        .bind(work.task).fetch_one(&app.pool).await.unwrap();
    assert!(
        refunded,
        "an expired preview was used to approve the implementation"
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn proof_expiring_during_merge_records_the_real_commit_and_holds_acceptance() {
    let Some(db) = migrated_test_db_or_skip("expiring_merged_proof").await else {
        return;
    };
    let clock = Arc::new(ManualClock::new(OffsetDateTime::now_utc()));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock.clone());
    let work = Work::create(&app).await;
    let run = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &run).await;
    let merge = work.claim(&app, "merge_run").await.unwrap();
    expire_during_write(
        &app.pool,
        &clock,
        work.rendered.preview_artifact_id,
        "goal_acceptance_plans",
        work.finish(&app, &merge),
    )
    .await;
    let saved: bool = sqlx::query_scalar(
        "SELECT h.pending_rebuild AND t.status='blocked' AND p.accepted_at IS NULL
            AND p.build_commit=$2 AND r.status='succeeded' AND r.merge_commit=$2
            AND (SELECT count(*) FROM worker_commands WHERE run_id=r.id AND kind='merge_run')=1
         FROM tasks t JOIN design_handoffs h ON h.id=t.design_handoff_id
           JOIN runs r ON r.task_id=t.id JOIN goal_acceptance_plans p ON p.task_id=t.id
         WHERE t.id=$1",
    )
    .bind(work.task)
    .bind("c".repeat(40))
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(
        saved,
        "the merged commit must wait for restoration and fresh acceptance"
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn preview_expiring_during_unblock_cannot_fund_a_retry() {
    let Some(db) = migrated_test_db_or_skip("expiring_unblock").await else {
        return;
    };
    let clock = Arc::new(ManualClock::new(OffsetDateTime::now_utc()));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock.clone());
    let work = Work::create(&app).await;
    let run = work.claim(&app, "run_task").await.unwrap();
    let stop = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/runs/{}/cancel", run["run_id"].as_str().unwrap()),
        work.admin.mutation_headers(),
        Some(&json!({"reason":"Review before retry"})),
    )
    .await;
    assert_eq!(stop.status, StatusCode::OK, "{}", stop.text);
    let snapshot = async || {
        sqlx::query_as::<_, (String, i64, i32, i64, i64, i64)>(
            "SELECT status,revision,attempts_used,
               (SELECT count(*) FROM budget_reservations WHERE task_id=t.id),
               (SELECT count(*) FROM worker_commands WHERE task_id=t.id),
               (SELECT count(*) FROM events WHERE task_id=t.id AND type='task.unblocked')
               FROM tasks t WHERE t.id=$1",
        )
        .bind(work.task)
        .fetch_one(&app.pool)
        .await
        .unwrap()
    };
    let before = snapshot().await;
    assert_eq!(before.0, "blocked");
    let path = format!("/api/v1/tasks/{}/unblock", work.task);
    let body = json!({"expected_revision":before.1, "reason":"Preview checked"});
    let response = expire_during_write(
        &app.pool,
        &clock,
        work.rendered.preview_artifact_id,
        "audit_events",
        send_json(
            &app,
            Method::POST,
            &path,
            work.admin.mutation_headers(),
            Some(&body),
        ),
    )
    .await;
    assert_eq!(response.status, StatusCode::CONFLICT);
    assert_eq!(snapshot().await, before);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn proof_expiring_during_human_approval_cannot_authorize_a_merge() {
    let Some(db) = migrated_test_db_or_skip("expiring_human_review").await else {
        return;
    };
    let clock = Arc::new(ManualClock::new(OffsetDateTime::now_utc()));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock.clone());
    let work = Work::create(&app).await;
    sqlx::query("UPDATE projects SET review_policy='human_approval' WHERE id=$1")
        .bind(work.project)
        .execute(&app.pool)
        .await
        .unwrap();
    let run = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &run).await;
    let response = expire_during_write(
        &app.pool,
        &clock,
        work.rendered.preview_artifact_id,
        "review_decisions",
        work.review(&app, &run),
    )
    .await;
    assert_eq!(response.status, StatusCode::CONFLICT);
    let unchanged: bool = sqlx::query_scalar(
        "SELECT status='waiting_for_approval' AND NOT EXISTS(
            SELECT FROM review_decisions WHERE run_id=r.id AND source='human')
            AND NOT EXISTS(SELECT FROM worker_commands WHERE run_id=r.id AND kind='merge_run')
            FROM runs r WHERE task_id=$1",
    )
    .bind(work.task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(unchanged);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn proof_expiring_during_autonomy_review_cannot_leave_a_merge_or_approval() {
    autonomy_review("approve").await;
}

#[tokio::test]
async fn proof_expiring_during_autonomy_changes_cannot_leave_a_paid_retry() {
    autonomy_review("request_changes").await;
}

#[tokio::test]
async fn team_credentials_cannot_reject_or_replay_a_session_decision() {
    autonomy_review("reject").await;
}

async fn autonomy_review(verdict: &str) {
    let Some(db) = migrated_test_db_or_skip("design_session_review").await else {
        return;
    };
    let clock = Arc::new(ManualClock::new(OffsetDateTime::now_utc()));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock.clone());
    let work = Work::create(&app).await;
    sqlx::query("UPDATE projects SET review_policy='human_approval' WHERE id=$1")
        .bind(work.project)
        .execute(&app.pool)
        .await
        .unwrap();
    let base = format!("/api/v1/projects/{}/autonomy", work.project);
    let start = atrium_contracts::time::Timestamp::from_unix_millis(
        (clock.current().unix_timestamp() + 10) * 1000,
    )
    .unwrap();
    let scheduled = send_json(
        &app,
        Method::POST,
        &format!("{base}/schedules"),
        work.admin.mutation_headers(),
        Some(
            &json!({"name":"Design review","cadence":"once","timezone":"UTC","starts_at":start,
            "duration_minutes":30,"budget_cap_micros":1_000_000,"max_proposals":0,"enabled":true}),
        ),
    )
    .await;
    assert_eq!(scheduled.status, StatusCode::OK, "{}", scheduled.text);
    clock.advance(time::Duration::seconds(11));
    atrium_server::autonomy::tick(&app.pool, clock.current())
        .await
        .unwrap();
    let session: Uuid = sqlx::query_scalar(
        "UPDATE tasks t SET autonomy_session_id=s.id FROM autonomy_sessions s
           WHERE t.id=$1 AND s.project_id=t.project_id AND s.state='running' RETURNING s.id",
    )
    .bind(work.task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    let run = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &run).await;
    let url = format!("{base}/sessions/{session}/features/{}/decision", work.task);
    let body =
        json!({"decision":verdict,"run_id":run["run_id"],"note":"Check the selected screenshot."});
    let decide = async |headers| send_json(&app, Method::POST, &url, headers, Some(&body)).await;
    let pat = create_pat(
        &app.pool,
        work.owner,
        &[work.project],
        &["task:review"],
        false,
        "session-review",
    )
    .await;
    sqlx::query(
        "INSERT INTO personal_access_token_teams(token_id,team_id,created_at)
         SELECT p.id,t.id,now() FROM personal_access_tokens p CROSS JOIN teams t
         WHERE p.name='session-review' AND t.project_id=$1 AND t.is_default RETURNING token_id",
    )
    .bind(work.project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        decide(bearer_headers(&pat)).await.status,
        StatusCode::NOT_FOUND
    );
    if verdict != "reject" {
        let response = expire_during_write(
            &app.pool,
            &clock,
            work.rendered.preview_artifact_id,
            "autonomy_decisions",
            decide(work.admin.mutation_headers()),
        )
        .await;
        assert_eq!(response.status, StatusCode::CONFLICT, "{}", response.text);
        sqlx::query("UPDATE artifacts SET retention_until=NULL WHERE id=$1")
            .bind(work.rendered.preview_artifact_id)
            .execute(&app.pool)
            .await
            .unwrap();
    }
    let waiting: bool = sqlx::query_scalar(
        "SELECT r.status='waiting_for_approval' AND t.status='review' AND t.attempts_used=1
           AND NOT EXISTS(SELECT FROM review_decisions WHERE run_id=r.id AND source='human')
           AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=t.id AND status='queued')
           AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')
           AND NOT EXISTS(SELECT FROM events WHERE type='autonomy.feature_decided')
           AND NOT EXISTS(SELECT FROM audit_events WHERE action='autonomy.feature.decided')
         FROM runs r JOIN tasks t ON t.id=r.task_id WHERE t.id=$1",
    )
    .bind(work.task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(waiting);
    for replay in [false, true] {
        let response = decide(work.admin.mutation_headers()).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(response.body["replayed"], replay);
        assert_eq!(response.body["decision"], verdict);
        assert_eq!(
            decide(bearer_headers(&pat)).await.status,
            StatusCode::NOT_FOUND
        );
    }
    let saved:bool=sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM review_decisions WHERE run_id=r.id AND source='human' AND verdict=$2)=1
           AND (SELECT count(*) FROM worker_commands WHERE task_id=t.id AND status='queued' AND kind='merge_run')=$3
           AND (SELECT count(*) FROM worker_commands WHERE task_id=t.id AND status='queued' AND kind='run_task')=$4
           AND (SELECT count(*) FROM budget_reservations WHERE task_id=t.id AND status='active')=$4
           AND (SELECT count(*) FROM events WHERE type='autonomy.feature_decided')=1
           AND (SELECT count(*) FROM audit_events WHERE action='autonomy.feature.decided')=1
         FROM runs r JOIN tasks t ON t.id=r.task_id WHERE t.id=$1")
        .bind(work.task).bind(verdict).bind(i64::from(verdict=="approve"))
        .bind(i64::from(verdict=="request_changes")).fetch_one(&app.pool).await.unwrap();
    assert!(saved);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn delayed_human_review_requires_the_original_active_session() {
    let Some(db) = migrated_test_db_or_skip("delayed_design_review_session").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    sqlx::query("UPDATE projects SET review_policy='human_approval' WHERE id=$1")
        .bind(work.project)
        .execute(&app.pool)
        .await
        .unwrap();
    let run = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &run).await;
    let response = support::db::during_write(
        &app.pool,
        "review_decisions",
        work.review(&app, &run),
        async {
            let changed =
                sqlx::query("UPDATE sessions SET revoked_at=now() WHERE revoked_at IS NULL")
                    .execute(&app.pool)
                    .await
                    .unwrap();
            assert!(changed.rows_affected() > 0);
        },
    )
    .await;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    let unchanged: bool = sqlx::query_scalar(
        "SELECT status='waiting_for_approval' AND NOT EXISTS(
            SELECT FROM review_decisions WHERE run_id=r.id AND source='human')
            AND NOT EXISTS(SELECT FROM worker_commands WHERE run_id=r.id AND kind='merge_run')
            FROM runs r WHERE task_id=$1",
    )
    .bind(work.task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(unchanged);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn proof_expiring_during_acceptance_cannot_publish_done() {
    delayed_acceptance("preview").await;
}

#[tokio::test]
async fn delayed_acceptance_rejects_revocation() {
    delayed_acceptance("revoked").await;
}
#[tokio::test]
async fn delayed_acceptance_rejects_rotation() {
    delayed_acceptance("rotated").await;
}
#[tokio::test]
async fn delayed_acceptance_rejects_a_changed_scope() {
    delayed_acceptance("scope").await;
}
#[tokio::test]
async fn delayed_acceptance_rejects_a_removed_project() {
    delayed_acceptance("project").await;
}
#[tokio::test]
async fn delayed_acceptance_rejects_an_expired_verifier() {
    delayed_acceptance("expired").await;
}
#[tokio::test]
async fn delayed_acceptance_rejects_stale_observations() {
    delayed_acceptance("stale").await;
}

#[tokio::test]
async fn acceptance_locks_the_project_before_the_task() {
    delayed_acceptance("project_reader").await;
}

async fn delayed_acceptance(mode: &str) {
    let Some(db) = migrated_test_db_or_skip("expiring_acceptance").await else {
        return;
    };
    let clock = Arc::new(ManualClock::new(OffsetDateTime::now_utc()));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock.clone());
    let work = Work::create(&app).await;
    let run = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &run).await;
    let merge = work.claim(&app, "merge_run").await.unwrap();
    work.finish(&app, &merge).await;
    let token = create_pat(
        &app.pool,
        work.owner,
        &[work.project],
        &["acceptance:verify"],
        false,
        "design-verifier",
    )
    .await;
    let (version,revision):(Uuid,i64)=sqlx::query_as(
        "SELECT version,revision FROM goal_acceptance_plans p JOIN tasks t ON t.id=p.task_id WHERE task_id=$1")
        .bind(work.task).fetch_one(&app.pool).await.unwrap();
    let body = json!({"version":version,"expected_revision":revision,"build_commit":"c".repeat(40),
        "check_key":"original","observed_at_ms":clock.current().unix_timestamp_nanos()/1_000_000,
        "result":"passed","assertions":1,"evidence":format!("sha256:{}","e".repeat(64))});
    let url = format!("/api/v1/tasks/{}/acceptance", work.task);
    let request = send_json(
        &app,
        Method::POST,
        &url,
        bearer_headers(&token),
        Some(&body),
    );
    if mode == "project_reader" {
        let response =
            support::db::with_project_reader(&app.pool, work.project, work.task, request).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(response.body["status"], "done");
        let saved: bool = sqlx::query_scalar(
            "SELECT status='done' AND accepted_at IS NOT NULL AND t.revision=$2+1
                 AND (SELECT count(*) FROM goal_acceptance_reports WHERE version=p.version)=1
             FROM goal_acceptance_plans p JOIN tasks t ON t.id=p.task_id WHERE task_id=$1",
        )
        .bind(work.task)
        .bind(revision)
        .fetch_one(&app.pool)
        .await
        .unwrap();
        assert!(saved);
        db.cleanup().await.unwrap();
        return;
    }
    let response = if mode == "preview" {
        expire_during_write(
            &app.pool,
            &clock,
            work.rendered.preview_artifact_id,
            "audit_events",
            request,
        )
        .await
    } else {
        let table = if mode == "rotated" {
            "goal_acceptance_reports"
        } else {
            "audit_events"
        };
        support::db::during_write(&app.pool,table,request,async {
            let change=match mode {
                "revoked"=>"UPDATE personal_access_tokens SET revoked_at=now() WHERE name='design-verifier'",
                "rotated"=>"UPDATE personal_access_tokens SET token_hash=repeat('a',64) WHERE name='design-verifier'",
                "scope"=>"UPDATE personal_access_tokens SET scopes=ARRAY['task:read'] WHERE name='design-verifier'",
                "project"=>"DELETE FROM personal_access_token_projects WHERE token_id=(SELECT id FROM personal_access_tokens WHERE name='design-verifier')",
                "expired"=>"UPDATE personal_access_tokens SET expires_at=now()+interval '1 minute' WHERE name='design-verifier'",
                "stale"=>{
                    clock.set(clock.current()+time::Duration::minutes(15)+time::Duration::milliseconds(1));
                    return;
                }
                _=>unreachable!(),
            };
            let update=sqlx::query(sqlx::AssertSqlSafe(change)).execute(&app.pool).await.unwrap();
            assert_eq!(update.rows_affected(),1);
            if mode=="expired" {
                clock.set(clock.current()+time::Duration::minutes(2));
            }
        }).await
    };
    let expected = match mode {
        "stale" | "preview" => StatusCode::CONFLICT,
        "scope" => StatusCode::FORBIDDEN,
        "project" => StatusCode::NOT_FOUND,
        _ => StatusCode::UNAUTHORIZED,
    };
    assert_eq!(response.status, expected, "{mode}: {}", response.text);
    let blocked: bool = sqlx::query_scalar(
        "SELECT status='blocked' AND accepted_at IS NULL AND t.revision=$2
             AND NOT EXISTS(SELECT FROM goal_acceptance_reports WHERE version=p.version)
         FROM goal_acceptance_plans p JOIN tasks t ON t.id=p.task_id WHERE task_id=$1",
    )
    .bind(work.task)
    .bind(revision)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(blocked);
    db.cleanup().await.unwrap();
}

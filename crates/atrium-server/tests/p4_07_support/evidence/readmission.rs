//! A new reservation and its command have to survive the same evidence
//! check, including a retry created while expiring a previous worker lease.
use super::*;
use atrium_server::auth::ManualClock;
use atrium_server::queue::{EnqueueRunTaskRequest, QueueActor, QueueError, ReleaseLeaseRequest};
use std::sync::Arc;
use support::db::{during_write, wait_for_lock_wait};

/// Pause the actual replacement INSERT. The expiry sweep uses a 1 ms lock
/// timeout, so give only this test trigger time to synchronize with the test.
/// The function setting is automatically restored on exit.
pub(super) async fn at_replacement<T>(
    app: &TestApp,
    action: impl Future<Output = T>,
    change: impl Future<Output = ()>,
) -> T {
    let key = i64::from_be_bytes(Uuid::now_v7().as_bytes()[..8].try_into().unwrap());
    let function = format!(
        "CREATE FUNCTION pause_replacement() RETURNS trigger LANGUAGE plpgsql
         SET lock_timeout = '15s' AS $$
         BEGIN PERFORM pg_advisory_xact_lock({key}); RETURN NEW; END $$"
    );
    sqlx::query(sqlx::AssertSqlSafe(function))
        .execute(&app.pool)
        .await
        .unwrap();
    sqlx::query(
        "CREATE TRIGGER pause_retry AFTER INSERT ON worker_commands FOR EACH ROW
                 WHEN (NEW.kind='run_task') EXECUTE FUNCTION pause_replacement()",
    )
    .execute(&app.pool)
    .await
    .unwrap();
    let mut blocker = app.pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(key)
        .execute(blocker.as_mut())
        .await
        .unwrap();
    tokio::pin!(action);
    tokio::select! {
        _=&mut action => panic!("no replacement reached the admission barrier"),
        ()=wait_for_lock_wait(&app.pool, "INSERT INTO worker_commands", Some(true), "replacement") => {}
    }
    change.await;
    blocker.commit().await.unwrap();
    action.await
}

#[tokio::test]
async fn release_refunds_once_even_if_the_preview_disappears_during_readmission() {
    lost_in_recovery(false).await;
}

#[tokio::test]
async fn expiry_refunds_once_even_if_retention_ends_during_readmission() {
    lost_in_recovery(true).await;
}

async fn lost_in_recovery(expiry: bool) {
    let Some(db) = migrated_test_db_or_skip("recovery_last_write").await else {
        return;
    };
    let clock = Arc::new(ManualClock::new(OffsetDateTime::now_utc()));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock.clone());
    let work = Work::create(&app).await;
    let original = work.claim(&app, "run_task").await.unwrap();
    let request = ReleaseLeaseRequest {
        command_id: serde_json::from_value(original["command_id"].clone()).unwrap(),
        worker_id: work.worker,
        lease_id: serde_json::from_value(original["lease_id"].clone()).unwrap(),
        lease_token: original["lease_token"].as_str().unwrap().into(),
        now: clock.current(),
    };
    let queue = QueueService::new(app.pool.clone()).with_artifact_store(app.state.artifact_store());
    let preview = work.rendered.preview_artifact_id;
    let mut restore = None;
    let result = if expiry {
        clock.set(clock.current() + time::Duration::seconds(140));
        let end = clock.current() + time::Duration::seconds(3);
        sqlx::query("UPDATE artifacts SET retention_until=$2 WHERE id=$1 RETURNING id")
            .bind(preview)
            .bind(end)
            .fetch_one(&app.pool)
            .await
            .unwrap();
        at_replacement(
            &app,
            atrium_server::api::recovery::recover_once(&app.state),
            async {
                clock.set(end);
            },
        )
        .await
    } else {
        at_replacement(&app, queue.release_lease(&request), async {
            restore = Some(app.lose_blob(preview).await);
        })
        .await
    };
    let report = result.unwrap();
    assert_eq!(report.recovered_commands.len(), 1);
    let recovered = &report.recovered_commands[0];
    assert_eq!(recovered.command_id, request.command_id);
    assert!(
        recovered.new_command_id.is_none(),
        "funded an unavailable retry: {recovered:?}"
    );
    assert!(matches!(
        queue.release_lease(&request).await,
        Err(QueueError::LeaseLost)
    ));
    let repeated = queue.recover_expired(clock.current()).await.unwrap();
    assert_eq!(repeated.recovered_commands.len(), 0);
    let held:bool=sqlx::query_scalar(
        "SELECT t.status='ready' AND h.pending_rebuild AND t.attempts_used=0 AND t.infra_attempts=1
           AND r.status='failed' AND c.status='failed' AND r.failure_reason=$2
           AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')
           AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=t.id AND status='queued')
           AND (SELECT count(*) FROM events WHERE task_id=t.id AND type='run.event'
              AND payload->>'event_type'='run.infrastructure_failure' AND payload->>'next_command_id' IS NULL
              AND payload->>'next_step' LIKE '%Design%')=1
           AND (SELECT count(*) FROM audit_events WHERE target_id=c.id AND action IN
              ('queue.lease_expired','queue.lease_released') AND metadata->>'new_command_id' IS NULL)=1
         FROM tasks t JOIN design_handoffs h ON h.id=t.design_handoff_id
           JOIN runs r ON r.task_id=t.id JOIN worker_commands c ON c.run_id=r.id WHERE c.id=$1")
        .bind(request.command_id).bind(if expiry {"lease_expired"} else {"lease_lost"})
        .fetch_one(&app.pool).await.unwrap();
    assert!(
        held,
        "recovery left an incorrect lease, cost, hold, event or audit"
    );
    if let Some(restore) = restore {
        restore();
        atrium_server::supervisor::SupervisorService::new(app.pool.clone())
            .with_artifact_store(app.state.artifact_store())
            .tick(clock.current())
            .await
            .unwrap();
        let new_run = work.claim(&app, "run_task").await.unwrap();
        assert_ne!(new_run["run_id"], original["run_id"]);
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn historical_design_review_cannot_fund_a_retry_after_preview_expiry() {
    let Some(db) = migrated_test_db_or_skip("design_legacy_retry_expiration").await else {
        return;
    };
    let clock = Arc::new(ManualClock::new(OffsetDateTime::now_utc()));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock.clone());
    let work = Work::create(&app).await;
    sqlx::query("UPDATE projects SET review_policy='human_approval' WHERE id=$1 RETURNING id")
        .bind(work.project)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let command = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &command).await;
    let end = clock.current() + time::Duration::seconds(3);
    sqlx::query("UPDATE runs SET design_review_sha256=NULL WHERE task_id=$1 RETURNING id")
        .bind(work.task)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE artifacts SET retention_until=$2 WHERE id=$1 RETURNING id")
        .bind(work.rendered.preview_artifact_id)
        .bind(end)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let response = at_replacement(&app, work.review(&app, &command), async {
        clock.set(end);
    })
    .await;
    response.assert_error(StatusCode::CONFLICT, "conflict");
    let intact: bool = sqlx::query_scalar(
        "SELECT t.status='review' AND t.attempts_used=1 AND t.infra_attempts=0
         AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')
         AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=t.id AND status='queued')
         AND NOT EXISTS(SELECT FROM review_decisions WHERE task_id=t.id AND source='human')
         AND NOT EXISTS(SELECT FROM events WHERE task_id=t.id AND payload->>'event_type'='run.infrastructure_failure')
         FROM tasks t WHERE t.id=$1"
    ).bind(work.task).fetch_one(&app.pool).await.unwrap();
    assert!(
        intact,
        "the superseded review started a retry with an expired preview"
    );
    sqlx::query("UPDATE artifacts SET retention_until=NULL WHERE id=$1 RETURNING id")
        .bind(work.rendered.preview_artifact_id)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    work.review(&app, &command)
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    let fresh = work.claim(&app, "run_task").await.unwrap();
    assert_ne!(fresh["run_id"], command["run_id"]);
    work.finish(&app, &fresh).await;
    assert_eq!(work.review(&app, &fresh).await.status, StatusCode::OK);
    assert_eq!(
        work.claim(&app, "merge_run").await.unwrap()["run_id"],
        fresh["run_id"]
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn direct_enqueue_does_not_commit_a_command_after_losing_its_inputs() {
    let Some(db) = migrated_test_db_or_skip("enqueue_last_write").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    sqlx::query(
        "UPDATE worker_commands SET status='cancelled',finished_at=now()
                 WHERE task_id=$1 AND status='queued' RETURNING id",
    )
    .bind(work.task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    sqlx::query("UPDATE budget_reservations SET status='released',released_at=now(),released_reason='cancelled'
                 WHERE task_id=$1 AND status='active' RETURNING id")
        .bind(work.task).fetch_one(&app.pool).await.unwrap();
    let request = EnqueueRunTaskRequest {
        task_id: work.task,
        idempotency_key: Some("guarded-admission".into()),
        payload: json!({}),
        priority: None,
        actor: QueueActor::System,
        now: OffsetDateTime::now_utc(),
    };
    let queue = QueueService::new(app.pool.clone()).with_artifact_store(app.state.artifact_store());
    let mut restore = None;
    let result = during_write(
        &app.pool,
        "worker_commands",
        Box::pin(queue.enqueue_run_task(&request)),
        async {
            restore = Some(app.lose_blob(work.rendered.preview_artifact_id).await);
        },
    )
    .await;
    assert!(matches!(result, Err(QueueError::Conflict(_))), "{result:?}");
    let intact: bool = sqlx::query_scalar(
        "SELECT attempts_used=0 AND queue_epoch=1
           AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=$1 AND status='active')
           AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=$1 AND status='queued')
         FROM tasks WHERE id=$1",
    )
    .bind(work.task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(intact);
    restore.unwrap()();
    let accepted = queue.enqueue_run_task(&request).await.unwrap();
    assert!(!accepted.replayed);
    assert_eq!(
        work.claim(&app, "run_task").await.unwrap()["command_id"],
        json!(accepted.command.id)
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn successful_rebuild_does_not_fund_work_with_a_missing_task_capture() {
    rebuild_with_capture(true, false).await;
}

#[tokio::test]
async fn successful_rebuild_survives_losing_a_capture_during_readmission() {
    rebuild_with_capture(true, true).await;
}

#[tokio::test]
async fn failed_rebuild_survives_losing_a_capture_during_readmission() {
    rebuild_with_capture(false, true).await;
}

async fn rebuild_with_capture(success: bool, late: bool) {
    let Some(db) = migrated_test_db_or_skip("rebuild_capture_admission").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let media = attach_capture(&app, &work).await;
    let original: Uuid = sqlx::query_scalar(
        "SELECT id FROM worker_commands WHERE kind='run_task' AND task_id=$1 AND status='queued'",
    )
    .bind(work.task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    let started = send_rebuild(
        &app,
        work.admin.mutation_headers(),
        work.project,
        work.rendered.variant_id,
    )
    .await;
    assert_eq!(started.status, StatusCode::OK, "{}", started.text);
    assert!(work.claim(&app, "run_task").await.is_none());
    let render =
        p406::claim_design_render(&app, &work.rendered.token, work.rendered.worker_id).await;
    let complete = async {
        if success {
            complete_rebuild_with_preview(
                &app,
                &work.rendered.token,
                work.rendered.worker_id,
                &render,
                b"<html><body>Rebuilt reference</body></html>",
            )
            .await
        } else {
            fail_rebuild_command(
                &app,
                &work.rendered.token,
                work.rendered.worker_id,
                &render,
                "renderer_crash",
            )
            .await
        }
    };
    let mut restore = None;
    let response = if late {
        during_write(&app.pool, "budget_reservations", complete, async {
            restore = Some(app.lose_blob(media).await);
        })
        .await
    } else {
        restore = Some(app.lose_blob(media).await);
        complete.await
    };
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let row = preview_rebuild_row(&app, work.rendered.variant_id).await;
    assert_eq!(
        row.get::<String, _>("state"),
        if success { "succeeded" } else { "failed" }
    );
    let suspended: bool = sqlx::query_scalar(
        "SELECT t.status='ready' AND t.attempts_used=0 AND t.infra_attempts=0 AND NOT h.pending_rebuild
           AND EXISTS(SELECT FROM capture_evidence_holds WHERE task_id=t.id)
           AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')
           AND (SELECT count(*) FROM worker_commands WHERE task_id=t.id AND kind='run_task')=1
           AND EXISTS(SELECT FROM worker_commands WHERE id=$2 AND status='queued')
         FROM tasks t JOIN design_handoffs h ON h.id=t.design_handoff_id WHERE t.id=$1",
    ).bind(work.task).bind(original).fetch_one(&app.pool).await.unwrap();
    assert!(
        suspended,
        "a rebuild readmitted work without the task's Capture input"
    );
    restore.unwrap()();
    single_lane(&app)
        .tick(OffsetDateTime::now_utc())
        .await
        .unwrap();
    let resumed = work.claim(&app, "run_task").await.unwrap();
    assert_eq!(resumed["command_id"], json!(original));
    db.cleanup().await.unwrap();
}

async fn attach_capture(app: &TestApp, work: &Work) -> Uuid {
    let upload = capture::upload_round_multipart(
        app,
        work.task,
        &work.admin.mutation_headers(),
        &capture::screenshot_metadata(320, 200, vec![]),
        &capture::png_bytes(320, 200, 39),
        "task-input.png",
    )
    .await;
    assert_eq!(upload.status, StatusCode::OK, "{}", upload.text);
    serde_json::from_value(upload.body["capture"]["media"]["artifact_id"].clone()).unwrap()
}

#[tokio::test]
async fn expiry_of_a_second_lease_rechecks_the_earlier_rebuild_before_committing_both() {
    let Some(db) = migrated_test_db_or_skip("rebuild_capture_batch").await else {
        return;
    };
    let clock = Arc::new(ManualClock::new(OffsetDateTime::now_utc()));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock.clone());
    let work = Work::create(&app).await;
    let media = attach_capture(&app, &work).await;
    let started = send_rebuild(
        &app,
        work.admin.mutation_headers(),
        work.project,
        work.rendered.variant_id,
    )
    .await;
    assert_eq!(started.status, StatusCode::OK, "{}", started.text);
    let render =
        p406::claim_design_render(&app, &work.rendered.token, work.rendered.worker_id).await;
    clock.set(clock.current() + time::Duration::seconds(5));
    let other = capture::create_task(
        &app.pool,
        work.project,
        work.owner,
        atrium_core::TaskKind::Implementation,
        "Later lease",
    )
    .await;
    capture::queue_task(&app.pool, other, work.owner).await;
    let later = work.claim(&app, "run_task").await.unwrap();
    assert_eq!(later["task_id"], json!(other));
    clock.set(clock.current() + time::Duration::seconds(140));
    let end = clock.current() + time::Duration::seconds(3);
    sqlx::query("UPDATE artifacts SET retention_until=$2 WHERE id=$1 RETURNING id")
        .bind(media)
        .bind(end)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let report = at_replacement(
        &app,
        atrium_server::api::recovery::recover_once(&app.state),
        async {
            clock.set(end);
        },
    )
    .await
    .unwrap();
    assert_eq!(report.recovered_commands.len(), 1);
    assert_eq!(
        json!(report.recovered_commands[0].command_id),
        later["command_id"]
    );
    assert!(report.recovered_commands[0].new_command_id.is_some());
    let repeated = atrium_server::api::recovery::recover_once(&app.state)
        .await
        .unwrap();
    assert_eq!(repeated.recovered_commands.len(), 0);
    let saved:bool = sqlx::query_scalar(
        "SELECT t.status='ready' AND t.attempts_used=0 AND t.infra_attempts=0 AND NOT h.pending_rebuild
           AND b.state='failed' AND b.failure_code='lease_expired'
           AND EXISTS(SELECT FROM worker_commands WHERE id=$3 AND status='failed' AND result->'error'->>'code'='lease_expired')
           AND EXISTS(SELECT FROM capture_evidence_holds WHERE task_id=t.id)
           AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')
           AND (SELECT count(*) FROM worker_commands WHERE task_id=t.id AND kind='run_task' AND status='queued')=1
           AND (SELECT count(*) FROM audit_events WHERE target_id=b.id AND action='preview.rebuild.failed')=1
           AND (SELECT count(*) FROM events WHERE type='preview.rebuild.failed')=1
           AND (SELECT count(*) FROM events WHERE type='capture.evidence_missing' AND task_id=t.id)=1
           AND (SELECT count(*) FROM worker_commands WHERE task_id=$2 AND kind='run_task' AND status='queued')=1
           AND (SELECT count(*) FROM budget_reservations WHERE task_id=$2 AND status='active')=1
           AND (SELECT attempts_used=0 AND infra_attempts=1 FROM tasks WHERE id=$2)
         FROM tasks t JOIN design_handoffs h ON h.id=t.design_handoff_id
           JOIN preview_rebuild_jobs b ON b.variant_id=h.variant_id WHERE t.id=$1"
    ).bind(work.task).bind(other).bind(serde_json::from_value::<Uuid>(render["command_id"].clone()).unwrap())
        .fetch_one(&app.pool).await.unwrap();
    assert!(
        saved,
        "expiry left duplicate effects or financed a retry after retention ended"
    );
    assert_eq!(
        work.claim(&app, "run_task").await.unwrap()["task_id"],
        json!(other)
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_first_rebuild_holds_an_approved_handoff_until_the_task_capture_returns() {
    let Some(db) = migrated_test_db_or_skip("rebuild_first_capture").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (owner, manager, _, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member,
        project,
        b"<html><body>First reference</body></html>",
    )
    .await;
    soft_delete_artifact(&app, rendered.preview_artifact_id).await;
    approve_variant_decision(
        &app,
        &member,
        project,
        rendered.study_id,
        rendered.variant_id,
    )
    .await;
    let handoff = create_handoff(&app, &member, project, rendered.study_id).await;
    assert_eq!(handoff["handoff"]["pending_rebuild"], true);
    assert_eq!(handoff["implementation_task"]["status"], "backlog");
    let task: Uuid = serde_json::from_value(handoff["implementation_task"]["id"].clone()).unwrap();
    let work = Work::register(&app, manager, project, owner, admin, task, rendered).await;
    let media = attach_capture(&app, &work).await;
    let restore = app.lose_blob(media).await;
    work.recover(&app).await;
    assert!(work.claim(&app, "run_task").await.is_none());
    let held: bool = sqlx::query_scalar(
        "SELECT NOT h.pending_rebuild AND t.status='ready' AND t.queue_epoch=0
         AND t.attempts_used=0 AND t.infra_attempts=0
         AND EXISTS(SELECT FROM capture_evidence_holds WHERE task_id=t.id)
         AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=t.id AND kind='run_task')
         AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id)
         FROM tasks t JOIN design_handoffs h ON h.id=t.design_handoff_id WHERE t.id=$1",
    )
    .bind(task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(held, "the first queue must wait for all human inputs");
    restore();
    for _ in 0..2 {
        single_lane(&app)
            .tick(OffsetDateTime::now_utc())
            .await
            .unwrap();
    }
    let claimed = work.claim(&app, "run_task").await.unwrap();
    assert_eq!(claimed["task_id"], json!(work.task));
    let unique: bool = sqlx::query_scalar(
        "SELECT t.queue_epoch=1 AND t.attempts_used=1 AND t.infra_attempts=0
         AND (SELECT count(*) FROM worker_commands WHERE task_id=t.id AND kind='run_task')=1
         AND (SELECT count(*) FROM events WHERE type='capture.evidence_restored' AND task_id=t.id)=1
         FROM tasks t WHERE t.id=$1",
    )
    .bind(task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(unique);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn changed_rebuild_retires_the_review_but_cannot_fund_a_retry_after_capture_loss() {
    let Some(db) = migrated_test_db_or_skip("rebuild_review_capture").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let media = attach_capture(&app, &work).await;
    let builder = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &builder).await;
    let mut restore = None;
    at_replacement(&app, work.recover(&app), async {
        restore = Some(app.lose_blob(media).await);
    })
    .await;
    let held:bool=sqlx::query_scalar(
        "SELECT NOT h.pending_rebuild AND t.status='ready' AND t.attempts_used=0 AND t.infra_attempts=1
           AND b.state='succeeded' AND r.status='failed' AND r.failure_reason='artifact_io_failed'
           AND (SELECT count(*) FROM review_decisions WHERE run_id=r.id)=1
           AND (SELECT count(*) FROM spend_ledger WHERE run_id=r.id)=1
           AND EXISTS(SELECT FROM capture_evidence_holds WHERE task_id=t.id)
           AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')
           AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=t.id AND status IN ('queued','claimed','running'))
           AND (SELECT count(*) FROM events WHERE task_id=t.id AND payload->>'event_type'='run.infrastructure_failure'
                AND payload->>'next_command_id' IS NULL AND payload->>'next_step' LIKE '%Capture%')=1
           AND (SELECT count(*) FROM audit_events WHERE target_id=r.id AND action='run.infrastructure_failure'
                AND metadata->>'next_command_id' IS NULL)=1
         FROM tasks t JOIN design_handoffs h ON h.id=t.design_handoff_id
           JOIN preview_rebuild_jobs b ON b.variant_id=h.variant_id JOIN runs r ON r.task_id=t.id WHERE t.id=$1"
    ).bind(work.task).fetch_one(&app.pool).await.unwrap();
    assert!(
        held,
        "the render, previous approval and one refund must survive together"
    );
    restore.unwrap()();
    single_lane(&app)
        .tick(OffsetDateTime::now_utc())
        .await
        .unwrap();
    work.assert_fresh_attempt(&app, &builder).await;
    db.cleanup().await.unwrap();
}

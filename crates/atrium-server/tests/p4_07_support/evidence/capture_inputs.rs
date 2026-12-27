//! A human intake is a required input even on a plain implementation task.
//! Unselected worker proof is output and must not silently replace that input.
use super::*;
use atrium_server::auth::ManualClock;
use std::sync::Arc;
use support::db::{during_write, expire_during_write, with_one_connection};

struct Inputs {
    capture: Uuid,
    media: Uuid,
    trace: Uuid,
}

impl Work<Inputs> {
    async fn submitted(app: &TestApp, queue: bool) -> Self {
        capture::init_default_visual_config();
        let (owner, manager, _, _, _, _, project, _, _, admin, ..) =
            p406::seed_design_project(app).await;
        sqlx::query("UPDATE projects SET review_policy='full_autonomy', verify_command='cargo test' WHERE id=$1")
            .bind(project).execute(&app.pool).await.unwrap();
        let upload = capture::upload_capture(
            app,
            project,
            &admin.mutation_headers(),
            &capture::screenshot_metadata(
                320,
                200,
                vec![capture::annotation_pin(
                    0.3,
                    0.6,
                    1,
                    Some("Preserve the tax column"),
                )],
            ),
            Some(&capture::png_bytes(320, 200, 1)),
            Some(&capture::trace_document_with_secrets()),
            Some("capture-required"),
            "checkout.png",
            Some("image/png"),
        )
        .await;
        assert_eq!(upload.status, StatusCode::OK, "{}", upload.text);
        let capture: Uuid = serde_json::from_value(upload.body["capture"]["id"].clone()).unwrap();
        let (media, trace) = sqlx::query_as(
            "SELECT media_artifact_id,trace_artifact_id FROM visual_captures WHERE id=$1",
        )
        .bind(capture)
        .fetch_one(&app.pool)
        .await
        .unwrap();
        let saved = send_json(
            app,
            Method::POST,
            &format!("/api/v1/captures/{capture}/task"),
            admin.mutation_headers(),
            Some(
                &json!({"title":"Check totals", "description":"Inspect the checkout.",
            "kind":"implementation","role_key":"programmer","queue":queue}),
            ),
        )
        .await;
        assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
        let task = serde_json::from_value(saved.body["task"]["id"].clone()).unwrap();
        Self::register(
            app,
            manager,
            project,
            owner,
            admin,
            task,
            Inputs {
                capture,
                media,
                trace,
            },
        )
        .await
    }

    async fn queue(&self, app: &TestApp) -> p207::TestResponse {
        send_json(
            app,
            Method::POST,
            &format!("/api/v1/tasks/{}/queue", self.task),
            self.admin.mutation_headers(),
            Some(&json!({})),
        )
        .await
    }
}

impl<R> Work<R> {
    async fn assert_refunded(&self, app: &TestApp) {
        let refunded:bool=sqlx::query_scalar(
            "SELECT t.attempts_used=0 AND t.infra_attempts=1 AND t.status='ready'
              AND r.status='failed' AND r.failure_reason='artifact_io_failed'
              AND c.status='failed' AND c.result->>'status'='succeeded'
              AND (SELECT count(*) FROM spend_ledger WHERE run_id=r.id)=1
              AND NOT EXISTS(SELECT FROM review_decisions WHERE run_id=r.id)
              AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=t.id AND status='queued')
              AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')
             FROM tasks t JOIN runs r ON r.task_id=t.id JOIN worker_commands c ON c.run_id=r.id AND c.kind='run_task'
             WHERE t.id=$1").bind(self.task).fetch_one(&app.pool).await.unwrap();
        assert!(
            refunded,
            "an incomplete intake published work or consumed an attempt"
        );
    }
}

async fn lose(app: &TestApp, artifact: Uuid) -> impl FnOnce() {
    app.lose_blob(artifact).await
}

#[tokio::test]
async fn a_late_capture_loss_during_readmission_cannot_publish_the_stale_plan() {
    let Some(db) = migrated_test_db_or_skip("capture_lost_during_tick").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::submitted(&app, false).await;
    sqlx::query("UPDATE tasks SET status='ready' WHERE id=$1 RETURNING id")
        .bind(work.task)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let supervisor = single_lane(&app);
    let mut restore = None;
    let tick = during_write(
        &app.pool,
        "supervisor_plans",
        supervisor.tick(OffsetDateTime::now_utc()),
        async {
            restore = Some(app.lose_blob(work.rendered.trace).await);
        },
    )
    .await
    .unwrap();
    assert_eq!(tick.enqueued_command_ids.len(), 0);
    assert!(
        tick.plan
            .unwrap()
            .entries
            .iter()
            .all(|e| e.task_id != work.task)
    );
    let intact: bool = sqlx::query_scalar(
        "SELECT attempts_used=0 AND queue_epoch=0
           AND EXISTS(SELECT FROM capture_evidence_holds WHERE task_id=$1)
           AND NOT EXISTS(SELECT FROM supervisor_plan_entries WHERE task_id=$1)
           AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=$1)
           AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=$1)
         FROM tasks WHERE id=$1",
    )
    .bind(work.task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(intact);
    restore.unwrap()();
    let tick = supervisor.tick(OffsetDateTime::now_utc()).await.unwrap();
    assert_eq!(tick.enqueued_command_ids.len(), 1);
    assert_eq!(
        work.claim(&app, "run_task").await.unwrap()["command_id"],
        json!(tick.enqueued_command_ids[0])
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn replanning_at_retention_expiry_admits_the_next_task_in_the_same_tick() {
    let Some(db) = migrated_test_db_or_skip("capture_replan_next").await else {
        return;
    };
    let clock = Arc::new(ManualClock::new(OffsetDateTime::now_utc()));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock.clone());
    let work = Work::submitted(&app, false).await;
    let other = capture::create_task(
        &app.pool,
        work.project,
        work.owner,
        atrium_core::TaskKind::Implementation,
        "Next assignment",
    )
    .await;
    sqlx::query("UPDATE tasks SET status='ready',priority=CASE WHEN id=$1 THEN 100 ELSE 0 END WHERE id IN ($1,$2)")
        .bind(work.task).bind(other).execute(&app.pool).await.unwrap();
    let supervisor = single_lane(&app).with_clock(clock.clone());
    let tick = expire_during_write(
        &app.pool,
        &clock,
        work.rendered.media,
        "supervisor_plans",
        supervisor.tick(clock.current()),
    )
    .await
    .unwrap();
    let planned = tick.plan.unwrap();
    assert_eq!(planned.entries.len(), 1);
    assert_eq!(planned.entries[0].task_id, other);
    assert_eq!(tick.enqueued_command_ids.len(), 1);
    let committed: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM capture_evidence_holds WHERE task_id=$1)
           AND NOT EXISTS(SELECT FROM supervisor_plan_entries WHERE task_id=$1)
           AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=$1)
           AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=$1)
           AND (SELECT count(*) FROM supervisor_plan_entries WHERE task_id=$2)=1
           AND (SELECT count(*) FROM budget_reservations WHERE task_id=$2 AND status='active')=1
           AND (SELECT count(*) FROM worker_commands WHERE task_id=$2 AND status='queued')=1
           AND (SELECT count(*) FROM events WHERE type='capture.evidence_missing' AND task_id=$1)=1
           AND (SELECT count(*) FROM audit_events WHERE action='capture.evidence_missing' AND target_id=$1)=1",
    ).bind(work.task).bind(other).fetch_one(&app.pool).await.unwrap();
    assert!(
        committed,
        "only the second plan may publish reservations, commands and events"
    );
    let claim = work.claim(&app, "run_task").await.unwrap();
    assert_eq!(claim["task_id"], json!(other));
    assert_eq!(claim["command_id"], json!(tick.enqueued_command_ids[0]));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn missing_media_or_trace_prevents_admission_until_the_original_is_restored() {
    let Some(db) = migrated_test_db_or_skip("capture_queue").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::submitted(&app, false).await;
    for id in [work.rendered.media, work.rendered.trace] {
        let restore = lose(&app, id).await;
        let denied = work.queue(&app).await;
        denied.assert_error(StatusCode::CONFLICT, "conflict");
        assert!(denied.text.contains("Capture"));
        assert_eq!(capture::count_rows(&app.pool, "worker_commands").await, 0);
        assert_eq!(
            capture::count_rows(&app.pool, "budget_reservations").await,
            0
        );
        restore();
    }
    let saved = with_one_connection(&app.pool, work.queue(&app)).await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
    assert_eq!(capture::count_rows(&app.pool, "worker_commands").await, 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn claim_checks_the_complete_intake_copy_and_original_redaction() {
    let Some(db) = migrated_test_db_or_skip("capture_claim").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::submitted(&app, true).await;
    let command: Uuid = sqlx::query_scalar("SELECT id FROM worker_commands WHERE task_id=$1")
        .bind(work.task)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let restore = lose(&app, work.rendered.trace).await;
    assert!(work.claim(&app, "run_task").await.is_none());
    restore();
    let link:Uuid=sqlx::query_scalar("DELETE FROM visual_round_artifacts WHERE artifact_id=$1
        AND round_id IN (SELECT round_id FROM visual_task_links WHERE task_id=$2) RETURNING round_id")
        .bind(work.rendered.trace).bind(work.task).fetch_one(&app.pool).await.unwrap();
    let supervisor = single_lane(&app);
    supervisor.tick(OffsetDateTime::now_utc()).await.unwrap();
    assert!(work.claim(&app, "run_task").await.is_none());
    let held: bool = sqlx::query_scalar(
        "SELECT t.attempts_used=0 AND t.infra_attempts=0 AND c.status='queued' AND c.run_id IS NULL
          AND NOT EXISTS(SELECT FROM runs WHERE task_id=t.id)
          AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')
          AND (SELECT count(*) FROM events WHERE task_id=t.id AND type='capture.evidence_missing')=1
         FROM tasks t JOIN worker_commands c ON c.task_id=t.id WHERE t.id=$1 AND c.id=$2",
    )
    .bind(work.task)
    .bind(command)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(held);
    sqlx::query(
        "INSERT INTO visual_round_artifacts (round_id,ordinal,kind,artifact_id,created_at)
                 VALUES ($1,1,'trace',$2,now())",
    )
    .bind(link)
    .bind(work.rendered.trace)
    .execute(&app.pool)
    .await
    .unwrap();
    supervisor.tick(OffsetDateTime::now_utc()).await.unwrap();
    let claimed = with_one_connection(&app.pool, work.claim(&app, "run_task"))
        .await
        .unwrap();
    assert_eq!(claimed["command_id"], json!(command));
    let payload = &claimed["payload"];
    for role in [
        &payload["agent_prompt"],
        &payload["reviewer_template"]["prompt"],
    ] {
        let prompt = role["text"].as_str().unwrap();
        assert!(
            prompt.contains("Preserve the tax column") && prompt.contains("login failed"),
            "{prompt}"
        );
        assert!(!prompt.contains("TEST_TracePassword"));
    }
    let pinned: bool = sqlx::query_scalar(
        "SELECT capture_review_sha256 IS NOT NULL AND design_review_sha256 IS NULL AND
         agent_prompt_sha256 IS NOT NULL AND reviewer_prompt_sha256 IS NOT NULL
         FROM runs WHERE task_id=$1",
    )
    .bind(work.task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(pinned);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_disappearing_input_during_claim_never_publishes_either_prompt() {
    let Some(db) = migrated_test_db_or_skip("capture_claim_delayed").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::submitted(&app, true).await;
    let response = during_write(
        &app.pool,
        "audit_events",
        work.claim(&app, "run_task"),
        async {
            let _lost = lose(&app, work.rendered.media).await;
        },
    )
    .await;
    assert!(response.is_none());
    assert_eq!(capture::count_rows(&app.pool, "runs").await, 0);
    let preserved: bool = sqlx::query_scalar(
        "SELECT t.attempts_used=0 AND c.run_id IS NULL AND c.lease_id IS NULL
         FROM tasks t JOIN worker_commands c ON c.task_id=t.id WHERE t.id=$1",
    )
    .bind(work.task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(preserved);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_lost_during_task_selection_rolls_back_the_resume() {
    delayed_admission(false).await;
}

#[tokio::test]
async fn capture_lost_during_verification_admission_cannot_pin_the_command() {
    delayed_admission(true).await;
}

async fn delayed_admission(pin: bool) {
    let Some(db) = migrated_test_db_or_skip("capture_delayed_admission").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::submitted(&app, true).await;
    let owner = p207::login(&app, "p406-owner@example.test").await;
    let revision: i64 = sqlx::query_scalar("SELECT revision FROM tasks WHERE id=$1")
        .bind(work.task)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let url = format!("/api/v1/projects/{}/loop", work.project);
    let (endpoint, body, expected) = if pin {
        (
            format!("/api/v1/tasks/{}/verify-existing", work.task),
            json!({"expected_revision":revision,"commit_sha":"a".repeat(40),"evidence_ref":"ticket:123"}),
            "active",
        )
    } else {
        let pause = send_json(
            &app,
            Method::POST,
            &format!("{url}/pause"),
            owner.mutation_headers(),
            Some(&json!({})),
        )
        .await;
        assert_eq!(pause.status, StatusCode::OK, "{}", pause.text);
        let deadline = atrium_contracts::time::Timestamp::from_unix_millis(
            (OffsetDateTime::now_utc().unix_timestamp() + 1800) * 1000,
        )
        .unwrap();
        (
            format!("{url}/resume"),
            json!({"expected_revision":pause.body["revision"],"only_task_id":work.task,"deadline_at":deadline}),
            "paused",
        )
    };
    let submit = async || {
        send_json(
            &app,
            Method::POST,
            &endpoint,
            owner.mutation_headers(),
            Some(&body),
        )
        .await
    };
    let mut restore = None;
    let response = during_write(&app.pool, "audit_events", submit(), async {
        restore = Some(lose(&app, work.rendered.trace).await);
    })
    .await;
    response.assert_error(StatusCode::CONFLICT, "conflict");
    assert!(response.text.contains("Capture"));
    let intact:bool=sqlx::query_scalar("SELECT l.state=$2 AND l.only_task_id IS NULL AND t.revision=$3
            AND NOT(c.payload ? 'verify_existing_sha') AND c.status='queued' AND c.attempt=0
            AND NOT EXISTS(SELECT FROM audit_events WHERE action='task.verify_existing')
        FROM tasks t JOIN worker_commands c ON c.task_id=t.id JOIN project_loops l ON l.project_id=t.project_id
        WHERE t.id=$1").bind(work.task).bind(expected).bind(revision).fetch_one(&app.pool).await.unwrap();
    assert!(intact);
    restore.unwrap()();
    let response = submit().await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn ops_retry_cannot_fund_a_run_after_a_file_disappears_during_the_audit() {
    let Some(db) = migrated_test_db_or_skip("capture_ops_audit").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::submitted(&app, true).await;
    let owner = p207::login(&app, "p406-owner@example.test").await;
    let command = work.claim(&app, "run_task").await.unwrap();
    let restore = lose(&app, work.rendered.media).await;
    work.finish(&app, &command).await;
    work.assert_refunded(&app).await;
    restore();
    // Let recovery restore the input, without admitting a new run during this test.
    let retry = async || {
        let mut headers = owner.mutation_headers();
        headers.insert(
            "idempotency-key",
            "retry-after-evidence-recovery".parse().unwrap(),
        );
        send_json(
            &app,
            Method::POST,
            &format!(
                "/api/v1/ops/actions/runs/{}/retry",
                command["run_id"].as_str().unwrap()
            ),
            headers,
            Some(&json!({"reason_code":"incident","note":"restore an interrupted run"})),
        )
        .await
    };
    let mut restore = None;
    let denied = during_write(&app.pool, "audit_events", retry(), async {
        restore = Some(lose(&app, work.rendered.media).await);
    })
    .await;
    denied.assert_error(StatusCode::CONFLICT, "conflict");
    assert!(denied.text.contains("Capture"));
    work.assert_refunded(&app).await;
    restore.unwrap()();
    let admitted = retry().await;
    assert_eq!(admitted.status, StatusCode::OK, "{}", admitted.text);
    assert_eq!(
        admitted.body["new_command_id"],
        work.claim(&app, "run_task").await.unwrap()["command_id"]
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn missing_capture_does_not_hold_capacity_or_raise_a_worker_incident() {
    let Some(db) = migrated_test_db_or_skip("capture_planning").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::submitted(&app, true).await;
    let _lost = lose(&app, work.rendered.media).await;
    let now = OffsetDateTime::now_utc() + time::Duration::seconds(70);
    let supervisor = single_lane(&app);
    let view = supervisor
        .project_ready_wait(work.project, now)
        .await
        .unwrap();
    assert_eq!(
        view.cause,
        Some(atrium_contracts::supervisor::ReadyWaitCause::Dependencies)
    );
    assert!(
        !view.alert && view.recommendation.contains("Capture"),
        "{view:?}"
    );
    assert_eq!(view.design_waiting_count, 0);
    assert_eq!(view.capture_waiting_count, 1);
    assert_eq!(
        capture::count_rows(&app.pool, "capture_evidence_holds").await,
        0
    );
    let other = capture::create_task(
        &app.pool,
        work.project,
        work.owner,
        atrium_core::TaskKind::Implementation,
        "Plain assignment",
    )
    .await;
    sqlx::query("UPDATE tasks SET status='ready' WHERE id=$1")
        .bind(other)
        .execute(&app.pool)
        .await
        .unwrap();
    let plan = supervisor.tick(now).await.unwrap().plan.unwrap();
    assert!(plan.entries.iter().all(|e| e.task_id != work.task));
    assert!(
        plan.entries
            .iter()
            .any(|e| e.task_id == other && e.command_id.is_some())
    );
    assert_eq!(
        work.claim(&app, "run_task").await.unwrap()["task_id"],
        json!(other)
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn redaction_metadata_is_required_before_another_model_phase() {
    let Some(db) = migrated_test_db_or_skip("capture_phase").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::submitted(&app, true).await;
    let command = work.claim(&app, "run_task").await.unwrap();
    assert_eq!(
        work.reviewer_lease(&app, &command).await.status,
        StatusCode::OK
    );
    sqlx::query("DELETE FROM visual_trace_metadata WHERE capture_id=$1 RETURNING capture_id")
        .bind(work.rendered.capture)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let denied = work.reviewer_lease(&app, &command).await;
    assert_eq!(
        denied.body["error"]["code"], "lease_lost",
        "{}",
        denied.text
    );
    work.finish(&app, &command).await;
    work.assert_refunded(&app).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn lost_capture_at_result_preserves_usage_and_only_retries_after_recovery() {
    let Some(db) = migrated_test_db_or_skip("capture_result").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::submitted(&app, true).await;
    let command = work.claim(&app, "run_task").await.unwrap();
    let restore = lose(&app, work.rendered.media).await;
    work.finish(&app, &command).await;
    work.assert_refunded(&app).await;
    single_lane(&app)
        .tick(OffsetDateTime::now_utc())
        .await
        .unwrap();
    assert!(work.claim(&app, "run_task").await.is_none());
    restore();
    single_lane(&app)
        .tick(OffsetDateTime::now_utc())
        .await
        .unwrap();
    let fresh = work.claim(&app, "run_task").await.unwrap();
    assert_ne!(command["run_id"], fresh["run_id"]);
    assert_eq!(fresh["task_id"], json!(work.task));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn simultaneous_loss_of_design_and_capture_holds_each_source_until_its_own_restore() {
    let Some(db) = migrated_test_db_or_skip("both_evidence_sources").await else {
        return;
    };
    let clock = Arc::new(ManualClock::new(OffsetDateTime::now_utc()));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock.clone());
    let work = Work::create(&app).await;
    let mut metadata = capture::screenshot_metadata(
        320,
        200,
        vec![capture::annotation_pin(
            0.5,
            0.5,
            1,
            Some("Preserve the tax column"),
        )],
    );
    metadata["task_id"] = json!(work.task);
    let upload = capture::upload_capture(
        &app,
        work.project,
        &work.admin.mutation_headers(),
        &metadata,
        Some(&capture::png_bytes(320, 200, 7)),
        None,
        None,
        "reference.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(upload.status, StatusCode::OK, "{}", upload.text);
    let media: Uuid =
        serde_json::from_value(upload.body["capture"]["media"]["artifact_id"].clone()).unwrap();
    let command = work.claim(&app, "run_task").await.unwrap();
    let hashes = async || {
        sqlx::query_as::<_, (String, String)>(
            "SELECT design_review_sha256,capture_review_sha256 FROM runs
            WHERE task_id=$1 ORDER BY created_at DESC,id DESC LIMIT 1",
        )
        .bind(work.task)
        .fetch_one(&app.pool)
        .await
        .unwrap()
    };
    let first = hashes().await;
    assert_ne!(first.0, first.1);
    let end = clock.current() + time::Duration::seconds(2);
    sqlx::query("UPDATE artifacts SET retention_until=$2 WHERE id=$1 RETURNING id")
        .bind(media)
        .bind(end)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let mut restore = None;
    during_write(
        &app.pool,
        "review_decisions",
        work.finish(&app, &command),
        async {
            restore = Some(lose(&app, work.rendered.preview_artifact_id).await);
            clock.set(end);
        },
    )
    .await;
    work.assert_refunded(&app).await;
    let held = async || {
        sqlx::query_as::<_, (bool, bool)>(
            "SELECT EXISTS(SELECT FROM design_implementation_holds WHERE task_id=$1),
           EXISTS(SELECT FROM capture_evidence_holds WHERE task_id=$1)",
        )
        .bind(work.task)
        .fetch_one(&app.pool)
        .await
        .unwrap()
    };
    assert_eq!(held().await, (true, true));
    let supervisor = single_lane(&app);
    let view = supervisor
        .project_ready_wait(work.project, end + time::Duration::seconds(61))
        .await
        .unwrap();
    assert_eq!(
        (view.design_waiting_count, view.capture_waiting_count),
        (1, 1)
    );
    restore.unwrap()();
    supervisor.tick(end).await.unwrap();
    assert_eq!(held().await, (false, true));
    assert!(work.claim(&app, "run_task").await.is_none());
    work.assert_refunded(&app).await;
    sqlx::query("UPDATE artifacts SET retention_until=NULL WHERE id=$1 RETURNING id")
        .bind(media)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    supervisor
        .tick(end + time::Duration::seconds(1))
        .await
        .unwrap();
    assert_eq!(held().await, (false, false));
    let next = work.claim(&app, "run_task").await.unwrap();
    assert_ne!(next["run_id"], command["run_id"]);
    assert_eq!(hashes().await, first);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_expiring_while_inserting_review_cannot_publish_the_result() {
    let Some(db) = migrated_test_db_or_skip("capture_expiring").await else {
        return;
    };
    let clock = Arc::new(ManualClock::new(OffsetDateTime::now_utc()));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock.clone());
    let work = Work::submitted(&app, true).await;
    let command = work.claim(&app, "run_task").await.unwrap();
    expire_during_write(
        &app.pool,
        &clock,
        work.rendered.trace,
        "review_decisions",
        work.finish(&app, &command),
    )
    .await;
    work.assert_refunded(&app).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn human_review_and_merge_require_the_verified_input() {
    let Some(db) = migrated_test_db_or_skip("capture_review").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::submitted(&app, true).await;
    sqlx::query("UPDATE projects SET review_policy='human_approval' WHERE id=$1")
        .bind(work.project)
        .execute(&app.pool)
        .await
        .unwrap();
    let command = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &command).await;
    let restore = lose(&app, work.rendered.media).await;
    let denied = work.review(&app, &command).await;
    denied.assert_error(StatusCode::CONFLICT, "conflict");
    let decisions = async || {
        sqlx::query_as::<_, (i64, i64)>(
            "SELECT count(*),count(*) FILTER(WHERE source='human')
            FROM review_decisions WHERE task_id=$1",
        )
        .bind(work.task)
        .fetch_one(&app.pool)
        .await
        .unwrap()
    };
    assert_eq!(
        decisions().await,
        (1, 0),
        "preserve the independent model review only"
    );
    assert!(work.claim(&app, "merge_run").await.is_none());
    restore();
    let approval = work.review(&app, &command).await;
    assert_eq!(approval.status, StatusCode::OK, "{}", approval.text);
    let restore = lose(&app, work.rendered.trace).await;
    assert!(work.claim(&app, "merge_run").await.is_none());
    restore();
    single_lane(&app)
        .tick(OffsetDateTime::now_utc())
        .await
        .unwrap();
    let merge = work.claim(&app, "merge_run").await.unwrap();
    assert_eq!(merge["run_id"], command["run_id"]);
    assert_eq!(decisions().await, (2, 1));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn human_round_writes_wait_for_merge_reconciliation_including_after_lease_loss() {
    let Some(db) = migrated_test_db_or_skip("capture_during_merge").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::submitted(&app, true).await;
    let metadata = capture::screenshot_metadata(320, 200, vec![]);
    let submit = async |key: &str| {
        capture::upload_round_multipart(
            &app,
            work.task,
            &with_idem(work.admin.mutation_headers(), key),
            &metadata,
            &capture::png_bytes(320, 200, 7),
            "update.png",
        )
        .await
    };
    let attach = async |key: &str| {
        send_json(&app,Method::POST,&format!("/api/v1/tasks/{}/rounds",work.task),
            with_idem(work.admin.mutation_headers(),key),
            Some(&json!({"capture_id":work.rendered.capture,"kind":"revision","summary":"Updated intake"}))).await
    };
    let uploaded = submit("before-merge").await;
    assert_eq!(uploaded.status, StatusCode::OK, "{}", uploaded.text);
    let attached = attach("attached-before-merge").await;
    assert_eq!(attached.status, StatusCode::OK, "{}", attached.text);
    let command = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &command).await;
    let first = work.claim(&app, "merge_run").await.unwrap();
    let count = capture::count_rows(&app.pool, "visual_rounds").await;
    for expired in [false, true] {
        if expired {
            QueueService::new(app.pool.clone())
                .with_artifact_store(app.state.artifact_store())
                .recover_expired(OffsetDateTime::now_utc() + time::Duration::seconds(140))
                .await
                .unwrap();
        }
        assert_eq!(submit("before-merge").await.body, uploaded.body);
        assert_eq!(attach("attached-before-merge").await.body, attached.body);
        for response in [
            submit("during-merge").await,
            attach("attached-during-merge").await,
        ] {
            assert_eq!(response.status, StatusCode::CONFLICT, "{}", response.text);
            assert_eq!(
                response.body["error"]["details"]["reason_code"],
                "merge_started"
            );
        }
        assert_eq!(capture::count_rows(&app.pool, "visual_rounds").await, count);
    }
    let retry = work.claim(&app, "merge_run").await.unwrap();
    assert_eq!(retry["run_id"], first["run_id"]);
    assert_ne!(retry["command_id"], first["command_id"]);
    work.finish(&app, &retry).await;
    assert_eq!(capture::count_rows(&app.pool, "review_decisions").await, 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn changed_inputs_must_survive_readmission_from_worker_completion() {
    superseded_retry("run_task").await;
}

#[tokio::test]
async fn changed_inputs_must_survive_readmission_from_human_review() {
    superseded_retry("review").await;
}

#[tokio::test]
async fn changed_inputs_must_survive_readmission_from_merge_claim() {
    superseded_retry("merge_run").await;
}

async fn superseded_retry(stage: &str) {
    let Some(db) = migrated_test_db_or_skip("capture_superseded_retry").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::submitted(&app, true).await;
    if stage == "review" {
        sqlx::query("UPDATE projects SET review_policy='human_approval' WHERE id=$1 RETURNING id")
            .bind(work.project)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    }
    let command = work.claim(&app, "run_task").await.unwrap();
    if stage != "run_task" {
        work.finish(&app, &command).await;
    }
    let added = capture::upload_round_multipart(
        &app,
        work.task,
        &work.admin.mutation_headers(),
        &capture::screenshot_metadata(
            320,
            200,
            vec![capture::annotation_pin(
                0.5,
                0.4,
                1,
                Some("Keep payment date"),
            )],
        ),
        &capture::png_bytes(320, 200, 17),
        "second.png",
    )
    .await;
    assert_eq!(added.status, StatusCode::OK, "{}", added.text);
    let process = async || match stage {
        "review" => work
            .review(&app, &command)
            .await
            .assert_error(StatusCode::CONFLICT, "conflict"),
        "merge_run" => assert!(work.claim(&app, "merge_run").await.is_none()),
        _ => work.finish(&app, &command).await,
    };
    let mut restore = None;
    super::readmission::at_replacement(&app, process(), async {
        restore = Some(lose(&app, work.rendered.trace).await);
    })
    .await;
    let unfunded:bool = sqlx::query_scalar(
        "SELECT NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=$1 AND status='active')
           AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=$1 AND kind='run_task' AND status='queued')
           AND NOT EXISTS(SELECT FROM review_decisions WHERE task_id=$1 AND source='human')
           AND NOT EXISTS(SELECT FROM events WHERE task_id=$1 AND payload->>'event_type'='run.infrastructure_failure'
               AND payload->>'next_command_id' IS NOT NULL)
           AND (SELECT count(*) FROM spend_ledger WHERE run_id=$2)=1",
    ).bind(work.task).bind(serde_json::from_value::<Uuid>(command["run_id"].clone()).unwrap())
        .fetch_one(&app.pool).await.unwrap();
    assert!(
        unfunded,
        "{stage} funded a retry after the Capture trace disappeared"
    );
    if stage == "run_task" {
        work.assert_refunded(&app).await;
    }
    restore.unwrap()();
    if stage != "run_task" {
        process().await;
    }
    single_lane(&app)
        .tick(OffsetDateTime::now_utc())
        .await
        .unwrap();
    let fresh = work.claim(&app, "run_task").await.unwrap();
    assert_ne!(command["run_id"], fresh["run_id"]);
    assert!(
        fresh["payload"]["agent_prompt"]["text"]
            .as_str()
            .unwrap()
            .contains("Keep payment date")
    );
    let attempts: (i32, i32) =
        sqlx::query_as("SELECT attempts_used,infra_attempts FROM tasks WHERE id=$1")
            .bind(work.task)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(attempts, (1, 1));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn historical_merge_without_a_capture_hash_does_not_starve_another_claim() {
    uncertain_merge(false).await;
}

#[tokio::test]
async fn uncertain_merge_with_a_mismatched_hash_does_not_block_the_planner() {
    uncertain_merge(true).await;
}

// Both Hub entry points must show a durable hold even if the earlier
// lease-loss event and the new hold were delivered in different batches.
async fn merge_snapshot(
    app: &TestApp,
    work: &Work<Inputs>,
    run: Uuid,
    held: bool,
    released: bool,
) -> u64 {
    let detail = send_json(
        app,
        Method::GET,
        &format!("/api/v1/runs/{run}"),
        work.admin.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
    let view = &detail.body["run"];
    assert_eq!(view["id"], json!(run));
    assert_eq!(view["merge_evidence_held_at"].is_string(), held);
    assert_eq!(view["agent_released_at"].is_string(), released);
    assert!(view.get("capture_review_sha256").is_none());
    assert!(view.get("design_review_sha256").is_none());
    for path in [
        format!("/api/v1/projects/{}/runs", work.project),
        format!("/api/v1/tasks/{}/runs", work.task),
    ] {
        let response = send_json(app, Method::GET, &path, work.admin.read_headers(), None).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        let listed = response.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["id"] == json!(run))
            .expect("visible reviewed run");
        assert_eq!(
            listed["merge_evidence_held_at"],
            view["merge_evidence_held_at"]
        );
        assert_eq!(listed["revision"], view["revision"]);
        assert_eq!(listed["agent_released_at"], view["agent_released_at"]);
    }
    view["revision"].as_u64().unwrap()
}

async fn uncertain_merge(plan: bool) {
    let Some(db) = migrated_test_db_or_skip("capture_historical_merge").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::submitted(&app, true).await;
    let command = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &command).await;
    let first = work.claim(&app, "merge_run").await.unwrap();
    let report = QueueService::new(app.pool.clone())
        .with_artifact_store(app.state.artifact_store())
        .recover_expired(OffsetDateTime::now_utc() + time::Duration::seconds(140))
        .await
        .unwrap();
    let replacement = report.recovered_commands[0].new_command_id.unwrap();
    // The run predates the input fingerprint migration. The old worker may
    // already have merged, so neither the approval nor its retry can be reset.
    let expected = plan.then(|| "a".repeat(64));
    sqlx::query("UPDATE runs SET capture_review_sha256=$2 WHERE task_id=$1 RETURNING id")
        .bind(work.task)
        .bind(&expected)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let other = capture::create_task(
        &app.pool,
        work.project,
        work.owner,
        atrium_core::TaskKind::Implementation,
        "Independent implementation",
    )
    .await;
    sqlx::query("UPDATE worker_commands SET priority=100 WHERE id=$1 RETURNING id")
        .bind(replacement)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    if plan {
        sqlx::query("UPDATE tasks SET status='ready' WHERE id=$1 RETURNING id")
            .bind(other)
            .fetch_one(&app.pool)
            .await
            .unwrap();
        let tick = single_lane(&app)
            .tick(OffsetDateTime::now_utc())
            .await
            .unwrap();
        assert_eq!(
            tick.enqueued_command_ids.len(),
            1,
            "an uncertain merge occupied the project lane"
        );
        assert_eq!(tick.plan.unwrap().entries[0].task_id, other);
    } else {
        capture::queue_task(&app.pool, other, work.owner).await;
    }
    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/claim",
        p406::worker_headers(&work.token),
        Some(&json!({
            "worker_id":work.worker, "supported_kinds":["merge_run","run_task"],
            "available_slots":1,"wait_ms":0
        })),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["command"]["task_id"], json!(other));
    let intact: bool = sqlx::query_scalar(
        "SELECT t.status='review' AND t.attempts_used=1 AND t.infra_attempts=1
           AND c.status='queued' AND c.claimed_at IS NULL AND c.run_id=$2
           AND r.merge_commit IS NULL AND r.capture_review_sha256 IS NOT DISTINCT FROM $3
           AND r.design_agent_released_at IS NOT NULL AND r.merge_evidence_held_at IS NOT NULL
           AND (SELECT count(*) FROM events WHERE run_id=r.id AND type='run.event'
                AND payload->>'event_type'='merge.evidence_unverified')=1
           AND (SELECT count(*) FROM audit_events WHERE target_id=r.id AND action='merge.evidence_unverified')=1
           AND (SELECT count(*) FROM review_decisions WHERE run_id=r.id)=1
           AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=t.id AND kind='run_task' AND status='queued')
         FROM worker_commands c JOIN tasks t ON t.id=c.task_id JOIN runs r ON r.id=c.run_id WHERE c.id=$1",
    )
    .bind(replacement)
    .bind(serde_json::from_value::<Uuid>(first["run_id"].clone()).unwrap())
    .bind(expected)
    .fetch_one(&app.pool).await.unwrap();
    assert!(intact);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn uncertain_merge_resumes_only_the_original_review_after_input_recovery() {
    let Some(db) = migrated_test_db_or_skip("capture_merge_original").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::submitted(&app, true).await;
    let builder = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &builder).await;
    let merge = work.claim(&app, "merge_run").await.unwrap();
    let run: Uuid = serde_json::from_value(merge["run_id"].clone()).unwrap();
    let before = merge_snapshot(&app, &work, run, false, false).await;
    let original: String = sqlx::query_scalar("SELECT capture_review_sha256 FROM runs WHERE id=$1")
        .bind(run)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let report = QueueService::new(app.pool.clone())
        .with_artifact_store(app.state.artifact_store())
        .recover_expired(OffsetDateTime::now_utc() + time::Duration::seconds(140))
        .await
        .unwrap();
    let retry = report.recovered_commands[0].new_command_id.unwrap();
    // Simulate incomplete recovery of the original run record. Neither
    // scheduler nor claim may use the current files to fill a missing hash.
    sqlx::query("UPDATE runs SET capture_review_sha256=NULL WHERE id=$1 RETURNING id")
        .bind(run)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let supervisor = single_lane(&app);
    for _ in 0..2 {
        supervisor.tick(OffsetDateTime::now_utc()).await.unwrap();
        assert!(work.claim(&app, "merge_run").await.is_none());
    }
    let held = async || {
        sqlx::query_scalar::<_, bool>(
        "SELECT t.status='review' AND t.attempts_used=1 AND t.infra_attempts=1
            AND r.merge_evidence_held_at IS NOT NULL AND r.merge_commit IS NULL
            AND c.status='queued' AND c.attempt=0 AND c.claimed_at IS NULL
            AND (SELECT count(*) FROM audit_events WHERE action='merge.evidence_unverified' AND target_id=r.id)=1
            AND NOT EXISTS(SELECT FROM audit_events WHERE action='merge.evidence_verified' AND target_id=r.id)
            AND NOT EXISTS(SELECT FROM events WHERE run_id=r.id AND payload->>'event_type'='merge.evidence_verified')
         FROM runs r JOIN tasks t ON t.id=r.task_id JOIN worker_commands c ON c.run_id=r.id
         WHERE r.id=$1 AND c.id=$2",
    ).bind(run).bind(retry).fetch_one(&app.pool).await.unwrap()
    };
    assert!(held().await);
    let waiting = merge_snapshot(&app, &work, run, true, true).await;
    assert!(waiting > before);
    let recorded: i64 = sqlx::query_scalar(
        "SELECT resource_revision FROM events WHERE run_id=$1 AND type='run.event'
         AND actor_type='system' AND resource_id=run_id::text AND payload->>'event_type'='merge.evidence_unverified'",
    ).bind(run).fetch_one(&app.pool).await.unwrap();
    assert_eq!(u64::try_from(recorded).unwrap(), waiting);
    // Only the original persisted fingerprint is restored by the fixture.
    sqlx::query("UPDATE runs SET capture_review_sha256=$2 WHERE id=$1 AND capture_review_sha256 IS NULL RETURNING id")
        .bind(run).bind(&original).fetch_one(&app.pool).await.unwrap();
    supervisor.tick(OffsetDateTime::now_utc()).await.unwrap();
    assert!(
        held().await,
        "only a successful merge claim can lift the hold"
    );
    let mut restore = None;
    let lost = during_write(
        &app.pool,
        "audit_events",
        work.claim(&app, "merge_run"),
        async {
            restore = Some(app.lose_blob(work.rendered.trace).await);
        },
    )
    .await;
    assert!(lost.is_none());
    assert!(held().await);
    assert_eq!(merge_snapshot(&app, &work, run, true, true).await, waiting);
    restore.unwrap()();
    let resumed = work
        .claim(&app, "merge_run")
        .await
        .expect("restored original merge");
    assert_eq!(resumed["command_id"], json!(retry));
    assert_eq!(resumed["run_id"], builder["run_id"]);
    assert_ne!(resumed["lease_id"], merge["lease_id"]);
    let claimed = merge_snapshot(&app, &work, run, false, true).await;
    assert_eq!(claimed, waiting + 1);
    work.finish(&app, &resumed).await;
    let intact: bool = sqlx::query_scalar(
        "SELECT r.merge_evidence_held_at IS NULL AND r.capture_review_sha256=$2
            AND r.merge_commit=$3 AND r.status='succeeded' AND t.attempts_used=1 AND t.infra_attempts=1
            AND (SELECT count(*) FROM runs WHERE task_id=t.id)=1
            AND (SELECT count(*) FROM worker_commands WHERE task_id=t.id AND kind='run_task')=1
            AND (SELECT count(*) FROM review_decisions WHERE run_id=r.id AND verdict='approve')=1
            AND (SELECT count(*) FROM audit_events WHERE action='merge.evidence_verified' AND target_id=r.id)=1
            AND (SELECT count(*) FROM events WHERE run_id=r.id AND payload->>'event_type'='merge.evidence_verified'
                AND actor_type='system' AND resource_revision=$4)=1
            AND EXISTS(SELECT FROM events WHERE run_id=r.id AND type='run.status_changed'
                 AND payload->>'task_id'=r.task_id::text AND payload->>'to_status'='succeeded')
            AND (SELECT count(*) FROM events WHERE run_id=r.id AND payload->>'event_type'='merge.evidence_unverified')=1
         FROM runs r JOIN tasks t ON t.id=r.task_id WHERE r.id=$1",
    ).bind(run).bind(original).bind("c".repeat(40)).bind(i64::try_from(claimed).unwrap())
        .fetch_one(&app.pool).await.unwrap();
    assert!(intact);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn newly_attached_input_supersedes_an_unstarted_merge_and_requires_new_prompts() {
    let Some(db) = migrated_test_db_or_skip("capture_updated").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::submitted(&app, true).await;
    let command = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &command).await;
    let metadata = capture::screenshot_metadata(
        320,
        200,
        vec![capture::annotation_pin(
            0.5,
            0.5,
            1,
            Some("Keep the delivery date"),
        )],
    );
    let added = capture::upload_round_multipart(
        &app,
        work.task,
        &work.admin.mutation_headers(),
        &metadata,
        &capture::png_bytes(320, 200, 7),
        "second.png",
    )
    .await;
    assert_eq!(added.status, StatusCode::OK, "{}", added.text);
    assert!(work.claim(&app, "merge_run").await.is_none());
    let revoked: bool = sqlx::query_scalar(
        "SELECT t.status='ready' AND t.attempts_used=0 AND t.infra_attempts=1 AND r.status='failed'
          AND r.failure_reason='artifact_io_failed' AND c.status='cancelled'
          AND EXISTS(SELECT FROM review_decisions WHERE run_id=r.id)
         FROM tasks t JOIN runs r ON r.task_id=t.id JOIN worker_commands c ON c.run_id=r.id
         WHERE t.id=$1 AND c.kind='merge_run'",
    )
    .bind(work.task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(revoked);
    let fresh = work.claim(&app, "run_task").await.unwrap();
    assert_ne!(command["run_id"], fresh["run_id"]);
    let prompt = fresh["payload"]["agent_prompt"]["text"].as_str().unwrap();
    assert!(
        prompt.contains("Keep the delivery date") && prompt.contains("Preserve the tax column")
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn deleted_last_note_cannot_turn_an_annotated_intake_into_an_empty_one() {
    let Some(db) = migrated_test_db_or_skip("capture_lost_note").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::submitted(&app, true).await;
    sqlx::query("DELETE FROM visual_annotations WHERE capture_id=$1 RETURNING id")
        .bind(work.rendered.capture)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert!(work.claim(&app, "run_task").await.is_none());
    assert_eq!(capture::count_rows(&app.pool, "runs").await, 0);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn loss_of_the_intake_round_and_link_cannot_remove_the_requirement() {
    let Some(db) = migrated_test_db_or_skip("capture_lost_link").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::submitted(&app, true).await;
    let id: Uuid =
        sqlx::query_scalar("DELETE FROM visual_task_links WHERE task_id=$1 RETURNING round_id")
            .bind(work.task)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    sqlx::query("DELETE FROM visual_round_artifacts WHERE round_id=$1")
        .bind(id)
        .execute(&app.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM visual_rounds WHERE id=$1 RETURNING id")
        .bind(id)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert!(work.claim(&app, "run_task").await.is_none());
    assert_eq!(capture::count_rows(&app.pool, "runs").await, 0);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn corrupt_trace_must_fail_prompt_assembly_without_hiding_its_loss() {
    let Some(db) = migrated_test_db_or_skip("capture_prompt").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::submitted(&app, true).await;
    let read = async || {
        atrium_server::visual_proof::load_task_visual_evidence(
            &app.state,
            work.task,
            &atrium_core::visual_evidence::VisualEvidenceLimits::default(),
        )
        .await
    };
    let full = read().await.unwrap();
    assert!(
        full[0]
            .trace_entries
            .iter()
            .any(|entry| entry.summary.contains("login failed"))
    );
    let restore = lose(&app, work.rendered.trace).await;
    assert_eq!(read().await.unwrap_err().status(), StatusCode::CONFLICT);
    restore();
    assert_eq!(full, read().await.unwrap());
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn preserve_an_actual_merge_and_require_fresh_acceptance_after_capture_restoration() {
    let Some(db) = migrated_test_db_or_skip("capture_acceptance").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::submitted(&app, true).await;
    let command = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &command).await;
    let merge = work.claim(&app, "merge_run").await.unwrap();
    let restore = lose(&app, work.rendered.media).await;
    work.finish(&app, &merge).await;
    let token = create_pat(
        &app.pool,
        work.owner,
        &[work.project],
        &["acceptance:verify"],
        false,
        "verifier",
    )
    .await;
    let version = async || {
        sqlx::query_as::<_,(Uuid,i64)>(
            "SELECT p.version,t.revision FROM tasks t JOIN goal_acceptance_plans p ON p.task_id=t.id
             JOIN runs r ON r.task_id=t.id WHERE t.id=$1 AND p.build_commit=$2 AND r.merge_commit=$2
               AND t.status='blocked' AND p.accepted_at IS NULL AND r.status='succeeded'")
            .bind(work.task).bind("c".repeat(40)).fetch_one(&app.pool).await.unwrap()
    };
    let post = async |(version, revision): (Uuid, i64)| {
        let now = OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000;
        send_json(&app,Method::POST,&format!("/api/v1/tasks/{}/acceptance",work.task),bearer_headers(&token),
            Some(&json!({"version":version,"expected_revision":revision,"build_commit":"c".repeat(40),
                "check_key":"original","observed_at_ms":now,"result":"passed","assertions":1,
                "evidence":format!("sha256:{}","d".repeat(64))}))).await
    };
    let previous = version().await;
    post(previous)
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    restore();
    post(previous)
        .await
        .assert_error(StatusCode::CONFLICT, "revision_conflict");
    let renewed = version().await;
    assert_eq!(renewed.0, previous.0);
    assert!(renewed.1 > previous.1);
    assert_eq!(
        capture::count_rows(&app.pool, "goal_acceptance_reports").await,
        0
    );
    let accepted = post(renewed).await;
    assert_eq!(accepted.body["status"], "done", "{}", accepted.text);
    assert_eq!(capture::count_rows(&app.pool, "runs").await, 1);
    db.cleanup().await.unwrap();
}

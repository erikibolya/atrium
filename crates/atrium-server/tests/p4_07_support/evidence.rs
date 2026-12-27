//! Lose proof between real HTTP operations, including after a task was admitted.

use super::*;
use atrium_server::queue::QueueService;
use p407::{RenderedVariant, artifact_storage_key, blob_path};

#[path = "evidence/budget.rs"]
mod budget;

#[path = "evidence/capture_inputs.rs"]
mod capture_inputs;

#[path = "evidence/retention.rs"]
mod retention;

#[path = "evidence/readmission.rs"]
mod readmission;

fn single_lane(app: &TestApp) -> atrium_server::supervisor::SupervisorService {
    use atrium_server::supervisor::{SupervisorConfig, SupervisorService};
    SupervisorService::with_config(
        app.pool.clone(),
        SupervisorConfig {
            base_project_capacity: Some(1),
            ready_wait_threshold: std::time::Duration::from_secs(60),
            ..Default::default()
        },
    )
    .with_artifact_store(app.state.artifact_store())
}

struct Work<R = RenderedVariant> {
    project: Uuid,
    owner: Uuid,
    admin: p207::Session,
    rendered: R,
    task: Uuid,
    token: String,
    worker: Uuid,
}

impl Work {
    async fn create(app: &TestApp) -> Self {
        let (owner, manager, _, _, _, _, project, _, _, admin, member, ..) =
            p406::seed_design_project(app).await;
        sqlx::query("UPDATE projects SET review_policy='full_autonomy', verify_command='cargo test' WHERE id=$1")
            .bind(project).execute(&app.pool).await.unwrap();
        let rendered = render_one_variant(
            app,
            manager,
            &member,
            project,
            b"<html><body>Approved reference</body></html>",
        )
        .await;
        approve_variant_decision(
            app,
            &member,
            project,
            rendered.study_id,
            rendered.variant_id,
        )
        .await;
        let handoff = create_handoff(app, &member, project, rendered.study_id).await;
        assert_eq!(handoff["implementation_task"]["status"], "ready");
        let task = Uuid::parse_str(handoff["implementation_task"]["id"].as_str().unwrap()).unwrap();
        Self::register(app, manager, project, owner, admin, task, rendered).await
    }

    async fn lose_preview(&self, app: &TestApp) {
        let key = artifact_storage_key(app, self.rendered.preview_artifact_id).await;
        std::fs::remove_file(blob_path(app, &key)).unwrap();
    }
}

impl<R> Work<R> {
    async fn register(
        app: &TestApp,
        manager: Uuid,
        project: Uuid,
        owner: Uuid,
        admin: p207::Session,
        task: Uuid,
        rendered: R,
    ) -> Self {
        let token = p406::create_agent_token(
            &app.pool,
            manager,
            project,
            &[
                "worker:register",
                "worker:claim",
                "worker:execute",
                "worker:lease",
                "worker:events",
                "worker:result",
            ],
        )
        .await;
        let response = send_json(app, Method::POST, "/api/v1/worker/register",
            p406::worker_headers(&token), Some(&json!({
                "protocol_version":1,"name":"implementation","version":"0.1.0","build_commit":"abc1234",
                "os":"linux","arch":"x86_64","capacity":{"slots":1,"labels":["test"]},
                "capabilities":{"command_kinds":["run_task","merge_run"],"sandboxes":["process"],
                    "toolchains":[],"opencode":{"version":"0.15.2"}}
            }))).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        let worker = Uuid::parse_str(response.body["worker_id"].as_str().unwrap()).unwrap();
        Self {
            project,
            owner,
            admin,
            rendered,
            task,
            token,
            worker,
        }
    }

    async fn claim(&self, app: &TestApp, kind: &str) -> Option<Value> {
        let response = send_json(
            app,
            Method::POST,
            "/api/v1/worker/claim",
            p406::worker_headers(&self.token),
            Some(&json!({
                "worker_id":self.worker,"supported_kinds":[kind],"available_slots":1,"wait_ms":0
            })),
        )
        .await;
        if response.status == StatusCode::NO_CONTENT {
            return None;
        }
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(response.body["command"]["kind"], kind);
        Some(response.body["command"].clone())
    }

    async fn finish(&self, app: &TestApp, command: &Value) {
        let branch = format!("atrium/task-{}", self.task);
        let result = if command["kind"] == "run_task" {
            json!({"branch_name":branch,"base_branch":"dev","base_commit":"a".repeat(40),
                "head_commit":"b".repeat(40),"changed_files":["src/lib.rs"],
                "verify":{"command":"cargo test","exit_code":0,"timed_out":false,"duration_ms":1,
                          "output":"passed","output_truncated":false},
                "reviewer":{"verdict":"approve","session_id":"independent-review","summary":"Approved"}})
        } else {
            json!({"target_branch":"dev","task_branch":branch,"merged":true,
                   "target_head":"c".repeat(40),"merge_commit":"c".repeat(40)})
        };
        for replay in [false, true] {
            let response = p406::send_command_result(
                app,
                &self.token,
                self.worker,
                command,
                "succeeded",
                Some(result.clone()),
                None,
            )
            .await;
            assert_eq!(response.status, StatusCode::OK, "{}", response.text);
            assert_eq!(
                response.header("x-atrium-idempotent-replay"),
                replay.then_some("true")
            );
        }
    }

    async fn conflict(&self, app: &TestApp, merge: &Value) -> p207::TestResponse {
        p406::send_command_result(app,&self.token,self.worker,merge,"failed",
            Some(json!({"target_branch":"dev","task_branch":format!("atrium/task-{}",self.task),
                "merged":false,"conflict":{"paths":["src/lib.rs"],"message":"Merge conflict in src/lib.rs"},
                "failure_reason":"merge_conflict","post_merge_status":"target_unchanged"})),
            Some(json!({"code":"merge_conflict","classification":"task","retryable":false,
                "message":"Merge conflict in src/lib.rs","details":{}}))).await
    }
}

impl Work {
    async fn recover(&self, app: &TestApp) {
        self.restore(app, false).await;
    }

    async fn restore(&self, app: &TestApp, same: bool) {
        let response = send_rebuild(
            app,
            self.admin.mutation_headers(),
            self.project,
            self.rendered.variant_id,
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        let command =
            p406::claim_design_render(app, &self.rendered.token, self.rendered.worker_id).await;
        let result = if same {
            p407::complete_rebuild_with_assets(
                app,
                &self.rendered.token,
                self.rendered.worker_id,
                &command,
                &self.rendered.preview_html,
                &self.rendered.screenshot_png,
                &[],
            )
            .await
        } else {
            complete_rebuild_with_preview(
                app,
                &self.rendered.token,
                self.rendered.worker_id,
                &command,
                b"<html><body>Rebuilt reference</body></html>",
            )
            .await
        };
        assert_eq!(result.status, StatusCode::OK, "{}", result.text);
        let row = preview_rebuild_row(app, self.rendered.variant_id).await;
        assert_eq!(row.get::<String, _>("state"), "succeeded");
        assert_eq!(
            row.get::<Option<bool>, _>("content_hash_equivalent"),
            Some(same)
        );
    }
}

impl<R> Work<R> {
    async fn review(&self, app: &TestApp, command: &Value) -> p207::TestResponse {
        let run = command["run_id"].as_str().unwrap();
        send_json(
            app,
            Method::POST,
            &format!("/api/v1/runs/{run}/review"),
            self.admin.mutation_headers(),
            Some(&json!({"decision":"approve"})),
        )
        .await
    }

    async fn reviewer_lease(&self, app: &TestApp, command: &Value) -> p207::TestResponse {
        let lease_id = command["lease_id"].as_str().unwrap();
        send_json(
            app,
            Method::POST,
            &format!("/api/v1/worker/leases/{lease_id}/extend?phase=reviewer"),
            p406::worker_headers(&self.token),
            Some(&json!({"worker_id":self.worker,
            "lease_token":command["lease_token"],"extend_ms":120_000})),
        )
        .await
    }
}

impl Work {
    async fn assert_fresh_attempt(&self, app: &TestApp, previous: &Value) {
        let persisted:bool = sqlx::query_scalar(
            "SELECT t.status='ready' AND t.attempts_used=0 AND t.infra_attempts=1
              AND NOT h.pending_rebuild AND r.status='failed' AND r.failure_reason='artifact_io_failed'
              AND (SELECT count(*) FROM worker_commands WHERE task_id=t.id AND kind='run_task' AND status='queued')=1
              AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=t.id AND kind='merge_run' AND status IN ('queued','claimed','running'))
             FROM tasks t JOIN design_handoffs h ON h.id=t.design_handoff_id
             JOIN runs r ON r.task_id=t.id WHERE t.id=$1 AND r.id=$2")
            .bind(self.task).bind(Uuid::parse_str(previous["run_id"].as_str().unwrap()).unwrap())
            .fetch_one(&app.pool).await.unwrap();
        assert!(persisted);
        let fresh = self.claim(app, "run_task").await.expect("one replacement");
        assert_ne!(fresh["run_id"], previous["run_id"]);
        let preview: Uuid =
            sqlx::query_scalar("SELECT preview_artifact_id FROM design_variants WHERE id=$1")
                .bind(self.rendered.variant_id)
                .fetch_one(&app.pool)
                .await
                .unwrap();
        let description = fresh["payload"]["task"]["description"].as_str().unwrap();
        assert!(description.contains(&preview.to_string()), "{description}");
        assert!(!description.contains(&self.rendered.preview_artifact_id.to_string()));
        self.finish(app, &fresh).await;
        let merge = self.claim(app, "merge_run").await.expect("fresh approval");
        assert_eq!(merge["run_id"], fresh["run_id"]);
    }
}

#[tokio::test]
async fn lost_proof_at_claim_does_not_spend_an_attempt_or_starve_other_work() {
    let Some(db) = migrated_test_db_or_skip("design_proof_claim").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    work.lose_preview(&app).await;
    let other = capture::create_task(
        &app.pool,
        work.project,
        work.owner,
        atrium_core::TaskKind::Implementation,
        "Unrelated task",
    )
    .await;
    capture::queue_task(&app.pool, other, work.owner).await;
    let command = work.claim(&app, "run_task").await.unwrap();
    assert_eq!(command["task_id"], other.to_string());
    let held: bool = sqlx::query_scalar(
        "SELECT h.pending_rebuild AND t.attempts_used=0 AND t.infra_attempts=0
         AND NOT EXISTS(SELECT FROM runs WHERE task_id=t.id) AND c.status='queued'
         FROM tasks t JOIN design_handoffs h ON h.id=t.design_handoff_id
         JOIN worker_commands c ON c.task_id=t.id WHERE t.id=$1",
    )
    .bind(work.task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(held);
    work.recover(&app).await;
    let fresh: Uuid =
        sqlx::query_scalar("SELECT preview_artifact_id FROM design_variants WHERE id=$1")
            .bind(work.rendered.variant_id)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    let task = atrium_server::queue::QueueService::new(app.pool.clone())
        .get_task(work.task)
        .await
        .unwrap()
        .unwrap();
    assert!(
        task.description.contains(&fresh.to_string()),
        "{}",
        task.description
    );
    assert!(
        !task
            .description
            .contains(&work.rendered.preview_artifact_id.to_string())
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM worker_commands WHERE task_id=$1")
            .bind(work.task)
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        1
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn proof_lost_during_implementation_preserves_the_receipt_and_blocks_review() {
    let Some(db) = migrated_test_db_or_skip("design_proof_result").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let command = work.claim(&app, "run_task").await.unwrap();
    assert_eq!(command["task_id"], work.task.to_string());
    work.lose_preview(&app).await;
    work.finish(&app, &command).await;
    let held: bool = sqlx::query_scalar(
        "SELECT t.attempts_used=0 AND t.infra_attempts=1 AND h.pending_rebuild
         AND r.status='failed' AND r.failure_reason='artifact_io_failed'
         AND c.status='failed' AND c.result->>'status'='succeeded'
         AND NOT EXISTS(SELECT FROM review_decisions WHERE run_id=r.id)
         AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=t.id AND kind='merge_run')
         FROM tasks t JOIN design_handoffs h ON h.id=t.design_handoff_id
         JOIN runs r ON r.task_id=t.id JOIN worker_commands c ON c.run_id=r.id AND c.kind='run_task'
         WHERE t.id=$1",
    )
    .bind(work.task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(held);
    assert!(work.claim(&app, "run_task").await.is_none());
    work.recover(&app).await;
    let retry = work
        .claim(&app, "run_task")
        .await
        .expect("recovered implementation");
    assert_ne!(command["command_id"], retry["command_id"]);
    assert_eq!(retry["task_id"], work.task.to_string());
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_queued_merge_waits_for_missing_proof() {
    let Some(db) = migrated_test_db_or_skip("design_proof_merge").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let command = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &command).await;
    work.lose_preview(&app).await;
    assert!(work.claim(&app, "merge_run").await.is_none());
    let held: bool = sqlx::query_scalar(
        "SELECT h.pending_rebuild AND c.status='queued' AND c.lease_id IS NULL
         FROM design_handoffs h JOIN worker_commands c ON c.task_id=h.implementation_task_id
         WHERE c.task_id=$1 AND c.kind='merge_run'",
    )
    .bind(work.task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(held);
    work.restore(&app, true).await;
    let restored = work
        .claim(&app, "merge_run")
        .await
        .expect("same verified content");
    assert_eq!(restored["run_id"], command["run_id"]);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn reviewer_phase_cannot_start_after_losing_approved_proof() {
    let Some(db) = migrated_test_db_or_skip("design_proof_phase").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let command = work.claim(&app, "run_task").await.unwrap();
    let before = work.reviewer_lease(&app, &command).await;
    assert_eq!(before.status, StatusCode::OK, "{}", before.text);
    work.lose_preview(&app).await;
    let denied = work.reviewer_lease(&app, &command).await;
    assert_eq!(
        denied.body["error"]["code"], "lease_lost",
        "{}",
        denied.text
    );
    let held: bool = sqlx::query_scalar(
        "SELECT pending_rebuild FROM design_handoffs WHERE implementation_task_id=$1",
    )
    .bind(work.task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(held);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn human_review_waits_for_proof_and_resumes_for_identical_content() {
    let Some(db) = migrated_test_db_or_skip("design_proof_human").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    sqlx::query("UPDATE projects SET review_policy='human_approval' WHERE id=$1")
        .bind(work.project)
        .execute(&app.pool)
        .await
        .unwrap();
    let command = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &command).await;
    work.lose_preview(&app).await;
    let denied = work.review(&app, &command).await;
    assert_eq!(denied.status, StatusCode::CONFLICT, "{}", denied.text);
    let held: bool = sqlx::query_scalar(
        "SELECT h.pending_rebuild AND t.status='review' AND NOT EXISTS(
          SELECT FROM review_decisions WHERE task_id=t.id AND source='human')
          AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=t.id AND kind='merge_run')
         FROM tasks t JOIN design_handoffs h ON h.id=t.design_handoff_id WHERE t.id=$1",
    )
    .bind(work.task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(held);
    work.restore(&app, true).await;
    let accepted = work.review(&app, &command).await;
    assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.text);
    assert!(work.claim(&app, "merge_run").await.is_some());
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn changed_proof_during_a_run_requires_new_verification_and_review() {
    let Some(db) = migrated_test_db_or_skip("design_proof_replaced").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let command = work.claim(&app, "run_task").await.unwrap();
    work.lose_preview(&app).await;
    work.recover(&app).await;
    work.finish(&app, &command).await;
    assert_eq!(capture::count_rows(&app.pool, "review_decisions").await, 0);
    work.assert_fresh_attempt(&app, &command).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_changed_rebuild_cannot_inherit_a_queued_merge() {
    let Some(db) = migrated_test_db_or_skip("design_proof_merge_replaced").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let command = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &command).await;
    work.lose_preview(&app).await;
    work.recover(&app).await;
    assert!(work.claim(&app, "merge_run").await.is_none());
    assert_eq!(capture::count_rows(&app.pool, "review_decisions").await, 1);
    work.assert_fresh_attempt(&app, &command).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_changed_rebuild_retires_a_waiting_human_review() {
    let Some(db) = migrated_test_db_or_skip("design_proof_waiting_replaced").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    sqlx::query("UPDATE projects SET review_policy='human_approval' WHERE id=$1")
        .bind(work.project)
        .execute(&app.pool)
        .await
        .unwrap();
    let command = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &command).await;
    work.lose_preview(&app).await;
    work.recover(&app).await;
    let denied = work.review(&app, &command).await;
    assert_eq!(denied.status, StatusCode::CONFLICT, "{}", denied.text);
    let old: bool = sqlx::query_scalar(
        "SELECT t.status='ready' AND t.attempts_used=0 AND t.infra_attempts=1
           AND r.status='failed' AND r.failure_reason='artifact_io_failed'
           AND NOT EXISTS(SELECT FROM review_decisions WHERE run_id=r.id AND source='human')
           AND NOT EXISTS(SELECT FROM worker_commands WHERE run_id=r.id AND kind='merge_run')
         FROM tasks t JOIN runs r ON r.task_id=t.id WHERE t.id=$1",
    )
    .bind(work.task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(old);
    let fresh = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &fresh).await;
    assert!(work.claim(&app, "merge_run").await.is_none());
    assert_eq!(work.review(&app, &fresh).await.status, StatusCode::OK);
    assert_eq!(
        work.claim(&app, "merge_run").await.unwrap()["run_id"],
        fresh["run_id"]
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn pre_migration_reviews_need_new_verification_even_when_every_file_is_present() {
    for human in [true, false] {
        let Some(db) = migrated_test_db_or_skip("design_proof_legacy").await else {
            return;
        };
        let app = TestApp::new(&db, 2 * 1024 * 1024);
        let work = Work::create(&app).await;
        if human {
            sqlx::query("UPDATE projects SET review_policy='human_approval' WHERE id=$1")
                .bind(work.project)
                .execute(&app.pool)
                .await
                .unwrap();
        }
        let command = work.claim(&app, "run_task").await.unwrap();
        work.finish(&app, &command).await;
        assert_eq!(
            sqlx::query(
                "UPDATE runs SET design_review_sha256=NULL
                                  WHERE task_id=$1 AND design_review_sha256 IS NOT NULL"
            )
            .bind(work.task)
            .execute(&app.pool)
            .await
            .unwrap()
            .rows_affected(),
            1
        );
        if human {
            for _ in 0..2 {
                let denied = work.review(&app, &command).await;
                assert_eq!(denied.status, StatusCode::CONFLICT, "{}", denied.text);
            }
        }
        assert!(work.claim(&app, "merge_run").await.is_none());
        let superseded: bool = sqlx::query_scalar(
            "SELECT r.design_review_sha256 IS NULL AND r.status='failed'
                AND t.attempts_used=0 AND t.infra_attempts=1 AND t.status='ready'
                AND NOT EXISTS(SELECT FROM review_decisions WHERE run_id=r.id AND source='human')
                AND (SELECT count(*) FROM review_decisions WHERE run_id=r.id)=1
                AND NOT EXISTS(SELECT FROM worker_commands WHERE run_id=r.id
                    AND kind='merge_run' AND status<>'cancelled')
             FROM runs r JOIN tasks t ON t.id=r.task_id WHERE t.id=$1",
        )
        .bind(work.task)
        .fetch_one(&app.pool)
        .await
        .unwrap();
        assert!(superseded);
        let fresh = work.claim(&app, "run_task").await.unwrap();
        assert_ne!(command["run_id"], fresh["run_id"]);
        work.finish(&app, &fresh).await;
        if human {
            assert!(work.claim(&app, "merge_run").await.is_none());
            assert_eq!(work.review(&app, &fresh).await.status, StatusCode::OK);
        }
        assert_eq!(
            work.claim(&app, "merge_run").await.unwrap()["run_id"],
            fresh["run_id"]
        );
        db.cleanup().await.unwrap();
    }
}

#[tokio::test]
async fn recovery_after_a_lost_lease_never_readmits_a_missing_preview() {
    for checked in [true, false] {
        let Some(db) = migrated_test_db_or_skip("design_proof_lease").await else {
            return;
        };
        let app = TestApp::new(&db, 2 * 1024 * 1024);
        let work = Work::create(&app).await;
        let command = work.claim(&app, "run_task").await.unwrap();
        work.lose_preview(&app).await;
        if checked {
            assert_eq!(
                work.reviewer_lease(&app, &command).await.body["error"]["code"],
                "lease_lost"
            );
        }
        let now = OffsetDateTime::now_utc() + time::Duration::seconds(140);
        for expected in [1, 0] {
            let recovered = QueueService::new(app.pool.clone())
                .with_artifact_store(app.state.artifact_store())
                .recover_expired(now)
                .await
                .unwrap()
                .recovered_commands;
            assert_eq!(recovered.len(), expected);
            assert!(
                recovered.iter().all(|c| c.new_command_id.is_none()),
                "{recovered:?}"
            );
        }
        let held:bool=sqlx::query_scalar(
            "SELECT t.status='ready' AND h.pending_rebuild AND t.attempts_used=0 AND t.infra_attempts=1
                AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')
                AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=t.id AND status='queued')
             FROM tasks t JOIN design_handoffs h ON h.id=t.design_handoff_id WHERE t.id=$1")
            .bind(work.task).fetch_one(&app.pool).await.unwrap();
        assert!(held);
        work.restore(&app, true).await;
        let fresh = work.claim(&app, "run_task").await.unwrap();
        assert_ne!(fresh["run_id"], command["run_id"]);
        db.cleanup().await.unwrap();
    }
}

#[tokio::test]
async fn ops_cannot_requeue_a_design_run_without_its_files() {
    for orphan in [true, false] {
        let Some(db) = migrated_test_db_or_skip("design_proof_ops").await else {
            return;
        };
        let app = TestApp::new(&db, 2 * 1024 * 1024);
        let work = Work::create(&app).await;
        let owner = p207::login(&app, "p406-owner@example.test").await;
        let command = work.claim(&app, "run_task").await.unwrap();
        let run = command["run_id"].as_str().unwrap();
        let url = format!("/api/v1/ops/actions/runs/{run}");
        let post = async |action: &str| {
            send_json(
                &app,
                Method::POST,
                &format!("{url}/{action}"),
                owner.mutation_headers(),
                Some(&json!({"reason_code":"incident","note":"restore an interrupted run"})),
            )
            .await
        };
        if orphan {
            sqlx::query(
                "UPDATE worker_commands SET status='failed',finished_at=now() WHERE run_id=$1",
            )
            .bind(Uuid::parse_str(run).unwrap())
            .execute(&app.pool)
            .await
            .unwrap();
            work.lose_preview(&app).await;
            let recovered = post("recover").await;
            assert_eq!(recovered.status, StatusCode::OK, "{}", recovered.text);
            assert!(
                recovered.body["new_command_id"].is_null(),
                "{}",
                recovered.text
            );
            let replayed = post("recover").await;
            assert_eq!(replayed.status, StatusCode::OK, "{}", replayed.text);
            assert_eq!(replayed.body["replayed"], true);
            assert!(replayed.body["new_command_id"].is_null());
        } else {
            work.lose_preview(&app).await;
            work.finish(&app, &command).await;
        }
        let denied = post("retry").await;
        assert_eq!(denied.status, StatusCode::CONFLICT, "{}", denied.text);
        let held:bool=sqlx::query_scalar(
            "SELECT t.status='ready' AND h.pending_rebuild AND t.attempts_used=0 AND t.infra_attempts=1
                AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')
                AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=t.id AND status='queued')
             FROM tasks t JOIN design_handoffs h ON h.id=t.design_handoff_id WHERE t.id=$1")
            .bind(work.task).fetch_one(&app.pool).await.unwrap();
        assert!(held);
        work.restore(&app, true).await;
        let admitted = post("retry").await;
        assert_eq!(admitted.status, StatusCode::OK, "{}", admitted.text);
        let fresh = work.claim(&app, "run_task").await.unwrap();
        assert_eq!(fresh["command_id"], admitted.body["new_command_id"]);
        assert_ne!(fresh["run_id"], command["run_id"]);
        db.cleanup().await.unwrap();
    }
}

#[tokio::test]
async fn a_concurrent_implementation_claim_and_rebuild_do_not_wait_on_each_other() {
    let Some(db) = migrated_test_db_or_skip("design_proof_lock").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let mut editing = app.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM tasks WHERE id=$1 FOR UPDATE")
        .bind(work.task)
        .fetch_one(editing.as_mut())
        .await
        .unwrap();
    let claim = work.claim(&app, "run_task");
    let rebuild = async {
        support::db::wait_for_lock_wait(&app.pool, "tasks", Some(false), "worker claim").await;
        let denied = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            send_rebuild(
                &app,
                work.admin.mutation_headers(),
                work.project,
                work.rendered.variant_id,
            ),
        )
        .await
        .expect("a request waiting in reverse lock order must fail fast");
        assert_eq!(denied.status, StatusCode::CONFLICT, "{}", denied.text);
        assert_eq!(preview_job_count(&app, work.rendered.variant_id).await, 0);
        editing.commit().await.unwrap();
    };
    let (claimed, ()) = tokio::join!(claim, rebuild);
    let command = claimed.unwrap();
    work.restore(&app, true).await;
    work.finish(&app, &command).await;
    assert_eq!(
        work.claim(&app, "merge_run").await.unwrap()["run_id"],
        command["run_id"]
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn long_or_edited_descriptions_cannot_hide_the_live_references_from_either_prompt() {
    let Some(db) = migrated_test_db_or_skip("design_proof_prompts").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let description = format!(
        "{}End of owner clarification.",
        "Approved instruction. ".repeat(392)
    );
    sqlx::query("UPDATE tasks SET description=$1,revision=revision+1 WHERE id=$2")
        .bind(&description)
        .bind(work.task)
        .execute(&app.pool)
        .await
        .unwrap();
    work.lose_preview(&app).await;
    work.recover(&app).await;
    let (preview, screenshot): (Uuid, Uuid) = sqlx::query_as(
        "SELECT preview_artifact_id,screenshot_artifact_id FROM design_variants WHERE id=$1",
    )
    .bind(work.rendered.variant_id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    let command = work.claim(&app, "run_task").await.unwrap();
    let payload = &command["payload"];
    assert_eq!(payload["task"]["description"], description);
    for prompt in [
        &payload["agent_prompt"]["text"],
        &payload["reviewer_template"]["prompt"]["text"],
    ] {
        let text = prompt.as_str().unwrap();
        assert!(text.contains("End of owner clarification."));
        assert!(text.contains(&preview.to_string()));
        assert!(text.contains(&screenshot.to_string()));
        assert!(!text.contains(&work.rendered.preview_artifact_id.to_string()));
        assert!(!text.contains("<html>"));
    }
    let persisted: String = sqlx::query_scalar("SELECT description FROM tasks WHERE id=$1")
        .bind(work.task)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(persisted, description);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_missing_blob_is_visible_in_design_before_the_next_tick_without_any_writes() {
    let Some(db) = migrated_test_db_or_skip("design_proof_read").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let view = async || {
        let response = send_json(
            &app,
            Method::GET,
            &p406::study_child_url(work.project, work.rendered.study_id, "/decision-handoff"),
            work.admin.read_headers(),
            None,
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        let descriptor = send_json(
            &app,
            Method::GET,
            &p407::preview_descriptor_url(work.rendered.variant_id),
            work.admin.read_headers(),
            None,
        )
        .await;
        assert_eq!(descriptor.status, StatusCode::OK, "{}", descriptor.text);
        assert_eq!(
            descriptor.body["handoff_pending_rebuild"],
            response.body["handoff"]["pending_rebuild"]
        );
        response.body["handoff"]["pending_rebuild"]
            .as_bool()
            .unwrap()
    };
    assert!(!view().await);
    work.lose_preview(&app).await;
    assert!(view().await);
    let replay = create_handoff(&app, &work.admin, work.project, work.rendered.study_id).await;
    assert_eq!(replay["replayed"], true);
    assert_eq!(replay["handoff"]["pending_rebuild"], true);
    assert_eq!(replay["implementation_task"]["id"], work.task.to_string());
    let unchanged:bool=sqlx::query_scalar(
        "SELECT NOT h.pending_rebuild AND t.design_review_refs->>'pending_rebuild'='false'
           AND NOT EXISTS(SELECT FROM events WHERE task_id=t.id AND type='design.handoff_pending_rebuild')
           AND EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')
         FROM tasks t JOIN design_handoffs h ON h.id=t.design_handoff_id WHERE t.id=$1")
        .bind(work.task).fetch_one(&app.pool).await.unwrap();
    assert!(unchanged);
    work.recover(&app).await;
    assert!(!view().await);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn full_handoff_responses_require_read_access_to_the_design_and_task() {
    let Some(db) = migrated_test_db_or_skip("design_proof_task_scope").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let url = p406::study_child_url(work.project, work.rendered.study_id, "/decision-handoff");
    sqlx::query("UPDATE tasks SET description='Owner implementation notes' WHERE id=$1")
        .bind(work.task)
        .execute(&app.pool)
        .await
        .unwrap();
    for (method, scopes) in [
        (Method::GET, vec!["design:read"]),
        (Method::POST, vec!["design:decide"]),
        (Method::POST, vec!["design:decide", "design:read"]),
        (Method::POST, vec!["design:decide", "task:read"]),
    ] {
        let token = create_pat(
            &app.pool,
            work.owner,
            &[work.project],
            &scopes,
            false,
            "design-limited",
        )
        .await;
        let body = json!({});
        let response = send_json(
            &app,
            method.clone(),
            &url,
            bearer_headers(&token),
            (method == Method::POST).then_some(&body),
        )
        .await;
        assert_eq!(
            response.status,
            StatusCode::FORBIDDEN,
            "{method} {scopes:?}"
        );
        response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
        assert!(!response.text.contains("Owner implementation notes"));
    }
    let token = create_pat(
        &app.pool,
        work.owner,
        &[work.project],
        &["design:read", "design:decide", "task:read"],
        false,
        "design-reader",
    )
    .await;
    for method in [Method::GET, Method::POST] {
        let body = json!({});
        let response = send_json(
            &app,
            method.clone(),
            &url,
            bearer_headers(&token),
            (method == Method::POST).then_some(&body),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(
            response.body["implementation_task"]["description"],
            "Owner implementation notes"
        );
    }
    assert_eq!(capture::count_rows(&app.pool, "design_handoffs").await, 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn damaged_links_must_not_return_another_projects_task_or_file() {
    let Some(db) = migrated_test_db_or_skip("design_proof_project").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let other: Uuid =
        sqlx::query_scalar("SELECT id FROM projects WHERE id<>$1 AND deleted_at IS NULL LIMIT 1")
            .bind(work.project)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    let foreign_task = capture::create_task(
        &app.pool,
        other,
        work.owner,
        atrium_core::TaskKind::Implementation,
        "Another project's private task",
    )
    .await;
    let url = p406::study_child_url(work.project, work.rendered.study_id, "/decision-handoff");
    let handoff: Uuid =
        sqlx::query_scalar("SELECT id FROM design_handoffs WHERE implementation_task_id=$1")
            .bind(work.task)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    sqlx::query("UPDATE artifacts SET project_id=$1 WHERE id=$2")
        .bind(other)
        .bind(work.rendered.screenshot_artifact_id)
        .execute(&app.pool)
        .await
        .unwrap();
    for method in [Method::GET, Method::POST] {
        let body = json!({});
        let response = send_json(
            &app,
            method.clone(),
            &url,
            work.admin.mutation_headers(),
            (method == Method::POST).then_some(&body),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(response.body["handoff"]["pending_rebuild"], true);
        let refs = response.body["handoff"]["references"].as_array().unwrap();
        assert!(refs.iter().all(|item|item["artifact_id"]!=work.rendered.screenshot_artifact_id.to_string()));
    }
    sqlx::query("UPDATE design_handoffs SET implementation_task_id=$1 WHERE id=$2")
        .bind(foreign_task)
        .bind(handoff)
        .execute(&app.pool)
        .await
        .unwrap();
    for method in [Method::GET, Method::POST] {
        let body = json!({});
        let response = send_json(
            &app,
            method.clone(),
            &url,
            work.admin.mutation_headers(),
            (method == Method::POST).then_some(&body),
        )
        .await;
        assert_eq!(response.status, StatusCode::NOT_FOUND);
        assert!(!response.text.contains(&foreign_task.to_string()));
    }
    let member = p207::login(&app, "p406-member@example.test").await;
    let decisions = p406::study_child_url(work.project, work.rendered.study_id, "/decisions");
    for method in [Method::GET, Method::POST] {
        let body = json!({"decision":"approve_variant","variant_id":work.rendered.variant_id});
        let response = send_json(
            &app,
            method.clone(),
            &decisions,
            member.mutation_headers(),
            (method == Method::POST).then_some(&body),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert!(
            !response.text.contains(&foreign_task.to_string()),
            "foreign task escaped through {method} /decisions"
        );
        assert!(response.body["implementation_task_id"].is_null());
        assert!(response.body["decision"]["implementation_task_id"].is_null());
    }
    assert!(work.claim(&app, "run_task").await.is_none());
    assert_eq!(capture::count_rows(&app.pool, "runs").await, 0);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn replay_reports_broken_links_and_active_rebuilds_without_admitting_work() {
    let Some(db) = migrated_test_db_or_skip("design_proof_replay_state").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let url = p406::study_child_url(work.project, work.rendered.study_id, "/decision-handoff");
    let check = async |pending: bool| {
        for key in ["same-receipt", "another-receipt"] {
            let replay = send_json(
                &app,
                Method::POST,
                &url,
                p406::with_idempotency(work.admin.mutation_headers(), key),
                Some(&json!({})),
            )
            .await;
            assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
            assert_eq!(replay.body["handoff"]["pending_rebuild"], pending);
            assert_eq!(replay.body["replayed"], true);
            assert_eq!(
                replay.body["implementation_task"]["id"],
                work.task.to_string()
            );
        }
        let plain = create_handoff(&app, &work.admin, work.project, work.rendered.study_id).await;
        assert_eq!(plain["handoff"]["pending_rebuild"], pending);
        assert_eq!(plain["implementation_task"]["id"], work.task.to_string());
    };
    check(false).await;
    let response = send_rebuild(
        &app,
        work.admin.mutation_headers(),
        work.project,
        work.rendered.variant_id,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    check(true).await;
    assert!(work.claim(&app, "run_task").await.is_none());
    work.restore(&app, true).await;
    check(false).await;
    sqlx::query("DELETE FROM design_handoff_references WHERE role='screenshot'")
        .execute(&app.pool)
        .await
        .unwrap();
    check(true).await;
    assert!(work.claim(&app, "run_task").await.is_none());
    assert_eq!(capture::count_rows(&app.pool, "runs").await, 0);
    assert_eq!(capture::count_rows(&app.pool, "design_handoffs").await, 1);
    assert_eq!(capture::count_rows(&app.pool, "design_decisions").await, 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_rebuild_and_missing_preview_never_reserve_a_ready_slot() {
    use atrium_contracts::supervisor::ReadyWaitCause;
    use atrium_server::supervisor::{SupervisorConfig, SupervisorService};

    for rebuilding in [false, true] {
        let Some(db) = migrated_test_db_or_skip("design_proof_scheduler").await else {
            return;
        };
        let app = TestApp::new(&db, 2 * 1024 * 1024);
        let work = Work::create(&app).await;
        if rebuilding {
            let started = send_rebuild(
                &app,
                work.admin.mutation_headers(),
                work.project,
                work.rendered.variant_id,
            )
            .await;
            assert_eq!(started.status, StatusCode::OK, "{}", started.text);
        } else {
            work.lose_preview(&app).await;
        }
        let now = OffsetDateTime::now_utc() + time::Duration::seconds(70);
        let supervisor = SupervisorService::with_config(
            app.pool.clone(),
            SupervisorConfig {
                base_project_capacity: Some(if rebuilding { 2 } else { 1 }),
                ready_wait_threshold: std::time::Duration::from_secs(60),
                ..Default::default()
            },
        )
        .with_artifact_store(app.state.artifact_store());
        let view = supervisor
            .project_ready_wait(work.project, now)
            .await
            .unwrap();
        assert_eq!(view.cause, Some(ReadyWaitCause::Dependencies), "{view:?}");
        assert_eq!(view.design_waiting_count, 1);
        assert!(!view.alert);
        assert!(
            view.recommendation.contains("Design"),
            "{}",
            view.recommendation
        );
        let unchanged: bool = sqlx::query_scalar(
            "SELECT NOT pending_rebuild FROM design_handoffs WHERE implementation_task_id=$1",
        )
        .bind(work.task)
        .fetch_one(&app.pool)
        .await
        .unwrap();
        assert!(unchanged, "a diagnostic GET cannot mutate the handoff");
        let other = capture::create_task(
            &app.pool,
            work.project,
            work.owner,
            atrium_core::TaskKind::Implementation,
            "Independent implementation",
        )
        .await;
        sqlx::query("UPDATE tasks SET status='ready' WHERE id=$1")
            .bind(other)
            .execute(&app.pool)
            .await
            .unwrap();
        for _ in 0..2 {
            let plan = supervisor
                .tick(now)
                .await
                .unwrap()
                .plan
                .expect("ready plan");
            assert!(
                plan.entries.iter().all(|e| e.task_id != work.task),
                "{plan:?}"
            );
            assert!(
                plan.entries
                    .iter()
                    .any(|e| e.task_id == other && e.command_id.is_some()),
                "{plan:?}"
            );
            let held:bool=sqlx::query_scalar(
                "SELECT t.attempts_used=0 AND t.infra_attempts=0 AND h.pending_rebuild=$2
                 AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')
                 AND (SELECT count(*) FROM worker_commands WHERE task_id=t.id AND status='queued')=1
                 FROM tasks t JOIN design_handoffs h ON h.id=t.design_handoff_id WHERE t.id=$1")
                .bind(work.task).bind(!rebuilding).fetch_one(&app.pool).await.unwrap();
            assert!(held);
        }
        let ready = work.claim(&app, "run_task").await.unwrap();
        assert_eq!(ready["task_id"], other.to_string());
        work.restore(&app, true).await;
        let admitted:bool=sqlx::query_scalar(
            "SELECT count(*)=1 FROM budget_reservations WHERE task_id=$1 AND status='active' AND run_id IS NULL")
            .bind(work.task).fetch_one(&app.pool).await.unwrap();
        assert!(admitted);
        db.cleanup().await.unwrap();
    }
}

// A run awaiting evidence keeps its assignment for review history. Test the
// two independently fetched responses the desktop uses for current capacity.
async fn assert_assignment(
    app: &TestApp,
    work: &Work,
    agent: Uuid,
    original: &Value,
    active: Option<&Value>,
) -> u64 {
    let read = async |url: String| {
        let response = send_json(app, Method::GET, &url, work.admin.read_headers(), None).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body
    };
    let list = read(format!("/api/v1/projects/{}/runs", work.project)).await;
    let detail = read(format!("/api/v1/runs/{}", original.as_str().unwrap())).await;
    let roster = read(format!("/api/v1/projects/{}/agents", work.project)).await;
    let row = roster["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == json!(agent))
        .unwrap();
    assert_eq!(&row["active_run_id"], active.unwrap_or(&Value::Null));
    let runs = list["items"].as_array().unwrap();
    let historical = runs.iter().find(|r| &r["id"] == original).unwrap();
    assert_eq!(historical["agent_id"], json!(agent));
    assert_eq!(
        historical["agent_released_at"].is_string(),
        active != Some(original)
    );
    assert_eq!(
        historical["agent_released_at"],
        detail["run"]["agent_released_at"]
    );
    assert_eq!(historical["revision"], detail["run"]["revision"]);
    let busy: Vec<_> = runs
        .iter()
        .filter(|r| r["agent_id"] == json!(agent) && r["agent_released_at"].is_null())
        .map(|r| &r["id"])
        .collect();
    assert_eq!(busy, active.into_iter().collect::<Vec<_>>());
    historical["revision"].as_u64().unwrap()
}

#[tokio::test]
async fn waiting_design_reviews_do_not_starve_the_only_designer_or_team() {
    use atrium_server::supervisor::{SupervisorConfig, SupervisorService};
    for (human, rebuilding) in [(true, false), (false, true), (false, false), (true, true)] {
        let Some(db) = migrated_test_db_or_skip("design_proof_review_capacity").await else {
            return;
        };
        let app = TestApp::new(&db, 2 * 1024 * 1024);
        let work = Work::create(&app).await;
        if human {
            sqlx::query("UPDATE projects SET review_policy='human_approval' WHERE id=$1")
                .bind(work.project)
                .execute(&app.pool)
                .await
                .unwrap();
        }
        support::db::clear_bootstrap_roster(&app.pool, work.project).await;
        let team = Uuid::now_v7();
        let agent = Uuid::now_v7();
        sqlx::query("INSERT INTO teams (id,project_id,name,slug) VALUES ($1,$2,'Studio','studio')")
            .bind(team)
            .bind(work.project)
            .execute(&app.pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO agent_instances (id,project_id,team_id,role_key,name,status)
                      VALUES ($1,$2,$3,'designer','Only designer','active')",
        )
        .bind(agent)
        .bind(work.project)
        .bind(team)
        .execute(&app.pool)
        .await
        .unwrap();
        sqlx::query("UPDATE tasks SET team_id=$2 WHERE id=$1")
            .bind(work.task)
            .bind(team)
            .execute(&app.pool)
            .await
            .unwrap();
        let command = work.claim(&app, "run_task").await.unwrap();
        work.finish(&app, &command).await;
        let run = &command["run_id"];
        let assigned = assert_assignment(&app, &work, agent, run, Some(run)).await;
        let other = capture::create_task(
            &app.pool,
            work.project,
            work.owner,
            atrium_core::TaskKind::Implementation,
            "Independent design",
        )
        .await;
        sqlx::query("UPDATE tasks SET status='ready',team_id=$2,role_key='designer' WHERE id=$1")
            .bind(other)
            .bind(team)
            .execute(&app.pool)
            .await
            .unwrap();
        let now = OffsetDateTime::now_utc() + time::Duration::seconds(70);
        let supervisor = SupervisorService::with_config(
            app.pool.clone(),
            SupervisorConfig {
                base_project_capacity: Some(if rebuilding { 2 } else { 1 }),
                ready_wait_threshold: std::time::Duration::from_secs(60),
                ..Default::default()
            },
        )
        .with_artifact_store(app.state.artifact_store());
        let busy = supervisor.tick(now).await.unwrap().plan.unwrap();
        assert!(
            busy.entries
                .iter()
                .all(|e| e.task_id != other || e.command_id.is_none()),
            "{busy:?}"
        );
        if rebuilding {
            let started = send_rebuild(
                &app,
                work.admin.mutation_headers(),
                work.project,
                work.rendered.variant_id,
            )
            .await;
            assert_eq!(started.status, StatusCode::OK, "{}", started.text);
        } else {
            work.lose_preview(&app).await;
            // Before the next supervisor tick the read-only diagnostics can
            // already tell an idle review from one occupying a usable slot.
            let view = supervisor
                .project_ready_wait(work.project, now)
                .await
                .unwrap();
            assert!(
                !matches!(
                    view.cause,
                    Some(
                        atrium_contracts::supervisor::ReadyWaitCause::Review
                            | atrium_contracts::supervisor::ReadyWaitCause::Capacity
                    )
                ),
                "stale {view:?}"
            );
            let untouched:bool=sqlx::query_scalar(
                "SELECT NOT h.pending_rebuild AND r.design_agent_released_at IS NULL
                 FROM design_handoffs h JOIN runs r ON r.task_id=h.implementation_task_id WHERE r.task_id=$1")
                .bind(work.task).fetch_one(&app.pool).await.unwrap();
            assert!(
                untouched,
                "the read must not release the agent or create a hold"
            );
        }
        for _ in 0..2 {
            let plan = supervisor.tick(now).await.unwrap().plan.unwrap();
            assert!(
                plan.entries
                    .iter()
                    .any(|e| e.task_id == other && e.command_id.is_some()),
                "human={human} rebuilding={rebuilding} {plan:?}"
            );
            let view = supervisor
                .project_ready_wait(work.project, now)
                .await
                .unwrap();
            assert!(
                !matches!(
                    view.cause,
                    Some(
                        atrium_contracts::supervisor::ReadyWaitCause::Review
                            | atrium_contracts::supervisor::ReadyWaitCause::Capacity
                    )
                ),
                "{view:?}"
            );
        }
        let freed = assert_assignment(&app, &work, agent, run, None).await;
        assert_eq!(freed, assigned + 1);
        let proof: (i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM events WHERE type='run.event' AND run_id=$1
                         AND resource_revision=$2 AND actor_type='system'
                         AND payload->>'event_type'='run.agent_released' AND payload->>'agent_id'=$3),
                    (SELECT count(*) FROM audit_events WHERE action='run.agent_released'
                         AND target_id=$1 AND actor_type='system' AND outcome='success')",
        ).bind(serde_json::from_value::<Uuid>(run.clone()).unwrap())
            .bind(i64::try_from(freed).unwrap()).bind(agent.to_string()).fetch_one(&app.pool).await.unwrap();
        assert_eq!(proof, (1, 1));
        let fresh = work
            .claim(&app, "run_task")
            .await
            .expect("unrelated designer work");
        assert_eq!(fresh["task_id"], other.to_string());
        assert_eq!(
            assert_assignment(&app, &work, agent, run, Some(&fresh["run_id"])).await,
            freed
        );
        work.restore(&app, true).await;
        if human {
            let accepted = work.review(&app, &command).await;
            assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.text);
        }
        let intact:bool=sqlx::query_scalar(
            "SELECT count(*)=2 AND count(*) FILTER(WHERE t.status='running')=1
                AND count(*) FILTER(WHERE t.status='review' AND EXISTS(
                    SELECT FROM worker_commands WHERE run_id=r.id AND kind='merge_run' AND status='queued'))=1
             FROM tasks t JOIN runs r ON r.task_id=t.id WHERE r.agent_id=$1 AND t.team_id=$2")
            .bind(agent).bind(team).fetch_one(&app.pool).await.unwrap();
        assert!(
            intact,
            "the historical agent and approved run must both be retained"
        );
        assert_assignment(&app, &work, agent, run, Some(&fresh["run_id"])).await;
        db.cleanup().await.unwrap();
    }
}

#[tokio::test]
async fn a_restored_original_can_resume_without_a_renderer_even_after_a_lost_merge_lease() {
    use atrium_server::supervisor::SupervisorService;
    for phase in ["ready", "review", "unresolved", "acceptance"] {
        let Some(db) = migrated_test_db_or_skip("design_proof_restore_original").await else {
            return;
        };
        let app = TestApp::new(&db, 2 * 1024 * 1024);
        let work = Work::create(&app).await;
        if phase != "ready" {
            let command = work.claim(&app, "run_task").await.unwrap();
            work.finish(&app, &command).await;
        }
        let mut now = OffsetDateTime::now_utc();
        let kind = if phase == "ready" {
            "run_task"
        } else {
            "merge_run"
        };
        if matches!(phase, "unresolved" | "acceptance") {
            let first = work.claim(&app, kind).await.unwrap();
            work.lose_preview(&app).await;
            if phase == "unresolved" {
                now += time::Duration::seconds(140);
                let report = QueueService::new(app.pool.clone())
                    .with_artifact_store(app.state.artifact_store())
                    .recover_expired(now)
                    .await
                    .unwrap();
                assert_eq!(report.recovered_commands.len(), 1);
            } else {
                work.finish(&app, &first).await;
            }
        } else {
            work.lose_preview(&app).await;
        }
        assert!(work.claim(&app, kind).await.is_none());
        let key = artifact_storage_key(&app, work.rendered.preview_artifact_id).await;
        let path = blob_path(&app, &key);
        let before: i64 =
            sqlx::query_scalar("SELECT count(*) FROM worker_commands WHERE task_id=$1")
                .bind(work.task)
                .fetch_one(&app.pool)
                .await
                .unwrap();
        let mut damaged = work.rendered.preview_html.clone();
        damaged[0] ^= 1;
        for (contents, waiting) in [(&damaged, true), (&work.rendered.preview_html, false)] {
            std::fs::write(&path, contents).unwrap();
            for _ in 0..2 {
                SupervisorService::new(app.pool.clone())
                    .with_artifact_store(app.state.artifact_store())
                    .tick(now)
                    .await
                    .unwrap();
            }
            let state:bool=sqlx::query_scalar(
                "SELECT h.pending_rebuild=$2 AND (t.design_review_refs->>'pending_rebuild')::bool=$2
                    AND (SELECT count(*) FROM worker_commands WHERE task_id=t.id)=$3
                    AND (SELECT count(*) FROM runs WHERE task_id=t.id)=CASE WHEN $4='ready' THEN 0 ELSE 1 END
                    AND NOT EXISTS(SELECT FROM preview_rebuild_jobs WHERE variant_id=h.variant_id)
                    AND ($4<>'acceptance' OR (t.status<>'done' AND EXISTS(
                        SELECT FROM runs WHERE task_id=t.id AND status='succeeded' AND merge_commit IS NOT NULL)))
                 FROM design_handoffs h JOIN tasks t ON t.id=h.implementation_task_id WHERE t.id=$1")
                .bind(work.task).bind(waiting).bind(before).bind(phase).fetch_one(&app.pool).await.unwrap();
            assert!(state, "{phase} pending={waiting}");
            if waiting {
                assert!(work.claim(&app, kind).await.is_none());
            }
        }
        let fresh = work.claim(&app, kind).await;
        assert_eq!(fresh.is_some(), phase != "acceptance", "{phase}");
        let restored: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM events WHERE task_id=$1 AND type='design.handoff_restored'",
        )
        .bind(work.task)
        .fetch_one(&app.pool)
        .await
        .unwrap();
        assert_eq!(restored, 1);
        db.cleanup().await.unwrap();
    }
}

#[tokio::test]
async fn scoped_resume_does_not_open_a_window_for_missing_design_evidence() {
    let Some(db) = migrated_test_db_or_skip("design_proof_resume").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let owner = p207::login(&app, "p406-owner@example.test").await;
    let url = format!("/api/v1/projects/{}/loop", work.project);
    let pause = send_json(
        &app,
        Method::POST,
        &format!("{url}/pause"),
        owner.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(pause.status, StatusCode::OK, "{}", pause.text);
    work.lose_preview(&app).await;
    let revision: i64 =
        sqlx::query_scalar("UPDATE tasks SET role_key='programmer' WHERE id=$1 RETURNING revision")
            .bind(work.task)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    let deadline = atrium_contracts::time::Timestamp::from_unix_millis(
        (OffsetDateTime::now_utc().unix_timestamp() + 1800) * 1000,
    )
    .unwrap();
    let mut body = json!({"expected_revision":pause.body["revision"],"only_task_id":work.task,"deadline_at":deadline});
    for pinned in [false, true] {
        if pinned {
            body["verify_existing"] = json!({"expected_revision":revision,"commit_sha":"a".repeat(40),"evidence_ref":"ticket:123"});
        }
        let response = send_json(
            &app,
            Method::POST,
            &format!("{url}/resume"),
            owner.mutation_headers(),
            Some(&body),
        )
        .await;
        assert_eq!(response.status, StatusCode::CONFLICT, "{}", response.text);
        assert!(
            response.body["error"]["message"]
                .as_str()
                .unwrap()
                .contains("Design"),
            "{}",
            response.text
        );
        let untouched:bool=sqlx::query_scalar("SELECT state='paused' AND only_task_id IS NULL AND revision=$2
            AND NOT EXISTS (SELECT FROM worker_commands WHERE task_id=$3 AND payload ? 'verify_existing_sha')
            FROM project_loops WHERE project_id=$1")
            .bind(work.project).bind(pause.body["revision"].as_i64().unwrap()).bind(work.task)
            .fetch_one(&app.pool).await.unwrap();
        assert!(untouched);
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn standalone_feedback_cannot_supersede_a_design_run_without_its_files() {
    use atrium_core::{FailureReason, ReviewFeedbackLimits, ReviewVerdict};
    use atrium_server::feedback::{
        FeedbackGateApplyContext, FeedbackGateService, FeedbackSignatureInput,
    };
    use atrium_server::queue::{
        QueueActor, QueueError, ReviewDecisionSource, ReviewDecisionVerdict,
    };
    let Some(db) = migrated_test_db_or_skip("design_proof_feedback").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let command = work.claim(&app, "run_task").await.unwrap();
    let run_id = Uuid::parse_str(command["run_id"].as_str().unwrap()).unwrap();
    work.lose_preview(&app).await;
    for reason in [FailureReason::Timeout, FailureReason::ReviewRejected] {
        let result = FeedbackGateService::new(app.pool.clone())
            .apply(FeedbackGateApplyContext {
                task_id: work.task,
                run_id,
                source: ReviewDecisionSource::System,
                actor_account_id: None,
                decision_verdict: ReviewDecisionVerdict::Reject,
                feedback: Some("Update the implementation".to_owned()),
                findings: vec![],
                signature: FeedbackSignatureInput {
                    verdict: ReviewVerdict::Reject,
                    error_code: None,
                    summary: Some("Changes requested".to_owned()),
                    error: None,
                    feedback: None,
                },
                failure_reason: reason,
                failure_feedback: None,
                policy_snapshot: json!({}),
                limits: ReviewFeedbackLimits::DEFAULT,
                actor: QueueActor::System,
                now: OffsetDateTime::now_utc(),
            })
            .await;
        assert!(
            matches!(result,Err(QueueError::Conflict(message)) if message.contains("Design")),
            "{reason:?}"
        );
    }
    let intact: bool = sqlx::query_scalar(
        "SELECT status='running' AND attempts_used=1 AND infra_attempts=0 AND
            NOT EXISTS (SELECT FROM review_decisions WHERE task_id=$1) AND
            (SELECT count(*) FROM worker_commands WHERE task_id=$1)=1 FROM tasks WHERE id=$1",
    )
    .bind(work.task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(intact);
    work.finish(&app, &command).await;
    work.recover(&app).await;
    work.assert_fresh_attempt(&app, &command).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_legacy_handoff_without_task_backlinks_cannot_turn_into_ordinary_work() {
    use atrium_server::supervisor::{SupervisorConfig, SupervisorService};
    let Some(db) = migrated_test_db_or_skip("design_proof_missing_link").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    // A handoff predating the independent studies migration has a link in
    // design_handoffs, but the columns added to tasks in 0046 are empty.
    sqlx::query(
        "UPDATE tasks SET design_study_id=NULL,design_variant_id=NULL,
        design_decision_id=NULL,design_handoff_id=NULL,design_review_refs='{}' WHERE id=$1",
    )
    .bind(work.task)
    .execute(&app.pool)
    .await
    .unwrap();
    work.lose_preview(&app).await;
    let response = send_json(
        &app,
        Method::GET,
        &p406::study_child_url(work.project, work.rendered.study_id, "/decision-handoff"),
        work.admin.read_headers(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["handoff"]["pending_rebuild"], true);
    let denied = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{}/queue", work.task),
        work.admin.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(denied.status, StatusCode::CONFLICT, "{}", denied.text);
    assert!(work.claim(&app, "run_task").await.is_none());
    let other = capture::create_task(
        &app.pool,
        work.project,
        work.owner,
        atrium_core::TaskKind::Implementation,
        "Unrelated work",
    )
    .await;
    sqlx::query("UPDATE tasks SET status='ready' WHERE id=$1")
        .bind(other)
        .execute(&app.pool)
        .await
        .unwrap();
    let now = OffsetDateTime::now_utc() + time::Duration::seconds(70);
    let supervisor = SupervisorService::with_config(
        app.pool.clone(),
        SupervisorConfig {
            base_project_capacity: Some(1),
            ready_wait_threshold: std::time::Duration::from_secs(60),
            ..Default::default()
        },
    )
    .with_artifact_store(app.state.artifact_store());
    let plan = supervisor.tick(now).await.unwrap().plan.unwrap();
    assert!(plan.entries.iter().all(|e| e.task_id != work.task));
    assert_eq!(
        work.claim(&app, "run_task").await.unwrap()["task_id"],
        other.to_string()
    );
    let view = supervisor
        .project_ready_wait(work.project, now)
        .await
        .unwrap();
    assert_eq!(view.design_waiting_count, 1);
    let intact:bool=sqlx::query_scalar(
        "SELECT t.status='ready' AND t.attempts_used=0 AND t.infra_attempts=0 AND t.design_review_refs='{}'
         AND NOT EXISTS(SELECT FROM runs WHERE task_id=t.id)
         AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')
         AND EXISTS(SELECT FROM design_handoffs WHERE implementation_task_id=t.id)
         FROM tasks t WHERE t.id=$1")
        .bind(work.task).fetch_one(&app.pool).await.unwrap();
    assert!(intact);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_locked_queued_command_does_not_deadlock_design_readmission_or_recovery() {
    use atrium_server::supervisor::SupervisorService;
    let Some(db) = migrated_test_db_or_skip("design_proof_command_lock").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let supervisor =
        SupervisorService::new(app.pool.clone()).with_artifact_store(app.state.artifact_store());
    let url = format!("/api/v1/tasks/{}/queue", work.task);
    let command: Uuid =
        sqlx::query_scalar("SELECT id FROM worker_commands WHERE task_id=$1 AND status='queued'")
            .bind(work.task)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    let lock = async || {
        let mut tx = app.pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM worker_commands WHERE id=$1 FOR UPDATE")
            .bind(command)
            .fetch_one(tx.as_mut())
            .await
            .unwrap();
        tx
    };
    let timeout = std::time::Duration::from_secs(3);
    let claiming = lock().await;
    let replay = tokio::time::timeout(
        timeout,
        send_json(
            &app,
            Method::POST,
            &url,
            work.admin.mutation_headers(),
            Some(&json!({})),
        ),
    )
    .await
    .expect("admission blocked a competing claim");
    assert_eq!(replay.status, StatusCode::CONFLICT, "{}", replay.text);
    claiming.rollback().await.unwrap();
    work.lose_preview(&app).await;
    assert!(work.claim(&app, "run_task").await.is_none());
    let key = artifact_storage_key(&app, work.rendered.preview_artifact_id).await;
    std::fs::write(blob_path(&app, &key), &work.rendered.preview_html).unwrap();
    let mut cancelling = lock().await;
    let tick = tokio::time::timeout(timeout, supervisor.tick(OffsetDateTime::now_utc()))
        .await
        .expect("restoration must skip a command locked for cancellation")
        .unwrap();
    assert!(
        tick.plan
            .unwrap()
            .entries
            .iter()
            .all(|e| e.task_id != work.task)
    );
    sqlx::query("SELECT id FROM tasks WHERE id=$1 FOR UPDATE NOWAIT")
        .bind(work.task)
        .fetch_one(cancelling.as_mut())
        .await
        .unwrap();
    cancelling.rollback().await.unwrap();
    supervisor.tick(OffsetDateTime::now_utc()).await.unwrap();
    let claim = work.claim(&app, "run_task").await.unwrap();
    assert_eq!(claim["command_id"], command.to_string());
    assert_eq!(capture::count_rows(&app.pool, "runs").await, 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn raw_merge_enqueue_cannot_skip_human_approval_or_the_evidence_check() {
    use atrium_server::queue::{EnqueueMergeRunRequest, QueueActor, QueueError};
    let Some(db) = migrated_test_db_or_skip("design_proof_raw_merge").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    sqlx::query("UPDATE projects SET review_policy='human_approval' WHERE id=$1")
        .bind(work.project)
        .execute(&app.pool)
        .await
        .unwrap();
    let command = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &command).await;
    let request = EnqueueMergeRunRequest {
        run_id: Uuid::parse_str(command["run_id"].as_str().unwrap()).unwrap(),
        idempotency_key: None,
        payload: json!({}),
        priority: None,
        actor: QueueActor::System,
        now: OffsetDateTime::now_utc(),
    };
    for missing in [false, true] {
        if missing {
            work.lose_preview(&app).await;
        }
        let result = QueueService::new(app.pool.clone())
            .with_artifact_store(app.state.artifact_store())
            .enqueue_merge_run(&request)
            .await;
        assert!(matches!(result, Err(QueueError::Conflict(_))));
        let mut tx = app.pool.begin().await.unwrap();
        let outcome = atrium_server::queue::enqueue_merge_run_in_tx(&mut tx, &request).await;
        assert!(matches!(outcome, Err(QueueError::Conflict(_))));
        tx.commit().await.unwrap();
        assert!(work.claim(&app, "merge_run").await.is_none());
    }
    let intact:bool=sqlx::query_scalar(
        "SELECT status='waiting_for_approval' AND NOT EXISTS(SELECT FROM worker_commands WHERE run_id=$1 AND kind='merge_run')
         FROM runs WHERE id=$1").bind(request.run_id).fetch_one(&app.pool).await.unwrap();
    assert!(intact);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn ops_cannot_recover_the_queued_first_merge_as_orphaned_implementation() {
    let Some(db) = migrated_test_db_or_skip("design_proof_first_merge").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let command = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &command).await;
    let owner = p207::login(&app, "p406-owner@example.test").await;
    for missing in [false, true] {
        if missing {
            work.lose_preview(&app).await;
        }
        let denied = send_json(
            &app,
            Method::POST,
            &format!(
                "/api/v1/ops/actions/runs/{}/recover",
                command["run_id"].as_str().unwrap()
            ),
            owner.mutation_headers(),
            Some(&json!({"reason_code":"incident","note":"inspect pending merge"})),
        )
        .await;
        assert_eq!(denied.status, StatusCode::CONFLICT, "{}", denied.text);
        let intact:bool=sqlx::query_scalar("SELECT t.status='review' AND t.attempts_used=1 AND t.infra_attempts=0 AND
            r.status='running' AND (SELECT count(*) FROM worker_commands WHERE run_id=r.id AND kind='merge_run'
                AND status='queued' AND claimed_at IS NULL)=1 FROM tasks t JOIN runs r ON r.task_id=t.id WHERE t.id=$1")
            .bind(work.task).fetch_one(&app.pool).await.unwrap();
        assert!(intact);
    }
    assert!(work.claim(&app, "merge_run").await.is_none());
    work.restore(&app, true).await;
    let merge = work.claim(&app, "merge_run").await.unwrap();
    assert_eq!(merge["run_id"], command["run_id"]);
    work.finish(&app, &merge).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn no_direct_queue_admission_or_reservation_for_a_missing_design() {
    missing_at_admission("queue").await;
}

#[tokio::test]
async fn no_direct_tx_admission_or_reservation_for_a_missing_design() {
    missing_at_admission("tx").await;
}

#[tokio::test]
async fn no_unblock_admission_or_reservation_for_a_missing_design() {
    missing_at_admission("unblock").await;
}

#[tokio::test]
async fn no_verify_admission_or_reservation_for_a_missing_design() {
    missing_at_admission("verify").await;
}

async fn missing_at_admission(path: &str) {
    use atrium_server::queue::{EnqueueRunTaskRequest, QueueActor, QueueError};
    let Some(db) = migrated_test_db_or_skip("design_proof_admission").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let owner = p207::login(&app, "p406-owner@example.test").await;
    work.lose_preview(&app).await;
    sqlx::query("UPDATE worker_commands SET status='cancelled',finished_at=now() WHERE task_id=$1")
        .bind(work.task)
        .execute(&app.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE budget_reservations SET status='released',released_at=now(),released_reason='cancelled' WHERE task_id=$1")
            .bind(work.task).execute(&app.pool).await.unwrap();
    let status = if path == "unblock" {
        "blocked"
    } else {
        "ready"
    };
    let revision: i64 = sqlx::query_scalar(
        "UPDATE tasks SET status=$2,role_key='programmer' WHERE id=$1 RETURNING revision",
    )
    .bind(work.task)
    .bind(status)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    if matches!(path, "queue" | "tx") {
        let request = EnqueueRunTaskRequest {
            task_id: work.task,
            idempotency_key: None,
            payload: json!({}),
            priority: None,
            actor: QueueActor::System,
            now: OffsetDateTime::now_utc(),
        };
        let result = if path == "tx" {
            let mut tx = app.pool.begin().await.unwrap();
            let result = atrium_server::queue::enqueue_run_task_in_tx(&mut tx, &request).await;
            tx.commit().await.unwrap();
            result
        } else {
            QueueService::new(app.pool.clone())
                .with_artifact_store(app.state.artifact_store())
                .enqueue_run_task(&request)
                .await
        };
        assert!(matches!(result, Err(QueueError::Conflict(_))), "{path}");
    } else {
        let (action, body) = if path == "verify" {
            (
                "verify-existing",
                json!({"expected_revision":revision,"commit_sha":"a".repeat(40),"evidence_ref":"ticket:123"}),
            )
        } else {
            (
                "unblock",
                json!({"expected_revision":revision,"reason":"Guidance: Check the approved design first."}),
            )
        };
        let response = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/tasks/{}/{action}", work.task),
            owner.mutation_headers(),
            Some(&body),
        )
        .await;
        assert_eq!(
            response.status,
            StatusCode::CONFLICT,
            "{path} {}",
            response.text
        );
        assert!(
            response.body["error"]["message"]
                .as_str()
                .unwrap()
                .contains("Design"),
            "{}",
            response.text
        );
    }
    let denied: bool = sqlx::query_scalar(
        "SELECT status=$2 AND revision=$3 AND attempts_used=0 AND
                NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=$1 AND status='active') AND
                NOT EXISTS(SELECT FROM worker_commands WHERE task_id=$1 AND status='queued')
             FROM tasks WHERE id=$1",
    )
    .bind(work.task)
    .bind(status)
    .bind(revision)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(denied, "{path}");
    if path == "unblock" {
        let held: bool = sqlx::query_scalar(
            "SELECT h.pending_rebuild AND t.design_review_refs->>'pending_rebuild'='true'
                AND (SELECT count(*) FROM events WHERE task_id=t.id AND type='design.handoff_pending_rebuild')=1
                AND NOT EXISTS(SELECT FROM events WHERE task_id=t.id AND type='task.unblocked')
             FROM tasks t JOIN design_handoffs h ON h.id=t.design_handoff_id WHERE t.id=$1",
        ).bind(work.task).fetch_one(&app.pool).await.unwrap();
        assert!(
            held,
            "the failed unblock must leave the missing preview visible in Design"
        );
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn merge_conflict_keeps_guidance_but_waits_for_the_approved_preview() {
    missing_at_conflict(false).await;
}

#[tokio::test]
async fn proof_expiring_during_merge_conflict_keeps_guidance_without_an_unfunded_retry() {
    missing_at_conflict(true).await;
}

async fn missing_at_conflict(during: bool) {
    let Some(db) = migrated_test_db_or_skip("design_proof_conflict").await else {
        return;
    };
    let clock = std::sync::Arc::new(atrium_server::auth::ManualClock::new(
        OffsetDateTime::now_utc(),
    ));
    let app = TestApp::with_clock(&db, 2 * 1024 * 1024, clock.clone());
    let work = Work::create(&app).await;
    let command = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &command).await;
    let merge = work.claim(&app, "merge_run").await.unwrap();
    if !during {
        work.lose_preview(&app).await;
    }
    for replay in [false, true] {
        let pending = work.conflict(&app, &merge);
        let response = if during && !replay {
            support::db::expire_during_write(
                &app.pool,
                &clock,
                work.rendered.preview_artifact_id,
                "budget_reservations",
                pending,
            )
            .await
        } else {
            pending.await
        };
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(
            response.header("x-atrium-idempotent-replay"),
            replay.then_some("true")
        );
    }
    let held:bool=sqlx::query_scalar(
        "SELECT h.pending_rebuild AND t.status='ready' AND t.retry_guidance LIKE '%src/lib.rs%'
            AND t.attempts_used=1 AND t.infra_attempts=0 AND r.status='failed'
            AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=t.id AND status='queued')
            AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')
         FROM tasks t JOIN design_handoffs h ON h.id=t.design_handoff_id JOIN runs r ON r.task_id=t.id WHERE t.id=$1")
        .bind(work.task).fetch_one(&app.pool).await.unwrap();
    assert!(held);
    work.restore(&app, true).await;
    let retry = work.claim(&app, "run_task").await.unwrap();
    assert_ne!(command["run_id"], retry["run_id"]);
    assert!(
        retry["payload"]["agent_prompt"]["text"]
            .as_str()
            .unwrap()
            .contains("src/lib.rs")
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn failed_rebuild_keeps_the_implementation_only_if_the_original_is_usable() {
    for missing in [false, true] {
        let Some(db) = migrated_test_db_or_skip("design_proof_failed_rebuild").await else {
            return;
        };
        let app = TestApp::new(&db, 2 * 1024 * 1024);
        let work = Work::create(&app).await;
        if missing {
            work.lose_preview(&app).await;
        }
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
        let failed = fail_rebuild_command(
            &app,
            &work.rendered.token,
            work.rendered.worker_id,
            &render,
            "renderer_crash",
        )
        .await;
        assert_eq!(failed.status, StatusCode::OK, "{}", failed.text);
        let claim = work.claim(&app, "run_task").await;
        assert_eq!(claim.is_some(), !missing);
        let consistent:bool=sqlx::query_scalar(
            "SELECT h.pending_rebuild=$2 AND t.attempts_used=CASE WHEN $2 THEN 0 ELSE 1 END
                AND t.infra_attempts=0 AND (SELECT count(*) FROM worker_commands WHERE task_id=t.id)=1
                AND EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')<>$2
             FROM tasks t JOIN design_handoffs h ON h.id=t.design_handoff_id WHERE t.id=$1")
            .bind(work.task).bind(missing).fetch_one(&app.pool).await.unwrap();
        assert!(consistent);
        db.cleanup().await.unwrap();
    }
}

#[tokio::test]
async fn an_expired_merge_is_never_reclassified_as_an_orphan_run() {
    let Some(db) = migrated_test_db_or_skip("design_proof_uncertain_merge").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let owner = p207::login(&app, "p406-owner@example.test").await;
    let command = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &command).await;
    let first = work.claim(&app, "merge_run").await.unwrap();
    let now = OffsetDateTime::now_utc() + time::Duration::seconds(140);
    let report = QueueService::new(app.pool.clone())
        .with_artifact_store(app.state.artifact_store())
        .recover_expired(now)
        .await
        .unwrap();
    assert_eq!(report.recovered_commands.len(), 1);
    assert!(report.recovered_commands[0].new_command_id.is_some());
    let denied = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/ops/actions/runs/{}/recover",
            first["run_id"].as_str().unwrap()
        ),
        owner.mutation_headers(),
        Some(&json!({"reason_code":"incident","note":"inspect pending merge"})),
    )
    .await;
    assert_eq!(denied.status, StatusCode::CONFLICT, "{}", denied.text);
    let response = send_rebuild(
        &app,
        work.admin.mutation_headers(),
        work.project,
        work.rendered.variant_id,
    )
    .await;
    assert_eq!(response.status, StatusCode::CONFLICT, "{}", response.text);
    let merge = work.claim(&app, "merge_run").await.unwrap();
    assert_eq!(merge["run_id"], first["run_id"]);
    assert_ne!(merge["command_id"], first["command_id"]);
    work.finish(&app, &merge).await;
    assert_eq!(capture::count_rows(&app.pool, "runs").await, 1);
    assert_eq!(capture::count_rows(&app.pool, "review_decisions").await, 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn no_rebuild_can_race_an_already_started_merge() {
    let Some(db) = migrated_test_db_or_skip("design_proof_merge_started").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let command = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &command).await;
    let merge = work.claim(&app, "merge_run").await.unwrap();
    work.lose_preview(&app).await;
    let denied = send_rebuild(
        &app,
        work.admin.mutation_headers(),
        work.project,
        work.rendered.variant_id,
    )
    .await;
    assert_eq!(denied.status, StatusCode::CONFLICT, "{}", denied.text);
    assert_eq!(
        capture::count_rows(&app.pool, "preview_rebuild_jobs").await,
        0
    );
    work.finish(&app, &merge).await;
    let held:bool = sqlx::query_scalar(
        "SELECT h.pending_rebuild AND t.status='blocked' AND a.accepted_at IS NULL
          AND a.build_commit=$2 AND r.merge_commit=$2 AND r.status='succeeded'
          AND (SELECT count(*) FROM worker_commands WHERE task_id=t.id AND kind='merge_run')=1
         FROM tasks t JOIN design_handoffs h ON h.id=t.design_handoff_id
         JOIN goal_acceptance_plans a ON a.task_id=t.id JOIN runs r ON r.task_id=t.id WHERE t.id=$1")
        .bind(work.task).bind("c".repeat(40)).fetch_one(&app.pool).await.unwrap();
    assert!(held);
    work.recover(&app).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn original_file_recovery_requires_new_acceptance_even_with_the_loop_paused() {
    let Some(db) = migrated_test_db_or_skip("design_proof_refresh").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let command = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &command).await;
    let merge = work.claim(&app, "merge_run").await.unwrap();
    work.finish(&app, &merge).await;
    let paused = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{}/loop/pause", work.project),
        work.admin.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(paused.status, StatusCode::OK, "{}", paused.text);
    let token = create_pat(
        &app.pool,
        work.owner,
        &[work.project],
        &["acceptance:verify"],
        false,
        "design-verifier",
    )
    .await;
    let read = async || {
        let response = send_json(
            &app,
            Method::GET,
            &format!("/api/v1/projects/{}/acceptance", work.project),
            bearer_headers(&token),
            None,
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["task_id"] == work.task.to_string())
            .unwrap()
            .clone()
    };
    let original = read().await;
    let report = async |item: &Value, result: &str, observed: i64| {
        send_json(&app,Method::POST,&format!("/api/v1/tasks/{}/acceptance",work.task),bearer_headers(&token),
            Some(&json!({"version":item["version"],"expected_revision":item["revision"],"build_commit":"c".repeat(40),
                "check_key":"original","observed_at_ms":observed,"result":result,"assertions":1,
                "evidence":format!("sha256:{}","e".repeat(64))}))).await
    };
    let millis =
        || i64::try_from(OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000).unwrap();
    let before = millis();
    let failed = report(&original, "failed", before).await;
    assert_eq!(failed.status, StatusCode::OK, "{}", failed.text);
    let observed = read().await;
    assert_eq!(observed["checks"][0]["current"], true);
    work.lose_preview(&app).await;
    assert_eq!(
        report(&observed, "passed", before).await.status,
        StatusCode::CONFLICT
    );
    let key = artifact_storage_key(&app, work.rendered.preview_artifact_id).await;
    std::fs::write(blob_path(&app, &key), &work.rendered.preview_html).unwrap();
    let stale = report(&observed, "passed", before).await;
    assert_eq!(stale.status, StatusCode::CONFLICT, "{}", stale.text);
    let renewed = read().await;
    assert_eq!(renewed["version"], original["version"]);
    assert_eq!(renewed["build_commit"], original["build_commit"]);
    assert_ne!(renewed["requested_at"], original["requested_at"]);
    assert_ne!(renewed["revision"], observed["revision"]);
    assert_eq!(renewed["checks"][0]["current"], false);
    assert_eq!(renewed["checks"][0]["fresh"], false);
    assert_eq!(renewed["checks"][0]["outcome"], "failed");
    assert_eq!(
        report(&observed, "passed", millis()).await.status,
        StatusCode::CONFLICT
    );
    assert_eq!(
        report(&renewed, "passed", before).await.status,
        StatusCode::CONFLICT
    );
    assert_eq!(
        capture::count_rows(&app.pool, "goal_acceptance_reports").await,
        1
    );
    let accepted = report(&renewed, "passed", millis()).await;
    assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.text);
    assert_eq!(accepted.body["status"], "done");
    let closed: bool = sqlx::query_scalar(
        "SELECT l.state='paused' AND t.status='done' AND a.accepted_at IS NOT NULL
          AND t.attempts_used=1 AND NOT h.pending_rebuild
          AND (SELECT count(*) FROM runs WHERE task_id=t.id)=1
          AND (SELECT count(*) FROM worker_commands WHERE task_id=t.id)=2
          AND (SELECT count(*) FROM events WHERE task_id=t.id AND type='design.handoff_restored')=1
         FROM tasks t JOIN project_loops l ON l.project_id=t.project_id
         JOIN design_handoffs h ON h.id=t.design_handoff_id
         JOIN goal_acceptance_plans a ON a.task_id=t.id WHERE t.id=$1",
    )
    .bind(work.task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(closed);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_passed_check_cannot_replace_missing_design_proof_after_merge() {
    let Some(db) = migrated_test_db_or_skip("design_proof_acceptance").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let work = Work::create(&app).await;
    let command = work.claim(&app, "run_task").await.unwrap();
    work.finish(&app, &command).await;
    let merge = work
        .claim(&app, "merge_run")
        .await
        .expect("admitted implementation merge");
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
    let report = async || {
        let (version,revision):(Uuid,i64)=sqlx::query_as(
            "SELECT a.version,t.revision FROM goal_acceptance_plans a JOIN tasks t ON t.id=a.task_id
             WHERE task_id=$1 AND t.status='blocked' AND a.accepted_at IS NULL")
            .bind(work.task).fetch_one(&app.pool).await.unwrap();
        let now = OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000;
        send_json(&app,Method::POST,&format!("/api/v1/tasks/{}/acceptance",work.task),bearer_headers(&token),
            Some(&json!({"version":version,"expected_revision":revision,"build_commit":"c".repeat(40),
             "check_key":"original","observed_at_ms":now,"result":"passed","assertions":1,
             "evidence":format!("sha256:{}","d".repeat(64))}))).await
    };
    work.lose_preview(&app).await;
    let denied = report().await;
    assert_eq!(denied.status, StatusCode::CONFLICT, "{}", denied.text);
    let held: bool = sqlx::query_scalar(
        "SELECT t.status='blocked' AND a.accepted_at IS NULL
         FROM tasks t JOIN goal_acceptance_plans a ON t.id=a.task_id WHERE t.id=$1",
    )
    .bind(work.task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(held);
    work.recover(&app).await;
    let accepted = report().await;
    assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.text);
    assert_eq!(accepted.body["status"], "done");
    db.cleanup().await.unwrap();
}

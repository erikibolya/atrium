//! HTTP multipart uploads and the two ways to submit a capture to the board.

mod p2_07_support;
mod p5_02_support;
mod support;

use std::sync::Arc;

use atrium_server::artifacts::{ArtifactActor, ArtifactService, CleanupPolicy};
use atrium_server::auth::ManualClock;
use axum::http::{HeaderMap, Method, StatusCode};
use p2_07_support::{
    TestApp, TestResponse, add_membership, bearer_headers, create_pat, login, seed_account,
    seed_project, send_json,
};
use p5_02_support::{
    create_task, init_default_visual_config, png_bytes, screenshot_metadata,
    trace_document_with_secrets, trace_metadata, upload_capture,
};
use serde_json::{Value, json};
use support::db::{
    TestDatabase, during_write, expire_during_write, migrated_test_db_or_skip, with_one_connection,
};
use time::OffsetDateTime;
use uuid::Uuid;

struct Capture {
    app: TestApp,
    clock: Arc<ManualClock>,
    headers: HeaderMap,
    owner: Uuid,
    author: Uuid,
    project: Uuid,
}

impl Capture {
    async fn new(db: &TestDatabase) -> Self {
        init_default_visual_config();
        let clock = Arc::new(ManualClock::new(OffsetDateTime::now_utc()));
        let app = TestApp::with_clock(db, 2 * 1024 * 1024, clock.clone());
        let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
        let author = seed_account(&app.pool, "author@example.test", "member").await;
        let project = seed_project(&app.pool, "capture", owner).await;
        add_membership(&app.pool, project, author, "member", owner).await;
        let headers = login(&app, "author@example.test").await.mutation_headers();
        Self {
            app,
            clock,
            headers,
            owner,
            author,
            project,
        }
    }

    async fn upload(&self, key: &str, task: Option<Uuid>, trace: bool) -> TestResponse {
        let mut metadata = screenshot_metadata(320, 200, vec![]);
        metadata["source"] = json!("desktop");
        metadata["source_client"] = json!("desktop");
        if let Some(task) = task {
            metadata["task_id"] = json!(task);
        }
        upload_capture(
            &self.app,
            self.project,
            &self.headers,
            &metadata,
            Some(&png_bytes(320, 200, 0)),
            trace.then(trace_document_with_secrets).as_deref(),
            Some(key),
            "screen.png",
            Some("image/png"),
        )
        .await
    }

    async fn uploaded(&self) -> (Uuid, Uuid, std::path::PathBuf) {
        let response = self.upload("first", None, false).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        let (id, media, storage): (Uuid, Uuid, String) = sqlx::query_as(
            "SELECT c.id, a.id, a.storage_key FROM visual_captures c
             JOIN artifacts a ON a.id=c.media_artifact_id WHERE c.project_id=$1",
        )
        .bind(self.project)
        .fetch_one(&self.app.pool)
        .await
        .unwrap();
        (id, media, self.app.artifact_root.join(storage))
    }

    async fn task(&self, capture: Uuid) -> TestResponse {
        let mut headers = self.headers.clone();
        headers.insert(
            "idempotency-key",
            format!("desktop-task:{capture}").parse().unwrap(),
        );
        send_json(
            &self.app,
            Method::POST,
            &format!("/api/v1/captures/{capture}/task"),
            headers,
            Some(&json!({"title":"Check the form", "kind":"implementation", "queue":true})),
        )
        .await
    }

    async fn existing(&self) -> Uuid {
        create_task(
            &self.app.pool,
            self.project,
            self.owner,
            atrium_core::TaskKind::VisualTask,
            "Existing",
        )
        .await
    }

    async fn studio_task(&self) -> Uuid {
        let (capture, _, _) = self.uploaded().await;
        let created = send_json(
            &self.app,
            Method::POST,
            &format!("/api/v1/captures/{capture}/task"),
            self.headers.clone(),
            Some(&json!({"title":"Design review", "kind":"design_study"})),
        )
        .await;
        assert_eq!(created.status, StatusCode::OK, "{}", created.text);
        assert_eq!(created.body["task"]["revision"], 1);
        serde_json::from_value(created.body["task"]["id"].clone()).unwrap()
    }

    async fn attach(&self, capture: Uuid, task: Uuid) -> TestResponse {
        let mut headers = self.headers.clone();
        headers.insert("idempotency-key", "attach-once".parse().unwrap());
        send_json(
            &self.app,
            Method::POST,
            &format!("/api/v1/captures/{capture}/attach"),
            headers,
            Some(&json!({"task_id":task, "kind":"intake"})),
        )
        .await
    }

    async fn revoke(&self) {
        sqlx::query("UPDATE sessions SET revoked_at=now() WHERE account_id=$1 RETURNING id")
            .bind(self.author)
            .fetch_one(&self.app.pool)
            .await
            .unwrap();
    }

    async fn require_approval(&self) {
        sqlx::query("UPDATE project_memberships SET task_approver_id=$3 WHERE project_id=$1 AND account_id=$2 RETURNING role")
            .bind(self.project).bind(self.author).bind(self.owner).fetch_one(&self.app.pool).await.unwrap();
    }

    async fn state(&self) -> Value {
        let mut stored: Value = sqlx::query_scalar(
            "SELECT jsonb_build_object(
                'artifacts',(SELECT count(*) FROM artifacts),
                'captures',(SELECT count(*) FROM visual_captures),
                'links',(SELECT count(*) FROM visual_task_links),
                'rounds',(SELECT count(*) FROM visual_rounds),
                'references',(SELECT count(*) FROM visual_round_artifacts),
                'receipts',(SELECT count(*) FROM visual_idempotency_keys),
                'tasks',(SELECT count(*) FROM tasks),
                'commands',(SELECT count(*) FROM worker_commands),
                'reservations',(SELECT count(*) FROM budget_reservations),
                'events',(SELECT count(*) FROM events WHERE project_id=$1),
                'audit',(SELECT count(*) FROM audit_events WHERE project_id=$1))",
        )
        .bind(self.project)
        .fetch_one(&self.app.pool)
        .await
        .unwrap();
        let store = self.app.state.artifact_store();
        stored["blobs"] = json!(store.scan_stored_blobs().unwrap().len());
        stored["staged"] = json!(store.count_temp_files().unwrap());
        stored
    }
}

#[tokio::test]
async fn capture_image_and_scrubbed_trace_count_together_for_project_quota() {
    let Some(db) = migrated_test_db_or_skip("upload_project_quota").await else {
        return;
    };
    let c = Capture::new(&db).await;
    let pool = &c.app.pool;
    let before = c.state().await;
    sqlx::query("INSERT INTO project_artifact_quotas(project_id,max_count) VALUES ($1,1)")
        .bind(c.project)
        .execute(pool)
        .await
        .unwrap();
    let refused = c.upload("both", None, true).await;
    refused.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(refused.body["error"]["details"]["limit"], "project_count");
    assert_eq!(c.state().await, before);
    sqlx::query("UPDATE project_artifact_quotas SET max_count=2 WHERE project_id=$1")
        .bind(c.project)
        .execute(pool)
        .await
        .unwrap();
    for replay in [false, true] {
        let ok = with_one_connection(pool, c.upload("both", None, true)).await;
        assert_eq!(ok.status, StatusCode::OK, "{}", ok.text);
        assert_eq!(
            ok.header("x-atrium-idempotent-replay") == Some("true"),
            replay
        );
        assert_eq!(ok.body["uploaded_parts"].as_array().unwrap().len(), 2);
        let stored = c.state().await;
        assert_eq!(stored["artifacts"], 2);
        assert_eq!(stored["blobs"], 2);
        assert_eq!(stored["staged"], 0);
        assert_eq!(stored["captures"], 1);
        assert_eq!(stored["receipts"], 1);
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_upload_rechecks_the_session_before_publishing_media_and_trace() {
    let Some(db) = migrated_test_db_or_skip("upload_revoked").await else {
        return;
    };
    let c = Capture::new(&db).await;
    let before = c.state().await;
    let response = during_write(
        &c.app.pool,
        "audit_events",
        c.upload("both", None, true),
        c.revoke(),
    )
    .await;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    assert_eq!(c.state().await, before);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_upload_rejects_an_existing_file_with_the_right_size_and_wrong_bytes() {
    let Some(db) = migrated_test_db_or_skip("upload_shared_integrity").await else {
        return;
    };
    let c = Capture::new(&db).await;
    let (_, _, path) = c.uploaded().await;
    let original = std::fs::read(&path).unwrap();
    let changed = vec![0; original.len()];
    std::fs::write(&path, &changed).unwrap();
    let before = c.state().await;
    let refused = c.upload("another", None, true).await;
    refused.assert_error(StatusCode::SERVICE_UNAVAILABLE, "dependency_unavailable");
    assert_eq!(std::fs::read(&path).unwrap(), changed);
    assert_eq!(c.state().await, before);
    std::fs::write(&path, original).unwrap();
    assert_eq!(c.upload("another", None, true).await.status, StatusCode::OK);
    assert_eq!(c.state().await["blobs"], 2);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_upload_replay_requires_the_original_media() {
    let Some(db) = migrated_test_db_or_skip("upload_replay_integrity").await else {
        return;
    };
    let c = Capture::new(&db).await;
    let (_, _, path) = c.uploaded().await;
    std::fs::remove_file(path).unwrap();
    let before = c.state().await;
    let refused = c.upload("first", None, false).await;
    refused.assert_error(StatusCode::CONFLICT, "conflict");
    assert!(refused.body.get("capture").is_none());
    assert_eq!(c.state().await, before);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_submission_rechecks_the_approver_before_dispatch_and_retries_once() {
    let Some(db) = migrated_test_db_or_skip("capture_approver").await else {
        return;
    };
    let c = Capture::new(&db).await;
    let (capture, _, _) = c.uploaded().await;
    let before = c.state().await;
    let refused = during_write(
        &c.app.pool,
        "worker_commands",
        c.task(capture),
        c.require_approval(),
    )
    .await;
    refused.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(c.state().await, before);
    for replay in [false, true] {
        let held = with_one_connection(&c.app.pool, c.task(capture)).await;
        assert_eq!(held.status, StatusCode::OK, "{}", held.text);
        assert_eq!(
            held.header("x-atrium-idempotent-replay") == Some("true"),
            replay
        );
        assert_eq!(
            held.body["task"]["pending_approver_id"],
            c.owner.to_string()
        );
        assert_eq!(held.body["task"]["status"], "backlog");
        let stored = c.state().await;
        assert_eq!(stored["tasks"], 1);
        assert_eq!(stored["links"], 1);
        assert_eq!(stored["commands"], 0);
        assert_eq!(stored["reservations"], 0);
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_task_and_receipt_roll_back_if_authorization_is_lost_during_linking() {
    let Some(db) = migrated_test_db_or_skip("capture_task_session").await else {
        return;
    };
    let c = Capture::new(&db).await;
    let (capture, _, _) = c.uploaded().await;
    let before = c.state().await;
    let refused = during_write(
        &c.app.pool,
        "visual_task_links",
        c.task(capture),
        c.revoke(),
    )
    .await;
    assert_eq!(refused.status, StatusCode::UNAUTHORIZED);
    assert_eq!(c.state().await, before);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_capture_expiring_while_the_task_is_linked_cannot_fund_the_task() {
    let Some(db) = migrated_test_db_or_skip("capture_task_expiring").await else {
        return;
    };
    let c = Capture::new(&db).await;
    let (capture, media, _) = c.uploaded().await;
    let before = c.state().await;
    let refused = expire_during_write(
        &c.app.pool,
        &c.clock,
        media,
        "visual_task_links",
        c.task(capture),
    )
    .await;
    refused.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(c.state().await, before);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_task_needs_original_bytes_at_commit_and_on_replay() {
    let Some(db) = migrated_test_db_or_skip("capture_task_bytes").await else {
        return;
    };
    let c = Capture::new(&db).await;
    let (capture, _, path) = c.uploaded().await;
    let original = std::fs::read(&path).unwrap();
    let before = c.state().await;
    let refused = during_write(&c.app.pool, "visual_task_links", c.task(capture), async {
        std::fs::write(&path, vec![1; original.len()]).unwrap();
    })
    .await;
    refused.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(c.state().await, before);
    std::fs::write(&path, &original).unwrap();
    let accepted = c.task(capture).await;
    assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.text);
    let after = c.state().await;
    assert_eq!(after["commands"], 1);
    assert_eq!(after["reservations"], 1);
    std::fs::write(&path, vec![1; original.len()]).unwrap();
    let replay = c.task(capture).await;
    replay.assert_error(StatusCode::CONFLICT, "conflict");
    assert!(!replay.text.contains("Check the form"));
    std::fs::write(&path, original).unwrap();
    assert_eq!(c.task(capture).await.body, accepted.body);
    assert_eq!(c.state().await, after);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_without_its_round_artifact_is_not_a_valid_submission() {
    let Some(db) = migrated_test_db_or_skip("capture_task_missing_ref").await else {
        return;
    };
    let c = Capture::new(&db).await;
    let (capture, media, _) = c.uploaded().await;
    sqlx::query("DELETE FROM visual_round_artifacts WHERE artifact_id=$1 RETURNING round_id")
        .bind(media)
        .fetch_one(&c.app.pool)
        .await
        .unwrap();
    let before = c.state().await;
    c.task(capture)
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(c.state().await, before);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn attaching_a_capture_rechecks_session_and_hides_the_previous_round() {
    let Some(db) = migrated_test_db_or_skip("capture_attach_revoked").await else {
        return;
    };
    let c = Capture::new(&db).await;
    let (capture, _, _) = c.uploaded().await;
    let existing = c.existing().await;
    let before = c.state().await;
    let response = during_write(
        &c.app.pool,
        "audit_events",
        c.attach(capture, existing),
        c.revoke(),
    )
    .await;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    assert_eq!(c.state().await, before);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn attaching_a_capture_cannot_reuse_deleted_media_or_replay_a_lost_round() {
    let Some(db) = migrated_test_db_or_skip("capture_attach_deleted").await else {
        return;
    };
    let c = Capture::new(&db).await;
    let (capture, media, _) = c.uploaded().await;
    let existing = c.existing().await;
    let remove = async |deleted: bool| {
        sqlx::query(
            "UPDATE artifacts SET deleted_at=CASE WHEN $2 THEN now() END WHERE id=$1 RETURNING id",
        )
        .bind(media)
        .bind(deleted)
        .fetch_one(&c.app.pool)
        .await
        .unwrap();
    };
    for replay in [false, true] {
        remove(true).await;
        let before = c.state().await;
        c.attach(capture, existing)
            .await
            .assert_error(StatusCode::CONFLICT, "conflict");
        assert_eq!(c.state().await, before);
        remove(false).await;
        let ok = c.attach(capture, existing).await;
        assert_eq!(ok.status, StatusCode::OK, "{}", ok.text);
        assert_eq!(
            ok.header("x-atrium-idempotent-replay") == Some("true"),
            replay
        );
        assert_eq!(c.state().await["links"], 1);
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_multipart_cannot_add_a_round_to_a_deleted_task() {
    let Some(db) = migrated_test_db_or_skip("capture_upload_deleted_task").await else {
        return;
    };
    let c = Capture::new(&db).await;
    let existing = c.existing().await;
    sqlx::query("UPDATE tasks SET deleted_at=now() WHERE id=$1")
        .bind(existing)
        .execute(&c.app.pool)
        .await
        .unwrap();
    let before = c.state().await;
    c.upload("deleted", Some(existing), false)
        .await
        .assert_error(StatusCode::NOT_FOUND, "not_found");
    assert_eq!(c.state().await, before);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_replays_require_the_scrubbed_trace_and_the_exact_intake_copy() {
    let Some(db) = migrated_test_db_or_skip("capture_trace_replay").await else {
        return;
    };
    let c = Capture::new(&db).await;
    let saved = c.upload("both", None, true).await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
    let (capture, storage): (Uuid,String) = sqlx::query_as(
        "SELECT c.id,a.storage_key FROM visual_captures c JOIN artifacts a ON a.id=c.trace_artifact_id"
    ).fetch_one(&c.app.pool).await.unwrap();
    let accepted = c.task(capture).await;
    assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.text);
    let round = Uuid::parse_str(accepted.body["round"]["id"].as_str().unwrap()).unwrap();
    let path = c.app.artifact_root.join(storage);
    let trace = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    let absent = c.state().await;
    c.upload("both", None, true)
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    c.task(capture)
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(c.state().await, absent);
    std::fs::write(path, trace).unwrap();
    assert_eq!(c.upload("both", None, true).await.body, saved.body);
    assert_eq!(c.task(capture).await.body, accepted.body);
    sqlx::query(
        "DELETE FROM visual_round_artifacts WHERE round_id=$1 AND ordinal=1 RETURNING artifact_id",
    )
    .bind(round)
    .fetch_one(&c.app.pool)
    .await
    .unwrap();
    let incomplete = c.state().await;
    assert_eq!(c.upload("both", None, true).await.body, saved.body);
    c.task(capture)
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(c.state().await, incomplete);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_trace_only_round_counts_once_and_needs_its_redaction_record() {
    let Some(db) = migrated_test_db_or_skip("capture_trace_only").await else {
        return;
    };
    let c = Capture::new(&db).await;
    sqlx::query("INSERT INTO project_artifact_quotas(project_id,max_count) VALUES ($1,1)")
        .bind(c.project)
        .execute(&c.app.pool)
        .await
        .unwrap();
    let save = async || {
        upload_capture(
            &c.app,
            c.project,
            &c.headers,
            &trace_metadata(320, 200),
            None,
            Some(&trace_document_with_secrets()),
            Some("only"),
            "unused.json",
            Some("application/json"),
        )
        .await
    };
    let response = save().await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["uploaded_parts"].as_array().unwrap().len(), 1);
    assert_eq!(
        response.body["capture"]["media"]["artifact_id"],
        response.body["capture"]["trace_artifact_id"]
    );
    assert_eq!(save().await.body, response.body);
    let capture = Uuid::parse_str(response.body["capture"]["id"].as_str().unwrap()).unwrap();
    let task = c.task(capture).await;
    assert_eq!(task.status, StatusCode::OK, "{}", task.text);
    assert_eq!(c.state().await["artifacts"], 1);
    sqlx::query(
        "DELETE FROM visual_trace_metadata WHERE capture_id=$1 RETURNING trace_artifact_id",
    )
    .bind(capture)
    .fetch_one(&c.app.pool)
    .await
    .unwrap();
    let before = c.state().await;
    save().await.assert_error(StatusCode::CONFLICT, "conflict");
    c.task(capture)
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(c.state().await, before);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn hub_creation_never_creates_a_hidden_task_in_place_of_a_study() {
    let Some(db) = migrated_test_db_or_skip("hidden_study_task").await else {
        return;
    };
    let c = Capture::new(&db).await;
    let before = c.state().await;
    for (route, content) in [("intake", "message"), ("tasks", "title")] {
        let response = send_json(
            &c.app,
            Method::POST,
            &format!("/api/v1/projects/{}/{route}", c.project),
            c.headers.clone(),
            Some(&json!({(content):"Design review", "kind":"design_study"})),
        )
        .await;
        response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        assert_eq!(
            response.body["error"]["details"]["issues"][0]["path"],
            "/kind"
        );
        assert_eq!(c.state().await, before);
    }
    db.cleanup().await.unwrap();
}

async fn pre_upgrade_command(c: &Capture) -> Uuid {
    let pool = &c.app.pool;
    // Older Capture created the task command first and then the draft in
    // the same transaction. Use real queue admission and its reservation.
    let task = create_task(
        pool,
        c.project,
        c.author,
        atrium_core::TaskKind::DesignStudy,
        "Review",
    )
    .await;
    p5_02_support::queue_task(pool, task, c.author).await;
    task
}

async fn add_legacy_study(c: &Capture, task: Uuid) {
    sqlx::query(
        "INSERT INTO design_studies(id, project_id, task_id, title, created_by)
                 VALUES ($1,$2,$3,'Review',$4)",
    )
    .bind(Uuid::now_v7())
    .bind(c.project)
    .bind(task)
    .bind(c.author)
    .execute(&c.app.pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn a_pre_upgrade_command_for_a_studio_draft_cannot_reach_a_worker() {
    let Some(db) = migrated_test_db_or_skip("hidden_study_claim").await else {
        return;
    };
    let c = Capture::new(&db).await;
    let pool = &c.app.pool;
    let task = pre_upgrade_command(&c).await;
    add_legacy_study(&c, task).await;
    let next = c.existing().await;
    p5_02_support::queue_task(pool, next, c.owner).await;
    let worker = p5_02_support::seed_worker(pool, "studio-guard").await;
    let claimed = p5_02_support::claim_task(pool, c.project, worker).await;
    assert_eq!(claimed.command.task_id, Some(next));
    let safe: bool = sqlx::query_scalar(
        "SELECT t.status='backlog' AND t.attempts_used=0 AND s.state='draft'
         AND w.status='cancelled' AND w.run_id IS NULL
         AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')
         AND NOT EXISTS(SELECT FROM runs WHERE task_id=t.id)
         AND EXISTS(SELECT FROM audit_events WHERE target_id=w.id AND action='queue.stale_command_cancelled'
             AND metadata->>'reason'='design_study')
         FROM tasks t JOIN design_studies s ON s.task_id=t.id
          JOIN worker_commands w ON w.task_id=t.id WHERE t.id=$1"
    ).bind(task).fetch_one(pool).await.unwrap();
    assert!(safe);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_pre_upgrade_lease_for_a_studio_draft_cannot_continue_or_block_recovery() {
    use atrium_server::queue::{
        AppendWorkerEventsRequest, CommandCompletionStatus, CompleteCommandRequest, QueueError,
        QueueService, RenewLeaseRequest, WorkerEventInput,
    };
    let Some(db) = migrated_test_db_or_skip("hidden_study_lease").await else {
        return;
    };
    let c = Capture::new(&db).await;
    let pool = &c.app.pool;
    let task = pre_upgrade_command(&c).await;
    let worker_id = p5_02_support::seed_worker(pool, "studio-upgrade").await;
    let claimed = p5_02_support::claim_task(pool, c.project, worker_id).await;
    assert_eq!(claimed.command.task_id, Some(task));
    // Simulate the upgrade with a real, still live task lease and its funds.
    add_legacy_study(&c, task).await;
    let before = c.state().await;
    let service = QueueService::new(pool.clone());
    let command_id = claimed.command.id;
    let lease_id = claimed.lease_id;
    let now = OffsetDateTime::now_utc();
    let renewal = service
        .renew_lease(&RenewLeaseRequest {
            command_id,
            worker_id,
            lease_id,
            lease_token: claimed.lease_token.clone(),
            extend_ms: None,
            now,
        })
        .await;
    let event = service
        .append_worker_events(&AppendWorkerEventsRequest {
            command_id,
            worker_id,
            lease_id,
            lease_token: claimed.lease_token.clone(),
            events: vec![WorkerEventInput {
                worker_seq: 1,
                event_type: "run.started".into(),
                occurred_at: now,
                payload: json!({}),
            }],
            now,
        })
        .await;
    let receipt = service
        .complete_command_noop(&CompleteCommandRequest {
            command_id,
            worker_id,
            lease_id,
            lease_token: claimed.lease_token,
            idempotency_key: None,
            status: CommandCompletionStatus::Succeeded,
            result: Some(json!({})),
            error: None,
            usage: None,
            artifacts: vec![],
            started_at: None,
            finished_at: None,
            now,
        })
        .await;
    assert!(matches!(renewal, Err(QueueError::LeaseLost)));
    assert!(matches!(event, Err(QueueError::LeaseLost)));
    assert!(matches!(receipt, Err(QueueError::LeaseLost)));
    assert_eq!(c.state().await, before);
    let expired = claimed.lease_expires_at + time::Duration::seconds(1);
    let report = service.recover_expired(expired).await.unwrap();
    assert_eq!(report.recovered_commands.len(), 1);
    assert_eq!(report.recovered_commands[0].new_command_id, None);
    let repeated = service.recover_expired(expired).await.unwrap();
    assert_eq!(repeated.recovered_commands, []);
    let safe: bool = sqlx::query_scalar(
        "SELECT t.status='blocked' AND t.needs_attention_reason='design_study'
            AND t.attempts_used=0 AND t.infra_attempts=1 AND s.state='draft'
            AND r.status='failed' AND w.status='failed'
            AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')
            AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=t.id AND id<>w.id)
            AND NOT EXISTS(SELECT FROM review_decisions WHERE run_id=r.id)
         FROM tasks t JOIN design_studies s ON s.task_id=t.id
           JOIN runs r ON r.task_id=t.id JOIN worker_commands w ON w.run_id=r.id
         WHERE t.id=$1 AND w.id=$2",
    )
    .bind(task)
    .bind(command_id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(safe);
    let next = c.existing().await;
    p5_02_support::queue_task(pool, next, c.owner).await;
    let other_worker = p5_02_support::seed_worker(pool, "studio-next").await;
    let following = p5_02_support::claim_task(pool, c.project, other_worker).await;
    assert_eq!(following.command.task_id, Some(next));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_cannot_run_a_studio_draft_as_a_regular_worker_task() {
    let Some(db) = migrated_test_db_or_skip("capture_study_queue").await else {
        return;
    };
    let c = Capture::new(&db).await;
    let (capture, _, _) = c.uploaded().await;
    let before = c.state().await;
    let response = send_json(
        &c.app,
        Method::POST,
        &format!("/api/v1/captures/{capture}/task"),
        c.headers.clone(),
        Some(&json!({"title":"Design review", "kind":"design_study", "queue":true})),
    )
    .await;
    response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        response.body["error"]["details"]["issues"][0]["path"],
        "/queue"
    );
    assert_eq!(c.state().await, before);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_studio_backing_task_cannot_be_queued_through_the_task_route() {
    use atrium_core::TaskStatus;
    use atrium_server::queue::{QueueActor, QueueError, QueueService, TaskTransitionInput};

    let Some(db) = migrated_test_db_or_skip("capture_study_requeue").await else {
        return;
    };
    let c = Capture::new(&db).await;
    let task = c.studio_task().await;
    let before = c.state().await;
    let response = send_json(
        &c.app,
        Method::POST,
        &format!("/api/v1/tasks/{task}/queue"),
        c.headers.clone(),
        Some(&json!({"expected_revision":1})),
    )
    .await;
    response.assert_error(StatusCode::CONFLICT, "conflict");
    // Internal continuations can also request Ready without going through
    // the HTTP admission path. The row itself must stay in Backlog.
    let transition = QueueService::new(c.app.pool.clone())
        .transition_task(&TaskTransitionInput {
            task_id: task,
            expected_status: Some(TaskStatus::Backlog),
            expected_revision: Some(1),
            to: TaskStatus::Ready,
            reason: Some("resume".into()),
            attempt_budget: None,
            actor: QueueActor::System,
            now: c.clock.current(),
        })
        .await;
    assert!(matches!(transition, Err(QueueError::Conflict(_))));
    let state: (String, String, i64) = sqlx::query_as(
        "SELECT t.status, s.state, t.revision FROM tasks t JOIN design_studies s ON s.task_id=t.id WHERE t.id=$1"
    ).bind(task).fetch_one(&c.app.pool).await.unwrap();
    assert_eq!(state, ("backlog".into(), "draft".into(), 1));
    assert_eq!(c.state().await, before);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_studio_draft_cannot_become_a_hidden_dependency_or_goal() {
    let Some(db) = migrated_test_db_or_skip("hidden_study_dependency").await else {
        return;
    };
    let c = Capture::new(&db).await;
    let draft = c.studio_task().await;
    let existing = c.existing().await;
    let before = c.state().await;
    let mut statuses = Vec::new();
    for (method, url, link) in [
        (
            Method::POST,
            format!("/api/v1/projects/{}/tasks", c.project),
            draft,
        ),
        (Method::PATCH, format!("/api/v1/tasks/{existing}"), draft),
        (Method::PATCH, format!("/api/v1/tasks/{draft}"), existing),
    ] {
        for mut body in [
            json!({"depends_on_task_ids":[link]}),
            json!({"parent_id":link}),
        ] {
            if method == Method::POST {
                body["title"] = json!("Implement the approved variant");
            }
            let response =
                send_json(&c.app, method.clone(), &url, c.headers.clone(), Some(&body)).await;
            statuses.push(response.status);
        }
    }
    assert_eq!(statuses, [StatusCode::UNPROCESSABLE_ENTITY; 6]);
    assert_eq!(c.state().await, before);
    let clean: bool = sqlx::query_scalar(
        "SELECT NOT EXISTS(SELECT FROM tasks WHERE parent_id IS NOT NULL OR revision<>1)
            AND NOT EXISTS(SELECT FROM task_dependencies)",
    )
    .fetch_one(&c.app.pool)
    .await
    .unwrap();
    assert!(clean);
    // Upgrades can leave a hidden link. Clearing it must still be possible.
    sqlx::query("UPDATE tasks SET parent_id=$1 WHERE id=$2")
        .bind(draft)
        .bind(existing)
        .execute(&c.app.pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO task_dependencies(task_id,depends_on_task_id,project_id,created_at)
                 VALUES ($1,$2,$3,now())",
    )
    .bind(draft)
    .bind(existing)
    .bind(c.project)
    .execute(&c.app.pool)
    .await
    .unwrap();
    for (id, patch) in [
        (existing, json!({"parent_id":null})),
        (draft, json!({"depends_on_task_ids":[]})),
    ] {
        let response = send_json(
            &c.app,
            Method::PATCH,
            &format!("/api/v1/tasks/{id}"),
            c.headers.clone(),
            Some(&patch),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }
    let detached: bool = sqlx::query_scalar(
        "SELECT NOT EXISTS(SELECT FROM tasks WHERE parent_id IS NOT NULL OR revision<>2)
            AND NOT EXISTS(SELECT FROM task_dependencies)",
    )
    .fetch_one(&c.app.pool)
    .await
    .unwrap();
    assert!(detached);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn queueing_a_studio_draft_cannot_consume_a_members_pending_approval() {
    let Some(db) = migrated_test_db_or_skip("hidden_study_approval").await else {
        return;
    };
    let c = Capture::new(&db).await;
    c.require_approval().await;
    let draft = c.studio_task().await;
    let owner = login(&c.app, "owner@example.test").await;
    let before = c.state().await;
    let response = send_json(
        &c.app,
        Method::POST,
        &format!("/api/v1/tasks/{draft}/queue"),
        owner.mutation_headers(),
        Some(&json!({"expected_revision":1})),
    )
    .await;
    response.assert_error(StatusCode::CONFLICT, "conflict");
    let held: bool = sqlx::query_scalar(
        "SELECT status='backlog' AND revision=1 AND pending_approver_id=$2 FROM tasks WHERE id=$1",
    )
    .bind(draft)
    .bind(c.owner)
    .fetch_one(&c.app.pool)
    .await
    .unwrap();
    assert!(held);
    assert_eq!(c.state().await, before);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn creating_or_replaying_a_design_study_from_capture_needs_design_write() {
    let Some(db) = migrated_test_db_or_skip("capture_pat_design").await else {
        return;
    };
    let c = Capture::new(&db).await;
    let (capture, _, _) = c.uploaded().await;
    let scopes = [
        "capture:read",
        "capture:write",
        "task:write",
        "artifact:read",
        "design:write",
    ];
    let token = async |scopes: &[&str], name: &str| {
        create_pat(&c.app.pool, c.author, &[c.project], scopes, false, name).await
    };
    let limited = token(&scopes[..4], "capture-only").await;
    let full = token(&scopes, "capture-and-design").await;
    let create = async |pat: &str| {
        let mut headers = bearer_headers(pat);
        headers.insert("idempotency-key", "capture-study".parse().unwrap());
        send_json(
            &c.app,
            Method::POST,
            &format!("/api/v1/captures/{capture}/task"),
            headers,
            Some(&json!({"title":"Checkout","kind":"design_study"})),
        )
        .await
    };
    let before = c.state().await;
    create(&limited)
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let counts = |state: &Value| state["tasks"].clone();
    assert_eq!(counts(&c.state().await), counts(&before));
    let success = create(&full).await;
    assert_eq!(success.status, StatusCode::OK, "{}", success.text);
    create(&limited)
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    assert_eq!(create(&full).await.body, success.body);
    let stored: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM tasks),(SELECT count(*) FROM design_studies),
         (SELECT count(*) FROM design_rounds),(SELECT count(*) FROM worker_commands)",
    )
    .fetch_one(&c.app.pool)
    .await
    .unwrap();
    assert_eq!(stored, (1, 1, 1, 0));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_design_intake_needs_the_source_grants_until_commit() {
    let Some(db) = migrated_test_db_or_skip("capture_pat_design_source").await else {
        return;
    };
    let c = Capture::new(&db).await;
    let (capture, _, _) = c.uploaded().await;
    let scopes = [
        "capture:read",
        "artifact:read",
        "capture:write",
        "task:write",
        "design:write",
    ];
    let create = async |pat: &str| {
        let mut headers = bearer_headers(pat);
        headers.insert("idempotency-key", "capture-design-source".parse().unwrap());
        send_json(
            &c.app,
            Method::POST,
            &format!("/api/v1/captures/{capture}/task"),
            headers,
            Some(&json!({"title":"Study of the form","kind":"design_study"})),
        )
        .await
    };
    let mut limited = Vec::new();
    for missing in &scopes[..2] {
        let subset: Vec<_> = scopes.iter().copied().filter(|s| s != missing).collect();
        limited
            .push(create_pat(&c.app.pool, c.author, &[c.project], &subset, false, missing).await);
    }
    let before = c.state().await;
    for pat in &limited {
        create(pat)
            .await
            .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    }
    assert_eq!(c.state().await, before);
    let full = create_pat(
        &c.app.pool,
        c.author,
        &[c.project],
        &scopes,
        false,
        "design",
    )
    .await;
    let response = during_write(&c.app.pool, "visual_task_links", create(&full), async {
        sqlx::query(
            "UPDATE personal_access_tokens SET scopes=array_remove(scopes,'design:write')
             WHERE account_id=$1 AND name='design' RETURNING id",
        )
        .bind(c.author)
        .fetch_one(&c.app.pool)
        .await
        .unwrap();
    })
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "forbidden");
    assert_eq!(c.state().await, before);
    let stored: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM design_studies),(SELECT count(*) FROM design_rounds)",
    )
    .fetch_one(&c.app.pool)
    .await
    .unwrap();
    assert_eq!(stored, (0, 0));
    let full = create_pat(
        &c.app.pool,
        c.author,
        &[c.project],
        &scopes,
        false,
        "replacement",
    )
    .await;
    assert_eq!(create(&full).await.status, StatusCode::OK);
    for pat in &limited {
        create(pat)
            .await
            .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    }
    assert_eq!(c.state().await["tasks"], 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_capture_pat_losing_queue_scope_while_linking_cannot_fund_a_task() {
    let Some(db) = migrated_test_db_or_skip("capture_pat_queue").await else {
        return;
    };
    let mut c = Capture::new(&db).await;
    let (capture, _, _) = c.uploaded().await;
    let pat = create_pat(
        &c.app.pool,
        c.author,
        &[c.project],
        &["capture:write", "task:write", "task:queue"],
        false,
        "submit",
    )
    .await;
    c.headers = bearer_headers(&pat);
    let before = c.state().await;
    let response=during_write(&c.app.pool,"visual_task_links",c.task(capture),async {
        sqlx::query("UPDATE personal_access_tokens SET scopes=array_remove(scopes,'task:queue') WHERE account_id=$1 RETURNING id")
            .bind(c.author).fetch_one(&c.app.pool).await.unwrap();
    }).await;
    response.assert_error(StatusCode::FORBIDDEN, "forbidden");
    assert_eq!(c.state().await, before);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_history_keeps_a_purged_tombstone_without_blocking_cleanup_of_other_files() {
    let Some(db) = migrated_test_db_or_skip("capture_gc_history").await else {
        return;
    };
    let c = Capture::new(&db).await;
    let (capture, media, path) = c.uploaded().await;
    let store = c.app.state.artifact_store().clone();
    let service = ArtifactService::new(c.app.pool.clone(), store.clone());
    let now = c.clock.current();
    let mut unrelated = store.stage_upload().unwrap();
    unrelated.append(b"independent file").unwrap();
    let other = service
        .ingest_staged_user(
            unrelated,
            atrium_server::artifacts::IngestInput {
                project_id: c.project,
                task_id: None,
                run_id: None,
                filename: "note.txt".into(),
                kind: None,
                source: "upload".into(),
                retention_until: None,
                actor: ArtifactActor::User {
                    account_id: c.author,
                    token_id: None,
                },
            },
            now,
            None,
        )
        .await
        .unwrap()
        .artifact
        .id
        .as_uuid();
    for id in [media, other] {
        service
            .soft_delete(id, ArtifactActor::System, now, None)
            .await
            .unwrap();
    }
    let policy = CleanupPolicy {
        soft_delete_grace: time::Duration::ZERO,
        tombstone_retention: time::Duration::ZERO,
        batch_size: 1,
        ..CleanupPolicy::from_config(store.config())
    };
    for iteration in 0..2 {
        let report = service
            .cleanup(
                now + time::Duration::seconds(1),
                policy,
                ArtifactActor::System,
                None,
            )
            .await
            .expect("cleanup must progress past referenced history");
        assert_eq!(report.purged_artifacts, if iteration == 0 { 2 } else { 0 });
        assert_eq!(report.tombstones_deleted, u64::from(iteration == 0));
        assert!(
            service
                .get_artifact(media)
                .await
                .unwrap()
                .unwrap()
                .is_purged()
        );
        assert!(service.get_artifact(other).await.unwrap().is_none());
        assert!(!path.exists());
        assert_eq!(store.scan_stored_blobs().unwrap(), []);
        c.task(capture)
            .await
            .assert_error(StatusCode::CONFLICT, "conflict");
    }
    db.cleanup().await.unwrap();
}

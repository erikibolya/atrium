//! P5-07: explicit extension submissions share one durable action per capture and account.

mod p2_07_support;
#[path = "p5_02_support/mod.rs"]
mod p5_support;
mod support;

use axum::http::{Method, StatusCode};
use p2_07_support::{
    TestApp, TestResponse, bearer_headers, create_pat, seed_account, seed_project, send_json,
};
use p5_support::{
    count_rows, create_task, default_app, png_bytes, screenshot_metadata, upload_capture,
};
use serde_json::{Value, json};
use support::db::migrated_test_db_or_skip;
use uuid::Uuid;

struct Intake<'a> {
    app: &'a TestApp,
    owner: Uuid,
    project: Uuid,
    task: Uuid,
    token: String,
}

const SCOPES: &[&str] = &["capture:write", "task:write"];

impl<'a> Intake<'a> {
    async fn new(app: &'a TestApp) -> Self {
        let owner = seed_account(&app.pool, "extension@example.test", "owner").await;
        let project = seed_project(&app.pool, "extension", owner).await;
        let token = create_pat(&app.pool, owner, &[project], SCOPES, false, "extension").await;
        let task = create_task(
            &app.pool,
            project,
            owner,
            atrium_core::TaskKind::VisualTask,
            "Target",
        )
        .await;
        Self {
            app,
            owner,
            project,
            task,
            token,
        }
    }

    async fn upload(&self, direct: bool) -> String {
        let mut metadata = screenshot_metadata(320, 200, vec![]);
        if direct {
            metadata["task_id"] = json!(self.task);
        }
        let response = upload_capture(
            self.app,
            self.project,
            &bearer_headers(&self.token),
            &metadata,
            Some(&png_bytes(320, 200, 0)),
            None,
            None,
            "screen.png",
            Some("image/png"),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body["capture"]["id"].as_str().unwrap().to_owned()
    }

    async fn post(&self, capture: &str, action: &str, token: &str, body: &Value) -> TestResponse {
        let mut headers = bearer_headers(token);
        headers.insert(
            "idempotency-key",
            format!("extension-task:{capture}").parse().unwrap(),
        );
        send_json(
            self.app,
            Method::POST,
            &format!("/api/v1/captures/{capture}/{action}"),
            headers,
            Some(body),
        )
        .await
    }

    async fn submit(&self, capture: &str, action: &str, token: &str) -> TestResponse {
        let body = match action {
            "task" => json!({"title":"Checkout", "role_key":"programmer"}),
            "attach" => json!({"task_id": self.task, "kind":"intake"}),
            _ => unreachable!(),
        };
        self.post(capture, action, token, &body).await
    }
}

#[tokio::test]
async fn extension_replays_only_for_the_original_pat_and_action() {
    let Some(db) = migrated_test_db_or_skip("extension_replay").await else {
        return;
    };
    let app = default_app(&db);
    let f = Intake::new(&app).await;
    let other = create_pat(&app.pool, f.owner, &[f.project], SCOPES, false, "other").await;
    let weak = create_pat(
        &app.pool,
        f.owner,
        &[f.project],
        &["capture:write"],
        false,
        "weak",
    )
    .await;
    for (action, alternate) in [("task", "attach"), ("attach", "task")] {
        let capture = f.upload(false).await;
        let submit = || f.submit(&capture, action, &f.token);
        let (first, replay) = tokio::join!(submit(), submit());
        assert_eq!(first.status, StatusCode::OK, "{}", first.text);
        assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
        assert_eq!(first.body, replay.body);
        assert_ne!(
            first.header("x-atrium-idempotent-replay"),
            replay.header("x-atrium-idempotent-replay")
        );
        f.submit(&capture, action, &weak)
            .await
            .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
        f.submit(&capture, action, &other)
            .await
            .assert_error(StatusCode::CONFLICT, "idempotency_conflict");
        f.submit(&capture, alternate, &f.token)
            .await
            .assert_error(StatusCode::CONFLICT, "idempotency_conflict");
        let changed = if action == "task" {
            json!({"title":"Other"})
        } else {
            json!({"task_id":f.task,"kind":"intake","summary":"Other"})
        };
        f.post(&capture, action, &f.token, &changed)
            .await
            .assert_error(StatusCode::CONFLICT, "idempotency_conflict");
        let storage: String = sqlx::query_scalar(
            "SELECT a.storage_key FROM visual_captures c
             JOIN artifacts a ON a.id=c.media_artifact_id WHERE c.id=$1",
        )
        .bind(Uuid::parse_str(&capture).unwrap())
        .fetch_one(&app.pool)
        .await
        .unwrap();
        let path = app.artifact_root.join(storage);
        let original = std::fs::read(&path).unwrap();
        std::fs::write(&path, vec![1; original.len()]).unwrap();
        submit()
            .await
            .assert_error(StatusCode::CONFLICT, "conflict");
        std::fs::write(path, original).unwrap();
        assert_eq!(submit().await.body, first.body);
    }
    assert_eq!(count_rows(&app.pool, "tasks").await, 2);
    assert_eq!(count_rows(&app.pool, "visual_task_links").await, 2);
    assert_eq!(count_rows(&app.pool, "worker_commands").await, 0);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn extension_links_survive_receipt_expiry() {
    let Some(db) = migrated_test_db_or_skip("extension_expiry").await else {
        return;
    };
    let app = default_app(&db);
    let f = Intake::new(&app).await;
    for action in ["task", "attach"] {
        let capture = f.upload(false).await;
        let submit = || f.submit(&capture, action, &f.token);
        let first = submit().await;
        assert_eq!(first.status, StatusCode::OK, "{}", first.text);
        sqlx::query("UPDATE visual_idempotency_keys SET created_at=created_at-interval '25 hours' WHERE idempotency_key=$1")
            .bind(format!("extension-task:{capture}")).execute(&app.pool).await.unwrap();
        submit()
            .await
            .assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    }
    assert_eq!(count_rows(&app.pool, "visual_task_links").await, 2);
    assert_eq!(count_rows(&app.pool, "visual_rounds").await, 4);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn extension_serializes_competing_routes_and_rejects_direct_uploads() {
    let Some(db) = migrated_test_db_or_skip("extension_race").await else {
        return;
    };
    let app = default_app(&db);
    let f = Intake::new(&app).await;
    let capture = f.upload(false).await;
    let (task, attach) = tokio::join!(
        f.submit(&capture, "task", &f.token),
        f.submit(&capture, "attach", &f.token)
    );
    let (winner, loser) = if task.status == StatusCode::OK {
        (task, attach)
    } else {
        (attach, task)
    };
    assert_eq!(winner.status, StatusCode::OK, "{}", winner.text);
    loser.assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    let direct = f.upload(true).await;
    for action in ["task", "attach"] {
        f.submit(&direct, action, &f.token)
            .await
            .assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    }
    assert_eq!(count_rows(&app.pool, "visual_task_links").await, 1);
    assert_eq!(count_rows(&app.pool, "visual_rounds").await, 3);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn extension_distinguishes_another_accounts_link_from_a_direct_upload() {
    let Some(db) = migrated_test_db_or_skip("extension_accounts").await else {
        return;
    };
    let app = default_app(&db);
    let f = Intake::new(&app).await;
    let member = seed_account(&app.pool, "member@example.test", "member").await;
    p2_07_support::add_membership(&app.pool, f.project, member, "member", f.owner).await;
    let token = create_pat(&app.pool, member, &[f.project], SCOPES, false, "member").await;
    let capture = f.upload(false).await;
    let attached = f.submit(&capture, "attach", &f.token).await;
    assert_eq!(attached.status, StatusCode::OK, "{}", attached.text);
    let task = f.submit(&capture, "task", &token).await;
    assert_eq!(task.status, StatusCode::OK, "{}", task.text);
    assert_eq!(task.body["task"]["created_by"], member.to_string());
    assert_eq!(count_rows(&app.pool, "visual_task_links").await, 2);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn extension_rechecks_draft_access_before_replay() {
    let Some(db) = migrated_test_db_or_skip("extension_draft").await else {
        return;
    };
    let app = default_app(&db);
    let f = Intake::new(&app).await;
    let capture = f.upload(false).await;
    let turn = Uuid::now_v7();
    sqlx::query(
        "WITH thread AS (
           INSERT INTO capture_conversations(id,project_id,capture_id,account_id)
           VALUES(gen_random_uuid(),$1,$2,$3) RETURNING id
         ), command AS (
           INSERT INTO worker_commands(id,project_id,kind,idempotency_key,status,finished_at)
           VALUES($4,$1,'capture.chat','draft','completed',now()) RETURNING id
         )
         INSERT INTO capture_turns(command_id,conversation_id,ordinal,request_id,question,
                                   draft,knowledge,documentation,acceptance_criteria)
         SELECT command.id,thread.id,1,gen_random_uuid(),'Discuss',true,false,'Draft','Check'
         FROM command,thread",
    )
    .bind(f.project)
    .bind(Uuid::parse_str(&capture).unwrap())
    .bind(f.owner)
    .bind(turn)
    .execute(&app.pool)
    .await
    .unwrap();
    let token = create_pat(
        &app.pool,
        f.owner,
        &[f.project],
        &["capture:read", "capture:write", "task:write"],
        false,
        "review",
    )
    .await;
    let body = json!({"title":"Reviewed", "approved_draft":{
        "turn_id":turn, "documentation":"Edited", "acceptance_criteria":"Checked"
    }});
    let submit = || f.post(&capture, "task", &token, &body);
    let first = submit().await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    assert_eq!(first.body["task"]["acceptance_criteria"], "Checked");
    assert_eq!(submit().await.body, first.body);
    f.post(&capture, "task", &f.token, &body)
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    f.submit(&capture, "attach", &token)
        .await
        .assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    assert_eq!(count_rows(&app.pool, "capture_intake_approvals").await, 1);
    assert_eq!(count_rows(&app.pool, "runs").await, 0);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn unavailable_role_does_not_consume_the_capture() {
    let Some(db) = migrated_test_db_or_skip("extension_role").await else {
        return;
    };
    let app = default_app(&db);
    let f = Intake::new(&app).await;
    let capture = f.upload(false).await;
    let body = json!({"title":"Checkout", "role_key":"specialist"});
    let submit = || f.post(&capture, "task", &f.token, &body);
    let invalid = submit().await;
    invalid.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(invalid.text.contains("/role_key"));
    sqlx::query("INSERT INTO roles(id,project_id,key,name) VALUES(gen_random_uuid(),$1,'specialist','Specialist')")
        .bind(f.project).execute(&app.pool).await.unwrap();
    let saved = submit().await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
    assert_eq!(saved.body["task"]["role_key"], "specialist");
    sqlx::query("UPDATE roles SET status='disabled' WHERE project_id=$1 AND key='specialist'")
        .bind(f.project)
        .execute(&app.pool)
        .await
        .unwrap();
    assert_eq!(submit().await.body, saved.body);
    assert_eq!(count_rows(&app.pool, "tasks").await, 2);
    db.cleanup().await.unwrap();
}

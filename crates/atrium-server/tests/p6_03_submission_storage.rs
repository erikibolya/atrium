//! A receipt can acknowledge a submission without keeping another copy of the
//! message or attachment. It must not outlive access to the task it identifies.
mod p7_03_support;
mod support;

use axum::http::{HeaderMap, Method, StatusCode};
use p7_03_support::{
    TestApp, TestResponse, add_membership, dt, login, seed_account, seed_project, send_json,
};
use serde_json::{Value, json};
use support::db::{TestDatabase, migrated_test_db_or_skip, with_one_connection};
use uuid::Uuid;

const KEY: &str = "lookup-key-should-not-be-saved-in-clear";
const EMAIL: &str = "member@example.test";

struct Fixture {
    app: TestApp,
    project: Uuid,
    headers: HeaderMap,
}

impl Fixture {
    async fn new(db: &TestDatabase) -> Self {
        let app = TestApp::new(db, dt("2026-12-10T12:00:00.000Z"));
        let author = seed_account(&app.pool, EMAIL, "member").await;
        let project = seed_project(&app.pool, "fixture", "Fixture", author).await;
        add_membership(&app.pool, project, author, "member", author).await;
        let mut headers = login(&app, EMAIL).await.mutation_headers();
        headers.insert("idempotency-key", KEY.parse().unwrap());
        Self {
            app,
            project,
            headers,
        }
    }

    async fn post(&self, path: &str, body: &Value) -> TestResponse {
        send_json(
            &self.app,
            Method::POST,
            &format!("/api/v1/projects/{}/{path}", self.project),
            self.headers.clone(),
            Some(body),
        )
        .await
    }

    async fn counts(&self) -> (i64, i64, i64, i64) {
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM visual_idempotency_keys), (SELECT count(*) FROM tasks),
             (SELECT count(*) FROM artifacts), (SELECT count(*) FROM worker_commands)",
        )
        .fetch_one(&self.app.pool)
        .await
        .unwrap()
    }
}

fn intake() -> Value {
    json!({
        "message": "   Discreet release\nPrivate details here.  ",
        "acceptance_criteria": "  Confidential goal  ",
        "attachments": [{"filename":"sensitive-sheet.txt","data_base64":"cHJpdmF0ZSBmaWxl"}]
    })
}

#[tokio::test]
async fn unicode_backlog_can_be_saved_edited_and_checked_without_truncating_the_receipt() {
    let Some(db) = migrated_test_db_or_skip("p603_unicode").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let body = json!({
        "title":"Check receipts",
        "description":"🧾".repeat(7985),
        "acceptance_criteria":"🧾".repeat(16_000),
        "role_key":"orchestrator"
    });
    let first = f.post("tasks", &body).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    for field in ["title", "description", "acceptance_criteria"] {
        assert_eq!(first.body[field], body[field]);
    }
    let id: Uuid = serde_json::from_value(first.body["id"].clone()).unwrap();
    let path = format!("/api/v1/tasks/{id}");
    let edit = json!({
        "expected_revision":first.body["revision"],
        "description":"📝".repeat(16_000),
        "acceptance_criteria":"✅".repeat(16_000),
        "retry_guidance":"🔍".repeat(16_000)
    });
    let updated = send_json(&f.app, Method::PATCH, &path, f.headers.clone(), Some(&edit)).await;
    assert_eq!(updated.status, StatusCode::OK, "{}", updated.text);
    let saved: (String, String, String) = sqlx::query_as(
        "SELECT description, acceptance_criteria, retry_guidance FROM tasks WHERE id=$1",
    )
    .bind(id)
    .fetch_one(&f.app.pool)
    .await
    .unwrap();
    assert_eq!(saved.0, edit["description"]);
    assert_eq!(saved.1, edit["acceptance_criteria"]);
    assert_eq!(saved.2, edit["retry_guidance"]);
    let replay = f.post("tasks/replay", &body).await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.text, first.text);
    assert_eq!(replay.header("etag"), first.header("etag"));
    let bytes: i32 =
        sqlx::query_scalar("SELECT octet_length(response_body::text) FROM visual_idempotency_keys")
            .fetch_one(&f.app.pool)
            .await
            .unwrap();
    assert!(bytes < 4096, "receipt unnecessarily grew to {bytes} bytes");
    let huge = json!({"title":"oversized", "description":"x".repeat(640 * 1024)});
    for rejected in [
        f.post("tasks", &huge).await,
        f.post("tasks/replay", &huge).await,
        send_json(&f.app, Method::PATCH, &path, f.headers.clone(), Some(&huge)).await,
    ] {
        rejected.assert_error(StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large");
        assert_eq!(rejected.body["error"]["details"]["max_bytes"], 640 * 1024);
    }
    assert_eq!(f.counts().await, (1, 1, 0, 0));
}

#[tokio::test]
async fn receipt_contains_no_key_text_or_attachment_and_rehydrates_exact_response() {
    let Some(db) = migrated_test_db_or_skip("p603_minimal").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    for (route, body, status) in [
        ("intake", intake(), StatusCode::CREATED),
        (
            "tasks",
            json!({
                "title": "   Discreet release  ",
                "description":"  Private details here.  ",
                "acceptance_criteria":"  Confidential goal  ",
                "retry_guidance":"Only visible to the team"
            }),
            StatusCode::OK,
        ),
    ] {
        let response = f.post(route, &body).await;
        assert_eq!(response.status, status, "{}", response.text);
        let stored: Vec<String> =
            sqlx::query_scalar("SELECT to_jsonb(k)::text FROM visual_idempotency_keys k")
                .fetch_all(&f.app.pool)
                .await
                .unwrap();
        assert_eq!(stored.len(), if route == "intake" { 1 } else { 2 });
        for field in [
            KEY,
            "Discreet release",
            "Private details",
            "Confidential goal",
            "Only visible to the team",
            "sensitive-sheet.txt",
            "cHJpdmF0ZSBmaWxl",
            "private file",
        ] {
            assert!(
                stored.iter().all(|row| !row.contains(field)),
                "saved {field}"
            );
        }
        let replay =
            with_one_connection(&f.app.pool, f.post(&format!("{route}/replay"), &body)).await;
        assert_eq!(replay.status, status, "{}", replay.text);
        assert_eq!(replay.text, response.text);
        assert_eq!(replay.header("etag"), response.header("etag"));
        assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    }
    assert_eq!(f.counts().await, (2, 2, 1, 1));
}

#[tokio::test]
async fn ambiguous_and_invalid_headers_cannot_claim_a_key() {
    let Some(db) = migrated_test_db_or_skip("p603_bad_keys").await else {
        return;
    };
    let mut f = Fixture::new(&db).await;
    let valid = f.headers.clone();
    for bad in [
        String::new(),
        " ".into(),
        "x".repeat(201),
        "one,two".into(),
        "a b".into(),
    ] {
        f.headers.insert("idempotency-key", bad.parse().unwrap());
        f.post("intake", &intake())
            .await
            .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
    f.headers = valid;
    f.headers.append("idempotency-key", KEY.parse().unwrap());
    f.post("tasks", &json!({"title":"duplicate header"}))
        .await
        .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(f.counts().await, (0, 0, 0, 0));
}

#[tokio::test]
async fn failure_to_save_a_receipt_rolls_back_the_whole_intake_and_allows_correction() {
    let Some(db) = migrated_test_db_or_skip("p603_rollback").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    sqlx::raw_sql(
        "CREATE FUNCTION skip_completion() RETURNS trigger LANGUAGE plpgsql AS
            $$ BEGIN RETURN NULL; END $$;
         CREATE TRIGGER skip_completion BEFORE UPDATE ON visual_idempotency_keys
            FOR EACH ROW EXECUTE FUNCTION skip_completion()",
    )
    .execute(&f.app.pool)
    .await
    .unwrap();
    let result = f.post("intake", &intake()).await;
    assert_eq!(
        result.status,
        StatusCode::INTERNAL_SERVER_ERROR,
        "{}",
        result.text
    );
    assert_eq!(f.counts().await, (0, 0, 0, 0));
    let store = f.app.state.artifact_store();
    assert_eq!(store.count_temp_files().unwrap(), 0);
    assert_eq!(store.scan_stored_blobs().unwrap().len(), 0);
    sqlx::query("DROP TRIGGER skip_completion ON visual_idempotency_keys")
        .execute(&f.app.pool)
        .await
        .unwrap();
    f.post("intake/replay", &intake())
        .await
        .assert_error(StatusCode::NOT_FOUND, "not_found");
    assert_eq!(
        f.post("intake", &intake()).await.status,
        StatusCode::CREATED
    );
    assert_eq!(f.counts().await, (1, 1, 1, 1));
}

#[tokio::test]
async fn deleted_task_or_original_link_and_corrupt_receipt_never_produce_a_fresh_task() {
    let Some(db) = migrated_test_db_or_skip("p603_links").await else {
        return;
    };
    let mut f = Fixture::new(&db).await;
    let parent = f.post("tasks", &json!({"title":"Parent"})).await;
    let parent: Uuid = serde_json::from_value(parent.body["id"].clone()).unwrap();
    f.headers
        .insert("idempotency-key", "second".parse().unwrap());
    let dependency = f.post("tasks", &json!({"title":"Dependency"})).await;
    let dependency: Uuid = serde_json::from_value(dependency.body["id"].clone()).unwrap();
    f.headers
        .insert("idempotency-key", "third".parse().unwrap());
    let body = json!({"title":"Child","parent_id":parent,"depends_on_task_ids":[dependency]});
    let child = f.post("tasks", &body).await;
    let id: Uuid = serde_json::from_value(child.body["id"].clone()).unwrap();
    assert_eq!(f.post("tasks/replay", &body).await.text, child.text);
    for target in [dependency, parent, id] {
        sqlx::query("UPDATE tasks SET deleted_at=now() WHERE id=$1")
            .bind(target)
            .execute(&f.app.pool)
            .await
            .unwrap();
        for path in ["tasks", "tasks/replay"] {
            let result = f.post(path, &body).await;
            assert_eq!(result.status, StatusCode::NOT_FOUND, "{}", result.text);
            assert!(!result.text.contains("Child"));
        }
        sqlx::query("UPDATE tasks SET deleted_at=NULL WHERE id=$1")
            .bind(target)
            .execute(&f.app.pool)
            .await
            .unwrap();
    }
    sqlx::query("UPDATE visual_idempotency_keys SET response_body='{}'")
        .execute(&f.app.pool)
        .await
        .unwrap();
    for path in ["tasks", "tasks/replay"] {
        let result = f.post(path, &body).await;
        assert_eq!(result.status, StatusCode::CONFLICT, "{}", result.text);
        assert!(!result.text.contains("Child"));
    }
    assert_eq!(f.counts().await, (3, 3, 0, 0));
}

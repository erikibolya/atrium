//! Submission expiry, bounded collection and replay of the original task snapshot.
mod p7_03_support;
mod support;

use atrium_contracts::tasks::TaskView;
use atrium_server::artifacts::{sha256_hex, storage_key_for};
use axum::http::{HeaderMap, Method, StatusCode};
use p7_03_support::{
    TestApp, TestResponse, add_membership, dt, login, seed_account, seed_project, send_json,
};
use serde_json::{Value, json};
use support::db::{TestDatabase, migrated_test_db_or_skip};
use time::Duration;
use uuid::Uuid;

const EMAIL: &str = "author@example.test";
const START: &str = "2026-12-10T12:00:00.000Z";
const REPLAY: &str = "x-atrium-idempotent-replay";

struct Fixture {
    app: TestApp,
    project: Uuid,
    headers: HeaderMap,
}

impl Fixture {
    async fn new(db: &TestDatabase) -> Self {
        let app = TestApp::new(db, dt(START));
        let author = seed_account(&app.pool, EMAIL, "member").await;
        let project = seed_project(&app.pool, "fixture", "Fixture", author).await;
        add_membership(&app.pool, project, author, "manager", author).await;
        let headers = login(&app, EMAIL).await.mutation_headers();
        Self {
            app,
            project,
            headers,
        }
    }

    async fn post(&self, path: &str, key: &str, body: &Value) -> TestResponse {
        let mut headers = self.headers.clone();
        headers.insert("idempotency-key", key.parse().unwrap());
        send_json(
            &self.app,
            Method::POST,
            &format!("/api/v1/projects/{}/{path}", self.project),
            headers,
            Some(body),
        )
        .await
    }

    async fn create(&self, key: &str) -> String {
        let response = self.post("tasks", key, &json!({"title":key})).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(response.header(REPLAY), None);
        response.body["id"].as_str().unwrap().to_owned()
    }

    async fn remaining(&self) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT response_body #>> '{task,id}' FROM visual_idempotency_keys
             WHERE route LIKE 'submission:%' ORDER BY created_at",
        )
        .fetch_all(&self.app.pool)
        .await
        .unwrap()
    }
}

#[tokio::test]
async fn replay_does_not_extend_the_exact_24_hour_window() {
    let Some(db) = migrated_test_db_or_skip("p603_boundary").await else {
        return;
    };
    let mut f = Fixture::new(&db).await;
    let first = f.create("boundary").await;
    let deadline = dt(START) + Duration::hours(24);
    f.app.set_now(deadline - Duration::milliseconds(1));
    f.headers = login(&f.app, EMAIL).await.mutation_headers();
    let body = json!({"title":"boundary"});
    let replay = f.post("tasks/replay", "boundary", &body).await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.header(REPLAY), Some("true"));
    assert_eq!(replay.body["id"], first);

    f.app.set_now(deadline);
    f.post("tasks/replay", "boundary", &body)
        .await
        .assert_error(StatusCode::NOT_FOUND, "not_found");
    let replacement = f.create("boundary").await;
    assert_ne!(replacement, first);
    assert_eq!(f.remaining().await, [replacement]);
    let tasks: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks")
        .fetch_one(&f.app.pool)
        .await
        .unwrap();
    assert_eq!(tasks, 2);
}

#[tokio::test]
async fn collection_skips_locked_rows_and_only_removes_32_expired_submissions() {
    let Some(db) = migrated_test_db_or_skip("p603_collect").await else {
        return;
    };
    let mut f = Fixture::new(&db).await;
    let pool = &f.app.pool;
    // Older rows in the shared cache must survive even a partially filled batch.
    for route in ["capture:upload", "studio:review"] {
        f.create(route).await;
        sqlx::query("UPDATE visual_idempotency_keys SET route=$1 WHERE route LIKE 'submission:%'")
            .bind(route)
            .execute(pool)
            .await
            .unwrap();
    }
    let mut ids = Vec::new();
    for i in 0..35 {
        f.app.set_now(dt(START) + Duration::seconds(i));
        ids.push(f.create(&format!("submission-{i}")).await);
    }
    // 0..=33 expire; 34 is still live. Hold the oldest until the first save returns.
    let now = dt(START) + Duration::hours(24) + Duration::seconds(33);
    f.app.set_now(now);
    f.headers = login(&f.app, EMAIL).await.mutation_headers();
    let mut lock = pool.begin().await.unwrap();
    sqlx::query(
        "SELECT 1 FROM visual_idempotency_keys WHERE response_body #>> '{task,id}'=$1 FOR UPDATE",
    )
    .bind(&ids[0])
    .fetch_one(lock.as_mut())
    .await
    .unwrap();
    let fresh = tokio::time::timeout(std::time::Duration::from_secs(10), f.create("fresh"))
        .await
        .expect("collection waited for the locked receipt");
    assert_eq!(
        f.remaining().await,
        [&ids[0], &ids[33], &ids[34], &fresh].map(String::as_str)
    );
    lock.rollback().await.unwrap();

    f.app.set_now(now + Duration::milliseconds(1));
    let next = f.create("next").await;
    assert_eq!(
        f.remaining().await,
        [&ids[34], &fresh, &next].map(String::as_str)
    );
    let other: Vec<String> = sqlx::query_scalar(
        "SELECT route FROM visual_idempotency_keys WHERE route NOT LIKE 'submission:%' ORDER BY route",
    ).fetch_all(pool).await.unwrap();
    assert_eq!(other, ["capture:upload", "studio:review"]);
}

#[tokio::test]
async fn valid_task_fields_with_a_stale_response_hash_fail_closed() {
    let Some(db) = migrated_test_db_or_skip("p603_digest").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let id = f.create("original").await;
    let body = json!({"title":"original"});
    let original: Value = sqlx::query_scalar("SELECT response_body FROM visual_idempotency_keys")
        .fetch_one(&f.app.pool)
        .await
        .unwrap();
    assert!(original["response_hash"].is_string());
    for (field, value) in [
        (
            "revision",
            json!(original["task"]["revision"].as_u64().unwrap() + 1),
        ),
        ("updated_at", json!("2026-12-10T12:00:01.000Z")),
    ] {
        let mut changed = original.clone();
        assert_ne!(changed["task"][field], value);
        changed["task"][field] = value;
        serde_json::from_value::<TaskView>(changed["task"].clone()).unwrap();
        sqlx::query("UPDATE visual_idempotency_keys SET response_body=$1")
            .bind(changed)
            .execute(&f.app.pool)
            .await
            .unwrap();
        for path in ["tasks/replay", "tasks"] {
            let result = f.post(path, "original", &body).await;
            assert_eq!(
                result.status,
                StatusCode::CONFLICT,
                "{field}: {}",
                result.text
            );
            assert_eq!(result.header(REPLAY), None);
        }
    }
    assert_eq!(f.remaining().await, [id]);
}

#[tokio::test]
async fn replay_returns_original_json_and_etag_after_task_patch() {
    let Some(db) = migrated_test_db_or_skip("p603_snapshot").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let message = format!("  \n  {}  \nSecond line\nThird line  ", "ž".repeat(165));
    for (route, status, body) in [
        (
            "tasks",
            StatusCode::OK,
            json!({"title":"Original","description":"First draft",
            "retry_guidance":"Retry once","acceptance_criteria":"Original criteria"}),
        ),
        (
            "intake",
            StatusCode::CREATED,
            json!({"message":message,"acceptance_criteria":"Initial goal",
            "attachments":[{"filename":"one.txt","data_base64":"b25l"}]}),
        ),
    ] {
        let original = f.post(route, "edit", &body).await;
        assert_eq!(original.status, status, "{}", original.text);
        let task = if route == "intake" {
            let task = &original.body["task"];
            assert_eq!(task["title"], format!("{}…", "ž".repeat(157)));
            assert_eq!(task["description"], message.trim());
            task
        } else {
            &original.body
        };
        let path = format!("/api/v1/tasks/{}", task["id"].as_str().unwrap());
        let mut headers = f.headers.clone();
        headers.insert("if-match", original.headers["etag"].clone());
        let changes = json!({"title":"Edited","description":"Second draft",
            "retry_guidance":"Stop on failure","acceptance_criteria":"Edited criteria"});
        f.app
            .set_now(dt(START) + Duration::minutes(if route == "tasks" { 1 } else { 2 }));
        let edited = send_json(&f.app, Method::PATCH, &path, headers, Some(&changes)).await;
        assert_eq!(edited.status, StatusCode::OK, "{}", edited.text);
        for (field, value) in changes.as_object().unwrap() {
            assert_eq!(&edited.body[field], value);
        }
        assert_ne!(edited.body["updated_at"], task["updated_at"]);
        assert_ne!(edited.headers["etag"], original.headers["etag"]);

        let replay = f.post(&format!("{route}/replay"), "edit", &body).await;
        assert_eq!(replay.status, status, "{}", replay.text);
        assert_eq!(replay.header(REPLAY), Some("true"));
        assert_eq!(replay.text, original.text);
        assert_eq!(replay.headers["etag"], original.headers["etag"]);
        let current = send_json(&f.app, Method::GET, &path, f.headers.clone(), None).await;
        assert_eq!(current.status, StatusCode::OK, "{}", current.text);
        assert_eq!(current.headers["etag"], edited.headers["etag"]);
        // GET also resolves display names absent from the PATCH response.
        for (field, value) in edited.body.as_object().unwrap() {
            assert_eq!(current.body.get(field), Some(value), "{field}");
        }
    }
}

#[tokio::test]
async fn failed_blob_publication_rolls_back_completed_receipt_and_first_file() {
    let Some(db) = migrated_test_db_or_skip("p603_publish").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    // Sequence increments survive rollback, proving that completion ran before the IO error.
    sqlx::raw_sql(
        "CREATE SEQUENCE completions;
         CREATE FUNCTION count_completion() RETURNS trigger LANGUAGE plpgsql AS
            $$ BEGIN PERFORM nextval('completions'); RETURN NEW; END $$;
         CREATE TRIGGER count_completion AFTER UPDATE ON visual_idempotency_keys
            FOR EACH ROW WHEN (NEW.response_body IS NOT NULL) EXECUTE FUNCTION count_completion()",
    )
    .execute(&f.app.pool)
    .await
    .unwrap();
    let body = json!({"message":"Publication failure","attachments":[
        {"filename":"one.txt","data_base64":"b25l"},{"filename":"two.txt","data_base64":"dHdv"}
    ]});
    let obstruction = f
        .app
        .artifact_root
        .join(storage_key_for(&sha256_hex(b"two")));
    std::fs::create_dir_all(&obstruction).unwrap();
    let failed = f.post("intake", "publish", &body).await;
    assert!(failed.status.is_server_error(), "{}", failed.text);
    let state: (bool, i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT is_called, (SELECT count(*) FROM visual_idempotency_keys),
         (SELECT count(*) FROM tasks), (SELECT count(*) FROM artifacts),
         (SELECT count(*) FROM worker_commands), (SELECT count(*) FROM budget_reservations)
         FROM completions",
    )
    .fetch_one(&f.app.pool)
    .await
    .unwrap();
    assert_eq!(state, (true, 0, 0, 0, 0, 0));
    std::fs::remove_dir(obstruction).unwrap();
    let store = f.app.state.artifact_store();
    assert_eq!(store.count_temp_files().unwrap(), 0);
    assert_eq!(store.scan_stored_blobs().unwrap().len(), 0);
    f.post("intake/replay", "publish", &body)
        .await
        .assert_error(StatusCode::NOT_FOUND, "not_found");
    let retry = f.post("intake", "publish", &body).await;
    assert_eq!(retry.status, StatusCode::CREATED, "{}", retry.text);
    assert_eq!(retry.header(REPLAY), None);
    assert_eq!(store.scan_stored_blobs().unwrap().len(), 2);
}

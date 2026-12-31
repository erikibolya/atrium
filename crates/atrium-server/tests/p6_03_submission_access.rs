//! Submission receipts must respect current access on both retry and lookup.
mod p2_07_support;
mod support;

use axum::http::{HeaderMap, Method, StatusCode};
use p2_07_support::{
    TestApp, TestResponse, add_membership, bearer_headers, create_pat, login, seed_account,
    seed_project, send_json,
};
use serde_json::{Value, json};
use support::db::{TestDatabase, migrated_test_db_or_skip};
use uuid::Uuid;

const EMAIL: &str = "author@example.test";
const SCOPES: &[&str] = &["task:write", "task:queue"];
const REPLAY: &str = "x-atrium-idempotent-replay";
const PRIVATE: &str = "Private launch checklist";
const FILE: &str = "confidential.txt";
const UNAVAILABLE: &[StatusCode] = &[StatusCode::NOT_FOUND, StatusCode::CONFLICT];

struct Fixture {
    app: TestApp,
    project: Uuid,
    author: Uuid,
    team: Uuid,
    other: Uuid,
}

impl Fixture {
    async fn new(db: &TestDatabase) -> Self {
        let app = TestApp::new(db, 1024 * 1024);
        let pool = &app.pool;
        let author = seed_account(pool, EMAIL, "member").await;
        let project = seed_project(pool, "receipts", author).await;
        add_membership(pool, project, author, "member", author).await;
        let team = sqlx::query_scalar("SELECT id FROM teams WHERE project_id=$1 AND is_default")
            .bind(project)
            .fetch_one(pool)
            .await
            .unwrap();
        let other = Uuid::now_v7();
        sqlx::query("INSERT INTO teams(id,project_id,name,slug) VALUES($1,$2,'Other','other')")
            .bind(other)
            .bind(project)
            .execute(pool)
            .await
            .unwrap();
        Self {
            app,
            project,
            author,
            team,
            other,
        }
    }

    async fn pat(&self, read_only: bool) -> (HeaderMap, Uuid) {
        let pool = &self.app.pool;
        let name = Uuid::now_v7().to_string();
        let token = create_pat(pool, self.author, &[self.project], SCOPES, read_only, &name).await;
        let id = sqlx::query_scalar(
            "INSERT INTO personal_access_token_teams(token_id,team_id)
             SELECT id,$1 FROM personal_access_tokens WHERE account_id=$2 AND name=$3
             RETURNING token_id",
        )
        .bind(self.team)
        .bind(self.author)
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap();
        (bearer_headers(&token), id)
    }

    // Include all projects so a lookup in a different project cannot enqueue there either.
    async fn work(&self) -> Value {
        let mut state: Value = sqlx::query_scalar(
            "SELECT jsonb_build_object(
                'tasks',(SELECT jsonb_agg(t ORDER BY id) FROM tasks t),
                'artifacts',(SELECT jsonb_agg(a ORDER BY id) FROM artifacts a),
                'commands',(SELECT jsonb_agg(c ORDER BY id) FROM worker_commands c),
                'reservations',(SELECT count(*) FROM budget_reservations),
                'waits',(SELECT count(*) FROM budget_waits),
                'events',(SELECT count(*) FROM events WHERE task_id IS NOT NULL))",
        )
        .fetch_one(&self.app.pool)
        .await
        .unwrap();
        let store = self.app.state.artifact_store();
        state["files"] = json!(store.scan_stored_blobs().unwrap().len());
        assert_eq!(store.count_temp_files().unwrap(), 0);
        state
    }

    async fn submit(&self, route: &'static str, headers: &HeaderMap) -> Submission {
        let mut body = match route {
            "tasks" => json!({"title": PRIVATE}),
            "intake" => json!({"message": PRIVATE, "attachments":[
                {"filename":"first.txt","data_base64":"b25l"},
                {"filename":FILE,"data_base64":"dHdv"}
            ]}),
            _ => unreachable!(),
        };
        // Team-scoped PATs require an explicit team. Keep session requests valid
        // unchanged in the second project, where the default team differs.
        if headers.contains_key("authorization") {
            body["team_id"] = json!(self.team);
        }
        let key = Uuid::now_v7();
        let original = post(&self.app, self.project, route, "", headers, key, &body).await;
        let (expected, task) = if route == "tasks" {
            (StatusCode::OK, &original.body)
        } else {
            (StatusCode::CREATED, &original.body["task"])
        };
        assert_eq!(original.status, expected, "{}", original.text);
        assert_eq!(task["team_id"], json!(self.team));
        let id = serde_json::from_value(task["id"].clone()).unwrap();
        Submission {
            route,
            key,
            body,
            original,
            id,
        }
    }
}

async fn post(
    app: &TestApp,
    project: Uuid,
    route: &str,
    suffix: &str,
    headers: &HeaderMap,
    key: Uuid,
    body: &Value,
) -> TestResponse {
    let mut headers = headers.clone();
    headers.insert("idempotency-key", key.to_string().parse().unwrap());
    send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/{route}{suffix}"),
        headers,
        Some(body),
    )
    .await
}

struct Submission {
    route: &'static str,
    key: Uuid,
    body: Value,
    original: TestResponse,
    id: Uuid,
}

impl Submission {
    async fn retry(
        &self,
        f: &Fixture,
        project: Uuid,
        headers: &HeaderMap,
        suffix: &str,
    ) -> TestResponse {
        let before = f.work().await;
        let result = post(
            &f.app, project, self.route, suffix, headers, self.key, &self.body,
        )
        .await;
        let after = f.work().await;
        for (field, value) in before.as_object().unwrap() {
            assert!(
                after[field] == *value,
                "{}{suffix} changed {field} ({})",
                self.route,
                result.status
            );
        }
        result
    }

    fn assert_private(&self, result: &TestResponse, allowed: &[StatusCode]) {
        assert!(
            allowed.contains(&result.status),
            "{}: {} {}",
            self.route,
            result.status,
            result.text
        );
        assert!(result.header(REPLAY).is_none());
        assert!(result.header("etag").is_none());
        for secret in [PRIVATE, FILE, &self.id.to_string()] {
            assert!(!result.text.contains(secret), "{}", result.text);
        }
        if let Some(files) = self.original.body["artifacts"].as_array() {
            for file in files {
                assert!(!result.text.contains(file["id"].as_str().unwrap()));
            }
        }
    }

    async fn denied(&self, f: &Fixture, headers: &HeaderMap, allowed: &[StatusCode]) {
        for suffix in ["", "/replay"] {
            let result = self.retry(f, f.project, headers, suffix).await;
            self.assert_private(&result, allowed);
        }
    }

    async fn confirmed(&self, f: &Fixture, headers: &HeaderMap) {
        let etag = self.original.header("etag").expect("submission ETag");
        for suffix in ["", "/replay"] {
            let result = self.retry(f, f.project, headers, suffix).await;
            assert_eq!(result.status, self.original.status, "{}", result.text);
            assert_eq!(result.header(REPLAY), Some("true"));
            assert_eq!(result.header("etag"), Some(etag));
            assert_eq!(result.body, self.original.body);
        }
    }
}

#[tokio::test]
async fn session_requires_csrf_and_current_project_membership() {
    let Some(db) = migrated_test_db_or_skip("p603_session").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let session = login(&f.app, EMAIL).await;
    let headers = session.mutation_headers();
    let submissions = [
        f.submit("tasks", &headers).await,
        f.submit("intake", &headers).await,
    ];
    for submission in &submissions {
        for suffix in ["", "/replay"] {
            let result = submission
                .retry(&f, f.project, &session.read_headers(), suffix)
                .await;
            result.assert_error(StatusCode::FORBIDDEN, "csrf_failed");
            submission.assert_private(&result, &[StatusCode::FORBIDDEN]);
        }
    }
    sqlx::query(
        "DELETE FROM project_memberships WHERE project_id=$1 AND account_id=$2 RETURNING role",
    )
    .bind(f.project)
    .bind(f.author)
    .fetch_one(&f.app.pool)
    .await
    .unwrap();
    for submission in &submissions {
        submission
            .denied(&f, &headers, &[StatusCode::NOT_FOUND])
            .await;
    }
}

#[tokio::test]
async fn lookup_by_another_author_or_in_another_writable_project_cannot_create_work() {
    let Some(db) = migrated_test_db_or_skip("p603_lookup").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let pool = &f.app.pool;
    let peer = seed_account(pool, "peer@example.test", "member").await;
    add_membership(pool, f.project, peer, "member", f.author).await;
    let second = seed_project(pool, "second", f.author).await;
    add_membership(pool, second, f.author, "member", f.author).await;
    let author = login(&f.app, EMAIL).await.mutation_headers();
    let colleague = login(&f.app, "peer@example.test").await.mutation_headers();
    for route in ["tasks", "intake"] {
        let submission = f.submit(route, &author).await;
        for (project, headers) in [(f.project, &colleague), (second, &author)] {
            let result = submission.retry(&f, project, headers, "/replay").await;
            submission.assert_private(&result, UNAVAILABLE);
        }
        submission.confirmed(&f, &author).await;
    }
}

#[tokio::test]
async fn read_only_changed_team_and_revoked_token_cannot_recover_receipts() {
    let Some(db) = migrated_test_db_or_skip("p603_grants").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let (writer, token) = f.pat(false).await;
    let (reader, _) = f.pat(true).await;
    let submissions = [
        f.submit("tasks", &writer).await,
        f.submit("intake", &writer).await,
    ];
    for submission in &submissions {
        submission
            .denied(&f, &reader, &[StatusCode::FORBIDDEN])
            .await;
    }
    sqlx::query(
        "UPDATE personal_access_token_teams SET team_id=$2 WHERE token_id=$1 RETURNING team_id",
    )
    .bind(token)
    .bind(f.other)
    .fetch_one(&f.app.pool)
    .await
    .unwrap();
    for submission in &submissions {
        submission
            .denied(&f, &writer, &[StatusCode::NOT_FOUND])
            .await;
    }
    sqlx::query("UPDATE personal_access_tokens SET revoked_at=now() WHERE id=$1 RETURNING id")
        .bind(token)
        .fetch_one(&f.app.pool)
        .await
        .unwrap();
    for submission in &submissions {
        submission
            .denied(&f, &writer, &[StatusCode::UNAUTHORIZED])
            .await;
    }
}

#[tokio::test]
async fn task_moved_out_of_granted_team_is_hidden_even_with_original_default_team() {
    let Some(db) = migrated_test_db_or_skip("p603_moved").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let (writer, _) = f.pat(false).await;
    for route in ["tasks", "intake"] {
        let submission = f.submit(route, &writer).await;
        sqlx::query("UPDATE tasks SET team_id=$2 WHERE id=$1 RETURNING id")
            .bind(submission.id)
            .bind(f.other)
            .fetch_one(&f.app.pool)
            .await
            .unwrap();
        submission.denied(&f, &writer, UNAVAILABLE).await;
    }
}

#[tokio::test]
async fn write_only_pat_recovers_held_intake_after_approval_until_queue_scope_is_lost() {
    let Some(db) = migrated_test_db_or_skip("p603_held").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let owner = seed_account(&f.app.pool, "owner@example.test", "owner").await;
    sqlx::query(
        "UPDATE project_memberships SET task_approver_id=$2 WHERE project_id=$1 RETURNING role",
    )
    .bind(f.project)
    .bind(owner)
    .fetch_one(&f.app.pool)
    .await
    .unwrap();
    let (writer, token) = f.pat(false).await;
    let held = f.submit("intake", &writer).await;
    assert_eq!(
        held.original.body["task"]["pending_approver_id"],
        json!(owner)
    );
    assert_eq!(held.original.body["task"]["status"], "backlog");
    held.confirmed(&f, &writer).await;
    let queued = send_json(
        &f.app,
        Method::POST,
        &format!("/api/v1/tasks/{}/queue", held.id),
        login(&f.app, "owner@example.test").await.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(queued.status, StatusCode::OK, "{}", queued.text);
    assert_eq!(queued.body["task"]["status"], "ready");
    assert_ne!(queued.header("etag"), held.original.header("etag"));
    held.confirmed(&f, &writer).await;
    sqlx::query("UPDATE personal_access_tokens SET scopes=array_remove(scopes,'task:queue') WHERE id=$1 RETURNING id")
        .bind(token).fetch_one(&f.app.pool).await.unwrap();
    held.denied(&f, &writer, &[StatusCode::FORBIDDEN]).await;
}

#[tokio::test]
async fn intake_cannot_replay_with_an_expired_deleted_or_missing_second_attachment() {
    let Some(db) = migrated_test_db_or_skip("p603_files").await else {
        return;
    };
    let f = Fixture::new(&db).await;
    let headers = login(&f.app, EMAIL).await.mutation_headers();
    let submission = f.submit("intake", &headers).await;
    let files = submission.original.body["artifacts"].as_array().unwrap();
    assert_eq!(files.len(), 2);
    let id: Uuid = serde_json::from_value(files[1]["id"].clone()).unwrap();
    for change in [
        "UPDATE artifacts SET retention_until=now()-interval '1 minute' WHERE id=$1 RETURNING id",
        "UPDATE artifacts SET retention_until=NULL,deleted_at=now() WHERE id=$1 RETURNING id",
    ] {
        sqlx::query(change)
            .bind(id)
            .fetch_one(&f.app.pool)
            .await
            .unwrap();
        submission.denied(&f, &headers, UNAVAILABLE).await;
    }
    sqlx::query("UPDATE artifacts SET deleted_at=NULL WHERE id=$1 RETURNING id")
        .bind(id)
        .fetch_one(&f.app.pool)
        .await
        .unwrap();
    let restore = f.app.lose_blob(id).await;
    submission.denied(&f, &headers, UNAVAILABLE).await;
    restore();
    submission.confirmed(&f, &headers).await;
}

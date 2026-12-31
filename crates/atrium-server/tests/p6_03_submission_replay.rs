//! Submission receipts are scoped to the author, project and operation.
mod p7_03_support;
mod support;

use axum::http::{HeaderMap, Method, StatusCode};
use p7_03_support::{
    TestApp, TestResponse, add_membership, dt, login, seed_account, seed_project, send_json,
};
use serde_json::{Value, json};
use support::db::{TestDatabase, migrated_test_db_or_skip};
use uuid::Uuid;

const KEY: &str = "composer-63b2cfe7-6631-48fe-b104-37ebe4919434";
const REPLAY: &str = "x-atrium-idempotent-replay";
const AUTHOR: &str = "author@example.test";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Route {
    Tasks,
    Intake,
}

use Route::{Intake, Tasks};

impl Route {
    fn body(self) -> Value {
        match self {
            Tasks => json!({"title":"Release checklist","role_key":"programmer"}),
            Intake => json!({
                "message":"Release checklist","role_key":"orchestrator",
                "attachments":[
                    {"filename":"one.txt","data_base64":"b25l"},
                    {"filename":"two.txt","data_base64":"dHdv"}
                ]
            }),
        }
    }

    fn task(self, response: &TestResponse) -> &Value {
        let (status, task) = match self {
            Tasks => (StatusCode::OK, &response.body),
            Intake => (StatusCode::CREATED, &response.body["task"]),
        };
        assert_eq!(response.status, status, "{}", response.text);
        assert!(task["id"].is_string());
        let revision = task["revision"].as_u64().unwrap();
        assert_eq!(response.headers["etag"], format!("W/\"{revision}\""));
        task
    }

    fn assert_replay(self, original: &TestResponse, repeated: &TestResponse) {
        self.task(original);
        self.task(repeated);
        assert_eq!(repeated.body, original.body);
        assert_eq!(original.header(REPLAY), None);
        assert_eq!(repeated.header(REPLAY), Some("true"));
    }
}

struct Composer {
    app: TestApp,
    project: Uuid,
    author: Uuid,
    headers: HeaderMap,
}

impl Composer {
    async fn new(db: &TestDatabase) -> Self {
        let app = TestApp::new(db, dt("2026-12-16T12:00:00.000Z"));
        let author = seed_account(&app.pool, AUTHOR, "member").await;
        let project = seed_project(&app.pool, "release", "Release", author).await;
        add_membership(&app.pool, project, author, "manager", author).await;
        let headers = login(&app, AUTHOR).await.mutation_headers();
        Self {
            app,
            project,
            author,
            headers,
        }
    }

    async fn post(
        &self,
        route: Route,
        lookup: bool,
        key: Option<&str>,
        body: &Value,
    ) -> TestResponse {
        let mut headers = self.headers.clone();
        if let Some(key) = key {
            headers.insert("idempotency-key", key.parse().unwrap());
        }
        let path = match route {
            Tasks => "tasks",
            Intake => "intake",
        };
        let suffix = if lookup { "/replay" } else { "" };
        send_json(
            &self.app,
            Method::POST,
            &format!("/api/v1/projects/{}/{path}{suffix}", self.project),
            headers,
            Some(body),
        )
        .await
    }

    async fn submit(&self, route: Route) -> TestResponse {
        self.post(route, false, Some(KEY), &route.body()).await
    }

    async fn state(&self) -> Value {
        let mut state: Value = sqlx::query_scalar(
            "SELECT jsonb_build_object(
                'tasks',(SELECT jsonb_agg(to_jsonb(t) ORDER BY id) FROM tasks t WHERE project_id=$1),
                'files',(SELECT jsonb_agg(to_jsonb(a) ORDER BY filename) FROM artifacts a WHERE project_id=$1),
                'commands',(SELECT count(*) FROM worker_commands WHERE project_id=$1),
                'reservations',(SELECT count(*) FROM budget_reservations WHERE project_id=$1),
                'events',(SELECT count(*) FROM events WHERE project_id=$1),
                'created',(SELECT count(*) FROM events WHERE project_id=$1 AND type='task.created'),
                'audit',(SELECT count(*) FROM audit_events WHERE project_id=$1),
                'logged',(SELECT count(*) FROM audit_events WHERE project_id=$1 AND action='task.created'))",
        ).bind(self.project).fetch_one(&self.app.pool).await.unwrap();
        let store = self.app.state.artifact_store();
        state["blobs"] = json!(store.scan_stored_blobs().unwrap().len());
        assert_eq!(store.count_temp_files().unwrap(), 0);
        state
    }

    async fn assert_single(&self, route: Route, response: &TestResponse) {
        let task = route.task(response);
        let state = self.state().await;
        assert_eq!(state["tasks"].as_array().unwrap().len(), 1);
        let row = &state["tasks"][0];
        for field in ["id", "status", "revision", "role_key", "team_id"] {
            assert_eq!(row[field], task[field], "{field}");
        }
        assert_eq!(row["created_by"], json!(self.author));
        assert_eq!(state["created"], 1);
        assert_eq!(state["logged"], 1);
        let queued = u8::from(route == Intake);
        assert_eq!(state["commands"], queued);
        assert_eq!(state["reservations"], queued);
        assert_eq!(state["blobs"], 2 * queued);
        if route == Tasks {
            assert!(state["files"].is_null());
            return;
        }
        assert_eq!(state["files"].as_array().unwrap().len(), 2);
        assert_eq!(response.body["artifacts"].as_array().unwrap().len(), 2);
        for (index, content) in ["one", "two"].iter().enumerate() {
            let file = &state["files"][index];
            assert_eq!(file["task_id"], task["id"]);
            assert_eq!(file["id"], response.body["artifacts"][index]["id"]);
            let path = self
                .app
                .artifact_root
                .join(file["storage_key"].as_str().unwrap());
            assert_eq!(std::fs::read(path).unwrap(), content.as_bytes());
        }
    }
}

async fn after_change(db: &TestDatabase, route: Route) {
    let mut h = Composer::new(db).await;
    let original = h.submit(route).await;
    h.assert_single(route, &original).await;
    let id = route.task(&original)["id"].as_str().unwrap();
    sqlx::query("UPDATE tasks SET title='Edited', status='blocked', revision=revision+1 WHERE id=$1 RETURNING id")
        .bind(Uuid::parse_str(id).unwrap()).fetch_one(&h.app.pool).await.unwrap();
    h.app.set_now(dt("2026-12-17T11:59:00.000Z"));
    h.headers = login(&h.app, AUTHOR).await.mutation_headers();
    let changed = h.state().await;
    for lookup in [false, true] {
        let repeated = h.post(route, lookup, Some(KEY), &route.body()).await;
        route.assert_replay(&original, &repeated);
        assert_eq!(h.state().await, changed);
    }
    h.app.set_now(dt("2026-12-17T12:01:00.000Z"));
    let expired = h.post(route, true, Some(KEY), &route.body()).await;
    assert_eq!(expired.status, StatusCode::NOT_FOUND, "{}", expired.text);
    assert_eq!(h.state().await, changed);
    let fresh = h.submit(route).await;
    assert_ne!(route.task(&fresh)["id"], id);
    assert_eq!(fresh.header(REPLAY), None);
    assert_eq!(h.state().await["created"], 2);
}

#[tokio::test]
async fn backlog_receipt_survives_edits_and_session_change_until_expiry() {
    if let Some(db) = migrated_test_db_or_skip("receipt_tasks").await {
        after_change(&db, Tasks).await;
    }
}

#[tokio::test]
async fn intake_receipt_survives_edits_and_session_change_until_expiry() {
    if let Some(db) = migrated_test_db_or_skip("receipt_intake").await {
        after_change(&db, Intake).await;
    }
}

async fn race(db: &TestDatabase, route: Route) {
    let h = Composer::new(db).await;
    // Both HTTP requests must be inside PostgreSQL before either can authenticate.
    let mut gate = h.app.pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE sessions IN ACCESS EXCLUSIVE MODE")
        .execute(gate.as_mut())
        .await
        .unwrap();
    let release = async {
        loop {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(DISTINCT pid) FROM pg_locks WHERE NOT granted
                 AND relation='sessions'::regclass AND pg_backend_pid()=ANY(pg_blocking_pids(pid))",
            )
            .fetch_one(gate.as_mut())
            .await
            .unwrap();
            if waiting == 2 {
                break;
            }
            tokio::task::yield_now().await;
        }
        gate.commit().await.unwrap();
    };
    let (a, b, ()) = tokio::time::timeout(std::time::Duration::from_secs(30), async {
        tokio::join!(h.submit(route), h.submit(route), release)
    })
    .await
    .expect("both submissions must overlap and finish");
    let (original, repeated) = if a.header(REPLAY).is_some() {
        (b, a)
    } else {
        (a, b)
    };
    h.assert_single(route, &original).await;
    route.assert_replay(&original, &repeated);
}

#[tokio::test]
async fn concurrent_backlog_creates_publish_once() {
    if let Some(db) = migrated_test_db_or_skip("race_tasks").await {
        race(&db, Tasks).await;
    }
}

#[tokio::test]
async fn concurrent_intakes_publish_files_and_queue_once() {
    if let Some(db) = migrated_test_db_or_skip("race_intake").await {
        race(&db, Intake).await;
    }
}

#[tokio::test]
async fn payload_conflicts_leave_the_original_submission_intact() {
    let Some(db) = migrated_test_db_or_skip("receipt_conflict").await else {
        return;
    };
    let h = Composer::new(&db).await;
    let team = Uuid::now_v7();
    sqlx::query("INSERT INTO teams(id,project_id,name,slug) VALUES($1,$2,'Remote','remote')")
        .bind(team)
        .bind(h.project)
        .execute(&h.app.pool)
        .await
        .unwrap();
    for route in [Tasks, Intake] {
        let original = h.submit(route).await;
        route.task(&original);
        let before = h.state().await;
        let mut role = route.body();
        role["role_key"] = json!(if route == Tasks {
            "orchestrator"
        } else {
            "programmer"
        });
        let mut remote = route.body();
        remote["team_id"] = json!(team);
        let mut variants = vec![role, remote];
        if route == Intake {
            let mut reversed = route.body();
            reversed["attachments"].as_array_mut().unwrap().reverse();
            let mut edited = route.body();
            edited["attachments"][0]["data_base64"] = json!("bmV3");
            variants.extend([reversed, edited]);
        }
        for body in variants {
            for lookup in [false, true] {
                h.post(route, lookup, Some(KEY), &body)
                    .await
                    .assert_error(StatusCode::CONFLICT, "idempotency_conflict");
            }
        }
        route.assert_replay(&original, &h.submit(route).await);
        assert_eq!(h.state().await, before);
    }
}

#[tokio::test]
async fn same_key_is_independent_across_routes_accounts_and_projects() {
    let Some(db) = migrated_test_db_or_skip("receipt_scope").await else {
        return;
    };
    let mut h = Composer::new(&db).await;
    let first = h.submit(Tasks).await;
    let intake = h.submit(Intake).await;
    assert_ne!(Tasks.task(&first)["id"], Intake.task(&intake)["id"]);
    for (route, response) in [(Tasks, &first), (Intake, &intake)] {
        route.assert_replay(
            response,
            &h.post(route, true, Some(KEY), &route.body()).await,
        );
    }
    let pool = &h.app.pool;
    let other = seed_account(pool, "other@example.test", "member").await;
    add_membership(pool, h.project, other, "manager", h.author).await;
    let second = seed_project(pool, "second", "Second", h.author).await;
    add_membership(pool, second, h.author, "manager", h.author).await;
    for (project, email, account) in [
        (h.project, "other@example.test", other),
        (second, AUTHOR, h.author),
    ] {
        h.project = project;
        h.headers = login(&h.app, email).await.mutation_headers();
        let before = h.state().await;
        let miss = h.post(Tasks, true, Some(KEY), &Tasks.body()).await;
        assert_eq!(miss.status, StatusCode::NOT_FOUND, "{}", miss.text);
        assert_eq!(h.state().await, before);
        let created = h.submit(Tasks).await;
        let task = Tasks.task(&created);
        assert_ne!(task["id"], first.body["id"]);
        let stored: Uuid =
            sqlx::query_scalar("SELECT created_by FROM tasks WHERE id=$1 AND project_id=$2")
                .bind(Uuid::parse_str(task["id"].as_str().unwrap()).unwrap())
                .bind(project)
                .fetch_one(pool)
                .await
                .unwrap();
        assert_eq!(stored, account);
        Tasks.assert_replay(&created, &h.submit(Tasks).await);
    }
}

#[tokio::test]
async fn lookup_never_creates_and_requires_a_key() {
    let Some(db) = migrated_test_db_or_skip("lookup_only").await else {
        return;
    };
    let h = Composer::new(&db).await;
    let empty = h.state().await;
    for route in [Tasks, Intake] {
        let miss = h.post(route, true, Some(KEY), &route.body()).await;
        assert_eq!(miss.status, StatusCode::NOT_FOUND, "{}", miss.text);
        let missing = h.post(route, true, None, &route.body()).await;
        assert_eq!(
            missing.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{}",
            missing.text
        );
        assert_eq!(h.state().await, empty);
    }
}

#[tokio::test]
async fn ordinary_posts_without_a_key_still_create_distinct_tasks() {
    let Some(db) = migrated_test_db_or_skip("unkeyed_posts").await else {
        return;
    };
    let h = Composer::new(&db).await;
    for route in [Tasks, Intake] {
        let a = h.post(route, false, None, &route.body()).await;
        let b = h.post(route, false, None, &route.body()).await;
        assert_ne!(route.task(&a)["id"], route.task(&b)["id"]);
        assert_eq!(a.header(REPLAY), None);
        assert_eq!(b.header(REPLAY), None);
    }
    let state = h.state().await;
    assert_eq!(state["tasks"].as_array().unwrap().len(), 4);
    assert_eq!(state["created"], 4);
    assert_eq!(state["logged"], 4);
    assert_eq!(state["commands"], 2);
    assert_eq!(state["files"].as_array().unwrap().len(), 4);
}

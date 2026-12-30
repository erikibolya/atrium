//! Explicit custom task roles must be available to the effective team at submission time.
mod p7_03_support;
mod support;

use axum::http::{HeaderMap, Method, StatusCode};
use p7_03_support::{
    TestApp, TestResponse, add_membership, dt, login, seed_account, seed_project, send_json,
};
use serde_json::{Value, json};
use support::db::{TestDatabase, migrated_test_db_or_skip};
use uuid::Uuid;

#[derive(Clone, Copy)]
enum Route {
    Tasks,
    Intake,
}
use Route::{Intake, Tasks};

impl Route {
    fn body(self, team: Option<Uuid>, role: Option<&str>) -> Value {
        let mut body = match self {
            Tasks => json!({"title":"Add invoice export"}),
            Intake => {
                json!({"message":"Add invoice export","attachments":[{"filename":"brief.txt","data_base64":"YnJpZWY="}]})
            }
        };
        if let Some(team) = team {
            body["team_id"] = json!(team);
        }
        if let Some(role) = role {
            body["role_key"] = json!(role);
        }
        body
    }

    fn task(self, response: &TestResponse) -> &Value {
        let (status, task) = match self {
            Tasks => (StatusCode::OK, &response.body),
            Intake => (StatusCode::CREATED, &response.body["task"]),
        };
        assert_eq!(response.status, status, "{}", response.text);
        task
    }
}

struct Fixture {
    app: TestApp,
    headers: HeaderMap,
    project: Uuid,
    default: Uuid,
    remote: Uuid,
}

impl Fixture {
    async fn new(db: &TestDatabase) -> Self {
        let app = TestApp::new(db, dt("2026-12-16T12:00:00.000Z"));
        let email = "author@example.test";
        let author = seed_account(&app.pool, email, "member").await;
        let project = seed_project(&app.pool, "release", "Release", author).await;
        add_membership(&app.pool, project, author, "manager", author).await;
        let headers = login(&app, email).await.mutation_headers();
        let default = sqlx::query_scalar("SELECT id FROM teams WHERE project_id=$1 AND is_default")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .unwrap();
        let remote = Uuid::now_v7();
        sqlx::query("INSERT INTO teams(id,project_id,name,slug) VALUES($1,$2,'Remote','remote')")
            .bind(remote)
            .bind(project)
            .execute(&app.pool)
            .await
            .unwrap();
        Self {
            app,
            headers,
            project,
            default,
            remote,
        }
    }

    async fn role(&self, key: &str, team: Option<Uuid>, status: &str) {
        sqlx::query("INSERT INTO roles(id,project_id,key,name,team_id,status) VALUES(gen_random_uuid(),$1,$2,$2,$3,$4)").bind(self.project).bind(key).bind(team).bind(status).execute(&self.app.pool).await.unwrap();
    }

    async fn post(&self, route: Route, body: &Value, key: Uuid, lookup: bool) -> TestResponse {
        let mut headers = self.headers.clone();
        headers.insert("idempotency-key", key.to_string().parse().unwrap());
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

    async fn state(&self) -> Value {
        let mut state: Value = sqlx::query_scalar(
            "SELECT jsonb_build_object(
            'tasks',(SELECT jsonb_agg(to_jsonb(t) ORDER BY id) FROM tasks t WHERE project_id=$1),
            'files',(SELECT count(*) FROM artifacts WHERE project_id=$1),
            'commands',(SELECT count(*) FROM worker_commands WHERE project_id=$1),
            'reservations',(SELECT count(*) FROM budget_reservations WHERE project_id=$1),
            'events',(SELECT count(*) FROM events WHERE project_id=$1),
            'audit',(SELECT count(*) FROM audit_events WHERE project_id=$1),
            'receipts',(SELECT count(*) FROM visual_idempotency_keys))",
        )
        .bind(self.project)
        .fetch_one(&self.app.pool)
        .await
        .unwrap();
        let store = self.app.state.artifact_store();
        state["blobs"] = json!(store.scan_stored_blobs().unwrap().len());
        state["temporary"] = json!(store.count_temp_files().unwrap());
        state
    }
}

async fn reject_unavailable(db: &TestDatabase, route: Route) {
    let h = Fixture::new(db).await;
    h.role("remote_only", Some(h.remote), "active").await;
    h.role("retired", Some(h.default), "disabled").await;
    h.role("retired_shared", None, "disabled").await;
    let before = h.state().await;
    let mut replies = Vec::new();
    for (team, role) in [
        (Some(h.default), "remote_only"),
        (None, "remote_only"),
        (Some(h.default), "retired"),
        (None, "retired_shared"),
        (Some(h.remote), "unknown"),
    ] {
        let body = route.body(team, Some(role));
        replies.push((role, h.post(route, &body, Uuid::now_v7(), false).await));
    }
    let statuses: Vec<_> = replies.iter().map(|(key, r)| (*key, r.status)).collect();
    assert!(
        statuses
            .iter()
            .all(|(_, s)| *s == StatusCode::UNPROCESSABLE_ENTITY),
        "{statuses:?}"
    );
    for (_, reply) in &replies {
        reply.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        let issues = &reply.body["error"]["details"]["issues"];
        assert_eq!(issues[0]["path"], "/role_key");
        assert_eq!(issues, &replies[0].1.body["error"]["details"]["issues"]);
    }
    assert_eq!(h.state().await, before);
}

#[tokio::test]
async fn tasks_reject_unavailable_custom_roles_atomically() {
    if let Some(db) = migrated_test_db_or_skip("roles_tasks").await {
        reject_unavailable(&db, Tasks).await;
    }
}

#[tokio::test]
async fn intake_rejects_unavailable_custom_roles_atomically() {
    if let Some(db) = migrated_test_db_or_skip("roles_intake").await {
        reject_unavailable(&db, Intake).await;
    }
}

#[tokio::test]
async fn effective_team_shared_and_builtin_roles_survive_submission() {
    let Some(db) = migrated_test_db_or_skip("roles_allowed").await else {
        return;
    };
    let h = Fixture::new(&db).await;
    h.role("builder", Some(h.remote), "active").await;
    h.role("builder", Some(h.default), "active").await;
    h.role("local_only", Some(h.default), "active").await;
    h.role("shared", None, "active").await;
    h.role("shared", Some(h.remote), "disabled").await;
    // Keep the roster but remove the database definition to exercise the built-in fallback.
    sqlx::query(
        "UPDATE agent_instances SET role_id=NULL WHERE project_id=$1 AND role_key='programmer'",
    )
    .bind(h.project)
    .execute(&h.app.pool)
    .await
    .unwrap();
    let removed = sqlx::query("DELETE FROM roles WHERE project_id=$1 AND key='programmer'")
        .bind(h.project)
        .execute(&h.app.pool)
        .await
        .unwrap();
    assert!(removed.rows_affected() > 0);
    for route in [Tasks, Intake] {
        let implicit = match route {
            Tasks => "programmer",
            Intake => "orchestrator",
        };
        for (team, role, expected) in [
            (Some(h.remote), Some("builder"), "builder"),
            (Some(h.default), Some("builder"), "builder"),
            (None, Some("local_only"), "local_only"),
            (Some(h.remote), Some("shared"), "shared"),
            (Some(h.remote), Some("programmer"), "programmer"),
            (None, None, implicit),
            (Some(h.remote), Some("  "), implicit),
        ] {
            let response = h
                .post(route, &route.body(team, role), Uuid::now_v7(), false)
                .await;
            let task = route.task(&response);
            let team = team.unwrap_or(h.default);
            assert_eq!(task["role_key"], expected);
            assert_eq!(task["team_id"], json!(team));
            let saved: (Uuid, String) =
                sqlx::query_as("SELECT team_id,role_key FROM tasks WHERE project_id=$1 AND id=$2")
                    .bind(h.project)
                    .bind(Uuid::parse_str(task["id"].as_str().unwrap()).unwrap())
                    .fetch_one(&h.app.pool)
                    .await
                    .unwrap();
            assert_eq!(saved, (team, expected.to_owned()));
        }
    }
}

#[tokio::test]
async fn replay_and_conflict_precede_role_revalidation() {
    let Some(db) = migrated_test_db_or_skip("roles_replay").await else {
        return;
    };
    let h = Fixture::new(&db).await;
    for (route, role) in [(Tasks, "backlog_builder"), (Intake, "queue_builder")] {
        h.role(role, Some(h.remote), "active").await;
        let body = route.body(Some(h.remote), Some(role));
        let key = Uuid::now_v7();
        let original = h.post(route, &body, key, false).await;
        assert_eq!(route.task(&original)["role_key"], role);
        let disabled =
            sqlx::query("UPDATE roles SET status='disabled' WHERE project_id=$1 AND key=$2")
                .bind(h.project)
                .bind(role)
                .execute(&h.app.pool)
                .await
                .unwrap();
        assert_eq!(disabled.rows_affected(), 1);
        let before = h.state().await;
        for lookup in [false, true] {
            let repeated = h.post(route, &body, key, lookup).await;
            assert_eq!(repeated.status, original.status);
            assert_eq!(repeated.body, original.body);
            assert_eq!(repeated.headers["etag"], original.headers["etag"]);
            assert_eq!(repeated.header("x-atrium-idempotent-replay"), Some("true"));
            let mut changed = body.clone();
            changed["role_key"] = json!("unknown");
            h.post(route, &changed, key, lookup)
                .await
                .assert_error(StatusCode::CONFLICT, "idempotency_conflict");
        }
        assert_eq!(h.state().await, before);
    }
}

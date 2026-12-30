//! Team selection must survive intake, attachment publication and admission.
mod p7_03_support;
mod support;

use axum::http::{HeaderMap, Method, StatusCode};
use p7_03_support::{
    TestApp, TestResponse, add_membership, bearer_headers, create_pat, dt, login, seed_account,
    seed_project, send_json,
};
use serde_json::{Value, json};
use support::db::{TestDatabase, during_write, migrated_test_db_or_skip};
use uuid::Uuid;

struct Intake {
    app: TestApp,
    project: Uuid,
    author: Uuid,
    default: Uuid,
    team: Uuid,
}

impl Intake {
    async fn new(db: &TestDatabase) -> Self {
        let app = TestApp::new(db, dt("2026-12-16T12:00:00.000Z"));
        let pool = &app.pool;
        let author = seed_account(pool, "member@example.test", "member").await;
        let project = seed_project(pool, "intake", "Intake", author).await;
        add_membership(pool, project, author, "member", author).await;
        let default = sqlx::query_scalar("SELECT id FROM teams WHERE project_id=$1 AND is_default")
            .bind(project)
            .fetch_one(pool)
            .await
            .unwrap();
        let team = sqlx::query_scalar(
            "INSERT INTO teams(id,project_id,name,slug) VALUES($1,$2,'Remote','remote') RETURNING id",
        )
        .bind(Uuid::now_v7())
        .bind(project)
        .fetch_one(pool)
        .await
        .unwrap();
        Self {
            app,
            project,
            author,
            default,
            team,
        }
    }

    async fn pat(&self, scopes: &[&str], read_only: bool) -> (HeaderMap, Uuid) {
        let (token, id) = create_pat(
            &self.app.pool,
            self.author,
            &[self.project],
            scopes,
            read_only,
            "intake",
        )
        .await;
        sqlx::query("INSERT INTO personal_access_token_teams(token_id,team_id) VALUES($1,$2)")
            .bind(id)
            .bind(self.team)
            .execute(&self.app.pool)
            .await
            .unwrap();
        (bearer_headers(&token), id)
    }

    async fn submit(&self, headers: HeaderMap, body: Value) -> TestResponse {
        send_json(
            &self.app,
            Method::POST,
            &format!("/api/v1/projects/{}/intake", self.project),
            headers,
            Some(&body),
        )
        .await
    }

    async fn assert_empty(&self) {
        let empty: bool = sqlx::query_scalar(
            "SELECT NOT EXISTS(SELECT FROM tasks WHERE project_id=$1)
                AND NOT EXISTS(SELECT FROM artifacts WHERE project_id=$1)
                AND NOT EXISTS(SELECT FROM worker_commands WHERE project_id=$1)
                AND NOT EXISTS(SELECT FROM budget_reservations WHERE project_id=$1)
                AND NOT EXISTS(SELECT FROM events WHERE project_id=$1 AND task_id IS NOT NULL)
                AND NOT EXISTS(SELECT FROM audit_events WHERE project_id=$1
                    AND (action LIKE 'task.%' OR action LIKE 'artifact.%'))",
        )
        .bind(self.project)
        .fetch_one(&self.app.pool)
        .await
        .unwrap();
        assert!(empty);
        let store = self.app.state.artifact_store();
        assert_eq!(store.scan_stored_blobs().unwrap().len(), 0);
        assert_eq!(store.count_temp_files().unwrap(), 0);
    }
}

const SCOPES: &[&str] = &["task:write", "task:queue"];

fn request(team: Uuid) -> Value {
    json!({"message":"Plan a release", "team_id":team,
        "attachments":[{"filename":"brief.txt","data_base64":"YnJpZWY="}]})
}

#[tokio::test]
async fn scoped_pat_without_project_read_queues_aria_and_links_the_attachment() {
    let Some(db) = migrated_test_db_or_skip("team_intake_pat").await else {
        return;
    };
    let h = Intake::new(&db).await;
    let (headers, _) = h.pat(SCOPES, false).await;
    let result = h.submit(headers, request(h.team)).await;
    assert_eq!(result.status, StatusCode::CREATED, "{}", result.text);
    let task = &result.body["task"];
    assert_eq!(task["team_id"], json!(h.team));
    assert_eq!(task["role_key"], "orchestrator");
    assert_eq!(task["status"], "ready");
    assert!(
        task["acceptance_criteria"]
            .as_str()
            .unwrap()
            .contains("Aria")
    );
    let file = &result.body["artifacts"][0];
    assert_eq!(file["task_id"], task["id"]);
    assert_eq!(file["project_id"], json!(h.project));
    let stored: Uuid = sqlx::query_scalar(
        "SELECT t.team_id FROM tasks t JOIN artifacts a ON a.task_id=t.id
         JOIN worker_commands c ON c.task_id=t.id WHERE t.project_id=$1 AND t.id=$2
         AND a.id=$3 AND a.kind='intake_attachment' AND t.role_key='orchestrator'",
    )
    .bind(h.project)
    .bind(serde_json::from_value::<Uuid>(task["id"].clone()).unwrap())
    .bind(serde_json::from_value::<Uuid>(file["id"].clone()).unwrap())
    .fetch_one(&h.app.pool)
    .await
    .unwrap();
    assert_eq!(stored, h.team);
    let store = h.app.state.artifact_store();
    assert_eq!(store.scan_stored_blobs().unwrap().len(), 1);
    assert_eq!(store.count_temp_files().unwrap(), 0);
}

#[tokio::test]
async fn session_default_and_explicit_specialist_respect_approval() {
    let Some(db) = migrated_test_db_or_skip("team_intake_held").await else {
        return;
    };
    let h = Intake::new(&db).await;
    let pool = &h.app.pool;
    let owner = seed_account(pool, "owner@example.test", "owner").await;
    sqlx::query("UPDATE project_memberships SET task_approver_id=$2 WHERE project_id=$1")
        .bind(h.project)
        .bind(owner)
        .execute(pool)
        .await
        .unwrap();
    let session = login(&h.app, "member@example.test").await;
    for (team, body) in [
        (h.default, json!({"message":"Legacy default"})),
        (h.team, request(h.team)),
    ] {
        let mut input = body;
        input["role_key"] = json!("programmer");
        let result = h.submit(session.mutation_headers(), input).await;
        assert_eq!(result.status, StatusCode::CREATED, "{}", result.text);
        let task = &result.body["task"];
        assert_eq!(task["team_id"], json!(team));
        assert_eq!(task["pending_approver_id"], json!(owner));
        assert_eq!(task["status"], "backlog");
        assert_eq!(task["role_key"], "programmer");
    }
    let counts: (i64, i64, i64) = sqlx::query_as(
        "SELECT count(*), count(a.id) FILTER (WHERE t.team_id=$3),
            (SELECT count(*) FROM worker_commands WHERE project_id=$1)
         FROM tasks t LEFT JOIN artifacts a ON a.task_id=t.id WHERE t.project_id=$1
         AND t.pending_approver_id=$2 AND t.status='backlog' AND t.role_key='programmer'",
    )
    .bind(h.project)
    .bind(owner)
    .bind(h.team)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(counts, (2, 1, 0));
}

#[tokio::test]
async fn forbidden_targets_are_hidden_before_decoding_and_both_scopes_are_required() {
    let Some(db) = migrated_test_db_or_skip("team_intake_denied").await else {
        return;
    };
    let h = Intake::new(&db).await;
    let (headers, _) = h.pat(SCOPES, false).await;
    let mut omitted = request(h.team);
    omitted.as_object_mut().unwrap().remove("team_id");
    for mut body in [omitted, request(h.default)] {
        let denied = h.submit(headers.clone(), body.clone()).await;
        assert_eq!(denied.status, StatusCode::NOT_FOUND, "{}", denied.text);
        body["attachments"][0]["data_base64"] = json!("!!!!");
        let denied = h.submit(headers.clone(), body).await;
        assert_eq!(denied.status, StatusCode::NOT_FOUND, "{}", denied.text);
    }
    let mut invalid = request(h.team);
    invalid["attachments"][0]["data_base64"] = json!("!!!!");
    let bad = h.submit(headers, invalid).await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", bad.text);
    for (scopes, read_only) in [
        (&["task:write"][..], false),
        (&["task:queue"][..], false),
        (SCOPES, true),
    ] {
        let (headers, _) = h.pat(scopes, read_only).await;
        let denied = h.submit(headers, request(h.team)).await;
        assert_eq!(denied.status, StatusCode::FORBIDDEN, "{}", denied.text);
    }
    h.assert_empty().await;
}

#[tokio::test]
async fn revoked_pat_cannot_publish_a_held_submission() {
    let Some(db) = migrated_test_db_or_skip("team_intake_revoked").await else {
        return;
    };
    let h = Intake::new(&db).await;
    let pool = &h.app.pool;
    let owner = seed_account(pool, "owner@example.test", "owner").await;
    sqlx::query("UPDATE project_memberships SET task_approver_id=$2 WHERE project_id=$1")
        .bind(h.project)
        .bind(owner)
        .execute(pool)
        .await
        .unwrap();
    let (headers, token) = h.pat(SCOPES, false).await;
    let result = during_write(
        pool,
        "artifacts",
        h.submit(headers, request(h.team)),
        async {
            sqlx::query(
                "UPDATE personal_access_tokens SET revoked_at=now() WHERE id=$1 RETURNING id",
            )
            .bind(token)
            .fetch_one(pool)
            .await
            .unwrap();
        },
    )
    .await;
    assert_eq!(result.status, StatusCode::UNAUTHORIZED, "{}", result.text);
    h.assert_empty().await;
}

#[tokio::test]
async fn archived_and_foreign_teams_leave_no_task_or_blob() {
    let Some(db) = migrated_test_db_or_skip("team_intake_invalid").await else {
        return;
    };
    let h = Intake::new(&db).await;
    let pool = &h.app.pool;
    let session = login(&h.app, "member@example.test").await;
    let other = seed_project(pool, "other", "Other", h.author).await;
    let foreign = sqlx::query_scalar("SELECT id FROM teams WHERE project_id=$1 AND is_default")
        .bind(other)
        .fetch_one(pool)
        .await
        .unwrap();
    sqlx::query("UPDATE teams SET archived_at=now() WHERE id=$1")
        .bind(h.team)
        .execute(pool)
        .await
        .unwrap();
    for team in [h.team, foreign] {
        let denied = h.submit(session.mutation_headers(), request(team)).await;
        denied.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        h.assert_empty().await;
    }
}

#[tokio::test]
async fn changed_team_grant_during_enqueue_rolls_back_task_and_attachment() {
    let Some(db) = migrated_test_db_or_skip("team_intake_race").await else {
        return;
    };
    let h = Intake::new(&db).await;
    let (headers, token) = h.pat(SCOPES, false).await;
    let pool = &h.app.pool;
    let result = during_write(pool, "worker_commands", h.submit(headers, request(h.team)), async {
        sqlx::query("UPDATE personal_access_token_teams SET team_id=$2 WHERE token_id=$1 RETURNING team_id")
            .bind(token).bind(h.default).fetch_one(pool).await.unwrap();
    }).await;
    assert_eq!(result.status, StatusCode::NOT_FOUND, "{}", result.text);
    h.assert_empty().await;
}

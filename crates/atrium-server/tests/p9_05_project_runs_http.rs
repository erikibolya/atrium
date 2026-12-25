//! Real-Postgres test for `GET /api/v1/projects/{project_id}/runs`: `RunView` cursor page,
//! filters, cursor binding, authorization/visibility/archived/deleted checks and PAT scopes.

#![allow(clippy::too_many_lines, clippy::similar_names)]

#[path = "p7_03_support/mod.rs"]
mod p7_03_support;
#[path = "support/mod.rs"]
mod support;

use axum::http::{Method, StatusCode};
use time::OffsetDateTime;
use uuid::Uuid;

use p7_03_support::{
    TestApp, add_membership, bearer_headers, create_pat, login, seed_account, seed_project, send,
};
use support::db::migrated_test_db_or_skip;

fn dt(value: &str) -> OffsetDateTime {
    let ts = atrium_contracts::time::Timestamp::parse(value).expect("parse timestamp");
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(ts.unix_millis()) * 1_000_000)
        .expect("convert timestamp")
}

async fn insert_task(app: &TestApp, project: Uuid, title: &str, deleted: bool) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, description, kind, status, priority, \
         created_at, updated_at, deleted_at) \
         VALUES ($1, $2, $3, '', 'implementation', 'running', 0, \
         '2026-07-15T09:00:00Z'::timestamptz, '2026-07-15T09:00:00Z'::timestamptz, \
         CASE WHEN $4 THEN '2026-07-15T09:30:00Z'::timestamptz ELSE NULL END)",
    )
    .bind(id)
    .bind(project)
    .bind(title)
    .bind(deleted)
    .execute(&app.pool)
    .await
    .expect("insert task");
    id
}

async fn insert_run(
    app: &TestApp,
    task: Uuid,
    attempt: i32,
    status: &str,
    created_at: &str,
    finished_at: Option<&str>,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status, failure_class, failure_reason, \
         started_at, finished_at, tokens_in, tokens_out, cost_usd, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, \
         CASE WHEN $4 = 'failed' THEN 'task_attributable' ELSE NULL END, \
         CASE WHEN $4 = 'failed' THEN 'verify_failed' ELSE NULL END, \
         $5::timestamptz, $6::timestamptz, 10, 20, 0.5, $5::timestamptz, $7::timestamptz)",
    )
    .bind(id)
    .bind(task)
    .bind(attempt)
    .bind(status)
    .bind(created_at)
    .bind(finished_at)
    .bind(created_at)
    .execute(&app.pool)
    .await
    .expect("insert run");
    id
}

#[tokio::test]
async fn project_runs_cursor_page_filters_authz_and_deleted_checks() {
    let Some(db) = migrated_test_db_or_skip("project_runs_cursor_page").await else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-07-15T10:00:00.000Z"));
    let owner = seed_account(&app.pool, "p905-runs-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p905-runs", "Runs Project", owner).await;
    let manager = seed_account(&app.pool, "p905-runs-manager@example.test", "member").await;
    add_membership(&app.pool, project, manager, "manager", owner).await;
    let viewer = seed_account(&app.pool, "p905-runs-viewer@example.test", "member").await;
    add_membership(&app.pool, project, viewer, "viewer", owner).await;
    let _outsider = seed_account(&app.pool, "p905-runs-outsider@example.test", "member").await;
    let manager_session = login(&app, "p905-runs-manager@example.test").await;
    let viewer_session = login(&app, "p905-runs-viewer@example.test").await;
    let outsider_session = login(&app, "p905-runs-outsider@example.test").await;

    let other_project = seed_project(&app.pool, "p905-runs-other", "Other Project", owner).await;

    let task_a = insert_task(&app, project, "Task A", false).await;
    let task_b = insert_task(&app, project, "Task B", false).await;
    let deleted_task = insert_task(&app, project, "Deleted Task", true).await;
    let other_task = insert_task(&app, other_project, "Other Task", false).await;

    let run_oldest = insert_run(
        &app,
        task_a,
        1,
        "succeeded",
        "2026-07-15T09:01:00Z",
        Some("2026-07-15T09:02:00Z"),
    )
    .await;
    let run_middle = insert_run(
        &app,
        task_a,
        2,
        "failed",
        "2026-07-15T09:03:00Z",
        Some("2026-07-15T09:04:00Z"),
    )
    .await;
    let run_newest = insert_run(&app, task_b, 1, "running", "2026-07-15T09:05:00Z", None).await;
    let _deleted_run = insert_run(
        &app,
        deleted_task,
        1,
        "succeeded",
        "2026-07-15T09:06:00Z",
        Some("2026-07-15T09:07:00Z"),
    )
    .await;
    let _other_run = insert_run(
        &app,
        other_task,
        1,
        "succeeded",
        "2026-07-15T09:09:00Z",
        Some("2026-07-15T09:10:00Z"),
    )
    .await;

    // Default page: newest-first RunView items excluding deleted tasks and other projects.
    let all = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/runs"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(all.status, StatusCode::OK, "{}", all.text);
    assert_eq!(all.body["has_more"], false);
    assert!(all.body.get("next_cursor").is_none());
    let items = all.body["items"].as_array().expect("items");
    assert_eq!(items.len(), 3);
    assert_eq!(
        items
            .iter()
            .map(|item| item["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>(),
        vec![
            run_newest.to_string(),
            run_middle.to_string(),
            run_oldest.to_string()
        ]
    );
    let view = &items[2];
    assert_eq!(view["task_id"], task_a.to_string());
    assert_eq!(view["project_id"], project.to_string());
    assert_eq!(view["status"], "succeeded");
    assert_eq!(view["attempt_number"], 1);
    assert_eq!(view["revision"], 1);
    assert_eq!(view["usage"]["input_tokens"], 10);
    assert_eq!(view["usage"]["output_tokens"], 20);
    assert_eq!(view["usage"]["cost_micros"], 500_000);
    assert_eq!(view["started_at"], "2026-07-15T09:01:00.000Z");
    assert_eq!(view["finished_at"], "2026-07-15T09:02:00.000Z");
    assert!(view.get("worker_id").is_none());
    assert!(view.get("failure_class").is_none());

    // Pagination via cursor: limit=2 then limit=2 with cursor.
    let page_one = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/runs?limit=2"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(page_one.status, StatusCode::OK, "{}", page_one.text);
    assert_eq!(page_one.body["has_more"], true);
    let page_one_items = page_one.body["items"].as_array().unwrap();
    assert_eq!(page_one_items.len(), 2);
    let cursor = page_one.body["next_cursor"].as_str().unwrap().to_owned();
    let page_two = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/runs?limit=2&cursor={cursor}"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(page_two.status, StatusCode::OK, "{}", page_two.text);
    assert_eq!(page_two.body["has_more"], false);
    assert!(page_two.body.get("next_cursor").is_none());
    let page_two_items = page_two.body["items"].as_array().unwrap();
    assert_eq!(page_two_items.len(), 1);
    assert_eq!(page_two_items[0]["id"], run_oldest.to_string());

    // Cursor is bound to filter scope: reusing it with a status filter is invalid_cursor.
    let reused_cursor = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/runs?limit=1&cursor={cursor}&status=failed"),
        manager_session.read_headers(),
        None,
    )
    .await;
    reused_cursor.assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");

    // Status filter (single and repeatable) and task_id filter.
    let failed = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/runs?status=failed"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(failed.status, StatusCode::OK, "{}", failed.text);
    let failed_items = failed.body["items"].as_array().unwrap();
    assert_eq!(failed_items.len(), 1);
    assert_eq!(failed_items[0]["id"], run_middle.to_string());
    assert_eq!(failed_items[0]["failure_class"], "task_attributable");

    let multi = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/runs?status=failed&status=succeeded"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(multi.status, StatusCode::OK, "{}", multi.text);
    assert_eq!(multi.body["items"].as_array().unwrap().len(), 2);

    let by_task = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/runs?task_id={task_a}"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(by_task.status, StatusCode::OK, "{}", by_task.text);
    assert_eq!(by_task.body["items"].as_array().unwrap().len(), 2);
    assert!(
        by_task.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["task_id"] == task_a.to_string())
    );

    // Validation and hidden references.
    let bad_status = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/runs?status=bogus"),
        manager_session.read_headers(),
        None,
    )
    .await;
    bad_status.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let bad_limit = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/runs?limit=0"),
        manager_session.read_headers(),
        None,
    )
    .await;
    bad_limit.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let unknown_query = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/runs?bogus=1"),
        manager_session.read_headers(),
        None,
    )
    .await;
    unknown_query.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let other_task_filter = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/runs?task_id={other_task}"),
        manager_session.read_headers(),
        None,
    )
    .await;
    other_task_filter.assert_error(StatusCode::NOT_FOUND, "not_found");
    let deleted_task_filter = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/runs?task_id={deleted_task}"),
        manager_session.read_headers(),
        None,
    )
    .await;
    deleted_task_filter.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Visibility: outsider 404; viewer allowed; unauthenticated 401; agent tokens rejected.
    let outsider_response = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/runs"),
        outsider_session.read_headers(),
        None,
    )
    .await;
    outsider_response.assert_error(StatusCode::NOT_FOUND, "not_found");
    let viewer_response = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/runs"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        viewer_response.status,
        StatusCode::OK,
        "{}",
        viewer_response.text
    );
    let anonymous = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/runs"),
        axum::http::HeaderMap::new(),
        None,
    )
    .await;
    anonymous.assert_error(StatusCode::UNAUTHORIZED, "auth_required");

    // PAT scopes: project:read or run:read works (read-only allowed); unrelated scope 403.
    let (run_pat, _) = create_pat(
        &app.pool,
        manager,
        &[project],
        &["run:read"],
        true,
        "p905-runs-pat",
    )
    .await;
    let pat_response = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/runs"),
        bearer_headers(&run_pat),
        None,
    )
    .await;
    assert_eq!(pat_response.status, StatusCode::OK, "{}", pat_response.text);
    let (project_pat, _) = create_pat(
        &app.pool,
        viewer,
        &[project],
        &["project:read"],
        true,
        "p905-project-pat",
    )
    .await;
    let project_pat_response = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/runs"),
        bearer_headers(&project_pat),
        None,
    )
    .await;
    assert_eq!(
        project_pat_response.status,
        StatusCode::OK,
        "{}",
        project_pat_response.text
    );
    let (wrong_scope_pat, _) = create_pat(
        &app.pool,
        manager,
        &[project],
        &["task:read"],
        true,
        "p905-task-pat",
    )
    .await;
    let wrong_scope_response = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/runs"),
        bearer_headers(&wrong_scope_pat),
        None,
    )
    .await;
    wrong_scope_response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let (disallowed_project_pat, _) = create_pat(
        &app.pool,
        manager,
        &[other_project],
        &["run:read"],
        true,
        "p905-other-pat",
    )
    .await;
    let disallowed_project_response = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/runs"),
        bearer_headers(&disallowed_project_pat),
        None,
    )
    .await;
    disallowed_project_response.assert_error(StatusCode::NOT_FOUND, "not_found");
    let (agent_token, _) =
        p7_03_support::create_agent_token(&app.pool, owner, &[project], &["worker:claim"], None)
            .await;
    let agent_response = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/runs"),
        bearer_headers(&agent_token),
        None,
    )
    .await;
    agent_response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Archived projects stay readable (existing archived-read policy).
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    let archived = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/runs"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(archived.status, StatusCode::OK, "{}", archived.text);
    assert_eq!(archived.body["items"].as_array().unwrap().len(), 3);

    // Soft-deleted projects are hidden (404) for every caller.
    sqlx::query("UPDATE projects SET deleted_at = now() WHERE id = $1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    let deleted_project = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/runs"),
        manager_session.read_headers(),
        None,
    )
    .await;
    deleted_project.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Unknown project path/malformed id stays 404 without leaking existence.
    let missing_project = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{}/runs", Uuid::now_v7()),
        manager_session.read_headers(),
        None,
    )
    .await;
    missing_project.assert_error(StatusCode::NOT_FOUND, "not_found");
    let malformed_project = send(
        &app,
        Method::GET,
        "/api/v1/projects/not-a-uuid/runs",
        manager_session.read_headers(),
        None,
    )
    .await;
    malformed_project.assert_error(StatusCode::NOT_FOUND, "not_found");
}

//! P2-07 real-Postgres task CRUD/filter/pagination/validation/authz, queue enqueue trigger,
//! cancel and persisted project loop endpoint tests.

#![allow(clippy::similar_names, clippy::unreadable_literal)]
#![allow(clippy::too_many_lines)]

mod p2_07_support;
mod support;

use atrium_server::queue::{ClaimContext, CommandKind, CreateTaskInput, QueueActor, QueueService};
use axum::http::{HeaderMap, Method, StatusCode, header};
use serde_json::{Value, json};
use time::OffsetDateTime;
use uuid::Uuid;

use p2_07_support::{
    TestApp, add_membership, bearer_headers, create_pat, login, seed_account, seed_project,
    seed_worker, send_json,
};
use support::db::migrated_test_db_or_skip;

async fn create_task_via(app: &TestApp, headers: &HeaderMap, project: Uuid, body: Value) -> Value {
    let response = send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/tasks"),
        headers.clone(),
        Some(&body),
    )
    .await;
    assert_eq!(
        response.status,
        StatusCode::OK,
        "create task: {}",
        response.text
    );
    response.body
}

#[tokio::test]
async fn tasks_crud_validation_pagination_and_authz_matrix() {
    let Some(db) =
        migrated_test_db_or_skip("tasks_crud_validation_pagination_and_authz_matrix").await
    else {
        return;
    };
    let app = TestApp::new(&db, 1024);
    let owner = seed_account(&app.pool, "owner207@example.test", "owner").await;
    let member = seed_account(&app.pool, "member207@example.test", "member").await;
    let viewer = seed_account(&app.pool, "viewer207@example.test", "member").await;
    let tester = seed_account(&app.pool, "tester207@example.test", "member").await;
    let _outsider = seed_account(&app.pool, "outsider207@example.test", "member").await;
    let project_a = seed_project(&app.pool, "p207-a", owner).await;
    let project_b = seed_project(&app.pool, "p207-b", owner).await;
    add_membership(&app.pool, project_a, member, "member", owner).await;
    add_membership(&app.pool, project_a, viewer, "viewer", owner).await;
    add_membership(&app.pool, project_a, tester, "tester", owner).await;

    let owner_session = login(&app, "owner207@example.test").await;
    let member_session = login(&app, "member207@example.test").await;
    let viewer_session = login(&app, "viewer207@example.test").await;
    let tester_session = login(&app, "tester207@example.test").await;
    let outsider_session = login(&app, "outsider207@example.test").await;

    // CSRF is required on cookie-authenticated task creation.
    let csrf_missing = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_a}/tasks"),
        member_session.read_headers(),
        Some(&json!({"title": "No CSRF"})),
    )
    .await;
    csrf_missing.assert_error(StatusCode::FORBIDDEN, "csrf_failed");

    // Viewer/tester cannot create; outsider gets 404.
    for session in [&viewer_session, &tester_session] {
        let denied = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/projects/{project_a}/tasks"),
            session.mutation_headers(),
            Some(&json!({"title": "Denied"})),
        )
        .await;
        denied.assert_error(StatusCode::FORBIDDEN, "forbidden");
    }
    let outsider_create = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_a}/tasks"),
        outsider_session.mutation_headers(),
        Some(&json!({"title": "Outsider"})),
    )
    .await;
    outsider_create.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Contract validation and malformed requests.
    let invalid = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_a}/tasks"),
        member_session.mutation_headers(),
        Some(&json!({"title": "", "priority": 1_000_001})),
    )
    .await;
    invalid.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let issues = invalid.body["error"]["details"]["issues"]
        .as_array()
        .expect("issues");
    assert_eq!(issues[0]["path"], "/priority");
    assert_eq!(issues[1]["path"], "/title");
    assert_eq!(issues[1]["code"], "required");

    let unknown = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_a}/tasks"),
        member_session.mutation_headers(),
        Some(&json!({"title": "x", "unknown": true})),
    )
    .await;
    unknown.assert_error(StatusCode::BAD_REQUEST, "malformed_request");

    let mut wrong_media = member_session.mutation_headers();
    wrong_media.insert(header::CONTENT_TYPE, "text/plain".parse().unwrap());
    let bad_media = p2_07_support::send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_a}/tasks"),
        wrong_media,
        Some(b"{\"title\":\"x\"}".to_vec()),
    )
    .await;
    bad_media.assert_error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_media_type");

    // Create tasks.
    let first = create_task_via(
        &app,
        &member_session.mutation_headers(),
        project_a,
        json!({
            "title": "First task",
            "description": "details",
            "priority": 5,
            "acceptance_criteria": "acceptance",
            "retry_guidance": "guidance",
            "role_key": "programmer"
        }),
    )
    .await;
    assert_eq!(first["status"], "backlog");
    assert_eq!(first["kind"], "implementation");
    assert_eq!(first["priority"], 5);
    assert_eq!(first["project_id"], project_a.to_string());
    assert_eq!(first["revision"], 1);
    assert_eq!(first["attempts_used"], 0);
    assert_eq!(first["infrastructure_attempts"], 0);
    let first_id = first["id"].as_str().expect("task id").to_owned();
    assert_eq!(first["acceptance_criteria"], "acceptance");
    assert_eq!(first["retry_guidance"], "guidance");

    let second = create_task_via(
        &app,
        &member_session.mutation_headers(),
        project_a,
        json!({"title": "Second task", "priority": 5, "kind": "audit"}),
    )
    .await;
    let _second_id = second["id"].as_str().expect("task id").to_owned();
    assert_eq!(second["kind"], "audit");

    let child = create_task_via(
        &app,
        &member_session.mutation_headers(),
        project_a,
        json!({"title": "Child task", "priority": 1, "parent_id": first_id}),
    )
    .await;
    assert_eq!(child["parent_id"], first_id);

    // Cross-project parent is rejected with a field validation issue.
    let other_task = create_task_via(
        &app,
        &owner_session.mutation_headers(),
        project_b,
        json!({"title": "Other project task"}),
    )
    .await;
    let bad_parent = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_a}/tasks"),
        member_session.mutation_headers(),
        Some(&json!({"title": "Bad parent", "parent_id": other_task["id"]})),
    )
    .await;
    bad_parent.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        bad_parent.body["error"]["details"]["issues"][0]["path"],
        "/parent_id"
    );

    // Read matrix + ETag.
    let get = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{first_id}"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(get.status, StatusCode::OK, "{}", get.text);
    assert_eq!(get.header("etag"), Some("W/\"1\""));
    assert_eq!(get.body["title"], "First task");
    let outsider_get = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{first_id}"),
        outsider_session.read_headers(),
        None,
    )
    .await;
    outsider_get.assert_error(StatusCode::NOT_FOUND, "not_found");
    let malformed_id = send_json(
        &app,
        Method::GET,
        "/api/v1/tasks/not-a-uuid",
        viewer_session.read_headers(),
        None,
    )
    .await;
    malformed_id.assert_error(StatusCode::NOT_FOUND, "not_found");

    // PATCH with If-Match and optimistic concurrency.
    let mut patch_headers = member_session.mutation_headers();
    patch_headers.insert(header::IF_MATCH, "W/\"1\"".parse().unwrap());
    let patched = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/tasks/{first_id}"),
        patch_headers,
        Some(&json!({"title": "First updated", "description": null, "priority": 9})),
    )
    .await;
    assert_eq!(patched.status, StatusCode::OK, "{}", patched.text);
    assert_eq!(patched.body["title"], "First updated");
    assert!(patched.body.get("description").is_none());
    assert_eq!(patched.body["priority"], 9);
    assert_eq!(patched.body["revision"], 2);
    assert_eq!(patched.header("etag"), Some("W/\"2\""));

    let stale = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/tasks/{first_id}"),
        member_session.mutation_headers(),
        Some(&json!({"title": "Stale", "expected_revision": 1})),
    )
    .await;
    stale.assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(stale.body["error"]["details"]["revision"], 2);

    // Parent cycle rejection.
    let cycle = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/tasks/{first_id}"),
        member_session.mutation_headers(),
        Some(&json!({"parent_id": child["id"]})),
    )
    .await;
    cycle.assert_error(StatusCode::CONFLICT, "conflict");

    // Viewer cannot patch.
    let viewer_patch = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/tasks/{first_id}"),
        viewer_session.mutation_headers(),
        Some(&json!({"title": "Nope"})),
    )
    .await;
    viewer_patch.assert_error(StatusCode::FORBIDDEN, "forbidden");

    // List filters, repeated status query, pagination cursor binding, errors.
    let page1 = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_a}/tasks?limit=2"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(page1.status, StatusCode::OK, "{}", page1.text);
    assert_eq!(page1.body["items"].as_array().unwrap().len(), 2);
    assert_eq!(page1.body["has_more"], true);
    let cursor = page1.body["next_cursor"]
        .as_str()
        .expect("cursor")
        .to_owned();
    let page2 = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_a}/tasks?limit=2&cursor={cursor}"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(page2.status, StatusCode::OK, "{}", page2.text);
    let page1_ids: Vec<&str> = page1.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap())
        .collect();
    let page2_ids: Vec<&str> = page2.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap())
        .collect();
    assert!(page1_ids.iter().all(|id| !page2_ids.contains(id)));
    assert_eq!(page2.body["has_more"], false);
    assert!(page2.body.get("next_cursor").is_none());

    let cursor_filter_mismatch = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_a}/tasks?limit=2&status=backlog&cursor={cursor}"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    cursor_filter_mismatch.assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");

    let repeated = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_a}/tasks?status=ready&status=backlog"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(repeated.status, StatusCode::OK, "{}", repeated.text);
    assert_eq!(repeated.body["items"].as_array().unwrap().len(), 3);

    let filtered = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_a}/tasks?kind=audit&parent_id={first_id}"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(filtered.status, StatusCode::OK, "{}", filtered.text);
    assert_eq!(filtered.body["items"].as_array().unwrap().len(), 0);
    let by_parent = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_a}/tasks?parent_id={first_id}"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(by_parent.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(by_parent.body["items"][0]["id"], child["id"]);

    let search = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_a}/tasks?q=updated&sort=priority:asc"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(search.status, StatusCode::OK, "{}", search.text);
    assert_eq!(search.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(search.body["items"][0]["title"], "First updated");

    let bad_sort = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_a}/tasks?sort=bogus:asc"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    bad_sort.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let bad_limit = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_a}/tasks?limit=0"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    bad_limit.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let unknown_query = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_a}/tasks?foo=bar"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    unknown_query.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let outsider_list = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_a}/tasks"),
        outsider_session.read_headers(),
        None,
    )
    .await;
    outsider_list.assert_error(StatusCode::NOT_FOUND, "not_found");

    // PAT scopes / read-only / allowlist on project and top-level task routes.
    let pat_read = create_pat(
        &app.pool,
        member,
        &[project_a],
        &["task:read"],
        false,
        "read-only-scope-task-read",
    )
    .await;
    let pat_list = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_a}/tasks"),
        bearer_headers(&pat_read),
        None,
    )
    .await;
    assert_eq!(pat_list.status, StatusCode::OK, "{}", pat_list.text);
    let pat_create_denied = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_a}/tasks"),
        bearer_headers(&pat_read),
        Some(&json!({"title": "Denied by scope"})),
    )
    .await;
    pat_create_denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let pat_get = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{first_id}"),
        bearer_headers(&pat_read),
        None,
    )
    .await;
    assert_eq!(pat_get.status, StatusCode::OK, "{}", pat_get.text);
    let pat_patch_denied = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/tasks/{first_id}"),
        bearer_headers(&pat_read),
        Some(&json!({"title": "Denied"})),
    )
    .await;
    pat_patch_denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    let pat_other = create_pat(
        &app.pool,
        owner,
        &[project_b],
        &["task:read", "task:write", "task:queue"],
        false,
        "other-project",
    )
    .await;
    let pat_other_get = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{first_id}"),
        bearer_headers(&pat_other),
        None,
    )
    .await;
    pat_other_get.assert_error(StatusCode::NOT_FOUND, "not_found");
    let pat_other_project = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_a}/tasks"),
        bearer_headers(&pat_other),
        None,
    )
    .await;
    pat_other_project.assert_error(StatusCode::NOT_FOUND, "not_found");

    let pat_read_only = create_pat(
        &app.pool,
        member,
        &[project_a],
        &["task:read", "task:write"],
        true,
        "read-only",
    )
    .await;
    let ro_list = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{first_id}"),
        bearer_headers(&pat_read_only),
        None,
    )
    .await;
    assert_eq!(ro_list.status, StatusCode::OK, "{}", ro_list.text);
    let ro_patch = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/tasks/{first_id}"),
        bearer_headers(&pat_read_only),
        Some(&json!({"title": "Read only"})),
    )
    .await;
    ro_patch.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Archived project rejects mutations with 409 but allows reads.
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(project_a)
        .execute(&app.pool)
        .await
        .expect("archive project");
    let archived_create = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_a}/tasks"),
        member_session.mutation_headers(),
        Some(&json!({"title": "Archived"})),
    )
    .await;
    archived_create.assert_error(StatusCode::CONFLICT, "conflict");
    let archived_patch = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/tasks/{first_id}"),
        member_session.mutation_headers(),
        Some(&json!({"title": "Archived patch"})),
    )
    .await;
    archived_patch.assert_error(StatusCode::CONFLICT, "conflict");
    let archived_read = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_a}/tasks"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        archived_read.status,
        StatusCode::OK,
        "{}",
        archived_read.text
    );

    drop(app);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn task_queue_trigger_cancel_and_project_loop_claim_gating() {
    let Some(db) =
        migrated_test_db_or_skip("task_queue_trigger_cancel_and_project_loop_claim_gating").await
    else {
        return;
    };
    let app = TestApp::new(&db, 1024);
    let owner = seed_account(&app.pool, "queue-owner@example.test", "owner").await;
    let member = seed_account(&app.pool, "queue-member@example.test", "member").await;
    let viewer = seed_account(&app.pool, "queue-viewer@example.test", "member").await;
    let project = seed_project(&app.pool, "queue-project", owner).await;
    let other_project = seed_project(&app.pool, "queue-other", owner).await;
    add_membership(&app.pool, project, member, "member", owner).await;
    add_membership(&app.pool, project, viewer, "viewer", owner).await;
    let owner_session = login(&app, "queue-owner@example.test").await;
    let member_session = login(&app, "queue-member@example.test").await;
    let viewer_session = login(&app, "queue-viewer@example.test").await;

    let pat_queue = create_pat(
        &app.pool,
        member,
        &[project],
        &["task:read", "task:queue"],
        false,
        "queue-pat",
    )
    .await;
    let pat_read_only = create_pat(
        &app.pool,
        member,
        &[project],
        &["task:queue"],
        true,
        "queue-read-only",
    )
    .await;
    let pat_other = create_pat(
        &app.pool,
        owner,
        &[other_project],
        &["task:read", "task:queue"],
        false,
        "queue-other-pat",
    )
    .await;

    // Create task via session, then enqueue via PAT with task:queue.
    let task = create_task_via(
        &app,
        &owner_session.mutation_headers(),
        project,
        json!({"title": "Queue me", "priority": 7}),
    )
    .await;
    let task_id = task["id"].as_str().unwrap().to_owned();

    let no_scope = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task_id}/queue"),
        bearer_headers(&pat_queue),
        Some(&json!({})),
    )
    .await;
    assert_eq!(no_scope.status, StatusCode::OK, "{}", no_scope.text);
    assert_eq!(no_scope.body["task"]["status"], "ready");
    let queued_revision = no_scope.body["task"]["revision"].as_u64().unwrap();
    let expected_etag = format!("W/\"{queued_revision}\"");
    assert_eq!(no_scope.header("etag"), Some(expected_etag.as_str()));

    let stored: (String, i32) =
        sqlx::query_as("SELECT status, attempts_used FROM tasks WHERE id = $1")
            .bind(Uuid::parse_str(&task_id).unwrap())
            .fetch_one(&app.pool)
            .await
            .expect("task row");
    assert_eq!(stored, ("ready".to_owned(), 0));
    let commands: Vec<(String, String, String, serde_json::Value)> = sqlx::query_as(
        "SELECT kind, status, idempotency_key, payload FROM worker_commands WHERE task_id = $1",
    )
    .bind(Uuid::parse_str(&task_id).unwrap())
    .fetch_all(&app.pool)
    .await
    .expect("commands");
    assert_eq!(commands.len(), 1, "one run_task command enqueued");
    assert_eq!(commands[0].0, "run_task");
    assert_eq!(commands[0].1, "queued");
    assert_eq!(commands[0].2, format!("run_task:{task_id}:1"));
    assert_eq!(commands[0].3, json!({}));
    let event_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE task_id = $1 AND type = 'task.status_changed' \
         AND payload->>'to_status' = 'ready'",
    )
    .bind(Uuid::parse_str(&task_id).unwrap())
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(event_count, 1);
    let enqueued_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'queue.run_task_enqueued' \
         AND project_id = $1",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(enqueued_audit, 1);

    // Idempotent replay: same command, no duplicate events.
    let replay = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task_id}/queue"),
        bearer_headers(&pat_queue),
        Some(&json!({})),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body["task"]["revision"], queued_revision);
    let command_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM worker_commands WHERE task_id = $1")
            .bind(Uuid::parse_str(&task_id).unwrap())
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(command_count, 1);
    let event_count_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE task_id = $1 AND type = 'task.status_changed'",
    )
    .bind(Uuid::parse_str(&task_id).unwrap())
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(event_count_after, 1);

    // Queue scope / allowlist / read-only enforcement.
    let limited = create_pat(
        &app.pool,
        member,
        &[project],
        &["task:read"],
        false,
        "limited",
    )
    .await;
    let task2 = create_task_via(
        &app,
        &owner_session.mutation_headers(),
        project,
        json!({"title": "Limited queue"}),
    )
    .await;
    let task2_id = task2["id"].as_str().unwrap();
    let limited_queue = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task2_id}/queue"),
        bearer_headers(&limited),
        Some(&json!({})),
    )
    .await;
    limited_queue.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let ro_queue = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task2_id}/queue"),
        bearer_headers(&pat_read_only),
        Some(&json!({})),
    )
    .await;
    ro_queue.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let other_queue = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task2_id}/queue"),
        bearer_headers(&pat_other),
        Some(&json!({})),
    )
    .await;
    other_queue.assert_error(StatusCode::NOT_FOUND, "not_found");
    let viewer_queue = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task2_id}/queue"),
        viewer_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    viewer_queue.assert_error(StatusCode::FORBIDDEN, "forbidden");

    // Trigger seam is idempotent for ready tasks.
    let service = QueueService::new(app.pool.clone());
    let ready_task = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: None,
            title: "Direct ready trigger".to_owned(),
            description: None,
            kind: atrium_core::TaskKind::Implementation,
            priority: 0,
            role_key: None,
            acceptance_criteria: None,
            retry_guidance: None,
            actor: QueueActor::User(owner),
            now: OffsetDateTime::now_utc(),
        })
        .await
        .expect("create task via service");
    service
        .transition_task(&atrium_server::queue::TaskTransitionInput {
            task_id: ready_task.id,
            expected_status: Some(atrium_core::TaskStatus::Backlog),
            expected_revision: Some(ready_task.revision),
            to: atrium_core::TaskStatus::Ready,
            reason: None,
            attempt_budget: None,
            actor: QueueActor::User(owner),
            now: OffsetDateTime::now_utc(),
        })
        .await
        .expect("mark ready");
    let (trigger_cmd1, replay1) = atrium_server::api::enqueue_ready_task_trigger(
        &app.state,
        ready_task.id,
        QueueActor::User(owner),
        OffsetDateTime::now_utc(),
    )
    .await
    .expect("trigger 1");
    let (trigger_cmd2, replay2) = atrium_server::api::enqueue_ready_task_trigger(
        &app.state,
        ready_task.id,
        QueueActor::User(owner),
        OffsetDateTime::now_utc(),
    )
    .await
    .expect("trigger 2");
    assert_eq!(trigger_cmd1, trigger_cmd2);
    assert!(!replay1);
    assert!(replay2);

    // Claiming moves task to running and creates a run; queueing running task conflicts.
    let worker = seed_worker(&app.pool, "queue-worker-1").await;
    let claimed = service
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask, CommandKind::MergeRun],
            available_slots: 1,
            now: OffsetDateTime::now_utc(),
        })
        .await
        .expect("claim")
        .expect("command claimed");
    assert_eq!(
        claimed.command.task_id,
        Some(Uuid::parse_str(&task_id).unwrap())
    );
    let running_queue = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task_id}/queue"),
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    running_queue.assert_error(StatusCode::CONFLICT, "conflict");

    // Cancel task cancels run + active command and is idempotent.
    let cancelled = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task_id}/cancel"),
        owner_session.mutation_headers(),
        Some(&json!({"reason": "stop TEST_CancelSecret"})),
    )
    .await;
    assert_eq!(cancelled.status, StatusCode::OK, "{}", cancelled.text);
    assert_eq!(cancelled.body["task"]["status"], "cancelled");
    assert!(!cancelled.text.contains("TEST_CancelSecret"));
    let run_status: String = sqlx::query_scalar(
        "SELECT status FROM runs WHERE task_id = $1 ORDER BY attempt_number DESC LIMIT 1",
    )
    .bind(Uuid::parse_str(&task_id).unwrap())
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(run_status, "cancelled");
    let command_status: String =
        sqlx::query_scalar("SELECT status FROM worker_commands WHERE id = $1")
            .bind(claimed.command.id)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(command_status, "cancelled");
    let cancel_again = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task_id}/cancel"),
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(cancel_again.status, StatusCode::OK, "{}", cancel_again.text);
    assert_eq!(cancel_again.body["task"]["status"], "cancelled");
    let viewer_cancel = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task2_id}/cancel"),
        viewer_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    viewer_cancel.assert_error(StatusCode::FORBIDDEN, "forbidden");

    // Project loop: GET state/counts, pause/drain/resume claim gating and revision guards.
    let loop_get = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/loop"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(loop_get.status, StatusCode::OK, "{}", loop_get.text);
    assert_eq!(loop_get.body["state"], "active");
    assert_eq!(loop_get.body["project_id"], project.to_string());
    assert!(loop_get.body["counts"]["blocked"].as_u64().is_some());
    let loop_revision = loop_get.body["revision"].as_u64().expect("loop revision");

    let member_pause = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/pause"),
        member_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    member_pause.assert_error(StatusCode::FORBIDDEN, "forbidden");

    // Queue a ready task while loop is active, then pause before claim.
    let task3 = create_task_via(
        &app,
        &owner_session.mutation_headers(),
        project,
        json!({"title": "Loop gated task"}),
    )
    .await;
    let task3_id = task3["id"].as_str().unwrap().to_owned();
    let queue3 = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task3_id}/queue"),
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(queue3.status, StatusCode::OK, "{}", queue3.text);

    let pause = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/pause"),
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(pause.status, StatusCode::OK, "{}", pause.text);
    assert_eq!(pause.body["state"], "paused");
    let paused_revision = pause.body["revision"].as_u64().unwrap();
    assert_eq!(paused_revision, loop_revision + 1);
    let db_loop: (String, i64, Option<Uuid>) = sqlx::query_as(
        "SELECT state, revision, updated_by FROM project_loops WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(db_loop.0, "paused");
    assert_eq!(db_loop.1, i64::try_from(paused_revision).unwrap());
    assert_eq!(db_loop.2, Some(owner));
    let loop_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'loop.updated' \
         AND payload->>'state' = 'paused'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(loop_events, 1);
    let loop_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'loop.updated'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(loop_audits >= 1);

    let worker2 = seed_worker(&app.pool, "loop-worker").await;
    let paused_claim = service
        .claim_next(&ClaimContext {
            worker_id: worker2,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask, CommandKind::MergeRun],
            available_slots: 1,
            now: OffsetDateTime::now_utc(),
        })
        .await
        .expect("claim while paused");
    assert!(paused_claim.is_none(), "paused loop blocks claims");

    let stale_pause = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/pause"),
        owner_session.mutation_headers(),
        Some(&json!({"expected_revision": 1})),
    )
    .await;
    stale_pause.assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(
        stale_pause.body["error"]["details"]["revision"],
        paused_revision
    );

    let resume = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/resume"),
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(resume.status, StatusCode::OK, "{}", resume.text);
    assert_eq!(resume.body["state"], "active");
    let active_claim = service
        .claim_next(&ClaimContext {
            worker_id: worker2,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask, CommandKind::MergeRun],
            available_slots: 1,
            now: OffsetDateTime::now_utc(),
        })
        .await
        .expect("claim after resume");
    assert!(active_claim.is_some(), "resumed loop allows claims");
    // Cancel the claimed task to leave a clean queue for drain check.
    let _ = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task3_id}/cancel"),
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;

    let task4 = create_task_via(
        &app,
        &owner_session.mutation_headers(),
        project,
        json!({"title": "Drain gated task"}),
    )
    .await;
    let task4_id = task4["id"].as_str().unwrap().to_owned();
    let queue4 = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task4_id}/queue"),
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(queue4.status, StatusCode::OK, "{}", queue4.text);
    let drain = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/drain"),
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(drain.status, StatusCode::OK, "{}", drain.text);
    assert_eq!(drain.body["state"], "draining");
    let drain_claim = service
        .claim_next(&ClaimContext {
            worker_id: worker2,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask, CommandKind::MergeRun],
            available_slots: 1,
            now: OffsetDateTime::now_utc(),
        })
        .await
        .expect("claim while draining");
    assert!(drain_claim.is_none(), "draining loop blocks new claims");

    let start = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/start"),
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(start.status, StatusCode::OK, "{}", start.text);
    assert_eq!(start.body["state"], "active");

    // Archived project loop action conflicts; outsider GET 404.
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    let archived_pause = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/pause"),
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    archived_pause.assert_error(StatusCode::CONFLICT, "conflict");

    drop(app);
    db.cleanup().await.expect("cleanup");
}

//! P3-02 HTTP/API integration tests: auth matrix (roles, PAT scopes/read-only/allowlist, CSRF,
//! agent tokens, archived 409, project isolation), validation/error envelopes, idempotency,
//! revision conflicts, concurrency, split findings/children and secret redaction.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::unreadable_literal,
    clippy::type_complexity,
    clippy::too_many_arguments
)]

mod p2_07_support;
mod support;

use atrium_contracts::scopes::Scope;
use atrium_core::{TaskKind, TaskStatus};
use atrium_server::feedback::FeedbackService;
use atrium_server::queue::{
    CancelCommandRequest, CreateTaskInput, QueueActor, QueueService, QueueTaskRequest,
    TaskTransitionInput, transition_task_in_tx,
};
use atrium_server::tokens::{NewAgentToken, TokenKind, TokenRepository, generate_token};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use p2_07_support::{
    TestApp, add_membership, bearer_headers, create_pat, login, seed_account, seed_project,
    send_json,
};
use support::db::migrated_test_db_or_skip;

fn new_id() -> Uuid {
    Uuid::now_v7()
}

async fn create_backlog_task(
    pool: &PgPool,
    project: Uuid,
    owner: Uuid,
    title: &str,
    kind: TaskKind,
    priority: i32,
) -> Uuid {
    QueueService::new(pool.clone())
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: None,
            title: title.to_owned(),
            description: Some("P3-02 HTTP test task".to_owned()),
            kind,
            priority,
            role_key: Some("programmer".to_owned()),
            acceptance_criteria: Some("Verify passes and reviewer approves.".to_owned()),
            retry_guidance: None,
            actor: QueueActor::User(owner),
            now: OffsetDateTime::now_utc() - time::Duration::hours(2),
        })
        .await
        .expect("create task")
        .id
}

async fn create_blocked_task(pool: &PgPool, project: Uuid, owner: Uuid, title: &str) -> Uuid {
    let service = QueueService::new(pool.clone());
    let now = OffsetDateTime::now_utc() - time::Duration::hours(2);
    let task = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: None,
            title: title.to_owned(),
            description: None,
            kind: TaskKind::Implementation,
            priority: 0,
            role_key: Some("programmer".to_owned()),
            acceptance_criteria: None,
            retry_guidance: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("create task");
    let queued = service
        .queue_task(&QueueTaskRequest {
            task_id: task.id,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("queue task");
    let mut tx = pool.begin().await.expect("tx");
    transition_task_in_tx(
        &mut tx,
        &TaskTransitionInput {
            task_id: task.id,
            expected_status: Some(TaskStatus::Ready),
            expected_revision: Some(queued.task.revision),
            to: TaskStatus::Blocked,
            reason: Some("manual_block".to_owned()),
            attempt_budget: None,
            actor: QueueActor::User(owner),
            now,
        },
    )
    .await
    .expect("block task");
    tx.commit().await.expect("commit");
    service
        .cancel_command(&CancelCommandRequest {
            command_id: queued.command.id,
            reason: Some("test setup".to_owned()),
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("cancel command");
    task.id
}

async fn task_revision(pool: &PgPool, task_id: Uuid) -> u64 {
    let revision: i64 = sqlx::query_scalar("SELECT revision FROM tasks WHERE id = $1")
        .bind(task_id)
        .fetch_one(pool)
        .await
        .expect("revision");
    u64::try_from(revision).expect("revision u64")
}

async fn active_command_count(pool: &PgPool, task_id: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(task_id)
    .fetch_one(pool)
    .await
    .expect("command count")
}

async fn seed_agent_token(pool: &PgPool, created_by: Uuid, project: Uuid) -> String {
    let generated = generate_token(TokenKind::Agent).expect("agent token");
    let record = NewAgentToken {
        id: new_id(),
        name: "P3-02 HTTP Agent Token".to_owned(),
        token_hash: generated.token_hash.clone(),
        token_prefix: generated.token_prefix.clone(),
        scopes: vec![Scope::parse("worker:claim").expect("scope")],
        expires_at: None,
        project_ids: vec![project],
        team_ids: Vec::new(),
        created_by,
        created_at: OffsetDateTime::now_utc(),
    };
    TokenRepository::new(pool.clone())
        .create_agent_token(&record)
        .await
        .expect("create agent token");
    generated.token
}

async fn assert_no_secret_http(pool: &PgPool, secret: &str) {
    let events: Vec<String> = sqlx::query_scalar("SELECT payload::text FROM events")
        .fetch_all(pool)
        .await
        .expect("events");
    for row in events {
        assert!(!row.contains(secret), "event leaked secret: {row}");
    }
    let audits: Vec<String> = sqlx::query_scalar("SELECT metadata::text FROM audit_events")
        .fetch_all(pool)
        .await
        .expect("audits");
    for row in audits {
        assert!(!row.contains(secret), "audit leaked secret: {row}");
    }
    let tasks: Vec<String> = sqlx::query_scalar(
        "SELECT title || ' ' || description || ' ' || COALESCE(retry_guidance, '') || ' ' || \
         COALESCE(acceptance_criteria, '') || ' ' || COALESCE(needs_attention_reason, '') \
         FROM tasks",
    )
    .fetch_all(pool)
    .await
    .expect("tasks");
    for row in tasks {
        assert!(!row.contains(secret), "task leaked secret: {row}");
    }
}

fn mutation_with_key(session: &p2_07_support::Session, key: &str) -> HeaderMap {
    let mut headers = session.mutation_headers();
    headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_str(key).expect("key header"),
    );
    headers
}

#[tokio::test]
async fn retry_guidance_requires_the_original_session_at_the_audit_write() {
    delayed_recovery("feedback").await;
}

#[tokio::test]
async fn unblock_requires_the_original_session_at_the_audit_write() {
    delayed_recovery("unblock").await;
}

#[tokio::test]
async fn split_requires_the_original_session_at_the_audit_write() {
    delayed_recovery("split").await;
}

async fn delayed_recovery(action: &str) {
    let Some(db) = migrated_test_db_or_skip("delayed_recovery").await else {
        return;
    };
    let app = TestApp::new(&db, 4096);
    let pool = &app.pool;
    let owner = seed_account(pool, "owner@example.test", "owner").await;
    let project = seed_project(pool, "recovery", owner).await;
    let session = login(&app, "owner@example.test").await;
    let task = create_blocked_task(pool, project, owner, "Recovery").await;
    let revision = task_revision(pool, task).await;
    let path = format!("/api/v1/tasks/{task}/{action}");
    let (method, body) = match action {
        "feedback" => (
            Method::PATCH,
            json!({"expected_revision":revision, "retry_guidance":"Check the form"}),
        ),
        "split" => (
            Method::POST,
            json!({"expected_revision":revision, "children":[{"key":"form","title":"Check the form"}]}),
        ),
        _ => (
            Method::POST,
            json!({"expected_revision":revision, "reason":"Checked the form"}),
        ),
    };
    let snapshot = async || {
        sqlx::query_as::<_, (String, i64, i64, i64, i64, i64, i64)>(
            "SELECT status, revision, (SELECT count(*) FROM tasks),
               (SELECT count(*) FROM worker_commands), (SELECT count(*) FROM budget_reservations),
               (SELECT count(*) FROM events WHERE project_id=$2),
               (SELECT count(*) FROM audit_events WHERE project_id=$2) FROM tasks WHERE id=$1",
        )
        .bind(task)
        .bind(project)
        .fetch_one(pool)
        .await
        .unwrap()
    };
    let before = snapshot().await;
    let response = support::db::during_write(
        pool,
        "audit_events",
        send_json(&app, method, &path, session.mutation_headers(), Some(&body)),
        async {
            sqlx::query("UPDATE sessions SET revoked_at=now() WHERE account_id=$1 RETURNING id")
                .bind(owner)
                .fetch_one(pool)
                .await
                .unwrap();
        },
    )
    .await;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{action}");
    assert_eq!(snapshot().await, before);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn feedback_http_auth_matrix_scopes_validation_and_archived() {
    let Some(db) = migrated_test_db_or_skip("p302_http_auth_matrix_validation_archived").await
    else {
        return;
    };
    let app = TestApp::new(&db, 4096);
    let pool = app.pool.clone();
    let owner = seed_account(&pool, "p302-http-owner@example.test", "owner").await;
    let manager = seed_account(&pool, "p302-http-manager@example.test", "member").await;
    let member = seed_account(&pool, "p302-http-member@example.test", "member").await;
    let viewer = seed_account(&pool, "p302-http-viewer@example.test", "member").await;
    let tester = seed_account(&pool, "p302-http-tester@example.test", "member").await;
    let _outsider = seed_account(&pool, "p302-http-outsider@example.test", "member").await;
    let project = seed_project(&pool, "p302-http-auth", owner).await;
    let other_project = seed_project(&pool, "p302-http-other", owner).await;
    add_membership(&pool, project, manager, "manager", owner).await;
    add_membership(&pool, project, member, "member", owner).await;
    add_membership(&pool, project, viewer, "viewer", owner).await;
    add_membership(&pool, project, tester, "tester", owner).await;
    add_membership(&pool, other_project, member, "member", owner).await;

    let owner_session = login(&app, "p302-http-owner@example.test").await;
    let manager_session = login(&app, "p302-http-manager@example.test").await;
    let member_session = login(&app, "p302-http-member@example.test").await;
    let viewer_session = login(&app, "p302-http-viewer@example.test").await;
    let tester_session = login(&app, "p302-http-tester@example.test").await;
    let outsider_session = login(&app, "p302-http-outsider@example.test").await;

    let feedback_task = create_backlog_task(
        &pool,
        project,
        owner,
        "Feedback auth task",
        TaskKind::Implementation,
        0,
    )
    .await;
    let blocked_task = create_blocked_task(&pool, project, owner, "Blocked auth task").await;
    let split_parent = create_backlog_task(
        &pool,
        project,
        owner,
        "Split auth parent",
        TaskKind::Implementation,
        0,
    )
    .await;
    let feedback_url = format!("/api/v1/tasks/{feedback_task}/feedback");
    let unblock_url = format!("/api/v1/tasks/{blocked_task}/unblock");
    let split_url = format!("/api/v1/tasks/{split_parent}/split");
    let unblock_body = json!({});
    let split_body = json!({ "children": [{ "key": "child", "title": "Child task" }] });
    let patch_body = json!({ "retry_guidance": "Check the failing test" });

    // Unauthenticated requests return the shared 401 envelope.
    for (method, url, body) in [
        (Method::GET, feedback_url.as_str(), None),
        (Method::PATCH, feedback_url.as_str(), Some(&patch_body)),
        (Method::POST, unblock_url.as_str(), Some(&unblock_body)),
        (Method::POST, split_url.as_str(), Some(&split_body)),
    ] {
        let response = send_json(&app, method, url, HeaderMap::new(), body).await;
        response.assert_error(StatusCode::UNAUTHORIZED, "auth_required");
    }

    // Agent tokens are rejected on all product feedback routes.
    let agent_token = seed_agent_token(&pool, owner, project).await;
    for (method, url, body) in [
        (Method::GET, feedback_url.as_str(), None),
        (Method::PATCH, feedback_url.as_str(), Some(&patch_body)),
        (Method::POST, unblock_url.as_str(), Some(&unblock_body)),
        (Method::POST, split_url.as_str(), Some(&split_body)),
    ] {
        let response = send_json(&app, method, url, bearer_headers(&agent_token), body).await;
        response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    }

    // Non-members never see the task (404 isolation) for reads or mutations.
    for (method, url, body) in [
        (Method::GET, feedback_url.as_str(), None),
        (Method::PATCH, feedback_url.as_str(), Some(&patch_body)),
        (Method::POST, unblock_url.as_str(), Some(&unblock_body)),
        (Method::POST, split_url.as_str(), Some(&split_body)),
    ] {
        let headers = if method == Method::GET {
            outsider_session.read_headers()
        } else {
            outsider_session.mutation_headers()
        };
        let response = send_json(&app, method, url, headers, body).await;
        response.assert_error(StatusCode::NOT_FOUND, "not_found");
    }

    // Viewer/tester can read feedback but cannot mutate any feedback route.
    for session in [&viewer_session, &tester_session] {
        let response = send_json(
            &app,
            Method::GET,
            &feedback_url,
            session.read_headers(),
            None,
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        for (method, url, body) in [
            (Method::PATCH, feedback_url.as_str(), &patch_body),
            (Method::POST, unblock_url.as_str(), &unblock_body),
            (Method::POST, split_url.as_str(), &split_body),
        ] {
            let response =
                send_json(&app, method, url, session.mutation_headers(), Some(body)).await;
            response.assert_error(StatusCode::FORBIDDEN, "forbidden");
        }
    }

    // CSRF is required for cookie mutations.
    let no_csrf = send_json(
        &app,
        Method::PATCH,
        &feedback_url,
        member_session.read_headers(),
        Some(&patch_body),
    )
    .await;
    no_csrf.assert_error(StatusCode::FORBIDDEN, "csrf_failed");
    let no_csrf = send_json(
        &app,
        Method::POST,
        &unblock_url,
        member_session.read_headers(),
        Some(&unblock_body),
    )
    .await;
    no_csrf.assert_error(StatusCode::FORBIDDEN, "csrf_failed");
    let no_csrf = send_json(
        &app,
        Method::POST,
        &split_url,
        member_session.read_headers(),
        Some(&split_body),
    )
    .await;
    no_csrf.assert_error(StatusCode::FORBIDDEN, "csrf_failed");

    // Member reads feedback history with ETag; no decisions yet.
    let history = send_json(
        &app,
        Method::GET,
        &feedback_url,
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(history.status, StatusCode::OK, "{}", history.text);
    assert_eq!(history.body["task_id"], feedback_task.to_string());
    assert_eq!(history.body["task_status"], "backlog");
    assert_eq!(history.body["decisions"]["items"], json!([]));
    assert_eq!(history.body["decisions"]["has_more"], false);
    assert!(history.header("etag").is_some());

    // Query validation errors on history.
    let bad_query = send_json(
        &app,
        Method::GET,
        &format!("{feedback_url}?surprise=1"),
        member_session.read_headers(),
        None,
    )
    .await;
    bad_query.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let bad_limit = send_json(
        &app,
        Method::GET,
        &format!("{feedback_url}?limit=201"),
        member_session.read_headers(),
        None,
    )
    .await;
    bad_limit.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let bad_cursor = send_json(
        &app,
        Method::GET,
        &format!("{feedback_url}?cursor=not-a-cursor"),
        member_session.read_headers(),
        None,
    )
    .await;
    bad_cursor.assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");

    // PATCH retry guidance redacts secrets, validates bounds, supports null clearing/revision.
    let secret = "TEST_p302_http_secret";
    let token_secret = "atr_pat_TEST_p302_http_token_0123456789abcdefghij";
    let current_revision = task_revision(&pool, feedback_task).await;
    let update_body = json!({
        "retry_guidance": format!("Use password={secret} and {token_secret}"),
        "expected_revision": current_revision,
    });
    let updated = support::db::with_project_reader(
        &pool,
        project,
        feedback_task,
        send_json(
            &app,
            Method::PATCH,
            &feedback_url,
            member_session.mutation_headers(),
            Some(&update_body),
        ),
    )
    .await;
    assert_eq!(updated.status, StatusCode::OK, "{}", updated.text);
    let guidance = updated.body["task"]["retry_guidance"]
        .as_str()
        .expect("guidance");
    assert!(guidance.contains("[REDACTED]"));
    assert!(!guidance.contains(secret));
    assert!(!guidance.contains(token_secret));
    assert!(!updated.text.contains(secret));
    assert!(!updated.text.contains(token_secret));
    assert!(updated.header("etag").is_some());
    let after_update_revision = task_revision(&pool, feedback_task).await;
    assert!(after_update_revision > current_revision);

    let history = send_json(
        &app,
        Method::GET,
        &feedback_url,
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(history.status, StatusCode::OK);
    assert_eq!(history.body["task_revision"], after_update_revision);
    assert!(
        history.body["retry_guidance"]
            .as_str()
            .expect("guidance view")
            .contains("[REDACTED]")
    );
    assert!(!history.text.contains(secret));
    assert!(!history.text.contains(token_secret));

    let stale_body = json!({
        "retry_guidance": "Stale update",
        "expected_revision": current_revision,
    });
    let stale = send_json(
        &app,
        Method::PATCH,
        &feedback_url,
        member_session.mutation_headers(),
        Some(&stale_body),
    )
    .await;
    stale.assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(
        stale.body["error"]["details"]["revision"],
        after_update_revision
    );

    let mut if_match_stale_headers = member_session.mutation_headers();
    if_match_stale_headers.insert(header::IF_MATCH, HeaderValue::from_static("W/\"1\""));
    let if_match_stale = send_json(
        &app,
        Method::PATCH,
        &feedback_url,
        if_match_stale_headers,
        Some(&json!({ "retry_guidance": "Nope" })),
    )
    .await;
    if_match_stale.assert_error(StatusCode::CONFLICT, "revision_conflict");

    let clear = send_json(
        &app,
        Method::PATCH,
        &feedback_url,
        member_session.mutation_headers(),
        Some(&json!({ "retry_guidance": null })),
    )
    .await;
    assert_eq!(clear.status, StatusCode::OK, "{}", clear.text);
    assert!(clear.body["task"].get("retry_guidance").is_none());

    let missing_field = send_json(
        &app,
        Method::PATCH,
        &feedback_url,
        member_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    missing_field.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        missing_field.body["error"]["details"]["issues"][0]["path"],
        ""
    );
    let too_long = "x".repeat(16_001);
    let too_long = send_json(
        &app,
        Method::PATCH,
        &feedback_url,
        member_session.mutation_headers(),
        Some(&json!({ "retry_guidance": too_long })),
    )
    .await;
    too_long.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        too_long.body["error"]["details"]["issues"][0]["path"],
        "/retry_guidance"
    );
    let unknown = send_json(
        &app,
        Method::PATCH,
        &feedback_url,
        member_session.mutation_headers(),
        Some(&json!({ "retry_guidance": "ok", "extra": 1 })),
    )
    .await;
    unknown.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let mut wrong_type = member_session.mutation_headers();
    wrong_type.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain"));
    let wrong_type = p2_07_support::send(
        &app,
        Method::PATCH,
        &feedback_url,
        wrong_type,
        Some(br#"{"retry_guidance":"ok"}"#.to_vec()),
    )
    .await;
    wrong_type.assert_error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_media_type");

    // Member unblock/manager split/owner read succeed with mutation headers.
    let unblocked = send_json(
        &app,
        Method::POST,
        &unblock_url,
        member_session.mutation_headers(),
        Some(&unblock_body),
    )
    .await;
    assert_eq!(unblocked.status, StatusCode::OK, "{}", unblocked.text);
    assert_eq!(unblocked.body["task"]["status"], "ready");
    assert_eq!(unblocked.body["reset_signature_streak"], false);
    assert!(unblocked.body["next_command_id"].is_string());
    assert_eq!(active_command_count(&pool, blocked_task).await, 1);

    let manager_split = send_json(
        &app,
        Method::POST,
        &split_url,
        manager_session.mutation_headers(),
        Some(&split_body),
    )
    .await;
    assert_eq!(
        manager_split.status,
        StatusCode::OK,
        "{}",
        manager_split.text
    );
    assert_eq!(manager_split.body["children"].as_array().unwrap().len(), 1);
    assert_eq!(
        manager_split.body["children"][0]["task"]["parent_id"],
        split_parent.to_string()
    );

    // Global owner (implicit project admin without membership) can use all feedback routes.
    let owner_history = send_json(
        &app,
        Method::GET,
        &feedback_url,
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        owner_history.status,
        StatusCode::OK,
        "{}",
        owner_history.text
    );
    let owner_patch = send_json(
        &app,
        Method::PATCH,
        &feedback_url,
        owner_session.mutation_headers(),
        Some(&json!({ "retry_guidance": "Owner guidance" })),
    )
    .await;
    assert_eq!(owner_patch.status, StatusCode::OK, "{}", owner_patch.text);
    let owner_blocked = create_blocked_task(&pool, project, owner, "Owner blocked").await;
    let owner_unblock = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{owner_blocked}/unblock"),
        owner_session.mutation_headers(),
        Some(&unblock_body),
    )
    .await;
    assert_eq!(
        owner_unblock.status,
        StatusCode::OK,
        "{}",
        owner_unblock.text
    );
    let owner_parent = create_backlog_task(
        &pool,
        project,
        owner,
        "Owner split parent",
        TaskKind::Implementation,
        0,
    )
    .await;
    let owner_split = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{owner_parent}/split"),
        owner_session.mutation_headers(),
        Some(&split_body),
    )
    .await;
    assert_eq!(owner_split.status, StatusCode::OK, "{}", owner_split.text);

    // PAT scope/allowlist/read-only matrix.
    let read_pat = create_pat(
        &pool,
        member,
        &[project],
        &["task:read"],
        false,
        "p302-read",
    )
    .await;
    let read_headers = bearer_headers(&read_pat);
    let response = send_json(&app, Method::GET, &feedback_url, read_headers.clone(), None).await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    for (method, url, body) in [
        (Method::PATCH, feedback_url.as_str(), &patch_body),
        (Method::POST, unblock_url.as_str(), &unblock_body),
        (Method::POST, split_url.as_str(), &split_body),
    ] {
        let response = send_json(&app, method, url, read_headers.clone(), Some(body)).await;
        response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    }

    let write_parent = create_backlog_task(
        &pool,
        project,
        owner,
        "PAT write split parent",
        TaskKind::Implementation,
        0,
    )
    .await;
    let write_blocked = create_blocked_task(&pool, project, owner, "PAT write blocked").await;
    let write_pat = create_pat(
        &pool,
        member,
        &[project],
        &["task:write"],
        false,
        "p302-write",
    )
    .await;
    let write_headers = bearer_headers(&write_pat);
    let response = send_json(
        &app,
        Method::PATCH,
        &feedback_url,
        write_headers.clone(),
        Some(&json!({ "retry_guidance": "PAT guidance" })),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{write_parent}/split"),
        write_headers.clone(),
        Some(&split_body),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{write_blocked}/unblock"),
        write_headers.clone(),
        Some(&unblock_body),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let response = send_json(&app, Method::GET, &feedback_url, write_headers, None).await;
    response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    let review_pat = create_pat(
        &pool,
        member,
        &[project],
        &["task:review"],
        false,
        "p302-review",
    )
    .await;
    let review_headers = bearer_headers(&review_pat);
    let review_blocked = create_blocked_task(&pool, project, owner, "PAT review blocked").await;
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{review_blocked}/unblock"),
        review_headers.clone(),
        Some(&unblock_body),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let response = send_json(
        &app,
        Method::PATCH,
        &feedback_url,
        review_headers.clone(),
        Some(&patch_body),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{write_parent}/split"),
        review_headers,
        Some(&split_body),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    let readonly_pat = create_pat(
        &pool,
        member,
        &[project],
        &["task:read", "task:write", "task:review"],
        true,
        "p302-readonly",
    )
    .await;
    let readonly_headers = bearer_headers(&readonly_pat);
    let response = send_json(
        &app,
        Method::GET,
        &feedback_url,
        readonly_headers.clone(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let readonly_blocked = create_blocked_task(&pool, project, owner, "PAT readonly blocked").await;
    let readonly_parent = create_backlog_task(
        &pool,
        project,
        owner,
        "PAT readonly split parent",
        TaskKind::Implementation,
        0,
    )
    .await;
    let readonly_urls = [
        (Method::PATCH, feedback_url.clone(), patch_body.clone()),
        (
            Method::POST,
            format!("/api/v1/tasks/{readonly_blocked}/unblock"),
            unblock_body.clone(),
        ),
        (
            Method::POST,
            format!("/api/v1/tasks/{readonly_parent}/split"),
            split_body.clone(),
        ),
    ];
    for (method, url, body) in readonly_urls {
        let response = send_json(&app, method, &url, readonly_headers.clone(), Some(&body)).await;
        response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    }
    let readonly_task = QueueService::new(pool.clone())
        .get_task(readonly_blocked)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(readonly_task.status, TaskStatus::Blocked);

    let wrong_project_pat = create_pat(
        &pool,
        member,
        &[other_project],
        &["task:read", "task:write", "task:review"],
        false,
        "p302-wrong-project",
    )
    .await;
    let wrong_headers = bearer_headers(&wrong_project_pat);
    for (method, url, body) in [
        (Method::GET, feedback_url.as_str(), None),
        (Method::PATCH, feedback_url.as_str(), Some(&patch_body)),
        (Method::POST, unblock_url.as_str(), Some(&unblock_body)),
        (Method::POST, split_url.as_str(), Some(&split_body)),
    ] {
        let response = send_json(&app, method, url, wrong_headers.clone(), body).await;
        response.assert_error(StatusCode::NOT_FOUND, "not_found");
    }

    let viewer_pat = create_pat(
        &pool,
        viewer,
        &[project],
        &["task:read", "task:write", "task:review"],
        false,
        "p302-viewer-pat",
    )
    .await;
    let response = send_json(
        &app,
        Method::PATCH,
        &feedback_url,
        bearer_headers(&viewer_pat),
        Some(&patch_body),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "forbidden");

    // Archived projects stay readable but reject all feedback mutations with 409 conflict.
    let archived_project = seed_project(&pool, "p302-http-archived", owner).await;
    let archived_task = create_backlog_task(
        &pool,
        archived_project,
        owner,
        "Archived feedback task",
        TaskKind::Implementation,
        0,
    )
    .await;
    let archived_blocked =
        create_blocked_task(&pool, archived_project, owner, "Archived blocked").await;
    let archived_parent = create_backlog_task(
        &pool,
        archived_project,
        owner,
        "Archived split parent",
        TaskKind::Implementation,
        0,
    )
    .await;
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(archived_project)
        .execute(&pool)
        .await
        .expect("archive project");
    let archived_headers = member_session.read_headers();
    // member is not a member of archived_project; add membership and re-login is unnecessary
    // because membership is checked per request, but use a fresh membership for this project.
    add_membership(&pool, archived_project, member, "member", owner).await;
    let response = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{archived_task}/feedback"),
        archived_headers.clone(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    for (method, url, body) in [
        (
            Method::PATCH,
            format!("/api/v1/tasks/{archived_task}/feedback"),
            json!({ "retry_guidance": "Archived" }),
        ),
        (
            Method::POST,
            format!("/api/v1/tasks/{archived_blocked}/unblock"),
            json!({}),
        ),
        (
            Method::POST,
            format!("/api/v1/tasks/{archived_parent}/split"),
            split_body.clone(),
        ),
    ] {
        let response = send_json(
            &app,
            method,
            &url,
            member_session.mutation_headers(),
            Some(&body),
        )
        .await;
        response.assert_error(StatusCode::CONFLICT, "conflict");
    }

    assert_no_secret_http(&pool, secret).await;
    assert_no_secret_http(&pool, token_secret).await;
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn unblock_http_idempotency_revision_validation_and_concurrency() {
    let Some(db) = migrated_test_db_or_skip("p302_http_unblock_idempotency_concurrency").await
    else {
        return;
    };
    let app = TestApp::new(&db, 4096);
    let pool = app.pool.clone();
    let owner = seed_account(&pool, "p302-http-unblock-owner@example.test", "owner").await;
    let member = seed_account(&pool, "p302-http-unblock-member@example.test", "member").await;
    let project = seed_project(&pool, "p302-http-unblock", owner).await;
    add_membership(&pool, project, member, "member", owner).await;
    let member_session = login(&app, "p302-http-unblock-member@example.test").await;

    let blocked = create_blocked_task(&pool, project, owner, "Unblock HTTP").await;
    let url = format!("/api/v1/tasks/{blocked}/unblock");

    let too_many = send_json(
        &app,
        Method::POST,
        &url,
        member_session.mutation_headers(),
        Some(&json!({ "grant_extra_attempts": 26 })),
    )
    .await;
    too_many.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        too_many.body["error"]["details"]["issues"][0]["path"],
        "/grant_extra_attempts"
    );
    let long_reason = "r".repeat(1001);
    let long_reason = send_json(
        &app,
        Method::POST,
        &url,
        member_session.mutation_headers(),
        Some(&json!({ "reason": long_reason })),
    )
    .await;
    long_reason.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        long_reason.body["error"]["details"]["issues"][0]["path"],
        "/reason"
    );

    // Stale revision / conflicting If-Match are rejected with current revision details.
    let revision = task_revision(&pool, blocked).await;
    let stale = send_json(
        &app,
        Method::POST,
        &url,
        member_session.mutation_headers(),
        Some(&json!({ "expected_revision": revision + 3 })),
    )
    .await;
    stale.assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(stale.body["error"]["details"]["revision"], revision);
    let mut mismatch_headers = member_session.mutation_headers();
    mismatch_headers.insert(header::IF_MATCH, HeaderValue::from_static("W/\"1\""));
    let mismatch = send_json(
        &app,
        Method::POST,
        &url,
        mismatch_headers,
        Some(&json!({ "expected_revision": revision })),
    )
    .await;
    mismatch.assert_error(StatusCode::CONFLICT, "revision_conflict");

    // Explicit grant with reason redacts the audit note.
    let secret = "TEST_p302_unblock_reason_secret";
    let response = support::db::with_project_reader(
        &pool,
        project,
        blocked,
        send_json(
            &app,
            Method::POST,
            &url,
            member_session.mutation_headers(),
            Some(&json!({
                "grant_extra_attempts": 2,
                "reason": format!("Human checked password={secret}"),
                "expected_revision": revision,
            })),
        ),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["task"]["status"], "ready");
    assert_eq!(response.body["granted_extra_attempts"], 2);
    assert_eq!(response.body["task"]["max_attempts"], 7);
    assert_eq!(response.body["task"]["attempts_used"], 0);
    assert!(response.header("x-atrium-idempotent-replay").is_none());
    assert_no_secret_http(&pool, secret).await;

    // Unblock on a non-blocked task conflicts.
    let conflict = send_json(
        &app,
        Method::POST,
        &url,
        member_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    conflict.assert_error(StatusCode::CONFLICT, "conflict");

    // Idempotency replay returns the same result and marks the replay header.
    let idempotent_task = create_blocked_task(&pool, project, owner, "Unblock idempotent").await;
    let idempotent_url = format!("/api/v1/tasks/{idempotent_task}/unblock");
    let body = json!({
        "reset_signature_streak": true,
        "grant_extra_attempts": 1,
        "reason": "Idempotent unblock",
    });
    let first = send_json(
        &app,
        Method::POST,
        &idempotent_url,
        mutation_with_key(&member_session, "p302-http-unblock-key"),
        Some(&body),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    assert!(first.header("x-atrium-idempotent-replay").is_none());
    let command_id = first.body["next_command_id"]
        .as_str()
        .expect("next command id")
        .to_owned();
    let replay = send_json(
        &app,
        Method::POST,
        &idempotent_url,
        mutation_with_key(&member_session, "p302-http-unblock-key"),
        Some(&body),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(replay.body["next_command_id"], command_id);
    assert_eq!(replay.body, first.body);
    assert_eq!(active_command_count(&pool, idempotent_task).await, 1);
    let events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE task_id = $1 AND type = 'task.unblocked'",
    )
    .bind(idempotent_task)
    .fetch_one(&pool)
    .await
    .expect("events");
    assert_eq!(events, 1);

    let conflicting_body = json!({
        "reset_signature_streak": false,
        "grant_extra_attempts": 1,
        "reason": "Idempotent unblock",
    });
    let conflict = send_json(
        &app,
        Method::POST,
        &idempotent_url,
        mutation_with_key(&member_session, "p302-http-unblock-key"),
        Some(&conflicting_body),
    )
    .await;
    conflict.assert_error(StatusCode::CONFLICT, "idempotency_conflict");

    // Concurrent HTTP requests: one wins, one conflicts without a key.
    let concurrent_task = create_blocked_task(&pool, project, owner, "Unblock concurrent").await;
    let concurrent_url = format!("/api/v1/tasks/{concurrent_task}/unblock");
    let headers_a = member_session.mutation_headers();
    let headers_b = member_session.mutation_headers();
    let body = json!({});
    let (left, right) = tokio::join!(
        send_json(&app, Method::POST, &concurrent_url, headers_a, Some(&body)),
        send_json(&app, Method::POST, &concurrent_url, headers_b, Some(&body))
    );
    let mut statuses = [left.status, right.status];
    statuses.sort();
    assert_eq!(
        statuses,
        [StatusCode::OK, StatusCode::CONFLICT],
        "left={} right={}",
        left.text,
        right.text
    );
    assert_eq!(active_command_count(&pool, concurrent_task).await, 1);

    // Concurrent HTTP requests with the same key both succeed with one replay.
    let shared_task = create_blocked_task(&pool, project, owner, "Unblock concurrent shared").await;
    let shared_url = format!("/api/v1/tasks/{shared_task}/unblock");
    let headers_a = mutation_with_key(&member_session, "p302-http-shared-key");
    let headers_b = mutation_with_key(&member_session, "p302-http-shared-key");
    let (left, right) = tokio::join!(
        send_json(&app, Method::POST, &shared_url, headers_a, Some(&body)),
        send_json(&app, Method::POST, &shared_url, headers_b, Some(&body))
    );
    assert_eq!(left.status, StatusCode::OK, "{}", left.text);
    assert_eq!(right.status, StatusCode::OK, "{}", right.text);
    let left_replay = left.header("x-atrium-idempotent-replay") == Some("true");
    let right_replay = right.header("x-atrium-idempotent-replay") == Some("true");
    assert_ne!(left_replay, right_replay);
    assert_eq!(left.body["next_command_id"], right.body["next_command_id"]);
    assert_eq!(active_command_count(&pool, shared_task).await, 1);
    let shared_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE task_id = $1 AND type = 'task.unblocked'",
    )
    .bind(shared_task)
    .fetch_one(&pool)
    .await
    .expect("events");
    assert_eq!(shared_events, 1);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn split_http_validation_idempotency_revisions_findings_and_children() {
    let Some(db) = migrated_test_db_or_skip("p302_http_split_validation_idempotency").await else {
        return;
    };
    let app = TestApp::new(&db, 4096);
    let pool = app.pool.clone();
    let owner = seed_account(&pool, "p302-http-split-owner@example.test", "owner").await;
    let member = seed_account(&pool, "p302-http-split-member@example.test", "member").await;
    let project = seed_project(&pool, "p302-http-split", owner).await;
    let other_project = seed_project(&pool, "p302-http-split-other", owner).await;
    add_membership(&pool, project, member, "member", owner).await;
    add_membership(&pool, other_project, member, "member", owner).await;
    let member_session = login(&app, "p302-http-split-member@example.test").await;

    let parent_id = create_backlog_task(
        &pool,
        project,
        owner,
        "Split parent",
        TaskKind::Implementation,
        6,
    )
    .await;
    let url = format!("/api/v1/tasks/{parent_id}/split");
    let secret = "TEST_p302_split_http_secret";
    let token_secret = "atr_pat_TEST_p302_split_http_token_0123456789abcdefghij";

    let no_csrf = send_json(
        &app,
        Method::POST,
        &url,
        member_session.read_headers(),
        Some(&json!({})),
    )
    .await;
    no_csrf.assert_error(StatusCode::FORBIDDEN, "csrf_failed");

    let empty = send_json(
        &app,
        Method::POST,
        &url,
        member_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    empty.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        empty.body["error"]["details"]["issues"][0]["path"],
        "/children"
    );

    let both = send_json(
        &app,
        Method::POST,
        &url,
        member_session.mutation_headers(),
        Some(&json!({
            "children": [{ "key": "a", "title": "Child A" }],
            "findings": [{
                "file": "src/lib.rs",
                "line": 1,
                "severity": "major",
                "message": "Fix it"
            }]
        })),
    )
    .await;
    both.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(
        both.body["error"]["details"]["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|issue| issue["path"] == "/findings")
    );

    let too_many_children: Vec<Value> = (0..=20)
        .map(|index| json!({ "key": format!("k{index}"), "title": format!("Child {index}") }))
        .collect();
    let too_many = send_json(
        &app,
        Method::POST,
        &url,
        member_session.mutation_headers(),
        Some(&json!({ "children": too_many_children })),
    )
    .await;
    too_many.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    let unknown = send_json(
        &app,
        Method::POST,
        &url,
        member_session.mutation_headers(),
        Some(&json!({
            "children": [{ "key": "a", "title": "Child A" }],
            "surprise": true
        })),
    )
    .await;
    unknown.assert_error(StatusCode::BAD_REQUEST, "malformed_request");

    let design_child = send_json(
        &app,
        Method::POST,
        &url,
        member_session.mutation_headers(),
        Some(&json!({
            "children": [{
                "key": "design",
                "title": "Design child",
                "kind": "design_study"
            }]
        })),
    )
    .await;
    design_child.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(
        design_child.body["error"]["details"]["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|issue| issue["path"] == "/children/0/kind")
    );

    let duplicate = send_json(
        &app,
        Method::POST,
        &url,
        member_session.mutation_headers(),
        Some(&json!({
            "children": [
                { "key": "dup", "title": "One" },
                { "key": "DUP", "title": "Two" }
            ]
        })),
    )
    .await;
    duplicate.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(
        duplicate.body["error"]["details"]["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|issue| issue["path"] == "/children/1/key")
    );

    let design_parent = create_backlog_task(
        &pool,
        project,
        owner,
        "Design parent",
        TaskKind::DesignStudy,
        0,
    )
    .await;
    let design_parent_response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{design_parent}/split"),
        member_session.mutation_headers(),
        Some(&json!({ "children": [{ "key": "a", "title": "Child" }] })),
    )
    .await;
    design_parent_response.assert_error(StatusCode::CONFLICT, "conflict");

    let revision = task_revision(&pool, parent_id).await;
    let stale = send_json(
        &app,
        Method::POST,
        &url,
        member_session.mutation_headers(),
        Some(&json!({
            "children": [{ "key": "a", "title": "Child" }],
            "expected_revision": revision + 10
        })),
    )
    .await;
    stale.assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(stale.body["error"]["details"]["revision"], revision);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM tasks WHERE parent_id = $1")
            .bind(parent_id)
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );

    // Successful split with unsorted keys, redaction and idempotency replay.
    let body = json!({
        "children": [
            {
                "key": "B-Custom",
                "title": format!("Second child {token_secret}"),
                "description": format!("Description password={secret}"),
                "priority": 2
            },
            {
                "key": "a-first",
                "title": "First child",
                "kind": "visual_task",
                "priority": 9,
                "acceptance_criteria": "Visual proof must not bypass review."
            }
        ],
        "expected_revision": revision
    });
    let headers = mutation_with_key(&member_session, "p302-http-split-key");
    let created = support::db::with_project_reader(
        &pool,
        project,
        parent_id,
        send_json(&app, Method::POST, &url, headers, Some(&body)),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    assert!(created.header("x-atrium-idempotent-replay").is_none());
    assert_eq!(created.body["parent"]["id"], parent_id.to_string());
    assert_eq!(created.body["parent_derived_status"], "backlog");
    assert_eq!(created.body["parent"]["status"], "backlog");
    // Two open dialogs (or a lost response) cannot apply a second unkeyed split
    // against the same parent revision, even if its status is still Backlog.
    let duplicate = send_json(
        &app,
        Method::POST,
        &url,
        member_session.mutation_headers(),
        Some(&body),
    )
    .await;
    duplicate.assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(created.body["parent"]["revision"], revision + 1);
    assert_eq!(task_revision(&pool, parent_id).await, revision + 1);
    let children = created.body["children"].as_array().expect("children");
    assert_eq!(children.len(), 2);
    assert_eq!(children[0]["key"], "a-first");
    assert_eq!(children[1]["key"], "b-custom");
    let first_child_id = children[0]["task"]["id"]
        .as_str()
        .expect("child id")
        .to_owned();
    let second_child_id = children[1]["task"]["id"]
        .as_str()
        .expect("child id")
        .to_owned();
    assert_eq!(children[0]["task"]["status"], "backlog");
    assert_eq!(children[0]["task"]["parent_id"], parent_id.to_string());
    assert_eq!(children[0]["task"]["priority"], 9);
    assert_eq!(children[0]["task"]["kind"], "visual_task");
    assert_eq!(children[0]["task"]["role_key"], "programmer");
    assert_eq!(children[1]["task"]["priority"], 2);
    let child_title = children[1]["task"]["title"].as_str().expect("title");
    assert!(child_title.contains("[REDACTED]"));
    assert!(!created.text.contains(token_secret));
    assert!(!created.text.contains(secret));
    let child_description = children[1]["task"]["description"]
        .as_str()
        .expect("child description");
    assert!(child_description.contains("[REDACTED]"));
    assert!(!child_description.contains(secret));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM tasks WHERE parent_id = $1")
            .bind(parent_id)
            .fetch_one(&pool)
            .await
            .unwrap(),
        2
    );

    let replay = send_json(
        &app,
        Method::POST,
        &url,
        mutation_with_key(&member_session, "p302-http-split-key"),
        Some(&body),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(replay.body, created.body);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM tasks WHERE parent_id = $1")
            .bind(parent_id)
            .fetch_one(&pool)
            .await
            .unwrap(),
        2
    );
    let split_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE task_id = $1 AND type = 'task.split'",
    )
    .bind(parent_id)
    .fetch_one(&pool)
    .await
    .expect("split events");
    assert_eq!(split_events, 1);
    let split_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE target_id = $1 AND action = 'task.split_created'",
    )
    .bind(parent_id)
    .fetch_one(&pool)
    .await
    .expect("split audit");
    assert_eq!(split_audits, 1);

    let conflict = send_json(
        &app,
        Method::POST,
        &url,
        mutation_with_key(&member_session, "p302-http-split-key"),
        Some(&json!({ "children": [{ "key": "other", "title": "Other" }] })),
    )
    .await;
    conflict.assert_error(StatusCode::CONFLICT, "idempotency_conflict");

    // If-Match works for split revisions.
    let if_match_parent = create_backlog_task(
        &pool,
        project,
        owner,
        "If-Match parent",
        TaskKind::Implementation,
        0,
    )
    .await;
    let if_match_revision = task_revision(&pool, if_match_parent).await;
    let mut if_match_headers = member_session.mutation_headers();
    if_match_headers.insert(
        header::IF_MATCH,
        HeaderValue::from_str(&format!("W/\"{if_match_revision}\"")).expect("etag"),
    );
    let if_match_response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{if_match_parent}/split"),
        if_match_headers,
        Some(&json!({ "children": [{ "key": "a", "title": "If-Match child" }] })),
    )
    .await;
    assert_eq!(
        if_match_response.status,
        StatusCode::OK,
        "{}",
        if_match_response.text
    );

    // Findings split produces stable sorted keys and redacted children.
    let findings_parent = create_backlog_task(
        &pool,
        project,
        owner,
        "Findings parent",
        TaskKind::Implementation,
        0,
    )
    .await;
    let findings = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{findings_parent}/split"),
        member_session.mutation_headers(),
        Some(&json!({
            "findings": [
                {
                    "file": "src/ui.rs",
                    "line": 20,
                    "severity": "major",
                    "message": format!("Rename variable {token_secret}")
                },
                {
                    "file": "src/parser.rs",
                    "line": 4,
                    "severity": "blocker",
                    "message": format!("Panic on empty input password={secret}")
                }
            ]
        })),
    )
    .await;
    assert_eq!(findings.status, StatusCode::OK, "{}", findings.text);
    let finding_children = findings.body["children"]
        .as_array()
        .expect("findings children");
    assert_eq!(finding_children.len(), 2);
    let keys: Vec<&str> = finding_children
        .iter()
        .map(|child| child["key"].as_str().expect("key"))
        .collect();
    let mut sorted = keys.clone();
    sorted.sort_unstable();
    assert_eq!(keys, sorted);
    assert!(keys.iter().all(|key| key.starts_with("finding-")));
    assert!(!findings.text.contains(secret));
    assert!(!findings.text.contains(token_secret));

    // Split children are ordinary tasks that can be queued through the normal API.
    let child_id = Uuid::parse_str(&first_child_id).expect("child uuid");
    let second_id = Uuid::parse_str(&second_child_id).expect("second child uuid");
    let queued_child = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{child_id}/queue"),
        member_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(queued_child.status, StatusCode::OK, "{}", queued_child.text);
    assert_eq!(queued_child.body["task"]["status"], "ready");
    assert_eq!(
        queued_child.body["task"]["parent_id"],
        parent_id.to_string()
    );
    assert_eq!(active_command_count(&pool, child_id).await, 1);
    let second_row = sqlx::query("SELECT status FROM tasks WHERE id = $1")
        .bind(second_id)
        .fetch_one(&pool)
        .await
        .expect("second child row");
    assert_eq!(second_row.get::<String, _>("status"), "backlog");

    assert_no_secret_http(&pool, secret).await;
    assert_no_secret_http(&pool, token_secret).await;

    // Verify the service read model sees the split goal tree.
    let history = FeedbackService::new(pool.clone())
        .feedback_history(
            parent_id,
            &atrium_contracts::feedback::FeedbackHistoryQuery::default(),
        )
        .await
        .expect("history");
    // Exactly one split advanced the parent; the stale request, keyed replay
    // and subsequent queueing of a child left the parent at that revision.
    assert_eq!(history.task_revision, revision + 1);
    assert_eq!(history.unblock_guidance, None);
    db.cleanup().await.expect("cleanup");
}

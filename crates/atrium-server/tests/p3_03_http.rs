//! P3-03 board HTTP API integration tests: auth/role/PAT/agent/archived matrix, contract errors
//! and envelopes, counts==cards invariants, search/expand/filter behavior, pagination, snapshot
//! sequence consistency and the task children endpoint.

#![allow(
    clippy::assert_is_empty,
    clippy::similar_names,
    clippy::too_many_arguments,
    clippy::too_many_lines
)]

mod p2_07_support;
mod support;

use atrium_contracts::scopes::Scope;
use atrium_server::tokens::{NewAgentToken, TokenKind, TokenRepository, generate_token};
use axum::http::{HeaderMap, Method, StatusCode};
use serde_json::{Value, json};
use time::OffsetDateTime;
use uuid::Uuid;

use p2_07_support::{
    Session, TestApp, TestResponse, add_membership, bearer_headers, create_pat, login,
    seed_account, seed_project, send_json,
};
use support::db::migrated_test_db_or_skip;

fn id(value: &Value) -> Uuid {
    Uuid::parse_str(value["id"].as_str().expect("task id")).expect("task uuid")
}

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

fn timestamp(ms: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000).expect("timestamp")
}

async fn set_task_state(
    app: &TestApp,
    task: Uuid,
    status: &str,
    kind: Option<&str>,
    priority: Option<i32>,
    attention: Option<&str>,
    created_at_ms: i64,
    revision: i64,
) {
    sqlx::query(
        "UPDATE tasks SET status = $2, kind = COALESCE($3, kind), priority = COALESCE($4, priority), \
         needs_attention_reason = $5, created_at = $6, updated_at = $6, revision = $7 WHERE id = $1",
    )
    .bind(task)
    .bind(status)
    .bind(kind)
    .bind(priority)
    .bind(attention)
    .bind(timestamp(created_at_ms))
    .bind(revision)
    .execute(&app.pool)
    .await
    .expect("update task fixture state");
}

struct BoardFixture {
    root: Uuid,
    child_running: Uuid,
    child_blocked: Uuid,
    child_done: Uuid,
    leaf_ready: Uuid,
    leaf_backlog: Uuid,
    leaf_blocked: Uuid,
    leaf_done: Uuid,
    leaf_cancelled: Uuid,
    other_task: Uuid,
}

async fn build_board_fixture(
    app: &TestApp,
    owner_session: &Session,
    project_a: Uuid,
    project_b: Uuid,
) -> BoardFixture {
    let owner_headers = owner_session.mutation_headers();
    let root = id(&create_task_via(
        app,
        &owner_headers,
        project_a,
        json!({"title": "Ship feature", "description": "Goal description", "priority": 5}),
    )
    .await);
    let child_running = id(&create_task_via(
        app,
        &owner_headers,
        project_a,
        json!({"title": "Checkout running child", "parent_id": root}),
    )
    .await);
    let child_blocked = id(&create_task_via(
        app,
        &owner_headers,
        project_a,
        json!({"title": "Blocked child", "parent_id": root}),
    )
    .await);
    let child_done = id(&create_task_via(
        app,
        &owner_headers,
        project_a,
        json!({"title": "Checkout done child", "parent_id": root}),
    )
    .await);
    let leaf_ready = id(&create_task_via(
        app,
        &owner_headers,
        project_a,
        json!({
            "title": "Receipt export",
            "description": "Handles tax receipts",
            "priority": 2
        }),
    )
    .await);
    let leaf_backlog = id(
        &create_task_via(
            app,
            &owner_headers,
            project_a,
            json!({"title": "Second backlog", "description": "contains Widget", "kind": "audit", "priority": 1}),
        )
        .await,
    );
    let leaf_blocked = id(&create_task_via(
        app,
        &owner_headers,
        project_a,
        json!({"title": "Needs human", "description": "blocked item", "priority": 9}),
    )
    .await);
    let leaf_done = id(&create_task_via(
        app,
        &owner_headers,
        project_a,
        json!({"title": "Finished audit", "kind": "audit"}),
    )
    .await);
    let leaf_cancelled = id(&create_task_via(
        app,
        &owner_headers,
        project_a,
        json!({"title": "Cancelled work"}),
    )
    .await);
    let other_task = id(&create_task_via(
        app,
        &owner_headers,
        project_b,
        json!({"title": "Other project secret"}),
    )
    .await);

    set_task_state(app, root, "backlog", None, Some(5), None, 1_000, 1).await;
    set_task_state(app, child_running, "running", None, None, None, 4_000, 2).await;
    set_task_state(
        app,
        child_blocked,
        "blocked",
        None,
        None,
        Some("Retry budget exhausted."),
        2_000,
        2,
    )
    .await;
    set_task_state(app, child_done, "done", None, None, None, 3_000, 2).await;
    set_task_state(app, leaf_ready, "ready", None, Some(2), None, 6_000, 2).await;
    set_task_state(
        app,
        leaf_backlog,
        "backlog",
        Some("audit"),
        Some(1),
        None,
        7_000,
        1,
    )
    .await;
    set_task_state(
        app,
        leaf_blocked,
        "blocked",
        None,
        Some(9),
        Some("Manual review required"),
        8_000,
        2,
    )
    .await;
    set_task_state(
        app,
        leaf_done,
        "done",
        Some("audit"),
        Some(0),
        None,
        9_000,
        2,
    )
    .await;
    set_task_state(
        app,
        leaf_cancelled,
        "cancelled",
        None,
        Some(0),
        None,
        10_000,
        2,
    )
    .await;
    set_task_state(app, other_task, "ready", None, Some(0), None, 11_000, 2).await;

    BoardFixture {
        root,
        child_running,
        child_blocked,
        child_done,
        leaf_ready,
        leaf_backlog,
        leaf_blocked,
        leaf_done,
        leaf_cancelled,
        other_task,
    }
}

async fn max_project_seq(pool: &sqlx::PgPool, project: Uuid) -> u64 {
    let seq: Option<i64> = sqlx::query_scalar("SELECT MAX(seq) FROM events WHERE project_id = $1")
        .bind(project)
        .fetch_one(pool)
        .await
        .expect("max seq");
    u64::try_from(seq.unwrap_or(0)).expect("seq")
}

async fn seed_agent_token(pool: &sqlx::PgPool, created_by: Uuid, project: Uuid) -> String {
    let generated = generate_token(TokenKind::Agent).expect("agent token");
    let record = NewAgentToken {
        id: Uuid::now_v7(),
        name: "P3-03 board agent token".to_owned(),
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

fn assert_snapshot_envelope(response: &TestResponse) {
    for field in [
        "project_id",
        "revision",
        "as_of_seq",
        "server_time",
        "counts",
        "total_count",
        "items",
        "has_more",
    ] {
        assert!(
            response.body.get(field).is_some(),
            "missing {field}: {}",
            response.text
        );
    }
    let counts = &response.body["counts"];
    let sum = counts["backlog"].as_u64().unwrap()
        + counts["queued"].as_u64().unwrap()
        + counts["in_progress"].as_u64().unwrap()
        + counts["failed"].as_u64().unwrap()
        + counts["done"].as_u64().unwrap()
        + counts["cancelled"].as_u64().unwrap();
    assert_eq!(counts["total"].as_u64().unwrap(), sum);
    assert_eq!(response.body["total_count"].as_u64().unwrap(), sum);
    assert_eq!(response.body["revision"], response.body["as_of_seq"]);
    assert_eq!(
        response.body["has_more"],
        response.body["next_cursor"].is_string()
    );
}

fn assert_count_matches_items(response: &TestResponse, tab: &str) {
    let count = response.body["counts"][tab].as_u64().expect("tab count");
    let items = response.body["items"].as_array().expect("items");
    assert_eq!(u64::try_from(items.len()).unwrap(), count, "tab {tab}");
    assert!(items.iter().all(|item| item["tab"] == tab));
}

#[tokio::test]
async fn board_http_auth_matrix_pat_agent_isolation_and_archived_read() {
    let Some(db) =
        migrated_test_db_or_skip("board_http_auth_matrix_pat_agent_isolation_and_archived_read")
            .await
    else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "p303-owner@example.test", "owner").await;
    let _admin = seed_account(&pool, "p303-admin@example.test", "admin").await;
    let manager = seed_account(&pool, "p303-manager@example.test", "member").await;
    let member = seed_account(&pool, "p303-member@example.test", "member").await;
    let viewer = seed_account(&pool, "p303-viewer@example.test", "member").await;
    let tester = seed_account(&pool, "p303-tester@example.test", "member").await;
    let _outsider = seed_account(&pool, "p303-outsider@example.test", "member").await;

    let project_a = seed_project(&pool, "p303-auth-a", owner).await;
    let project_b = seed_project(&pool, "p303-auth-b", owner).await;
    let project_archived = seed_project(&pool, "p303-auth-archived", owner).await;
    add_membership(&pool, project_a, manager, "manager", owner).await;
    add_membership(&pool, project_a, member, "member", owner).await;
    add_membership(&pool, project_a, viewer, "viewer", owner).await;
    add_membership(&pool, project_a, tester, "tester", owner).await;
    add_membership(&pool, project_archived, viewer, "viewer", owner).await;

    let app = TestApp::new(&db, 1024);
    let owner_session = login(&app, "p303-owner@example.test").await;
    let admin_session = login(&app, "p303-admin@example.test").await;
    let manager_session = login(&app, "p303-manager@example.test").await;
    let member_session = login(&app, "p303-member@example.test").await;
    let viewer_session = login(&app, "p303-viewer@example.test").await;
    let tester_session = login(&app, "p303-tester@example.test").await;
    let outsider_session = login(&app, "p303-outsider@example.test").await;
    let fixture = build_board_fixture(&app, &owner_session, project_a, project_b).await;
    let board_uri = format!("/api/v1/projects/{project_a}/board");
    let children_uri = format!("/api/v1/tasks/{}/children", fixture.root);

    // All project roles and global admins can read the board snapshot.
    for session in [
        &owner_session,
        &admin_session,
        &manager_session,
        &member_session,
        &viewer_session,
        &tester_session,
    ] {
        let response = send_json(&app, Method::GET, &board_uri, session.read_headers(), None).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_snapshot_envelope(&response);
        assert_eq!(response.body["project_id"], project_a.to_string());
        assert_eq!(response.body["total_count"], 5);
    }

    // Unauthenticated, invalid bearer and non-member behavior.
    let unauth = send_json(&app, Method::GET, &board_uri, HeaderMap::new(), None).await;
    unauth.assert_error(StatusCode::UNAUTHORIZED, "auth_required");
    let invalid_bearer = send_json(
        &app,
        Method::GET,
        &board_uri,
        bearer_headers("atr_pat_TEST_invalid_000000000000000000000000000000"),
        None,
    )
    .await;
    invalid_bearer.assert_error(StatusCode::UNAUTHORIZED, "invalid_token");
    assert!(
        invalid_bearer
            .header("www-authenticate")
            .is_some_and(|value| value.contains("Bearer"))
    );
    let outsider_board = send_json(
        &app,
        Method::GET,
        &board_uri,
        outsider_session.read_headers(),
        None,
    )
    .await;
    outsider_board.assert_error(StatusCode::NOT_FOUND, "not_found");
    assert!(!outsider_board.text.contains("Ship feature"));

    // Malformed / unknown project ids are generic 404s.
    for uri in [
        "/api/v1/projects/not-a-uuid/board".to_owned(),
        format!(
            "/api/v1/projects/{}/board",
            Uuid::now_v7().to_string().to_uppercase()
        ),
        format!("/api/v1/projects/{}/board", Uuid::now_v7()),
    ] {
        let response = send_json(&app, Method::GET, &uri, owner_session.read_headers(), None).await;
        response.assert_error(StatusCode::NOT_FOUND, "not_found");
    }

    // PAT matrix: allowlist, scope, read-only and top-level task children scopes.
    let pat_project_read = create_pat(
        &pool,
        member,
        &[project_a],
        &["project:read"],
        false,
        "p303-project-read",
    )
    .await;
    let pat_read_only = create_pat(
        &pool,
        member,
        &[project_a],
        &["project:read"],
        true,
        "p303-read-only",
    )
    .await;
    let pat_task_read = create_pat(
        &pool,
        member,
        &[project_a],
        &["task:read"],
        false,
        "p303-task-read",
    )
    .await;
    let pat_wrong_scope = create_pat(
        &pool,
        member,
        &[project_a],
        &["run:read"],
        false,
        "p303-wrong-scope",
    )
    .await;
    let pat_other_project = create_pat(
        &pool,
        owner,
        &[project_b],
        &["project:read", "task:read"],
        false,
        "p303-other-project",
    )
    .await;
    let pat_no_projects = create_pat(
        &pool,
        member,
        &[],
        &["project:read"],
        false,
        "p303-no-projects",
    )
    .await;

    let response = send_json(
        &app,
        Method::GET,
        &board_uri,
        bearer_headers(&pat_project_read),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_snapshot_envelope(&response);
    let response = send_json(
        &app,
        Method::GET,
        &board_uri,
        bearer_headers(&pat_read_only),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let response = send_json(
        &app,
        Method::GET,
        &children_uri,
        bearer_headers(&pat_task_read),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let response = send_json(
        &app,
        Method::GET,
        &children_uri,
        bearer_headers(&pat_project_read),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let response = send_json(
        &app,
        Method::GET,
        &children_uri,
        bearer_headers(&pat_read_only),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);

    // Board reads accept either `project:read` or `task:read` at both middleware and handler.
    let pat_task_read_board = send_json(
        &app,
        Method::GET,
        &board_uri,
        bearer_headers(&pat_task_read),
        None,
    )
    .await;
    assert_eq!(
        pat_task_read_board.status,
        StatusCode::OK,
        "{}",
        pat_task_read_board.text
    );
    assert_snapshot_envelope(&pat_task_read_board);

    let wrong_board = send_json(
        &app,
        Method::GET,
        &board_uri,
        bearer_headers(&pat_wrong_scope),
        None,
    )
    .await;
    wrong_board.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let wrong_children = send_json(
        &app,
        Method::GET,
        &children_uri,
        bearer_headers(&pat_wrong_scope),
        None,
    )
    .await;
    wrong_children.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let other_board = send_json(
        &app,
        Method::GET,
        &board_uri,
        bearer_headers(&pat_other_project),
        None,
    )
    .await;
    other_board.assert_error(StatusCode::NOT_FOUND, "not_found");
    let other_children = send_json(
        &app,
        Method::GET,
        &children_uri,
        bearer_headers(&pat_other_project),
        None,
    )
    .await;
    other_children.assert_error(StatusCode::NOT_FOUND, "not_found");
    let no_projects = send_json(
        &app,
        Method::GET,
        &board_uri,
        bearer_headers(&pat_no_projects),
        None,
    )
    .await;
    no_projects.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Agent tokens are denied on both board routes by the global token policy.
    let agent_token = seed_agent_token(&pool, owner, project_a).await;
    let agent_board = send_json(
        &app,
        Method::GET,
        &board_uri,
        bearer_headers(&agent_token),
        None,
    )
    .await;
    agent_board.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    assert!(!agent_board.text.contains(&agent_token));
    let agent_children = send_json(
        &app,
        Method::GET,
        &children_uri,
        bearer_headers(&agent_token),
        None,
    )
    .await;
    agent_children.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Archived projects stay readable for members and allowlisted read-only PATs.
    let archived_root = id(&create_task_via(
        &app,
        &owner_session.mutation_headers(),
        project_archived,
        json!({"title": "Archived goal"}),
    )
    .await);
    let _archived_child = create_task_via(
        &app,
        &owner_session.mutation_headers(),
        project_archived,
        json!({"title": "Archived child", "parent_id": archived_root}),
    )
    .await;
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(project_archived)
        .execute(&pool)
        .await
        .expect("archive project");
    let archived_board = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_archived}/board"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        archived_board.status,
        StatusCode::OK,
        "{}",
        archived_board.text
    );
    assert_eq!(archived_board.body["total_count"], 1);
    let archived_outside = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_archived}/board"),
        outsider_session.read_headers(),
        None,
    )
    .await;
    archived_outside.assert_error(StatusCode::NOT_FOUND, "not_found");
    let archived_children = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{archived_root}/children"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        archived_children.status,
        StatusCode::OK,
        "{}",
        archived_children.text
    );
    assert_eq!(archived_children.body["total_count"], 1);
    let archived_pat = create_pat(
        &pool,
        viewer,
        &[project_archived],
        &["project:read"],
        true,
        "p303-archived-pat",
    )
    .await;
    let archived_pat_response = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_archived}/board"),
        bearer_headers(&archived_pat),
        None,
    )
    .await;
    assert_eq!(
        archived_pat_response.status,
        StatusCode::OK,
        "{}",
        archived_pat_response.text
    );

    // Project isolation: project B board only returns its own task.
    let project_b_board = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_b}/board"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        project_b_board.status,
        StatusCode::OK,
        "{}",
        project_b_board.text
    );
    assert_eq!(project_b_board.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(
        project_b_board.body["items"][0]["id"],
        fixture.other_task.to_string()
    );

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn board_explains_waits_for_direct_dependencies_without_reclassifying_tasks() {
    let Some(db) = migrated_test_db_or_skip("board_dependencies").await else {
        return;
    };
    let app = TestApp::new(&db, 16 * 1024);
    let owner = seed_account(&app.pool, "dependency-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "board-dependencies", owner).await;
    let user = login(&app, "dependency-owner@example.test").await;
    let create = async |body: Value| {
        id(&create_task_via(&app, &user.mutation_headers(), project, body).await)
    };
    let first = create(json!({"title":"Design the header"})).await;
    let second = create(json!({"title":"Review copy"})).await;
    let root =
        create(json!({"title":"Build the header","depends_on_task_ids":[first,second]})).await;
    let parent = create(json!({"title":"Polish workspace"})).await;
    let child =
        create(json!({"title":"Check layout","parent_id":parent,"depends_on_task_ids":[first]}))
            .await;
    for (task, status) in [
        (first, "cancelled"),
        (second, "blocked"),
        (root, "ready"),
        (child, "ready"),
    ] {
        set_task_state(&app, task, status, None, None, None, 1_755_600_000_000, 2).await;
    }
    for expected in [2, 1, 0] {
        let board = send_json(
            &app,
            Method::GET,
            &format!("/api/v1/projects/{project}/board?expanded={parent}"),
            user.read_headers(),
            None,
        )
        .await;
        assert_eq!(board.status, StatusCode::OK, "{}", board.text);
        let find = |task: Uuid| {
            board.body["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["id"] == json!(task))
                .unwrap()
        };
        let row = find(root);
        assert_eq!(row["pending_dependency_count"], expected);
        assert_eq!(row["status"], "ready");
        assert_eq!(row["tab"], "queued");
        assert_eq!(row["needs_attention"], false);
        let nested = &find(parent)["children"][0];
        assert_eq!(nested["id"], json!(child));
        assert_eq!(nested["pending_dependency_count"], i32::from(expected > 0));
        let page = send_json(
            &app,
            Method::GET,
            &format!("/api/v1/tasks/{parent}/children"),
            user.read_headers(),
            None,
        )
        .await;
        assert_eq!(page.status, StatusCode::OK);
        assert_eq!(page.body["items"][0], *nested);
        if expected > 0 {
            set_task_state(
                &app,
                if expected == 2 { second } else { first },
                "done",
                None,
                None,
                None,
                1_755_600_000_000,
                3,
            )
            .await;
        }
    }
    let unchanged: (String, i32, i64, i64) = sqlx::query_as(
        "SELECT status,attempts_used, revision,(SELECT count(*) FROM task_dependencies WHERE task_id=$1)
         FROM tasks WHERE id=$1")
        .bind(root).fetch_one(&app.pool).await.unwrap();
    assert_eq!(unchanged, ("ready".to_owned(), 0, 2, 2));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn backlog_stays_out_of_the_active_queue_until_explicitly_admitted() {
    use atrium_server::queue::{ClaimContext, CommandKind, QueueService};
    use atrium_server::supervisor::SupervisorService;
    let Some(db) = migrated_test_db_or_skip("board_backlog").await else {
        return;
    };
    let app = TestApp::new(&db, 1024);
    let owner = seed_account(&app.pool, "backlog-owner@example.test", "owner").await;
    let viewer = seed_account(&app.pool, "backlog-viewer@example.test", "member").await;
    let project = seed_project(&app.pool, "board-backlog", owner).await;
    add_membership(&app.pool, project, viewer, "viewer", owner).await;
    let user = login(&app, "backlog-owner@example.test").await;
    let reader = login(&app, "backlog-viewer@example.test").await;
    let task = create_task_via(&app, &user.mutation_headers(), project,
        json!({"title":"Unscheduled idea","description":"Pending details","role_key":"programmer","priority":8})).await;
    assert_eq!(task["status"], "backlog");
    let task_id = id(&task);
    let worker_id = p2_07_support::seed_worker(&app.pool, "backlog-worker").await;
    let queue = QueueService::new(app.pool.clone());
    let claim = async || {
        queue
            .claim_next(&ClaimContext {
                worker_id,
                allowed_project_ids: vec![project],
                available_slots: 1,
                supported_kinds: vec![CommandKind::RunTask],
                now: OffsetDateTime::now_utc(),
            })
            .await
            .unwrap()
    };
    let supervisor = SupervisorService::new(app.pool.clone());
    for _ in 0..2 {
        supervisor.tick(OffsetDateTime::now_utc()).await.unwrap();
        assert!(claim().await.is_none());
    }
    let state: (String, String, i32, i64, i64) = sqlx::query_as(
        "SELECT pl.state,t.status,t.attempts_used,
           (SELECT count(*) FROM worker_commands WHERE task_id=t.id),
           (SELECT count(*) FROM budget_reservations WHERE task_id=t.id)
         FROM tasks t JOIN project_loops pl ON pl.project_id=t.project_id WHERE t.id=$1",
    )
    .bind(task_id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(state, ("active".into(), "backlog".into(), 0, 0, 0));
    let board = async |tab: &str, suffix: &str| {
        let response = send_json(
            &app,
            Method::GET,
            &format!("/api/v1/projects/{project}/board?tab={tab}{suffix}"),
            reader.read_headers(),
            None,
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_count_matches_items(&response, tab);
        response.body
    };
    for _ in 0..2 {
        let saved = board("backlog", "&q=idea&priority=8").await;
        assert_eq!(saved["items"][0]["id"], json!(task_id));
        assert_eq!(saved["counts"]["queued"], 0);
        assert_eq!(board("queued", "").await["items"], json!([]));
    }
    assert_eq!(
        board("backlog", "&priority=7").await["counts"]["backlog"],
        0
    );
    let submit = async |session: &Session| {
        send_json(
            &app,
            Method::POST,
            &format!("/api/v1/tasks/{task_id}/queue"),
            session.mutation_headers(),
            Some(&json!({"expected_revision":task["revision"]})),
        )
        .await
    };
    assert_eq!(submit(&reader).await.status, StatusCode::FORBIDDEN);
    assert_eq!(board("backlog", "").await["counts"]["backlog"], 1);
    let submitted = submit(&user).await;
    assert_eq!(submitted.status, StatusCode::OK, "{}", submitted.text);
    let queued = board("queued", "").await;
    assert_eq!(queued["counts"]["backlog"], 0);
    assert_eq!(queued["counts"]["queued"], 1);
    assert_eq!(queued["items"][0]["id"], json!(task_id));
    assert_eq!(queued["items"][0]["status"], "ready");
    assert_eq!(board("backlog", "").await["items"], json!([]));
    assert_eq!(claim().await.unwrap().command.task_id, Some(task_id));
    assert_eq!(
        board("in_progress", "").await["items"][0]["status"],
        "running"
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn board_http_projection_invariants_pagination_errors_and_children() {
    let Some(db) =
        migrated_test_db_or_skip("board_http_projection_invariants_pagination_errors_and_children")
            .await
    else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "p303-http-owner@example.test", "owner").await;
    let viewer = seed_account(&pool, "p303-http-viewer@example.test", "member").await;
    let project_a = seed_project(&pool, "p303-http-a", owner).await;
    let project_b = seed_project(&pool, "p303-http-b", owner).await;
    add_membership(&pool, project_a, viewer, "viewer", owner).await;
    let app = TestApp::new(&db, 1024);
    let owner_session = login(&app, "p303-http-owner@example.test").await;
    let viewer_session = login(&app, "p303-http-viewer@example.test").await;
    let fixture = build_board_fixture(&app, &owner_session, project_a, project_b).await;

    let board_path = format!("/api/v1/projects/{project_a}/board");
    let get_board = |query: &str| {
        let uri = if query.is_empty() {
            board_path.clone()
        } else {
            format!("{board_path}?{query}")
        };
        let headers = viewer_session.read_headers();
        let app = &app;
        async move { send_json(app, Method::GET, &uri, headers, None).await }
    };

    // Default snapshot: deterministic newest-first top-level cards, no children as cards.
    let default = get_board("").await;
    assert_eq!(default.status, StatusCode::OK, "{}", default.text);
    assert_snapshot_envelope(&default);
    assert_eq!(default.body["total_count"], 5);
    assert_eq!(default.body["counts"]["backlog"], 1);
    assert_eq!(default.body["counts"]["queued"], 1);
    assert_eq!(default.body["counts"]["in_progress"], 1);
    assert_eq!(default.body["counts"]["failed"], 1);
    assert_eq!(default.body["counts"]["done"], 1);
    assert_eq!(default.body["counts"]["cancelled"], 0);
    let expected_ids = vec![
        fixture.leaf_done.to_string(),
        fixture.leaf_blocked.to_string(),
        fixture.leaf_backlog.to_string(),
        fixture.leaf_ready.to_string(),
        fixture.root.to_string(),
    ];
    let actual_ids: Vec<String> = default.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(actual_ids, expected_ids);
    assert!(!actual_ids.contains(&fixture.child_running.to_string()));
    assert!(!actual_ids.contains(&fixture.child_blocked.to_string()));
    assert!(!actual_ids.contains(&fixture.child_done.to_string()));
    assert!(!actual_ids.contains(&fixture.leaf_cancelled.to_string()));
    assert!(!actual_ids.contains(&fixture.other_task.to_string()));
    let root_card = default.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == fixture.root.to_string())
        .expect("root card");
    assert_eq!(root_card["tab"], "in_progress");
    assert_eq!(root_card["status"], "backlog");
    assert_eq!(root_card["derived_status"], "backlog");
    assert_eq!(root_card["is_goal"], true);
    assert_eq!(root_card["expanded"], false);
    assert_eq!(root_card["child_count"], 3);
    assert_eq!(root_card["open_child_count"], 2);
    assert_eq!(root_card["closed_child_count"], 1);
    assert_eq!(root_card["active_child_count"], 1);
    assert_eq!(root_card["attention_child_count"], 1);
    assert!(root_card["children"].as_array().unwrap().is_empty());

    // Counts equal rendered top-level cards for every tab under search and default filters.
    for q in ["", "checkout"] {
        let query = if q.is_empty() {
            String::new()
        } else {
            format!("q={q}")
        };
        let base = get_board(&query).await;
        assert_snapshot_envelope(&base);
        assert_eq!(
            base.body["items"].as_array().unwrap().len() as u64,
            base.body["total_count"].as_u64().unwrap()
        );
        for tab in [
            "backlog",
            "queued",
            "in_progress",
            "failed",
            "done",
            "cancelled",
        ] {
            let uri = if query.is_empty() {
                format!("tab={tab}")
            } else {
                format!("tab={tab}&{query}")
            };
            let response = get_board(&uri).await;
            assert_eq!(response.status, StatusCode::OK, "{}", response.text);
            assert_eq!(response.body["counts"], base.body["counts"]);
            assert_eq!(response.body["total_count"], base.body["total_count"]);
            assert_count_matches_items(&response, tab);
        }
    }

    // Expanded goal: ordered children, attention status, expand/collapse behavior.
    let expanded = get_board(&format!("expanded={}", fixture.root)).await;
    assert_eq!(expanded.status, StatusCode::OK, "{}", expanded.text);
    let expanded_root = expanded.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == fixture.root.to_string())
        .expect("expanded root");
    assert_eq!(expanded_root["expanded"], true);
    let child_ids: Vec<String> = expanded_root["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|child| child["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        child_ids,
        vec![
            fixture.child_blocked.to_string(),
            fixture.child_done.to_string(),
            fixture.child_running.to_string()
        ]
    );
    let blocked_child = &expanded_root["children"][0];
    assert_eq!(blocked_child["status"], "blocked");
    assert_eq!(blocked_child["needs_attention"], true);
    assert_eq!(
        blocked_child["needs_attention_reason"],
        "Retry budget exhausted."
    );
    assert_eq!(expanded_root["children"][2]["needs_attention"], false);
    for id in [
        fixture.child_blocked,
        fixture.child_done,
        fixture.child_running,
    ] {
        assert!(
            !expanded.body["items"]
                .as_array()
                .unwrap()
                .iter()
                .any(|item| item["id"] == id.to_string())
        );
    }

    // Search checkout surfaces the parent via matching children and filters expanded children.
    let search_expanded = get_board(&format!("q=checkout&expanded={}", fixture.root)).await;
    assert_eq!(
        search_expanded.status,
        StatusCode::OK,
        "{}",
        search_expanded.text
    );
    assert_eq!(search_expanded.body["total_count"], 1);
    assert_eq!(search_expanded.body["counts"]["in_progress"], 1);
    let search_root = search_expanded.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == fixture.root.to_string())
        .expect("search root");
    assert_eq!(search_root["child_count"], 3);
    let matching_children: Vec<String> = search_root["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|child| child["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        matching_children,
        vec![
            fixture.child_done.to_string(),
            fixture.child_running.to_string()
        ]
    );
    let receipt = get_board("q=receipt").await;
    assert_eq!(receipt.body["total_count"], 1);
    assert_eq!(
        receipt.body["items"][0]["id"],
        fixture.leaf_ready.to_string()
    );
    let literal = get_board("q=%25").await;
    assert_eq!(literal.status, StatusCode::OK, "{}", literal.text);
    assert_eq!(
        literal.body["total_count"], 0,
        "percent is a literal character"
    );

    // Filters.
    let status_filter = get_board("status=blocked").await;
    assert_eq!(status_filter.body["total_count"], 1);
    assert_eq!(
        status_filter.body["items"][0]["id"],
        fixture.leaf_blocked.to_string()
    );
    assert_count_matches_items(&status_filter, "failed");
    let kind_filter = get_board("kind=audit").await;
    assert_eq!(kind_filter.body["total_count"], 2);
    let kind_ids: Vec<String> = kind_filter.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        kind_ids,
        vec![
            fixture.leaf_done.to_string(),
            fixture.leaf_backlog.to_string()
        ]
    );
    let priority_filter = get_board("priority=2").await;
    assert_eq!(priority_filter.body["total_count"], 1);
    assert_eq!(
        priority_filter.body["items"][0]["id"],
        fixture.leaf_ready.to_string()
    );
    let combined_filter = get_board("status=blocked&kind=implementation&priority=9").await;
    assert_eq!(combined_filter.body["total_count"], 1);
    assert_eq!(
        combined_filter.body["items"][0]["id"],
        fixture.leaf_blocked.to_string()
    );

    // Cancelled filter default/hidden and explicit inclusion.
    let cancelled_tab = get_board("tab=cancelled").await;
    assert_eq!(cancelled_tab.body["total_count"], 5);
    assert_eq!(cancelled_tab.body["counts"]["cancelled"], 0);
    assert!(cancelled_tab.body["items"].as_array().unwrap().is_empty());
    let cancelled_included = get_board("include_cancelled=true&tab=cancelled").await;
    assert_eq!(cancelled_included.body["total_count"], 6);
    assert_eq!(cancelled_included.body["counts"]["cancelled"], 1);
    assert_count_matches_items(&cancelled_included, "cancelled");
    assert_eq!(
        cancelled_included.body["items"][0]["id"],
        fixture.leaf_cancelled.to_string()
    );

    // Snapshot seq header/revision and live refresh after a new task event.
    let seq_before = max_project_seq(&pool, project_a).await;
    let before = get_board("").await;
    assert_eq!(before.body["as_of_seq"].as_u64().unwrap(), seq_before);
    assert_eq!(before.body["revision"].as_u64().unwrap(), seq_before);
    assert_eq!(
        before.header("x-atrium-stream-seq"),
        Some(seq_before.to_string().as_str())
    );
    let etag = format!("W/\"{seq_before}\"");
    assert_eq!(before.header("etag"), Some(etag.as_str()));
    let created = create_task_via(
        &app,
        &owner_session.mutation_headers(),
        project_a,
        json!({"title": "Live created task"}),
    )
    .await;
    let live_id = created["id"].as_str().unwrap().to_owned();
    let seq_after = max_project_seq(&pool, project_a).await;
    assert!(seq_after > seq_before);
    let after = get_board("").await;
    assert_eq!(after.body["as_of_seq"].as_u64().unwrap(), seq_after);
    assert_eq!(after.body["revision"].as_u64().unwrap(), seq_after);
    assert_eq!(
        after.header("x-atrium-stream-seq"),
        Some(seq_after.to_string().as_str())
    );
    assert_eq!(after.body["total_count"], 6);
    assert_eq!(after.body["counts"]["backlog"], 2);
    assert_eq!(after.body["counts"]["queued"], 1);
    assert!(
        after.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["id"] == live_id)
    );

    // Cursor pagination: no duplicates/gaps, stable counts, cursor bound to filters.
    let full = get_board("").await;
    let full_ids: Vec<String> = full.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap().to_owned())
        .collect();
    let mut collected = Vec::new();
    let mut cursor: Option<String> = None;
    let mut first_cursor: Option<String> = None;
    let mut pages = 0;
    loop {
        let uri = match cursor.as_deref() {
            None => "limit=2".to_owned(),
            Some(cursor) => format!("limit=2&cursor={cursor}"),
        };
        let page = get_board(&uri).await;
        assert_eq!(page.status, StatusCode::OK, "{}", page.text);
        assert_snapshot_envelope(&page);
        assert_eq!(page.body["counts"], full.body["counts"]);
        assert_eq!(page.body["total_count"], full.body["total_count"]);
        assert!(page.body["items"].as_array().unwrap().len() <= 2);
        if first_cursor.is_none() {
            first_cursor = page.body["next_cursor"].as_str().map(str::to_owned);
        }
        for item in page.body["items"].as_array().unwrap() {
            let card_id = item["id"].as_str().unwrap().to_owned();
            assert!(!collected.contains(&card_id), "duplicate card {card_id}");
            collected.push(card_id);
        }
        pages += 1;
        if page.body["has_more"] == false {
            assert!(page.body.get("next_cursor").is_none());
            break;
        }
        cursor = page.body["next_cursor"].as_str().map(str::to_owned);
        assert!(pages < 10);
    }
    assert_eq!(collected, full_ids);
    assert!(pages >= 3);
    let cursor = first_cursor.expect("first page cursor");
    let mismatch = get_board(&format!("limit=2&tab=done&cursor={cursor}")).await;
    mismatch.assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");
    let malformed_cursor = get_board("cursor=not-a-cursor").await;
    malformed_cursor.assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");

    // Query validation and error envelopes.
    let unknown = get_board("bogus=1").await;
    unknown.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    assert_eq!(
        unknown.body["error"]["details"]["issues"][0]["path"],
        "/bogus"
    );
    for (query, path, code) in [
        ("tab=bogus", "/tab", "invalid_enum"),
        ("status=bogus", "/status", "invalid_enum"),
        ("kind=bogus", "/kind", "invalid_enum"),
        ("priority=abc", "/priority", "invalid_format"),
        ("priority=1000001", "/priority", "out_of_range"),
        ("limit=abc", "/limit", "invalid_format"),
        ("limit=0", "/limit", "out_of_range"),
        ("limit=201", "/limit", "out_of_range"),
        (
            "include_cancelled=maybe",
            "/include_cancelled",
            "invalid_enum",
        ),
        ("expanded=not-a-uuid", "/expanded", "invalid_format"),
        (&format!("q={}", "a".repeat(201)), "/q", "too_long"),
    ] {
        let response = get_board(query).await;
        response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        let issues = response.body["error"]["details"]["issues"]
            .as_array()
            .expect("issues");
        assert!(
            issues.iter().any(|issue| issue["path"] == path
                && issue["code"] == code
                && issue["location"] == "query"),
            "query {query}: {}",
            response.text
        );
    }
    let repeated = get_board("limit=1&limit=2").await;
    repeated.assert_error(StatusCode::BAD_REQUEST, "malformed_request");

    // Task children endpoint: ordered direct children, pagination, authz/errors.
    let children_path = format!("/api/v1/tasks/{}/children", fixture.root);
    let children = send_json(
        &app,
        Method::GET,
        &children_path,
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(children.status, StatusCode::OK, "{}", children.text);
    assert_eq!(children.body["task_id"], fixture.root.to_string());
    assert_eq!(children.body["project_id"], project_a.to_string());
    assert_eq!(children.body["total_count"], 3);
    let current_seq = max_project_seq(&pool, project_a).await;
    assert_eq!(children.body["as_of_seq"].as_u64().unwrap(), current_seq);
    assert_eq!(children.body["revision"].as_u64().unwrap(), current_seq);
    assert_eq!(
        children.header("x-atrium-stream-seq"),
        Some(current_seq.to_string().as_str())
    );
    let children_ids: Vec<String> = children.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|child| child["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        children_ids,
        vec![
            fixture.child_blocked.to_string(),
            fixture.child_done.to_string(),
            fixture.child_running.to_string()
        ]
    );
    assert_eq!(children.body["items"][0]["needs_attention"], true);
    assert_eq!(
        children.body["items"][0]["needs_attention_reason"],
        "Retry budget exhausted."
    );

    let mut child_collected = Vec::new();
    let mut child_cursor: Option<String> = None;
    let mut child_pages = 0;
    let mut child_first_cursor: Option<String> = None;
    loop {
        let uri = match child_cursor.as_deref() {
            None => format!("{children_path}?limit=1"),
            Some(cursor) => format!("{children_path}?limit=1&cursor={cursor}"),
        };
        let page = send_json(&app, Method::GET, &uri, viewer_session.read_headers(), None).await;
        assert_eq!(page.status, StatusCode::OK, "{}", page.text);
        assert_eq!(page.body["total_count"], 3);
        assert!(page.body["items"].as_array().unwrap().len() <= 1);
        if child_first_cursor.is_none() {
            child_first_cursor = page.body["next_cursor"].as_str().map(str::to_owned);
        }
        for child in page.body["items"].as_array().unwrap() {
            let child_id = child["id"].as_str().unwrap().to_owned();
            assert!(!child_collected.contains(&child_id));
            child_collected.push(child_id);
        }
        child_pages += 1;
        if page.body["has_more"] == false {
            assert!(page.body.get("next_cursor").is_none());
            break;
        }
        child_cursor = page.body["next_cursor"].as_str().map(str::to_owned);
        assert!(child_pages < 10);
    }
    assert_eq!(child_collected, children_ids);
    assert_eq!(child_pages, 3);
    let child_cursor = child_first_cursor.expect("child cursor");
    let child_mismatch = send_json(
        &app,
        Method::GET,
        &format!(
            "/api/v1/tasks/{}/children?limit=1&cursor={child_cursor}",
            fixture.leaf_ready
        ),
        viewer_session.read_headers(),
        None,
    )
    .await;
    child_mismatch.assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");

    let _outsider = seed_account(&pool, "p303-http-outsider@example.test", "member").await;
    let outsider_session = login(&app, "p303-http-outsider@example.test").await;
    let outsider_children = send_json(
        &app,
        Method::GET,
        &children_path,
        outsider_session.read_headers(),
        None,
    )
    .await;
    outsider_children.assert_error(StatusCode::NOT_FOUND, "not_found");
    let child_unknown = send_json(
        &app,
        Method::GET,
        &format!("{children_path}?foo=bar"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    child_unknown.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let child_limit_zero = send_json(
        &app,
        Method::GET,
        &format!("{children_path}?limit=0"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    child_limit_zero.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let child_limit_bad = send_json(
        &app,
        Method::GET,
        &format!("{children_path}?limit=abc"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    child_limit_bad.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let child_bad_cursor = send_json(
        &app,
        Method::GET,
        &format!("{children_path}?cursor=bad"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    child_bad_cursor.assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");
    for uri in [
        "/api/v1/tasks/not-a-uuid/children".to_owned(),
        format!("/api/v1/tasks/{}/children", Uuid::now_v7()),
        format!("/api/v1/tasks/{}/children", fixture.other_task),
    ] {
        let response =
            send_json(&app, Method::GET, &uri, viewer_session.read_headers(), None).await;
        response.assert_error(StatusCode::NOT_FOUND, "not_found");
    }

    // Contract fixture shape matches the live response keys consumed by the desktop client.
    let fixture_json: Value = serde_json::from_str(include_str!(
        "../../atrium-contracts/tests/fixtures/board_snapshot.json"
    ))
    .expect("board fixture");
    for key in fixture_json.as_object().unwrap().keys() {
        assert!(
            default.body.get(key).is_some(),
            "live response missing fixture key {key}"
        );
    }
    let fixture_tab_keys: Vec<&String> =
        fixture_json["counts"].as_object().unwrap().keys().collect();
    for key in fixture_tab_keys {
        assert!(default.body["counts"].get(key).is_some());
    }

    db.cleanup().await.expect("cleanup");
}

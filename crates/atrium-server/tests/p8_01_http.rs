//! P8-01 Brief HTTP/API integration (real Postgres): CRUD/revisions/conflict/archive, conversion
//! preview/commit with Backlog tasks/goals and idempotency, auth matrix (roles/PAT/read-only/
//! CSRF/agent/non-member/archived project), validation and audit/event persistence.

#![allow(clippy::too_many_lines, clippy::similar_names)]

#[path = "p2_07_support/mod.rs"]
mod p2_07_support;
#[path = "support/mod.rs"]
mod support;

use atrium_contracts::scopes::Scope;
use atrium_server::tokens::{NewAgentToken, TokenKind, TokenRepository, generate_token};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use serde_json::{Value, json};
use time::OffsetDateTime;
use uuid::Uuid;

use p2_07_support::{
    TestApp, add_membership, bearer_headers, create_pat, login, seed_account, seed_project, send,
    send_json,
};
use support::db::migrated_test_db_or_skip;

fn headers_with(session: &p2_07_support::Session, extra: &[(&str, &str)]) -> HeaderMap {
    let mut headers = session.mutation_headers();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    for (name, value) in extra {
        headers.insert(
            HeaderName::from_bytes(name.as_bytes()).expect("header name"),
            HeaderValue::from_str(value).expect("header"),
        );
    }
    headers
}

fn brief_body(title: &str) -> Value {
    json!({
        "title": title,
        "description": "## Brief\n- plain markdown description",
        "graph": {
            "nodes": [
                {
                    "id": "goal",
                    "kind": "goal",
                    "title": "Goal: checkout",
                    "text": "Parent goal",
                    "x": 0.2,
                    "y": 0.2,
                    "acceptance_criteria": ["parent done"]
                },
                {
                    "id": "task",
                    "kind": "task",
                    "title": "Build checkout",
                    "text": "Do the work\n- [ ] works at 1440\n- works at 1440",
                    "x": 0.4,
                    "y": 0.5,
                    "dependencies": ["goal"],
                    "parent_node_id": "goal"
                }
            ],
            "edges": [
                {"id": "e1", "from": "task", "to": "goal", "kind": "dependency", "label": ""}
            ]
        },
        "sketches": [
            {
                "id": "sketch-1",
                "title": "Proposal",
                "canvas_width": 640,
                "canvas_height": 480,
                "shapes": [
                    {"id": "s1", "kind": "rectangle", "x": 0.1, "y": 0.1, "width": 0.3, "height": 0.2, "label": "Button"}
                ]
            }
        ]
    })
}

async fn create_brief(app: &TestApp, project: Uuid, session: &p2_07_support::Session) -> Value {
    let response = send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs"),
        headers_with(session, &[]),
        Some(&{
            let mut body = brief_body("Checkout brief");
            body["description"] = json!("Plain markdown description\n- [ ] check");
            body
        }),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert!(response.header("etag").is_some());
    response.body
}

#[tokio::test]
async fn brief_crud_revisions_conflict_archive_and_validation() {
    let Some(db) = migrated_test_db_or_skip("brief_crud_revisions_conflict_archive").await else {
        return;
    };
    let app = TestApp::new(&db, 64 * 1024 * 1024);
    let owner = seed_account(&app.pool, "p8-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p8-crud", owner).await;
    let member = seed_account(&app.pool, "p8-member@example.test", "member").await;
    add_membership(&app.pool, project, member, "member", owner).await;
    let owner_session = login(&app, "p8-owner@example.test").await;
    let member_session = login(&app, "p8-member@example.test").await;

    let created = create_brief(&app, project, &member_session).await;
    let brief_id = created["id"].as_str().unwrap().to_owned();
    assert_eq!(created["revision"], 1);
    assert_eq!(created["status"], "draft");
    assert_eq!(created["graph"]["nodes"].as_array().unwrap().len(), 2);
    assert_eq!(created["sketches"][0]["shapes"][0]["label"], "Button");

    // List shows the brief.
    let list = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/briefs"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    assert_eq!(list.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(list.body["items"][0]["id"], brief_id);

    // Update with stale If-Match -> 409 revision_conflict with current revision.
    let stale = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}"),
        headers_with(&member_session, &[("if-match", "W/\"99\"")]),
        Some(&json!({"title": "Stale"})),
    )
    .await;
    stale.assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(stale.body["error"]["details"]["revision"], 1);

    // Valid optimistic update -> revision 2 and new immutable snapshot.
    let updated = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}"),
        headers_with(&member_session, &[("if-match", "W/\"1\"")]),
        Some(&json!({"title": "Checkout brief v2", "description": "Updated description"})),
    )
    .await;
    assert_eq!(updated.status, StatusCode::OK, "{}", updated.text);
    assert_eq!(updated.body["revision"], 2);
    assert_eq!(updated.body["title"], "Checkout brief v2");
    assert_eq!(updated.header("etag"), Some("W/\"2\""));

    let revisions = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/revisions"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(revisions.status, StatusCode::OK, "{}", revisions.text);
    let items = revisions.body["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["revision"], 2);
    assert_eq!(items[1]["content"]["title"], "Checkout brief");

    // Restore revision 1 opens revision 3 (does not rewrite history).
    let restored = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/revisions/1/restore"),
        headers_with(&member_session, &[("if-match", "W/\"2\"")]),
        Some(&json!({})),
    )
    .await;
    assert_eq!(restored.status, StatusCode::OK, "{}", restored.text);
    assert_eq!(restored.body["revision"], 3);
    assert_eq!(restored.body["title"], "Checkout brief");

    // Invalid graph (HTML / dependency cycle) -> 422.
    let bad = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs"),
        headers_with(&member_session, &[]),
        Some(&json!({
            "title": "Bad <script>alert(1)</script>",
            "graph": {"nodes": [], "edges": []}
        })),
    )
    .await;
    bad.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let cycle = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs"),
        headers_with(&member_session, &[]),
        Some(&json!({
            "title": "Cycle",
            "graph": {
                "nodes": [
                    {"id":"a","kind":"dependency","title":"A","x":0.1,"y":0.1},
                    {"id":"b","kind":"dependency","title":"B","x":0.2,"y":0.2}
                ],
                "edges": [
                    {"id":"e1","from":"a","to":"b","kind":"dependency"},
                    {"id":"e2","from":"b","to":"a","kind":"dependency"}
                ]
            }
        })),
    )
    .await;
    cycle.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    // Archive requires TaskWrite and hides from default list; archived brief is read-only.
    let archived = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/archive"),
        headers_with(&owner_session, &[("if-match", "W/\"3\"")]),
        Some(&json!({})),
    )
    .await;
    assert_eq!(archived.status, StatusCode::OK, "{}", archived.text);
    assert!(archived.body["archived_at"].is_string());
    let list_after = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/briefs"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(list_after.body["items"].as_array().unwrap().len(), 0);
    let list_all = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/briefs?include_archived=true"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(list_all.body["items"].as_array().unwrap().len(), 1);
    let patch_archived = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}"),
        headers_with(&owner_session, &[]),
        Some(&json!({"title": "Nope"})),
    )
    .await;
    patch_archived.assert_error(StatusCode::CONFLICT, "conflict");

    // Revisions are immutable at DB level and updated snapshots recorded.
    let revision_rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM brief_revisions WHERE brief_id = $1 AND status = 'draft'",
    )
    .bind(Uuid::parse_str(&brief_id).unwrap())
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(revision_rows, 3);

    // Events and audit rows persisted for brief.created/updated/archived.
    let brief_uuid = Uuid::parse_str(&brief_id).unwrap();
    let events: Vec<String> = sqlx::query_scalar(
        "SELECT type FROM events WHERE project_id = $1 AND resource_id = $2 ORDER BY seq",
    )
    .bind(project)
    .bind(brief_id.clone())
    .fetch_all(&app.pool)
    .await
    .unwrap();
    for expected in [
        "brief.created",
        "brief.updated",
        "brief.revision_restored",
        "brief.archived",
    ] {
        assert!(
            events.iter().any(|e| e == expected),
            "missing event {expected}: {events:?}"
        );
    }
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND target_id = $2 \
         AND action LIKE 'brief.%'",
    )
    .bind(project)
    .bind(brief_uuid)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(audits >= 4);
}

#[tokio::test]
async fn brief_auth_matrix_and_archived_project() {
    let Some(db) = migrated_test_db_or_skip("brief_auth_matrix").await else {
        return;
    };
    let app = TestApp::new(&db, 64 * 1024 * 1024);
    let owner = seed_account(&app.pool, "p8-auth-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p8-auth", owner).await;
    let viewer = seed_account(&app.pool, "p8-auth-viewer@example.test", "member").await;
    let tester = seed_account(&app.pool, "p8-auth-tester@example.test", "member").await;
    let _outsider = seed_account(&app.pool, "p8-auth-outsider@example.test", "member").await;
    add_membership(&app.pool, project, viewer, "viewer", owner).await;
    add_membership(&app.pool, project, tester, "tester", owner).await;
    let owner_session = login(&app, "p8-auth-owner@example.test").await;
    let viewer_session = login(&app, "p8-auth-viewer@example.test").await;
    let tester_session = login(&app, "p8-auth-tester@example.test").await;
    let outsider_session = login(&app, "p8-auth-outsider@example.test").await;
    let brief = create_brief(&app, project, &owner_session).await;
    let brief_id = brief["id"].as_str().unwrap();
    let brief_path = format!("/api/v1/projects/{project}/briefs/{brief_id}");

    // Viewer/tester can read, cannot mutate.
    for session in [&viewer_session, &tester_session] {
        let read = send(&app, Method::GET, &brief_path, session.read_headers(), None).await;
        assert_eq!(read.status, StatusCode::OK);
        let denied = send_json(
            &app,
            Method::PATCH,
            &brief_path,
            headers_with(session, &[]),
            Some(&json!({"title": "Denied"})),
        )
        .await;
        denied.assert_error(StatusCode::FORBIDDEN, "forbidden");
        let create = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/projects/{project}/briefs"),
            headers_with(session, &[]),
            Some(&brief_body("Denied")),
        )
        .await;
        create.assert_error(StatusCode::FORBIDDEN, "forbidden");
    }

    // Non-member gets 404 for read and write; list 404.
    for (method, path) in [
        (Method::GET, brief_path.clone()),
        (Method::GET, format!("/api/v1/projects/{project}/briefs")),
    ] {
        let response = send(&app, method, &path, outsider_session.read_headers(), None).await;
        response.assert_error(StatusCode::NOT_FOUND, "not_found");
    }
    let outsider_create = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs"),
        headers_with(&outsider_session, &[]),
        Some(&brief_body("Outsider")),
    )
    .await;
    outsider_create.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Missing CSRF on cookie mutation -> 403 csrf_failed.
    let mut no_csrf = owner_session.read_headers();
    no_csrf.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    let csrf = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs"),
        no_csrf,
        Some(&brief_body("No CSRF")),
    )
    .await;
    csrf.assert_error(StatusCode::FORBIDDEN, "csrf_failed");

    // PAT read-only denied mutation but can read with task:read; missing scope denied.
    let ro_token = create_pat(
        &app.pool,
        owner,
        &[project],
        &["task:read", "task:write"],
        true,
        "p8-ro-pat",
    )
    .await;
    let read = send(
        &app,
        Method::GET,
        &brief_path,
        bearer_headers(&ro_token),
        None,
    )
    .await;
    assert_eq!(read.status, StatusCode::OK, "{}", read.text);
    let ro_patch = send_json(
        &app,
        Method::PATCH,
        &brief_path,
        bearer_headers(&ro_token),
        Some(&json!({"title": "RO"})),
    )
    .await;
    ro_patch.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let no_scope_token = create_pat(
        &app.pool,
        owner,
        &[project],
        &["project:read"],
        false,
        "p8-read-pat",
    )
    .await;
    let read_project_scope = send(
        &app,
        Method::GET,
        &brief_path,
        bearer_headers(&no_scope_token),
        None,
    )
    .await;
    assert_eq!(
        read_project_scope.status,
        StatusCode::OK,
        "{}",
        read_project_scope.text
    );
    let denied_write = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs"),
        bearer_headers(&no_scope_token),
        Some(&brief_body("Denied scope")),
    )
    .await;
    denied_write.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let write_token = create_pat(
        &app.pool,
        owner,
        &[project],
        &["task:write"],
        false,
        "p8-write-pat",
    )
    .await;
    let pat_create = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs"),
        bearer_headers(&write_token),
        Some(&brief_body("PAT brief")),
    )
    .await;
    assert_eq!(pat_create.status, StatusCode::OK, "{}", pat_create.text);

    // Agent token denied on brief routes.
    let generated = generate_token(TokenKind::Agent).expect("agent token");
    TokenRepository::new(app.pool.clone())
        .create_agent_token(&NewAgentToken {
            id: Uuid::now_v7(),
            name: "p8-agent".to_owned(),
            token_hash: generated.token_hash.clone(),
            token_prefix: generated.token_prefix.clone(),
            scopes: vec![Scope::parse("worker:claim").unwrap()],
            expires_at: None,
            project_ids: vec![project],
            team_ids: Vec::new(),
            created_by: owner,
            created_at: OffsetDateTime::now_utc(),
        })
        .await
        .expect("create agent token");
    let agent = send(
        &app,
        Method::GET,
        &brief_path,
        bearer_headers(&generated.token),
        None,
    )
    .await;
    agent.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Archived project: reads allowed, mutations 409.
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    let read = send(
        &app,
        Method::GET,
        &brief_path,
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(read.status, StatusCode::OK);
    let patch = send_json(
        &app,
        Method::PATCH,
        &brief_path,
        headers_with(&owner_session, &[]),
        Some(&json!({"title": "Archived project"})),
    )
    .await;
    patch.assert_error(StatusCode::CONFLICT, "conflict");
}

#[tokio::test]
async fn brief_conversion_preview_and_commit_create_backlog_tasks_idempotently() {
    let Some(db) = migrated_test_db_or_skip("brief_conversion_commit").await else {
        return;
    };
    let app = TestApp::new(&db, 64 * 1024 * 1024);
    let owner = seed_account(&app.pool, "p8-conv-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p8-conv", owner).await;
    let member = seed_account(&app.pool, "p8-conv-member@example.test", "member").await;
    add_membership(&app.pool, project, member, "member", owner).await;
    let session = login(&app, "p8-conv-member@example.test").await;
    let brief = create_brief(&app, project, &session).await;
    let brief_id = brief["id"].as_str().unwrap();

    // Preview validates selection and never writes.
    let bad_selection = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/convert/preview"),
        headers_with(&session, &[]),
        Some(&json!({"node_ids": ["missing"]})),
    )
    .await;
    bad_selection.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    let preview = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/convert/preview"),
        headers_with(&session, &[]),
        Some(&json!({"node_ids": ["goal", "task"]})),
    )
    .await;
    assert_eq!(preview.status, StatusCode::OK, "{}", preview.text);
    let drafts = preview.body["drafts"].as_array().unwrap().clone();
    assert_eq!(drafts.len(), 2);
    let task_draft = drafts.iter().find(|d| d["node_id"] == "task").unwrap();
    assert_eq!(task_draft["acceptance_criteria"], json!(["works at 1440"]));
    assert_eq!(task_draft["dependency_node_ids"], json!(["goal"]));
    assert_eq!(task_draft["parent_node_id"], "goal");
    let goal_draft = drafts.iter().find(|d| d["node_id"] == "goal").unwrap();
    assert_eq!(goal_draft["is_goal"], true);
    let tasks_before: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks WHERE project_id = $1")
        .bind(project)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(tasks_before, 0, "preview must not write tasks");

    // Commit creates Backlog tasks/goals with acceptance, dependency edges + text and parent links.
    let commit_path = format!("/api/v1/projects/{project}/briefs/{brief_id}/convert/commit");
    let commit = send_json(
        &app,
        Method::POST,
        &commit_path,
        headers_with(
            &session,
            &[("if-match", "W/\"1\""), ("idempotency-key", "conv-key-1")],
        ),
        Some(&json!({"drafts": drafts})),
    )
    .await;
    assert_eq!(commit.status, StatusCode::OK, "{}", commit.text);
    assert_eq!(commit.body["replayed"], false);
    assert_eq!(commit.body["links"].as_array().unwrap().len(), 2);
    assert_eq!(commit.body["tasks"].as_array().unwrap().len(), 2);
    let tasks = commit.body["tasks"].as_array().unwrap();
    let goal_task = tasks
        .iter()
        .find(|t| t["title"] == "Goal: checkout")
        .unwrap();
    let child_task = tasks
        .iter()
        .find(|t| t["title"] == "Build checkout")
        .unwrap();
    assert_eq!(goal_task["status"], "backlog");
    assert_eq!(child_task["status"], "backlog");
    assert_eq!(child_task["parent_id"], goal_task["id"]);
    assert_eq!(child_task["acceptance_criteria"], "- works at 1440");
    assert!(
        child_task["description"]
            .as_str()
            .unwrap()
            .contains("Dependencies:")
    );
    assert!(
        child_task["description"]
            .as_str()
            .unwrap()
            .contains("Goal: checkout")
    );
    let dependency_edges: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM task_dependencies WHERE task_id = $1 AND depends_on_task_id = $2",
    )
    .bind(Uuid::parse_str(child_task["id"].as_str().unwrap()).unwrap())
    .bind(Uuid::parse_str(goal_task["id"].as_str().unwrap()).unwrap())
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        dependency_edges, 1,
        "brief conversion must persist structured task dependency edges"
    );
    // No queue commands created (no hidden auto-queue).
    let commands: i64 =
        sqlx::query_scalar("SELECT count(*) FROM worker_commands WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(commands, 0, "conversion must not auto-queue tasks");
    let ready_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM tasks WHERE project_id = $1 AND status <> 'backlog'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(ready_count, 0);

    // Idempotent re-commit returns existing links/tasks without duplicates.
    let replay = send_json(
        &app,
        Method::POST,
        &commit_path,
        headers_with(
            &session,
            &[("if-match", "W/\"1\""), ("idempotency-key", "conv-key-1")],
        ),
        Some(&json!({"drafts": preview.body["drafts"]})),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body["replayed"], true);
    assert_eq!(replay.body["links"], commit.body["links"]);

    // Conflicting idempotency key payload on already-linked nodes -> 409.
    let mut changed = preview.body["drafts"].clone();
    changed[0]["title"] = json!("Different title");
    let conflict = send_json(
        &app,
        Method::POST,
        &commit_path,
        headers_with(
            &session,
            &[("if-match", "W/\"1\""), ("idempotency-key", "conv-key-1")],
        ),
        Some(&json!({"drafts": changed})),
    )
    .await;
    conflict.assert_error(StatusCode::CONFLICT, "idempotency_conflict");

    let tasks_after: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks WHERE project_id = $1")
        .bind(project)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(tasks_after, 2);
    let links: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM brief_node_links WHERE brief_id = $1 AND revision = 1",
    )
    .bind(Uuid::parse_str(brief_id).unwrap())
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(links, 2);

    // Conversion events/audit persisted.
    let converted_event: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'brief.converted'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(converted_event, 1);

    // Viewer cannot commit conversion; non-member 404.
    let viewer = seed_account(&app.pool, "p8-conv-viewer@example.test", "member").await;
    add_membership(&app.pool, project, viewer, "viewer", owner).await;
    let viewer_session = login(&app, "p8-conv-viewer@example.test").await;
    let denied = send_json(
        &app,
        Method::POST,
        &commit_path,
        headers_with(&viewer_session, &[]),
        Some(&json!({"drafts": preview.body["drafts"]})),
    )
    .await;
    denied.assert_error(StatusCode::FORBIDDEN, "forbidden");
}

#[tokio::test]
async fn brief_workspace_roundtrips_revisions_and_restores() {
    let Some(db) = migrated_test_db_or_skip("brief_workspace_roundtrip").await else {
        return;
    };
    let app = TestApp::new(&db, 64 * 1024 * 1024);
    let owner = seed_account(&app.pool, "p10-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p10-workspace", owner).await;
    let session = login(&app, "p10-owner@example.test").await;
    let workspace = json!({
        "schema_version": 2,
        "mode": "mock",
        "overview": {"summary": format!("Demo workspace {}", "x".repeat(70_000)), "apps": [{"key": "public", "name": "Public"}]},
        "spec_nodes": [{"id": "fn-home", "kind": "page", "title": "Home", "screen_id": "screen-home"}],
        "spec_edges": [{"id": "e1", "from": "fn-home", "to": "fn-home", "kind": "navigation"}],
        "screens": [{"id": "screen-home", "app_key": "public", "route": "/home", "title": "Home", "layout": "public_home", "sections": [{"id": "sec-1", "kind": "hero", "text": "Hero"}]}],
        "steps": [{"id": "s1", "title": "Home", "summary": "Search jobs", "status": "done"}],
        "diagrams": [{
            "id": "d1", "title": "Flow", "kind": "application_flow",
            "nodes": [{"id": "n1", "title": "Home", "x": 0.2, "y": 0.2}],
            "edges": []
        }],
        "data_models": [],
        "prototype": null,
        "plan": null,
        "activity": []
    });
    let created = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs"),
        headers_with(&session, &[]),
        Some(&json!({"title": "Workspace brief", "workspace": workspace})),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    assert_eq!(created.body["workspace"]["mode"], "mock");
    assert_eq!(created.body["workspace"]["spec_nodes"][0]["title"], "Home");
    assert_eq!(
        created.body["workspace"]["screens"][0]["sections"][0]["kind"],
        "hero"
    );
    assert_eq!(created.body["workspace"]["steps"][0]["title"], "Home");
    let brief_id = created.body["id"].as_str().unwrap().to_owned();

    let updated_workspace = json!({"schema_version": 1, "mode": "existing_project", "steps": []});
    let updated = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}"),
        headers_with(&session, &[("if-match", "W/\"1\"")]),
        Some(&json!({"workspace": updated_workspace})),
    )
    .await;
    assert_eq!(updated.status, StatusCode::OK, "{}", updated.text);
    assert_eq!(updated.body["revision"], 2);
    assert_eq!(updated.body["workspace"]["mode"], "existing_project");

    let revisions = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/revisions"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(revisions.status, StatusCode::OK, "{}", revisions.text);
    let items = revisions.body["items"].as_array().unwrap();
    assert_eq!(items[0]["content"]["workspace"]["mode"], "existing_project");
    assert_eq!(items[1]["content"]["workspace"]["mode"], "mock");

    let restored = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/revisions/1/restore"),
        headers_with(&session, &[("if-match", "W/\"2\"")]),
        Some(&json!({})),
    )
    .await;
    assert_eq!(restored.status, StatusCode::OK, "{}", restored.text);
    assert_eq!(restored.body["revision"], 3);
    assert_eq!(restored.body["workspace"]["mode"], "mock");

    let invalid = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs"),
        headers_with(&session, &[]),
        Some(&json!({"title": "Bad workspace", "workspace": []})),
    )
    .await;
    invalid.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    let oversized = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs"),
        headers_with(&session, &[]),
        Some(&json!({
            "title": "Oversized workspace",
            "workspace": {"schema_version": 2, "padding": "x".repeat(8 * 1024 * 1024 + 10)}
        })),
    )
    .await;
    oversized.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    let malformed_v2 = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs"),
        headers_with(&session, &[]),
        Some(&json!({
            "title": "Malformed v2 workspace",
            "workspace": {
                "schema_version": 2,
                "spec_nodes": {},
                "spec_edges": [{"id": "edge", "from": "missing", "to": "missing"}],
                "screens": []
            }
        })),
    )
    .await;
    malformed_v2.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
}

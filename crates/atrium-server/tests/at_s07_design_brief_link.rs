//! AT-S07 Design Studio study -> Brief origin link integration tests (real PostgreSQL):
//! persisted project/document/revision/step/screen/state link, create study from Brief node,
//! reopen resolution to the exact step and approved variant, revision change, removed node,
//! archived/foreign target fallback, and Design approval leaving Brief approval untouched without
//! enqueueing a merge.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::too_many_arguments
)]

#[path = "p2_07_support/mod.rs"]
mod p207;
#[path = "p4_06_support/mod.rs"]
mod p406;
#[path = "support/mod.rs"]
mod support;

use atrium_contracts::design::{CreateDesignDecisionRequest, DesignDecisionKind};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use base64::Engine as _;
use serde_json::{Value, json};
use sqlx::Row;
use uuid::Uuid;

use p207::{TestApp, bearer_headers, create_pat, png_bytes, send_json};
use p406::{design_url, pat_headers, request_json, study_child_url, upload_project_artifact};
use support::db::migrated_test_db_or_skip;

fn headers_with(session: &p207::Session, extra: &[(&str, &str)]) -> HeaderMap {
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

fn brief_body(title: &str, include_step_a: bool) -> Value {
    let mut nodes = vec![
        json!({
            "id": "step-b",
            "kind": "flowchart",
            "title": "Review confirmation",
            "text": "Confirm the order summary.",
            "x": 0.6,
            "y": 0.5
        }),
        json!({
            "id": "screen-1",
            "kind": "sketch",
            "title": "Checkout screen",
            "x": 0.3,
            "y": 0.4,
            "sketch_id": "sketch-1"
        }),
    ];
    if include_step_a {
        nodes.insert(
            0,
            json!({
                "id": "step-a",
                "kind": "flowchart",
                "title": "Checkout step",
                "text": "Show order totals and payment options.",
                "x": 0.2,
                "y": 0.3,
                "acceptance_criteria": ["Totals are visible", "Payment button is reachable"]
            }),
        );
    }
    json!({
        "title": title,
        "description": "Plain checkout brief",
        "graph": {"nodes": nodes, "edges": []},
        "sketches": [{
            "id": "sketch-1",
            "title": "Checkout screen",
            "canvas_width": 640,
            "canvas_height": 480,
            "shapes": [{
                "id": "shape-1",
                "kind": "rectangle",
                "x": 0.1,
                "y": 0.1,
                "width": 0.4,
                "height": 0.2,
                "label": "Pay"
            }]
        }]
    })
}

async fn create_brief(app: &TestApp, session: &p207::Session, project: Uuid, title: &str) -> Value {
    let response = send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs"),
        headers_with(session, &[]),
        Some(&brief_body(title, true)),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response.body
}

async fn patch_brief(
    app: &TestApp,
    session: &p207::Session,
    project: Uuid,
    brief_id: &str,
    expected_revision: u64,
    body: Value,
) -> Value {
    let response = send_json(
        app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}"),
        headers_with(
            session,
            &[("if-match", &format!("W/\"{expected_revision}\""))],
        ),
        Some(&body),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response.body
}

async fn create_linked_study(
    app: &TestApp,
    session: &p207::Session,
    project: Uuid,
    brief_id: &str,
    revision: u64,
    node_id: &str,
    screen: &str,
) -> Value {
    let response = send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/design-studies"),
        headers_with(session, &[]),
        Some(&json!({
            "brief_revision": revision,
            "node_id": node_id,
            "screen": screen,
            "state": {
                "selected_node_ids": [node_id],
                "selected_sketch_id": null
            }
        })),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response.body
}

#[tokio::test]
async fn study_creation_retries_from_brief_preserve_link_and_recheck_permissions() {
    let Some(db) = migrated_test_db_or_skip("at_s07_replay").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, session, _, _, _) =
        p406::seed_design_project(&app).await;
    let brief = create_brief(&app, &session, project, "Checkout brief").await;
    let id = brief["id"].as_str().unwrap();
    let url = format!("/api/v1/projects/{project}/briefs/{id}/design-studies");
    let headers = || headers_with(&session, &[("idempotency-key", "one-linked-action")]);
    let mut body = json!({"brief_revision":1,"node_id":"step-a","screen":"brief_editor",
        "state":{"selected_node_ids":["step-a"]}});
    let first = send_json(&app, Method::POST, &url, headers(), Some(&body)).await;
    let second = send_json(&app, Method::POST, &url, headers(), Some(&body)).await;
    for response in [&first, &second] {
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }
    assert_eq!(first.body["study"]["id"], second.body["study"]["id"]);
    assert_eq!(first.body["brief_link"], second.body["brief_link"]);
    assert_eq!(second.headers["x-atrium-idempotent-replay"], "true");
    let token = create_pat(
        &app.pool,
        manager,
        &[project],
        &["design:write"],
        false,
        "replay-scope",
    )
    .await;
    let mut narrow = bearer_headers(&token);
    narrow.insert(
        "idempotency-key",
        HeaderValue::from_static("one-linked-action"),
    );
    let denied = send_json(&app, Method::POST, &url, narrow, Some(&body)).await;
    denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    body["state"]["selected_node_ids"] = json!(["step-b"]);
    let conflict = send_json(&app, Method::POST, &url, headers(), Some(&body)).await;
    conflict.assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    let counts: (i64, i64) = sqlx::query_as(
        "SELECT
        (SELECT count(*) FROM design_study_brief_links WHERE project_id=$1),
        (SELECT count(*) FROM design_generation_jobs WHERE project_id=$1)",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(counts, (1, 1));
}

#[tokio::test]
async fn brief_study_link_resolves_exact_step_then_revision_removed_and_archived_targets() {
    let Some(db) = migrated_test_db_or_skip("at_s07_brief_link_lifecycle").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (
        _owner,
        _manager,
        _member,
        _viewer,
        _tester,
        _outsider,
        project,
        _project_b,
        _owner_session,
        manager_session,
        _member_session,
        _viewer_session,
        _tester_session,
    ) = p406::seed_design_project(&app).await;
    let brief = create_brief(&app, &manager_session, project, "Checkout brief").await;
    let brief_id = brief["id"].as_str().expect("brief id").to_owned();

    let created = create_linked_study(
        &app,
        &manager_session,
        project,
        &brief_id,
        1,
        "step-a",
        "brief_editor",
    )
    .await;
    assert_eq!(created["study"]["state"], "generating");
    assert_eq!(created["study"]["status"], "brief_ready");
    assert_eq!(created["study"]["task_id"], Value::Null);
    let study_id = created["study"]["id"]
        .as_str()
        .expect("study id")
        .to_owned();
    let link = &created["brief_link"];
    assert_eq!(link["study_id"], study_id);
    assert_eq!(link["project_id"], project.to_string());
    assert_eq!(link["brief_id"], brief_id);
    assert_eq!(link["brief_revision"], 1);
    assert_eq!(link["node_id"], "step-a");
    assert_eq!(link["screen"], "brief_editor");
    assert_eq!(link["state"]["selected_node_ids"][0], "step-a");
    assert_eq!(link["target_state"], "available");
    assert_eq!(link["revision_changed"], false);
    assert_eq!(link["node_present_at_revision"], true);
    assert_eq!(link["node_present_current"], true);
    assert_eq!(link["target_available"], true);
    assert_eq!(link["broken"], false);
    assert_eq!(link["variant_id"], Value::Null);
    assert_eq!(link["node_title"], "Checkout step");

    // Creation persisted the link and auto-approved/queued generation without touching Brief
    // approval or creating tasks/merge commands.
    let link_row: (Uuid, i64, String, String) = sqlx::query_as(
        "SELECT brief_id, brief_revision, node_id, screen FROM design_study_brief_links \
         WHERE study_id = $1 AND project_id = $2",
    )
    .bind(Uuid::parse_str(&study_id).expect("study uuid"))
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("persisted link");
    assert_eq!(link_row.0.to_string(), brief_id);
    assert_eq!(link_row.1, 1);
    assert_eq!(link_row.2, "step-a");
    assert_eq!(link_row.3, "brief_editor");
    let brief_status: String =
        sqlx::query_scalar("SELECT status FROM brief_documents WHERE id = $1")
            .bind(Uuid::parse_str(&brief_id).expect("brief uuid"))
            .fetch_one(&app.pool)
            .await
            .expect("brief status");
    assert_eq!(
        brief_status, "draft",
        "creating a study never approves the Brief"
    );
    let approved_revision: Option<i64> =
        sqlx::query_scalar("SELECT approved_revision FROM brief_documents WHERE id = $1")
            .bind(Uuid::parse_str(&brief_id).expect("brief uuid"))
            .fetch_one(&app.pool)
            .await
            .expect("approved revision");
    assert_eq!(approved_revision, None);
    let task_count: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks WHERE project_id = $1")
        .bind(project)
        .fetch_one(&app.pool)
        .await
        .expect("task count");
    assert_eq!(
        task_count, 0,
        "linked study creation creates no board tasks"
    );
    let merge_commands: i64 =
        sqlx::query_scalar("SELECT count(*) FROM worker_commands WHERE kind = 'merge_run'")
            .fetch_one(&app.pool)
            .await
            .expect("merge command count");
    assert_eq!(merge_commands, 0);

    // Reopening the study resolves the same persisted link through the dedicated endpoint.
    let reopened = send_json(
        &app,
        Method::GET,
        &design_url(project, &format!("/studies/{study_id}/brief-link")),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(reopened.status, StatusCode::OK, "{}", reopened.text);
    assert_eq!(reopened.body["brief_revision"], 1);
    assert_eq!(reopened.body["node_id"], "step-a");
    assert_eq!(reopened.body["target_state"], "available");

    // Additive migration replay is safe and preserves the persisted link.
    sqlx::raw_sql(include_str!(
        "../migrations/0078_design_study_brief_links.sql"
    ))
    .execute(&app.pool)
    .await
    .expect("replay 0078 migration");
    let replay_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM design_study_brief_links WHERE study_id = $1")
            .bind(Uuid::parse_str(&study_id).expect("study uuid"))
            .fetch_one(&app.pool)
            .await
            .expect("replay link count");
    assert_eq!(replay_count, 1);

    // Brief revision change (link remains pinned to revision 1; head is revision 2).
    let updated = patch_brief(
        &app,
        &manager_session,
        project,
        &brief_id,
        1,
        json!({"title": "Checkout brief v2", "description": "Updated description"}),
    )
    .await;
    assert_eq!(updated["revision"], 2);
    let after_revision = send_json(
        &app,
        Method::GET,
        &design_url(project, &format!("/studies/{study_id}/brief-link")),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        after_revision.status,
        StatusCode::OK,
        "{}",
        after_revision.text
    );
    assert_eq!(after_revision.body["brief_revision"], 1);
    assert_eq!(after_revision.body["current_brief_revision"], 2);
    assert_eq!(after_revision.body["revision_changed"], true);
    assert_eq!(after_revision.body["node_present_at_revision"], true);
    assert_eq!(after_revision.body["node_present_current"], true);
    assert_eq!(after_revision.body["target_state"], "revision_changed");
    assert_eq!(after_revision.body["target_available"], true);
    assert_eq!(after_revision.body["broken"], false);
    assert_eq!(after_revision.body["node_title"], "Checkout step");

    // Removing the linked node in revision 3 makes the target broken (safe fallback required).
    let removed = patch_brief(
        &app,
        &manager_session,
        project,
        &brief_id,
        2,
        json!({"graph": brief_body("ignored", false)["graph"], "sketches": brief_body("ignored", false)["sketches"]}),
    )
    .await;
    assert_eq!(removed["revision"], 3);
    let after_removed = send_json(
        &app,
        Method::GET,
        &design_url(project, &format!("/studies/{study_id}/brief-link")),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        after_removed.status,
        StatusCode::OK,
        "{}",
        after_removed.text
    );
    assert_eq!(after_removed.body["revision_changed"], true);
    assert_eq!(after_removed.body["node_present_at_revision"], true);
    assert_eq!(after_removed.body["node_present_current"], false);
    assert_eq!(after_removed.body["target_state"], "node_removed");
    assert_eq!(after_removed.body["target_available"], false);
    assert_eq!(after_removed.body["broken"], true);

    // Archiving the Brief yields target_missing / broken with no cross-project leakage.
    let archived = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/archive"),
        headers_with(&manager_session, &[("if-match", "W/\"3\"")]),
        Some(&json!({})),
    )
    .await;
    assert_eq!(archived.status, StatusCode::OK, "{}", archived.text);
    let after_archive = send_json(
        &app,
        Method::GET,
        &design_url(project, &format!("/studies/{study_id}/brief-link")),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        after_archive.status,
        StatusCode::OK,
        "{}",
        after_archive.text
    );
    assert_eq!(after_archive.body["target_state"], "target_missing");
    assert_eq!(after_archive.body["target_available"], false);
    assert_eq!(after_archive.body["broken"], true);
    assert_eq!(after_archive.body["node_present_at_revision"], true);
    assert_eq!(after_archive.body["node_title"], Value::Null);
    assert_eq!(after_archive.body["brief_title"], Value::Null);
    assert_eq!(after_archive.body["current_brief_revision"], Value::Null);
}

#[tokio::test]
async fn shared_sketch_reopens_with_only_the_explicit_second_node() {
    let Some(db) = migrated_test_db_or_skip("at_s07_shared_sketch").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, _, _, _, _, _, project, _, _, session, ..) = p406::seed_design_project(&app).await;
    let mut body = brief_body("Shared sketch", false);
    body["graph"]["nodes"].as_array_mut().unwrap().push(json!({
        "id":"screen-2","kind":"sketch","title":"Second screen",
        "sketch_id":"sketch-1","x":0.8,"y":0.5
    }));
    let base = format!("/api/v1/projects/{project}/briefs");
    let brief = send_json(
        &app,
        Method::POST,
        &base,
        headers_with(&session, &[]),
        Some(&body),
    )
    .await;
    assert_eq!(brief.status, StatusCode::OK, "{}", brief.text);
    let id = brief.body["id"].as_str().unwrap();
    let state = json!({"selected_node_ids":["screen-2"],"selected_sketch_id":"sketch-1"});
    let created = send_json(
        &app,
        Method::POST,
        &format!("{base}/{id}/design-studies"),
        headers_with(&session, &[]),
        Some(&json!({"brief_revision":1,"node_id":"screen-2",
        "screen":"brief_editor","state":state})),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let study = created.body["study"]["id"].as_str().unwrap();
    let link = send_json(
        &app,
        Method::GET,
        &design_url(project, &format!("/studies/{study}/brief-link")),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(link.body["node_id"], "screen-2");
    assert_eq!(link.body["state"], state);
}

#[tokio::test]
async fn workspace_links_use_the_screen_and_pinned_frame_even_with_an_empty_graph() {
    let Some(db) = migrated_test_db_or_skip("at_s07_workspace").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, _, _, _, _, _, project, _, _, session, ..) = p406::seed_design_project(&app).await;
    let mut workspace = json!({
        "schema_version": 2,
        "spec_nodes": [
            {"id":"flow","kind":"journey","title":"Flow","main":["visit"]},
            {"id":"visit","kind":"state","reference":"screen","title":"Visit"},
            {"id":"pay","kind":"action","parent_id":"screen","title":"Pay"},
            {"id":"screen","kind":"screen","title":"Form","frames":[
                {"image":0,"label":"Start"},{"image":1,"label":"Payment"}]},
            {"id":"item","kind":"page","title":"Catalog item","detail":"Review totals"}
        ],
        "steps":[{"id":"item","title":"Plan step","summary":"Confirm order"}]
    });
    let brief = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs"),
        headers_with(&session, &[]),
        Some(&json!({"title":"Imported","workspace":workspace})),
    )
    .await;
    assert_eq!(brief.status, StatusCode::OK, "{}", brief.text);
    assert_eq!(brief.body["graph"]["nodes"], json!([]));
    let id = brief.body["id"].as_str().unwrap();
    let url = format!("/api/v1/projects/{project}/briefs/{id}/design-studies");
    let mut links = Vec::new();
    for (screen, node, title) in [
        ("journeys:1", "screen", "Form"),
        ("journeys:1", "visit", "Visit"),
        ("journeys:0", "pay", "Pay"),
        ("journeys", "flow", "Flow"),
        ("catalog", "item", "Catalog item"),
        ("steps", "item", "Plan step"),
    ] {
        let selection = json!({"selected_node_ids":[node],"selected_sketch_id":null});
        let created = send_json(
            &app,
            Method::POST,
            &url,
            headers_with(&session, &[]),
            Some(&json!({"brief_revision":1,"node_id":node,"screen":screen,"state":selection})),
        )
        .await;
        assert_eq!(created.status, StatusCode::OK, "{screen} {}", created.text);
        assert_eq!(created.body["study"]["title"], title);
        if screen == "journeys:1" {
            assert!(
                created.body["study"]["brief"]
                    .as_str()
                    .unwrap()
                    .contains("Payment")
            );
        }
        let link = &created.body["brief_link"];
        assert_eq!(link["target_state"], "available");
        assert_eq!(link["state"], selection);
        assert_eq!(link["node_title"], title);
        assert_eq!(link["screen"], screen);
        let study = link["study_id"].as_str().unwrap();
        links.push((
            design_url(project, &format!("/studies/{study}/brief-link")),
            screen,
            node,
            title,
        ));
    }
    for (screen, node) in [
        ("brief_editor", "item"),
        ("steps", "flow"),
        ("journeys:2", "visit"),
        ("journeys:-1", "screen"),
        ("journeys:", "screen"),
        ("unknown", "item"),
    ] {
        let result = send_json(
            &app,
            Method::POST,
            &url,
            headers_with(&session, &[]),
            Some(&json!({"brief_revision":1,"node_id":node,"screen":screen})),
        )
        .await;
        result.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
    workspace["spec_nodes"][3]["frames"]
        .as_array_mut()
        .unwrap()
        .reverse();
    patch_brief(
        &app,
        &session,
        project,
        id,
        1,
        json!({"workspace":workspace}),
    )
    .await;
    for (path, screen, ..) in &links {
        let result = send_json(&app, Method::GET, path, session.read_headers(), None).await;
        assert_eq!(result.body["target_state"], "revision_changed");
        let expected = match *screen {
            "journeys:0" => "journeys:1",
            "journeys:1" => "journeys:0",
            other => other,
        };
        assert_eq!(result.body["screen"], expected);
    }
    workspace["spec_nodes"][3]["frames"]
        .as_array_mut()
        .unwrap()
        .reverse();
    // Replacement at the old index is not the pinned frame.
    workspace["spec_nodes"][3]["frames"][1] = json!({"image":2,"label":"Unrelated"});
    workspace["spec_nodes"][4]["title"] = json!("Renamed");
    workspace["steps"] = json!([]);
    patch_brief(
        &app,
        &session,
        project,
        id,
        2,
        json!({"workspace":workspace}),
    )
    .await;
    // Creation from an older revision resolves only that snapshot; the current frame is gone.
    let historical =
        create_linked_study(&app, &session, project, id, 1, "visit", "journeys:1").await;
    assert_eq!(historical["brief_link"]["target_state"], "node_removed");
    assert_eq!(historical["brief_link"]["node_present_at_revision"], true);
    for (path, screen, node, title) in links {
        let result = send_json(&app, Method::GET, &path, session.read_headers(), None).await;
        assert_eq!(result.status, StatusCode::OK, "{}", result.text);
        let link = result.body;
        assert_eq!(link["brief_revision"], 1);
        assert_eq!(link["current_brief_revision"], 3);
        assert_eq!(link["node_id"], node);
        assert_eq!(link["screen"], screen);
        assert_eq!(link["node_title"], title);
        assert_eq!(link["state"]["selected_node_ids"], json!([node]));
        let removed = matches!(screen, "journeys:1" | "steps");
        assert_eq!(
            link["target_state"],
            if removed {
                "node_removed"
            } else {
                "revision_changed"
            }
        );
        assert_eq!(link["broken"], removed);
        assert_eq!(link["target_available"], !removed);
    }
}

#[tokio::test]
async fn brief_study_link_rejects_foreign_project_briefs_and_reads() {
    let Some(db) = migrated_test_db_or_skip("at_s07_brief_link_isolation").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (
        _owner,
        _manager,
        member,
        _viewer,
        _tester,
        _outsider,
        project,
        project_b,
        _owner_session,
        manager_session,
        _member_session,
        _viewer_session,
        _tester_session,
    ) = p406::seed_design_project(&app).await;
    let outsider_session = p207::login(&app, "p406-outsider@example.test").await;
    let brief = create_brief(&app, &manager_session, project, "Project A brief").await;
    let brief_id = brief["id"].as_str().expect("brief id").to_owned();
    let created = create_linked_study(
        &app,
        &manager_session,
        project,
        &brief_id,
        1,
        "step-a",
        "brief_editor",
    )
    .await;
    let study_id = created["study"]["id"]
        .as_str()
        .expect("study id")
        .to_owned();

    // Brief B belongs to project B. Path under project A must not resolve it (404, no leak).
    let foreign_brief = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_b}/briefs"),
        headers_with(&outsider_session, &[]),
        Some(&brief_body("Project B secret brief", true)),
    )
    .await;
    assert_eq!(
        foreign_brief.status,
        StatusCode::OK,
        "{}",
        foreign_brief.text
    );
    let foreign_brief_id = foreign_brief.body["id"]
        .as_str()
        .expect("brief B id")
        .to_owned();
    let cross_path = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs/{foreign_brief_id}/design-studies"),
        headers_with(&manager_session, &[]),
        Some(&json!({"brief_revision": 1, "node_id": "step-a"})),
    )
    .await;
    cross_path.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Project B path with a caller who is not a member of project B is also invisible.
    let foreign_caller = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_b}/briefs/{foreign_brief_id}/design-studies"),
        headers_with(&manager_session, &[]),
        Some(&json!({"brief_revision": 1, "node_id": "step-a"})),
    )
    .await;
    foreign_caller.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Reading project A's study link through project B path is 404 project-isolated.
    let foreign_read = send_json(
        &app,
        Method::GET,
        &design_url(project_b, &format!("/studies/{study_id}/brief-link")),
        outsider_session.read_headers(),
        None,
    )
    .await;
    foreign_read.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Viewer/read-only/without design:write cannot create a study from Brief.
    let viewer_session = p207::login(&app, "p406-viewer@example.test").await;
    let viewer_create = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/design-studies"),
        headers_with(&viewer_session, &[]),
        Some(&json!({"brief_revision": 1, "node_id": "step-a"})),
    )
    .await;
    viewer_create.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let read_only_pat = create_pat(
        &app.pool,
        member,
        &[project],
        &["design:read"],
        false,
        "at-s07-ro",
    )
    .await;
    let ro_create = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/design-studies"),
        bearer_headers(&read_only_pat),
        Some(&json!({"brief_revision": 1, "node_id": "step-a"})),
    )
    .await;
    ro_create.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let write_pat = create_pat(
        &app.pool,
        member,
        &[project],
        &["design:write"],
        false,
        "at-s07-w",
    )
    .await;
    let write_create = send_json(
        &app,
        Method::GET,
        &design_url(project, &format!("/studies/{study_id}/brief-link")),
        pat_headers(&write_pat),
        None,
    )
    .await;
    write_create.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let read = send_json(
        &app,
        Method::GET,
        &design_url(project, &format!("/studies/{study_id}/brief-link")),
        pat_headers(&read_only_pat),
        None,
    )
    .await;
    read.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let create = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/design-studies"),
        bearer_headers(&write_pat),
        Some(&json!({"brief_revision":1,"node_id":"step-a"})),
    )
    .await;
    create.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let scoped = create_pat(
        &app.pool,
        member,
        &[project],
        &["design:read", "task:read"],
        false,
        "at-s07-both",
    )
    .await;
    let allowed = send_json(
        &app,
        Method::GET,
        &design_url(project, &format!("/studies/{study_id}/brief-link")),
        pat_headers(&scoped),
        None,
    )
    .await;
    assert_eq!(allowed.status, StatusCode::OK, "{}", allowed.text);

    // Creating a study from a non-existent Brief node/revision returns validation errors.
    let missing_node = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/design-studies"),
        headers_with(&manager_session, &[]),
        Some(&json!({"brief_revision": 1, "node_id": "missing-step"})),
    )
    .await;
    missing_node.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let missing_revision = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/design-studies"),
        headers_with(&manager_session, &[]),
        Some(&json!({"brief_revision": 99, "node_id": "step-a"})),
    )
    .await;
    missing_revision.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    // Strict request validation: unknown fields are malformed; unsafe/empty values and invalid
    // persisted selection state are rejected with 422 validation_failed.
    let unknown_field = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/design-studies"),
        headers_with(&manager_session, &[]),
        Some(&json!({
            "brief_revision": 1,
            "node_id": "step-a",
            "extra": true
        })),
    )
    .await;
    unknown_field.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let invalid_bodies = [
        json!({"brief_revision": 0, "node_id": "step-a"}),
        json!({"brief_revision": u64::MAX, "node_id": "step-a"}),
        json!({"brief_revision": 1, "node_id": ""}),
        json!({"brief_revision": 1, "node_id": "bad node"}),
        json!({"brief_revision": 1, "node_id": "step-a", "screen": ""}),
        json!({"brief_revision": 1, "node_id": "step-a", "screen": "bad screen"}),
        json!({
            "brief_revision": 1,
            "node_id": "step-a",
            "state": {"selected_node_ids": "step-a"}
        }),
        json!({
            "brief_revision": 1,
            "node_id": "step-a",
            "state": {"selected_node_ids": ["step-a", "bad node"]}
        }),
        json!({
            "brief_revision": 1,
            "node_id": "step-a",
            "state": {"selected_sketch_id": 42}
        }),
        json!({
            "brief_revision": 1,
            "node_id": "step-a",
            "state": {"selected_node_ids": ["missing-step"]}
        }),
        json!({
            "brief_revision": 1,
            "node_id": "step-a",
            "state": {"selected_sketch_id": "missing-sketch"}
        }),
        json!({
            "brief_revision": 1,
            "node_id": "step-a",
            "state": {"blob": "x".repeat(9_000)}
        }),
    ];
    for body in invalid_bodies {
        let response = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/projects/{project}/briefs/{brief_id}/design-studies"),
            headers_with(&manager_session, &[]),
            Some(&body),
        )
        .await;
        response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }

    // Durable trigger rejects forging a cross-project link at the database layer.
    let forge = sqlx::query(
        "UPDATE design_study_brief_links SET brief_id = $1 \
         WHERE study_id = $2 AND project_id = $3",
    )
    .bind(Uuid::parse_str(&foreign_brief_id).expect("brief B uuid"))
    .bind(Uuid::parse_str(&study_id).expect("study uuid"))
    .bind(project)
    .execute(&app.pool)
    .await;
    assert!(
        forge.is_err(),
        "cross-project Brief link must be rejected by trigger"
    );
}

#[tokio::test]
async fn design_approval_links_selected_variant_without_changing_brief_approval_or_merging() {
    let Some(db) = migrated_test_db_or_skip("at_s07_design_approval_no_brief_change").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (
        _owner,
        _manager,
        _member,
        _viewer,
        _tester,
        _outsider,
        project,
        _project_b,
        _owner_session,
        manager_session,
        member_session,
        _viewer_session,
        _tester_session,
    ) = p406::seed_design_project(&app).await;
    let mut body = brief_body("Approved brief", true);
    body["workspace"] = json!({"schema_version":2,"spec_nodes":[
        {"id":"checkout","kind":"screen","title":"Checkout screen","frames":[
            {"image":0,"label":"Cart"},{"image":1,"label":"Payment"}]}
    ]});
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs"),
        headers_with(&manager_session, &[]),
        Some(&body),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let brief = response.body;
    let brief_id = brief["id"].as_str().expect("brief id").to_owned();

    // Two named sources with identical bytes must remain distinguishable.
    let png = base64::engine::general_purpose::STANDARD
        .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=")
        .unwrap();
    let (mime, bytes) = p207::multipart_request_body(&[p207::file_part(
        "file",
        Some("test.png"),
        Some("image/png"),
        &png,
    )]);
    let upload = p207::send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/images"),
        headers_with(&manager_session, &[("content-type", &mime)]),
        Some(bytes),
    )
    .await;
    assert_eq!(upload.status, StatusCode::CREATED, "{}", upload.text);
    let image = &upload.body["image"]["id"];
    body["workspace"]["journey_images"] = json!(["cart.png", "pay.png"]);
    body["workspace"]["journey_previews"] = json!(["UklGRg==", "UklGRg=="]);
    body["workspace"]["journey_original_ids"] = json!({"0":image,"1":image});
    let saved = patch_brief(
        &app,
        &manager_session,
        project,
        &brief_id,
        1,
        json!({"workspace":body["workspace"]}),
    )
    .await;
    body["workspace"] = saved["workspace"].clone();
    let payment = body["workspace"]["journey_original_bindings"]["1"].clone();
    assert!(payment.is_string());

    // Human-approve the Brief first (submit -> approve), then create the linked study from it.
    let submitted = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/review/submit"),
        headers_with(&manager_session, &[("if-match", "W/\"2\"")]),
        Some(&json!({})),
    )
    .await;
    assert_eq!(submitted.status, StatusCode::OK, "{}", submitted.text);
    let submitted_revision = submitted.body["revision"]
        .as_u64()
        .expect("submitted revision");
    let approved_brief = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}/review/approve"),
        headers_with(
            &manager_session,
            &[("if-match", &format!("W/\"{submitted_revision}\""))],
        ),
        Some(&json!({})),
    )
    .await;
    assert_eq!(
        approved_brief.status,
        StatusCode::OK,
        "{}",
        approved_brief.text
    );
    let brief_revision = approved_brief.body["revision"]
        .as_u64()
        .expect("brief revision");
    assert_eq!(approved_brief.body["status"], "approved");
    let approved_revision_before = approved_brief.body["approved_revision"].as_u64();
    let approved_at_before = approved_brief.body["approved_at"].clone();
    let brief_revision_before = approved_brief.body["revision"].clone();

    let created = create_linked_study(
        &app,
        &manager_session,
        project,
        &brief_id,
        brief_revision,
        "checkout",
        "journeys:1",
    )
    .await;
    let study_id = created["study"]["id"]
        .as_str()
        .expect("study id")
        .to_owned();
    let study_uuid = Uuid::parse_str(&study_id).expect("study uuid");
    let brief_uuid = Uuid::parse_str(&brief_id).expect("brief uuid");

    // Prepare one ready variant for human approval.
    let preview = upload_project_artifact(
        &app,
        &member_session,
        project,
        "desktop.html",
        "preview_html",
        b"<!doctype html><html><body><h1>Desktop variant</h1></body></html>",
    )
    .await;
    let screenshot = upload_project_artifact(
        &app,
        &member_session,
        project,
        "desktop.png",
        "screenshot",
        &png_bytes(),
    )
    .await;
    let preview_id = Uuid::parse_str(preview["id"].as_str().expect("preview id")).expect("uuid");
    let screenshot_id =
        Uuid::parse_str(screenshot["id"].as_str().expect("screenshot id")).expect("uuid");
    let round_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM design_rounds WHERE study_id = $1 ORDER BY round_number DESC LIMIT 1",
    )
    .bind(study_uuid)
    .fetch_one(&app.pool)
    .await
    .expect("round id");
    let variant_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO design_variants \
         (id, study_id, round_id, variant_key, name, viewport, route, theme, position, status, \
          state, renderer_adapter, renderer_version, preview_artifact_id, screenshot_artifact_id) \
         VALUES ($1, $2, $3, 'desktop', 'Desktop 1440', \
                 '{\"width\":1440,\"height\":900,\"device_scale_factor\":1.0}'::jsonb, '/', 'light', \
                 0, 'ready', 'ready', 'static-html', '0.1.0', $4, $5)",
    )
    .bind(variant_id)
    .bind(study_uuid)
    .bind(round_id)
    .bind(preview_id)
    .bind(screenshot_id)
    .execute(&app.pool)
    .await
    .expect("variant insert");
    sqlx::query(
        "UPDATE design_generation_jobs SET state = 'succeeded', finished_at = now(), \
         updated_at = now() WHERE study_id = $1 AND state IN ('queued', 'running')",
    )
    .bind(study_uuid)
    .execute(&app.pool)
    .await
    .expect("complete generation");
    sqlx::query(
        "UPDATE design_rounds SET state = 'ready', source_ref = COALESCE(source_ref, 'dev'), \
         updated_at = now() WHERE id = $1",
    )
    .bind(round_id)
    .execute(&app.pool)
    .await
    .expect("round ready");
    sqlx::query(
        "UPDATE design_studies SET state = 'variants_ready', status = 'awaiting_decision', \
         revision = revision + 1, updated_at = now() WHERE id = $1",
    )
    .bind(study_uuid)
    .execute(&app.pool)
    .await
    .expect("study ready");

    let decision = CreateDesignDecisionRequest {
        expected_variant_revision: None,
        decision: DesignDecisionKind::ApproveVariant,
        variant_id: Some(
            atrium_contracts::ids::DesignVariantId::parse(&variant_id.to_string())
                .expect("variant id"),
        ),
        feedback: Some("Ship this variant.".to_owned()),
        expected_revision: None,
    };
    let approved = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study_uuid, "/decisions"),
        headers_with(&manager_session, &[]),
        Some(&request_json(&decision)),
    )
    .await;
    assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);
    assert_eq!(approved.body["study"]["state"], "approved");
    assert_eq!(
        approved.body["study"]["selected_variant_id"],
        variant_id.to_string()
    );

    // The persisted link now resolves the approved variant and the original Brief step/revision.
    let link = send_json(
        &app,
        Method::GET,
        &design_url(project, &format!("/studies/{study_id}/brief-link")),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(link.status, StatusCode::OK, "{}", link.text);
    assert_eq!(link.body["brief_id"], brief_id);
    assert_eq!(link.body["brief_revision"], brief_revision);
    assert_eq!(link.body["node_id"], "checkout");
    assert_eq!(link.body["screen"], "journeys:1");
    assert_eq!(link.body["variant_id"], variant_id.to_string());
    assert_eq!(link.body["round_id"], round_id.to_string());
    assert_eq!(link.body["target_state"], "available");
    assert_eq!(link.body["target_available"], true);

    // Design approval never changes Brief approval/status and never enqueues a merge.
    let brief_after = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/briefs/{brief_id}"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(brief_after.status, StatusCode::OK, "{}", brief_after.text);
    assert_eq!(brief_after.body["status"], "approved");
    assert_eq!(brief_after.body["workspace"], body["workspace"]);
    assert_eq!(
        brief_after.body["approved_revision"].as_u64(),
        approved_revision_before
    );
    assert_eq!(brief_after.body["approved_at"], approved_at_before);
    assert_eq!(brief_after.body["revision"], brief_revision_before);
    let brief_status_db: String =
        sqlx::query_scalar("SELECT status FROM brief_documents WHERE id = $1 AND project_id = $2")
            .bind(brief_uuid)
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("brief status db");
    assert_eq!(brief_status_db, "approved");
    let merge_commands: i64 =
        sqlx::query_scalar("SELECT count(*) FROM worker_commands WHERE kind = 'merge_run'")
            .fetch_one(&app.pool)
            .await
            .expect("merge command count");
    assert_eq!(
        merge_commands, 0,
        "design approval must never enqueue merge"
    );
    let command_kinds: Vec<String> =
        sqlx::query_scalar("SELECT DISTINCT kind FROM worker_commands ORDER BY kind")
            .fetch_all(&app.pool)
            .await
            .expect("command kinds");
    assert!(command_kinds.iter().all(|kind| kind != "merge_run"));
    // Sanity: the approved study still exists independently of tasks/merge and the Brief
    // approval row was not rewritten by the link update.
    let link_row =
        sqlx::query("SELECT variant_id FROM design_study_brief_links WHERE study_id = $1")
            .bind(study_uuid)
            .fetch_one(&app.pool)
            .await
            .expect("link row");
    let stored_variant: Option<Uuid> = link_row.try_get("variant_id").expect("variant");
    assert_eq!(stored_variant, Some(variant_id));

    let mut ws = body["workspace"].clone();
    ws["journey_images"][1] = json!("renamed.png");
    let renamed = patch_brief(
        &app,
        &manager_session,
        project,
        &brief_id,
        brief_revision,
        json!({"workspace":ws}),
    )
    .await;
    assert_eq!(
        renamed["workspace"]["journey_original_bindings"]["1"],
        payment
    );
    ws["journey_images"] = json!(["renamed.png", "cart.png"]);
    ws["spec_nodes"][0]["frames"] =
        json!([{"image":0,"label":"Renamed"},{"image":1,"label":"Cart"}]);
    let reordered = patch_brief(
        &app,
        &manager_session,
        project,
        &brief_id,
        brief_revision + 1,
        json!({"workspace":ws}),
    )
    .await;
    assert_eq!(
        reordered["workspace"]["journey_original_bindings"]["0"],
        payment
    );
    let path = design_url(project, &format!("/studies/{study_id}/brief-link"));
    let moved = send_json(
        &app,
        Method::GET,
        &path,
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(moved.body["screen"], "journeys:0");
    assert_eq!(moved.body["variant_id"], variant_id.to_string());
    assert_eq!(moved.body["round_id"], round_id.to_string());
    assert_eq!(moved.body["brief_revision"], brief_revision);
    assert_eq!(moved.body["target_state"], "revision_changed");
    ws["spec_nodes"][0]["frames"][0]["image"] = json!(1);
    patch_brief(
        &app,
        &manager_session,
        project,
        &brief_id,
        brief_revision + 2,
        json!({"workspace":ws}),
    )
    .await;
    let gone = send_json(
        &app,
        Method::GET,
        &path,
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(gone.body["target_state"], "node_removed");
    assert_eq!(gone.body["target_available"], false);
    assert_eq!(gone.body["variant_id"], variant_id.to_string());
}

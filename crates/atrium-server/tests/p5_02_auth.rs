//! P5-02 HTTP auth matrix: roles, PAT scopes/read-only/allowlist, CSRF, agent-token denial,
//! non-member 404, archived 409, error envelopes and upload auth ordering.

#![allow(clippy::too_many_lines, clippy::similar_names)]

#[path = "p2_07_support/mod.rs"]
mod p2_07_support;
#[path = "p5_02_support/mod.rs"]
mod p5_support;
#[path = "support/mod.rs"]
mod support;

use axum::http::{Method, StatusCode};
use serde_json::json;
use uuid::Uuid;

use p2_07_support::{
    add_membership, bearer_headers, create_pat, login, seed_account, seed_project, send, send_json,
};
use p5_support::*;
use support::db::migrated_test_db_or_skip;

struct Actors {
    owner: Uuid,
    member: Uuid,
    viewer: Uuid,
    project: Uuid,
    other_project: Uuid,
}

async fn setup(app: &P5App) -> Actors {
    let owner = seed_account(&app.pool, "auth-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p5-auth", owner).await;
    let other_project = seed_project(&app.pool, "p5-auth-other", owner).await;
    let manager = seed_account(&app.pool, "auth-manager@example.test", "member").await;
    let member = seed_account(&app.pool, "auth-member@example.test", "member").await;
    let viewer = seed_account(&app.pool, "auth-viewer@example.test", "member").await;
    let tester = seed_account(&app.pool, "auth-tester@example.test", "member").await;
    let _outsider = seed_account(&app.pool, "auth-outsider@example.test", "member").await;
    add_membership(&app.pool, project, manager, "manager", owner).await;
    add_membership(&app.pool, project, member, "member", owner).await;
    add_membership(&app.pool, project, viewer, "viewer", owner).await;
    add_membership(&app.pool, project, tester, "tester", owner).await;
    Actors {
        owner,
        member,
        viewer,
        project,
        other_project,
    }
}

fn meta() -> serde_json::Value {
    screenshot_metadata(
        320,
        200,
        vec![annotation_rect(0.1, 0.1, 0.2, 0.2, Some("auth note"))],
    )
}

#[tokio::test]
async fn role_matrix_and_agent_csrf_errors() {
    let Some(db) = migrated_test_db_or_skip("role_matrix_and_agent_csrf_errors").await else {
        return;
    };
    let app = default_app(&db);
    let actors = setup(&app).await;
    let shot = png_bytes(320, 200, 0);
    let meta = meta();

    // 401 envelope for missing credentials.
    let response = upload_capture(
        &app,
        actors.project,
        &axum::http::HeaderMap::new(),
        &meta,
        Some(&shot),
        None,
        None,
        "x.png",
        Some("image/png"),
    )
    .await;
    response.assert_error(StatusCode::UNAUTHORIZED, "auth_required");
    assert_eq!(response.request_id().to_string().len(), 36);

    // Owner/manager/member/viewer/tester sessions can submit captures (CaptureWrite).
    for (email, expected_ok) in [
        ("auth-owner@example.test", true),
        ("auth-manager@example.test", true),
        ("auth-member@example.test", true),
        ("auth-viewer@example.test", true),
        ("auth-tester@example.test", true),
        ("auth-outsider@example.test", false),
    ] {
        let session = login(&app, email).await;
        let response = upload_capture(
            &app,
            actors.project,
            &session.mutation_headers(),
            &meta,
            Some(&shot),
            None,
            None,
            "x.png",
            Some("image/png"),
        )
        .await;
        if expected_ok {
            assert_eq!(
                response.status,
                StatusCode::OK,
                "{email}: {}",
                response.text
            );
        } else {
            response.assert_error(StatusCode::NOT_FOUND, "not_found");
        }
    }

    // Missing CSRF on cookie mutation -> 403 csrf_failed.
    let member_session = login(&app, "auth-member@example.test").await;
    let response = upload_capture(
        &app,
        actors.project,
        &member_session.read_headers(),
        &meta,
        Some(&shot),
        None,
        None,
        "x.png",
        Some("image/png"),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "csrf_failed");

    // Viewer/tester may capture but cannot create/attach tasks (viewer/tester have no TaskWrite).
    let viewer_session = login(&app, "auth-viewer@example.test").await;
    let task_id = create_task(
        &app.pool,
        actors.project,
        actors.owner,
        atrium_core::TaskKind::VisualTask,
        "Auth task",
    )
    .await;
    let mut linked_meta = meta.clone();
    linked_meta["task_id"] = json!(task_id.to_string());
    let response = upload_capture(
        &app,
        actors.project,
        &viewer_session.mutation_headers(),
        &linked_meta,
        Some(&shot),
        None,
        None,
        "linked.png",
        Some("image/png"),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task_id}/rounds"),
        viewer_session.mutation_headers(),
        Some(&json!({"capture_id": Uuid::now_v7().to_string()})),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "forbidden");

    // Member can link capture to task; outsider cannot see capture/round/list (404).
    let member_upload = upload_capture(
        &app,
        actors.project,
        &member_session.mutation_headers(),
        &meta,
        Some(&shot),
        None,
        None,
        "linked.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(
        member_upload.status,
        StatusCode::OK,
        "{}",
        member_upload.text
    );
    let capture_id = member_upload.body["capture"]["id"].as_str().unwrap();
    let outsider_session = login(&app, "auth-outsider@example.test").await;
    for (method, uri) in [
        (Method::GET, format!("/api/v1/captures/{capture_id}")),
        (
            Method::GET,
            format!("/api/v1/projects/{}/captures", actors.project),
        ),
        (Method::GET, format!("/api/v1/tasks/{task_id}/rounds")),
    ] {
        let response = send_json(
            &app,
            method.clone(),
            &uri,
            outsider_session.read_headers(),
            None,
        )
        .await;
        response.assert_error(StatusCode::NOT_FOUND, "not_found");
    }
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/captures/{capture_id}/task"),
        outsider_session.mutation_headers(),
        Some(&json!({"title": "Outsider task"})),
    )
    .await;
    response.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Agent token denied on non-worker visual routes by the shared token policy middleware.
    let agent_token = create_agent_token(&app.pool, actors.owner, &[actors.project]).await;
    let agent_headers = bearer_headers(&agent_token);
    for (method, uri) in [
        (
            Method::POST,
            format!("/api/v1/projects/{}/captures", actors.project),
        ),
        (
            Method::GET,
            format!("/api/v1/projects/{}/captures", actors.project),
        ),
        (Method::GET, format!("/api/v1/captures/{capture_id}")),
        (Method::GET, format!("/api/v1/tasks/{task_id}/rounds")),
        (Method::GET, "/api/v1/me/notifications".to_owned()),
    ] {
        let response = send(&app, method.clone(), &uri, agent_headers.clone(), None).await;
        response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    }

    // Archived project: mutations 409, reads remain allowed.
    let archived_project = seed_project(&app.pool, "p5-archived", actors.owner).await;
    add_membership(
        &app.pool,
        archived_project,
        actors.member,
        "member",
        actors.owner,
    )
    .await;
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(archived_project)
        .execute(&app.pool)
        .await
        .expect("archive project");
    let response = upload_capture(
        &app,
        archived_project,
        &member_session.mutation_headers(),
        &meta,
        Some(&shot),
        None,
        None,
        "archived.png",
        Some("image/png"),
    )
    .await;
    response.assert_error(StatusCode::CONFLICT, "conflict");
    let response = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{archived_project}/captures"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let response = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{archived_project}/needs-attention"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn pat_scopes_read_only_allowlist_and_project_isolation() {
    let Some(db) =
        migrated_test_db_or_skip("pat_scopes_read_only_allowlist_and_project_isolation").await
    else {
        return;
    };
    let app = default_app(&db);
    let actors = setup(&app).await;
    let shot = png_bytes(320, 200, 0);
    let meta = meta();
    let task_id = create_task(
        &app.pool,
        actors.project,
        actors.owner,
        atrium_core::TaskKind::VisualTask,
        "PAT task",
    )
    .await;

    let full_pat = create_pat(
        &app.pool,
        actors.member,
        &[actors.project],
        &[
            "capture:read",
            "capture:write",
            "artifact:read",
            "task:read",
            "task:write",
            "events:read",
            "run:read",
            "run:write",
        ],
        false,
        "P5 full PAT",
    )
    .await;
    let full_headers = bearer_headers(&full_pat);
    let response = upload_capture(
        &app,
        actors.project,
        &full_headers,
        &meta,
        Some(&shot),
        None,
        None,
        "pat.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let capture_id = response.body["capture"]["id"].as_str().unwrap().to_owned();
    let response = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/captures/{capture_id}"),
        full_headers.clone(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    // Full PAT can create task from capture (task:write + capture:write).
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/captures/{capture_id}/task"),
        full_headers.clone(),
        Some(&json!({"title": "PAT-created task"})),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    // Full PAT with task:write but no capture:write on attach path is denied if missing capture scope.
    let task_only_pat = create_pat(
        &app.pool,
        actors.member,
        &[actors.project],
        &["task:read", "task:write", "capture:read"],
        false,
        "P5 task-only PAT",
    )
    .await;
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task_id}/rounds"),
        {
            let mut headers = bearer_headers(&task_only_pat);
            headers.insert(
                axum::http::header::CONTENT_TYPE,
                axum::http::HeaderValue::from_static("application/json"),
            );
            headers
        },
        Some(&json!({"capture_id": capture_id})),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Read-only PAT denies every mutation but allows capture reads.
    let read_only_pat = create_pat(
        &app.pool,
        actors.member,
        &[actors.project],
        &["capture:read", "capture:write", "task:read", "task:write"],
        true,
        "P5 read-only PAT",
    )
    .await;
    let readonly_headers = bearer_headers(&read_only_pat);
    let response = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/captures/{capture_id}"),
        readonly_headers.clone(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let response = upload_capture(
        &app,
        actors.project,
        &readonly_headers,
        &meta,
        Some(&shot),
        None,
        None,
        "ro.png",
        Some("image/png"),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/captures/{capture_id}/task"),
        readonly_headers,
        Some(&json!({"title": "Read-only cannot create"})),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // PAT missing capture scope -> 403 insufficient_scope after project visibility check.
    let wrong_scope_pat = create_pat(
        &app.pool,
        actors.member,
        &[actors.project],
        &["task:read", "project:read"],
        false,
        "P5 wrong scope PAT",
    )
    .await;
    let response = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{}/captures", actors.project),
        bearer_headers(&wrong_scope_pat),
        None,
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let response = upload_capture(
        &app,
        actors.project,
        &{
            let mut h = bearer_headers(&wrong_scope_pat);
            h.insert(
                axum::http::header::CONTENT_TYPE,
                axum::http::HeaderValue::from_static("multipart/form-data; boundary=x"),
            );
            h
        },
        &meta,
        Some(&shot),
        None,
        None,
        "x.png",
        Some("image/png"),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // PAT allowlist excludes project -> 404 hidden (including post-auth detail).
    let other_pat = create_pat(
        &app.pool,
        actors.member,
        &[actors.other_project],
        &["capture:read", "capture:write", "task:read", "task:write"],
        false,
        "P5 other project PAT",
    )
    .await;
    let other_headers = bearer_headers(&other_pat);
    let response = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{}/captures", actors.project),
        other_headers.clone(),
        None,
    )
    .await;
    response.assert_error(StatusCode::NOT_FOUND, "not_found");
    let response = upload_capture(
        &app,
        actors.project,
        &other_headers,
        &meta,
        Some(&shot),
        None,
        None,
        "x.png",
        Some("image/png"),
    )
    .await;
    response.assert_error(StatusCode::NOT_FOUND, "not_found");
    let response = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/captures/{capture_id}"),
        other_headers,
        None,
    )
    .await;
    response.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Viewer PAT with capture:write can submit captures without task link, not attach tasks.
    let viewer_pat = create_pat(
        &app.pool,
        actors.viewer,
        &[actors.project],
        &["capture:read", "capture:write", "task:read"],
        false,
        "P5 viewer PAT",
    )
    .await;
    let response = upload_capture(
        &app,
        actors.project,
        &bearer_headers(&viewer_pat),
        &meta,
        Some(&shot),
        None,
        None,
        "viewer.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);

    db.cleanup().await.expect("cleanup");
}

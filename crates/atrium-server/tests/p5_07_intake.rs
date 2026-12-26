//! P5-07 task intake/attach: create Backlog `VisualTask` from capture, bounded context copy without
//! media duplication/secrets, idempotency, monotonic round links, attach to existing task, role,
//! scope, isolation and archived-project checks.

#![allow(clippy::too_many_lines, clippy::similar_names)]

#[path = "p2_07_support/mod.rs"]
mod p2_07_support;
#[path = "p5_02_support/mod.rs"]
mod p5_support;
#[path = "support/mod.rs"]
mod support;

use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use serde_json::json;

use p2_07_support::{
    add_membership, bearer_headers, create_pat, login, seed_account, seed_project, send_json,
};
use p5_support::*;
use support::db::migrated_test_db_or_skip;

fn idem_headers(session: &p2_07_support::Session, key: &str) -> HeaderMap {
    let mut headers = session.mutation_headers();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_str(key).expect("idempotency key"),
    );
    headers
}

async fn desktop_capture(app: &p2_07_support::TestApp) -> (p2_07_support::Session, String) {
    let owner = seed_account(&app.pool, "capture@example.test", "owner").await;
    let project = seed_project(&app.pool, "capture-recovery", owner).await;
    let session = login(app, "capture@example.test").await;
    let mut metadata = screenshot_metadata(320, 200, vec![]);
    metadata["source"] = json!("desktop");
    metadata["source_client"] = json!("desktop");
    let upload = upload_capture(
        app,
        project,
        &session.mutation_headers(),
        &metadata,
        Some(&png_bytes(320, 200, 0)),
        None,
        None,
        "screen.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(upload.status, StatusCode::OK, "{}", upload.text);
    (
        session,
        upload.body["capture"]["id"].as_str().unwrap().to_owned(),
    )
}

#[tokio::test]
async fn capture_task_reply_uses_the_inserted_link_even_if_another_request_has_a_later_timestamp() {
    let Some(db) = migrated_test_db_or_skip("capture_link_order").await else {
        return;
    };
    init_default_visual_config();
    let clock = std::sync::Arc::new(atrium_server::auth::ManualClock::new(
        time::OffsetDateTime::now_utc(),
    ));
    let app = p2_07_support::TestApp::with_clock(&db, 1024 * 1024, clock.clone());
    let (session, capture) = desktop_capture(&app).await;
    let path = format!("/api/v1/captures/{capture}/task");
    // A request timestamp is taken before the transaction, so commit order can differ.
    clock.advance(time::Duration::minutes(2));
    let other = send_json(
        &app,
        Method::POST,
        &path,
        idem_headers(&session, "a"),
        Some(&json!({"title":"Other request"})),
    )
    .await;
    assert_eq!(other.status, StatusCode::OK, "{}", other.text);
    clock.advance(time::Duration::minutes(-1));
    for replay in [false, true] {
        if replay {
            // Pre-fix servers could have stored the other link for a valid task and round.
            sqlx::query("UPDATE visual_idempotency_keys SET response_body=jsonb_set(response_body,'{link}',$1)
                         WHERE idempotency_key='b'")
                .bind(&other.body["link"]).execute(&app.pool).await.unwrap();
        }
        let response = send_json(
            &app,
            Method::POST,
            &path,
            idem_headers(&session, "b"),
            Some(&json!({"title":"Separate request"})),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(
            response.header("x-atrium-idempotent-replay") == Some("true"),
            replay
        );
        assert_ne!(other.body["task"]["id"], response.body["task"]["id"]);
        assert_eq!(
            response.body["task"]["id"],
            response.body["link"]["task_id"]
        );
        assert_eq!(
            response.body["round"]["id"],
            response.body["link"]["round_id"]
        );
        assert_eq!(response.body["link"]["capture_id"], capture);
    }
    assert_eq!(count_rows(&app.pool, "visual_task_links").await, 2);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn capture_task_expired_desktop_request_cannot_queue_a_second_task() {
    let Some(db) = migrated_test_db_or_skip("capture_task_expiry").await else {
        return;
    };
    init_default_visual_config();
    let clock = std::sync::Arc::new(atrium_server::auth::ManualClock::new(
        time::OffsetDateTime::now_utc(),
    ));
    let app = p2_07_support::TestApp::with_clock(&db, 1024 * 1024, clock.clone());
    let (session, capture) = desktop_capture(&app).await;
    let path = format!("/api/v1/captures/{capture}/task");
    let key = format!("desktop-task:{capture}");
    let body = json!({"title":"Only once", "kind":"implementation", "role_key":"orchestrator", "queue":true});
    let submit = || {
        send_json(
            &app,
            Method::POST,
            &path,
            idem_headers(&session, &key),
            Some(&body),
        )
    };
    let (first, second) = tokio::join!(submit(), submit());
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    assert_eq!(second.status, StatusCode::OK, "{}", second.text);
    assert_eq!(first.body, second.body);
    assert_ne!(
        first.header("x-atrium-idempotent-replay"),
        second.header("x-atrium-idempotent-replay")
    );
    clock.advance(time::Duration::hours(24));
    let reopened = login(&app, "capture@example.test").await;
    let late = send_json(
        &app,
        Method::POST,
        &path,
        idem_headers(&reopened, &key),
        Some(&body),
    )
    .await;
    late.assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    assert!(!late.text.contains("Only once"));
    // Losing the expired cache entry must not remove the protection.
    sqlx::query("DELETE FROM visual_idempotency_keys WHERE idempotency_key=$1")
        .bind(&key)
        .execute(&app.pool)
        .await
        .unwrap();
    let changed = send_json(
        &app,
        Method::POST,
        &path,
        idem_headers(&reopened, &key),
        Some(&json!({"title":"Changed title"})),
    )
    .await;
    changed.assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    assert_eq!(count_rows(&app.pool, "visual_task_links").await, 1);
    assert_eq!(count_rows(&app.pool, "tasks").await, 1);
    assert_eq!(count_rows(&app.pool, "worker_commands").await, 1);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn capture_task_cached_receipt_does_not_restore_a_deleted_task() {
    let Some(db) = migrated_test_db_or_skip("capture_task_deleted").await else {
        return;
    };
    let app = default_app(&db);
    let (session, capture) = desktop_capture(&app).await;
    let path = format!("/api/v1/captures/{capture}/task");
    let key = format!("desktop-task:{capture}");
    let body = json!({"title":"Removed item"});
    let first = send_json(
        &app,
        Method::POST,
        &path,
        idem_headers(&session, &key),
        Some(&body),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let id = first.body["task"]["id"].as_str().unwrap();
    let deleted = p2_07_support::send(
        &app,
        Method::DELETE,
        &format!("/api/v1/tasks/{id}"),
        session.mutation_headers(),
        None,
    )
    .await;
    assert!(deleted.status.is_success(), "{}", deleted.text);
    let replay = send_json(
        &app,
        Method::POST,
        &path,
        idem_headers(&session, &key),
        Some(&body),
    )
    .await;
    replay.assert_error(StatusCode::NOT_FOUND, "not_found");
    assert!(!replay.text.contains("Removed item"));
    assert_eq!(count_rows(&app.pool, "tasks").await, 1);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn capture_queue_request_respects_membership_approval() {
    let Some(db) = migrated_test_db_or_skip("capture_approval").await else {
        return;
    };
    let app = default_app(&db);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "capture-hold", owner).await;
    let member = seed_account(&app.pool, "member@example.test", "member").await;
    add_membership(&app.pool, project, member, "tester", owner).await;
    let admin = login(&app, "owner@example.test").await;
    let changed = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/memberships/{member}"),
        admin.mutation_headers(),
        Some(&json!({"role":"member","require_task_approval":true})),
    )
    .await;
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.text);
    assert_eq!(changed.body["task_approver_id"], owner.to_string());
    let user = login(&app, "member@example.test").await;
    let shot = png_bytes(320, 200, 0);
    let mut metadata = screenshot_metadata(320, 200, vec![]);
    metadata["source"] = json!("desktop");
    metadata["source_client"] = json!("desktop");
    let upload = upload_capture(
        &app,
        project,
        &user.mutation_headers(),
        &metadata,
        Some(&shot),
        None,
        None,
        "screen.png",
        Some("image/png"),
    )
    .await;
    let id = upload.body["capture"]["id"].as_str().unwrap();
    for replay in [false, true] {
        let response = send_json(
            &app, Method::POST, &format!("/api/v1/captures/{id}/task"),
            idem_headers(&user, &format!("desktop-task:{id}")),
            Some(&json!({"title":"Fix this screen","queue":true,"kind":"implementation","role_key":"orchestrator"})),
        ).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(
            response.header("x-atrium-idempotent-replay") == Some("true"),
            replay
        );
        assert_eq!(response.body["task"]["status"], "backlog");
        let task = &response.body["task"];
        let round = &response.body["round"];
        let link = &response.body["link"];
        assert_eq!(task["project_id"], project.to_string());
        assert_eq!(round["status"], "submitted");
        assert_eq!(link["kind"], "created_task");
        assert_eq!(link["round_id"], round["id"]);
        assert_ne!(round["id"], upload.body["round"]["id"]);
        for record in [round, link] {
            assert_eq!(record["project_id"], task["project_id"]);
            assert_eq!(record["task_id"], task["id"]);
            assert_eq!(record["capture_id"], id);
        }
    }
    let counts:(i64,i64)=sqlx::query_as("SELECT count(t.id), count(c.id) FROM tasks t LEFT JOIN worker_commands c ON c.task_id=t.id WHERE t.project_id=$1 AND t.pending_approver_id=$2").bind(project).bind(owner).fetch_one(&app.pool).await.unwrap();
    assert_eq!(counts, (1, 0));
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn create_task_from_capture_and_attach_rounds() {
    let Some(db) = migrated_test_db_or_skip("create_task_from_capture_and_attach_rounds").await
    else {
        return;
    };
    let app = default_app(&db);
    let owner = seed_account(&app.pool, "intake-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p5-intake", owner).await;
    let member = seed_account(&app.pool, "intake-member@example.test", "member").await;
    let viewer = seed_account(&app.pool, "intake-viewer@example.test", "member").await;
    let tester = seed_account(&app.pool, "intake-tester@example.test", "member").await;
    let _outsider = seed_account(&app.pool, "intake-outsider@example.test", "member").await;
    add_membership(&app.pool, project, member, "member", owner).await;
    add_membership(&app.pool, project, viewer, "viewer", owner).await;
    add_membership(&app.pool, project, tester, "tester", owner).await;
    let owner_session = login(&app, "intake-owner@example.test").await;
    let member_session = login(&app, "intake-member@example.test").await;
    let viewer_session = login(&app, "intake-viewer@example.test").await;
    let tester_session = login(&app, "intake-tester@example.test").await;
    let outsider_session = login(&app, "intake-outsider@example.test").await;
    let secret = "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz";

    let shot = png_bytes(320, 200, 0);
    let metadata = screenshot_metadata(
        320,
        200,
        vec![annotation_rect(
            0.1,
            0.1,
            0.2,
            0.2,
            Some(&format!(
                "Fix overlap token={secret} <script>alert(1)</script>"
            )),
        )],
    );
    // Viewer can submit a capture (CaptureWrite) without task link.
    let capture_response = upload_capture(
        &app,
        project,
        &viewer_session.mutation_headers(),
        &metadata,
        Some(&shot),
        None,
        None,
        "viewer-intake.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(
        capture_response.status,
        StatusCode::OK,
        "{}",
        capture_response.text
    );
    let capture_id = capture_response.body["capture"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let media_artifact_id = capture_response.body["capture"]["media"]["artifact_id"]
        .as_str()
        .unwrap()
        .to_owned();

    // Viewer/tester/outsider cannot create tasks from capture.
    for (index, session) in [&viewer_session, &tester_session, &outsider_session]
        .into_iter()
        .enumerate()
    {
        let response = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/captures/{capture_id}/task"),
            session.mutation_headers(),
            Some(&json!({"title": "Denied task"})),
        )
        .await;
        let status = if index == 2 {
            StatusCode::NOT_FOUND
        } else {
            StatusCode::FORBIDDEN
        };
        response.assert_error(
            status,
            if status == StatusCode::NOT_FOUND {
                "not_found"
            } else {
                "forbidden"
            },
        );
    }

    // Member creates a default VisualTask in Backlog with idempotency; context is bounded/copied.
    let body = json!({
        "title": "Fix checkout overlap",
        "priority": 5,
        "acceptance_criteria": "No overlap at 1440px"
    });
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/captures/{capture_id}/task"),
        idem_headers(&member_session, "intake-create-1"),
        Some(&body),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["task"]["kind"], "visual_task");
    assert_eq!(response.body["task"]["status"], "backlog");
    assert_eq!(response.body["task"]["priority"], 5);
    assert_eq!(response.body["task"]["title"], "Fix checkout overlap");
    let task_id = response.body["task"]["id"].as_str().unwrap().to_owned();
    let round_id = response.body["round"]["id"].as_str().unwrap().to_owned();
    assert_eq!(response.body["round"]["kind"], "intake");
    assert_eq!(response.body["round"]["round_number"], 1);
    assert_eq!(response.body["round"]["task_id"], task_id);
    assert_eq!(response.body["round"]["capture_id"], capture_id);
    assert_eq!(response.body["link"]["kind"], "created_task");
    assert_eq!(response.body["link"]["task_id"], task_id);
    assert_eq!(response.body["link"]["capture_id"], capture_id);
    assert_eq!(response.body["link"]["round_id"], round_id);
    let description = response.body["task"]["description"]
        .as_str()
        .expect("description");
    assert!(description.contains("Annotation 1"));
    assert!(description.contains("[REDACTED]"));
    assert!(description.contains(&capture_id));
    assert!(description.contains(&media_artifact_id));
    assert!(!description.contains(secret));
    assert!(description.chars().count() <= 16_000);
    // Media/annotations were not duplicated: still one capture/artifact, annotations on capture.
    assert_eq!(count_rows(&app.pool, "visual_captures").await, 1);
    assert_eq!(count_rows(&app.pool, "visual_annotations").await, 1);
    let link_count = count_rows(&app.pool, "visual_task_links").await;
    assert_eq!(link_count, 1);
    let task_count = count_rows(&app.pool, "tasks").await;
    assert_eq!(task_count, 1);

    // Idempotent replay returns the same task/round/link without duplicating state.
    let replay = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/captures/{capture_id}/task"),
        idem_headers(&member_session, "intake-create-1"),
        Some(&body),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(replay.body["task"]["id"], task_id);
    assert_eq!(replay.body["round"]["id"], round_id);
    assert_eq!(count_rows(&app.pool, "tasks").await, 1);
    let conflict = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/captures/{capture_id}/task"),
        idem_headers(&member_session, "intake-create-1"),
        Some(&json!({"title": "Different title"})),
    )
    .await;
    conflict.assert_error(StatusCode::CONFLICT, "idempotency_conflict");

    // Events/audit emitted and redacted.
    let task_events = event_payloads(&app.pool, project, "task.created").await;
    assert_ne!(task_events.len(), 0);
    let link_events = event_payloads(&app.pool, project, "visual.task_linked").await;
    assert_eq!(link_events.len(), 1);
    let event_texts = event_texts_for_project(&app.pool, project).await;
    assert_no_secret_in_texts(&event_texts, secret);
    let audit_texts = audit_metadata_texts(&app.pool, project).await;
    assert_no_secret_in_texts(&audit_texts, secret);
    let actions = audit_actions(&app.pool, project).await;
    assert!(
        actions
            .iter()
            .any(|action| action == "visual.task_created_from_capture")
    );

    // Capture detail now exposes the linked task.
    let detail = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/captures/{capture_id}"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
    assert_eq!(detail.body["task_id"], task_id);

    // Member can choose another kind (Implementation) from another capture.
    let second_capture = upload_capture(
        &app,
        project,
        &member_session.mutation_headers(),
        &metadata,
        Some(&shot),
        None,
        None,
        "second.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(
        second_capture.status,
        StatusCode::OK,
        "{}",
        second_capture.text
    );
    let second_capture_id = second_capture.body["capture"]["id"].as_str().unwrap();
    let impl_task = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/captures/{second_capture_id}/task"),
        member_session.mutation_headers(),
        Some(&json!({"title": "Implementation from capture", "kind": "implementation"})),
    )
    .await;
    assert_eq!(impl_task.status, StatusCode::OK, "{}", impl_task.text);
    assert_eq!(impl_task.body["task"]["kind"], "implementation");
    assert_eq!(impl_task.body["task"]["status"], "backlog");

    // Attach existing capture to existing task: monotonic rounds and links.
    let existing_task = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Existing task",
    )
    .await;
    let third_capture = upload_capture(
        &app,
        project,
        &member_session.mutation_headers(),
        &metadata,
        Some(&shot),
        None,
        None,
        "third.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(
        third_capture.status,
        StatusCode::OK,
        "{}",
        third_capture.text
    );
    let third_capture_id = third_capture.body["capture"]["id"].as_str().unwrap();
    let attach1 = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{existing_task}/rounds"),
        idem_headers(&member_session, "attach-intake-1"),
        Some(&json!({
            "capture_id": third_capture_id,
            "kind": "intake",
            "summary": "Initial intake"
        })),
    )
    .await;
    assert_eq!(attach1.status, StatusCode::OK, "{}", attach1.text);
    assert_eq!(attach1.body["round_number"], 1);
    assert_eq!(attach1.body["task_id"], existing_task.to_string());
    assert_eq!(attach1.body["capture_id"], third_capture_id);
    let attach2 = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/captures/{third_capture_id}/attach"),
        member_session.mutation_headers(),
        Some(&json!({"task_id": existing_task, "kind": "revision", "summary": "Follow-up"})),
    )
    .await;
    assert_eq!(attach2.status, StatusCode::OK, "{}", attach2.text);
    assert_eq!(attach2.body["project_id"], project.to_string());
    assert_eq!(attach2.body["task_id"], existing_task.to_string());
    assert_eq!(attach2.body["capture_id"], third_capture_id);
    assert_eq!(attach2.body["status"], "submitted");
    assert_eq!(attach2.body["round_number"], 2);
    assert_eq!(attach2.body["previous_round_id"], attach1.body["id"]);
    let rounds = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{existing_task}/rounds"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(rounds.status, StatusCode::OK, "{}", rounds.text);
    assert_eq!(rounds.body["items"].as_array().unwrap().len(), 2);

    // Viewer/tester cannot attach to a task; viewer session gets forbidden (capture project visible).
    let viewer_attach = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{existing_task}/rounds"),
        viewer_session.mutation_headers(),
        Some(&json!({"capture_id": capture_id})),
    )
    .await;
    viewer_attach.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let tester_attach = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{existing_task}/rounds"),
        tester_session.mutation_headers(),
        Some(&json!({"capture_id": capture_id})),
    )
    .await;
    tester_attach.assert_error(StatusCode::FORBIDDEN, "forbidden");

    // PAT scope requirements: needs both task:write and capture:write for create/attach.
    let pat_both = create_pat(
        &app.pool,
        member,
        &[project],
        &["task:read", "task:write", "capture:read", "capture:write"],
        false,
        "intake both PAT",
    )
    .await;
    let pat_task_only = create_pat(
        &app.pool,
        member,
        &[project],
        &["task:read", "task:write"],
        false,
        "intake task-only PAT",
    )
    .await;
    let read_only = create_pat(
        &app.pool,
        member,
        &[project],
        &["task:read", "task:write", "capture:read", "capture:write"],
        true,
        "intake read-only PAT",
    )
    .await;
    let attach_pat = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{existing_task}/rounds"),
        bearer_headers(&pat_both),
        Some(&json!({"capture_id": third_capture_id})),
    )
    .await;
    assert_eq!(attach_pat.status, StatusCode::OK, "{}", attach_pat.text);
    let denied_scope = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{existing_task}/rounds"),
        bearer_headers(&pat_task_only),
        Some(&json!({"capture_id": third_capture_id})),
    )
    .await;
    denied_scope.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let denied_ro = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{existing_task}/rounds"),
        bearer_headers(&read_only),
        Some(&json!({"capture_id": third_capture_id})),
    )
    .await;
    denied_ro.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Validation: empty title -> 422; archived project -> 409.
    let bad_title = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/captures/{third_capture_id}/task"),
        member_session.mutation_headers(),
        Some(&json!({"title": "   "})),
    )
    .await;
    bad_title.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let archived_task = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Will be archived",
    )
    .await;
    let archived_project = seed_project(&app.pool, "p5-intake-archived", owner).await;
    add_membership(&app.pool, archived_project, member, "member", owner).await;
    let archived_capture = upload_capture(
        &app,
        archived_project,
        &member_session.mutation_headers(),
        &metadata,
        Some(&shot),
        None,
        None,
        "archived.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(
        archived_capture.status,
        StatusCode::OK,
        "{}",
        archived_capture.text
    );
    let archived_capture_id = archived_capture.body["capture"]["id"].as_str().unwrap();
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(archived_project)
        .execute(&app.pool)
        .await
        .unwrap();
    let archived_create = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/captures/{archived_capture_id}/task"),
        member_session.mutation_headers(),
        Some(&json!({"title": "Archived task"})),
    )
    .await;
    archived_create.assert_error(StatusCode::CONFLICT, "conflict");
    let archived_attach = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{existing_task}/rounds"),
        member_session.mutation_headers(),
        Some(&json!({"capture_id": archived_capture_id})),
    )
    .await;
    archived_attach.assert_error(StatusCode::NOT_FOUND, "not_found");
    let _ = (archived_task, owner_session);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn capture_task_can_queue_immediately_and_create_design_study() {
    let Some(db) = migrated_test_db_or_skip("capture_task_queue_and_design_study").await else {
        return;
    };
    let app = default_app(&db);
    let owner = seed_account(&app.pool, "capture-queue-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p5-capture-queue", owner).await;
    let member = seed_account(&app.pool, "capture-queue-member@example.test", "member").await;
    add_membership(&app.pool, project, member, "member", owner).await;
    let member_session = login(&app, "capture-queue-member@example.test").await;
    let shot = png_bytes(320, 200, 0);
    let metadata = screenshot_metadata(320, 200, vec![]);

    // Capture-created orchestrator task can be queued atomically with creation.
    let first_capture = upload_capture(
        &app,
        project,
        &member_session.mutation_headers(),
        &metadata,
        Some(&shot),
        None,
        None,
        "queue.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(
        first_capture.status,
        StatusCode::OK,
        "{}",
        first_capture.text
    );
    let first_capture_id = first_capture.body["capture"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let body = json!({
        "title": "Plan screenshot fix",
        "kind": "implementation",
        "role_key": "orchestrator",
        "queue": true,
    });
    let queued = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/captures/{first_capture_id}/task"),
        idem_headers(&member_session, "capture-queue-1"),
        Some(&body),
    )
    .await;
    assert_eq!(queued.status, StatusCode::OK, "{}", queued.text);
    assert_eq!(queued.body["task"]["kind"], "implementation");
    assert_eq!(queued.body["task"]["role_key"], "orchestrator");
    assert_eq!(queued.body["task"]["status"], "ready");
    let task_id = queued.body["task"]["id"].as_str().unwrap().to_owned();
    let task_uuid = uuid::Uuid::parse_str(&task_id).unwrap();
    let queued_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status = 'queued'",
    )
    .bind(task_uuid)
    .fetch_one(&app.pool)
    .await
    .expect("queued commands");
    assert_eq!(queued_commands, 1);

    // Idempotent replay does not enqueue a duplicate run_task command.
    let replay = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/captures/{first_capture_id}/task"),
        idem_headers(&member_session, "capture-queue-1"),
        Some(&body),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    let queued_commands_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task'",
    )
    .bind(task_uuid)
    .fetch_one(&app.pool)
    .await
    .expect("queued commands after replay");
    assert_eq!(queued_commands_after, 1);

    // Queueing requires task:queue for PATs even when task:write + capture:write are present.
    let second_capture = upload_capture(
        &app,
        project,
        &member_session.mutation_headers(),
        &metadata,
        Some(&shot),
        None,
        None,
        "queue-denied.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(
        second_capture.status,
        StatusCode::OK,
        "{}",
        second_capture.text
    );
    let second_capture_id = second_capture.body["capture"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let no_queue_pat = create_pat(
        &app.pool,
        member,
        &[project],
        &["task:write", "capture:write"],
        false,
        "capture queue missing scope",
    )
    .await;
    let denied = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/captures/{second_capture_id}/task"),
        bearer_headers(&no_queue_pat),
        Some(&json!({
            "title": "Queue denied",
            "kind": "implementation",
            "role_key": "orchestrator",
            "queue": true,
        })),
    )
    .await;
    denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Design study creation from capture creates the Design Studio study + first draft round and
    // stays in Backlog (human Design Studio workflow, not queued).
    let study_capture = upload_capture(
        &app,
        project,
        &member_session.mutation_headers(),
        &metadata,
        Some(&shot),
        None,
        None,
        "study.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(
        study_capture.status,
        StatusCode::OK,
        "{}",
        study_capture.text
    );
    let study_capture_id = study_capture.body["capture"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let study_response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/captures/{study_capture_id}/task"),
        member_session.mutation_headers(),
        Some(&json!({"title": "Study from screenshot", "kind": "design_study"})),
    )
    .await;
    assert_eq!(
        study_response.status,
        StatusCode::OK,
        "{}",
        study_response.text
    );
    assert_eq!(study_response.body["task"]["kind"], "design_study");
    assert_eq!(study_response.body["task"]["status"], "backlog");
    let study_task_id =
        uuid::Uuid::parse_str(study_response.body["task"]["id"].as_str().unwrap()).unwrap();
    let study_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM design_studies WHERE task_id = $1 AND title = 'Study from screenshot'",
    )
    .bind(study_task_id)
    .fetch_one(&app.pool)
    .await
    .expect("study count");
    assert_eq!(study_count, 1);
    let round_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM design_rounds dr JOIN design_studies ds ON ds.id = dr.study_id \
         WHERE ds.task_id = $1 AND dr.round_number = 1",
    )
    .bind(study_task_id)
    .fetch_one(&app.pool)
    .await
    .expect("round count");
    assert_eq!(round_count, 1);
    let study_commands: i64 =
        sqlx::query_scalar("SELECT count(*) FROM worker_commands WHERE task_id = $1")
            .bind(study_task_id)
            .fetch_one(&app.pool)
            .await
            .expect("study commands");
    assert_eq!(study_commands, 0);
    let study_events = event_payloads(&app.pool, project, "design.study_created").await;
    assert_eq!(study_events.len(), 1);
    let actions = audit_actions(&app.pool, project).await;
    assert!(
        actions
            .iter()
            .any(|action| action == "design.study.created")
    );
    db.cleanup().await.expect("cleanup");
}

use atrium_contracts::scopes::Scope;
use atrium_server::tokens::{NewAgentToken, TokenKind, TokenRepository, generate_token};
use uuid::Uuid;
async fn create_bound_worker_token(
    pool: &sqlx::PgPool,
    created_by: Uuid,
    project_ids: &[Uuid],
    worker_id: Option<Uuid>,
    scopes: &[&str],
) -> String {
    let generated = generate_token(TokenKind::Agent).expect("agent token");
    let token_id = new_id();
    TokenRepository::new(pool.clone())
        .create_agent_token(&NewAgentToken {
            id: token_id,
            name: "capture chat worker".to_owned(),
            token_hash: generated.token_hash.clone(),
            token_prefix: generated.token_prefix.clone(),
            scopes: scopes
                .iter()
                .map(|scope| Scope::parse(scope).expect("scope"))
                .collect(),
            expires_at: None,
            project_ids: project_ids.to_vec(),
            team_ids: Vec::new(),
            created_by,
            created_at: time::OffsetDateTime::now_utc(),
        })
        .await
        .expect("create agent token");
    if let Some(worker_id) = worker_id {
        sqlx::query("UPDATE agent_tokens SET worker_id = $1 WHERE id = $2")
            .bind(worker_id)
            .bind(token_id)
            .execute(pool)
            .await
            .expect("bind worker token");
    }
    generated.token
}

fn assert_chat_image(job: &serde_json::Value, capture: &str, expected: &[u8]) {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    assert_eq!(job["context"]["capture_id"], capture);
    let encoded = job["image"]
        .as_str()
        .unwrap()
        .strip_prefix("data:image/png;base64,")
        .unwrap();
    assert_eq!(STANDARD.decode(encoded).unwrap(), expected);
}

#[tokio::test]
async fn capture_conversation_and_reviewed_intake() {
    let Some(db) = migrated_test_db_or_skip("capture_conversation_and_reviewed_intake").await
    else {
        return;
    };
    let app = default_app(&db);
    let pool = &app.pool;
    let version: i32 =
        sqlx::query_scalar("SELECT current_setting('server_version_num')::integer / 10000")
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(version, 17);
    let owner = seed_account(pool, "chat@example.test", "owner").await;
    let project = seed_project(pool, "chat", owner).await;
    let other = seed_project(pool, "other-chat", owner).await;
    let member = seed_account(pool, "other@example.test", "member").await;
    add_membership(pool, project, member, "member", owner).await;
    let user = login(&app, "chat@example.test").await;
    let peer = login(&app, "other@example.test").await;
    let shots = [png_bytes(320, 200, 0), png_bytes(640, 200, 0)];
    assert_ne!(shots[0], shots[1]);
    let mut ids = Vec::new();
    for (key, width, shot) in [("one.png", 320, &shots[0]), ("two.png", 640, &shots[1])] {
        let metadata =
            screenshot_metadata(width, 200, vec![annotation_pin(0.2, 0.2, 1, Some("Tady"))]);
        let upload = upload_capture(
            &app,
            project,
            &user.mutation_headers(),
            &metadata,
            Some(shot),
            None,
            None,
            key,
            Some("image/png"),
        )
        .await;
        assert_eq!(upload.status, StatusCode::OK, "{}", upload.text);
        ids.push(upload.body["capture"]["id"].as_str().unwrap().to_owned());
    }
    let capture = &ids[0];
    let url = format!("/api/v1/projects/{project}/captures/{capture}/conversation");
    for (project_id, text) in [(project, "Same project"), (other, "Foreign knowledge")] {
        sqlx::query("INSERT INTO knowledge_documents (id, project_id, scope, status, origin, title, body,
            content_bytes, content_hash, caps, version, created_by, approved_by, approved_at, revision)
            VALUES ($1,$2,'project','active','proposal','Example',$3,$4,$5,'{}'::jsonb,1,$6,$6,now(),1)")
            .bind(new_id()).bind(project_id).bind(text).bind(i32::try_from(text.len()).unwrap())
            .bind(format!("sha256:{}", "b".repeat(64))).bind(owner).execute(pool).await.unwrap();
    }
    let worker = seed_worker(pool, "capture-chat").await;
    let token = create_bound_worker_token(
        pool,
        owner,
        &[project],
        Some(worker),
        &["worker:claim", "worker:result", "worker:execute"],
    )
    .await;
    let claim = "/api/v1/worker/capture-chat/claim";
    let result = "/api/v1/worker/capture-chat/result";
    let worker_body = json!({"worker_id":worker});
    let read = send_json(&app, Method::GET, &url, user.read_headers(), None).await;
    assert_eq!(read.status, StatusCode::OK, "{}", read.text);
    assert_eq!(read.body["turns"], json!([]));
    assert_eq!(
        send_json(&app, Method::GET, &url, peer.read_headers(), None)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        send_json(
            &app,
            Method::GET,
            &url.replace(&project.to_string(), &other.to_string()),
            user.read_headers(),
            None
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    let mut ask = json!({"request_id":new_id(),"question":"Soukromá otázka","draft":false});
    assert_eq!(
        send_json(&app, Method::POST, &url, user.read_headers(), Some(&ask))
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    let pat = create_pat(
        pool,
        owner,
        &[project],
        &["capture:read", "capture:write"],
        false,
        "chat missing scope",
    )
    .await;
    assert_eq!(
        send_json(&app, Method::POST, &url, bearer_headers(&pat), Some(&ask))
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    let mut long = ask.clone();
    long["question"] = json!("Č".repeat(4001));
    assert!(
        send_json(
            &app,
            Method::POST,
            &url,
            user.mutation_headers(),
            Some(&long)
        )
        .await
        .status
        .is_client_error()
    );
    for index in 0..2 {
        let draft = index == 1;
        if draft {
            ask = json!({"request_id":new_id(),"question":"Připrav návrh","draft":true});
        }
        for _ in 0..2 {
            let response = send_json(
                &app,
                Method::POST,
                &url,
                user.mutation_headers(),
                Some(&ask),
            )
            .await;
            assert_eq!(response.status, StatusCode::OK, "{}", response.text);
            assert_eq!(response.body["turns"].as_array().unwrap().len(), index + 1);
            assert_eq!(response.body["turns"][index]["status"], "queued");
        }
        let job = send_json(
            &app,
            Method::POST,
            claim,
            bearer_headers(&token),
            Some(&worker_body),
        )
        .await;
        assert_eq!(job.status, StatusCode::OK, "{}", job.text);
        assert_eq!(
            job.body["context"]["capture_id"],
            capture.as_str(),
            "{}",
            job.text
        );
        assert_eq!(job.body["context"]["project_id"], project.to_string());
        assert_eq!(
            job.body["context"]["knowledge"][0]["excerpt"],
            "Same project"
        );
        assert!(!job.text.contains("Foreign knowledge"));
        assert_eq!(job.body["context"]["annotations"][0]["note"], "Tady");
        assert_chat_image(&job.body, capture, &shots[0]);
        if draft {
            assert_eq!(
                job.body["context"]["history"][0]["answer"],
                "Upřesněte prosím."
            );
        }
        let reply = if draft {
            json!({"answer":"Hotovo","documentation":"Původní návrh","acceptance_criteria":"Návrh testu"})
        } else {
            json!({"answer":"Upřesněte prosím."})
        };
        let response = json!({"command_id":job.body["command_id"],"worker_id":worker,"lease_id":job.body["lease_id"],"lease_token":job.body["lease_token"],"reply":reply,"unsupported_image":false,"usage":{"tokens_in":32,"tokens_out":14,"cost_micros":1,"cost_complete":true,"tokens_complete":true}});
        for _ in 0..2 {
            let done = send_json(
                &app,
                Method::POST,
                result,
                bearer_headers(&token),
                Some(&response),
            )
            .await;
            assert_eq!(done.status, StatusCode::OK, "{}", done.text);
        }
    }
    assert_eq!(count_rows(pool, "tasks").await, 0);
    let read = send_json(&app, Method::GET, &url, user.read_headers(), None).await;
    assert_eq!(read.body["turns"][1]["documentation"], "Původní návrh");
    // A pairing PAT must not inherit knowledge access from a prior session.
    let scoped = create_pat(
        pool,
        owner,
        &[project],
        &["capture:read", "capture:write", "task:write"],
        false,
        "pairing",
    )
    .await;
    let restricted = send_json(&app, Method::GET, &url, bearer_headers(&scoped), None).await;
    assert_eq!(restricted.status, StatusCode::FORBIDDEN);
    assert!(!restricted.text.contains("Původní návrh"));
    let fresh = send_json(
        &app,
        Method::GET,
        &url.replace(capture, &ids[1]),
        bearer_headers(&scoped),
        None,
    )
    .await;
    assert_eq!(fresh.status, StatusCode::OK, "{}", fresh.text);
    let approved = json!({"title":"Oprava","queue":true,"description":"x".repeat(5000),"approved_draft":{"turn_id":read.body["turns"][1]["turn_id"],"documentation":"Ověřený popis","acceptance_criteria":"Čitelný text"}});
    let task_url = format!("/api/v1/captures/{capture}/task");
    // A pairing token that cannot access the source discussion must not
    // attest to a review of that draft, even with its UUID.
    let mut restricted_draft = approved.clone();
    restricted_draft["queue"] = json!(false);
    let forbidden = send_json(
        &app,
        Method::POST,
        &task_url,
        bearer_headers(&scoped),
        Some(&restricted_draft),
    )
    .await;
    assert_eq!(
        forbidden.status,
        StatusCode::FORBIDDEN,
        "knowledge scope is required"
    );
    assert_eq!(count_rows(pool, "tasks").await, 0);
    assert_eq!(
        send_json(
            &app,
            Method::POST,
            &task_url.replace(capture, &ids[1]),
            idem_headers(&user, "other"),
            Some(&approved)
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    let mut excess = approved.clone();
    excess["description"] = json!("x".repeat(15999));
    assert!(
        send_json(
            &app,
            Method::POST,
            &task_url,
            idem_headers(&user, "excess"),
            Some(&excess)
        )
        .await
        .status
        .is_client_error()
    );
    for _ in 0..2 {
        let task = send_json(
            &app,
            Method::POST,
            &task_url,
            idem_headers(&user, "approve"),
            Some(&approved),
        )
        .await;
        assert_eq!(task.status, StatusCode::OK, "{}", task.text);
        assert_eq!(task.body["round"]["capture_id"], capture.as_str());
        let text = task.body["task"]["description"].as_str().unwrap();
        assert!(
            text.contains("Tady")
                && text.contains("Evidence artifacts")
                && text.ends_with("Ověřený popis")
        );
        assert!(text.contains(approved["approved_draft"]["turn_id"].as_str().unwrap()));
        assert!(!text.contains("Soukromá") && !text.contains("Původní"));
        assert_eq!(task.body["task"]["acceptance_criteria"], "Čitelný text");
    }
    let weaker = create_pat(
        pool,
        owner,
        &[project],
        &["capture:read", "capture:write", "task:write", "task:queue"],
        false,
        "intake without project knowledge",
    )
    .await;
    let mut replay_headers = bearer_headers(&weaker);
    replay_headers.insert("idempotency-key", HeaderValue::from_static("approve"));
    let replay = send_json(
        &app,
        Method::POST,
        &task_url,
        replay_headers,
        Some(&approved),
    )
    .await;
    assert_eq!(replay.status, StatusCode::FORBIDDEN);
    assert!(!replay.text.contains("Ověřený popis"));
    assert_eq!(count_rows(pool, "tasks").await, 1);
    let saved:(String,String)=sqlx::query_as("SELECT documentation,acceptance_criteria FROM capture_intake_approvals a JOIN visual_rounds r ON a.round_id=r.id WHERE r.kind='intake'").fetch_one(pool).await.unwrap();
    assert_eq!(
        saved,
        ("Ověřený popis".to_owned(), "Čitelný text".to_owned())
    );
    assert!(
        sqlx::query("UPDATE capture_intake_approvals SET documentation='changed'")
            .execute(pool)
            .await
            .is_err()
    );
    let cost: i64 = sqlx::query_scalar(
        "SELECT sum(cost_micros)::bigint FROM spend_ledger WHERE source='capture_chat_usage' AND cost_known",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(cost, 2);
    sqlx::query(
        "INSERT INTO budget_limits(id,project_id,scope,limit_micros) VALUES($1,$2,'project',2)",
    )
    .bind(new_id())
    .bind(project)
    .execute(pool)
    .await
    .unwrap();
    ask["request_id"] = json!(new_id());
    assert_eq!(
        send_json(
            &app,
            Method::POST,
            &url,
            user.mutation_headers(),
            Some(&ask)
        )
        .await
        .status,
        StatusCode::OK
    );
    let denied = send_json(
        &app,
        Method::POST,
        claim,
        bearer_headers(&token),
        Some(&worker_body),
    )
    .await;
    assert_eq!(denied.status, StatusCode::OK);
    assert!(denied.body.is_null());
    let read = send_json(&app, Method::GET, &url, user.read_headers(), None).await;
    assert_eq!(read.body["turns"][2]["status"], "budget");
    assert_eq!(read.body["turns"][0]["question"], "Soukromá otázka");
    assert_no_secret_in_texts(
        &audit_metadata_texts(pool, project).await,
        "Soukromá otázka",
    );
    sqlx::query("DELETE FROM budget_limits WHERE project_id=$1")
        .bind(project)
        .execute(pool)
        .await
        .unwrap();
    for (index, reason) in ["unsupported_image", "unavailable"].iter().enumerate() {
        ask["request_id"] = json!(new_id());
        let response = send_json(
            &app,
            Method::POST,
            &url,
            user.mutation_headers(),
            Some(&ask),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK);
        let job = send_json(
            &app,
            Method::POST,
            claim,
            bearer_headers(&token),
            Some(&worker_body),
        )
        .await;
        assert_eq!(job.status, StatusCode::OK);
        let mut failed = json!({"worker_id":worker,"command_id":job.body["command_id"],"lease_id":new_id(),"lease_token":job.body["lease_token"],"unsupported_image":index==0,"usage":{"tokens_in":0,"tokens_out":0,"cost_micros":0,"tokens_complete":true,"cost_complete":true}});
        assert_eq!(
            send_json(
                &app,
                Method::POST,
                result,
                bearer_headers(&token),
                Some(&failed)
            )
            .await
            .status,
            StatusCode::CONFLICT
        );
        failed["lease_id"] = job.body["lease_id"].clone();
        assert_eq!(
            send_json(
                &app,
                Method::POST,
                result,
                bearer_headers(&token),
                Some(&failed)
            )
            .await
            .status,
            StatusCode::OK
        );
        let view = send_json(&app, Method::GET, &url, user.read_headers(), None).await;
        assert_eq!(view.body["turns"][index + 3]["status"], *reason);
        assert_eq!(view.body["turns"][1]["documentation"], "Původní návrh");
    }
    // The second receipt must resolve its own blob, even under the same account and project.
    let second_url = url.replace(capture, &ids[1]);
    ask["request_id"] = json!(new_id());
    let second = send_json(
        &app,
        Method::POST,
        &second_url,
        bearer_headers(&scoped),
        Some(&ask),
    )
    .await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.text);
    let second_job = send_json(
        &app,
        Method::POST,
        claim,
        bearer_headers(&token),
        Some(&worker_body),
    )
    .await;
    assert_eq!(second_job.status, StatusCode::OK);
    assert_chat_image(&second_job.body, &ids[1], &shots[1]);
    assert_eq!(
        second_job.body["context"]["history"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(second_job.body["context"]["knowledge"], json!([]));
    // A private lease must never confer the right to create project artifacts.
    {
        use p2_07_support::{file_part, multipart_request_body, send, text_part};
        let job = &second_job.body;
        let (mime, data) = multipart_request_body(&[
            text_part("command_id", job["command_id"].as_str().unwrap()),
            text_part("lease_id", job["lease_id"].as_str().unwrap()),
            text_part("lease_token", job["lease_token"].as_str().unwrap()),
            file_part("file", Some("test.png"), Some("image/png"), &shots[1]),
        ]);
        let mut headers = bearer_headers(&token);
        headers.insert(header::CONTENT_TYPE, HeaderValue::from_str(&mime).unwrap());
        let upload = send(
            &app,
            Method::POST,
            "/api/v1/worker/artifacts",
            headers,
            Some(data),
        )
        .await;
        let persisted: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM artifacts WHERE worker_command_id=$1::text::uuid",
        )
        .bind(job["command_id"].as_str().unwrap())
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!((upload.status, persisted), (StatusCode::NOT_FOUND, 0));
    }
    let completion = json!({"worker_id":worker,"command_id":second_job.body["command_id"],"lease_id":second_job.body["lease_id"],"lease_token":second_job.body["lease_token"],"unsupported_image":false,"usage":{"tokens_in":0,"tokens_out":0,"cost_micros":0,"tokens_complete":true,"cost_complete":true}});
    assert_eq!(
        send_json(
            &app,
            Method::POST,
            result,
            bearer_headers(&token),
            Some(&completion)
        )
        .await
        .status,
        StatusCode::OK
    );
    let zeros:i64=sqlx::query_scalar("SELECT count(*) FROM spend_ledger WHERE source='capture_chat_usage' AND tokens_known AND cost_known AND cost_micros=0 AND tokens_in=0 AND tokens_out=0").fetch_one(pool).await.unwrap();
    assert_eq!(zeros, 3);
    let claimed=send_json(&app,Method::POST,"/api/v1/worker/commands/claim",bearer_headers(&token),Some(&json!({"worker_id":worker,"available_slots":1,"supported_kinds":["run_task"],"wait_ms":0}))).await;
    assert_eq!(claimed.status, StatusCode::OK);
    let payload = serde_json::from_value::<atrium_contracts::worker::ClaimResponse>(claimed.body)
        .unwrap()
        .command
        .payload;
    let atrium_contracts::worker::CommandPayload::RunTask(payload) = payload else {
        panic!("run task expected")
    };
    assert!(payload.agent_prompt.text.contains("Ověřený popis"));
    assert!(payload.agent_prompt.text.contains("Čitelný text"));
    assert!(!payload.agent_prompt.text.contains("Soukromá otázka"));
    assert!(
        payload
            .reviewer_template
            .prompt
            .text
            .contains("Ověřený popis")
    );
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn shared_claim_defers_a_busy_visual_prompt_without_charging_an_attempt() {
    let Some(db) = migrated_test_db_or_skip("shared_visual_prompt").await else {
        return;
    };
    let app = default_app(&db);
    let pool = &app.pool;
    let (session, capture) = desktop_capture(&app).await;
    let (owner, project): (Uuid, Uuid) =
        sqlx::query_as("SELECT created_by_account_id,project_id FROM visual_captures WHERE id=$1")
            .bind(Uuid::parse_str(&capture).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    let first = send_json(
        &app,Method::POST,&format!("/api/v1/captures/{capture}/task"),
        idem_headers(&session,"visual-prompt"),
        Some(&json!({"title":"Reviewed screenshot","queue":true,"kind":"implementation","role_key":"programmer"}))
    ).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let task: Uuid = serde_json::from_value(first.body["task"]["id"].clone()).unwrap();
    sqlx::query("UPDATE worker_commands SET priority=10 WHERE task_id=$1")
        .bind(task)
        .execute(pool)
        .await
        .unwrap();
    let other = seed_project(pool, "plain-prompt", owner).await;
    let plain = create_task(
        pool,
        other,
        owner,
        atrium_core::TaskKind::Implementation,
        "Plain assignment",
    )
    .await;
    queue_task(pool, plain, owner).await;
    let worker = seed_worker(pool, "prompt-reader").await;
    sqlx::query("UPDATE workers SET capacity_slots=2 WHERE id=$1")
        .bind(worker)
        .execute(pool)
        .await
        .unwrap();
    let token = create_bound_worker_token(
        pool,
        owner,
        &[project, other],
        Some(worker),
        &["worker:claim"],
    )
    .await;
    let claim = async || {
        let response = send_json(&app,Method::POST,"/api/v1/worker/commands/claim",bearer_headers(&token),
            Some(&json!({"worker_id":worker,"available_slots":1,"supported_kinds":["run_task"],"wait_ms":0}))).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body["command"]["task_id"].clone()
    };
    let mut editing = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE visual_annotations IN ACCESS EXCLUSIVE MODE")
        .execute(editing.as_mut())
        .await
        .unwrap();
    assert_eq!(
        tokio::time::timeout(std::time::Duration::from_secs(3), claim())
            .await
            .expect("shared worker stuck on capture notes"),
        json!(plain)
    );
    let held: bool = sqlx::query_scalar(
        "SELECT t.status='ready' AND t.attempts_used=0 AND t.infra_attempts=0 AND c.status='queued'
             AND c.run_id IS NULL AND c.lease_id IS NULL AND b.status='active' AND b.run_id IS NULL
             AND NOT EXISTS(SELECT FROM runs WHERE task_id=t.id)
         FROM tasks t JOIN worker_commands c ON c.task_id=t.id JOIN budget_reservations b ON b.task_id=t.id
         WHERE t.id=$1"
    ).bind(task).fetch_one(editing.as_mut()).await.unwrap();
    assert!(held);
    editing.rollback().await.unwrap();
    assert_eq!(claim().await, json!(task));
    let saved:bool = sqlx::query_scalar(
        "SELECT t.attempts_used=1 AND r.agent_prompt_sha256 IS NOT NULL AND r.reviewer_prompt_sha256 IS NOT NULL
           FROM tasks t JOIN runs r ON r.task_id=t.id WHERE t.id=$1"
    ).bind(task).fetch_one(pool).await.unwrap();
    assert!(saved);
    db.cleanup().await.unwrap();
}

struct PrivateChat {
    app: p2_07_support::TestApp,
    clock: std::sync::Arc<atrium_server::auth::ManualClock>,
    owner: Uuid,
    author: Uuid,
    project: Uuid,
    user: p2_07_support::Session,
    capture: String,
    image: Vec<u8>,
    worker: Uuid,
    token: String,
}

impl PrivateChat {
    async fn create(db: &support::db::TestDatabase) -> Self {
        init_default_visual_config();
        let clock = std::sync::Arc::new(atrium_server::auth::ManualClock::new(
            time::OffsetDateTime::now_utc(),
        ));
        let app = p2_07_support::TestApp::with_clock(db, 1024 * 1024, clock.clone());
        let pool = &app.pool;
        let owner = seed_account(pool, "scope-admin@example.test", "owner").await;
        let author = seed_account(pool, "scope-author@example.test", "member").await;
        let project = seed_project(pool, "private-chat", owner).await;
        add_membership(pool, project, author, "member", owner).await;
        let user = login(&app, "scope-author@example.test").await;
        let image = png_bytes(320, 200, 1);
        let upload = upload_capture(
            &app,
            project,
            &user.mutation_headers(),
            &screenshot_metadata(320, 200, vec![]),
            Some(&image),
            None,
            None,
            "private.png",
            Some("image/png"),
        )
        .await;
        assert_eq!(upload.status, StatusCode::OK, "{}", upload.text);
        let capture = upload.body["capture"]["id"].as_str().unwrap().to_owned();
        let worker = seed_worker(pool, "current-chat").await;
        let token = create_bound_worker_token(
            pool,
            owner,
            &[project],
            Some(worker),
            &[
                "worker:claim",
                "worker:execute",
                "worker:result",
                "worker:heartbeat",
            ],
        )
        .await;
        Self {
            app,
            clock,
            owner,
            author,
            project,
            user,
            capture,
            image,
            worker,
            token,
        }
    }

    async fn ask(&self) -> Uuid {
        let url = format!(
            "/api/v1/projects/{}/captures/{}/conversation",
            self.project, self.capture
        );
        let response = send_json(
            &self.app,
            Method::POST,
            &url,
            self.user.mutation_headers(),
            Some(&json!({"question":"Private context", "request_id":new_id(), "draft":false})),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        let turn = response.body["turns"].as_array().unwrap().last().unwrap();
        Uuid::parse_str(turn["turn_id"].as_str().unwrap()).unwrap()
    }

    async fn claim(&self) -> serde_json::Value {
        let result = send_json(
            &self.app,
            Method::POST,
            "/api/v1/worker/capture-chat/claim",
            bearer_headers(&self.token),
            Some(&json!({"worker_id":self.worker})),
        )
        .await;
        assert_eq!(result.status, StatusCode::OK, "{}", result.text);
        result.body
    }

    async fn wait_for_worker(&self, change: WorkerChange) -> serde_json::Value {
        let pool = &self.app.pool;
        let mut control = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM workers WHERE id=$1 FOR NO KEY UPDATE")
            .bind(self.worker)
            .fetch_one(control.as_mut())
            .await
            .unwrap();
        let pending = self.claim();
        tokio::pin!(pending);
        tokio::select! {
            _=&mut pending => panic!("worker capacity was not checked under lock"),
            ()=support::db::wait_for_lock_wait(pool,"FROM workers",Some(false),"capture worker lock") => {}
        }
        match change {
            WorkerChange::Drain => {
                let service = atrium_server::supervisor::SupervisorService::new(pool.clone());
                service
                    .start_deploy_drain(self.app.state.auth().now(), None, None, Some(self.owner))
                    .await
                    .unwrap();
            }
            WorkerChange::Rotate(fresh) => {
                let id: Uuid = sqlx::query_scalar("SELECT id FROM agent_tokens WHERE worker_id=$1")
                    .bind(self.worker)
                    .fetch_one(control.as_mut())
                    .await
                    .unwrap();
                TokenRepository::replace_agent_token_secret_in_tx(
                    &mut control,
                    id,
                    &fresh.token_hash,
                    &fresh.token_prefix,
                    self.app.state.auth().now(),
                )
                .await
                .unwrap();
            }
            WorkerChange::RemoveExecution => {
                sqlx::query(
                    "UPDATE agent_tokens SET scopes=ARRAY['worker:claim'] WHERE worker_id=$1",
                )
                .bind(self.worker)
                .execute(control.as_mut())
                .await
                .unwrap();
            }
        }
        control.commit().await.unwrap();
        pending.await
    }

    async fn deliver(&self, job: &serde_json::Value) -> p2_07_support::TestResponse {
        send_json(&self.app, Method::POST,"/api/v1/worker/capture-chat/result",
            bearer_headers(&self.token), Some(&json!({
                "worker_id":self.worker,"command_id":job["command_id"],"lease_id":job["lease_id"],"lease_token":job["lease_token"],
                "reply":{"answer":"Must be discarded"},"unsupported_image":false,
                "usage":{"tokens_in":20,"tokens_out":5,"cost_micros":3,"cost_complete":true,"tokens_complete":true}
            }))).await
    }

    async fn finish(&self, job: &serde_json::Value) {
        let response = self.deliver(job).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }

    async fn heartbeat(&self, job: &serde_json::Value) -> serde_json::Value {
        let response = send_json(
            &self.app, Method::POST,"/api/v1/worker/heartbeat",bearer_headers(&self.token),
            Some(&json!({"worker_id":self.worker,"status":"busy",
                "active_leases":[{"command_id":job["command_id"], "lease_id":job["lease_id"], "progress":0.0,
                    "started_at":"2026-12-15T13:00:00.000Z"}],
                "load":{"used_slots":1,"capacity_slots":1}, "version":"0.2.0",
                "build_commit":"capture-test","capabilities_digest":"sha256:fixture"})),
        ).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body["cancel_requested"].clone()
    }

    async fn assert_billed_without_reply(&self, id: Uuid) {
        let saved: (String, bool, i64, i64) = sqlx::query_as(
            "SELECT c.status,t.answer IS NULL AND t.failure IS NOT DISTINCT FROM 'unavailable',
                     count(l.id),sum(l.tokens_in+l.tokens_out)::bigint FROM capture_turns t
              JOIN worker_commands c ON c.id=t.command_id JOIN spend_ledger l ON l.capture_command_id=c.id
              WHERE c.id=$1 GROUP BY c.status,t.answer,t.failure")
            .bind(id).fetch_one(&self.app.pool).await.unwrap();
        assert_eq!(saved, ("failed".into(), true, 1, 25));
    }
}

enum WorkerChange {
    Drain,
    Rotate(atrium_server::tokens::GeneratedToken),
    RemoveExecution,
}

#[tokio::test]
async fn capture_stops_private_work_and_only_bills_once_when_the_author_loses_access() {
    let Some(db) = migrated_test_db_or_skip("chat_access_result").await else {
        return;
    };
    let chat = PrivateChat::create(&db).await;
    let pool = &chat.app.pool;
    let first = chat.ask().await;
    let job = chat.claim().await;
    assert_chat_image(&job, &chat.capture, &chat.image);
    assert_eq!(chat.heartbeat(&job).await, json!([]));
    sqlx::query(
        "UPDATE project_memberships SET role='viewer' WHERE account_id=$1 AND project_id=$2",
    )
    .bind(chat.author)
    .bind(chat.project)
    .execute(pool)
    .await
    .unwrap();
    let requested = chat.heartbeat(&job).await;
    for _ in 0..2 {
        chat.finish(&job).await;
    }
    assert_eq!(requested, json!([first]));
    chat.assert_billed_without_reply(first).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_heartbeat_rechecks_worker_permissions_after_waiting() {
    let Some(db) = migrated_test_db_or_skip("chat_heartbeat_access").await else {
        return;
    };
    let chat = PrivateChat::create(&db).await;
    let pool = &chat.app.pool;
    let id = chat.ask().await;
    let job = chat.claim().await;
    let mut edit = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM workers WHERE id=$1 FOR NO KEY UPDATE")
        .bind(chat.worker)
        .fetch_one(edit.as_mut())
        .await
        .unwrap();
    let pending = chat.heartbeat(&job);
    tokio::pin!(pending);
    tokio::select! {
        _=&mut pending => panic!("worker heartbeat must wait for the worker"),
        ()=support::db::wait_for_lock_wait(pool,"FROM workers",Some(false),"capture heartbeat") => {}
    }
    sqlx::query(
        "UPDATE agent_tokens SET scopes=array_remove(scopes,'worker:execute') WHERE worker_id=$1",
    )
    .bind(chat.worker)
    .execute(edit.as_mut())
    .await
    .unwrap();
    edit.commit().await.unwrap();
    assert_eq!(pending.await, json!([id]));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_delayed_result_needs_current_project_access_even_for_billing() {
    let Some(db) = migrated_test_db_or_skip("chat_delayed_project").await else {
        return;
    };
    let chat = PrivateChat::create(&db).await;
    let pool = &chat.app.pool;
    let id = chat.ask().await;
    let job = chat.claim().await;
    let mut edit = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM projects WHERE id=$1 FOR NO KEY UPDATE")
        .bind(chat.project)
        .fetch_one(edit.as_mut())
        .await
        .unwrap();
    let pending = chat.deliver(&job);
    tokio::pin!(pending);
    tokio::select! {
        _=&mut pending => panic!("billing must wait for the project"),
        ()=support::db::wait_for_lock_wait(pool,"FROM projects",Some(false),"capture accounting") => {}
    }
    let token: Uuid = sqlx::query_scalar(
        "DELETE FROM agent_token_projects WHERE project_id=$1 RETURNING token_id",
    )
    .bind(chat.project)
    .fetch_one(edit.as_mut())
    .await
    .unwrap();
    edit.commit().await.unwrap();
    pending
        .await
        .assert_error(StatusCode::CONFLICT, "lease_lost");
    let untouched: bool = sqlx::query_scalar(
        "SELECT c.status='running' AND c.result IS NULL AND t.answer IS NULL AND r.status='active'
            FROM worker_commands c JOIN capture_turns t ON c.id=t.command_id
            JOIN budget_reservations r ON r.capture_command_id=c.id WHERE c.id=$1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(untouched);
    assert_eq!(count_rows(pool, "spend_ledger").await, 0);
    sqlx::query("INSERT INTO agent_token_projects(token_id,project_id) VALUES($1,$2)")
        .bind(token)
        .bind(chat.project)
        .execute(pool)
        .await
        .unwrap();
    chat.clock.advance(time::Duration::minutes(3));
    chat.finish(&job).await;
    chat.assert_billed_without_reply(id).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_result_expiring_while_the_author_is_locked_only_records_usage() {
    let Some(db) = migrated_test_db_or_skip("chat_result_deadline").await else {
        return;
    };
    let chat = PrivateChat::create(&db).await;
    let pool = &chat.app.pool;
    let id = chat.ask().await;
    let job = chat.claim().await;
    let mut edit = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM accounts WHERE id=$1 FOR UPDATE")
        .bind(chat.author)
        .fetch_one(edit.as_mut())
        .await
        .unwrap();
    let pending = chat.finish(&job);
    tokio::pin!(pending);
    tokio::select! {
        ()=&mut pending => panic!("turn author must be locked"),
        ()=support::db::wait_for_lock_wait(pool,"JOIN accounts a",Some(false),"author verification") => {}
    }
    chat.clock.advance(time::Duration::minutes(3));
    edit.rollback().await.unwrap();
    pending.await;
    chat.finish(&job).await;
    chat.assert_billed_without_reply(id).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_cannot_publish_after_the_lease_expires_during_the_answer_write() {
    delayed_capture_answer(false).await;
}

#[tokio::test]
async fn capture_cannot_charge_after_the_token_expires_during_the_answer_write() {
    delayed_capture_answer(true).await;
}

async fn delayed_capture_answer(expire_token: bool) {
    let Some(db) = migrated_test_db_or_skip("chat_delayed_answer").await else {
        return;
    };
    let chat = PrivateChat::create(&db).await;
    let pool = &chat.app.pool;
    let id = chat.ask().await;
    let job = chat.claim().await;
    if expire_token {
        sqlx::query("UPDATE agent_tokens SET expires_at=$2 WHERE worker_id=$1")
            .bind(chat.worker)
            .bind(chat.clock.current() + time::Duration::seconds(5))
            .execute(pool)
            .await
            .unwrap();
    }
    let mut blocker = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE capture_turns IN SHARE MODE")
        .execute(blocker.as_mut())
        .await
        .unwrap();
    let pending = chat.deliver(&job);
    tokio::pin!(pending);
    tokio::select! {
        reply=&mut pending => panic!("missing answer write: {}",reply.status),
        ()=support::db::wait_for_lock_wait(pool,"UPDATE capture_turns",None,"write private answer") => {}
    }
    chat.clock
        .advance(time::Duration::seconds(if expire_token { 5 } else { 120 }));
    blocker.rollback().await.unwrap();
    let reply = pending.await;
    if expire_token {
        reply.assert_error(StatusCode::CONFLICT, "lease_lost");
        let untouched: bool = sqlx::query_scalar(
            "SELECT c.status='running' AND c.result IS NULL AND t.answer IS NULL AND t.failure IS NULL
                   AND b.status='active' AND b.spend_entry_id IS NULL AND NOT EXISTS(SELECT FROM spend_ledger)
             FROM worker_commands c JOIN capture_turns t ON c.id=t.command_id
             JOIN budget_reservations b ON b.capture_command_id=c.id WHERE c.id=$1"
        ).bind(id).fetch_one(pool).await.unwrap();
        assert!(untouched, "expired token changed private data or usage");
        sqlx::query("UPDATE agent_tokens SET expires_at=NULL WHERE worker_id=$1")
            .bind(chat.worker)
            .execute(pool)
            .await
            .unwrap();
        chat.clock.advance(time::Duration::minutes(2));
    } else {
        assert_eq!(reply.status, StatusCode::OK);
        chat.assert_billed_without_reply(id).await;
    }
    chat.finish(&job).await;
    chat.finish(&job).await;
    chat.assert_billed_without_reply(id).await;
    let released: bool = sqlx::query_scalar(
        "SELECT status='released' AND released_reason='expired' AND spend_entry_id IS NOT NULL
           FROM budget_reservations WHERE capture_command_id=$1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(released, "late usage overwrote expiry history");
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_receipt_survives_removal_of_the_private_transcript() {
    let Some(db) = migrated_test_db_or_skip("chat_removed_transcript").await else {
        return;
    };
    let chat = PrivateChat::create(&db).await;
    let pool = &chat.app.pool;
    let id = chat.ask().await;
    let job = chat.claim().await;
    sqlx::query("DELETE FROM capture_conversations WHERE account_id=$1")
        .bind(chat.author)
        .execute(pool)
        .await
        .unwrap();
    assert_eq!(chat.heartbeat(&job).await, json!([id]));
    for _ in 0..2 {
        chat.finish(&job).await;
    }
    assert_eq!(count_rows(pool, "capture_turns").await, 0);
    let billed: (String, bool, i64, i64) = sqlx::query_as(
        "SELECT c.status,c.result ? 'receipt' AND NOT c.result::text LIKE '%discarded%',
                count(l.id), sum(l.tokens_in+l.tokens_out)::bigint FROM worker_commands c
           JOIN spend_ledger l ON l.capture_command_id=c.id
          WHERE c.id=$1 GROUP BY c.status,c.result",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(billed, ("failed".into(), true, 1, 25));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_result_rechecks_execution_scope_after_waiting_for_the_command() {
    let Some(db) = migrated_test_db_or_skip("chat_result_access").await else {
        return;
    };
    let chat = PrivateChat::create(&db).await;
    let pool = &chat.app.pool;
    let id = chat.ask().await;
    let job = chat.claim().await;
    assert_chat_image(&job, &chat.capture, &chat.image);
    let mut edit = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM worker_commands WHERE id=$1 FOR UPDATE")
        .bind(id)
        .fetch_one(edit.as_mut())
        .await
        .unwrap();
    let pending = chat.finish(&job);
    tokio::pin!(pending);
    tokio::select! {
        ()=&mut pending => panic!("result needs to lock the command"),
        ()=support::db::wait_for_lock_wait(pool,"JOIN worker_commands c",Some(false),"capture result lock") => {}
    }
    sqlx::query(
        "UPDATE agent_tokens SET scopes=array_remove(scopes,'worker:execute') WHERE worker_id=$1",
    )
    .bind(chat.worker)
    .execute(edit.as_mut())
    .await
    .unwrap();
    edit.commit().await.unwrap();
    pending.await;
    chat.finish(&job).await;
    chat.assert_billed_without_reply(id).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_delayed_capture_cannot_outlive_its_authorization() {
    let Some(db) = migrated_test_db_or_skip("chat_recheck_expiry").await else {
        return;
    };
    let chat = PrivateChat::create(&db).await;
    let pool = &chat.app.pool;
    let id = chat.ask().await;
    for boundary in ["token", "loop", "retention", "drain"] {
        let expires = chat.app.state.auth().now() + time::Duration::seconds(5);
        sqlx::query("UPDATE agent_tokens SET expires_at=$2 WHERE worker_id=$1")
            .bind(chat.worker)
            .bind((boundary == "token").then_some(expires))
            .execute(pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO project_loops(project_id,state,deadline_at) VALUES($1,'active',$2)
                  ON CONFLICT(project_id) DO UPDATE SET deadline_at=$2",
        )
        .bind(chat.project)
        .bind((boundary == "loop").then_some(expires))
        .execute(pool)
        .await
        .unwrap();
        sqlx::query("UPDATE artifacts SET retention_until=$2 WHERE project_id=$1")
            .bind(chat.project)
            .bind((boundary == "retention").then_some(expires))
            .execute(pool)
            .await
            .unwrap();
        let mut editing = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM artifacts WHERE project_id=$1 FOR UPDATE")
            .bind(chat.project)
            .fetch_one(editing.as_mut())
            .await
            .unwrap();
        let pending = chat.claim();
        tokio::pin!(pending);
        tokio::select! {
            _=&mut pending => panic!("capture did not lock the media row"),
            ()=support::db::wait_for_lock_wait(pool,"JOIN artifacts a",Some(false),"capture media") => {}
        }
        chat.clock.advance(time::Duration::seconds(6));
        if boundary == "drain" {
            atrium_server::supervisor::SupervisorService::new(pool.clone())
                .start_deploy_drain(chat.app.state.auth().now(), None, None, Some(chat.owner))
                .await
                .unwrap();
        }
        editing.rollback().await.unwrap();
        assert!(
            pending.await.is_null(),
            "capture crossed the {boundary} boundary"
        );
        let held: bool = sqlx::query_scalar(
            "SELECT c.status='queued' AND c.attempt=0 AND c.worker_id IS NULL AND t.failure IS NULL
                   AND NOT EXISTS(SELECT FROM budget_reservations WHERE capture_command_id=c.id)
               FROM worker_commands c JOIN capture_turns t ON t.command_id=c.id WHERE c.id=$1",
        )
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap();
        assert!(held, "a concurrent {boundary} change consumed the claim");
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_claim_checks_the_origin_and_type_of_the_image() {
    let Some(db) = migrated_test_db_or_skip("chat_image").await else {
        return;
    };
    let chat = PrivateChat::create(&db).await;
    let pool = &chat.app.pool;
    let mut id = chat.ask().await;
    let media: Uuid =
        sqlx::query_scalar("SELECT media_artifact_id FROM visual_captures WHERE id=$1")
            .bind(Uuid::parse_str(&chat.capture).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    for (uploader, mime, kind) in [
        (chat.owner, "image/png", "capture_media"),
        (chat.author, "image/webp", "capture_media"),
        (chat.author, "image/png", "capture_trace"),
    ] {
        sqlx::query("UPDATE artifacts SET uploaded_by=$1,mime=$2,kind=$3 WHERE id=$4")
            .bind(uploader)
            .bind(mime)
            .bind(kind)
            .bind(media)
            .execute(pool)
            .await
            .unwrap();
        assert!(
            chat.claim().await.is_null(),
            "worker received an invalid {kind} source"
        );
        let held: bool = sqlx::query_scalar(
                "SELECT c.status='failed' AND c.worker_id IS NULL AND c.attempt=0 AND t.failure='unsupported_image'
                 FROM worker_commands c JOIN capture_turns t ON t.command_id=c.id WHERE c.id=$1")
                .bind(id).fetch_one(pool).await.unwrap();
        assert!(held);
        assert_eq!(count_rows(pool, "budget_reservations").await, 0);
        id = chat.ask().await;
    }
    sqlx::query("UPDATE artifacts SET kind='capture_media' WHERE id=$1")
        .bind(media)
        .execute(pool)
        .await
        .unwrap();
    let job = chat.claim().await;
    assert_eq!(job["command_id"], json!(id));
    assert_chat_image(&job, &chat.capture, &chat.image);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_requires_a_live_heartbeat_through_delivery_of_the_private_image() {
    let Some(db) = migrated_test_db_or_skip("chat_heartbeat_deadline").await else {
        return;
    };
    let chat = PrivateChat::create(&db).await;
    let id = chat.ask().await;
    let pool = &chat.app.pool;
    sqlx::query("UPDATE workers SET last_heartbeat_at=$2 WHERE id=$1")
        .bind(chat.worker)
        .bind(chat.clock.current() - time::Duration::seconds(297))
        .execute(pool)
        .await
        .unwrap();
    let late = support::db::during_write(pool, "budget_reservations", chat.claim(), async {
        chat.clock.advance(time::Duration::seconds(3));
    })
    .await;
    assert!(
        late.is_null(),
        "worker became stale while funding the private turn"
    );
    assert!(
        chat.claim().await.is_null(),
        "private claim needs a heartbeat even before the next sweep"
    );
    let clean: bool = sqlx::query_scalar(
        "SELECT status='queued' AND attempt=0 AND lease_id IS NULL AND worker_id IS NULL
           AND NOT EXISTS(SELECT FROM budget_reservations WHERE capture_command_id=$1)
           AND NOT EXISTS(SELECT FROM spend_ledger WHERE capture_command_id=$1)
         FROM worker_commands WHERE id=$1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(clean);
    let response = send_json(
        &chat.app,
        Method::POST,
        "/api/v1/worker/heartbeat",
        bearer_headers(&chat.token),
        Some(
            &json!({"worker_id":chat.worker,"status":"idle","active_leases":[],
            "load":{"used_slots":0,"capacity_slots":1},"version":"0.2.0",
            "build_commit":"capture-test","capabilities_digest":"sha256:fixture"}),
        ),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let job = chat.claim().await;
    assert_eq!(job["command_id"], json!(id));
    assert_chat_image(&job, &chat.capture, &chat.image);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_stale_worker_cannot_claim_a_private_image() {
    let Some(db) = migrated_test_db_or_skip("chat_stale_worker").await else {
        return;
    };
    let chat = PrivateChat::create(&db).await;
    let pool = &chat.app.pool;
    chat.ask().await;
    for (status, stale) in [("idle", true), ("draining", false), ("updating", false)] {
        sqlx::query("UPDATE workers SET status=$2,stale_build=$3 WHERE id=$1")
            .bind(chat.worker)
            .bind(status)
            .bind(stale)
            .execute(pool)
            .await
            .unwrap();
        assert!(
            chat.claim().await.is_null(),
            "{status} worker (stale: {stale}) received the screenshot"
        );
        assert_eq!(count_rows(pool, "budget_reservations").await, 0);
    }
    sqlx::query("UPDATE workers SET stale_build=false,status='idle' WHERE id=$1")
        .bind(chat.worker)
        .execute(pool)
        .await
        .unwrap();
    assert_chat_image(&chat.claim().await, &chat.capture, &chat.image);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_claim_observes_a_drain_started_while_waiting_for_the_worker() {
    let Some(db) = migrated_test_db_or_skip("chat_worker_drain").await else {
        return;
    };
    let chat = PrivateChat::create(&db).await;
    let pool = &chat.app.pool;
    chat.ask().await;
    let response = chat.wait_for_worker(WorkerChange::Drain).await;
    assert!(
        response.is_null(),
        "private capture sent during deploy drain"
    );
    assert_eq!(count_rows(pool, "budget_reservations").await, 0);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_claim_cannot_use_an_old_credential_after_rotation() {
    let Some(db) = migrated_test_db_or_skip("chat_worker_rotation").await else {
        return;
    };
    let mut chat = PrivateChat::create(&db).await;
    let pool = &chat.app.pool;
    chat.ask().await;
    let fresh = generate_token(TokenKind::Agent).unwrap();
    let new_token = fresh.token.clone();
    let response = chat.wait_for_worker(WorkerChange::Rotate(fresh)).await;
    assert!(
        response.is_null(),
        "private capture sent after rotating the credential"
    );
    assert_eq!(count_rows(pool, "budget_reservations").await, 0);
    chat.token = new_token;
    assert_chat_image(&chat.claim().await, &chat.capture, &chat.image);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_claim_rechecks_the_uploader_and_worker_before_reading_private_context() {
    let Some(db) = migrated_test_db_or_skip("chat_current_access").await else {
        return;
    };
    let chat = PrivateChat::create(&db).await;
    let pool = &chat.app.pool;
    let first = chat.ask().await;
    sqlx::query("DELETE FROM project_memberships WHERE account_id=$1 AND project_id=$2")
        .bind(chat.author)
        .bind(chat.project)
        .execute(pool)
        .await
        .unwrap();
    assert!(
        chat.claim().await.is_null(),
        "former member's prompt was dispatched"
    );
    assert_eq!(count_rows(pool, "budget_reservations").await, 0);
    add_membership(pool, chat.project, chat.author, "member", chat.owner).await;
    assert!(
        chat.claim().await.is_null(),
        "restoring access repeated a private request"
    );
    let failed: bool = sqlx::query_scalar(
        "SELECT c.status='failed' AND c.attempt=0 AND c.worker_id IS NULL AND t.failure='unavailable'
           FROM worker_commands c JOIN capture_turns t ON t.command_id=c.id WHERE c.id=$1"
    ).bind(first).fetch_one(pool).await.unwrap();
    assert!(failed);
    let second = chat.ask().await;
    let response = chat.wait_for_worker(WorkerChange::RemoveExecution).await;
    assert!(
        response.is_null(),
        "worker lost the right to receive a private capture"
    );
    assert_eq!(count_rows(pool, "budget_reservations").await, 0);
    sqlx::query("UPDATE agent_tokens SET scopes=ARRAY['worker:claim','worker:execute','worker:result'] WHERE worker_id=$1")
        .bind(chat.worker).execute(pool).await.unwrap();
    let job = chat.claim().await;
    assert_eq!(job["command_id"], json!(second));
    assert_chat_image(&job, &chat.capture, &chat.image);
    assert_eq!(job["context"]["history"].as_array().unwrap().len(), 1);
    assert_eq!(count_rows(pool, "budget_reservations").await, 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn shared_capture_claim_skips_price_and_scope_edits_before_sending_a_private_image() {
    let Some(db) = migrated_test_db_or_skip("capture_shared_worker").await else {
        return;
    };
    let app = default_app(&db);
    let pool = &app.pool;
    let owner = seed_account(pool, "shared-chat@example.test", "owner").await;
    let a = seed_project(pool, "shared-chat-a", owner).await;
    let b = seed_project(pool, "shared-chat-b", owner).await;
    let user = login(&app, "shared-chat@example.test").await;
    let worker = seed_worker(pool, "shared-chat").await;
    sqlx::query("UPDATE workers SET capacity_slots=8 WHERE id=$1")
        .bind(worker)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO project_loops (project_id,state) VALUES ($1,'active') ON CONFLICT DO NOTHING",
    )
    .bind(a)
    .execute(pool)
    .await
    .unwrap();
    let token = create_bound_worker_token(
        pool,
        owner,
        &[a, b],
        Some(worker),
        &["worker:claim", "worker:execute", "worker:result"],
    )
    .await;
    let ask = async |project, pad| {
        let bytes = png_bytes(320, 200, pad);
        let upload = upload_capture(
            &app,
            project,
            &user.mutation_headers(),
            &screenshot_metadata(320, 200, vec![]),
            Some(&bytes),
            None,
            None,
            "chat.png",
            Some("image/png"),
        )
        .await;
        assert_eq!(upload.status, StatusCode::OK, "{}", upload.text);
        let capture = upload.body["capture"]["id"].as_str().unwrap();
        let response = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/projects/{project}/captures/{capture}/conversation"),
            user.mutation_headers(),
            Some(&json!({"question":"Explain", "request_id":new_id(), "draft":false})),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        let turn = Uuid::parse_str(response.body["turns"][0]["turn_id"].as_str().unwrap()).unwrap();
        (turn, capture.to_owned(), bytes)
    };
    let claim = async || {
        let response = send_json(
            &app,
            Method::POST,
            "/api/v1/worker/capture-chat/claim",
            bearer_headers(&token),
            Some(&json!({"worker_id":worker})),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body
    };
    let (first, original, original_bytes) = ask(a, 0).await;
    let locks = [
        "SELECT id FROM projects WHERE id=$1 FOR NO KEY UPDATE",
        "SELECT project_id FROM project_loops WHERE project_id=$1 FOR UPDATE",
        "SELECT id FROM artifacts WHERE project_id=$1 FOR UPDATE",
        "SELECT id FROM visual_captures WHERE project_id=$1 FOR UPDATE",
        "SELECT command_id FROM capture_turns WHERE command_id IN (SELECT id FROM worker_commands WHERE project_id=$1) FOR UPDATE",
    ];
    for (i, lock) in locks.into_iter().enumerate() {
        let (second, capture, bytes) = ask(b, i + 1).await;
        let mut editing = pool.begin().await.unwrap();
        sqlx::query(sqlx::AssertSqlSafe(lock))
            .bind(a)
            .fetch_one(editing.as_mut())
            .await
            .unwrap();
        let job = tokio::time::timeout(std::time::Duration::from_secs(3), claim())
            .await
            .unwrap_or_else(|_| panic!("capture worker stalled on {lock}"));
        assert_eq!(job["command_id"], json!(second), "worker raced {lock}");
        assert_chat_image(&job, &capture, &bytes);
        let unchanged: bool = sqlx::query_scalar(
            "SELECT c.status='queued' AND c.attempt=0 AND c.worker_id IS NULL AND t.failure IS NULL
                 AND NOT EXISTS (SELECT FROM budget_reservations WHERE capture_command_id=c.id)
             FROM worker_commands c JOIN capture_turns t ON t.command_id=c.id WHERE c.id=$1",
        )
        .bind(first)
        .fetch_one(editing.as_mut())
        .await
        .unwrap();
        assert!(unchanged);
        editing.rollback().await.unwrap();
    }
    let job = claim().await;
    assert_eq!(job["command_id"], json!(first));
    assert_chat_image(&job, &original, &original_bytes);
    assert_eq!(count_rows(pool, "budget_reservations").await, 6);
    assert!(claim().await.is_null());
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_claim_obeys_operator_scope_before_reserving_or_sending_the_image() {
    let Some(db) = migrated_test_db_or_skip("capture_scope").await else {
        return;
    };
    let app = default_app(&db);
    let pool = &app.pool;
    let owner = seed_account(pool, "scope@example.test", "owner").await;
    let project = seed_project(pool, "capture-scope", owner).await;
    let user = login(&app, "scope@example.test").await;
    let upload = upload_capture(
        &app,
        project,
        &user.mutation_headers(),
        &screenshot_metadata(320, 200, vec![]),
        Some(&png_bytes(320, 200, 0)),
        None,
        None,
        "scope.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(upload.status, StatusCode::OK, "{}", upload.text);
    let capture = upload.body["capture"]["id"].as_str().unwrap();
    let url = format!("/api/v1/projects/{project}/captures/{capture}/conversation");
    let worker = seed_worker(pool, "scope-worker").await;
    let token = create_bound_worker_token(
        pool,
        owner,
        &[project],
        Some(worker),
        &[
            "worker:claim",
            "worker:result",
            "worker:execute",
            "worker:heartbeat",
            "worker:lease",
        ],
    )
    .await;
    let claim = async || {
        let job = send_json(
            &app,
            Method::POST,
            "/api/v1/worker/capture-chat/claim",
            bearer_headers(&token),
            Some(&json!({"worker_id":worker})),
        )
        .await;
        assert_eq!(job.status, StatusCode::OK);
        job.body
    };
    let transition = async |action: &str, body: serde_json::Value| {
        let result = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/projects/{project}/loop/{action}"),
            user.mutation_headers(),
            Some(&body),
        )
        .await;
        assert_eq!(result.status, StatusCode::OK, "{action}: {}", result.text);
    };
    let selected = create_task(
        pool,
        project,
        owner,
        atrium_core::TaskKind::Implementation,
        "Selected",
    )
    .await;
    queue_task(pool, selected, owner).await;
    let turn = send_json(
        &app,
        Method::POST,
        &url,
        user.mutation_headers(),
        Some(&json!({"request_id":new_id(),"question":"Private context","draft":false})),
    )
    .await;
    assert_eq!(turn.status, StatusCode::OK, "{}", turn.text);
    let id = Uuid::parse_str(turn.body["turns"][0]["turn_id"].as_str().unwrap()).unwrap();
    transition("pause", json!({"expected_revision":1})).await;
    let deadline = atrium_contracts::time::Timestamp::from_unix_millis(
        (app.state.auth().now().unix_timestamp() + 900) * 1000,
    )
    .unwrap();
    transition(
        "resume",
        json!({"expected_revision":2,"only_task_id":selected,"deadline_at":deadline}),
    )
    .await;
    assert!(
        claim().await.is_null(),
        "restricted loop dispatched a private image"
    );
    let state: (String, i32, bool, i64) = sqlx::query_as(
        "SELECT status,attempt,worker_id IS NULL,
           (SELECT count(*) FROM budget_reservations WHERE capture_command_id=$1)
           FROM worker_commands WHERE id=$1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(state, ("queued".to_owned(), 0, true, 0));
    transition("pause", json!({"expected_revision":3})).await;
    let study = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/design/studies"),
        user.mutation_headers(),
        Some(&json!({"title":"Preview","brief":"Keep chat on hold."})),
    )
    .await;
    assert_eq!(study.status, StatusCode::OK, "{}", study.text);
    transition("resume",json!({
        "expected_revision":4,"deadline_at":deadline,
        "only_generation":{"job_id":study.body["generation_job_id"],"study_revision":study.body["revision"]}
    })).await;
    assert!(
        claim().await.is_null(),
        "preview selection dispatched a private image"
    );
    let held: bool = sqlx::query_scalar(
        "SELECT status='queued' AND attempt=0 AND worker_id IS NULL AND
         NOT EXISTS (SELECT FROM budget_reservations WHERE capture_command_id=$1)
         FROM worker_commands WHERE id=$1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(held);
    transition("pause", json!({"expected_revision":5})).await;
    transition(
        "resume",
        json!({"expected_revision":6,"resume_all_tasks":true,"deadline_at":deadline}),
    )
    .await;
    let mut operator = pool.begin().await.unwrap();
    sqlx::query("SELECT project_id FROM project_loops WHERE project_id=$1 FOR UPDATE")
        .bind(project)
        .fetch_one(operator.as_mut())
        .await
        .unwrap();
    assert!(
        tokio::time::timeout(std::time::Duration::from_secs(3), claim())
            .await
            .unwrap()
            .is_null()
    );
    operator.commit().await.unwrap();
    let other_day = app.state.auth().now().weekday().next().number_from_monday();
    let schedule = async |enabled: bool| {
        let response = send_json(
            &app,
            Method::PUT,
            &format!("/api/v1/projects/{project}/schedule"),
            user.mutation_headers(),
            Some(&json!({"enabled":enabled,"timezone":"UTC",
                "windows":[{"days":[other_day],"start":"09:00","end":"10:00"}]})),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    };
    schedule(true).await;
    assert!(
        claim().await.is_null(),
        "closed hours must prevent Capture claims"
    );
    schedule(false).await;
    let job = claim().await;
    assert_eq!(job["command_id"], json!(id));
    let ttl: (i64, i64) = sqlx::query_as(
        "SELECT extract(epoch FROM c.lease_expires_at - c.lease_renewed_at)::bigint,
                extract(epoch FROM b.expires_at - c.lease_renewed_at)::bigint
         FROM worker_commands c JOIN budget_reservations b ON b.capture_command_id=c.id WHERE c.id=$1",
    ).bind(id).fetch_one(pool).await.unwrap();
    let seconds = atrium_server::queue::DEFAULT_LEASE_TTL.whole_seconds();
    assert_eq!(ttl, (seconds, seconds));
    assert_eq!(job["lease_ttl_ms"], seconds * 1000);
    let heartbeat = async || {
        let response = send_json(
            &app,
            Method::POST,
            "/api/v1/worker/heartbeat",
            bearer_headers(&token),
            Some(&json!({"worker_id":worker, "status":"busy",
                "active_leases":[{"command_id":id, "lease_id":job["lease_id"], "progress":0.0,
                    "started_at":"2026-12-15T13:00:00.000Z"}],
                "load":{"used_slots":1,"capacity_slots":1}, "version":"0.2.0",
                "build_commit":"capture-test","capabilities_digest":"sha256:fixture"})),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body["cancel_requested"].clone()
    };
    assert_eq!(heartbeat().await, json!([]));
    {
        use atrium_server::queue::{ClaimContext, CommandKind, QueueConfig, QueueService};
        let extend = send_json(
            &app,
            Method::POST,
            &format!(
                "/api/v1/worker/leases/{}/extend",
                job["lease_id"].as_str().unwrap()
            ),
            bearer_headers(&token),
            Some(&json!({"worker_id":worker,"lease_token":job["lease_token"],"extend_ms":60000})),
        )
        .await;
        // A shorter TTL configured for regular task runs cannot expire a
        // Capture lease early, or let a task claim the occupied final slot.
        let queue = QueueService::with_config(
            pool.clone(),
            QueueConfig {
                lease_ttl: time::Duration::seconds(10),
                recover_expired_before_claim: false,
                ..Default::default()
            },
        );
        let now = app.state.auth().now() + time::Duration::seconds(15);
        let concurrent = queue
            .claim_next(&ClaimContext {
                worker_id: worker,
                allowed_project_ids: vec![project],
                supported_kinds: vec![CommandKind::RunTask],
                available_slots: 1,
                now,
            })
            .await
            .unwrap();
        queue.recover_expired(now).await.unwrap();
        let status: (String, String) = sqlx::query_as(
            "SELECT c.status,b.status FROM worker_commands c JOIN budget_reservations b
             ON b.capture_command_id=c.id WHERE c.id=$1",
        )
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(
            (extend.status, concurrent.is_some(), status),
            (
                StatusCode::NOT_FOUND,
                false,
                ("running".into(), "active".into())
            )
        );
    }
    let outside = seed_project(pool, "scope-outside", owner).await;
    let change_scope = async |allowed: Uuid| {
        sqlx::query(
            "UPDATE agent_token_projects SET project_id=$2 WHERE token_id IN
            (SELECT id FROM agent_tokens WHERE worker_id=$1)",
        )
        .bind(worker)
        .bind(allowed)
        .execute(pool)
        .await
        .unwrap();
    };
    change_scope(outside).await;
    assert_eq!(heartbeat().await, json!([id]), "lost project permission");
    change_scope(project).await;
    sqlx::query(
        "UPDATE agent_tokens SET scopes=array_remove(scopes,'worker:execute') WHERE worker_id=$1",
    )
    .bind(worker)
    .execute(pool)
    .await
    .unwrap();
    assert_eq!(heartbeat().await, json!([id]), "lost execute permission");
    sqlx::query(
        "UPDATE agent_tokens SET scopes=array_append(scopes,'worker:execute') WHERE worker_id=$1",
    )
    .bind(worker)
    .execute(pool)
    .await
    .unwrap();
    assert_eq!(heartbeat().await, json!([]));
    let cancel = send_json(
        &app,
        Method::POST,
        &format!("{url}/{id}/cancel"),
        user.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(cancel.status, StatusCode::OK);
    assert_eq!(heartbeat().await, json!([id]), "cancelled discussion");
    // A worker can report measured usage before it sees the next heartbeat.
    // Losing inference rights must also fence the answer at result delivery.
    let another = send_json(
        &app,
        Method::POST,
        &url,
        user.mutation_headers(),
        Some(&json!({"request_id":new_id(),"question":"Follow up","draft":false})),
    )
    .await;
    assert_eq!(another.status, StatusCode::OK);
    let second = claim().await;
    assert_eq!(second["command_id"], another.body["turns"][1]["turn_id"]);
    assert_eq!(another.body["turns"][0]["status"], "cancelled");
    assert_eq!(second["context"]["history"].as_array().unwrap().len(), 1);
    assert_eq!(second["context"]["history"][0]["question"], "Follow up");
    assert!(!second["context"].to_string().contains("Private context"));
    sqlx::query(
        "UPDATE agent_tokens SET scopes=array_remove(scopes,'worker:execute') WHERE worker_id=$1",
    )
    .bind(worker)
    .execute(pool)
    .await
    .unwrap();
    let completion = json!({
        "command_id":second["command_id"], "worker_id":worker, "lease_id":second["lease_id"],
        "lease_token":second["lease_token"], "reply":{"answer":"Must be discarded"},
        "unsupported_image":false, "usage":{"tokens_in":22,"tokens_out":1,
            "cost_micros":4,"cost_complete":true,"tokens_complete":true}
    });
    for _ in 0..2 {
        let result = send_json(
            &app,
            Method::POST,
            "/api/v1/worker/capture-chat/result",
            bearer_headers(&token),
            Some(&completion),
        )
        .await;
        assert_eq!(result.status, StatusCode::OK);
    }
    let saved: (String, bool, i64, i64) = sqlx::query_as(
        "SELECT c.status,t.answer IS NULL,count(l.id),max(l.tokens_in)
         FROM worker_commands c JOIN capture_turns t ON c.id=t.command_id
         JOIN spend_ledger l ON l.capture_command_id=c.id
         WHERE c.id=$1::text::uuid GROUP BY c.status,t.answer",
    )
    .bind(second["command_id"].as_str().unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(saved, ("failed".into(), true, 1, 22));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_budget_competes_with_tasks_and_fences_late_usage() {
    use atrium_core::budget::SpendAmount;
    use atrium_server::{
        budgets::gate::{GateRequest, gate_and_reserve_in_tx, release_reservation_in_tx},
        queue::QueueService,
    };
    use time::OffsetDateTime;
    let Some(db) = migrated_test_db_or_skip("capture_budget_competes").await else {
        return;
    };
    let app = default_app(&db);
    let pool = &app.pool;
    let version: String = sqlx::query_scalar("SHOW server_version")
        .fetch_one(pool)
        .await
        .unwrap();
    assert!(version.starts_with("17."));
    eprintln!("Capture accounting: PostgreSQL {version}");
    let owner = seed_account(pool, "budget@example.test", "owner").await;
    let project = seed_project(pool, "chat-budget", owner).await;
    let task = create_task(
        pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Other work",
    )
    .await;
    let user = login(&app, "budget@example.test").await;
    let upload = upload_capture(
        &app,
        project,
        &user.mutation_headers(),
        &screenshot_metadata(320, 200, vec![]),
        Some(&png_bytes(320, 200, 0)),
        None,
        None,
        "budget.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(upload.status, StatusCode::OK, "{}", upload.text);
    let capture = upload.body["capture"]["id"].as_str().unwrap();
    let url = format!("/api/v1/projects/{project}/captures/{capture}/conversation");
    let worker = seed_worker(pool, "budget-chat").await;
    let token = create_bound_worker_token(
        pool,
        owner,
        &[project],
        Some(worker),
        &["worker:claim", "worker:result", "worker:execute"],
    )
    .await;
    let ask = async || {
        let response = send_json(
            &app,
            Method::POST,
            &url,
            user.mutation_headers(),
            Some(&json!({"question":"Explain","request_id":new_id(),"draft":false})),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body["turns"].as_array().unwrap().last().unwrap()["turn_id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let claim = async || {
        let job = send_json(
            &app,
            Method::POST,
            "/api/v1/worker/capture-chat/claim",
            bearer_headers(&token),
            Some(&json!({"worker_id":worker})),
        )
        .await;
        assert_eq!(job.status, StatusCode::OK, "{}", job.text);
        job.body
    };
    let finish = async |body: &serde_json::Value| {
        send_json(
            &app,
            Method::POST,
            "/api/v1/worker/capture-chat/result",
            bearer_headers(&token),
            Some(body),
        )
        .await
        .status
    };
    sqlx::query("UPDATE projects SET settings=jsonb_set(settings,'{ai_budget}',$2) WHERE id=$1").bind(project).bind(json!({"agent_input_tokens":40,"agent_output_tokens":20,"pricing":{"input_micros_per_million_tokens":1_000_000,"output_micros_per_million_tokens":1_000_000}})).execute(pool).await.unwrap();
    for scope in ["daily", "project"] {
        sqlx::query("INSERT INTO budget_limits(id,project_id,scope,limit_micros,limit_tokens) VALUES($1,$2,$3,100,100)").bind(new_id()).bind(project).bind(scope).execute(pool).await.unwrap();
    }
    let competing = async |key: &str| {
        let mut tx = pool.begin().await.unwrap();
        let gate = GateRequest::new(project, OffsetDateTime::now_utc())
            .with_task(task)
            .with_reservation(SpendAmount::new(50, 50, 0), Some(key.to_owned()));
        let admitted = gate_and_reserve_in_tx(&mut tx, &gate)
            .await
            .unwrap()
            .reservation_id
            .is_some();
        tx.commit().await.unwrap();
        admitted
    };
    assert!(competing("first").await);
    ask().await;
    assert!(
        claim().await.is_null(),
        "no model dispatch while a task holds capacity"
    );
    assert_eq!(count_rows(pool, "spend_ledger").await, 0);
    let mut tx = pool.begin().await.unwrap();
    assert!(
        release_reservation_in_tx(&mut tx, "first", "cancelled", OffsetDateTime::now_utc())
            .await
            .unwrap()
    );
    tx.commit().await.unwrap();
    let study = new_id();
    let round = new_id();
    let design = new_id();
    sqlx::query(
        "INSERT INTO design_studies(id,project_id,title,created_by) VALUES($1,$2,'Budget race',$3)",
    )
    .bind(study)
    .bind(project)
    .bind(owner)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO design_rounds(id,study_id,round_number) VALUES($1,$2,1)")
        .bind(round)
        .bind(study)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO design_generation_jobs(id,project_id,study_id,round_id,idempotency_key,plan_hash,request_id,study_revision,payload,variant_count,source_ref,created_by) VALUES($1,$2,$3,$4,'design',repeat('0',64),$5,1,'{}',2,'dev',$6)")
        .bind(design).bind(project).bind(study).bind(round).bind(new_id()).bind(owner).execute(pool).await.unwrap();
    let design_hold = async || {
        let mut tx = pool.begin().await.unwrap();
        let (gate, _) = atrium_server::budgets::ai::reserve_design_generation_in_tx(
            &mut tx,
            project,
            design,
            None,
            new_id(),
            OffsetDateTime::now_utc(),
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();
        gate.reservation_id
    };
    let hold = design_hold().await.unwrap();
    ask().await;
    assert!(claim().await.is_null());
    let key: String =
        sqlx::query_scalar("SELECT reservation_key FROM budget_reservations WHERE id=$1")
            .bind(hold)
            .fetch_one(pool)
            .await
            .unwrap();
    let mut tx = pool.begin().await.unwrap();
    assert!(
        release_reservation_in_tx(&mut tx, &key, "cancelled", OffsetDateTime::now_utc())
            .await
            .unwrap()
    );
    tx.commit().await.unwrap();
    let race = ask().await;
    let (task_won, chat) = tokio::join!(competing("race"), claim());
    assert_eq!(task_won, chat.is_null(), "only one reservation fits");
    if task_won {
        let mut tx = pool.begin().await.unwrap();
        assert!(
            release_reservation_in_tx(&mut tx, "race", "cancelled", OffsetDateTime::now_utc())
                .await
                .unwrap()
        );
        tx.commit().await.unwrap();
    } else {
        assert_eq!(chat["command_id"], race);
        assert_eq!(
            send_json(
                &app,
                Method::POST,
                &format!("{url}/{race}/cancel"),
                user.mutation_headers(),
                None
            )
            .await
            .status,
            StatusCode::OK
        );
    }
    let turn = ask().await;
    let job = claim().await;
    assert_eq!(
        job["command_id"], turn,
        "priced chat must fit after release"
    );
    assert!(!competing("second").await);
    assert!(design_hold().await.is_none());
    let reservation:(i64,i64,bool)=sqlx::query_as("SELECT cost_micros,tokens,cost_known FROM budget_reservations WHERE phase='capture' AND status='active'").fetch_one(pool).await.unwrap();
    assert_eq!(reservation, (60, 60, true));
    let completion = |job: &serde_json::Value| json!({"command_id":job["command_id"],"worker_id":worker,"lease_id":job["lease_id"],"lease_token":job["lease_token"],"reply":{"answer":"Private"},"unsupported_image":false,"usage":{"tokens_in":12,"cost_micros":7,"cost_complete":false,"tokens_complete":false}});
    let mut forged = completion(&job);
    forged["lease_token"] = json!("incorrect");
    assert_eq!(finish(&forged).await, StatusCode::CONFLICT);
    assert_eq!(count_rows(pool, "spend_ledger").await, 0);
    let other = seed_project(pool, "outside-budget", owner).await;
    let restrict = async |allowed: Uuid, scopes: Vec<&str>| {
        sqlx::query("WITH modified AS (UPDATE agent_tokens SET scopes=$2 WHERE worker_id=$1 RETURNING id) UPDATE agent_token_projects SET project_id=$3 WHERE token_id IN (SELECT id FROM modified)").bind(worker).bind(scopes).bind(allowed).execute(pool).await.unwrap();
    };
    restrict(other, vec!["worker:result"]).await;
    assert!(finish(&completion(&job)).await.is_client_error());
    restrict(project, vec!["worker:claim"]).await;
    assert_eq!(finish(&completion(&job)).await, StatusCode::FORBIDDEN);
    restrict(
        project,
        vec!["worker:claim", "worker:execute", "worker:result"],
    )
    .await;
    let other_worker = seed_worker(pool, "other-worker").await;
    let wrong = create_bound_worker_token(
        pool,
        owner,
        &[project],
        Some(other_worker),
        &["worker:result"],
    )
    .await;
    {
        let response = send_json(
            &app,
            Method::POST,
            "/api/v1/worker/capture-chat/result",
            bearer_headers(&wrong),
            Some(&completion(&job)),
        )
        .await;
        assert!(response.status.is_client_error());
        assert_eq!(count_rows(pool, "spend_ledger").await, 0);
    }
    let body = completion(&job);
    let (a, b) = tokio::join!(finish(&body), finish(&body));
    assert_eq!((a, b), (StatusCode::OK, StatusCode::OK));
    let mut changed = body.clone();
    changed["usage"]["tokens_in"] = json!(55);
    assert_eq!(finish(&changed).await, StatusCode::CONFLICT);
    assert_eq!(count_rows(pool, "spend_ledger").await, 1);
    let spend:(i64,i64,i64,bool,bool)=sqlx::query_as("SELECT cost_micros,tokens_in,tokens_out,cost_known,tokens_known FROM spend_ledger WHERE source='capture_chat_usage'").fetch_one(pool).await.unwrap();
    assert_eq!(spend, (7, 12, 0, false, false));
    let summary = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/metrics"),
        user.read_headers(),
        None,
    )
    .await;
    assert_eq!(summary.status, StatusCode::OK, "{}", summary.text);
    let cost = &summary.body["cost"];
    assert_eq!(cost["entries"], 1);
    assert_eq!(cost["cost_micros"], 7);
    assert_eq!(cost["tokens_in"], 12);
    assert_eq!(cost["unknown_cost_entries"], 1);
    assert_eq!(cost["unknown_token_entries"], 1);
    assert!(!summary.text.contains("Private") && !summary.text.contains(capture));
    for reason in ["cancelled", "expired"] {
        let turn = ask().await;
        let late = claim().await;
        assert_eq!(late["command_id"], turn);
        if reason == "cancelled" {
            for _ in 0..2 {
                assert_eq!(
                    send_json(
                        &app,
                        Method::POST,
                        &format!("{url}/{turn}/cancel"),
                        user.mutation_headers(),
                        None
                    )
                    .await
                    .status,
                    StatusCode::OK
                );
            }
        } else {
            let queue = QueueService::new(pool.clone());
            // A legacy stored expiry can exceed the server's one-TTL ceiling.
            sqlx::query("UPDATE worker_commands SET lease_expires_at=started_at+interval '1 hour' WHERE id=$1::text::uuid")
                .bind(&turn).execute(pool).await.unwrap();
            support::db::assert_busy_expiry_deferred(
                pool,
                Uuid::parse_str(&turn).unwrap(),
                OffsetDateTime::now_utc() + atrium_server::queue::DEFAULT_LEASE_TTL,
                &[
                    "SELECT id FROM worker_commands WHERE id=$1 FOR UPDATE",
                    "SELECT id FROM budget_reservations WHERE capture_command_id=$1 FOR UPDATE",
                ],
            )
            .await;
            for _ in 0..2 {
                queue
                    .recover_expired(
                        OffsetDateTime::now_utc() + atrium_server::queue::DEFAULT_LEASE_TTL,
                    )
                    .await
                    .unwrap();
            }
        }
        let status = async || {
            sqlx::query_as::<_,(String,String,bool)>("SELECT status,released_reason,spend_entry_id IS NOT NULL FROM budget_reservations WHERE capture_command_id=$1::text::uuid").bind(&turn).fetch_one(pool).await.unwrap()
        };
        assert_eq!(status().await, ("released".into(), reason.into(), false));
        for _ in 0..2 {
            assert_eq!(finish(&completion(&late)).await, StatusCode::OK);
        }
        assert_eq!(status().await, ("released".into(), reason.into(), true));
        let view = send_json(&app, Method::GET, &url, user.read_headers(), None).await;
        let last = view.body["turns"].as_array().unwrap().last().unwrap();
        assert!(last["answer"].is_null());
        assert_ne!(last["status"], "completed");
    }
    let summary: (i64, i64, i64) = sqlx::query_as(
        "SELECT count(*),sum(cost_micros)::bigint,sum(tokens_in)::bigint FROM spend_ledger",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(summary, (3, 21, 36));
    assert_eq!(
        audit_actions(pool, project)
            .await
            .iter()
            .filter(|s| s.as_str() == "budget.spend_recorded")
            .count(),
        3
    );
    assert_eq!(
        event_payloads(
            pool,
            project,
            atrium_contracts::budgets::EVENT_BUDGET_SPEND_RECORDED
        )
        .await
        .len(),
        3
    );
    // Missing usage must remain unknown and must not invent a dollar charge.
    ask().await;
    let job = claim().await;
    let mut missing = completion(&job);
    missing["usage"] = json!(null);
    missing["reply"] = json!(null);
    assert_eq!(finish(&missing).await, StatusCode::OK);
    assert_eq!(finish(&missing).await, StatusCode::OK);
    let unknown:i64=sqlx::query_scalar("SELECT count(*) FROM spend_ledger WHERE NOT tokens_known AND NOT cost_known AND cost_micros=0 AND tokens_in=0").fetch_one(pool).await.unwrap();
    assert_eq!(unknown, 1);
    // Expiration can precede the recovery sweep. The worker may settle only
    // the original lease and cannot revive the private answer.
    let turn = ask().await;
    let late = claim().await;
    assert_eq!(late["command_id"], turn);
    sqlx::query("UPDATE worker_commands SET lease_expires_at=started_at WHERE id=$1::text::uuid")
        .bind(&turn)
        .execute(pool)
        .await
        .unwrap();
    let mut stale = completion(&late);
    stale["lease_id"] = json!(new_id());
    assert_eq!(finish(&stale).await, StatusCode::CONFLICT);
    let mut partial = completion(&late);
    partial["usage"] =
        json!({"cost_micros":0,"cost_complete":true,"tokens_out":9,"tokens_complete":true});
    assert_eq!(finish(&partial).await, StatusCode::OK);
    let settled:(String,bool,bool,bool,i64)=sqlx::query_as("SELECT c.status,t.answer IS NULL,l.cost_known,l.tokens_known,l.tokens_out FROM worker_commands c JOIN capture_turns t ON c.id=t.command_id JOIN spend_ledger l ON l.capture_command_id=c.id WHERE c.id=$1::text::uuid").bind(&turn).fetch_one(pool).await.unwrap();
    assert_eq!(settled, ("failed".to_owned(), true, true, false, 9));
    // The reported partial tokens count even when the totals are unknown.
    // 36 input + 9 output + the 60-token estimate would exceed the 100-token limit.
    let denied = ask().await;
    assert!(claim().await.is_null());
    let failure: String =
        sqlx::query_scalar("SELECT failure FROM capture_turns WHERE command_id=$1::text::uuid")
            .bind(denied)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(failure, "budget");
    // Exactly one more reservation fits. Both slots and budget must be freed
    // when the previous turn has aged past its deadline, before recovery.
    sqlx::query("UPDATE budget_limits SET limit_tokens=105 WHERE project_id=$1")
        .bind(project)
        .execute(pool)
        .await
        .unwrap();
    let turn = ask().await;
    let legacy = claim().await;
    assert_eq!(legacy["command_id"], turn);
    sqlx::query("WITH aged AS (
        UPDATE worker_commands SET created_at=created_at-interval '3 minutes',
            started_at=started_at-interval '3 minutes', claimed_at=claimed_at-interval '3 minutes',
            lease_expires_at=started_at+interval '1 hour', updated_at=started_at-interval '3 minutes'
        WHERE id=$1::text::uuid RETURNING id,started_at
    ) UPDATE budget_reservations SET created_at=aged.started_at,updated_at=aged.started_at,
         expires_at=aged.started_at+$2::interval FROM aged WHERE capture_command_id=aged.id")
        .bind(&turn).bind(atrium_server::queue::DEFAULT_LEASE_TTL).execute(pool).await.unwrap();
    let view = send_json(&app, Method::GET, &url, user.read_headers(), None).await;
    let last = view.body["turns"].as_array().unwrap().last().unwrap();
    assert_eq!(last["status"], "unavailable");
    let next = ask().await;
    sqlx::query("UPDATE workers SET capacity_override=1 WHERE id=$1")
        .bind(worker)
        .execute(pool)
        .await
        .unwrap();
    assert_eq!(claim().await["command_id"], next);
    assert_eq!(finish(&completion(&legacy)).await, StatusCode::OK);
    let expired: (String, bool, i64) = sqlx::query_as(
        "SELECT c.status,t.answer IS NULL,
        (SELECT count(*) FROM spend_ledger WHERE capture_command_id=c.id)
        FROM worker_commands c JOIN capture_turns t ON t.command_id=c.id WHERE c.id=$1::text::uuid",
    )
    .bind(&turn)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(expired, ("failed".into(), true, 1));
    sqlx::raw_sql(include_str!("../migrations/0082_capture_conversations.sql"))
        .execute(pool)
        .await
        .unwrap();
    assert_eq!(count_rows(pool, "spend_ledger").await, 6);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capture_upgrade_preserves_independent_design_commands_and_prior_checksums() {
    use atrium_server::db::migrations;
    use sqlx::migrate::Migrator;
    let Some(db) = support::db::empty_test_db_or_skip("capture_upgrade_0082").await else {
        return;
    };
    let pool = db.pool();
    let prior = Migrator::with_migrations(
        migrations::MIGRATOR
            .iter()
            .filter(|m| m.version < 82)
            .cloned()
            .collect::<Vec<_>>(),
    );
    prior.run(pool).await.unwrap();
    let owner = seed_account(pool, "upgrade@example.test", "owner").await;
    let project = seed_project(pool, "upgrade", owner).await;
    for kind in ["design.render", "design.generate"] {
        sqlx::query(
            "INSERT INTO worker_commands(id,project_id,kind,idempotency_key) VALUES($1,$2,$3,$3)",
        )
        .bind(new_id())
        .bind(project)
        .bind(kind)
        .execute(pool)
        .await
        .unwrap();
    }
    let applied = async || {
        sqlx::query_as::<_, (i64, Vec<u8>)>(
            "SELECT version,checksum FROM _sqlx_migrations WHERE success ORDER BY version",
        )
        .fetch_all(pool)
        .await
        .unwrap()
    };
    let before = applied().await;
    migrations::run(pool).await.unwrap();
    migrations::run(pool).await.unwrap();
    let after = applied().await;
    assert_eq!(&after[..before.len()], before.as_slice());
    assert_eq!(after[before.len()].0, 82);
    assert_eq!(count_rows(pool, "worker_commands").await, 2);
    assert_eq!(count_rows(pool, "capture_turns").await, 0);
    assert_eq!(count_rows(pool, "spend_ledger").await, 0);
    db.cleanup().await.unwrap();
}

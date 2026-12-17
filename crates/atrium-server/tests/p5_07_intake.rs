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

//! P4-06 Design Studio HTTP/API integration tests: auth/scope/CSRF matrix, CRUD/brief revisions,
//! human-only decisions, render job enqueue/claim/result ingestion with real artifacts, immutable
//! decisions, implementation handoff idempotency, failure classification/retry, project isolation,
//! archived behavior, audit/events and never-automerge guarantees.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::too_many_arguments,
    clippy::unreadable_literal
)]

#[path = "p2_07_support/mod.rs"]
mod p207;
#[path = "p4_06_support/mod.rs"]
mod p406;
#[path = "p4_06_support/render_readiness.rs"]
mod render_readiness;
mod support;

use atrium_contracts::design::{CreateDesignDecisionRequest, DesignDecisionKind};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use serde_json::{Value, json};
use sqlx::Row;
use uuid::Uuid;

use p207::{TestApp, bearer_headers, create_pat, login, png_bytes, send_json};
use p406::{
    approve_brief, claim_design_render, create_agent_token, create_study, decide,
    design_render_result, design_url, handoff_body, manifest_artifact, manifest_variant,
    pat_headers, register_design_worker, render_request, request_render, sample_variant,
    send_command_events, send_command_result, study_child_url, study_url, update_brief,
    upload_project_artifact, with_idempotency, with_if_match, worker_upload_artifact,
};
use support::db::migrated_test_db_or_skip;

const SECRET_SENTINEL: &str = "atr_pat_TEST_p406_secret_0123456789abcdef";

async fn render_two_variant_fixture(
    app: &TestApp,
    session: &p207::Session,
    token: &str,
    project: Uuid,
    study: Uuid,
) -> (Uuid, Value, Value, Value) {
    let request = render_request(
        vec![
            sample_variant("desktop", "Desktop 1440", 1440, 900),
            sample_variant("mobile", "Mobile 390", 390, 844),
        ],
        "dev",
    );
    let rendered = request_render(
        app,
        session.mutation_headers(),
        project,
        study,
        &request,
        Some(&format!("p406-render-{}", Uuid::now_v7())),
    )
    .await;
    assert_eq!(rendered.status, StatusCode::OK, "{}", rendered.text);
    let job = rendered.body["job"].clone();
    let worker_id = register_design_worker(app, token).await;
    let command = claim_design_render(app, token, worker_id).await;
    assert_eq!(command["kind"], "design.render");
    let desktop_html = b"<!doctype html><html><body><h1>Desktop checkout</h1></body></html>";
    let mobile_html = b"<!doctype html><html><body><h1>Mobile checkout</h1></body></html>";
    let mut desktop_png = png_bytes();
    desktop_png.extend_from_slice(b"-desktop");
    let mut mobile_png = png_bytes();
    mobile_png.extend_from_slice(b"-mobile");
    let uploads = [
        ("desktop.html", "preview_html", desktop_html.as_slice()),
        ("desktop.png", "screenshot", desktop_png.as_slice()),
        ("mobile.html", "preview_html", mobile_html.as_slice()),
        ("mobile.png", "screenshot", mobile_png.as_slice()),
    ];
    let mut uploaded = Vec::new();
    for (filename, kind, data) in uploads {
        let response = worker_upload_artifact(app, token, &command, filename, kind, data).await;
        uploaded.push(response.body);
    }
    let desktop_preview = &uploaded[0];
    let desktop_shot = &uploaded[1];
    let mobile_preview = &uploaded[2];
    let mobile_shot = &uploaded[3];
    let manifest_variants = vec![
        manifest_variant(
            "desktop",
            "Desktop 1440",
            1440,
            900,
            "variants/desktop/index.html",
            Some("artifacts/desktop.png"),
            &["variants/desktop/index.html", "artifacts/desktop.png"],
        ),
        manifest_variant(
            "mobile",
            "Mobile 390",
            390,
            844,
            "variants/mobile/index.html",
            Some("artifacts/mobile.png"),
            &["variants/mobile/index.html", "artifacts/mobile.png"],
        ),
    ];
    let manifest_artifacts = vec![
        manifest_artifact(
            "variants/desktop/index.html",
            "preview_html",
            desktop_preview["mime"].as_str().expect("mime"),
            desktop_preview["sha256"].as_str().expect("sha"),
            usize::try_from(desktop_preview["size_bytes"].as_u64().expect("size")).expect("size"),
            Some("desktop"),
        ),
        manifest_artifact(
            "artifacts/desktop.png",
            "screenshot",
            desktop_shot["mime"].as_str().expect("mime"),
            desktop_shot["sha256"].as_str().expect("sha"),
            usize::try_from(desktop_shot["size_bytes"].as_u64().expect("size")).expect("size"),
            Some("desktop"),
        ),
        manifest_artifact(
            "variants/mobile/index.html",
            "preview_html",
            mobile_preview["mime"].as_str().expect("mime"),
            mobile_preview["sha256"].as_str().expect("sha"),
            usize::try_from(mobile_preview["size_bytes"].as_u64().expect("size")).expect("size"),
            Some("mobile"),
        ),
        manifest_artifact(
            "artifacts/mobile.png",
            "screenshot",
            mobile_shot["mime"].as_str().expect("mime"),
            mobile_shot["sha256"].as_str().expect("sha"),
            usize::try_from(mobile_shot["size_bytes"].as_u64().expect("size")).expect("size"),
            Some("mobile"),
        ),
    ];
    let result = design_render_result(
        job["request_id"].as_str().expect("request id"),
        "dev",
        manifest_variants,
        manifest_artifacts,
    );
    (worker_id, command, job, result)
}

async fn assert_no_secret_anywhere(app: &TestApp, project: Uuid) {
    let events: Vec<String> =
        sqlx::query_scalar("SELECT payload::text FROM events WHERE project_id = $1")
            .bind(project)
            .fetch_all(&app.pool)
            .await
            .expect("events");
    for payload in &events {
        assert!(
            !payload.contains(SECRET_SENTINEL),
            "event leaked secret: {payload}"
        );
    }
    let audits: Vec<String> =
        sqlx::query_scalar("SELECT metadata::text FROM audit_events WHERE project_id = $1")
            .bind(project)
            .fetch_all(&app.pool)
            .await
            .expect("audits");
    for metadata in &audits {
        assert!(
            !metadata.contains(SECRET_SENTINEL),
            "audit leaked secret: {metadata}"
        );
    }
}

#[tokio::test]
async fn design_studio_human_flow_auth_render_decisions_handoff() {
    let Some(db) =
        migrated_test_db_or_skip("design_studio_human_flow_auth_render_decisions_handoff").await
    else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (
        _owner,
        manager,
        member,
        _viewer,
        _tester,
        _outsider,
        project,
        _project_b,
        _owner_session,
        _manager_session,
        member_session,
        viewer_session,
        _tester_session,
    ) = p406::seed_design_project(&app).await;
    let outsider_session = login(&app, "p406-outsider@example.test").await;

    // Unauthenticated access returns the typed envelope; agent tokens never access design routes.
    let unauth = send_json(
        &app,
        Method::GET,
        &design_url(project, "/studies"),
        HeaderMap::new(),
        None,
    )
    .await;
    unauth.assert_error(StatusCode::UNAUTHORIZED, "auth_required");

    // Member creates a study with an already approved brief and automatic generation; no task row.
    let created = create_study(
        &app,
        &member_session,
        project,
        "Checkout redesign",
        Some("Make the checkout cleaner and faster."),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    assert_eq!(created.body["status"], "brief_ready");
    assert_eq!(created.body["state"], "generating");
    assert_eq!(created.body["revision"], 1);
    assert_eq!(created.header("etag"), Some("W/\"1\""));
    assert!(created.body["task_id"].is_null());
    assert!(created.body["brief_approved_by"].is_string());
    let study = Uuid::parse_str(created.body["id"].as_str().expect("study id")).expect("uuid");
    let study_task_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM tasks WHERE project_id = $1 AND kind = 'design_study'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("design task count");
    assert_eq!(
        study_task_count, 0,
        "creating a study must create zero task rows"
    );
    let auto_jobs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM design_generation_jobs WHERE study_id = $1 AND state = 'queued'",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .expect("auto generation job");
    assert_eq!(auto_jobs, 1, "automatic generation must be requested");
    let legacy_auto_jobs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM design_render_jobs WHERE study_id = $1 AND auto_generated",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .expect("legacy auto generation job");
    assert_eq!(
        legacy_auto_jobs, 0,
        "automatic generation must not queue the legacy design.render path"
    );
    let auto_event: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'design.generation_requested'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("generation event");
    assert_eq!(auto_event, 1);

    // Project isolation and non-member policy: unknown study/project/non-member -> 404.
    let unknown_study = Uuid::now_v7();
    let outsider_get = send_json(
        &app,
        Method::GET,
        &study_url(project, study),
        outsider_session.read_headers(),
        None,
    )
    .await;
    outsider_get.assert_error(StatusCode::NOT_FOUND, "not_found");
    let outsider_other_project = send_json(
        &app,
        Method::GET,
        &study_url(Uuid::now_v7(), study),
        outsider_session.read_headers(),
        None,
    )
    .await;
    outsider_other_project.assert_error(StatusCode::NOT_FOUND, "not_found");
    let member_unknown = send_json(
        &app,
        Method::GET,
        &study_url(project, unknown_study),
        member_session.read_headers(),
        None,
    )
    .await;
    member_unknown.assert_error(StatusCode::NOT_FOUND, "not_found");
    let outsider_create = create_study(&app, &outsider_session, project, "Nope", None).await;
    outsider_create.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Role matrix: viewer reads and comments, cannot create/update/decide/render.
    let viewer_get = send_json(
        &app,
        Method::GET,
        &study_url(project, study),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(viewer_get.status, StatusCode::OK, "{}", viewer_get.text);
    assert_eq!(viewer_get.header("etag"), Some("W/\"1\""));
    let viewer_create = create_study(&app, &viewer_session, project, "Viewer study", None).await;
    viewer_create.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let viewer_patch = update_brief(
        &app,
        &viewer_session,
        project,
        study,
        json!({"title": "Viewer edit"}),
        None,
    )
    .await;
    viewer_patch.assert_error(StatusCode::FORBIDDEN, "forbidden");

    // CSRF required for cookie mutations; missing token rejected.
    let missing_csrf = send_json(
        &app,
        Method::PATCH,
        &study_url(project, study),
        member_session.read_headers(),
        Some(&json!({"title": "No CSRF"})),
    )
    .await;
    missing_csrf.assert_error(StatusCode::FORBIDDEN, "csrf_failed");

    // Viewer comment allowed, redacted/bounded; list comments readable.
    let comment_body = format!("Please tighten spacing. {SECRET_SENTINEL}");
    let comment = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study, "/comments"),
        viewer_session.mutation_headers(),
        Some(&json!({"body": comment_body})),
    )
    .await;
    assert_eq!(comment.status, StatusCode::OK, "{}", comment.text);
    assert!(
        !comment.text.contains(SECRET_SENTINEL),
        "comment leaked secret"
    );
    assert!(
        comment.text.contains("[REDACTED]"),
        "comment not redacted: {}",
        comment.text
    );
    let comments = send_json(
        &app,
        Method::GET,
        &study_child_url(project, study, "/comments"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(comments.status, StatusCode::OK);
    assert_eq!(comments.body["items"].as_array().expect("items").len(), 1);

    // PAT matrix: read-only/read/write/decide scopes and allowlist.
    let pat_read = create_pat(
        &app.pool,
        member,
        &[project],
        &["design:read"],
        false,
        "p406-pat-read",
    )
    .await;
    let pat_write = create_pat(
        &app.pool,
        member,
        &[project],
        &["design:write"],
        false,
        "p406-pat-write",
    )
    .await;
    let pat_decide = create_pat(
        &app.pool,
        member,
        &[project],
        &["design:decide"],
        false,
        "p406-pat-decide",
    )
    .await;
    let pat_read_only = create_pat(
        &app.pool,
        member,
        &[project],
        &["design:read", "design:write", "design:decide"],
        true,
        "p406-pat-ro",
    )
    .await;
    let pat_read_result = send_json(
        &app,
        Method::GET,
        &study_url(project, study),
        pat_headers(&pat_read),
        None,
    )
    .await;
    assert_eq!(
        pat_read_result.status,
        StatusCode::OK,
        "{}",
        pat_read_result.text
    );
    let pat_read_write = update_brief(
        &app,
        &member_session,
        project,
        study,
        json!({"title": "PAT read cannot write"}),
        Some(pat_headers(&pat_read)),
    )
    .await;
    pat_read_write.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let pat_write_patch = update_brief(
        &app,
        &member_session,
        project,
        study,
        json!({"title": "Checkout redesign v2", "brief": "Make checkout cleaner.", "expected_revision": 1}),
        Some(with_if_match(pat_headers(&pat_write), "1")),
    )
    .await;
    assert_eq!(
        pat_write_patch.status,
        StatusCode::OK,
        "{}",
        pat_write_patch.text
    );
    assert_eq!(pat_write_patch.body["revision"], 2);
    assert_eq!(pat_write_patch.header("etag"), Some("W/\"2\""));

    // Stale revision conflict with current revision details.
    let stale_patch = update_brief(
        &app,
        &member_session,
        project,
        study,
        json!({"title": "Stale"}),
        Some(with_if_match(member_session.mutation_headers(), "1")),
    )
    .await;
    stale_patch.assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(stale_patch.body["error"]["details"]["revision"], 2);
    // Read-only PAT rejects mutations even with write scopes.
    let ro_patch = update_brief(
        &app,
        &member_session,
        project,
        study,
        json!({"title": "RO cannot edit"}),
        Some(pat_headers(&pat_read_only)),
    )
    .await;
    ro_patch.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // MCP surface has no design decision tools; unknown design tools never decide.
    let mut mcp_headers = pat_headers(&pat_decide);
    mcp_headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    mcp_headers.insert(
        header::ACCEPT,
        HeaderValue::from_static("application/json, text/event-stream"),
    );
    let mcp_list = send_json(
        &app,
        Method::POST,
        "/mcp",
        mcp_headers.clone(),
        Some(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {}})),
    )
    .await;
    assert_eq!(mcp_list.status, StatusCode::OK, "{}", mcp_list.text);
    let tool_names: Vec<&str> = mcp_list.body["result"]["tools"]
        .as_array()
        .expect("mcp tools")
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    assert!(
        tool_names
            .iter()
            .all(|name| !name.contains("design") && !name.contains("decide")),
        "MCP must not expose design decision tools: {tool_names:?}"
    );
    let mcp_decide = send_json(
        &app,
        Method::POST,
        "/mcp",
        mcp_headers,
        Some(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {"name": "atrium_design_decide", "arguments": {"study_id": study.to_string()}}
        })),
    )
    .await;
    assert!(
        mcp_decide.body["error"].is_object() || mcp_decide.body["result"]["isError"] == true,
        "unknown design MCP tool must fail: {}",
        mcp_decide.text
    );

    // Decide endpoints: human-only; agent token/MCP/system never allowed, viewer denied.
    let agent_token = create_agent_token(
        &app.pool,
        manager,
        project,
        &[
            "worker:register",
            "worker:claim",
            "worker:lease",
            "worker:events",
            "worker:result",
        ],
    )
    .await;
    let agent_decision = decide(
        &app,
        bearer_headers(&agent_token),
        project,
        study,
        &CreateDesignDecisionRequest {
            expected_variant_revision: None,
            decision: DesignDecisionKind::ApproveBrief,
            variant_id: None,
            feedback: None,
            expected_revision: None,
        },
    )
    .await;
    agent_decision.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Editing a brief resets it to draft; render requires an approved brief.
    let draft_study = create_study(
        &app,
        &member_session,
        project,
        "Draft only",
        Some("Draft brief"),
    )
    .await;
    let draft_id = draft_study.body["id"]
        .as_str()
        .expect("draft id")
        .to_owned();
    let draft_uuid = Uuid::parse_str(&draft_id).expect("uuid");
    let draft_edited = update_brief(
        &app,
        &member_session,
        project,
        draft_uuid,
        json!({"title": "Draft only", "brief": "Draft brief", "expected_revision": 1}),
        None,
    )
    .await;
    assert_eq!(draft_edited.status, StatusCode::OK, "{}", draft_edited.text);
    let draft_render = request_render(
        &app,
        member_session.mutation_headers(),
        project,
        draft_uuid,
        &render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev"),
        None,
    )
    .await;
    draft_render.assert_error(StatusCode::CONFLICT, "conflict");

    let viewer_approve = approve_brief(&app, &viewer_session, project, study, Some(2)).await;
    viewer_approve.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let write_decision = decide(
        &app,
        with_idempotency(pat_headers(&pat_write), "decision-key"),
        project,
        study,
        &CreateDesignDecisionRequest {
            expected_variant_revision: None,
            decision: DesignDecisionKind::ApproveBrief,
            variant_id: None,
            feedback: None,
            expected_revision: Some(2),
        },
    )
    .await;
    write_decision.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let brief_approval = approve_brief(&app, &member_session, project, study, Some(2)).await;
    assert_eq!(
        brief_approval.status,
        StatusCode::OK,
        "{}",
        brief_approval.text
    );
    assert_eq!(brief_approval.body["study"]["state"], "brief_approved");
    assert_eq!(brief_approval.body["study"]["status"], "brief_ready");
    assert_eq!(brief_approval.body["study"]["revision"], 3);
    assert_eq!(brief_approval.body["decision"]["decision"], "approve_brief");
    assert_eq!(brief_approval.body["decision"]["decided_via"], "session");
    assert_eq!(
        brief_approval.body["decision"]["policy_snapshot"]["human_only"],
        true
    );
    let approve_twice = approve_brief(&app, &member_session, project, study, None).await;
    approve_twice.assert_error(StatusCode::CONFLICT, "conflict");

    // Render request by viewer/read-only PAT denied; member queues design.render command.
    let render_plan = render_request(
        vec![
            sample_variant("desktop", "Desktop 1440", 1440, 900),
            sample_variant("mobile", "Mobile 390", 390, 844),
        ],
        "dev",
    );
    let viewer_render = request_render(
        &app,
        viewer_session.mutation_headers(),
        project,
        study,
        &render_plan,
        None,
    )
    .await;
    viewer_render.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let ro_render = request_render(
        &app,
        pat_headers(&pat_read_only),
        project,
        study,
        &render_plan,
        None,
    )
    .await;
    ro_render.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let render_key = format!("p406-render-{}", Uuid::now_v7());
    let rendered = request_render(
        &app,
        member_session.mutation_headers(),
        project,
        study,
        &render_plan,
        Some(&render_key),
    )
    .await;
    assert_eq!(rendered.status, StatusCode::OK, "{}", rendered.text);
    assert_eq!(rendered.body["replayed"], false);
    assert_eq!(rendered.body["job"]["state"], "queued");
    assert_eq!(rendered.body["study"]["state"], "rendering");
    assert_eq!(rendered.body["study"]["status"], "rendering");
    let job_id = rendered.body["job"]["id"]
        .as_str()
        .expect("job id")
        .to_owned();
    let _job_uuid = Uuid::parse_str(&job_id).expect("job uuid");
    let command_id = rendered.body["job"]["command_id"]
        .as_str()
        .expect("command id")
        .to_owned();
    let request_id = rendered.body["job"]["request_id"]
        .as_str()
        .expect("request id")
        .to_owned();
    let command_row =
        sqlx::query("SELECT kind, status, task_id, payload FROM worker_commands WHERE id = $1")
            .bind(Uuid::parse_str(&command_id).expect("cmd uuid"))
            .fetch_one(&app.pool)
            .await
            .expect("render command");
    assert_eq!(command_row.get::<String, _>("kind"), "design.render");
    assert_eq!(command_row.get::<String, _>("status"), "queued");
    assert_eq!(command_row.get::<Option<Uuid>, _>("task_id"), None);
    let merge_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE project_id = $1 AND kind = 'merge_run'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("merge count");
    assert_eq!(merge_count, 0);

    // Idempotent render replay and conflicting payload on same key.
    let replay = request_render(
        &app,
        member_session.mutation_headers(),
        project,
        study,
        &render_plan,
        Some(&render_key),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body["replayed"], true);
    assert_eq!(replay.body["job"]["id"], job_id);
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    let mut different_plan = render_plan.clone();
    different_plan.variants = vec![sample_variant("desktop", "Desktop", 1440, 900)];
    let conflict_render = request_render(
        &app,
        member_session.mutation_headers(),
        project,
        study,
        &different_plan,
        Some(&render_key),
    )
    .await;
    conflict_render.assert_error(StatusCode::CONFLICT, "idempotency_conflict");

    // Worker claims design.render through P2-02 worker API, streams events, uploads artifacts
    // through the P4-01 worker path and submits the normalized manifest result.
    let worker_id = register_design_worker(&app, &agent_token).await;
    let command = claim_design_render(&app, &agent_token, worker_id).await;
    assert_eq!(command["kind"], "design.render");
    assert_eq!(command["command_id"], command_id);
    assert_eq!(command["payload"]["adapter"], "static-html");
    assert_eq!(command["payload"]["source_ref"], "dev");
    assert_eq!(
        command["payload"]["variants"]
            .as_array()
            .expect("variants")
            .len(),
        2
    );
    assert!(command.get("task_id").is_none());
    let lease_id = command["lease_id"].as_str().expect("lease id");
    let lease_token = command["lease_token"].as_str().expect("lease token");
    let events_response = send_command_events(
        &app,
        &agent_token,
        worker_id,
        &command_id,
        lease_id,
        lease_token,
    )
    .await;
    assert_eq!(
        events_response.status,
        StatusCode::OK,
        "{}",
        events_response.text
    );
    assert_eq!(events_response.body["accepted_up_to"], 1);

    let desktop_html = b"<!doctype html><html><body><h1>Desktop checkout</h1></body></html>";
    let mobile_html = b"<!doctype html><html><body><h1>Mobile checkout</h1></body></html>";
    let mut desktop_png = png_bytes();
    desktop_png.extend_from_slice(b"-desktop");
    let mut mobile_png = png_bytes();
    mobile_png.extend_from_slice(b"-mobile");
    let desktop_preview = worker_upload_artifact(
        &app,
        &agent_token,
        &command,
        "desktop.html",
        "preview_html",
        desktop_html,
    )
    .await
    .body;
    let desktop_shot = worker_upload_artifact(
        &app,
        &agent_token,
        &command,
        "desktop.png",
        "screenshot",
        &desktop_png,
    )
    .await
    .body;
    let mobile_preview = worker_upload_artifact(
        &app,
        &agent_token,
        &command,
        "mobile.html",
        "preview_html",
        mobile_html,
    )
    .await
    .body;
    let mobile_shot = worker_upload_artifact(
        &app,
        &agent_token,
        &command,
        "mobile.png",
        "screenshot",
        &mobile_png,
    )
    .await
    .body;
    assert_eq!(desktop_preview["project_id"], project.to_string());
    assert_eq!(desktop_preview["source"], "worker");

    let manifest_variants = vec![
        manifest_variant(
            "desktop",
            "Desktop 1440",
            1440,
            900,
            "variants/desktop/index.html",
            Some("artifacts/desktop.png"),
            &["variants/desktop/index.html", "artifacts/desktop.png"],
        ),
        manifest_variant(
            "mobile",
            "Mobile 390",
            390,
            844,
            "variants/mobile/index.html",
            Some("artifacts/mobile.png"),
            &["variants/mobile/index.html", "artifacts/mobile.png"],
        ),
    ];
    let manifest_artifacts = vec![
        manifest_artifact(
            "variants/desktop/index.html",
            "preview_html",
            desktop_preview["mime"].as_str().expect("mime"),
            desktop_preview["sha256"].as_str().expect("sha"),
            usize::try_from(desktop_preview["size_bytes"].as_u64().expect("size")).expect("size"),
            Some("desktop"),
        ),
        manifest_artifact(
            "artifacts/desktop.png",
            "screenshot",
            desktop_shot["mime"].as_str().expect("mime"),
            desktop_shot["sha256"].as_str().expect("sha"),
            usize::try_from(desktop_shot["size_bytes"].as_u64().expect("size")).expect("size"),
            Some("desktop"),
        ),
        manifest_artifact(
            "variants/mobile/index.html",
            "preview_html",
            mobile_preview["mime"].as_str().expect("mime"),
            mobile_preview["sha256"].as_str().expect("sha"),
            usize::try_from(mobile_preview["size_bytes"].as_u64().expect("size")).expect("size"),
            Some("mobile"),
        ),
        manifest_artifact(
            "artifacts/mobile.png",
            "screenshot",
            mobile_shot["mime"].as_str().expect("mime"),
            mobile_shot["sha256"].as_str().expect("sha"),
            usize::try_from(mobile_shot["size_bytes"].as_u64().expect("size")).expect("size"),
            Some("mobile"),
        ),
    ];
    let result = design_render_result(&request_id, "dev", manifest_variants, manifest_artifacts);
    let result_response = send_command_result(
        &app,
        &agent_token,
        worker_id,
        &command,
        "succeeded",
        Some(result.clone()),
        None,
    )
    .await;
    assert_eq!(
        result_response.status,
        StatusCode::OK,
        "{}",
        result_response.text
    );
    assert_eq!(result_response.body["status"], "succeeded");
    // Duplicate identical result replays idempotently without duplicating variants.
    let duplicate_result = send_command_result(
        &app,
        &agent_token,
        worker_id,
        &command,
        "succeeded",
        Some(result),
        None,
    )
    .await;
    assert_eq!(
        duplicate_result.status,
        StatusCode::OK,
        "{}",
        duplicate_result.text
    );
    assert_eq!(
        duplicate_result.header("x-atrium-idempotent-replay"),
        Some("true")
    );

    // Variants/round/study persisted with artifact metadata refs; no fake variants or merge.
    let study_after = send_json(
        &app,
        Method::GET,
        &study_url(project, study),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(study_after.status, StatusCode::OK, "{}", study_after.text);
    assert_eq!(study_after.body["state"], "variants_ready");
    assert_eq!(study_after.body["status"], "awaiting_decision");
    let variants_page = send_json(
        &app,
        Method::GET,
        &study_child_url(project, study, "/variants"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        variants_page.status,
        StatusCode::OK,
        "{}",
        variants_page.text
    );
    let variants = variants_page.body["items"]
        .as_array()
        .expect("variants")
        .clone();
    assert_eq!(variants.len(), 2);
    let desktop = variants
        .iter()
        .find(|variant| variant["variant_key"] == "desktop")
        .expect("desktop variant");
    let mobile = variants
        .iter()
        .find(|variant| variant["variant_key"] == "mobile")
        .expect("mobile variant");
    assert_eq!(desktop["state"], "ready");
    assert_eq!(desktop["preview_artifact_id"], desktop_preview["id"]);
    assert_eq!(desktop["screenshot_artifact_id"], desktop_shot["id"]);
    assert_eq!(desktop["renderer_adapter"], "static-html");
    assert_eq!(desktop["renderer_version"], "0.1.0");
    assert!(
        desktop["metadata"]["artifacts"]
            .as_array()
            .expect("refs")
            .len()
            >= 2
    );
    assert_eq!(mobile["preview_artifact_id"], mobile_preview["id"]);
    let job_after = send_json(
        &app,
        Method::GET,
        &design_url(project, &format!("/studies/{study}/renders/{job_id}")),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(job_after.status, StatusCode::OK, "{}", job_after.text);
    assert_eq!(job_after.body["state"], "succeeded");
    assert_eq!(job_after.body["result_manifest"]["source_commit"], "dev");
    assert_eq!(
        job_after.body["adapter_versions"]
            .as_array()
            .expect("versions")
            .len(),
        1
    );
    assert_eq!(
        job_after.body["artifact_refs"]
            .as_array()
            .expect("refs")
            .len(),
        4
    );
    let task_after_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tasks WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("task count");
    assert_eq!(
        task_after_count, 0,
        "study render flow must not create task rows yet"
    );

    // Artifact project isolation: cross-project download is 404; hash is not a capability.
    let outsider_artifact = send_json(
        &app,
        Method::GET,
        &format!(
            "/api/v1/artifacts/{}",
            desktop_preview["id"].as_str().expect("id")
        ),
        outsider_session.read_headers(),
        None,
    )
    .await;
    outsider_artifact.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Human variant decision: viewer/write PAT denied, human PAT design:decide allowed.
    let desktop_id = desktop["id"].as_str().expect("variant id").to_owned();
    let approve_body = CreateDesignDecisionRequest {
        expected_variant_revision: None,
        decision: DesignDecisionKind::ApproveVariant,
        variant_id: Some(
            atrium_contracts::ids::DesignVariantId::parse(&desktop_id).expect("variant id"),
        ),
        feedback: Some("Ship this variant.".to_owned()),
        expected_revision: None,
    };
    let viewer_variant = decide(
        &app,
        viewer_session.mutation_headers(),
        project,
        study,
        &approve_body,
    )
    .await;
    viewer_variant.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let write_pat_variant =
        decide(&app, pat_headers(&pat_write), project, study, &approve_body).await;
    write_pat_variant.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let read_only_variant = decide(
        &app,
        pat_headers(&pat_read_only),
        project,
        study,
        &approve_body,
    )
    .await;
    read_only_variant.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let approved_variant = decide(
        &app,
        pat_headers(&pat_decide),
        project,
        study,
        &approve_body,
    )
    .await;
    assert_eq!(
        approved_variant.status,
        StatusCode::OK,
        "{}",
        approved_variant.text
    );
    assert_eq!(approved_variant.body["study"]["state"], "approved");
    assert_eq!(approved_variant.body["study"]["status"], "approved");
    assert_eq!(
        approved_variant.body["study"]["selected_variant_id"],
        desktop_id
    );
    assert_eq!(approved_variant.body["variant"]["state"], "approved");
    assert_eq!(approved_variant.body["decision"]["decided_via"], "pat");
    assert_eq!(
        approved_variant.body["decision"]["policy_snapshot"]["scope"],
        "design:decide"
    );
    let auto_impl_task_id = approved_variant.body["implementation_task_id"]
        .as_str()
        .expect("automatic implementation task id")
        .to_owned();
    assert_eq!(
        approved_variant.body["decision"]["implementation_task_id"],
        auto_impl_task_id
    );
    let queue_state = sqlx::query(
        "SELECT t.status, t.kind, t.design_study_id, t.design_variant_id, t.design_handoff_id, \
                (SELECT count(*) FROM worker_commands wc WHERE wc.task_id = t.id AND wc.kind = 'run_task' AND wc.status = 'queued') AS queued \
         FROM tasks t WHERE t.id = $1",
    )
    .bind(Uuid::parse_str(&auto_impl_task_id).expect("impl task uuid"))
    .fetch_one(&app.pool)
    .await
    .expect("implementation task");
    assert_eq!(queue_state.get::<String, _>("kind"), "implementation");
    assert_eq!(queue_state.get::<String, _>("status"), "ready");
    assert_eq!(queue_state.get::<Uuid, _>("design_study_id"), study);
    assert_eq!(
        queue_state.get::<Uuid, _>("design_variant_id"),
        Uuid::parse_str(&desktop_id).expect("variant uuid")
    );
    assert!(
        queue_state
            .get::<Option<Uuid>, _>("design_handoff_id")
            .is_some()
    );
    assert_eq!(queue_state.get::<i64, _>("queued"), 1);

    let variants_after = send_json(
        &app,
        Method::GET,
        &study_child_url(project, study, "/variants"),
        member_session.read_headers(),
        None,
    )
    .await;
    let variants_after_items = variants_after.body["items"].as_array().expect("items");
    let mobile_after = variants_after_items
        .iter()
        .find(|variant| variant["variant_key"] == "mobile")
        .expect("mobile");
    assert_eq!(mobile_after["state"], "superseded");
    let second_approve = decide(
        &app,
        pat_headers(&pat_decide),
        project,
        study,
        &approve_body,
    )
    .await;
    assert_eq!(
        second_approve.status,
        StatusCode::OK,
        "{}",
        second_approve.text
    );
    assert_eq!(
        second_approve.body["implementation_task_id"],
        auto_impl_task_id
    );
    assert_eq!(
        second_approve.body["decision"]["id"],
        approved_variant.body["decision"]["id"]
    );
    let impl_task_count_after_dup: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM tasks WHERE project_id = $1 AND kind = 'implementation'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("impl task count");
    assert_eq!(
        impl_task_count_after_dup, 1,
        "duplicate approval must be idempotent"
    );

    let decisions_page = send_json(
        &app,
        Method::GET,
        &study_child_url(project, study, "/decisions"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        decisions_page.status,
        StatusCode::OK,
        "{}",
        decisions_page.text
    );
    let decisions = decisions_page.body["items"].as_array().expect("decisions");
    assert_eq!(decisions.len(), 2);
    assert_eq!(decisions[0]["decision"], "approve_variant");
    assert_eq!(decisions[1]["decision"], "approve_brief");

    // Decisions are immutable rows (DB trigger) and cannot be mutated via API.
    let decision_id = approved_variant.body["decision"]["id"]
        .as_str()
        .expect("decision id")
        .to_owned();
    let raw_update = sqlx::query("UPDATE design_decisions SET feedback = 'hacked' WHERE id = $1")
        .bind(Uuid::parse_str(&decision_id).expect("uuid"))
        .execute(&app.pool)
        .await;
    assert!(raw_update.is_err());

    // Handoff: human-only, idempotent Implementation Backlog task; never enqueues merge.
    let handoff_url = study_child_url(project, study, "/decision-handoff");
    let handoff_body_value = handoff_body(None, Some(&decision_id)).await;
    let viewer_handoff = send_json(
        &app,
        Method::POST,
        &handoff_url,
        viewer_session.mutation_headers(),
        Some(&handoff_body_value),
    )
    .await;
    viewer_handoff.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let read_pat_handoff = send_json(
        &app,
        Method::POST,
        &handoff_url,
        pat_headers(&pat_read),
        Some(&handoff_body_value),
    )
    .await;
    read_pat_handoff.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let write_pat_handoff = send_json(
        &app,
        Method::POST,
        &handoff_url,
        pat_headers(&pat_write),
        Some(&handoff_body_value),
    )
    .await;
    write_pat_handoff.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let handoff_key = format!("p406-handoff-{}", Uuid::now_v7());
    let handoff_response = send_json(
        &app,
        Method::POST,
        &handoff_url,
        with_idempotency(member_session.mutation_headers(), &handoff_key),
        Some(&handoff_body_value),
    )
    .await;
    assert_eq!(
        handoff_response.status,
        StatusCode::OK,
        "{}",
        handoff_response.text
    );
    assert_eq!(handoff_response.body["replayed"], true);
    assert_eq!(handoff_response.body["handoff"]["pending_rebuild"], false);
    assert_eq!(
        handoff_response.body["handoff"]["implementation_task_id"],
        handoff_response.body["implementation_task"]["id"]
    );
    assert_eq!(
        handoff_response.body["implementation_task"]["project_id"],
        project.to_string()
    );
    assert_eq!(
        handoff_response.body["implementation_task"]["kind"],
        "implementation"
    );
    assert_eq!(
        handoff_response.body["implementation_task"]["status"],
        "ready"
    );
    assert!(
        handoff_response.body["implementation_task"]["title"]
            .as_str()
            .expect("title")
            .contains("Implement design variant")
    );
    assert!(
        handoff_response.body["implementation_task"]["acceptance_criteria"]
            .as_str()
            .expect("acceptance")
            .contains("never bypasses verify/review")
    );
    let handoff_refs = handoff_response.body["handoff"]["references"]
        .as_array()
        .expect("refs");
    assert!(handoff_refs.len() >= 2);
    assert!(
        handoff_refs
            .iter()
            .any(|reference| reference["artifact_id"] == desktop_preview["id"])
    );
    let implementation_task_id = Uuid::parse_str(
        handoff_response.body["implementation_task"]["id"]
            .as_str()
            .expect("task id"),
    )
    .expect("uuid");
    let handoff_id = handoff_response.body["handoff"]["id"]
        .as_str()
        .expect("handoff id");
    let duplicate_handoff = send_json(
        &app,
        Method::POST,
        &handoff_url,
        with_idempotency(member_session.mutation_headers(), &handoff_key),
        Some(&handoff_body_value),
    )
    .await;
    assert_eq!(
        duplicate_handoff.status,
        StatusCode::OK,
        "{}",
        duplicate_handoff.text
    );
    assert_eq!(duplicate_handoff.body["replayed"], true);
    assert_eq!(
        duplicate_handoff.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(
        duplicate_handoff.body["implementation_task"]["id"],
        implementation_task_id.to_string()
    );
    let duplicate_no_key = send_json(
        &app,
        Method::POST,
        &handoff_url,
        member_session.mutation_headers(),
        Some(&handoff_body_value),
    )
    .await;
    assert_eq!(
        duplicate_no_key.status,
        StatusCode::OK,
        "{}",
        duplicate_no_key.text
    );
    assert_eq!(duplicate_no_key.body["replayed"], true);
    assert_eq!(
        duplicate_no_key.body["implementation_task"]["id"],
        implementation_task_id.to_string()
    );
    let conflict_handoff_body = json!({"title": "Different handoff title"});
    let conflicting_handoff = send_json(
        &app,
        Method::POST,
        &handoff_url,
        with_idempotency(member_session.mutation_headers(), &handoff_key),
        Some(&conflict_handoff_body),
    )
    .await;
    conflicting_handoff.assert_error(StatusCode::CONFLICT, "idempotency_conflict");

    let task_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM tasks WHERE project_id = $1 AND kind = 'implementation'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("task count");
    assert_eq!(
        task_count, 1,
        "handoff must create exactly one implementation task"
    );
    let handoff_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM design_handoffs WHERE study_id = $1")
            .bind(study)
            .fetch_one(&app.pool)
            .await
            .expect("handoff count");
    assert_eq!(handoff_count, 1);
    let merge_count_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE project_id = $1 AND kind = 'merge_run'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("merge count");
    assert_eq!(
        merge_count_after, 0,
        "design handoff must never enqueue merge"
    );
    let handoff_event: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'design.handoff_created'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("event");
    assert_eq!(handoff_event, 1);
    let handoff_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'design.handoff.created'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("audit");
    assert_eq!(handoff_audit, 1);
    let handoff_get = send_json(
        &app,
        Method::GET,
        &handoff_url,
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(handoff_get.status, StatusCode::OK, "{}", handoff_get.text);
    assert_eq!(handoff_get.body["handoff"]["id"], handoff_id);

    // Pagination/filtering on studies list.
    let page_one = send_json(
        &app,
        Method::GET,
        &format!("{}?limit=1", design_url(project, "/studies")),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(page_one.status, StatusCode::OK, "{}", page_one.text);
    assert_eq!(page_one.body["items"].as_array().expect("items").len(), 1);
    assert_eq!(page_one.body["has_more"], true);
    let cursor = page_one.body["next_cursor"]
        .as_str()
        .expect("cursor")
        .to_owned();
    let page_two = send_json(
        &app,
        Method::GET,
        &format!(
            "{}?limit=1&cursor={cursor}",
            design_url(project, "/studies")
        ),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(page_two.status, StatusCode::OK, "{}", page_two.text);
    assert_eq!(page_two.body["items"].as_array().expect("items").len(), 1);
    assert_ne!(
        page_one.body["items"][0]["id"],
        page_two.body["items"][0]["id"]
    );
    let bad_query = send_json(
        &app,
        Method::GET,
        &format!("{}?bogus=1", design_url(project, "/studies")),
        member_session.read_headers(),
        None,
    )
    .await;
    bad_query.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let bad_cursor = send_json(
        &app,
        Method::GET,
        &format!("{}?cursor=not-a-cursor", design_url(project, "/studies")),
        member_session.read_headers(),
        None,
    )
    .await;
    bad_cursor.assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");

    // Audit/events/redaction across the whole project.
    assert_no_secret_anywhere(&app, project).await;
    let decision_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action IN \
         ('design.brief.approved', 'design.variant.approved')",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("decision audits");
    assert_eq!(decision_audit, 2);
    let decision_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'design.decision_recorded'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("decision events");
    assert_eq!(decision_events, 2);
    let variant_ready_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'design.variant_ready'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("variant ready events");
    assert_eq!(variant_ready_events, 2);
    let render_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'design.render.completed'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("render audit");
    assert_eq!(render_audit, 1);

    // Archived project: reads allowed, every mutation 409 conflict.
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(project)
        .execute(&app.pool)
        .await
        .expect("archive");
    let archived_get = send_json(
        &app,
        Method::GET,
        &study_url(project, study),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(archived_get.status, StatusCode::OK, "{}", archived_get.text);
    let archived_patch = update_brief(
        &app,
        &member_session,
        project,
        study,
        json!({"title": "Archived edit"}),
        None,
    )
    .await;
    archived_patch.assert_error(StatusCode::CONFLICT, "conflict");
    let archived_comment = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study, "/comments"),
        viewer_session.mutation_headers(),
        Some(&json!({"body": "archived comment"})),
    )
    .await;
    archived_comment.assert_error(StatusCode::CONFLICT, "conflict");
    let archived_handoff = send_json(
        &app,
        Method::POST,
        &handoff_url,
        member_session.mutation_headers(),
        Some(&handoff_body_value),
    )
    .await;
    archived_handoff.assert_error(StatusCode::CONFLICT, "conflict");
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn render_failure_retry_and_config_block_without_fake_variants() {
    let Some(db) =
        migrated_test_db_or_skip("render_failure_retry_and_config_block_without_fake_variants")
            .await
    else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (
        _owner,
        manager,
        _member,
        _viewer,
        _tester,
        _outsider,
        project,
        _project_b,
        _owner_session,
        _manager_session,
        member_session,
        viewer_session,
        _tester_session,
    ) = p406::seed_design_project(&app).await;
    let study_response = create_study(
        &app,
        &member_session,
        project,
        "Failure study",
        Some("Render failure handling."),
    )
    .await;
    assert_eq!(
        study_response.status,
        StatusCode::OK,
        "{}",
        study_response.text
    );
    let study = Uuid::parse_str(study_response.body["id"].as_str().expect("id")).expect("uuid");
    let render_key = format!("p406-failure-render-{}", Uuid::now_v7());
    let rendered = request_render(
        &app,
        member_session.mutation_headers(),
        project,
        study,
        &render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev"),
        Some(&render_key),
    )
    .await;
    assert_eq!(rendered.status, StatusCode::OK, "{}", rendered.text);
    let job_id = rendered.body["job"]["id"].as_str().expect("job").to_owned();
    let _job_uuid = Uuid::parse_str(&job_id).expect("uuid");
    let pat_write = create_pat(
        &app.pool,
        manager,
        &[project],
        &["design:write"],
        false,
        "p406-failure-pat-write",
    )
    .await;
    let agent_token = create_agent_token(
        &app.pool,
        manager,
        project,
        &[
            "worker:register",
            "worker:claim",
            "worker:lease",
            "worker:events",
            "worker:result",
        ],
    )
    .await;
    let worker_id = register_design_worker(&app, &agent_token).await;
    let command = claim_design_render(&app, &agent_token, worker_id).await;
    let failed = send_command_result(
        &app,
        &agent_token,
        worker_id,
        &command,
        "failed",
        None,
        Some(json!({
            "code": "sandbox_unavailable",
            "classification": "infrastructure",
            "retryable": true,
            "message": format!("Sandbox failed to start. {SECRET_SENTINEL}"),
            "details": {}
        })),
    )
    .await;
    assert_eq!(failed.status, StatusCode::OK, "{}", failed.text);
    assert_eq!(failed.body["status"], "failed");
    let job = send_json(
        &app,
        Method::GET,
        &design_url(project, &format!("/studies/{study}/renders/{job_id}")),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(job.status, StatusCode::OK, "{}", job.text);
    assert_eq!(job.body["state"], "failed");
    assert_eq!(job.body["failure_class"], "infrastructure");
    assert_eq!(job.body["failure_code"], "sandbox_unavailable");
    assert_eq!(job.body["retryable"], true);
    assert_eq!(job.body["infrastructure_attempts"], 1);
    assert_eq!(job.body["task_attempts"], 0);
    assert!(!job.text.contains(SECRET_SENTINEL));
    let study_after_failure = send_json(
        &app,
        Method::GET,
        &study_url(project, study),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(study_after_failure.body["state"], "brief_approved");
    assert_eq!(study_after_failure.body["status"], "brief_ready");
    let variants = send_json(
        &app,
        Method::GET,
        &study_child_url(project, study, "/variants"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(variants.body["items"].as_array().expect("items").len(), 0);
    let task_rows_for_study: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM tasks WHERE project_id = $1 AND kind = 'design_study'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("design study task rows");
    assert_eq!(task_rows_for_study, 0);
    let round_failed_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'design.round_failed'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("fail events");
    assert_eq!(round_failed_events, 1);
    assert_no_secret_anywhere(&app, project).await;

    // Viewer cannot retry; design:write PAT can retry the failed infrastructure job.
    let retry_url = study_child_url(project, study, &format!("/renders/{job_id}/retry"));
    let viewer_retry = send_json(
        &app,
        Method::POST,
        &retry_url,
        viewer_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    viewer_retry.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let retried = send_json(
        &app,
        Method::POST,
        &retry_url,
        pat_headers(&pat_write),
        Some(&json!({})),
    )
    .await;
    assert_eq!(retried.status, StatusCode::OK, "{}", retried.text);
    assert_eq!(retried.body["job"]["state"], "queued");
    assert_eq!(retried.body["job"]["id"], job_id);
    assert_ne!(
        retried.body["job"]["command_id"],
        rendered.body["job"]["command_id"]
    );
    assert_eq!(retried.body["study"]["state"], "rendering");
    let second_command = claim_design_render(&app, &agent_token, worker_id).await;
    assert_eq!(
        second_command["command_id"],
        retried.body["job"]["command_id"]
    );
    let config_failed = send_command_result(
        &app,
        &agent_token,
        worker_id,
        &second_command,
        "failed",
        None,
        Some(json!({
            "code": "config_invalid",
            "classification": "task",
            "retryable": false,
            "message": "Adapter profile config is invalid.",
            "details": {}
        })),
    )
    .await;
    assert_eq!(
        config_failed.status,
        StatusCode::OK,
        "{}",
        config_failed.text
    );
    let job_after_config = send_json(
        &app,
        Method::GET,
        &design_url(project, &format!("/studies/{study}/renders/{job_id}")),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(job_after_config.body["state"], "failed");
    assert_eq!(job_after_config.body["failure_class"], "configuration");
    assert_eq!(job_after_config.body["failure_code"], "config_invalid");
    assert_eq!(job_after_config.body["retryable"], false);
    assert_eq!(job_after_config.body["infrastructure_attempts"], 1);
    assert_eq!(job_after_config.body["task_attempts"], 1);
    let retry_blocked = send_json(
        &app,
        Method::POST,
        &retry_url,
        pat_headers(&pat_write),
        Some(&json!({})),
    )
    .await;
    retry_blocked.assert_error(StatusCode::CONFLICT, "conflict");
    let variants_after = send_json(
        &app,
        Method::GET,
        &study_child_url(project, study, "/variants"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        variants_after.body["items"]
            .as_array()
            .expect("items")
            .len(),
        0
    );

    // Expired render lease is recovered as an infrastructure failure by the worker claim seam;
    // no task attempt is consumed and no fake variant is persisted.
    let second_render = request_render(
        &app,
        member_session.mutation_headers(),
        project,
        study,
        &render_request(
            vec![sample_variant("tablet", "Tablet 820", 820, 1180)],
            "release-candidate",
        ),
        None,
    )
    .await;
    assert_eq!(
        second_render.status,
        StatusCode::OK,
        "{}",
        second_render.text
    );
    let lease_job_id = second_render.body["job"]["id"]
        .as_str()
        .expect("job")
        .to_owned();
    let leased_command = claim_design_render(&app, &agent_token, worker_id).await;
    let leased_command_id =
        Uuid::parse_str(leased_command["command_id"].as_str().expect("command")).expect("uuid");
    let lease = leased_command["lease_id"].as_str().unwrap();
    for _ in 0..2 {
        let response = send_json(
            &app, Method::POST, &format!("/api/v1/worker/leases/{lease}/heartbeat"),
            p406::worker_headers(&agent_token),
            Some(&json!({"worker_id": worker_id, "lease_token": leased_command["lease_token"], "extend_ms": 240_000})),
        ).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        let bounded: bool = sqlx::query_scalar(
            "SELECT lease_expires_at = updated_at + interval '120 seconds' FROM worker_commands WHERE id = $1",
        ).bind(leased_command_id).fetch_one(&app.pool).await.unwrap();
        assert!(bounded, "render renewals must use one sliding TTL");
    }
    sqlx::query(
        "UPDATE worker_commands SET lease_expires_at = now() + interval '90 minutes', \
         updated_at = now() - interval '3 minutes' WHERE id = $1",
    )
    .bind(leased_command_id)
    .execute(&app.pool)
    .await
    .expect("expire lease");
    let stale = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/leases/{lease}/heartbeat"),
        p406::worker_headers(&agent_token),
        Some(&json!({"worker_id": worker_id, "lease_token": leased_command["lease_token"], "extend_ms": 120_000})),
    )
    .await;
    assert_eq!(stale.status, StatusCode::CONFLICT, "{}", stale.text);
    assert_eq!(stale.body["error"]["code"], "lease_lost");
    support::db::assert_busy_expiry_deferred(
        &app.pool,leased_command_id,time::OffsetDateTime::now_utc(), &[
            "SELECT id FROM design_render_jobs WHERE command_id=$1 FOR UPDATE",
            "SELECT id FROM design_studies WHERE id=(SELECT study_id FROM design_render_jobs WHERE command_id=$1) FOR UPDATE",
        ]).await;
    let queue = atrium_server::queue::QueueService::new(app.pool.clone());
    queue
        .recover_expired(time::OffsetDateTime::now_utc())
        .await
        .expect("supervisor recovery");
    let recovered: String =
        sqlx::query_scalar("SELECT state FROM design_render_jobs WHERE id = $1")
            .bind(Uuid::parse_str(&lease_job_id).unwrap())
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(
        recovered, "failed",
        "a disconnected worker cannot drive its own recovery"
    );
    let no_command = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/claim",
        p406::worker_headers(&agent_token),
        Some(&json!({
            "worker_id": worker_id.to_string(),
            "available_slots": 1,
            "supported_kinds": ["design.render"],
            "wait_ms": 0
        })),
    )
    .await;
    assert_eq!(
        no_command.status,
        StatusCode::NO_CONTENT,
        "{}",
        no_command.text
    );
    let expired_job = send_json(
        &app,
        Method::GET,
        &design_url(project, &format!("/studies/{study}/renders/{lease_job_id}")),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(expired_job.status, StatusCode::OK, "{}", expired_job.text);
    assert_eq!(expired_job.body["state"], "failed");
    assert_eq!(expired_job.body["failure_class"], "infrastructure");
    assert_eq!(expired_job.body["failure_code"], "lease_expired");
    assert_eq!(expired_job.body["retryable"], true);
    assert_eq!(expired_job.body["infrastructure_attempts"], 1);
    assert_eq!(expired_job.body["task_attempts"], 0);
    let study_task_rows_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM tasks WHERE project_id = $1 AND kind = 'design_study'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("study task rows");
    assert_eq!(study_task_rows_after, 0);
    let variants_final = send_json(
        &app,
        Method::GET,
        &study_child_url(project, study, "/variants"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        variants_final.body["items"]
            .as_array()
            .expect("items")
            .len(),
        0
    );
    let _ = manager;
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn revision_round_supersedes_previous_variants_and_links_previous_round() {
    let Some(db) = migrated_test_db_or_skip(
        "revision_round_supersedes_previous_variants_and_links_previous_round",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (
        _owner,
        manager,
        _member,
        _viewer,
        _tester,
        _outsider,
        project,
        _project_b,
        _owner_session,
        _manager_session,
        member_session,
        _viewer_session,
        _tester_session,
    ) = p406::seed_design_project(&app).await;
    let created = create_study(
        &app,
        &member_session,
        project,
        "Revision study",
        Some("Initial brief."),
    )
    .await;
    let study = Uuid::parse_str(created.body["id"].as_str().expect("study")).expect("uuid");
    let rounds_before = send_json(
        &app,
        Method::GET,
        &study_child_url(project, study, "/rounds"),
        member_session.read_headers(),
        None,
    )
    .await;
    let first_round_id = rounds_before.body["items"][0]["id"]
        .as_str()
        .expect("round id")
        .to_owned();
    // Request revision from BriefApproved creates next linked round and supersedes previous.
    let revision = decide(
        &app,
        member_session.mutation_headers(),
        project,
        study,
        &CreateDesignDecisionRequest {
            expected_variant_revision: None,
            decision: DesignDecisionKind::RequestRevision,
            variant_id: None,
            feedback: Some("Increase spacing and contrast.".to_owned()),
            expected_revision: None,
        },
    )
    .await;
    assert_eq!(revision.status, StatusCode::OK, "{}", revision.text);
    assert_eq!(revision.body["study"]["state"], "revision_requested");
    assert_eq!(revision.body["study"]["status"], "brief_ready");
    let new_round_id = revision.body["study"]["active_round_id"]
        .as_str()
        .expect("active round")
        .to_owned();
    assert_ne!(new_round_id, first_round_id);
    let rounds_after = send_json(
        &app,
        Method::GET,
        &study_child_url(project, study, "/rounds"),
        member_session.read_headers(),
        None,
    )
    .await;
    let rounds = rounds_after.body["items"].as_array().expect("rounds");
    assert_eq!(rounds.len(), 2);
    assert_eq!(rounds[0]["id"], first_round_id);
    assert_eq!(rounds[0]["state"], "superseded");
    assert_eq!(rounds[1]["id"], new_round_id);
    assert_eq!(rounds[1]["round_number"], 2);
    assert_eq!(rounds[1]["previous_round_id"], first_round_id);
    assert_eq!(rounds[1]["state"], "brief_ready");
    // Render from the new round works and links job to new round.
    let rendered = request_render(
        &app,
        member_session.mutation_headers(),
        project,
        study,
        &render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev"),
        None,
    )
    .await;
    assert_eq!(rendered.status, StatusCode::OK, "{}", rendered.text);
    assert_eq!(rendered.body["job"]["round_id"], new_round_id);
    assert_eq!(rendered.body["study"]["state"], "rendering");
    let _ = manager;

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn handoff_records_pending_rebuild_when_approved_artifact_is_missing() {
    let Some(db) = migrated_test_db_or_skip(
        "handoff_records_pending_rebuild_when_approved_artifact_is_missing",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (
        _owner,
        manager,
        _member,
        _viewer,
        _tester,
        _outsider,
        project,
        _project_b,
        _owner_session,
        _manager_session,
        member_session,
        _viewer_session,
        _tester_session,
    ) = p406::seed_design_project(&app).await;
    let created = create_study(
        &app,
        &member_session,
        project,
        "Missing artifact study",
        Some("Handoff pending rebuild."),
    )
    .await;
    let study = Uuid::parse_str(created.body["id"].as_str().expect("study")).expect("uuid");
    let token = create_agent_token(
        &app.pool,
        manager,
        project,
        &[
            "worker:register",
            "worker:claim",
            "worker:lease",
            "worker:events",
            "worker:result",
        ],
    )
    .await;
    let (worker_id, command, _job, result) =
        render_two_variant_fixture(&app, &member_session, &token, project, study).await;
    let completed = send_command_result(
        &app,
        &token,
        worker_id,
        &command,
        "succeeded",
        Some(result),
        None,
    )
    .await;
    assert_eq!(completed.status, StatusCode::OK, "{}", completed.text);
    let variants = send_json(
        &app,
        Method::GET,
        &study_child_url(project, study, "/variants"),
        member_session.read_headers(),
        None,
    )
    .await;
    let desktop = variants.body["items"]
        .as_array()
        .expect("variants")
        .iter()
        .find(|variant| variant["variant_key"] == "desktop")
        .expect("desktop")
        .clone();
    let preview_id = Uuid::parse_str(desktop["preview_artifact_id"].as_str().expect("preview id"))
        .expect("uuid");
    // Soft-delete the approved preview artifact before approval so the automatic handoff records
    // pending_rebuild (P4-07 missing-artifact situation).
    sqlx::query("UPDATE artifacts SET deleted_at = now() WHERE id = $1")
        .bind(preview_id)
        .execute(&app.pool)
        .await
        .expect("soft delete artifact");
    let approved = decide(
        &app,
        member_session.mutation_headers(),
        project,
        study,
        &CreateDesignDecisionRequest {
            expected_variant_revision: None,
            decision: DesignDecisionKind::ApproveVariant,
            variant_id: Some(
                atrium_contracts::ids::DesignVariantId::parse(
                    desktop["id"].as_str().expect("variant id"),
                )
                .expect("id"),
            ),
            feedback: None,
            expected_revision: None,
        },
    )
    .await;
    assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);
    let handoff = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study, "/decision-handoff"),
        member_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(handoff.status, StatusCode::OK, "{}", handoff.text);
    assert_eq!(handoff.body["replayed"], true);
    assert_eq!(handoff.body["handoff"]["pending_rebuild"], true);
    assert!(
        handoff.body["implementation_task"]["acceptance_criteria"]
            .as_str()
            .expect("acceptance")
            .contains("pending_rebuild")
    );
    let references = handoff.body["handoff"]["references"]
        .as_array()
        .expect("refs");
    assert!(
        references
            .iter()
            .all(|reference| reference["artifact_id"] != preview_id.to_string()),
        "deleted preview must not be linked as a live reference"
    );
    assert!(
        references
            .iter()
            .any(|reference| reference["role"] == "screenshot"),
        "available screenshot reference should still be linked"
    );
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn concurrent_variant_approvals_single_winner() {
    let Some(db) = migrated_test_db_or_skip("concurrent_variant_approvals_single_winner").await
    else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (
        _owner,
        manager,
        _member,
        _viewer,
        _tester,
        _outsider,
        project,
        _project_b,
        _owner_session,
        _manager_session,
        member_session,
        _viewer_session,
        _tester_session,
    ) = p406::seed_design_project(&app).await;
    let created = create_study(
        &app,
        &member_session,
        project,
        "Concurrent study",
        Some("Concurrent decision brief."),
    )
    .await;
    let study = Uuid::parse_str(created.body["id"].as_str().expect("study")).expect("uuid");
    let token = create_agent_token(
        &app.pool,
        manager,
        project,
        &[
            "worker:register",
            "worker:claim",
            "worker:lease",
            "worker:events",
            "worker:result",
        ],
    )
    .await;
    let (worker_id, command, _job, result) =
        render_two_variant_fixture(&app, &member_session, &token, project, study).await;
    let outcome = send_command_result(
        &app,
        &token,
        worker_id,
        &command,
        "succeeded",
        Some(result),
        None,
    )
    .await;
    assert_eq!(outcome.status, StatusCode::OK, "{}", outcome.text);
    let variants = send_json(
        &app,
        Method::GET,
        &study_child_url(project, study, "/variants"),
        member_session.read_headers(),
        None,
    )
    .await;
    let items = variants.body["items"].as_array().expect("variants").clone();
    let desktop_id = items
        .iter()
        .find(|variant| variant["variant_key"] == "desktop")
        .expect("desktop")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let mobile_id = items
        .iter()
        .find(|variant| variant["variant_key"] == "mobile")
        .expect("mobile")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let first_request = CreateDesignDecisionRequest {
        expected_variant_revision: None,
        decision: DesignDecisionKind::ApproveVariant,
        variant_id: Some(atrium_contracts::ids::DesignVariantId::parse(&desktop_id).expect("id")),
        feedback: None,
        expected_revision: None,
    };
    let second_request = CreateDesignDecisionRequest {
        expected_variant_revision: None,
        decision: DesignDecisionKind::ApproveVariant,
        variant_id: Some(atrium_contracts::ids::DesignVariantId::parse(&mobile_id).expect("id")),
        feedback: None,
        expected_revision: None,
    };
    let (left, right) = tokio::join!(
        decide(
            &app,
            member_session.mutation_headers(),
            project,
            study,
            &first_request
        ),
        decide(
            &app,
            member_session.mutation_headers(),
            project,
            study,
            &second_request
        )
    );
    let statuses = [left.status, right.status];
    assert!(
        statuses.contains(&StatusCode::OK) && statuses.contains(&StatusCode::CONFLICT),
        "expected one winner and one conflict, got {statuses:?}: {} / {}",
        left.text,
        right.text
    );
    let decisions: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM design_decisions WHERE study_id = $1 AND decision = 'approve_variant'",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .expect("decisions");
    assert_eq!(decisions, 1);
    let task_attempts = sqlx::query_scalar::<_, i32>(
        "SELECT COALESCE(sum(attempts_used), 0)::int FROM tasks WHERE design_study_id = $1",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .expect("attempts");
    assert_eq!(task_attempts, 0);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn render_result_with_cross_project_artifact_is_rejected_without_fake_variants() {
    reject_unavailable_render_upload("render_other_project").await;
}

#[tokio::test]
async fn render_cannot_substitute_an_unrelated_upload_in_the_same_project() {
    reject_unavailable_render_upload("render_other_upload").await;
}

#[tokio::test]
async fn render_rejects_an_expired_command_upload() {
    reject_unavailable_render_upload("render_expired").await;
}

#[tokio::test]
async fn upload_expiring_during_variant_publication_does_not_create_a_preview() {
    reject_unavailable_render_upload("render_expires_while_publishing").await;
}

#[tokio::test]
async fn upload_removed_during_variant_publication_does_not_create_a_preview() {
    reject_unavailable_render_upload("render_lost_while_publishing").await;
}

#[tokio::test]
async fn render_rejects_same_length_corruption_before_ingesting_variants() {
    reject_unavailable_render_upload("render_corrupt").await;
}

#[tokio::test]
async fn render_cannot_relabel_an_unrelated_command_or_artifact_kind() {
    reject_unavailable_render_upload("render_other_command").await;
    reject_unavailable_render_upload("render_wrong_kind").await;
}

async fn reject_unavailable_render_upload(case: &str) {
    let Some(db) = migrated_test_db_or_skip(case).await else {
        return;
    };
    let clock = std::sync::Arc::new(atrium_server::auth::ManualClock::new(
        time::OffsetDateTime::now_utc(),
    ));
    let app = TestApp::with_clock(&db, 1024 * 1024, clock.clone());
    let (
        _owner,
        manager,
        _member,
        _viewer,
        _tester,
        _outsider,
        project,
        project_b,
        _owner_session,
        _manager_session,
        member_session,
        _viewer_session,
        _tester_session,
    ) = p406::seed_design_project(&app).await;
    let outsider_session = login(&app, "p406-outsider@example.test").await;
    // The matching bytes may be in a different project, a user upload, or an
    // unavailable upload from the right worker and command.
    let foreign_bytes = b"<!doctype html><html><body><h1>Other project only</h1></body></html>";
    let (uploader, target) = if case == "render_other_project" {
        (&outsider_session, project_b)
    } else {
        (&member_session, project)
    };
    let foreign_artifact = upload_project_artifact(
        &app,
        uploader,
        target,
        "foreign.html",
        "preview_html",
        foreign_bytes,
    )
    .await;
    let created = create_study(
        &app,
        &member_session,
        project,
        "Cross-project artifact study",
        Some("Project isolation for render artifacts."),
    )
    .await;
    let study = Uuid::parse_str(created.body["id"].as_str().expect("study")).expect("uuid");
    let rendered = request_render(
        &app,
        member_session.mutation_headers(),
        project,
        study,
        &render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev"),
        None,
    )
    .await;
    assert_eq!(rendered.status, StatusCode::OK, "{}", rendered.text);
    let job_id = rendered.body["job"]["id"].as_str().expect("job").to_owned();
    let request_id = rendered.body["job"]["request_id"]
        .as_str()
        .expect("request")
        .to_owned();
    let token = create_agent_token(
        &app.pool,
        manager,
        project,
        &[
            "worker:register",
            "worker:claim",
            "worker:lease",
            "worker:events",
            "worker:result",
        ],
    )
    .await;
    let worker_id = register_design_worker(&app, &token).await;
    let command = claim_design_render(&app, &token, worker_id).await;
    let mut expiring = None;
    if matches!(
        case,
        "render_expired"
            | "render_corrupt"
            | "render_other_command"
            | "render_wrong_kind"
            | "render_expires_while_publishing"
            | "render_lost_while_publishing"
    ) {
        let kind = if case == "render_wrong_kind" {
            "asset"
        } else {
            "preview_html"
        };
        let own =
            worker_upload_artifact(&app, &token, &command, "own.html", kind, foreign_bytes).await;
        let id = Uuid::parse_str(own.body["id"].as_str().unwrap()).unwrap();
        if matches!(
            case,
            "render_expires_while_publishing" | "render_lost_while_publishing"
        ) {
            expiring = Some(id);
        } else if case == "render_expired" {
            sqlx::query("UPDATE artifacts SET retention_until=$2 WHERE id=$1")
                .bind(id)
                .bind(clock.current() - time::Duration::seconds(1))
                .execute(&app.pool)
                .await
                .unwrap();
        } else if case == "render_other_command" {
            sqlx::query("UPDATE artifacts SET worker_command_id=NULL WHERE id=$1")
                .bind(id)
                .execute(&app.pool)
                .await
                .unwrap();
        } else if case == "render_corrupt" {
            let key: String = sqlx::query_scalar("SELECT storage_key FROM artifacts WHERE id=$1")
                .bind(id)
                .fetch_one(&app.pool)
                .await
                .unwrap();
            std::fs::write(app.artifact_root.join(key), vec![0; foreign_bytes.len()]).unwrap();
        }
    }
    let manifest_variants = vec![manifest_variant(
        "desktop",
        "Desktop 1440",
        1440,
        900,
        "variants/desktop/index.html",
        None,
        &["variants/desktop/index.html"],
    )];
    let manifest_artifacts = vec![manifest_artifact(
        "variants/desktop/index.html",
        "preview_html",
        foreign_artifact["mime"].as_str().expect("mime"),
        foreign_artifact["sha256"].as_str().expect("sha"),
        usize::try_from(foreign_artifact["size_bytes"].as_u64().expect("size")).expect("size"),
        Some("desktop"),
    )];
    let result = design_render_result(&request_id, "dev", manifest_variants, manifest_artifacts);
    let pending = send_command_result(
        &app,
        &token,
        worker_id,
        &command,
        "succeeded",
        Some(result.clone()),
        None,
    );
    let response = if case == "render_lost_while_publishing" {
        support::db::during_write(&app.pool, "design_variants", pending, async {
            let _lost = app.lose_blob(expiring.unwrap()).await;
        })
        .await
    } else if let Some(id) = expiring {
        support::db::expire_during_write(&app.pool, &clock, id, "design_variants", pending).await
    } else {
        pending.await
    };
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let replay = send_command_result(
        &app,
        &token,
        worker_id,
        &command,
        "succeeded",
        Some(result),
        None,
    )
    .await;
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    let outcome: (String, String) =
        sqlx::query_as("SELECT status,result->>'status' FROM worker_commands WHERE id=$1")
            .bind(serde_json::from_value::<Uuid>(command["command_id"].clone()).unwrap())
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(outcome, ("failed".into(), "succeeded".into()));
    let job = send_json(
        &app,
        Method::GET,
        &design_url(project, &format!("/studies/{study}/renders/{job_id}")),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(job.status, StatusCode::OK, "{}", job.text);
    assert_eq!(job.body["state"], "failed");
    assert_eq!(job.body["failure_class"], "infrastructure");
    assert_eq!(job.body["failure_code"], "artifact_io_failed");
    assert_eq!(job.body["retryable"], true);
    assert_eq!(job.body["infrastructure_attempts"], 1);
    assert!(
        !job.text
            .contains(foreign_artifact["id"].as_str().expect("id"))
    );
    let variants = send_json(
        &app,
        Method::GET,
        &study_child_url(project, study, "/variants"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(variants.body["items"].as_array().expect("items").len(), 0);
    let study_after = send_json(
        &app,
        Method::GET,
        &study_url(project, study),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(study_after.body["state"], "brief_approved");
    let task_attempts: i32 = sqlx::query_scalar(
        "SELECT COALESCE(sum(attempts_used), 0)::int FROM tasks WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("attempts");
    assert_eq!(task_attempts, 0);
    db.cleanup().await.expect("cleanup");
}

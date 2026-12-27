//! P9-10 cross-cutting Design Studio regression tests (real PostgreSQL + fake worker):
//! Capture-to-handoff full user-visible path, authoritative activity rail projection with live SSE
//! updates, no board/backlog task until human approval, linked implementation task queued without
//! any merge command, infrastructure failure/retry without consuming task attempts, project
//! isolation and secret redaction regressions across capture, study, generation and handoff.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::too_many_arguments,
    clippy::assert_is_empty,
    clippy::format_push_string
)]

#[path = "p2_07_support/mod.rs"]
mod p2_07_support;
#[path = "p5_02_support/mod.rs"]
mod p5_support;
mod support;

use std::fmt::Write as _;
use std::time::Duration;

use atrium_contracts::design::{CreateDesignDecisionRequest, DesignDecisionKind};
use atrium_contracts::events::SseFrame;
use atrium_contracts::scopes::Scope;
use atrium_server::supervisor::SupervisorService;
use atrium_server::tokens::{NewAgentToken, TokenRepository, generate_token};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use base64::Engine as _;
use serde_json::{Value, json};
use sqlx::Row;
use time::OffsetDateTime;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use uuid::Uuid;

use p2_07_support::{
    Session, TestApp, bearer_headers, create_pat, file_part, multipart_request_body, send,
    send_json, text_part,
};
use support::db::migrated_test_db_or_skip;

const SECRET_SENTINEL: &str = "atr_pat_TEST_p910_design_e2e_secret_0123456789abcdef";

fn design_url(project: Uuid, suffix: &str) -> String {
    format!("/api/v1/projects/{project}/design{suffix}")
}

fn study_url(project: Uuid, study: Uuid) -> String {
    design_url(project, &format!("/studies/{study}"))
}

fn study_child_url(project: Uuid, study: Uuid, suffix: &str) -> String {
    design_url(project, &format!("/studies/{study}{suffix}"))
}

fn wire_ts_now() -> String {
    let millis = OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000;
    let millis = i64::try_from(millis).expect("millis");
    atrium_contracts::time::Timestamp::from_unix_millis(millis)
        .expect("timestamp")
        .to_string()
}

async fn seed_design_project(
    app: &TestApp,
) -> (
    Uuid,
    Uuid,
    Uuid,
    Uuid,
    Uuid,
    Uuid,
    Uuid,
    Uuid,
    Session,
    Session,
    Session,
    Session,
    Session,
) {
    let owner = p2_07_support::seed_account(&app.pool, "p910-owner@example.test", "owner").await;
    let manager =
        p2_07_support::seed_account(&app.pool, "p910-manager@example.test", "member").await;
    let member = p2_07_support::seed_account(&app.pool, "p910-member@example.test", "member").await;
    let viewer = p2_07_support::seed_account(&app.pool, "p910-viewer@example.test", "member").await;
    let tester = p2_07_support::seed_account(&app.pool, "p910-tester@example.test", "member").await;
    let outsider =
        p2_07_support::seed_account(&app.pool, "p910-outsider@example.test", "member").await;
    let project = p2_07_support::seed_project(&app.pool, "p910-design-a", manager).await;
    let project_b = p2_07_support::seed_project(&app.pool, "p910-design-b", outsider).await;
    p2_07_support::add_membership(&app.pool, project, manager, "manager", manager).await;
    p2_07_support::add_membership(&app.pool, project, member, "member", manager).await;
    p2_07_support::add_membership(&app.pool, project, viewer, "viewer", manager).await;
    p2_07_support::add_membership(&app.pool, project, tester, "tester", manager).await;
    p2_07_support::add_membership(&app.pool, project_b, outsider, "manager", outsider).await;
    let owner_session = p2_07_support::login(app, "p910-owner@example.test").await;
    let manager_session = p2_07_support::login(app, "p910-manager@example.test").await;
    let member_session = p2_07_support::login(app, "p910-member@example.test").await;
    let viewer_session = p2_07_support::login(app, "p910-viewer@example.test").await;
    let tester_session = p2_07_support::login(app, "p910-tester@example.test").await;
    (
        owner,
        manager,
        member,
        viewer,
        tester,
        outsider,
        project,
        project_b,
        owner_session,
        manager_session,
        member_session,
        viewer_session,
        tester_session,
    )
}

async fn create_study(
    app: &TestApp,
    session: &Session,
    project: Uuid,
    title: &str,
    brief: &str,
) -> p2_07_support::TestResponse {
    send_json(
        app,
        Method::POST,
        &design_url(project, "/studies"),
        session.mutation_headers(),
        Some(&json!({"title": title, "brief": brief})),
    )
    .await
}

fn keyed(mut headers: HeaderMap, key: &str) -> HeaderMap {
    headers.insert("idempotency-key", HeaderValue::from_str(key).unwrap());
    headers
}

#[tokio::test]
async fn study_creation_retries_create_one_study_round_job_and_audit_per_actor() {
    let Some(db) = migrated_test_db_or_skip("studio_create_replay").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, _, _, _, _, _, project, other, owner, manager, _, _, _) =
        seed_design_project(&app).await;
    let url = design_url(project, "/studies");
    let key = "x".repeat(300);
    let body = json!({"title":"Checkout", "brief":"A compact order summary."});
    let headers = || keyed(manager.mutation_headers(), &key);
    let (a, b) = tokio::join!(
        send_json(&app, Method::POST, &url, headers(), Some(&body)),
        send_json(&app, Method::POST, &url, headers(), Some(&body))
    );
    for response in [&a, &b] {
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }
    assert_eq!(a.body["id"], b.body["id"]);
    assert_eq!(a.body["generation_job_id"], b.body["generation_job_id"]);
    assert!(a.body["generation_job_id"].is_string());
    assert_eq!(a.headers["etag"], b.headers["etag"]);
    assert_eq!(
        [&a, &b]
            .iter()
            .filter(|r| r
                .headers
                .get("x-atrium-idempotent-replay")
                .is_some_and(|v| v == "true"))
            .count(),
        1
    );
    let changed = send_json(
        &app,
        Method::POST,
        &url,
        headers(),
        Some(&json!({"title":"Checkout","brief":"New brief"})),
    )
    .await;
    changed.assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    for invalid in ["   ".to_owned(), "x".repeat(301)] {
        let response = send_json(
            &app,
            Method::POST,
            &url,
            keyed(manager.mutation_headers(), &invalid),
            Some(&body),
        )
        .await;
        assert!(response.status.is_client_error(), "{}", response.text);
    }
    let forbidden = send_json(
        &app,
        Method::POST,
        &design_url(other, "/studies"),
        headers(),
        Some(&body),
    )
    .await;
    assert!(matches!(
        forbidden.status,
        StatusCode::NOT_FOUND | StatusCode::FORBIDDEN
    ));
    let counts:(i64,i64,i64,i64,i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM design_studies WHERE project_id=$1),
         (SELECT count(*) FROM design_rounds r JOIN design_studies s ON s.id=r.study_id WHERE s.project_id=$1),
         (SELECT count(*) FROM design_generation_jobs WHERE project_id=$1),
         (SELECT count(*) FROM audit_events WHERE project_id=$1 AND action='design.study.created'),
         (SELECT count(*) FROM audit_events WHERE project_id=$1 AND action='design.generate.requested')"
    ).bind(project).fetch_one(&app.pool).await.unwrap();
    assert_eq!(counts, (1, 1, 1, 1, 1));
    let independent = send_json(
        &app,
        Method::POST,
        &url,
        keyed(owner.mutation_headers(), &key),
        Some(&body),
    )
    .await;
    assert_eq!(independent.status, StatusCode::OK, "{}", independent.text);
    assert_ne!(independent.body["id"], a.body["id"]);
    let distinct = send_json(
        &app,
        Method::POST,
        &url,
        keyed(manager.mutation_headers(), "another-key"),
        Some(&body),
    )
    .await;
    assert_eq!(distinct.status, StatusCode::OK, "{}", distinct.text);
    assert_ne!(distinct.body["id"], a.body["id"]);
}

#[tokio::test]
async fn study_creation_replay_protects_later_edits_and_expires_without_caching_the_brief() {
    let Some(db) = migrated_test_db_or_skip("studio_replay_edit").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager_id, _, _, _, _, project, _, owner, manager, _, _, _) =
        seed_design_project(&app).await;
    let url = design_url(project, "/studies");
    let key = "recover-a-study";
    let body = json!({"title":"Checkout", "brief":"A compact order summary."});
    let token = create_pat(
        &app.pool,
        manager_id,
        &[project],
        &["design:write"],
        false,
        "studio-write",
    )
    .await;
    let headers = || keyed(bearer_headers(&token), key);
    let first = send_json(&app, Method::POST, &url, headers(), Some(&body)).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let id = first.body["id"].as_str().unwrap();
    let edit = send_json(
        &app,
        Method::PATCH,
        &format!("{url}/{id}"),
        owner.mutation_headers(),
        Some(&json!({"expected_revision":first.body["revision"],"brief":"Updated by the owner."})),
    )
    .await;
    assert_eq!(edit.status, StatusCode::OK, "{}", edit.text);
    let denied = send_json(&app, Method::POST, &url, headers(), Some(&body)).await;
    denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    assert!(!denied.text.contains("Updated by the owner."));
    let replay = send_json(
        &app,
        Method::POST,
        &url,
        keyed(manager.mutation_headers(), key),
        Some(&body),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body, edit.body);
    assert_eq!(replay.headers["etag"], edit.headers["etag"]);
    assert_eq!(replay.headers["x-atrium-idempotent-replay"], "true");
    let cached: (String, Value) = sqlx::query_as(
        "UPDATE visual_idempotency_keys SET created_at=now()-interval '25 hours'
         WHERE route=$1 AND actor_key=$2 RETURNING idempotency_key,response_body",
    )
    .bind(&url)
    .bind(format!("account:{manager_id}"))
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_ne!(cached.0, key);
    assert_eq!(
        cached.1,
        json!({"study_id":id, "revision":first.body["revision"]})
    );
    let fresh = send_json(&app, Method::POST, &url, headers(), Some(&body)).await;
    assert_eq!(fresh.status, StatusCode::OK, "{}", fresh.text);
    assert_ne!(fresh.body["id"], id);
    assert!(!fresh.headers.contains_key("x-atrium-idempotent-replay"));
}

async fn decide(
    app: &TestApp,
    headers: HeaderMap,
    project: Uuid,
    study: Uuid,
    request: &CreateDesignDecisionRequest,
) -> p2_07_support::TestResponse {
    send_json(
        app,
        Method::POST,
        &study_child_url(project, study, "/decisions"),
        headers,
        Some(&serde_json::to_value(request).expect("decision request")),
    )
    .await
}

async fn create_agent_token(
    app: &TestApp,
    created_by: Uuid,
    project: Uuid,
    scopes: &[&str],
) -> String {
    let generated = generate_token(atrium_server::tokens::TokenKind::Agent).expect("agent token");
    let token = NewAgentToken {
        team_ids: Vec::new(),
        id: Uuid::now_v7(),
        name: "P910 Design Generation Worker Token".to_owned(),
        token_hash: generated.token_hash.clone(),
        token_prefix: generated.token_prefix.clone(),
        scopes: scopes
            .iter()
            .map(|scope| Scope::parse(scope).expect("scope"))
            .collect(),
        expires_at: None,
        project_ids: vec![project],
        created_by,
        created_at: OffsetDateTime::now_utc(),
    };
    TokenRepository::new(app.pool.clone())
        .create_agent_token(&token)
        .await
        .expect("create agent token");
    generated.token
}

fn worker_headers(token: &str) -> HeaderMap {
    let mut headers = bearer_headers(token);
    headers.insert(
        header::HeaderName::from_static("x-atrium-protocol"),
        HeaderValue::from_static("1"),
    );
    headers
}

async fn register_generation_worker(app: &TestApp, token: &str) -> Uuid {
    let body = json!({
        "protocol_version": 1,
        "name": "p910-generation-worker",
        "version": "0.1.0",
        "build_commit": "abc1234",
        "os": "linux",
        "arch": "x86_64",
        "capabilities": {
            "command_kinds": ["design.generate"],
            "sandboxes": ["process"],
            "toolchains": [],
            "renderers": [{
                "name": "static-html",
                "adapter_version": "0.1.0",
                "protocol_versions": [1]
            }],
            "opencode": {"version": "0.15.2"}
        },
        "capacity": {"slots": 1, "labels": ["test"]}
    });
    let response = send_json(
        app,
        Method::POST,
        "/api/v1/worker/register",
        worker_headers(token),
        Some(&body),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    Uuid::parse_str(response.body["worker_id"].as_str().expect("worker_id")).expect("uuid")
}

async fn claim_generation(app: &TestApp, token: &str, worker_id: Uuid) -> Value {
    let body = json!({
        "worker_id": worker_id.to_string(),
        "available_slots": 1,
        "supported_kinds": ["design.generate"],
        "wait_ms": 0
    });
    let response = send_json(
        app,
        Method::POST,
        "/api/v1/worker/claim",
        worker_headers(token),
        Some(&body),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response.body["command"].clone()
}

async fn tick(app: &TestApp) {
    SupervisorService::new(app.pool.clone())
        .with_artifact_store(app.state.artifact_store())
        .tick(OffsetDateTime::now_utc())
        .await
        .expect("supervisor tick");
}

async fn worker_upload_artifact(
    app: &TestApp,
    token: &str,
    command_id: &str,
    lease_id: &str,
    lease_token: &str,
    filename: &str,
    kind: &str,
    data: &[u8],
) -> Value {
    let parts = vec![
        file_part(
            "file",
            Some(filename),
            Some("application/octet-stream"),
            data,
        ),
        text_part("kind", kind),
        text_part("command_id", command_id),
        text_part("lease_id", lease_id),
        text_part("lease_token", lease_token),
    ];
    let (content_type, body) = multipart_request_body(&parts);
    let mut headers = bearer_headers(token);
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&content_type).expect("content type"),
    );
    let response = send(
        app,
        Method::POST,
        "/api/v1/worker/artifacts",
        headers,
        Some(body),
    )
    .await;
    assert_eq!(
        response.status,
        StatusCode::CREATED,
        "worker artifact upload failed: {}",
        response.text
    );
    response.body
}

async fn upload_variant_previews(app: &TestApp, token: &str, command: &Value) -> Vec<Value> {
    let command_id = command["command_id"].as_str().expect("command_id");
    let lease_id = command["lease_id"].as_str().expect("lease_id");
    let lease_token = command["lease_token"].as_str().expect("lease_token");
    let variants = command["payload"]["variants"]
        .as_array()
        .expect("variants")
        .clone();
    let mut uploads = Vec::new();
    for variant in &variants {
        let id = variant["id"].as_str().expect("id");
        let html = format!(
            "<!doctype html><html><body><h1>{id} capture-driven concept</h1><script>alert('bad')</script></body></html>"
        );
        let upload = worker_upload_artifact(
            app,
            token,
            command_id,
            lease_id,
            lease_token,
            &format!("{id}.html"),
            "preview_html",
            html.as_bytes(),
        )
        .await;
        uploads.push(upload);
    }
    uploads
}

fn manifest_result(
    command: &Value,
    uploads: &[Value],
    source_commit: &str,
    isolated_ref: &str,
    isolated_commit: &str,
) -> Value {
    let request_id = command["payload"]["request_id"]
        .as_str()
        .expect("request_id");
    let variants = command["payload"]["variants"]
        .as_array()
        .expect("variants")
        .clone();
    let mut manifest_variants = Vec::new();
    let mut manifest_artifacts = Vec::new();
    let mut result_artifacts = Vec::new();
    for (index, variant) in variants.iter().enumerate() {
        let id = variant["id"].as_str().expect("variant id");
        let path = format!("variants/{id}/index.html");
        let upload = &uploads[index];
        let sha = upload["sha256"].as_str().expect("sha");
        let mime = upload["mime"].as_str().expect("mime");
        let size = upload["size_bytes"].as_u64().expect("size");
        manifest_variants.push(json!({
            "id": id,
            "name": variant["name"],
            "viewport": variant["viewport"],
            "route": variant["route"],
            "preview_path": path,
            "artifact_paths": [path],
            "warnings": []
        }));
        manifest_artifacts.push(json!({
            "path": path,
            "kind": "preview_html",
            "mime": mime,
            "sha256": sha,
            "size_bytes": size,
            "variant_id": id
        }));
        result_artifacts.push(json!({
            "kind": "preview_html",
            "path": path,
            "sha256": sha,
            "size_bytes": size,
            "mime": mime
        }));
    }
    json!({
        "manifest": {
            "manifest_version": 1,
            "request_id": request_id,
            "adapter": {"name": "static-html", "version": "0.1.0", "protocol_version": 1},
            "source_commit": source_commit,
            "generated_at": wire_ts_now(),
            "variants": manifest_variants,
            "artifacts": manifest_artifacts,
            "warnings": [],
            "metadata": {
                "generator": format!("opencode {SECRET_SENTINEL}"),
                "isolated_ref": isolated_ref,
                "source_ref": "dev"
            }
        },
        "artifacts": result_artifacts,
        "adapter_versions": [{
            "name": "static-html",
            "adapter_version": "0.1.0",
            "protocol_version": 1
        }],
        "warnings": [],
        "source_ref": "dev",
        "source_commit": source_commit,
        "isolated_ref": isolated_ref,
        "isolated_commit": isolated_commit,
        "generation_metadata": {
            "opencode_summary": format!("Generated concepts {SECRET_SENTINEL}."),
            "input_tokens": 120,
            "output_tokens": 45,
            "cost_micros": 12500
        }
    })
}

async fn complete_generation_success(
    app: &TestApp,
    token: &str,
    worker_id: Uuid,
    command: &Value,
) -> (String, String) {
    let command_id = command["command_id"]
        .as_str()
        .expect("command_id")
        .to_owned();
    let lease_id = command["lease_id"].as_str().expect("lease_id").to_owned();
    let lease_token = command["lease_token"]
        .as_str()
        .expect("lease_token")
        .to_owned();
    let uploads = upload_variant_previews(app, token, command).await;
    let job_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM design_generation_jobs WHERE study_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(
        command["payload"]["study_id"]
            .as_str()
            .expect("study_id")
            .parse::<Uuid>()
            .expect("study uuid"),
    )
    .fetch_one(&app.pool)
    .await
    .expect("generation job id");
    let isolated_ref = format!("atrium/task-design-{job_id}");
    let isolated_commit = "1234567890abcdef1234567890abcdef12345678";
    let source_commit = "abcdef1234567890abcdef1234567890abcdef12";
    let result = manifest_result(
        command,
        &uploads,
        source_commit,
        &isolated_ref,
        isolated_commit,
    );
    let result_body = json!({
        "worker_id": worker_id.to_string(),
        "lease_id": lease_id,
        "lease_token": lease_token,
        "idempotency_key": format!("result:{command_id}:1"),
        "status": "succeeded",
        "started_at": command["issued_at"],
        "finished_at": wire_ts_now(),
        "result": result,
        "artifacts": []
    });
    let response = send_json(
        app,
        Method::POST,
        &format!("/api/v1/worker/commands/{command_id}/result"),
        worker_headers(token),
        Some(&result_body),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    (isolated_ref, isolated_commit.to_owned())
}

async fn activity_for(app: &TestApp, session: &Session, project: Uuid) -> Value {
    let response = send_json(
        app,
        Method::GET,
        &design_url(project, "/activity"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response.body
}

fn study_activity(activity: &Value, study: Uuid) -> &Value {
    activity["studies"]
        .as_array()
        .expect("activity studies")
        .iter()
        .find(|entry| entry["study_id"] == study.to_string())
        .expect("activity study entry")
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
    let studies: Vec<(String, String)> = sqlx::query_as(
        "SELECT title, COALESCE(brief, '') FROM design_studies WHERE project_id = $1",
    )
    .bind(project)
    .fetch_all(&app.pool)
    .await
    .expect("studies");
    for (title, brief) in studies {
        assert!(
            !title.contains(SECRET_SENTINEL) && !brief.contains(SECRET_SENTINEL),
            "study text leaked secret: {title} / {brief}"
        );
    }
    let captures: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT page_title, summary, COALESCE(url, '') FROM visual_captures WHERE project_id = $1",
    )
    .bind(project)
    .fetch_all(&app.pool)
    .await
    .expect("captures");
    for (title, summary, url) in captures {
        assert!(
            !title.contains(SECRET_SENTINEL)
                && !summary.contains(SECRET_SENTINEL)
                && !url.contains(SECRET_SENTINEL),
            "capture text leaked secret: {title} / {summary} / {url}"
        );
    }
    let notes: Vec<String> = sqlx::query_scalar(
        "SELECT COALESCE(va.note, '') FROM visual_annotations va \
         JOIN visual_captures c ON c.id = va.capture_id WHERE c.project_id = $1",
    )
    .bind(project)
    .fetch_all(&app.pool)
    .await
    .expect("annotation notes");
    for note in notes {
        assert!(
            !note.contains(SECRET_SENTINEL),
            "annotation leaked secret: {note}"
        );
    }
    let variant_rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT metadata::text, COALESCE(manifest::text, '') FROM design_variants \
         WHERE study_id IN (SELECT id FROM design_studies WHERE project_id = $1)",
    )
    .bind(project)
    .fetch_all(&app.pool)
    .await
    .expect("variant metadata");
    for (metadata, manifest) in variant_rows {
        assert!(
            !metadata.contains(SECRET_SENTINEL),
            "variant metadata leaked secret: {metadata}"
        );
        assert!(
            !manifest.contains(SECRET_SENTINEL),
            "variant manifest leaked secret: {manifest}"
        );
    }
    let job_rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT payload::text, metadata::text, COALESCE(result_manifest::text, '') \
         FROM design_generation_jobs WHERE project_id = $1",
    )
    .bind(project)
    .fetch_all(&app.pool)
    .await
    .expect("generation job metadata");
    for (payload, metadata, manifest) in job_rows {
        assert!(
            !payload.contains(SECRET_SENTINEL),
            "generation payload leaked secret: {payload}"
        );
        assert!(
            !metadata.contains(SECRET_SENTINEL),
            "generation job metadata leaked secret: {metadata}"
        );
        assert!(
            !manifest.contains(SECRET_SENTINEL),
            "generation manifest leaked secret: {manifest}"
        );
    }
    let handoffs: Vec<String> = sqlx::query_scalar(
        "SELECT selected_snapshot::text FROM design_handoffs WHERE project_id = $1",
    )
    .bind(project)
    .fetch_all(&app.pool)
    .await
    .expect("handoff snapshots");
    for snapshot in handoffs {
        assert!(
            !snapshot.contains(SECRET_SENTINEL),
            "handoff snapshot leaked secret: {snapshot}"
        );
    }
    let command_rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT payload::text, COALESCE(result::text, '') FROM worker_commands WHERE project_id = $1",
    )
    .bind(project)
    .fetch_all(&app.pool)
    .await
    .expect("worker command payloads");
    for (payload, result) in command_rows {
        assert!(
            !payload.contains(SECRET_SENTINEL),
            "worker command payload leaked secret: {payload}"
        );
        assert!(
            !result.contains(SECRET_SENTINEL),
            "worker command result leaked secret: {result}"
        );
    }
    let task_rows: Vec<String> =
        sqlx::query_scalar("SELECT row_to_json(t)::text FROM tasks t WHERE t.project_id = $1")
            .bind(project)
            .fetch_all(&app.pool)
            .await
            .expect("tasks");
    for task in task_rows {
        assert!(
            !task.contains(SECRET_SENTINEL),
            "task leaked secret: {task}"
        );
    }
    let artifact_rows: Vec<String> =
        sqlx::query_scalar("SELECT row_to_json(a)::text FROM artifacts a WHERE a.project_id = $1")
            .bind(project)
            .fetch_all(&app.pool)
            .await
            .expect("artifacts");
    for artifact in artifact_rows {
        assert!(
            !artifact.contains(SECRET_SENTINEL),
            "artifact leaked secret: {artifact}"
        );
    }
    let decision_rows: Vec<String> = sqlx::query_scalar(
        "SELECT row_to_json(d)::text FROM design_decisions d WHERE d.project_id = $1",
    )
    .bind(project)
    .fetch_all(&app.pool)
    .await
    .expect("design decisions");
    for decision in decision_rows {
        assert!(
            !decision.contains(SECRET_SENTINEL),
            "design decision leaked secret: {decision}"
        );
    }
    let design_comments: Vec<String> = sqlx::query_scalar(
        "SELECT row_to_json(c)::text FROM design_comments c \
         JOIN design_studies s ON s.id = c.study_id WHERE s.project_id = $1",
    )
    .bind(project)
    .fetch_all(&app.pool)
    .await
    .expect("design comments");
    for comment in design_comments {
        assert!(
            !comment.contains(SECRET_SENTINEL),
            "design comment leaked secret: {comment}"
        );
    }
    let visual_comments: Vec<String> = sqlx::query_scalar(
        "SELECT row_to_json(c)::text FROM visual_comments c WHERE c.project_id = $1",
    )
    .bind(project)
    .fetch_all(&app.pool)
    .await
    .expect("visual comments");
    for comment in visual_comments {
        assert!(
            !comment.contains(SECRET_SENTINEL),
            "visual comment leaked secret: {comment}"
        );
    }
}

struct LiveServer {
    addr: std::net::SocketAddr,
    handle: tokio::task::JoinHandle<()>,
}

impl LiveServer {
    async fn spawn(app: &TestApp) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("local addr");
        let router = app.router.clone();
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        Self { addr, handle }
    }
}

impl Drop for LiveServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

struct SseStream {
    reader: BufReader<TcpStream>,
    buffer: String,
    closed: bool,
}

impl SseStream {
    async fn connect(
        server: &LiveServer,
        path: &str,
        headers: &[(&str, String)],
    ) -> (u16, String, Self) {
        let mut stream = TcpStream::connect(server.addr).await.expect("connect");
        let mut request = format!(
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nUser-Agent: AtriumP910SseTest/1.0\r\n\
             Accept: text/event-stream\r\nConnection: close\r\n"
        );
        for (name, value) in headers {
            let _ = write!(request, "{name}: {value}\r\n");
        }
        request.push_str("\r\n");
        stream.write_all(request.as_bytes()).await.expect("write");
        let mut reader = BufReader::new(stream);
        let mut status_line = String::new();
        reader.read_line(&mut status_line).await.expect("status");
        let status = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|value| value.parse::<u16>().ok())
            .expect("status code");
        let mut header_text = String::new();
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).await.expect("header");
            if line.trim_end_matches(['\r', '\n']).is_empty() {
                break;
            }
            header_text.push_str(&line);
        }
        (
            status,
            header_text,
            Self {
                reader,
                buffer: String::new(),
                closed: false,
            },
        )
    }

    async fn next_chunk(&mut self) -> bool {
        if self.closed {
            return false;
        }
        let mut size_line = String::new();
        match self.reader.read_line(&mut size_line).await {
            Ok(0) | Err(_) => {
                self.closed = true;
                return false;
            }
            Ok(_) => {}
        }
        let size_text = size_line.trim().split(';').next().unwrap_or_default();
        let Ok(size) = usize::from_str_radix(size_text, 16) else {
            self.closed = true;
            return false;
        };
        if size == 0 {
            self.closed = true;
            return false;
        }
        let mut data = vec![0_u8; size];
        if self.reader.read_exact(&mut data).await.is_err() {
            self.closed = true;
            return false;
        }
        let mut crlf = [0_u8; 2];
        if self.reader.read_exact(&mut crlf).await.is_err() {
            self.closed = true;
            return false;
        }
        self.buffer.push_str(&String::from_utf8_lossy(&data));
        true
    }

    fn frames(&self) -> Vec<SseFrame> {
        atrium_contracts::events::parse_sse_frames(&self.buffer)
    }

    async fn wait_for_event(&mut self, event_type: &str, timeout: Duration) -> Vec<SseFrame> {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            let frames = self.frames();
            if frames.iter().any(|frame| frame.event == event_type) {
                return frames;
            }
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            assert!(
                !remaining.is_zero(),
                "timeout waiting for SSE event {event_type}; got {}; buffer={}",
                frames.len(),
                self.buffer
            );
            let chunk = tokio::time::timeout(remaining, self.next_chunk())
                .await
                .unwrap_or_else(|_| {
                    panic!(
                        "timeout waiting for SSE event {event_type}; buffer={}",
                        self.buffer
                    )
                });
            if !chunk {
                let frames = self.frames();
                assert!(
                    frames.iter().any(|frame| frame.event == event_type),
                    "SSE stream closed before {event_type}; events={:?}",
                    frames
                        .iter()
                        .map(|frame| frame.event.as_str())
                        .collect::<Vec<_>>()
                );
                return frames;
            }
        }
    }
}

fn assert_sse_order_and_redaction(frames: &[SseFrame], buffer: &str, project: Uuid) {
    let mut last_seq = 0_u64;
    for frame in frames {
        let seq: u64 = frame.id.parse().expect("numeric SSE id");
        assert!(seq > last_seq, "SSE frames must be strictly ordered");
        last_seq = seq;
        let envelope: Value =
            serde_json::from_str(&frame.data).expect("SSE envelope must be valid JSON");
        assert_eq!(envelope["seq"].as_u64(), Some(seq));
        assert_eq!(frame.event, envelope["type"].as_str().expect("event type"));
        assert_eq!(envelope["project_id"], project.to_string());
        assert_eq!(envelope["stream_id"], format!("project:{project}"));
    }
    // Never assert/print the secret itself; only that the raw stream does not contain it.
    assert!(
        !buffer.contains(SECRET_SENTINEL),
        "SSE stream leaked a secret sentinel"
    );
}

// Complete 320x200 monochrome PNG, including IDAT and CRCs.
const SYNTHETIC_PNG: &str = concat!(
    "iVBORw0KGgoAAAANSUhEUgAAAUAAAADIAQAAAACxfwUGAAAAHklEQVR4nO3BAQ0A",
    "AADCoPdPbQ8HFAAAAAAAAADwYiAIAAGkO3mgAAAAAElFTkSuQmCC"
);

async fn upload_capture_with_annotation(
    app: &TestApp,
    session: &Session,
    project: Uuid,
) -> (Uuid, Uuid) {
    let metadata = {
        let mut metadata = p5_support::screenshot_metadata(
            320,
            200,
            vec![p5_support::annotation_rect(
                0.1,
                0.1,
                0.2,
                0.2,
                Some(&format!(
                    "Fix overlapping checkout button contrast {SECRET_SENTINEL}"
                )),
            )],
        );
        metadata["summary"] = json!(format!("Checkout overlap {SECRET_SENTINEL}"));
        metadata
    };
    let media = base64::engine::general_purpose::STANDARD
        .decode(SYNTHETIC_PNG)
        .expect("fixture PNG");
    let response = p5_support::upload_capture(
        app,
        project,
        &session.mutation_headers(),
        &metadata,
        Some(&media),
        None,
        Some("p910-capture-1"),
        "checkout.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert!(
        !response.text.contains(SECRET_SENTINEL),
        "capture response leaked secret"
    );
    let capture_id = Uuid::parse_str(response.body["capture"]["id"].as_str().expect("capture id"))
        .expect("capture uuid");
    let media_artifact_id = Uuid::parse_str(
        response.body["capture"]["media"]["artifact_id"]
            .as_str()
            .expect("media artifact id"),
    )
    .expect("artifact uuid");
    (capture_id, media_artifact_id)
}

#[tokio::test]
async fn only_explicit_authorized_capture_round_contributes_notes() {
    let Some(db) =
        migrated_test_db_or_skip("only_explicit_authorized_capture_round_contributes_notes").await
    else {
        return;
    };
    let fixture = p5_support::default_app(&db);
    let app = &fixture.inner;
    let (_, manager, _, _, _, _, project, other, owner, _, member, _, _) =
        seed_design_project(app).await;
    let mut sources = Vec::new();
    for (p, note) in [
        (project, "Chosen note"),
        (project, "Unrelated note"),
        (other, "Foreign note"),
    ] {
        let mut metadata = p5_support::screenshot_metadata(
            320,
            200,
            vec![p5_support::annotation_rect(0.1, 0.1, 0.2, 0.2, Some(note))],
        );
        metadata["summary"] = json!(format!("Description: {note}"));
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(SYNTHETIC_PNG)
            .unwrap();
        let response = p5_support::upload_capture(
            app,
            p,
            &owner.mutation_headers(),
            &metadata,
            Some(&bytes),
            None,
            None,
            "test.png",
            Some("image/png"),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        sources.push(json!({"capture_id":response.body["capture"]["id"],"round_id":response.body["capture"]["round_id"]}));
    }
    let url = design_url(project, "/studies");
    let brief = format!(
        "Capture: {}\nRound: {}",
        sources[1]["capture_id"], sources[1]["round_id"]
    );
    let plain = create_study(app, &member, project, "Text only", &brief).await;
    assert_eq!(plain.status, StatusCode::OK);
    let payload: Value =
        sqlx::query_scalar("SELECT payload FROM design_generation_jobs WHERE study_id::text=$1")
            .bind(plain.body["id"].as_str().unwrap())
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(payload["annotations"], json!([]));
    assert_eq!(payload["visual_evidence"], json!([]));
    let body = |source: &Value| json!({"title":"Specific","brief":"Update checkout","source_capture":source});
    for invalid in [
        &sources[2],
        &json!({"capture_id":sources[0]["capture_id"],"round_id":sources[1]["round_id"]}),
    ] {
        let rejected = send_json(
            app,
            Method::POST,
            &url,
            member.mutation_headers(),
            Some(&body(invalid)),
        )
        .await;
        assert_eq!(rejected.status, StatusCode::NOT_FOUND, "{}", rejected.text);
    }
    let request = body(&sources[0]);
    let csrf = send_json(
        app,
        Method::POST,
        &url,
        member.read_headers(),
        Some(&request),
    )
    .await;
    assert_eq!(csrf.status, StatusCode::FORBIDDEN);
    for missing in ["capture:read", "artifact:read", "design:write"] {
        let scopes: Vec<_> = ["capture:read", "artifact:read", "design:write"]
            .into_iter()
            .filter(|s| *s != missing)
            .collect();
        let token = create_pat(&app.pool, manager, &[project], &scopes, false, missing).await;
        let denied = send_json(
            app,
            Method::POST,
            &url,
            bearer_headers(&token),
            Some(&request),
        )
        .await;
        denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    }
    let token = create_pat(
        &app.pool,
        manager,
        &[project],
        &["design:write", "capture:read", "artifact:read"],
        false,
        "authorized",
    )
    .await;
    let created = send_json(
        app,
        Method::POST,
        &url,
        keyed(bearer_headers(&token), "chosen-capture"),
        Some(&request),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let narrow = create_pat(
        &app.pool,
        manager,
        &[project],
        &["design:write"],
        false,
        "narrow-retry",
    )
    .await;
    let denied = send_json(
        app,
        Method::POST,
        &url,
        keyed(bearer_headers(&narrow), "chosen-capture"),
        Some(&request),
    )
    .await;
    denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let replay = send_json(
        app,
        Method::POST,
        &url,
        keyed(bearer_headers(&token), "chosen-capture"),
        Some(&request),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body["id"], created.body["id"]);
    let changed = send_json(
        app,
        Method::POST,
        &url,
        keyed(bearer_headers(&token), "chosen-capture"),
        Some(&body(&sources[1])),
    )
    .await;
    changed.assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    let payload: Value =
        sqlx::query_scalar("SELECT payload FROM design_generation_jobs WHERE study_id::text=$1")
            .bind(created.body["id"].as_str().unwrap())
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(
        payload["annotations"],
        json!(["Description: Chosen note", "Chosen note"])
    );
    assert_eq!(payload["visual_evidence"].as_array().unwrap().len(), 1);
    assert!(!payload.to_string().contains("Unrelated"));
    assert!(!payload.to_string().contains("Foreign"));
    // Re-run the linked study, and simulate a pre-decoupling task-backed
    // study by seeding its legacy task FK after cancelling its first job.
    let task = p5_support::create_task(
        &app.pool,
        project,
        manager,
        atrium_core::TaskKind::VisualTask,
        "Legacy source",
    )
    .await;
    let mut metadata = p5_support::screenshot_metadata(320, 200, vec![]);
    metadata["task_id"] = json!(task);
    metadata["summary"] = json!("Task only");
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(SYNTHETIC_PNG)
        .unwrap();
    let upload = p5_support::upload_capture(
        app,
        project,
        &member.mutation_headers(),
        &metadata,
        Some(&bytes),
        None,
        None,
        "task.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(upload.status, StatusCode::OK, "{}", upload.text);
    // Choosing an upload that already belonged to a task needs the same
    // task grant as creating its legacy Studio study through Capture.
    let task_request = body(&json!({
        "capture_id":upload.body["capture"]["id"],
        "round_id":upload.body["capture"]["round_id"],
    }));
    let choose = async |pat: &str| {
        send_json(
            app,
            Method::POST,
            &url,
            keyed(bearer_headers(pat), "task-owned-upload"),
            Some(&task_request),
        )
        .await
    };
    choose(&token)
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let with_task = create_pat(
        &app.pool,
        manager,
        &[project],
        &["design:write", "capture:read", "artifact:read", "task:read"],
        false,
        "task-owned-upload",
    )
    .await;
    let on_task = choose(&with_task).await;
    assert_eq!(on_task.status, StatusCode::OK, "{}", on_task.text);
    assert!(on_task.body["task_id"].is_null());
    choose(&token)
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    assert_eq!(choose(&with_task).await.body["id"], on_task.body["id"]);
    for (study, legacy, needs_task) in [
        (&created.body, false, false),
        (&plain.body, true, true),
        (&on_task.body, false, true),
    ] {
        let id = study["id"].as_str().unwrap();
        let job = study["generation_job_id"].as_str().unwrap();
        let jobs = format!("{url}/{id}/generations");
        let cancelled = send_json(
            app,
            Method::POST,
            &format!("{jobs}/{job}/cancel"),
            member.mutation_headers(),
            Some(&json!({})),
        )
        .await;
        assert_eq!(cancelled.status, StatusCode::OK, "{}", cancelled.text);
        if legacy {
            sqlx::query("UPDATE design_studies SET task_id=$1 WHERE id::text=$2")
                .bind(task)
                .bind(id)
                .execute(&app.pool)
                .await
                .unwrap();
        }
        if needs_task {
            let denied = send_json(
                app,
                Method::POST,
                &jobs,
                bearer_headers(&token),
                Some(&json!({})),
            )
            .await;
            denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
        }
        let next = send_json(
            app,
            Method::POST,
            &jobs,
            member.mutation_headers(),
            Some(&json!({})),
        )
        .await;
        assert_eq!(next.status, StatusCode::OK, "{}", next.text);
        let next_payload: Value = sqlx::query_scalar(
            "SELECT payload FROM design_generation_jobs WHERE study_id::text=$1 AND state='queued'",
        )
        .bind(id)
        .fetch_one(&app.pool)
        .await
        .unwrap();
        assert_eq!(
            next_payload["annotations"],
            if needs_task {
                json!(["Task only"])
            } else {
                payload["annotations"].clone()
            }
        );
    }
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn expired_capture_cannot_reach_worker_or_new_generation() {
    let Some(db) =
        migrated_test_db_or_skip("expired_capture_cannot_reach_worker_or_new_generation").await
    else {
        return;
    };
    let fixture = p5_support::default_app(&db);
    let app = &fixture.inner;
    let (_, manager, _, _, _, _, project, _, owner, _, member, _, _) =
        seed_design_project(app).await;
    let (capture_id, asset) = upload_capture_with_annotation(app, &member, project).await;
    let capture = send_json(
        app,
        Method::GET,
        &format!("/api/v1/captures/{capture_id}"),
        member.read_headers(),
        None,
    )
    .await;
    let request = json!({
        "title":"Expired",
        "brief":format!("{}\n\nPage title: Checkout",capture.body["summary"].as_str().expect("summary")),
        "source_capture":{"capture_id":capture_id,"round_id":capture.body["round_id"]}
    });
    let created = send_json(
        app,
        Method::POST,
        &design_url(project, "/studies"),
        keyed(member.mutation_headers(), "expiring-capture"),
        Some(&request),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let annotations: Value = sqlx::query_scalar(
        "SELECT payload->'annotations' FROM design_generation_jobs WHERE study_id::text=$1",
    )
    .bind(created.body["id"].as_str().expect("study"))
    .fetch_one(&app.pool)
    .await
    .expect("queued notes");
    assert_eq!(annotations.as_array().expect("notes").len(), 1);
    assert!(annotations[0].as_str().expect("note").contains("contrast"));
    tick(app).await;
    let team = send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/teams"),
        owner.mutation_headers(),
        Some(&json!({"name":"Restricted"})),
    )
    .await;
    assert_eq!(team.status, StatusCode::OK, "{}", team.text);
    let limited =
        create_agent_token(app, manager, project, &["worker:register", "worker:claim"]).await;
    sqlx::query(
        "INSERT INTO agent_token_teams(token_id,team_id,created_at) \
         SELECT id,$1,now() FROM agent_tokens WHERE created_by=$2",
    )
    .bind(Uuid::parse_str(team.body["id"].as_str().expect("team")).expect("team id"))
    .bind(manager)
    .execute(&app.pool)
    .await
    .expect("restrict worker");
    let restricted = register_generation_worker(app, &limited).await;
    let denied = send_json(
        app,
        Method::POST,
        "/api/v1/worker/claim",
        worker_headers(&limited),
        Some(&json!({"worker_id":restricted,"available_slots":1,"supported_kinds":["design.generate"],"wait_ms":0})),
    )
    .await;
    assert_eq!(denied.status, StatusCode::NO_CONTENT);
    sqlx::query("UPDATE artifacts SET retention_until=now()-interval '1 minute' WHERE id=$1")
        .bind(asset)
        .execute(&app.pool)
        .await
        .unwrap();
    let replay = send_json(
        app,
        Method::POST,
        &design_url(project, "/studies"),
        keyed(member.mutation_headers(), "expiring-capture"),
        Some(&request),
    )
    .await;
    assert_eq!(replay.status, StatusCode::NOT_FOUND, "{}", replay.text);
    let token = create_agent_token(
        app,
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
    let worker = register_generation_worker(app, &token).await;
    let claim = send_json(
        app,
        Method::POST,
        "/api/v1/worker/claim",
        worker_headers(&token),
        Some(&json!({"worker_id":worker,"available_slots":1,"supported_kinds":["design.generate"],"wait_ms":0})),
    )
    .await;
    assert_eq!(claim.status, StatusCode::NO_CONTENT);
    assert!(claim.bytes.is_empty());
    let study = Uuid::parse_str(created.body["id"].as_str().unwrap()).unwrap();
    let read = send_json(
        app,
        Method::GET,
        &study_url(project, study),
        member.read_headers(),
        None,
    )
    .await;
    assert_eq!(read.body["state"], "generation_failed");
    assert!(
        read.body["generation_failure_message"]
            .as_str()
            .unwrap()
            .contains("Screenshot")
    );
    let next = send_json(
        app,
        Method::POST,
        &study_child_url(project, study, "/generations"),
        member.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(next.status, StatusCode::NOT_FOUND);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn capture_to_handoff_full_workflow_tracks_activity_live_and_never_merges() {
    let Some(db) = migrated_test_db_or_skip(
        "capture_to_handoff_full_workflow_tracks_activity_live_and_never_merges",
    )
    .await
    else {
        return;
    };
    let p5_app = p5_support::default_app(&db);
    let app = &p5_app.inner;
    let (
        _owner,
        manager,
        member,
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
    ) = seed_design_project(app).await;

    // 1) Capture upload with annotation context (secrets redacted at the capture boundary).
    let (capture_id, media_artifact_id) =
        upload_capture_with_annotation(app, &member_session, project).await;
    let capture = send_json(
        app,
        Method::GET,
        &format!("/api/v1/captures/{capture_id}"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(capture.status, StatusCode::OK);
    assert_eq!(
        capture.body["media"]["artifact_id"],
        json!(media_artifact_id)
    );
    assert!(capture.body["round_id"].is_string());
    let download = send(
        app,
        Method::GET,
        &format!("/api/v1/artifacts/{media_artifact_id}"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(download.status, StatusCode::OK);
    assert_eq!(
        base64::engine::general_purpose::STANDARD.encode(download.bytes),
        SYNTHETIC_PNG
    );

    // 2) Capture-originated study: auto-approved brief, automatic generation, zero task rows.
    let created = send_json(
        app, Method::POST, &design_url(project, "/studies"), member_session.mutation_headers(),
        Some(&json!({"title":"Checkout capture redesign",
            "brief":format!("Redesign the checkout button from capture {capture_id}. Keep contrast accessible. {SECRET_SENTINEL}"),
            "source_capture":{"capture_id":capture_id, "round_id":capture.body["round_id"]}})),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    assert_eq!(created.body["status"], "brief_ready");
    assert_eq!(created.body["state"], "generating");
    assert_eq!(created.body["revision"], 1);
    assert!(created.body["task_id"].is_null());
    assert!(created.body["brief_approved_by"].is_string());
    let study = Uuid::parse_str(created.body["id"].as_str().expect("study id")).expect("uuid");

    let task_count: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks WHERE project_id = $1")
        .bind(project)
        .fetch_one(&app.pool)
        .await
        .expect("task count");
    assert_eq!(task_count, 0, "a decoupled study creates no task rows");
    let board = send_json(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/board"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(board.status, StatusCode::OK, "{}", board.text);
    assert_eq!(board.body["total_count"], 0);
    assert_eq!(
        board.body["items"].as_array().expect("board items").len(),
        0
    );
    let tasks = send_json(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/tasks"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(tasks.status, StatusCode::OK, "{}", tasks.text);
    assert_eq!(tasks.body["items"].as_array().expect("tasks").len(), 0);
    let legacy_render_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE project_id = $1 AND kind = 'design.render'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("legacy render commands");
    assert_eq!(legacy_render_commands, 0);

    let job_row = sqlx::query(
        "SELECT id, state, variant_count, payload::text AS payload, source_ref FROM design_generation_jobs \
         WHERE study_id = $1",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .expect("generation job");
    let job_id: Uuid = job_row.get("id");
    assert_eq!(job_row.get::<String, _>("state"), "queued");
    assert_eq!(job_row.get::<i32, _>("variant_count"), 3);
    assert_eq!(
        job_row.get::<Option<String>, _>("source_ref").as_deref(),
        Some("dev")
    );
    let payload: Value =
        serde_json::from_str(&job_row.get::<String, _>("payload")).expect("payload json");
    assert!(!payload.to_string().contains("iVBORw0KGgo"));
    assert_eq!(payload["variants"].as_array().expect("variants").len(), 3);
    assert_eq!(payload["default_branch"], "dev");
    assert_eq!(
        payload["visual_evidence"]
            .as_array()
            .expect("visual evidence")
            .iter()
            .filter(|item| item["artifact_id"] == json!(media_artifact_id.to_string()))
            .count(),
        1,
        "capture media artifact must be generation visual evidence"
    );
    assert!(
        payload["annotations"]
            .as_array()
            .expect("annotations")
            .iter()
            .any(|item| item
                .as_str()
                .is_some_and(|text| text.contains("[REDACTED]") && text.contains("contrast"))),
        "capture annotation context missing or unredacted: {}",
        payload["annotations"]
    );
    assert!(
        payload["brief"]
            .as_str()
            .is_some_and(|brief| brief.contains("[REDACTED]") && !brief.contains(SECRET_SENTINEL))
    );

    // 3) Activity rail projection before rendering, plus live SSE stream replay of creation.
    let activity = activity_for(app, &member_session, project).await;
    assert_eq!(activity["counts"]["total"], 1);
    assert_eq!(activity["counts"]["generating"], 1);
    assert_eq!(activity["counts"]["rendering"], 1);
    assert_eq!(activity["counts"]["awaiting_decision"], 0);
    assert_eq!(activity["counts"]["approved"], 0);
    assert_eq!(activity["counts"]["failed"], 0);
    assert_eq!(activity["counts"]["new_variants_ready"], 0);
    let entry = study_activity(&activity, study);
    assert_eq!(entry["state"], "generating");
    assert_eq!(entry["generating"], true);
    assert_eq!(entry["rendering"], true);
    assert_eq!(entry["awaiting_decision"], false);
    assert_eq!(entry["failed"], false);
    assert_eq!(entry["latest_job_state"], "queued");
    assert_eq!(entry["retryable"], false);
    assert_eq!(entry["variant_count"], 0);

    let sse_pat = create_pat(
        &app.pool,
        member,
        &[project],
        &["events:read"],
        false,
        "p910-sse",
    )
    .await;
    let server = LiveServer::spawn(app).await;
    let (status, headers, mut stream) = SseStream::connect(
        &server,
        &format!("/api/v1/events?project_id={project}&last_event_id=0"),
        &[("Authorization", format!("Bearer {sse_pat}"))],
    )
    .await;
    assert_eq!(status, 200);
    assert!(
        headers
            .to_ascii_lowercase()
            .contains("content-type: text/event-stream")
    );
    for expected in [
        "capture.created",
        "design.study_created",
        "design.generation_requested",
    ] {
        let frames = stream
            .wait_for_event(expected, Duration::from_secs(5))
            .await;
        assert_sse_order_and_redaction(&frames, &stream.buffer, project);
    }

    // 4) Supervisor dispatches, fake worker claims and renders 3 variants on an isolated ref.
    tick(app).await;
    let token = create_agent_token(
        app,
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
    let worker_id = register_generation_worker(app, &token).await;
    let command = claim_generation(app, &token, worker_id).await;
    assert_eq!(command["kind"], "design.generate");
    // A project token and even a claimed design job must never turn the intake
    // attachment route into an arbitrary capture reader.
    let generic_download = send(
        app,
        Method::GET,
        &format!("/api/v1/worker/artifacts/{media_artifact_id}"),
        worker_headers(&token),
        None,
    )
    .await;
    assert_eq!(generic_download.status, StatusCode::NOT_FOUND);
    assert!(!command.to_string().contains("iVBORw0KGgo"));
    assert!(command.get("task_id").is_none());
    assert_eq!(
        command["payload"]["visual_evidence"]
            .as_array()
            .expect("evidence")
            .iter()
            .filter(|item| item["artifact_id"] == json!(media_artifact_id.to_string()))
            .count(),
        1
    );
    assert!(
        !command.to_string().contains(SECRET_SENTINEL),
        "claimed design.generate command leaked secret"
    );
    let frames = stream
        .wait_for_event("design.generation_started", Duration::from_secs(5))
        .await;
    assert_sse_order_and_redaction(&frames, &stream.buffer, project);
    let running_activity = activity_for(app, &member_session, project).await;
    let running_entry = study_activity(&running_activity, study);
    assert_eq!(running_entry["state"], "generating");
    assert_eq!(running_entry["latest_job_state"], "running");
    assert_eq!(running_entry["generating"], true);

    let (isolated_ref, isolated_commit) =
        complete_generation_success(app, &token, worker_id, &command).await;
    assert_ne!(isolated_ref, "dev");
    assert_eq!(isolated_commit.len(), 40);
    for expected in [
        "design.generation_completed",
        "design.variant_ready",
        "design.round_ready",
    ] {
        let frames = stream
            .wait_for_event(expected, Duration::from_secs(5))
            .await;
        assert_sse_order_and_redaction(&frames, &stream.buffer, project);
    }
    let ready_activity = activity_for(app, &member_session, project).await;
    assert_eq!(ready_activity["counts"]["generating"], 0);
    assert_eq!(ready_activity["counts"]["rendering"], 0);
    assert_eq!(ready_activity["counts"]["awaiting_decision"], 1);
    assert_eq!(ready_activity["counts"]["new_variants_ready"], 3);
    assert_eq!(ready_activity["counts"]["approved"], 0);
    assert_eq!(ready_activity["counts"]["failed"], 0);
    let ready_entry = study_activity(&ready_activity, study);
    assert_eq!(ready_entry["state"], "variants_ready");
    assert_eq!(ready_entry["awaiting_decision"], true);
    assert_eq!(ready_entry["new_variants_ready"], 3);
    assert_eq!(ready_entry["variant_count"], 3);
    assert_eq!(ready_entry["latest_job_state"], "succeeded");

    let variants = send_json(
        app,
        Method::GET,
        &study_child_url(project, study, "/variants"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(variants.status, StatusCode::OK, "{}", variants.text);
    let items = variants.body["items"].as_array().expect("variants");
    assert_eq!(items.len(), 3);
    for variant in items {
        assert_eq!(variant["state"], "ready");
        assert!(variant["preview_artifact_id"].is_string());
        assert_eq!(variant["metadata"]["isolated_ref"], json!(isolated_ref));
        assert_eq!(
            variant["metadata"]["isolated_commit"],
            json!(isolated_commit)
        );
    }
    let first_variant_id = items[0]["id"].as_str().expect("variant id").to_owned();
    // Still no task rows before the human decision.
    let task_count_before_approval: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tasks WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("task count before approval");
    assert_eq!(task_count_before_approval, 0);

    // 5) Human approves one variant: linked implementation task created and queued, never merged.
    let decision = decide(
        app,
        member_session.mutation_headers(),
        project,
        study,
        &CreateDesignDecisionRequest {
            expected_variant_revision: None,
            decision: DesignDecisionKind::ApproveVariant,
            variant_id: Some(
                atrium_contracts::ids::DesignVariantId::parse(&first_variant_id).expect("id"),
            ),
            feedback: Some("Ship this capture-driven variant.".to_owned()),
            expected_revision: None,
        },
    )
    .await;
    assert_eq!(decision.status, StatusCode::OK, "{}", decision.text);
    assert_eq!(decision.body["study"]["state"], "approved");
    assert_eq!(
        decision.body["study"]["selected_variant_id"],
        json!(first_variant_id)
    );
    let implementation_task_id = Uuid::parse_str(
        decision.body["implementation_task_id"]
            .as_str()
            .expect("implementation task id"),
    )
    .expect("task uuid");
    for expected in [
        "design.handoff_created",
        "design.variant_decided",
        "design.decision_recorded",
    ] {
        let frames = stream
            .wait_for_event(expected, Duration::from_secs(5))
            .await;
        assert_sse_order_and_redaction(&frames, &stream.buffer, project);
    }

    let task_row = sqlx::query(
        "SELECT kind, status, project_id, design_study_id, design_variant_id, attempts_used, \
                design_review_refs::text AS review_refs \
         FROM tasks WHERE id = $1",
    )
    .bind(implementation_task_id)
    .fetch_one(&app.pool)
    .await
    .expect("implementation task");
    assert_eq!(task_row.get::<String, _>("kind"), "implementation");
    assert_eq!(task_row.get::<String, _>("status"), "ready");
    assert_eq!(task_row.get::<Uuid, _>("project_id"), project);
    assert_eq!(
        task_row.get::<Option<Uuid>, _>("design_study_id"),
        Some(study)
    );
    assert_eq!(task_row.get::<i32, _>("attempts_used"), 0);
    let review_refs: Value =
        serde_json::from_str(&task_row.get::<String, _>("review_refs")).expect("review refs");
    assert_eq!(review_refs["never_automerge_design"], true);
    assert_eq!(review_refs["design_study_id"], study.to_string());
    assert_eq!(review_refs["design_variant_id"], first_variant_id);

    let run_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' AND status = 'queued'",
    )
    .bind(implementation_task_id)
    .fetch_one(&app.pool)
    .await
    .expect("queued implementation run");
    assert_eq!(run_commands, 1);
    let merge_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE project_id = $1 AND kind = 'merge_run'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("merge commands");
    assert_eq!(
        merge_commands, 0,
        "design generation and human approval never enqueue a merge"
    );
    let legacy_design_tasks: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM tasks WHERE project_id = $1 AND kind = 'design_study'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("design study tasks");
    assert_eq!(legacy_design_tasks, 0);

    // The linked implementation task is now visible on the board; the study itself still is not.
    let board_after = send_json(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/board"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(board_after.status, StatusCode::OK, "{}", board_after.text);
    assert_eq!(board_after.body["total_count"], 1);
    let cards = board_after.body["items"].as_array().expect("board cards");
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0]["id"], implementation_task_id.to_string());
    assert_eq!(cards[0]["kind"], "implementation");
    assert_eq!(cards[0]["status"], "ready");
    assert_eq!(cards[0]["tab"], "queued");

    let approved_activity = activity_for(app, &member_session, project).await;
    assert_eq!(approved_activity["counts"]["approved"], 1);
    assert_eq!(approved_activity["counts"]["awaiting_decision"], 0);
    assert_eq!(approved_activity["counts"]["new_variants_ready"], 0);
    assert_eq!(approved_activity["counts"]["failed"], 0);
    let approved_entry = study_activity(&approved_activity, study);
    assert_eq!(approved_entry["state"], "approved");
    assert_eq!(approved_entry["approved_variants"], 1);
    assert_eq!(approved_entry["new_variants_ready"], 0);
    assert_eq!(approved_entry["variant_count"], 3);

    // Both the generated publication and its original Capture are required.
    // Neither has a manual render plan. Returning the exact files should
    // restore the same admission without a fresh model or a new decision.
    let preview = Uuid::parse_str(items[0]["preview_artifact_id"].as_str().unwrap()).unwrap();
    let admission: Uuid =
        sqlx::query_scalar("SELECT id FROM worker_commands WHERE task_id=$1 AND kind='run_task'")
            .bind(implementation_task_id)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    for (index, artifact) in [preview, media_artifact_id].into_iter().enumerate() {
        let key: String = sqlx::query_scalar("SELECT storage_key FROM artifacts WHERE id=$1")
            .bind(artifact)
            .fetch_one(&app.pool)
            .await
            .unwrap();
        let path = app.artifact_root.join(key);
        let original = std::fs::read(&path).unwrap();
        let mut damaged = original.clone();
        damaged[0] ^= 1;
        std::fs::remove_file(&path).unwrap();
        for (contents, pending) in [
            (None, true),
            (Some(&damaged), true),
            (Some(&original), false),
        ] {
            if let Some(contents) = contents {
                std::fs::write(&path, contents).unwrap();
            }
            tick(app).await;
            let response = send_json(
                app,
                Method::GET,
                &study_child_url(project, study, "/decision-handoff"),
                member_session.read_headers(),
                None,
            )
            .await;
            assert_eq!(response.status, StatusCode::OK, "{}", response.text);
            assert_eq!(response.body["handoff"]["pending_rebuild"], pending);
            let intact:bool=sqlx::query_scalar(
                "SELECT h.pending_rebuild=$3 AND t.status='ready' AND t.attempts_used=0 AND t.infra_attempts=0 AND
                  (t.design_review_refs->>'pending_rebuild')::bool=$3 AND t.design_review_refs->'artifact_refs'=$4 AND
                  (SELECT count(*) FROM budget_reservations WHERE task_id=t.id AND status='active')=CASE WHEN $3 THEN 0 ELSE 1 END AND
                  EXISTS(SELECT FROM worker_commands WHERE id=$2 AND task_id=t.id AND status='queued') AND
                  (SELECT count(*) FROM worker_commands WHERE task_id=t.id)=1 AND
                  (SELECT count(*) FROM design_decisions WHERE study_id=h.study_id AND decision='approve_variant')=1 AND
                  NOT EXISTS(SELECT FROM preview_rebuild_jobs WHERE study_id=h.study_id)
                 FROM design_handoffs h JOIN tasks t ON t.id=h.implementation_task_id WHERE t.id=$1")
                .bind(implementation_task_id).bind(admission).bind(pending).bind(&review_refs["artifact_refs"])
                .fetch_one(&app.pool).await.unwrap();
            assert!(intact, "artifact {index}, pending={pending}");
        }
    }
    for event_type in ["design.handoff_pending_rebuild", "design.handoff_restored"] {
        let frames = stream
            .wait_for_event(event_type, Duration::from_secs(5))
            .await;
        assert_sse_order_and_redaction(&frames, &stream.buffer, project);
        let frame = frames
            .iter()
            .find(|frame| frame.event == event_type)
            .unwrap();
        let envelope: Value = serde_json::from_str(&frame.data).unwrap();
        let payload: atrium_contracts::design::DesignHandoffEventPayload =
            serde_json::from_value(envelope["payload"].clone()).unwrap();
        assert_eq!(payload.study_id.as_uuid(), study);
        assert_eq!(payload.variant_id.to_string(), first_variant_id);
        assert_eq!(
            payload.implementation_task_id.as_uuid(),
            implementation_task_id
        );
        assert_eq!(
            payload.handoff_id.to_string(),
            review_refs["design_handoff_id"]
        );
        assert_eq!(
            payload.decision_id.to_string(),
            review_refs["design_decision_id"]
        );
        assert_eq!(
            payload.pending_rebuild,
            event_type == "design.handoff_pending_rebuild"
        );
        let events: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM events WHERE task_id=$1 AND type=$2 AND payload->>'study_id'=$3
             AND payload->>'implementation_task_id'=$1::uuid::text",
        )
        .bind(implementation_task_id)
        .bind(event_type)
        .bind(study.to_string())
        .fetch_one(&app.pool)
        .await
        .unwrap();
        assert_eq!(events, 2);
    }

    // 6) Project isolation: another project path cannot see/read the study or activity.
    let isolated_study = send_json(
        app,
        Method::GET,
        &study_url(project_b, study),
        member_session.read_headers(),
        None,
    )
    .await;
    isolated_study.assert_error(StatusCode::NOT_FOUND, "not_found");
    let isolated_activity = send_json(
        app,
        Method::GET,
        &design_url(project_b, "/activity"),
        member_session.read_headers(),
        None,
    )
    .await;
    isolated_activity.assert_error(StatusCode::NOT_FOUND, "not_found");
    let outsider_session = p2_07_support::login(app, "p910-outsider@example.test").await;
    let outsider_activity = activity_for(app, &outsider_session, project_b).await;
    assert_eq!(outsider_activity["counts"]["total"], 0);
    assert!(
        outsider_activity["studies"]
            .as_array()
            .expect("studies")
            .is_empty()
    );

    // 7) Secret redaction across persisted state and live stream.
    assert_no_secret_anywhere(app, project).await;
    assert!(!stream.buffer.contains(SECRET_SENTINEL));
    let job_refs = sqlx::query(
        "SELECT isolated_ref, isolated_commit FROM design_generation_jobs WHERE id = $1",
    )
    .bind(job_id)
    .fetch_one(&app.pool)
    .await
    .expect("job refs");
    assert_eq!(
        job_refs.get::<Option<String>, _>("isolated_ref").as_deref(),
        Some(isolated_ref.as_str())
    );
    assert_eq!(
        job_refs
            .get::<Option<String>, _>("isolated_commit")
            .as_deref(),
        Some(isolated_commit.as_str())
    );
    drop(stream);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn capture_study_infra_failure_retry_redaction_and_isolation_preserve_attempts() {
    let Some(db) = migrated_test_db_or_skip(
        "capture_study_infra_failure_retry_redaction_and_isolation_preserve_attempts",
    )
    .await
    else {
        return;
    };
    let p5_app = p5_support::default_app(&db);
    let app = &p5_app.inner;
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
    ) = seed_design_project(app).await;

    let (capture_id, _artifact_id) =
        upload_capture_with_annotation(app, &member_session, project).await;
    let capture = send_json(
        app,
        Method::GET,
        &format!("/api/v1/captures/{capture_id}"),
        member_session.read_headers(),
        None,
    )
    .await;
    let created = send_json(
        app,
        Method::POST,
        &design_url(project, "/studies"),
        member_session.mutation_headers(),
        Some(&json!({"title":"Checkout retry redesign",
            "brief":format!("Retryable design generation from capture. {SECRET_SENTINEL}"),
            "source_capture":{"capture_id":capture_id, "round_id":capture.body["round_id"]}})),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let study = Uuid::parse_str(created.body["id"].as_str().expect("study")).expect("uuid");
    assert!(created.body["task_id"].is_null());

    tick(app).await;
    let token = create_agent_token(
        app,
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
    let worker_id = register_generation_worker(app, &token).await;
    let command = claim_generation(app, &token, worker_id).await;
    let command_id = command["command_id"]
        .as_str()
        .expect("command_id")
        .to_owned();
    let job_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM design_generation_jobs WHERE study_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .expect("job id");

    // Infrastructure failure with a secret in the error message is redacted and retryable.
    let failure_body = json!({
        "worker_id": worker_id.to_string(),
        "lease_id": command["lease_id"],
        "lease_token": command["lease_token"],
        "idempotency_key": format!("result:{command_id}:1"),
        "status": "failed",
        "started_at": command["issued_at"],
        "finished_at": wire_ts_now(),
        "error": {
            "code": "opencode_offline",
            "classification": "infrastructure",
            "retryable": true,
            "message": format!("OpenCode unavailable at worker with {SECRET_SENTINEL}"),
            "details": {}
        },
        "artifacts": []
    });
    let failed = send_json(
        app,
        Method::POST,
        &format!("/api/v1/worker/commands/{command_id}/result"),
        worker_headers(&token),
        Some(&failure_body),
    )
    .await;
    assert_eq!(failed.status, StatusCode::OK, "{}", failed.text);

    let failed_job = sqlx::query(
        "SELECT state, failure_class, failure_code, failure_message, retryable, \
                infrastructure_attempts, task_attempts FROM design_generation_jobs WHERE id = $1",
    )
    .bind(job_id)
    .fetch_one(&app.pool)
    .await
    .expect("failed job");
    assert_eq!(failed_job.get::<String, _>("state"), "failed");
    assert_eq!(
        failed_job.get::<String, _>("failure_class"),
        "infrastructure"
    );
    assert_eq!(
        failed_job.get::<String, _>("failure_code"),
        "opencode_offline"
    );
    assert_eq!(failed_job.get::<i32, _>("infrastructure_attempts"), 1);
    assert_eq!(
        failed_job.get::<i32, _>("task_attempts"),
        0,
        "infrastructure failures never consume task attempts"
    );
    assert!(failed_job.get::<bool, _>("retryable"));
    let message: String = failed_job.get("failure_message");
    assert!(message.contains("[REDACTED]") && !message.contains(SECRET_SENTINEL));

    let failed_activity = activity_for(app, &member_session, project).await;
    assert_eq!(failed_activity["counts"]["failed"], 1);
    assert_eq!(failed_activity["counts"]["generating"], 0);
    assert_eq!(failed_activity["counts"]["rendering"], 0);
    let failed_entry = study_activity(&failed_activity, study);
    assert_eq!(failed_entry["state"], "generation_failed");
    assert_eq!(failed_entry["failed"], true);
    assert_eq!(failed_entry["retryable"], true);
    assert_eq!(failed_entry["failure_class"], "infrastructure");
    assert_eq!(failed_entry["failure_code"], "opencode_offline");

    // Project isolation for generation read/retry: project B/outsider path gets 404, no state change.
    let foreign_job = send_json(
        app,
        Method::GET,
        &study_child_url(project_b, study, &format!("/generations/{job_id}")),
        member_session.read_headers(),
        None,
    )
    .await;
    foreign_job.assert_error(StatusCode::NOT_FOUND, "not_found");
    let outsider_session = p2_07_support::login(app, "p910-outsider@example.test").await;
    let foreign_retry = send_json(
        app,
        Method::POST,
        &study_child_url(project_b, study, &format!("/generations/{job_id}/retry")),
        outsider_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    foreign_retry.assert_error(StatusCode::NOT_FOUND, "not_found");
    let foreign_activity = activity_for(app, &outsider_session, project_b).await;
    assert_eq!(foreign_activity["counts"]["total"], 0);
    let project_a_failed_after = activity_for(app, &member_session, project).await;
    assert_eq!(project_a_failed_after["counts"]["failed"], 1);

    // Human retry queues a fresh command; activity returns to generating with no stale failure.
    let limited = create_pat(
        &app.pool,
        manager,
        &[project],
        &["design:write"],
        false,
        "limited",
    )
    .await;
    for suffix in [
        "/generations".to_owned(),
        format!("/generations/{job_id}/retry"),
    ] {
        let denied = send_json(
            app,
            Method::POST,
            &study_child_url(project, study, &suffix),
            bearer_headers(&limited),
            Some(&json!({})),
        )
        .await;
        denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    }
    let retry = send_json(
        app,
        Method::POST,
        &study_child_url(project, study, &format!("/generations/{job_id}/retry")),
        member_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(retry.status, StatusCode::OK, "{}", retry.text);
    assert_eq!(retry.body["job"]["state"], "queued");
    assert_eq!(retry.body["study"]["state"], "generating");
    let retried_activity = activity_for(app, &member_session, project).await;
    assert_eq!(retried_activity["counts"]["failed"], 0);
    assert_eq!(retried_activity["counts"]["generating"], 1);
    let retried_entry = study_activity(&retried_activity, study);
    assert_eq!(retried_entry["retryable"], false);
    assert_eq!(retried_entry["failed"], false);
    assert!(retried_entry["failure_code"].is_null());

    tick(app).await;
    let command2 = claim_generation(app, &token, worker_id).await;
    assert_eq!(command2["attempt"], 2);
    complete_generation_success(app, &token, worker_id, &command2).await;
    let success_job = sqlx::query(
        "SELECT state, infrastructure_attempts, task_attempts FROM design_generation_jobs WHERE id = $1",
    )
    .bind(job_id)
    .fetch_one(&app.pool)
    .await
    .expect("succeeded job");
    assert_eq!(success_job.get::<String, _>("state"), "succeeded");
    assert_eq!(success_job.get::<i32, _>("infrastructure_attempts"), 1);
    assert_eq!(success_job.get::<i32, _>("task_attempts"), 0);
    let task_count_before_decision: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tasks WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("task count");
    assert_eq!(
        task_count_before_decision, 0,
        "generation retries never consume attempts or create board tasks"
    );

    // Approval hands off to a new implementation task with untouched attempts_used.
    let variants = send_json(
        app,
        Method::GET,
        &study_child_url(project, study, "/variants"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(variants.status, StatusCode::OK, "{}", variants.text);
    let variant_id = variants.body["items"][0]["id"]
        .as_str()
        .expect("variant id")
        .to_owned();
    let decision = decide(
        app,
        member_session.mutation_headers(),
        project,
        study,
        &CreateDesignDecisionRequest {
            expected_variant_revision: None,
            decision: DesignDecisionKind::ApproveVariant,
            variant_id: Some(
                atrium_contracts::ids::DesignVariantId::parse(&variant_id).expect("variant id"),
            ),
            feedback: None,
            expected_revision: None,
        },
    )
    .await;
    assert_eq!(decision.status, StatusCode::OK, "{}", decision.text);
    let task_id = Uuid::parse_str(
        decision.body["implementation_task_id"]
            .as_str()
            .expect("task id"),
    )
    .expect("task uuid");
    let attempts_used: i32 =
        sqlx::query_scalar("SELECT attempts_used FROM tasks WHERE id = $1 AND project_id = $2")
            .bind(task_id)
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("task attempts");
    assert_eq!(
        attempts_used, 0,
        "generation infrastructure retries must not spend the handoff task attempt budget"
    );
    let merge_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE project_id = $1 AND kind = 'merge_run'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("merge commands");
    assert_eq!(merge_commands, 0);
    assert_no_secret_anywhere(app, project).await;
    db.cleanup().await.expect("cleanup");
}

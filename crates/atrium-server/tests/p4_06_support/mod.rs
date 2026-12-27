//! Shared helpers for P4-06 Design Studio real-Postgres/HTTP tests.

#![allow(dead_code, clippy::too_many_lines, clippy::similar_names)]

use atrium_contracts::design::{
    CreateDesignDecisionRequest, CreateDesignHandoffRequest, CreateDesignStudyRequest,
    DesignDecisionKind, RequestDesignRenderRequest,
};
use atrium_contracts::renderer::{RenderLimits, RenderVariantRequest, RendererAdapter, Viewport};
use atrium_contracts::scopes::Scope;
use atrium_contracts::time::Timestamp;
use atrium_server::tokens::{NewAgentToken, TokenRepository, generate_token};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, header};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::p207::{
    Session, TestApp, TestResponse, bearer_headers, file_part, multipart_request_body, send,
    send_json, text_part,
};

pub const DESIGN_PASSWORD: &str = crate::p207::PASSWORD;

pub fn sha256_prefixed(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    format!("sha256:{hex}")
}

pub fn wire_ts_now() -> String {
    let millis = OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000;
    let millis = i64::try_from(millis).expect("millis");
    Timestamp::from_unix_millis(millis)
        .expect("timestamp")
        .to_string()
}

pub fn design_url(project: Uuid, suffix: &str) -> String {
    format!("/api/v1/projects/{project}/design{suffix}")
}

pub fn study_url(project: Uuid, study: Uuid) -> String {
    design_url(project, &format!("/studies/{study}"))
}

pub fn study_child_url(project: Uuid, study: Uuid, suffix: &str) -> String {
    design_url(project, &format!("/studies/{study}{suffix}"))
}

pub fn request_json<T: serde::Serialize>(value: &T) -> Value {
    serde_json::to_value(value).expect("serialize request")
}

pub async fn create_study(
    app: &TestApp,
    session: &Session,
    project: Uuid,
    title: &str,
    brief: Option<&str>,
) -> TestResponse {
    let body = brief.map_or_else(
        || json!({"title": title}),
        |brief| {
            request_json(&CreateDesignStudyRequest {
                source_capture: None,
                title: title.to_owned(),
                brief: brief.to_owned(),
            })
        },
    );
    send_json(
        app,
        Method::POST,
        &design_url(project, "/studies"),
        session.mutation_headers(),
        Some(&body),
    )
    .await
}

pub async fn update_brief(
    app: &TestApp,
    session: &Session,
    project: Uuid,
    study: Uuid,
    body: Value,
    extra_headers: Option<HeaderMap>,
) -> TestResponse {
    let mut headers = session.mutation_headers();
    if let Some(extra) = extra_headers {
        for (name, value) in &extra {
            headers.insert(name.clone(), value.clone());
        }
    }
    send_json(
        app,
        Method::PATCH,
        &study_url(project, study),
        headers,
        Some(&body),
    )
    .await
}

pub async fn decide(
    app: &TestApp,
    headers: HeaderMap,
    project: Uuid,
    study: Uuid,
    request: &CreateDesignDecisionRequest,
) -> TestResponse {
    let body = request_json(request);
    send_json(
        app,
        Method::POST,
        &study_child_url(project, study, "/decisions"),
        headers,
        Some(&body),
    )
    .await
}

pub async fn approve_brief(
    app: &TestApp,
    session: &Session,
    project: Uuid,
    study: Uuid,
    expected_revision: Option<u64>,
) -> TestResponse {
    decide(
        app,
        session.mutation_headers(),
        project,
        study,
        &CreateDesignDecisionRequest {
            expected_variant_revision: None,
            decision: DesignDecisionKind::ApproveBrief,
            variant_id: None,
            feedback: None,
            expected_revision,
        },
    )
    .await
}

pub fn sample_variant(id: &str, name: &str, width: u32, height: u32) -> RenderVariantRequest {
    RenderVariantRequest {
        id: id.to_owned(),
        name: name.to_owned(),
        viewport: Viewport {
            width,
            height,
            device_scale_factor: 1.0,
        },
        route: Some("/".to_owned()),
        theme: Some("light".to_owned()),
    }
}

pub fn render_request(
    variants: Vec<RenderVariantRequest>,
    source_ref: &str,
) -> RequestDesignRenderRequest {
    RequestDesignRenderRequest {
        adapter: RendererAdapter::StaticHtml,
        adapter_config: serde_json::Map::new(),
        source_commit: None,
        source_ref: Some(source_ref.to_owned()),
        variants,
        limits: Some(RenderLimits::default()),
        output_prefix: None,
        expected_revision: None,
    }
}

pub async fn request_render(
    app: &TestApp,
    headers: HeaderMap,
    project: Uuid,
    study: Uuid,
    request: &RequestDesignRenderRequest,
    idempotency_key: Option<&str>,
) -> TestResponse {
    let mut headers = headers;
    if let Some(key) = idempotency_key {
        headers.insert(
            HeaderName::from_static("idempotency-key"),
            HeaderValue::from_str(key).expect("idem header"),
        );
    }
    let body = request_json(request);
    send_json(
        app,
        Method::POST,
        &study_child_url(project, study, "/renders"),
        headers,
        Some(&body),
    )
    .await
}

pub async fn create_agent_token(
    pool: &PgPool,
    created_by: Uuid,
    project: Uuid,
    scopes: &[&str],
) -> String {
    create_agent_token_for_projects(pool, created_by, &[project], scopes).await
}

pub async fn create_agent_token_for_projects(
    pool: &PgPool,
    created_by: Uuid,
    projects: &[Uuid],
    scopes: &[&str],
) -> String {
    let generated = generate_token(atrium_server::tokens::TokenKind::Agent).expect("agent token");
    let token = NewAgentToken {
        id: Uuid::now_v7(),
        name: "P406 Design Worker Token".to_owned(),
        token_hash: generated.token_hash.clone(),
        token_prefix: generated.token_prefix.clone(),
        scopes: scopes
            .iter()
            .map(|scope| Scope::parse(scope).expect("scope"))
            .collect(),
        expires_at: None,
        project_ids: projects.to_vec(),
        team_ids: Vec::new(),
        created_by,
        created_at: OffsetDateTime::now_utc(),
    };
    TokenRepository::new(pool.clone())
        .create_agent_token(&token)
        .await
        .expect("create agent token");
    generated.token
}

pub fn worker_headers(token: &str) -> HeaderMap {
    let mut headers = bearer_headers(token);
    headers.insert(
        HeaderName::from_static("x-atrium-protocol"),
        HeaderValue::from_static("1"),
    );
    headers
}

pub async fn register_design_worker(app: &TestApp, token: &str) -> Uuid {
    let body = json!({
        "protocol_version": 1,
        "name": "p406-design-worker",
        "version": "0.1.0",
        "build_commit": "abc1234",
        "os": "linux",
        "arch": "x86_64",
        "capabilities": {
            "command_kinds": ["design.render"],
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
    assert_eq!(
        response.status,
        axum::http::StatusCode::OK,
        "{}",
        response.text
    );
    Uuid::parse_str(response.body["worker_id"].as_str().expect("worker_id")).expect("uuid")
}

pub async fn claim_design_render(app: &TestApp, token: &str, worker_id: Uuid) -> Value {
    let body = json!({
        "worker_id": worker_id.to_string(),
        "available_slots": 1,
        "supported_kinds": ["design.render"],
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
    assert_eq!(
        response.status,
        axum::http::StatusCode::OK,
        "{}",
        response.text
    );
    response.body["command"].clone()
}

pub async fn worker_upload_artifact(
    app: &TestApp,
    token: &str,
    command: &Value,
    filename: &str,
    kind: &str,
    data: &[u8],
) -> TestResponse {
    let response = post_artifact(app, token, command, filename, kind, data).await;
    assert_eq!(
        response.status,
        axum::http::StatusCode::CREATED,
        "worker artifact upload failed: {}",
        response.text
    );
    response
}

async fn post_artifact(
    app: &TestApp,
    token: &str,
    command: &Value,
    filename: &str,
    kind: &str,
    data: &[u8],
) -> TestResponse {
    let command_id = command["command_id"].as_str().expect("command id");
    let lease_id = command["lease_id"].as_str().expect("lease id");
    let lease_token = command["lease_token"].as_str().expect("lease token");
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
    send(
        app,
        Method::POST,
        "/api/v1/worker/artifacts",
        headers,
        Some(body),
    )
    .await
}

async fn extend_lease(app: &TestApp, token: &str, worker: Uuid, command: &Value) -> TestResponse {
    let lease = command["lease_id"].as_str().unwrap();
    send_json(
        app,
        Method::POST,
        &format!("/api/v1/worker/leases/{lease}/extend"),
        worker_headers(token),
        Some(&json!({"worker_id":worker,"lease_token":command["lease_token"],"extend_ms":180_000})),
    )
    .await
}

pub async fn assert_lease_inactive(app: &TestApp, token: &str, worker: Uuid, command: &Value) {
    let id = command["command_id"].as_str().unwrap();
    let lease = command["lease_id"].as_str().unwrap();
    let secret = command["lease_token"].as_str().unwrap();
    for reply in [
        extend_lease(app, token, worker, command).await,
        send_command_events(app, token, worker, id, lease, secret).await,
        post_artifact(
            app,
            token,
            command,
            "stale.html",
            "preview_html",
            b"<html>stale</html>",
        )
        .await,
    ] {
        reply.assert_error(axum::http::StatusCode::CONFLICT, "lease_lost");
    }
}

/// A lease token alone cannot authorize further work on a different attempt.
/// Check the real endpoints and then restore the original binding so that the
/// caller can continue through normal result delivery.
pub async fn check_attempt_binding(app: &TestApp, token: &str, worker: Uuid, command: &Value) {
    use axum::http::StatusCode;
    let id = command["command_id"].as_str().unwrap();
    let lease = command["lease_id"].as_str().unwrap();
    let secret = command["lease_token"].as_str().unwrap();
    let command_id = Uuid::parse_str(id).unwrap();
    let attempt = i32::try_from(command["attempt"].as_u64().unwrap()).unwrap();
    let key = command["idempotency_key"].as_str().unwrap();
    let snapshot = async || {
        sqlx::query_scalar::<_,Value>(
        "SELECT jsonb_build_array(c.status,c.result IS NULL,c.lease_expires_at,c.lease_renewed_at,
           (SELECT count(*) FROM artifacts WHERE worker_command_id=c.id),
           (SELECT count(*) FROM events WHERE command_id=c.id AND worker_seq IS NOT NULL),
           (SELECT jsonb_agg(jsonb_build_array(id,status,expires_at) ORDER BY id)
            FROM budget_reservations WHERE project_id=c.project_id))
         FROM worker_commands c WHERE c.id=$1"
    ).bind(command_id).fetch_one(&app.pool).await.unwrap()
    };
    let before = snapshot().await;
    let edit = async |n: i32, k: &str| {
        sqlx::query("UPDATE worker_commands SET attempt=$2,idempotency_key=$3 WHERE id=$1")
            .bind(command_id)
            .bind(n)
            .bind(k)
            .execute(&app.pool)
            .await
            .unwrap();
    };
    for (n, k) in [
        (attempt + 1, key.to_string()),
        (attempt, format!("{key}:stale")),
    ] {
        edit(n, &k).await;
        assert_lease_inactive(app, token, worker, command).await;
        assert_eq!(snapshot().await, before);
    }
    edit(attempt, key).await;
    assert_eq!(
        extend_lease(app, token, worker, command).await.status,
        StatusCode::OK
    );
    assert_eq!(
        send_command_events(app, token, worker, id, lease, secret)
            .await
            .status,
        StatusCode::OK
    );
    assert_eq!(snapshot().await[5], 1);
}

pub async fn send_command_events(
    app: &TestApp,
    token: &str,
    worker_id: Uuid,
    command_id: &str,
    lease_id: &str,
    lease_token: &str,
) -> TestResponse {
    let body = json!({
        "worker_id": worker_id.to_string(),
        "lease_id": lease_id,
        "lease_token": lease_token,
        "events": [{
            "worker_seq": 1,
            "type": "run.progress",
            "occurred_at": wire_ts_now(),
            "payload": {"percent": 50, "secret": "atr_pat_TEST_p406_secret_0123456789abcdef"}
        }]
    });
    send_json(
        app,
        Method::POST,
        &format!("/api/v1/worker/commands/{command_id}/events"),
        worker_headers(token),
        Some(&body),
    )
    .await
}

pub async fn send_command_result(
    app: &TestApp,
    token: &str,
    worker_id: Uuid,
    command: &Value,
    status: &str,
    result: Option<Value>,
    error: Option<Value>,
) -> TestResponse {
    let command_id = command["command_id"].as_str().expect("command_id");
    let lease_id = command["lease_id"].as_str().expect("lease_id");
    let lease_token = command["lease_token"].as_str().expect("lease_token");
    let now = "2026-12-16T00:00:00.000Z".to_owned();
    let mut body = json!({
        "worker_id": worker_id.to_string(),
        "lease_id": lease_id,
        "lease_token": lease_token,
        "idempotency_key": format!("result:{command_id}:1"),
        "status": status,
        "started_at": now,
        "finished_at": now,
        "artifacts": []
    });
    if let Some(result) = result {
        body["result"] = result;
    }
    if let Some(error) = error {
        body["error"] = error;
    }
    send_json(
        app,
        Method::POST,
        &format!("/api/v1/worker/commands/{command_id}/result"),
        worker_headers(token),
        Some(&body),
    )
    .await
}

pub fn manifest_variant(
    id: &str,
    name: &str,
    width: u32,
    height: u32,
    preview_path: &str,
    screenshot_path: Option<&str>,
    artifact_paths: &[&str],
) -> Value {
    json!({
        "id": id,
        "name": name,
        "viewport": {"width": width, "height": height, "device_scale_factor": 1.0},
        "route": "/",
        "preview_path": preview_path,
        "screenshot_path": screenshot_path,
        "artifact_paths": artifact_paths,
        "warnings": []
    })
}

pub fn manifest_artifact(
    path: &str,
    kind: &str,
    mime: &str,
    sha256: &str,
    size_bytes: usize,
    variant_id: Option<&str>,
) -> Value {
    json!({
        "path": path,
        "kind": kind,
        "mime": mime,
        "sha256": sha256,
        "size_bytes": size_bytes,
        "variant_id": variant_id
    })
}

#[allow(clippy::needless_pass_by_value)]
pub fn design_render_result(
    request_id: &str,
    source_commit: &str,
    variants: Vec<Value>,
    artifacts: Vec<Value>,
) -> Value {
    let adapter_versions = json!([{
        "name": "static-html",
        "adapter_version": "0.1.0",
        "protocol_version": 1
    }]);
    let result_artifacts: Vec<Value> = artifacts
        .iter()
        .map(|artifact| {
            json!({
                "kind": artifact["kind"],
                "path": artifact["path"],
                "sha256": artifact["sha256"],
                "size_bytes": artifact["size_bytes"],
                "mime": artifact["mime"]
            })
        })
        .collect();
    json!({
        "manifest": {
            "manifest_version": 1,
            "request_id": request_id,
            "adapter": {"name": "static-html", "version": "0.1.0", "protocol_version": 1},
            "source_commit": source_commit,
            "generated_at": wire_ts_now(),
            "variants": variants,
            "artifacts": artifacts,
            "warnings": [],
            "metadata": {"build": {"tailwind_from_source": true}}
        },
        "artifacts": result_artifacts,
        "adapter_versions": adapter_versions,
        "warnings": []
    })
}

pub fn pat_headers(token: &str) -> HeaderMap {
    bearer_headers(token)
}

pub fn with_if_match(mut headers: HeaderMap, revision: &str) -> HeaderMap {
    headers.insert(
        header::IF_MATCH,
        HeaderValue::from_str(&format!("W/\"{revision}\"")).expect("if-match"),
    );
    headers
}

pub fn with_idempotency(mut headers: HeaderMap, key: &str) -> HeaderMap {
    headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_str(key).expect("idem"),
    );
    headers
}

pub async fn seed_design_project(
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
    let owner = crate::p207::seed_account(&app.pool, "p406-owner@example.test", "owner").await;
    let manager = crate::p207::seed_account(&app.pool, "p406-manager@example.test", "member").await;
    let member = crate::p207::seed_account(&app.pool, "p406-member@example.test", "member").await;
    let viewer = crate::p207::seed_account(&app.pool, "p406-viewer@example.test", "member").await;
    let tester = crate::p207::seed_account(&app.pool, "p406-tester@example.test", "member").await;
    let outsider =
        crate::p207::seed_account(&app.pool, "p406-outsider@example.test", "member").await;
    let project = crate::p207::seed_project(&app.pool, "p406-design-a", manager).await;
    let project_b = crate::p207::seed_project(&app.pool, "p406-design-b", outsider).await;
    crate::p207::add_membership(&app.pool, project, manager, "manager", manager).await;
    crate::p207::add_membership(&app.pool, project, member, "member", manager).await;
    crate::p207::add_membership(&app.pool, project, viewer, "viewer", manager).await;
    crate::p207::add_membership(&app.pool, project, tester, "tester", manager).await;
    crate::p207::add_membership(&app.pool, project_b, outsider, "manager", outsider).await;
    let owner_session = crate::p207::login(app, "p406-owner@example.test").await;
    let manager_session = crate::p207::login(app, "p406-manager@example.test").await;
    let member_session = crate::p207::login(app, "p406-member@example.test").await;
    let viewer_session = crate::p207::login(app, "p406-viewer@example.test").await;
    let tester_session = crate::p207::login(app, "p406-tester@example.test").await;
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

#[allow(clippy::unused_async)]
pub async fn handoff_body(variant_id: Option<&str>, decision_id: Option<&str>) -> Value {
    let request = CreateDesignHandoffRequest {
        variant_id: variant_id
            .map(|id| atrium_contracts::ids::DesignVariantId::parse(id).expect("variant id")),
        decision_id: decision_id
            .map(|id| atrium_contracts::ids::DesignDecisionId::parse(id).expect("decision id")),
        title: None,
        description: None,
        acceptance_criteria: None,
        expected_revision: None,
    };
    request_json(&request)
}

pub fn host_path_sentinel() -> &'static str {
    "C:\\Users\\secret\\workspace"
}

pub async fn upload_project_artifact(
    app: &TestApp,
    session: &Session,
    project: Uuid,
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
    ];
    let (content_type, body) = multipart_request_body(&parts);
    let mut headers = session.mutation_headers();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&content_type).expect("content type"),
    );
    let response = send(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/artifacts"),
        headers,
        Some(body),
    )
    .await;
    assert_eq!(
        response.status,
        axum::http::StatusCode::CREATED,
        "project artifact upload failed: {}",
        response.text
    );
    response.body
}

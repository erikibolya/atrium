//! Shared helpers for P4-07 preview serving/recovery real-Postgres/HTTP tests.

#![allow(
    dead_code,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::too_many_arguments
)]

use atrium_contracts::preview::PREVIEW_REBUILD_MAX_ATTEMPTS;
use atrium_contracts::renderer::RENDER_PREVIEW_CSP;
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use serde_json::{Value, json};
use sqlx::Row;
use uuid::Uuid;

use crate::p207::{Session, TestApp, TestResponse, png_bytes, send, send_json};
use crate::p406;

pub fn preview_url(variant_id: Uuid) -> String {
    format!("/api/v1/design/variants/{variant_id}/preview")
}

pub fn preview_descriptor_url(variant_id: Uuid) -> String {
    format!("/api/v1/design/variants/{variant_id}/preview/descriptor")
}

pub fn artifact_preview_url(artifact_id: Uuid) -> String {
    format!("/api/v1/artifacts/{artifact_id}/preview")
}

pub fn artifact_descriptor_url(artifact_id: Uuid) -> String {
    format!("/api/v1/artifacts/{artifact_id}/preview/descriptor")
}

pub fn rebuild_url(project_id: Uuid, variant_id: Uuid) -> String {
    format!("/api/v1/projects/{project_id}/design/variants/{variant_id}/rebuild")
}

pub fn scan_url(project_id: Uuid) -> String {
    format!("/api/v1/projects/{project_id}/design/previews/recovery-scan")
}

pub fn with_idem(mut headers: HeaderMap, key: &str) -> HeaderMap {
    headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_str(key).expect("idempotency key"),
    );
    headers
}

pub fn bearer(token: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::AUTHORIZATION,
        HeaderValue::from_str(&format!("Bearer {token}")).expect("bearer"),
    );
    headers
}

pub fn assert_preview_headers(response: &TestResponse, expected_content_type: &str) {
    assert_eq!(
        response.header("content-type"),
        Some(expected_content_type),
        "content-type mismatch: {}",
        response.text
    );
    assert_eq!(
        response.header("content-security-policy"),
        Some(RENDER_PREVIEW_CSP)
    );
    assert_eq!(response.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(
        response.header("cross-origin-resource-policy"),
        Some("same-origin")
    );
    assert_eq!(response.header("cache-control"), Some("no-store"));
    assert_eq!(response.header("content-disposition"), Some("inline"));
    assert_eq!(response.header("referrer-policy"), Some("no-referrer"));
    assert!(response.header("x-atrium-preview-state").is_some());
}

#[derive(Debug, Clone)]
pub struct RenderedVariant {
    pub worker_id: Uuid,
    pub token: String,
    pub study_id: Uuid,
    pub variant_id: Uuid,
    pub preview_artifact_id: Uuid,
    pub screenshot_artifact_id: Uuid,
    pub design_job_id: Uuid,
    pub request_id: String,
    pub preview_html: Vec<u8>,
    pub screenshot_png: Vec<u8>,
}

pub async fn worker_token(app: &TestApp, manager: Uuid, project: Uuid) -> String {
    p406::create_agent_token(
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
    .await
}

pub async fn render_one_variant(
    app: &TestApp,
    manager: Uuid,
    session: &Session,
    project: Uuid,
    preview_html: &[u8],
) -> RenderedVariant {
    let token = worker_token(app, manager, project).await;
    render_one_variant_with_token(app, session, project, preview_html, token).await
}

pub async fn render_one_variant_with_token(
    app: &TestApp,
    session: &Session,
    project: Uuid,
    preview_html: &[u8],
    token: String,
) -> RenderedVariant {
    render_with_assets(app, session, project, preview_html, token, &[]).await
}

pub async fn render_with_assets(
    app: &TestApp,
    session: &Session,
    project: Uuid,
    preview_html: &[u8],
    token: String,
    assets: &[(&str, &[u8])],
) -> RenderedVariant {
    let created = p406::create_study(
        app,
        session,
        project,
        "Preview study",
        Some("Brief approved for preview rendering."),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let study_id = Uuid::parse_str(created.body["id"].as_str().expect("study id")).expect("uuid");
    let request = p406::render_request(
        vec![p406::sample_variant("desktop", "Desktop 1440", 1440, 900)],
        "dev",
    );
    let rendered = p406::request_render(
        app,
        session.mutation_headers(),
        project,
        study_id,
        &request,
        Some(&format!("p407-render-{}", Uuid::now_v7())),
    )
    .await;
    assert_eq!(rendered.status, StatusCode::OK, "{}", rendered.text);
    let job = rendered.body["job"].clone();
    let design_job_id = Uuid::parse_str(job["id"].as_str().expect("job id")).expect("job uuid");
    let request_id = job["request_id"].as_str().expect("request id").to_owned();
    let worker_id = p406::register_design_worker(app, &token).await;
    let command = p406::claim_design_render(app, &token, worker_id).await;
    assert_eq!(command["kind"], "design.render");
    let preview_upload = p406::worker_upload_artifact(
        app,
        &token,
        &command,
        "desktop.html",
        "preview_html",
        preview_html,
    )
    .await;
    let mut screenshot_png = png_bytes();
    screenshot_png.extend_from_slice(&Uuid::now_v7().to_string().into_bytes());
    let screenshot_upload = p406::worker_upload_artifact(
        app,
        &token,
        &command,
        "desktop.png",
        "screenshot",
        &screenshot_png,
    )
    .await;
    let manifest_variants = vec![p406::manifest_variant(
        "desktop",
        "Desktop 1440",
        1440,
        900,
        "variants/desktop/index.html",
        Some("artifacts/desktop.png"),
        &["variants/desktop/index.html", "artifacts/desktop.png"],
    )];
    let manifest_artifacts = vec![
        p406::manifest_artifact(
            "variants/desktop/index.html",
            "preview_html",
            preview_upload.body["mime"].as_str().expect("mime"),
            preview_upload.body["sha256"].as_str().expect("sha"),
            usize::try_from(preview_upload.body["size_bytes"].as_u64().expect("size"))
                .expect("usize"),
            Some("desktop"),
        ),
        p406::manifest_artifact(
            "artifacts/desktop.png",
            "screenshot",
            screenshot_upload.body["mime"].as_str().expect("mime"),
            screenshot_upload.body["sha256"].as_str().expect("sha"),
            usize::try_from(screenshot_upload.body["size_bytes"].as_u64().expect("size"))
                .expect("usize"),
            Some("desktop"),
        ),
    ];
    let result = result_with_assets(
        app,
        &token,
        &command,
        &request_id,
        manifest_variants,
        manifest_artifacts,
        assets,
    )
    .await;
    let completed = p406::send_command_result(
        app,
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
        app,
        Method::GET,
        &p406::study_child_url(project, study_id, "/variants"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(variants.status, StatusCode::OK, "{}", variants.text);
    let desktop = variants.body["items"]
        .as_array()
        .expect("variants")
        .iter()
        .find(|variant| variant["variant_key"] == "desktop")
        .expect("desktop variant")
        .clone();
    let variant_id = Uuid::parse_str(desktop["id"].as_str().expect("variant id")).expect("uuid");
    let preview_artifact_id = Uuid::parse_str(
        desktop["preview_artifact_id"]
            .as_str()
            .expect("preview artifact id"),
    )
    .expect("uuid");
    let screenshot_artifact_id = Uuid::parse_str(
        desktop["screenshot_artifact_id"]
            .as_str()
            .expect("screenshot artifact id"),
    )
    .expect("uuid");
    RenderedVariant {
        worker_id,
        token,
        study_id,
        variant_id,
        preview_artifact_id,
        screenshot_artifact_id,
        design_job_id,
        request_id,
        preview_html: preview_html.to_vec(),
        screenshot_png,
    }
}

/// Approves the desktop variant as a human and records the immutable decision id.
pub async fn approve_variant_decision(
    app: &TestApp,
    session: &Session,
    project: Uuid,
    study_id: Uuid,
    variant_id: Uuid,
) -> Uuid {
    use atrium_contracts::design::{CreateDesignDecisionRequest, DesignDecisionKind};
    let variant_key =
        atrium_contracts::ids::DesignVariantId::parse(&variant_id.to_string()).expect("variant");
    let approved = p406::decide(
        app,
        session.mutation_headers(),
        project,
        study_id,
        &CreateDesignDecisionRequest {
            expected_variant_revision: None,
            decision: DesignDecisionKind::ApproveVariant,
            variant_id: Some(variant_key),
            feedback: None,
            expected_revision: None,
        },
    )
    .await;
    assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);
    Uuid::parse_str(
        approved.body["decision"]["id"]
            .as_str()
            .expect("decision id"),
    )
    .expect("decision uuid")
}

pub async fn soft_delete_artifact(app: &TestApp, artifact_id: Uuid) {
    sqlx::query("UPDATE artifacts SET deleted_at = now() WHERE id = $1")
        .bind(artifact_id)
        .execute(&app.pool)
        .await
        .expect("soft delete artifact");
}

pub async fn artifact_storage_key(app: &TestApp, artifact_id: Uuid) -> String {
    sqlx::query_scalar("SELECT storage_key FROM artifacts WHERE id = $1")
        .bind(artifact_id)
        .fetch_one(&app.pool)
        .await
        .expect("storage key")
}

pub fn blob_path(app: &TestApp, storage_key: &str) -> std::path::PathBuf {
    let mut path = app.artifact_root.clone();
    for segment in storage_key.split('/') {
        path.push(segment);
    }
    path
}

/// Sends a successful rebuild worker result with the given preview HTML bytes.
pub async fn complete_rebuild_with_preview(
    app: &TestApp,
    token: &str,
    worker_id: Uuid,
    command: &Value,
    preview_html: &[u8],
) -> TestResponse {
    let mut screenshot = png_bytes();
    screenshot.extend_from_slice(b"rebuilt-screenshot");
    complete_rebuild_with_assets(
        app,
        token,
        worker_id,
        command,
        preview_html,
        &screenshot,
        &[],
    )
    .await
}

async fn result_with_assets(
    app: &TestApp,
    token: &str,
    command: &Value,
    request_id: &str,
    mut variants: Vec<Value>,
    mut artifacts: Vec<Value>,
    assets: &[(&str, &[u8])],
) -> Value {
    for (name, data) in assets {
        let response = p406::worker_upload_artifact(app, token, command, name, "asset", data).await;
        let path = format!("assets/{name}");
        variants[0]["artifact_paths"]
            .as_array_mut()
            .unwrap()
            .push(json!(path));
        artifacts.push(p406::manifest_artifact(
            &path,
            "asset",
            response.body["mime"].as_str().unwrap(),
            response.body["sha256"].as_str().unwrap(),
            data.len(),
            Some("desktop"),
        ));
    }
    p406::design_render_result(request_id, "dev", variants, artifacts)
}

pub async fn complete_rebuild_with_assets(
    app: &TestApp,
    token: &str,
    worker_id: Uuid,
    command: &Value,
    preview_html: &[u8],
    screenshot: &[u8],
    assets: &[(&str, &[u8])],
) -> TestResponse {
    let result = upload_rebuild(app, token, command, preview_html, screenshot, assets).await;
    p406::send_command_result(
        app,
        token,
        worker_id,
        command,
        "succeeded",
        Some(result),
        None,
    )
    .await
}

/// Upload first so quota serialization is separate from the result transaction.
pub async fn upload_rebuild(
    app: &TestApp,
    token: &str,
    command: &Value,
    preview_html: &[u8],
    screenshot: &[u8],
    assets: &[(&str, &[u8])],
) -> Value {
    let preview_upload = p406::worker_upload_artifact(
        app,
        token,
        command,
        "desktop-rebuilt.html",
        "preview_html",
        preview_html,
    )
    .await;
    let screenshot_upload = p406::worker_upload_artifact(
        app,
        token,
        command,
        "desktop-rebuilt.png",
        "screenshot",
        screenshot,
    )
    .await;
    let manifest_variants = vec![p406::manifest_variant(
        "desktop",
        "Desktop 1440",
        1440,
        900,
        "variants/desktop/index.html",
        Some("artifacts/desktop.png"),
        &["variants/desktop/index.html", "artifacts/desktop.png"],
    )];
    let manifest_artifacts = vec![
        p406::manifest_artifact(
            "variants/desktop/index.html",
            "preview_html",
            preview_upload.body["mime"].as_str().expect("mime"),
            preview_upload.body["sha256"].as_str().expect("sha"),
            usize::try_from(preview_upload.body["size_bytes"].as_u64().expect("size"))
                .expect("usize"),
            Some("desktop"),
        ),
        p406::manifest_artifact(
            "artifacts/desktop.png",
            "screenshot",
            screenshot_upload.body["mime"].as_str().expect("mime"),
            screenshot_upload.body["sha256"].as_str().expect("sha"),
            usize::try_from(screenshot_upload.body["size_bytes"].as_u64().expect("size"))
                .expect("usize"),
            Some("desktop"),
        ),
    ];
    let request_id = command["payload"]["request_id"]
        .as_str()
        .expect("rebuild render request id");
    result_with_assets(
        app,
        token,
        command,
        request_id,
        manifest_variants,
        manifest_artifacts,
        assets,
    )
    .await
}

/// Sends a failed rebuild worker result with a typed infrastructure error.
pub async fn fail_rebuild_command(
    app: &TestApp,
    token: &str,
    worker_id: Uuid,
    command: &Value,
    code: &str,
) -> TestResponse {
    let error = json!({
        "code": code,
        "classification": "infrastructure",
        "retryable": true,
        "message": "Simulated renderer infrastructure failure.",
        "details": {}
    });
    p406::send_command_result(app, token, worker_id, command, "failed", None, Some(error)).await
}

pub async fn preview_job_count(app: &TestApp, variant_id: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM preview_rebuild_jobs WHERE variant_id = $1")
        .bind(variant_id)
        .fetch_one(&app.pool)
        .await
        .expect("preview job count")
}

pub async fn preview_rebuild_row(app: &TestApp, variant_id: Uuid) -> sqlx::postgres::PgRow {
    sqlx::query(
        "SELECT id, state, trigger, attempt, max_attempts, retryable, failure_code, \
                failure_class, failure_message, design_render_job_id, command_id, \
                content_hash_equivalent, provenance, rebuilt_artifacts, attempt_history, \
                next_attempt_at, finished_at \
         FROM preview_rebuild_jobs WHERE variant_id = $1 \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(variant_id)
    .fetch_one(&app.pool)
    .await
    .expect("preview rebuild row")
}

pub async fn design_job_count_for_study(app: &TestApp, study_id: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM design_render_jobs WHERE study_id = $1")
        .bind(study_id)
        .fetch_one(&app.pool)
        .await
        .expect("design job count")
}

pub async fn worker_command_count_for_project(app: &TestApp, project_id: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE project_id = $1 AND kind = 'design.render'",
    )
    .bind(project_id)
    .fetch_one(&app.pool)
    .await
    .expect("worker command count")
}

pub async fn event_types_for_project(app: &TestApp, project_id: Uuid) -> Vec<String> {
    sqlx::query_scalar("SELECT type FROM events WHERE project_id = $1 ORDER BY seq ASC")
        .bind(project_id)
        .fetch_all(&app.pool)
        .await
        .expect("event types")
}

pub async fn audit_actions_for_project(app: &TestApp, project_id: Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT action FROM audit_events WHERE project_id = $1 ORDER BY created_at ASC, id ASC",
    )
    .bind(project_id)
    .fetch_all(&app.pool)
    .await
    .expect("audit actions")
}

pub fn max_attempts() -> u32 {
    PREVIEW_REBUILD_MAX_ATTEMPTS
}

pub async fn send_rebuild(
    app: &TestApp,
    headers: HeaderMap,
    project_id: Uuid,
    variant_id: Uuid,
) -> TestResponse {
    send_json(
        app,
        Method::POST,
        &rebuild_url(project_id, variant_id),
        headers,
        Some(&json!({})),
    )
    .await
}

pub async fn send_scan(app: &TestApp, headers: HeaderMap, project_id: Uuid) -> TestResponse {
    send(app, Method::POST, &scan_url(project_id), headers, None).await
}

pub async fn fetch_preview(app: &TestApp, headers: HeaderMap, variant_id: Uuid) -> TestResponse {
    send(app, Method::GET, &preview_url(variant_id), headers, None).await
}

pub async fn fetch_artifact_preview(
    app: &TestApp,
    headers: HeaderMap,
    artifact_id: Uuid,
) -> TestResponse {
    send(
        app,
        Method::GET,
        &artifact_preview_url(artifact_id),
        headers,
        None,
    )
    .await
}

pub fn row_uuid(row: &sqlx::postgres::PgRow, column: &str) -> Option<Uuid> {
    row.try_get::<Option<Uuid>, _>(column).ok().flatten()
}

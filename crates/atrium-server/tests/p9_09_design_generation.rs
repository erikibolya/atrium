//! P9-09 deterministic AI design generation server tests (real PostgreSQL):
//! new-study generation trigger via supervisor + worker `design.generate`, 3 uploaded/rendered
//! variants from brief/annotations/screenshot context, preview serving, human selection, events
//! and audit, infrastructure-vs-generation failure classification, redacted failures, retry and
//! result idempotency, cancellation, worker route auth and project isolation.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::too_many_arguments,
    clippy::unreadable_literal
)]

#[path = "p2_07_support/mod.rs"]
mod p207;
use p207 as p2_07_support;
#[path = "p9_09_support/admission.rs"]
mod admission;
#[path = "p9_09_support/cancel_capture.rs"]
mod cancel_capture;
#[path = "p5_02_support/mod.rs"]
mod capture;
#[path = "p9_09_support/capture_source.rs"]
mod capture_source;
#[path = "p9_09_support/isolated_generation.rs"]
mod isolated_generation;
#[path = "p9_09_support/limits.rs"]
mod limits;
#[path = "p4_06_support/mod.rs"]
mod p406;
#[path = "p9_09_support/plan_isolation.rs"]
mod plan_isolation;
#[path = "p9_09_support/request_retention.rs"]
mod request_retention;
mod support;
#[path = "support/worker_claim.rs"]
mod worker_claim;

use std::sync::Arc;

use atrium_contracts::design::{CreateDesignDecisionRequest, DesignDecisionKind};
use atrium_core::budget::{BudgetGateDecision, BudgetLimit};
use atrium_server::auth::ManualClock;
use atrium_server::budgets::{
    BudgetActor, BudgetLimitService, ReplaceBudgetLimitsInput,
    ensure_run_admission_reservation_in_tx, extend_design_generation_reservation_for_lease_in_tx,
};
use atrium_server::supervisor::SupervisorService;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use base64::Engine as _;
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use time::{Duration, OffsetDateTime};
use tokio::sync::Notify;
use uuid::Uuid;

use p207::{TestApp, bearer_headers, send, send_json};
use p406::{
    create_agent_token, create_study, decide, pat_headers, request_render, sample_variant,
    study_child_url, upload_project_artifact, with_idempotency, worker_headers,
    worker_upload_artifact,
};
use support::db::{
    TestDatabase, acquire_advisory_lock, install_reservation_consumption_pause_trigger,
    install_reservation_expiry_pause_trigger, migrated_test_db_or_skip, release_advisory_lock,
    wait_for_lock_wait,
};

const SECRET_SENTINEL: &str = "atr_pat_TEST_p909_server_secret_0123456789abcdef";

async fn register_worker_with_kinds(
    app: &TestApp,
    token: &str,
    name: &str,
    kinds: &[&str],
) -> Uuid {
    register_labelled_worker(app, token, name, kinds, &[]).await
}

async fn register_labelled_worker(
    app: &TestApp,
    token: &str,
    name: &str,
    kinds: &[&str],
    labels: &[&str],
) -> Uuid {
    let body = json!({
        "protocol_version": 1,
        "name": name,
        "version": "0.1.0",
        "build_commit": "abc1234",
        "os": "linux",
        "arch": "x86_64",
        "capabilities": {
            "labels": labels,
            "command_kinds": kinds,
            "sandboxes": ["process"],
            "toolchains": [],
            "renderers": if kinds.contains(&"design.render") { json!([{
                "name": "static-html",
                "adapter_version": "0.1.0",
                "protocol_versions": [1]
            }]) } else { json!([]) },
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

async fn register_generation_worker(app: &TestApp, token: &str) -> Uuid {
    register_worker_with_kinds(app, token, "p909-generation-worker", &["design.generate"]).await
}

async fn claim_worker_with_kinds(
    app: &TestApp,
    token: &str,
    worker_id: Uuid,
    kinds: &[&str],
) -> (StatusCode, Value, String) {
    let body = json!({
        "worker_id": worker_id.to_string(),
        "available_slots": 1,
        "supported_kinds": kinds,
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
    (response.status, response.body.clone(), response.text)
}

async fn claim_generation(
    app: &TestApp,
    token: &str,
    worker_id: Uuid,
) -> (StatusCode, Value, String) {
    claim_worker_with_kinds(app, token, worker_id, &["design.generate"]).await
}

async fn assert_generation_event_payloads_conformant(
    app: &TestApp,
    project: Uuid,
    event_types: &[&str],
) {
    let allowed_keys = [
        "job_id",
        "study_id",
        "round_id",
        "command_id",
        "state",
        "variant_count",
        "failure_code",
        "failure_class",
        "retryable",
        "failure_message",
    ];
    for event_type in event_types {
        let raw_payloads: Vec<String> = sqlx::query_scalar(
            "SELECT payload::text FROM events WHERE project_id = $1 AND type = $2 \
             ORDER BY seq ASC",
        )
        .bind(project)
        .bind(event_type)
        .fetch_all(&app.pool)
        .await
        .expect("event payloads");
        assert!(
            !raw_payloads.is_empty(),
            "expected at least one {event_type} event"
        );
        for raw in raw_payloads {
            let payload: Value = serde_json::from_str(&raw).expect("event payload json");
            let object = payload.as_object().expect("event payload object");
            for key in object.keys() {
                assert!(
                    allowed_keys.contains(&key.as_str()),
                    "{event_type} event payload has non-schema key {key}: {payload}"
                );
            }
            let parsed: atrium_contracts::design::DesignGenerationJobEventPayload =
                serde_json::from_value(payload.clone()).unwrap_or_else(|error| {
                    panic!("{event_type} payload is not schema-conformant: {error}: {payload}")
                });
            assert_eq!(parsed.job_id.to_string(), payload["job_id"]);
        }
    }
}

async fn tick(app: &TestApp) {
    tick_at(app, OffsetDateTime::now_utc()).await;
}

async fn tick_at(app: &TestApp, now: OffsetDateTime) {
    let service =
        SupervisorService::new(app.pool.clone()).with_artifact_store(app.state.artifact_store());
    service.tick(now).await.expect("supervisor tick");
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
            "generated_at": p406::wire_ts_now(),
            "variants": manifest_variants,
            "artifacts": manifest_artifacts,
            "warnings": [],
            "metadata": {
                "generator": format!("opencode {SECRET_SENTINEL}"),
                "isolated_ref": isolated_ref,
                "api_token": SECRET_SENTINEL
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
            "opencode_session_id": format!("fake-ses-1-{SECRET_SENTINEL}"),
            "opencode_summary": format!("Generated deterministic variants {SECRET_SENTINEL}."),
            "repository_url": format!("https://user:{SECRET_SENTINEL}@git.example.test/repo.git"),
            "input_tokens": 120,
            "output_tokens": 45,
            "cost_micros": 12500
        }
    })
}

async fn upload_variant_previews(app: &TestApp, token: &str, command: &Value) -> Vec<Value> {
    let variants = command["payload"]["variants"]
        .as_array()
        .expect("variants")
        .clone();
    let mut uploads = Vec::new();
    for variant in &variants {
        let id = variant["id"].as_str().expect("id");
        let html = format!(
            "<!doctype html><html><body><h1>{id} checkout concept</h1><script>alert('bad')</script></body></html>"
        );
        let response = worker_upload_artifact(
            app,
            token,
            command,
            &format!("{id}.html"),
            "preview_html",
            html.as_bytes(),
        )
        .await;
        uploads.push(response.body);
    }
    uploads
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
    let command_results: Vec<String> = sqlx::query_scalar(
        "SELECT COALESCE(result::text, '') FROM worker_commands WHERE project_id = $1",
    )
    .bind(project)
    .fetch_all(&app.pool)
    .await
    .expect("command results");
    for result in &command_results {
        assert!(
            !result.contains(SECRET_SENTINEL),
            "worker command result leaked secret: {result}"
        );
    }
}

#[tokio::test]
async fn legacy_signed_repository_url_is_redacted_on_generation_dispatch_and_claim() {
    use sha2::{Digest, Sha256};

    let Some(db) = migrated_test_db_or_skip("p909_legacy_url").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, ..) =
        p406::seed_design_project(&app).await;
    let token = create_agent_token(
        &app.pool,
        manager,
        project,
        &["worker:register", "worker:claim"],
    )
    .await;
    let worker = register_generation_worker(&app, &token).await;
    let study = create_study(&app, &member, project, "Legacy", Some("Simplify checkout")).await;
    assert_eq!(study.status, StatusCode::OK);
    let old = "https://git.example.test/org/repo.git?ticket=PRIVATE_SENTINEL";
    // Historical hashes cover the original URL. Dispatch projects it to a safe value.
    let mut legacy: Value =
        sqlx::query_scalar("SELECT payload FROM design_generation_jobs WHERE project_id=$1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    legacy["repository_url"] = json!(old);
    let hash = format!("{:x}", Sha256::digest(serde_json::to_vec(&legacy).unwrap()));
    sqlx::query("UPDATE design_generation_jobs SET payload=$2, plan_hash=$3 WHERE project_id=$1")
        .bind(project)
        .bind(&legacy)
        .bind(hash)
        .execute(&app.pool)
        .await
        .unwrap();
    tick(&app).await;
    let command: Value = sqlx::query_scalar(
        "SELECT payload FROM worker_commands WHERE project_id=$1 AND kind='design.generate'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(!command.to_string().contains("PRIVATE_SENTINEL"));
    assert_eq!(command["repository_url"], "[REDACTED]");
    // A server upgraded between dispatch and claim can already have an old
    // command matching the original plan. It must not reach the worker as-is.
    sqlx::query("UPDATE worker_commands SET payload=jsonb_set(payload,'{repository_url}',to_jsonb($2::text)) WHERE project_id=$1 AND kind='design.generate'")
        .bind(project).bind(old).execute(&app.pool).await.unwrap();
    let (status, body, text) = claim_generation(&app, &token, worker).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!text.contains("PRIVATE_SENTINEL"));
    assert_eq!(body["command"]["payload"]["repository_url"], "[REDACTED]");
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn new_study_generates_uploads_previews_and_variants_are_selectable() {
    let Some(db) = migrated_test_db_or_skip(
        "new_study_generates_uploads_previews_and_variants_are_selectable",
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
        outsider_id,
        project,
        project_b,
        _owner_session,
        _manager_session,
        member_session,
        _viewer_session,
        _tester_session,
    ) = p406::seed_design_project(&app).await;

    // Project repository URL may contain embedded credentials; generation payloads must redact it.
    sqlx::query("UPDATE projects SET repository_url = $1 WHERE id = $2")
        .bind(format!(
            "https://deploy:{SECRET_SENTINEL}@git.example.test/atrium/checkout.git?ticket=PRIVATE_SENTINEL"
        ))
        .bind(project)
        .execute(&app.pool)
        .await
        .expect("set repository url");

    // The preview remains available to the uploader. A text-only study must never
    // include an unrelated project screenshot in a generation request.
    let png = base64::engine::general_purpose::STANDARD
        .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=")
        .unwrap();
    let screenshot = upload_project_artifact(
        &app,
        &member_session,
        project,
        "checkout-screenshot.png",
        "screenshot",
        &png,
    )
    .await;
    let screenshot_id = screenshot["id"].as_str().expect("artifact id").to_owned();

    let created = create_study(
        &app,
        &member_session,
        project,
        "Checkout generation",
        Some(&format!(
            "Generate cleaner checkout concepts. Avoid leaking {SECRET_SENTINEL}."
        )),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    assert_eq!(created.body["status"], "brief_ready");
    assert_eq!(created.body["state"], "generating");
    assert_eq!(created.body["revision"], 1);
    let study = Uuid::parse_str(created.body["id"].as_str().expect("study id")).expect("uuid");
    assert!(created.body["task_id"].is_null());
    let study_task_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tasks WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("task count");
    assert_eq!(study_task_count, 0);
    let legacy_auto_jobs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM design_render_jobs WHERE study_id = $1 AND auto_generated",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .expect("legacy auto job count");
    assert_eq!(
        legacy_auto_jobs, 0,
        "new study must not queue the legacy design.render path"
    );
    let legacy_render_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE project_id = $1 AND kind = 'design.render'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("legacy render command count");
    assert_eq!(legacy_render_commands, 0);

    // New study queued one deterministic generation job; the supervisor dispatches the command.
    let job_row = sqlx::query(
        "SELECT id, state, variant_count, payload::text AS payload, command_id \
         FROM design_generation_jobs WHERE study_id = $1",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .expect("generation job");
    assert_eq!(job_row.get::<String, _>("state"), "queued");
    assert_eq!(job_row.get::<i32, _>("variant_count"), 3);
    let initial_payload: Value =
        serde_json::from_str(&job_row.get::<String, _>("payload")).expect("payload json");
    assert_eq!(initial_payload["role_key"], json!("designer"));
    assert_eq!(
        initial_payload["variants"]
            .as_array()
            .expect("variants")
            .len(),
        3
    );
    assert_eq!(initial_payload["visual_evidence"], json!([]));
    assert!(!initial_payload.to_string().contains(&screenshot_id));
    let stored_repository_url = initial_payload["repository_url"]
        .as_str()
        .expect("repository_url");
    assert!(!initial_payload.to_string().contains("PRIVATE_SENTINEL"));
    assert_eq!(stored_repository_url, "[REDACTED]");
    assert!(
        stored_repository_url.contains("[REDACTED]")
            && !stored_repository_url.contains(SECRET_SENTINEL),
        "repository url was not redacted: {stored_repository_url}"
    );
    let queued_before: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE project_id = $1 AND kind = 'design.generate'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("command count");
    assert_eq!(queued_before, 0);

    tick(&app).await;
    let command_row = sqlx::query(
        "SELECT id, status, task_id, kind, payload::text AS payload \
         FROM worker_commands WHERE project_id = $1 AND kind = 'design.generate'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("generation command");
    assert_eq!(command_row.get::<String, _>("kind"), "design.generate");
    assert_eq!(command_row.get::<String, _>("status"), "queued");
    assert_eq!(command_row.get::<Option<Uuid>, _>("task_id"), None);
    let command_id = command_row.get::<Uuid, _>("id");
    let dispatched_payload: Value =
        serde_json::from_str(&command_row.get::<String, _>("payload")).expect("command payload");
    assert_eq!(
        dispatched_payload["study_title"],
        json!("Checkout generation")
    );
    assert_eq!(dispatched_payload["role_key"], json!("designer"));
    assert!(
        dispatched_payload["brief"]
            .as_str()
            .is_some_and(|brief| !brief.contains(SECRET_SENTINEL) && brief.contains("[REDACTED]"))
    );
    assert_eq!(dispatched_payload["visual_evidence"], json!([]));
    let state_after_tick: String =
        sqlx::query_scalar("SELECT state FROM design_studies WHERE id = $1")
            .bind(study)
            .fetch_one(&app.pool)
            .await
            .expect("study state");
    assert_eq!(state_after_tick, "generating");

    // Worker auth/project isolation: token without worker scopes cannot claim; project worker can.
    let bad_token = "atr_agt_TEST_not_a_registered_worker_token_0123456789";
    let bad_claim = claim_generation(&app, bad_token, Uuid::now_v7()).await;
    assert_eq!(bad_claim.0, StatusCode::UNAUTHORIZED);
    let version: String = sqlx::query_scalar("SHOW server_version")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let port = reqwest::Url::parse(db.url())
        .ok()
        .and_then(|url| url.port());
    eprintln!("Design preview persistence: PostgreSQL {version}, client port {port:?}");
    let other_token = create_agent_token(
        &app.pool,
        outsider_id,
        project_b,
        &["worker:register", "worker:claim"],
    )
    .await;
    register_worker_with_kinds(
        &app,
        &other_token,
        "p909-other-project",
        &["design.generate", "design.render"],
    )
    .await;
    let diagnostics = || async {
        let response = send_json(
            &app,
            Method::GET,
            &study_child_url(project, study, "/generations"),
            member_session.read_headers(),
            None,
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body["items"][0]["metadata"]["availability"].clone()
    };
    assert_eq!(
        diagnostics().await,
        json!({"generation":"no_generation_worker", "static_html_renderer":false})
    );

    let token = create_agent_token(
        &app.pool,
        manager,
        project,
        &[
            "worker:register",
            "worker:heartbeat",
            "worker:claim",
            "worker:lease",
            "worker:events",
            "worker:result",
        ],
    )
    .await;
    let worker_id = register_generation_worker(&app, &token).await;
    // Independent static generation does not require the external design.render binary.
    assert_eq!(diagnostics().await["generation"], "awaiting_claim");
    for (online, expected) in [(false, "opencode_offline"), (true, "awaiting_claim")] {
        let response = send_json(
            &app,
            Method::POST,
            "/api/v1/worker/heartbeat",
            worker_headers(&token),
            Some(&json!({
                "worker_id": worker_id, "status": "idle", "active_leases": [],
                "load": { "used_slots": 0, "capacity_slots": 1 },
                "version": "0.1.0", "build_commit": "abc1234",
                "capabilities_digest": "sha256:p909-design",
                "opencode_live": {
                    "online": online, "sessions": [], "message": "Probe fixture",
                    "probed_at": "2026-12-15T12:35:00.000Z"
                }
            })),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(
            diagnostics().await,
            json!({
                "generation": expected, "static_html_renderer": false
            })
        );
    }
    let (status, body, text) = claim_generation(&app, &token, worker_id).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let command = body["command"].clone();
    assert_eq!(command["kind"], "design.generate");
    assert_eq!(command["command_id"], json!(command_id.to_string()));
    assert!(command.get("task_id").is_none());
    assert_eq!(command["payload"]["visual_evidence"], json!([]));
    assert_eq!(
        command["payload"]["brief"],
        json!(dispatched_payload["brief"])
    );
    let lease_id = command["lease_id"].as_str().expect("lease").to_owned();
    let lease_token = command["lease_token"]
        .as_str()
        .expect("lease token")
        .to_owned();
    let started_at = command["issued_at"].as_str().expect("issued");

    // Worker streams a redacted event (with a secret sentinel) then uploads sanitized previews.
    let events_body = json!({
        "worker_id": worker_id.to_string(),
        "lease_id": lease_id,
        "lease_token": lease_token,
        "events": [{
            "worker_seq": 1,
            "type": "run.progress",
            "occurred_at": p406::wire_ts_now(),
            "payload": {"percent": 50, "message": format!("running {SECRET_SENTINEL}")}
        }]
    });
    let events_response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/commands/{command_id}/events"),
        worker_headers(&token),
        Some(&events_body),
    )
    .await;
    assert_eq!(
        events_response.status,
        StatusCode::OK,
        "{}",
        events_response.text
    );

    // Lease-bound upload rejects a stale token before accepting valid uploads.
    let invalid_upload_parts = vec![
        p207::file_part(
            "file",
            Some("bad.html"),
            Some("text/html"),
            b"<html></html>",
        ),
        p207::text_part("kind", "preview_html"),
        p207::text_part("command_id", &command_id.to_string()),
        p207::text_part("lease_id", &lease_id),
        p207::text_part("lease_token", "wrong-lease-token"),
    ];
    let (content_type, upload_body) = p207::multipart_request_body(&invalid_upload_parts);
    let mut upload_headers = bearer_headers(&token);
    upload_headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&content_type).expect("content type"),
    );
    let rejected_upload = send(
        &app,
        Method::POST,
        "/api/v1/worker/artifacts",
        upload_headers,
        Some(upload_body),
    )
    .await;
    assert_eq!(
        rejected_upload.status,
        StatusCode::CONFLICT,
        "{}",
        rejected_upload.text
    );

    let uploads = upload_variant_previews(&app, &token, &command).await;
    let isolated_ref = format!("atrium/task-design-{}", job_row.get::<Uuid, _>("id"));
    let isolated_commit = "1234567890abcdef1234567890abcdef12345678";
    let source_commit = "abcdef1234567890abcdef1234567890abcdef12";
    let result = manifest_result(
        &command,
        &uploads,
        source_commit,
        &isolated_ref,
        isolated_commit,
    );
    let finished = p406::wire_ts_now();
    let result_body = json!({
        "worker_id": worker_id.to_string(),
        "lease_id": lease_id,
        "lease_token": lease_token,
        "idempotency_key": format!("result:{command_id}:1"),
        "status": "succeeded",
        "started_at": started_at,
        "finished_at": finished,
        "result": result,
        "artifacts": []
    });
    let result_response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/commands/{command_id}/result"),
        worker_headers(&token),
        Some(&result_body),
    )
    .await;
    assert_eq!(
        result_response.status,
        StatusCode::OK,
        "{}",
        result_response.text
    );

    // Persisted job/variants/study/round state.
    let job_after = sqlx::query(
        "SELECT state, infrastructure_attempts, task_attempts, failure_code, failure_message, \
                isolated_ref, isolated_commit, result_manifest IS NOT NULL AS has_manifest \
         FROM design_generation_jobs WHERE id = $1",
    )
    .bind(job_row.get::<Uuid, _>("id"))
    .fetch_one(&app.pool)
    .await
    .expect("job after success");
    assert_eq!(job_after.get::<String, _>("state"), "succeeded");
    assert_eq!(job_after.get::<i32, _>("infrastructure_attempts"), 0);
    assert_eq!(job_after.get::<i32, _>("task_attempts"), 0);
    assert_eq!(job_after.get::<Option<String>, _>("failure_code"), None);
    assert_eq!(job_after.get::<Option<String>, _>("failure_message"), None);
    assert_eq!(
        job_after.get::<Option<String>, _>("isolated_ref"),
        Some(isolated_ref.clone())
    );
    assert_eq!(
        job_after.get::<Option<String>, _>("isolated_commit"),
        Some(isolated_commit.to_owned())
    );
    assert!(job_after.get::<bool, _>("has_manifest"));

    let study_after: (String, String, String) =
        sqlx::query_as("SELECT state, status, generation_state FROM design_studies WHERE id = $1")
            .bind(study)
            .fetch_one(&app.pool)
            .await
            .expect("study after");
    assert_eq!(
        study_after,
        (
            "variants_ready".to_owned(),
            "awaiting_decision".to_owned(),
            "succeeded".to_owned()
        )
    );
    let round_state: String = sqlx::query_scalar(
        "SELECT state FROM design_rounds WHERE study_id = $1 ORDER BY round_number DESC LIMIT 1",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .expect("round state");
    assert_eq!(round_state, "ready");
    let task_count_after: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tasks WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("task count");
    assert_eq!(task_count_after, 0);

    let variants = send_json(
        &app,
        Method::GET,
        &study_child_url(project, study, "/variants"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(variants.status, StatusCode::OK, "{}", variants.text);
    let items = variants.body["items"].as_array().expect("variants");
    assert_eq!(items.len(), 3);
    for item in items {
        assert_eq!(item["state"], "ready");
        assert_eq!(item["status"], "ready");
        assert_eq!(item["renderer_adapter"], "static-html");
        assert!(item["preview_artifact_id"].is_string());
        assert_eq!(
            item["metadata"]["generation_job_id"],
            json!(job_row.get::<Uuid, _>("id").to_string())
        );
        assert_eq!(item["metadata"]["isolated_ref"], json!(isolated_ref));
        assert_eq!(item["metadata"]["isolated_commit"], json!(isolated_commit));
        assert_eq!(item["metadata"]["source_ref"], json!("dev"));
    }
    let first_variant_id = items[0]["id"].as_str().expect("variant id").to_owned();
    let first_variant_key = items[0]["variant_key"]
        .as_str()
        .expect("variant key")
        .to_owned();

    // Generated preview artifact is served through the sanitized preview pipeline.
    let preview = send(
        &app,
        Method::GET,
        &format!("/api/v1/design/variants/{first_variant_id}/preview"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(preview.status, StatusCode::OK, "{}", preview.text);
    assert_eq!(preview.header("x-atrium-preview-state"), Some("available"));
    assert!(
        preview
            .text
            .contains(&format!("{first_variant_key} checkout concept"))
    );
    assert!(!preview.text.contains("<script"));

    // Re-open through real loopback HTTP using fresh requests against the persisted rows.
    let outsider = p207::login(&app, "p406-outsider@example.test").await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let router = app.router.clone();
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let url = format!("{origin}/api/v1/design/variants/{first_variant_id}/preview");
    let descriptor: Value = http
        .get(format!("{url}/descriptor"))
        .headers(member_session.read_headers())
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(descriptor["artifact_id"], items[0]["preview_artifact_id"]);
    assert_eq!(descriptor["state"], "available");
    let restored = http
        .get(&url)
        .headers(member_session.read_headers())
        .send()
        .await
        .unwrap();
    assert_eq!(
        restored.headers()["content-type"],
        "text/html; charset=utf-8"
    );
    assert_eq!(restored.bytes().await.unwrap().as_ref(), preview.bytes);
    let raster = http
        .get(format!("{origin}/api/v1/artifacts/{screenshot_id}/preview"))
        .headers(member_session.read_headers())
        .send()
        .await
        .unwrap();
    assert_eq!(raster.headers()["content-type"], "image/png");
    assert_eq!(raster.bytes().await.unwrap().as_ref(), png);
    for path in [
        url,
        format!("{origin}/api/v1/artifacts/{screenshot_id}/preview"),
    ] {
        let denied = http
            .get(path)
            .headers(outsider.read_headers())
            .send()
            .await
            .unwrap();
        assert_eq!(denied.status(), StatusCode::NOT_FOUND);
    }
    server.abort();

    // Human selection works on generated variants; no merge command is enqueued.
    let decision = decide(
        &app,
        member_session.mutation_headers(),
        project,
        study,
        &CreateDesignDecisionRequest {
            expected_variant_revision: None,
            decision: DesignDecisionKind::ApproveVariant,
            variant_id: Some(
                atrium_contracts::ids::DesignVariantId::parse(&first_variant_id).expect("id"),
            ),
            feedback: Some("Ship concept A".to_owned()),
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
    let merge_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE project_id = $1 AND kind = 'merge_run'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("merge count");
    assert_eq!(merge_commands, 0);

    // Events and audit include generation lifecycle and redact the secret sentinel.
    let event_types: Vec<String> =
        sqlx::query_scalar("SELECT DISTINCT type FROM events WHERE project_id = $1 ORDER BY type")
            .bind(project)
            .fetch_all(&app.pool)
            .await
            .expect("event types");
    for expected in [
        "design.generation_requested",
        "design.generation_started",
        "design.generation_completed",
        "design.variant_ready",
        "design.round_ready",
        "run.progress",
    ] {
        assert!(
            event_types.iter().any(|value| value == expected),
            "missing event {expected}: {event_types:?}"
        );
    }
    assert_generation_event_payloads_conformant(
        &app,
        project,
        &[
            "design.generation_requested",
            "design.generation_started",
            "design.generation_completed",
        ],
    )
    .await;
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'design.generate.completed'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("audit count");
    assert_eq!(audits, 1);
    assert_no_secret_anywhere(&app, project).await;

    // Idempotent completion replay returns replayed without duplicate variants.
    let replay = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/commands/{command_id}/result"),
        worker_headers(&token),
        Some(&result_body),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    let variant_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM design_variants WHERE study_id = $1")
            .bind(study)
            .fetch_one(&app.pool)
            .await
            .expect("variant count");
    assert_eq!(variant_count, 3);

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn generation_failures_redact_classify_retry_and_preserve_task_attempts() {
    let Some(db) = migrated_test_db_or_skip(
        "generation_failures_redact_classify_retry_and_preserve_task_attempts",
    )
    .await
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
        _viewer_session,
        _tester_session,
    ) = p406::seed_design_project(&app).await;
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
    let worker_id = register_generation_worker(&app, &token).await;

    let created = create_study(
        &app,
        &member_session,
        project,
        "Failure pipeline study",
        Some("Exercise generation failure classification."),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let study = Uuid::parse_str(created.body["id"].as_str().expect("study")).expect("uuid");
    assert!(created.body["task_id"].is_null());
    tick(&app).await;
    let (status, body, text) = claim_generation(&app, &token, worker_id).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let command = body["command"].clone();
    let command_id = command["command_id"].as_str().expect("command").to_owned();
    let lease_id = command["lease_id"].as_str().expect("lease").to_owned();
    let lease_token = command["lease_token"]
        .as_str()
        .expect("lease token")
        .to_owned();
    let job_id: Uuid =
        sqlx::query_scalar("SELECT id FROM design_generation_jobs WHERE study_id = $1")
            .bind(study)
            .fetch_one(&app.pool)
            .await
            .expect("job id");

    // Stream a secret sentinel event, then fail with an infrastructure-shaped OpenCode offline
    // error containing the secret in its message.
    let events_body = json!({
        "worker_id": worker_id.to_string(),
        "lease_id": lease_id,
        "lease_token": lease_token,
        "events": [{
            "worker_seq": 1,
            "type": "run.log",
            "occurred_at": p406::wire_ts_now(),
            "payload": {"message": format!("offline token {SECRET_SENTINEL}")}
        }]
    });
    let _ = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/commands/{command_id}/events"),
        worker_headers(&token),
        Some(&events_body),
    )
    .await;
    let failure_body = json!({
        "worker_id": worker_id.to_string(),
        "lease_id": lease_id,
        "lease_token": lease_token,
        "idempotency_key": format!("result:{command_id}:1"),
        "status": "failed",
        "started_at": command["issued_at"],
        "finished_at": p406::wire_ts_now(),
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
        &app,
        Method::POST,
        &format!("/api/v1/worker/commands/{command_id}/result"),
        worker_headers(&token),
        Some(&failure_body),
    )
    .await;
    assert_eq!(failed.status, StatusCode::OK, "{}", failed.text);

    let job_failed = sqlx::query(
        "SELECT state, failure_class, failure_code, failure_message, retryable, \
                infrastructure_attempts, task_attempts \
         FROM design_generation_jobs WHERE id = $1",
    )
    .bind(job_id)
    .fetch_one(&app.pool)
    .await
    .expect("failed job");
    assert_eq!(job_failed.get::<String, _>("state"), "failed");
    assert_eq!(
        job_failed.get::<String, _>("failure_class"),
        "infrastructure"
    );
    assert_eq!(
        job_failed.get::<String, _>("failure_code"),
        "opencode_offline"
    );
    assert_eq!(job_failed.get::<i32, _>("infrastructure_attempts"), 1);
    assert_eq!(job_failed.get::<i32, _>("task_attempts"), 0);
    assert!(job_failed.get::<bool, _>("retryable"));
    let message: String = job_failed.get("failure_message");
    assert!(!message.contains(SECRET_SENTINEL));
    assert!(message.contains("[REDACTED]"));

    let study_failed = sqlx::query(
        "SELECT state, status, generation_state, generation_failure_class, \
                generation_failure_code, generation_failure_message, generation_retryable \
         FROM design_studies WHERE id = $1",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .expect("failed study");
    assert_eq!(study_failed.get::<String, _>("state"), "generation_failed");
    assert_eq!(study_failed.get::<String, _>("status"), "failed");
    assert_eq!(study_failed.get::<String, _>("generation_state"), "failed");
    assert_eq!(
        study_failed.get::<String, _>("generation_failure_class"),
        "infrastructure"
    );
    assert_eq!(
        study_failed.get::<String, _>("generation_failure_code"),
        "opencode_offline"
    );
    let study_message: Option<String> = study_failed.get("generation_failure_message");
    assert!(
        study_message
            .as_deref()
            .is_some_and(|value| !value.contains(SECRET_SENTINEL) && value.contains("[REDACTED]"))
    );
    assert!(study_failed.get::<bool, _>("generation_retryable"));
    let failed_url =
        format!("/api/v1/projects/{project}/design/studies?status=failed&q=Failure&limit=1");
    let failed_list = send_json(
        &app,
        Method::GET,
        &failed_url,
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(failed_list.status, StatusCode::OK, "{}", failed_list.text);
    assert_eq!(failed_list.body["items"][0]["id"], json!(study));
    assert_eq!(failed_list.body["items"][0]["state"], "generation_failed");
    assert_eq!(failed_list.body["items"][0]["generation_retryable"], true);
    assert!(!failed_list.text.contains(SECRET_SENTINEL));
    let task_count_after_failure: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tasks WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("task count");
    assert_eq!(task_count_after_failure, 0);

    // Job endpoint exposes the visible redacted failed state.
    let job_view = send_json(
        &app,
        Method::GET,
        &study_child_url(project, study, &format!("/generations/{job_id}")),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(job_view.status, StatusCode::OK, "{}", job_view.text);
    assert_eq!(job_view.body["state"], "failed");
    assert_eq!(job_view.body["failure_class"], "infrastructure");
    assert_eq!(job_view.body["retryable"], true);
    assert_eq!(job_view.body["infrastructure_attempts"], 1);
    assert_eq!(job_view.body["task_attempts"], 0);
    assert!(!job_view.text.contains(SECRET_SENTINEL));

    // Retry endpoint requires write permission and queues for supervisor dispatch.
    let viewer_headers = HeaderMap::new();
    let unauth_retry = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study, &format!("/generations/{job_id}/retry")),
        viewer_headers,
        Some(&json!({})),
    )
    .await;
    unauth_retry.assert_error(StatusCode::UNAUTHORIZED, "auth_required");
    let pat_read = p207::create_pat(
        &app.pool,
        member,
        &[project],
        &["design:read"],
        false,
        "p909-read",
    )
    .await;
    let read_retry = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study, &format!("/generations/{job_id}/retry")),
        pat_headers(&pat_read),
        Some(&json!({})),
    )
    .await;
    read_retry.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let retry = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study, &format!("/generations/{job_id}/retry")),
        member_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(retry.status, StatusCode::OK, "{}", retry.text);
    assert_eq!(retry.body["job"]["state"], "queued");
    assert_eq!(retry.body["study"]["state"], "generating");
    assert_eq!(retry.body["study"]["generation_state"], "queued");
    let after_retry = send_json(
        &app,
        Method::GET,
        &failed_url,
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(after_retry.status, StatusCode::OK, "{}", after_retry.text);
    assert_eq!(after_retry.body["items"], json!([]));
    let generating = send_json(
        &app,
        Method::GET,
        &failed_url.replace("status=failed", "status=generating"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(generating.body["items"][0]["id"], json!(study));

    // Supervisor dispatches a second command attempt; worker succeeds with 3 variants.
    tick(&app).await;
    let command_rows = sqlx::query(
        "SELECT id, status, idempotency_key FROM worker_commands \
         WHERE project_id = $1 AND kind = 'design.generate' ORDER BY created_at ASC, id ASC",
    )
    .bind(project)
    .fetch_all(&app.pool)
    .await
    .expect("commands");
    assert_eq!(command_rows.len(), 2);
    assert_eq!(
        command_rows[1].get::<String, _>("idempotency_key"),
        format!("design.generate:{job_id}:attempt:2")
    );
    assert_eq!(command_rows[1].get::<String, _>("status"), "queued");
    let (status, body, text) = claim_generation(&app, &token, worker_id).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let command2 = body["command"].clone();
    assert_eq!(command2["attempt"], 2);
    let command2_id = command2["command_id"]
        .as_str()
        .expect("command2 id")
        .to_owned();
    let uploads = upload_variant_previews(&app, &token, &command2).await;
    let source_commit = "abcdef1234567890abcdef1234567890abcdef12";
    let result2 = manifest_result(
        &command2,
        &uploads,
        source_commit,
        &format!("atrium/task-design-{job_id}"),
        "2222222222222222222222222222222222222222",
    );
    let started2 = command2["issued_at"].as_str().expect("started");
    let result2_body = json!({
        "worker_id": worker_id.to_string(),
        "lease_id": command2["lease_id"],
        "lease_token": command2["lease_token"],
        "idempotency_key": format!("result:{command2_id}:1"),
        "status": "succeeded",
        "started_at": started2,
        "finished_at": p406::wire_ts_now(),
        "result": result2,
        "artifacts": []
    });
    let succeeded = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/commands/{command2_id}/result"),
        worker_headers(&token),
        Some(&result2_body),
    )
    .await;
    assert_eq!(succeeded.status, StatusCode::OK, "{}", succeeded.text);
    let job_success = sqlx::query(
        "SELECT state, infrastructure_attempts, task_attempts, retryable FROM design_generation_jobs WHERE id = $1",
    )
    .bind(job_id)
    .fetch_one(&app.pool)
    .await
    .expect("job success");
    assert_eq!(job_success.get::<String, _>("state"), "succeeded");
    assert_eq!(job_success.get::<i32, _>("infrastructure_attempts"), 1);
    assert_eq!(job_success.get::<i32, _>("task_attempts"), 0);
    assert!(!job_success.get::<bool, _>("retryable"));
    let task_count_after_success: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tasks WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("task count");
    assert_eq!(task_count_after_success, 0);
    let variant_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM design_variants WHERE study_id = $1")
            .bind(study)
            .fetch_one(&app.pool)
            .await
            .expect("variants");
    assert_eq!(variant_count, 3);

    // Replay same successful result: idempotent, no duplicate variants/events.
    let replay = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/commands/{command2_id}/result"),
        worker_headers(&token),
        Some(&result2_body),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    let variant_count_after: i64 =
        sqlx::query_scalar("SELECT count(*) FROM design_variants WHERE study_id = $1")
            .bind(study)
            .fetch_one(&app.pool)
            .await
            .expect("variants");
    assert_eq!(variant_count_after, 3);

    // Audit/events remain redacted.
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action IN ('design.generate.failed', 'design.generate.retried', 'design.generate.completed')",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("audit count");
    assert_eq!(audits, 3);
    assert_no_secret_anywhere(&app, project).await;

    // Task-attributable generation failure increments only task_attempts (never task attempts_used)
    // and becomes non-retryable after the bounded budget is exhausted.
    let second = create_study(
        &app,
        &member_session,
        project,
        "Task failure study",
        Some("Exercise task-attributable generation failure."),
    )
    .await;
    let second_study = Uuid::parse_str(second.body["id"].as_str().expect("study")).expect("uuid");
    assert!(second.body["task_id"].is_null());
    for attempt in 1..=2 {
        tick(&app).await;
        let (status, body, text) = claim_generation(&app, &token, worker_id).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        let command = body["command"].clone();
        let cmd_id = command["command_id"].as_str().expect("cmd").to_owned();
        let failure = json!({
            "worker_id": worker_id.to_string(),
            "lease_id": command["lease_id"],
            "lease_token": command["lease_token"],
            "idempotency_key": format!("result:{cmd_id}:1"),
            "status": "failed",
            "started_at": command["issued_at"],
            "finished_at": p406::wire_ts_now(),
            "error": {
                "code": "opencode_failed",
                "classification": "task",
                "retryable": true,
                "message": format!("Agent generation failed {SECRET_SENTINEL}"),
                "details": {}
            },
            "artifacts": []
        });
        let failed = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/worker/commands/{cmd_id}/result"),
            worker_headers(&token),
            Some(&failure),
        )
        .await;
        assert_eq!(failed.status, StatusCode::OK, "{}", failed.text);
        let job = sqlx::query(
            "SELECT state, failure_class, retryable, infrastructure_attempts, task_attempts \
             FROM design_generation_jobs WHERE study_id = $1",
        )
        .bind(second_study)
        .fetch_one(&app.pool)
        .await
        .expect("task failure job");
        assert_eq!(job.get::<String, _>("failure_class"), "task_attributable");
        assert_eq!(job.get::<i32, _>("infrastructure_attempts"), 0);
        assert_eq!(job.get::<i32, _>("task_attempts"), attempt);
        assert_eq!(job.get::<bool, _>("retryable"), attempt == 1);
        if attempt == 1 {
            let job_id: Uuid =
                sqlx::query_scalar("SELECT id FROM design_generation_jobs WHERE study_id = $1")
                    .bind(second_study)
                    .fetch_one(&app.pool)
                    .await
                    .expect("job id");
            let retry = send_json(
                &app,
                Method::POST,
                &study_child_url(
                    project,
                    second_study,
                    &format!("/generations/{job_id}/retry"),
                ),
                member_session.mutation_headers(),
                Some(&json!({})),
            )
            .await;
            assert_eq!(retry.status, StatusCode::OK, "{}", retry.text);
        }
    }
    let exhausted_study: String =
        sqlx::query_scalar("SELECT state FROM design_studies WHERE id = $1")
            .bind(second_study)
            .fetch_one(&app.pool)
            .await
            .expect("study");
    assert_eq!(exhausted_study, "generation_failed");
    let task_count_after_exhaustion: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tasks WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("task count");
    assert_eq!(task_count_after_exhaustion, 0);
    assert_no_secret_anywhere(&app, project).await;

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn generation_lease_expiry_is_infrastructure_and_brief_edit_cancels_pending_generation() {
    let Some(db) = migrated_test_db_or_skip(
        "generation_lease_expiry_is_infrastructure_and_brief_edit_cancels_pending_generation",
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
        project_b,
        _owner_session,
        _manager_session,
        member_session,
        _viewer_session,
        _tester_session,
    ) = p406::seed_design_project(&app).await;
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
    let worker_id = register_generation_worker(&app, &token).await;

    // Project isolation: a worker token scoped only to project B cannot claim project A's job.
    let token_b = create_agent_token(
        &app.pool,
        manager,
        project_b,
        &[
            "worker:register",
            "worker:claim",
            "worker:lease",
            "worker:events",
            "worker:result",
        ],
    )
    .await;
    let worker_b = register_generation_worker(&app, &token_b).await;

    let created = create_study(
        &app,
        &member_session,
        project,
        "Lease expiry study",
        Some("Expire a generation lease."),
    )
    .await;
    let study = Uuid::parse_str(created.body["id"].as_str().expect("study")).expect("uuid");
    assert!(created.body["task_id"].is_null());
    tick(&app).await;

    let (status, _body, text) = claim_generation(&app, &token_b, worker_b).await;
    assert_eq!(
        status,
        StatusCode::NO_CONTENT,
        "cross-project worker claimed: {text}"
    );
    let (status, body, text) = claim_generation(&app, &token, worker_id).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let command = body["command"].clone();
    let command_id = command["command_id"].as_str().expect("command").to_owned();
    let job_id: Uuid =
        sqlx::query_scalar("SELECT id FROM design_generation_jobs WHERE study_id = $1")
            .bind(study)
            .fetch_one(&app.pool)
            .await
            .expect("job id");

    // Recovery must also work when there are no workers left to claim another command.
    sqlx::query(
        "UPDATE worker_commands SET lease_expires_at = now() - interval '1 minute' WHERE id = $1",
    )
    .bind(Uuid::parse_str(&command_id).expect("cmd uuid"))
    .execute(&app.pool)
    .await
    .expect("expire lease");
    support::db::assert_busy_expiry_deferred(
        &app.pool, Uuid::parse_str(&command_id).unwrap(), OffsetDateTime::now_utc(), &[
            "SELECT id FROM design_generation_jobs WHERE command_id=$1 FOR UPDATE",
            "SELECT id FROM design_studies WHERE id=(SELECT study_id FROM design_generation_jobs WHERE command_id=$1) FOR UPDATE",
            "SELECT id FROM budget_reservations WHERE design_generation_job_id=(SELECT id FROM design_generation_jobs WHERE command_id=$1) FOR UPDATE",
        ]).await;
    let queue = atrium_server::queue::QueueService::new(app.pool.clone());
    queue
        .recover_expired(OffsetDateTime::now_utc())
        .await
        .expect("supervisor recovery");
    let recovered: String =
        sqlx::query_scalar("SELECT state FROM design_generation_jobs WHERE id = $1")
            .bind(job_id)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(
        recovered, "failed",
        "recovery must not require another worker"
    );
    let (status, _body, _text) = claim_generation(&app, &token, worker_id).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let job = sqlx::query(
        "SELECT state, failure_class, failure_code, infrastructure_attempts, task_attempts, retryable \
         FROM design_generation_jobs WHERE id = $1",
    )
    .bind(job_id)
    .fetch_one(&app.pool)
    .await
    .expect("expired job");
    assert_eq!(job.get::<String, _>("state"), "failed");
    assert_eq!(job.get::<String, _>("failure_class"), "infrastructure");
    assert_eq!(job.get::<String, _>("failure_code"), "lease_expired");
    assert_eq!(job.get::<i32, _>("infrastructure_attempts"), 1);
    assert_eq!(job.get::<i32, _>("task_attempts"), 0);
    assert!(job.get::<bool, _>("retryable"));
    let study_state: (String, String) =
        sqlx::query_as("SELECT state, status FROM design_studies WHERE id = $1")
            .bind(study)
            .fetch_one(&app.pool)
            .await
            .expect("study");
    assert_eq!(
        study_state,
        ("generation_failed".to_owned(), "failed".to_owned())
    );
    let task_count_after_lease_expiry: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tasks WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("task count");
    assert_eq!(task_count_after_lease_expiry, 0);

    // Editing the brief cancels a queued automatic generation job/command.
    let second = create_study(
        &app,
        &member_session,
        project,
        "Brief edit cancel study",
        Some("Initial brief for cancellation."),
    )
    .await;
    let second_study = Uuid::parse_str(second.body["id"].as_str().expect("study")).expect("uuid");
    let edited = p406::update_brief(
        &app,
        &member_session,
        project,
        second_study,
        json!({"brief": "Edited brief cancels the previous generation."}),
        None,
    )
    .await;
    assert_eq!(edited.status, StatusCode::OK, "{}", edited.text);
    assert_eq!(edited.body["state"], "draft");
    let cancelled_job: (String, String) = sqlx::query_as(
        "SELECT state, failure_code FROM design_generation_jobs WHERE study_id = $1",
    )
    .bind(second_study)
    .fetch_one(&app.pool)
    .await
    .expect("cancelled job");
    assert_eq!(
        cancelled_job,
        ("cancelled".to_owned(), "cancelled".to_owned())
    );

    // Explicit render request supersedes pending generation and queues only design.render.
    let third = create_study(
        &app,
        &member_session,
        project,
        "Explicit render supersedes generation",
        Some("Brief for explicit render."),
    )
    .await;
    let third_study = Uuid::parse_str(third.body["id"].as_str().expect("study")).expect("uuid");
    let render = request_render(
        &app,
        member_session.mutation_headers(),
        project,
        third_study,
        &p406::render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev"),
        Some(&format!("p909-render-{}", Uuid::now_v7())),
    )
    .await;
    assert_eq!(render.status, StatusCode::OK, "{}", render.text);
    let third_job: String = sqlx::query_scalar(
        "SELECT state FROM design_generation_jobs WHERE study_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(third_study)
    .fetch_one(&app.pool)
    .await
    .expect("third job");
    assert_eq!(third_job, "cancelled");
    let pending_generation: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE project_id = $1 AND kind = 'design.generate' AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("pending gen");
    assert_eq!(pending_generation, 0);

    assert_no_secret_anywhere(&app, project).await;
    db.cleanup().await.expect("cleanup");
}

// Match the task-backed drafts preserved by the 0045 upgrade, before automatic generation.
async fn legacy_draft(app: &TestApp, project: Uuid, author: Uuid, brief: &str) -> (Uuid, Uuid) {
    let task = Uuid::now_v7();
    let study = Uuid::now_v7();
    sqlx::query(
        "WITH legacy AS (INSERT INTO tasks (id, project_id, kind, title, created_by) \
         VALUES ($1, $2, 'design_study', 'Legacy design', $3) RETURNING id) \
         INSERT INTO design_studies (id, project_id, task_id, title, brief, created_by) \
         SELECT $4, $2, id, 'Legacy draft', $5, $3 FROM legacy",
    )
    .bind(task)
    .bind(project)
    .bind(author)
    .bind(study)
    .bind(brief)
    .execute(&app.pool)
    .await
    .unwrap();
    (study, task)
}

#[tokio::test]
async fn legacy_draft_generation_creates_round_one_while_paused() {
    check_legacy_draft_generation(None).await;
}

#[tokio::test]
async fn legacy_draft_generation_reuses_existing_round_on_restricted_loop() {
    check_legacy_draft_generation(Some(Uuid::now_v7())).await;
}

async fn check_legacy_draft_generation(existing_round: Option<Uuid>) {
    let Some(db) = migrated_test_db_or_skip("legacy_draft_generation").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, member, _, _, _, project, _, _, session, writer, ..) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let brief = format!("Checkout {SECRET_SENTINEL}");
    let (study, task) = legacy_draft(&app, project, manager, &brief).await;
    let loop_url = format!("/api/v1/projects/{project}/loop");
    let paused = send_json(
        &app,
        Method::POST,
        &format!("{loop_url}/pause"),
        session.mutation_headers(),
        Some(&json!({"expected_revision":1})),
    )
    .await;
    assert_eq!(paused.status, StatusCode::OK);
    if let Some(round) = existing_round {
        sqlx::query(
            "INSERT INTO design_rounds (id, study_id, round_number, brief_snapshot) \
             VALUES ($1, $2, 1, 'Original snapshot')",
        )
        .bind(round)
        .bind(study)
        .execute(&app.pool)
        .await
        .unwrap();
        let selected = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO tasks (id, project_id, title, role_key, status) \
             VALUES ($1, $2, 'Isolated repair', 'programmer', 'ready')",
        )
        .bind(selected)
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
        let deadline = atrium_contracts::time::Timestamp::from_unix_millis(
            (OffsetDateTime::now_utc().unix_timestamp() + 1800) * 1000,
        )
        .unwrap();
        let restricted = send_json(
            &app,
            Method::POST,
            &format!("{loop_url}/resume"),
            session.mutation_headers(),
            Some(&json!({"expected_revision":2,"only_task_id":selected,"deadline_at":deadline})),
        )
        .await;
        assert_eq!(restricted.status, StatusCode::OK);
    }

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let path = study_child_url(project, study, "/generations");
    let url = format!("http://{}{path}", listener.local_addr().unwrap());
    let router = app.router.clone();
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let narrow = p207::create_pat(
        &app.pool,
        member,
        &[project],
        &["design:write", "capture:read", "artifact:read"],
        false,
        "missing task read",
    )
    .await;
    let submit = |headers, revision| {
        http.post(&url)
            .headers(with_idempotency(headers, "legacy-generation"))
            .json(&json!({"expected_revision":revision,"variant_count":3}))
            .send()
    };
    for (headers, revision, status) in [
        (pat_headers(&narrow), 1, StatusCode::FORBIDDEN),
        (writer.read_headers(), 1, StatusCode::FORBIDDEN),
        (writer.mutation_headers(), 9, StatusCode::CONFLICT),
    ] {
        let denied = submit(headers, revision).await.unwrap();
        assert_eq!(denied.status(), status);
        assert!(!denied.text().await.unwrap().contains("Checkout"));
    }
    let before: i64 = sqlx::query_scalar("SELECT count(*) FROM design_rounds WHERE study_id=$1")
        .bind(study)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(before, i64::from(existing_round.is_some()));

    // A retry can arrive before the first response. Both requests carry the original revision.
    let (a, b) = tokio::join!(
        submit(writer.mutation_headers(), 1),
        submit(writer.mutation_headers(), 1)
    );
    let first: Value = a.unwrap().error_for_status().unwrap().json().await.unwrap();
    let second: Value = b.unwrap().error_for_status().unwrap().json().await.unwrap();
    assert_ne!(first["replayed"], second["replayed"]);
    assert_eq!(first["job"]["id"], second["job"]["id"]);
    let job: Uuid = serde_json::from_value(first["job"]["id"].clone()).unwrap();
    assert_eq!(first["study"]["id"], json!(study));
    assert_eq!(first["study"]["revision"], 2);
    assert_eq!(first["study"]["state"], "generating");
    assert_eq!(first["study"]["task_id"], json!(task));
    assert_eq!(first["job"]["task_id"], json!(task));
    assert_eq!(first["job"]["variants"].as_array().unwrap().len(), 3);
    let replay = submit(pat_headers(&narrow), 1).await.unwrap();
    assert_eq!(replay.status(), StatusCode::FORBIDDEN);
    server.abort();

    tick(&app).await;
    assert_eq!(
        claim_generation(&app, &token, worker).await.0,
        StatusCode::NO_CONTENT
    );
    let rounds: Vec<(Uuid, i32, String)> = sqlx::query_as(
        "SELECT id, round_number, brief_snapshot FROM design_rounds WHERE study_id=$1",
    )
    .bind(study)
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(rounds.len(), 1);
    let (round, number, snapshot) = &rounds[0];
    assert_eq!(*number, 1);
    assert_eq!(first["study"]["active_round_id"], json!(round));
    assert_eq!(first["job"]["round_id"], json!(round));
    if let Some(original) = existing_round {
        assert_eq!(*round, original);
        assert_eq!(snapshot, "Original snapshot");
    } else {
        assert!(snapshot.starts_with("Checkout ") && !snapshot.contains(SECRET_SENTINEL));
    }
    let jobs: Vec<(Uuid, String, Option<Uuid>, i64)> = sqlx::query_as(
        "SELECT j.id, j.state, j.command_id, \
         (SELECT count(*) FROM budget_reservations WHERE design_generation_job_id=j.id) \
         FROM design_generation_jobs j WHERE j.study_id=$1",
    )
    .bind(study)
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(jobs, [(job, "queued".to_owned(), None, 0)]);
    assert_no_secret_anywhere(&app, project).await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn legacy_draft_generation_rejects_empty_brief_without_initializing_round() {
    let Some(db) = migrated_test_db_or_skip("legacy_empty_brief").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, session, _, _, _) =
        p406::seed_design_project(&app).await;
    let (study, _) = legacy_draft(&app, project, manager, "   ").await;
    let response = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study, "/generations"),
        session.mutation_headers(),
        Some(&json!({"expected_revision":1})),
    )
    .await;
    response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let untouched: bool = sqlx::query_scalar(
        "SELECT state='draft' AND revision=1 AND generation_job_id IS NULL \
         AND NOT EXISTS (SELECT 1 FROM design_rounds WHERE study_id=$1) \
         FROM design_studies WHERE id=$1",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(untouched);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn request_generation_from_variants_ready_creates_new_round_without_variant_key_collision() {
    let Some(db) = migrated_test_db_or_skip(
        "request_generation_from_variants_ready_creates_new_round_without_variant_key_collision",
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
    let worker_id = register_generation_worker(&app, &token).await;

    let created = create_study(
        &app,
        &member_session,
        project,
        "Regeneration study",
        Some("Regenerate variants in a fresh round without key collisions."),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let study = Uuid::parse_str(created.body["id"].as_str().expect("study id")).expect("uuid");
    tick(&app).await;
    let (status, body, text) = claim_generation(&app, &token, worker_id).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let command = body["command"].clone();
    let uploads = upload_variant_previews(&app, &token, &command).await;
    let source_commit = "abcdef1234567890abcdef1234567890abcdef12";
    let first_job_id = command["payload"]["job_id"].as_str().expect("job id");
    let first_result = manifest_result(
        &command,
        &uploads,
        source_commit,
        &format!("atrium/task-design-{first_job_id}"),
        "1111111111111111111111111111111111111111",
    );
    let command_id = command["command_id"].as_str().expect("command id");
    let first_body = json!({
        "worker_id": worker_id.to_string(),
        "lease_id": command["lease_id"],
        "lease_token": command["lease_token"],
        "idempotency_key": format!("result:{command_id}:1"),
        "status": "succeeded",
        "started_at": command["issued_at"],
        "finished_at": p406::wire_ts_now(),
        "result": first_result,
        "artifacts": []
    });
    let first = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/commands/{command_id}/result"),
        worker_headers(&token),
        Some(&first_body),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);

    let first_job: (Uuid, Uuid, i32) = sqlx::query_as(
        "SELECT j.id, j.round_id, r.round_number FROM design_generation_jobs j \
         JOIN design_rounds r ON r.id = j.round_id WHERE j.study_id = $1",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .expect("first job");
    let ready_after_first: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM design_variants WHERE study_id = $1 AND state = 'ready'",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .expect("ready variants");
    assert_eq!(ready_after_first, 3);

    // Human requests regeneration from VariantsReady: a new round is allocated and old variants
    // are superseded so variant_key unique(round_id, variant_key) cannot collide.
    let regenerated = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study, "/generations"),
        member_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(regenerated.status, StatusCode::OK, "{}", regenerated.text);
    assert_eq!(regenerated.body["replayed"], false);
    assert_eq!(regenerated.body["study"]["state"], "generating");
    let second_job_id = Uuid::parse_str(
        regenerated.body["job"]["id"]
            .as_str()
            .expect("second job id"),
    )
    .expect("uuid");
    let second_round_id = Uuid::parse_str(
        regenerated.body["job"]["round_id"]
            .as_str()
            .expect("second round id"),
    )
    .expect("uuid");
    assert_ne!(second_job_id, first_job.0);
    assert_ne!(second_round_id, first_job.1);
    let second_round_number: i32 =
        sqlx::query_scalar("SELECT round_number FROM design_rounds WHERE id = $1")
            .bind(second_round_id)
            .fetch_one(&app.pool)
            .await
            .expect("second round number");
    assert_eq!(second_round_number, first_job.2 + 1);
    let old_round_state: String =
        sqlx::query_scalar("SELECT state FROM design_rounds WHERE id = $1")
            .bind(first_job.1)
            .fetch_one(&app.pool)
            .await
            .expect("old round state");
    assert_eq!(old_round_state, "superseded");
    let superseded_variants: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM design_variants WHERE round_id = $1 AND state = 'superseded'",
    )
    .bind(first_job.1)
    .fetch_one(&app.pool)
    .await
    .expect("superseded variants");
    assert_eq!(superseded_variants, 3);

    tick(&app).await;
    let (status, body, text) = claim_generation(&app, &token, worker_id).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let command2 = body["command"].clone();
    assert_eq!(
        command2["payload"]["round_id"],
        json!(second_round_id.to_string())
    );
    let uploads2 = upload_variant_previews(&app, &token, &command2).await;
    let second_result = manifest_result(
        &command2,
        &uploads2,
        source_commit,
        &format!("atrium/task-design-{second_job_id}"),
        "2222222222222222222222222222222222222222",
    );
    let command2_id = command2["command_id"].as_str().expect("command2 id");
    let second_body = json!({
        "worker_id": worker_id.to_string(),
        "lease_id": command2["lease_id"],
        "lease_token": command2["lease_token"],
        "idempotency_key": format!("result:{command2_id}:1"),
        "status": "succeeded",
        "started_at": command2["issued_at"],
        "finished_at": p406::wire_ts_now(),
        "result": second_result,
        "artifacts": []
    });
    let second = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/commands/{command2_id}/result"),
        worker_headers(&token),
        Some(&second_body),
    )
    .await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.text);

    let total_variants: i64 =
        sqlx::query_scalar("SELECT count(*) FROM design_variants WHERE study_id = $1")
            .bind(study)
            .fetch_one(&app.pool)
            .await
            .expect("total variants");
    assert_eq!(total_variants, 6);
    let new_ready_variants: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM design_variants WHERE round_id = $1 AND state = 'ready'",
    )
    .bind(second_round_id)
    .fetch_one(&app.pool)
    .await
    .expect("new ready variants");
    assert_eq!(new_ready_variants, 3);
    let notified_rounds: Vec<Uuid> = sqlx::query_scalar(
        "SELECT r.id FROM design_rounds r JOIN design_studies s ON s.id=r.study_id
         JOIN notifications n ON n.account_id=s.created_by AND n.project_id=s.project_id
           AND n.dedupe_key='design_decision_pending:' || s.id || ':' || r.id
         WHERE s.id=$1 AND n.kind='design_decision_pending' AND n.round_id IS NULL
           AND n.task_id IS NULL ORDER BY r.round_number",
    )
    .bind(study)
    .fetch_all(&app.pool)
    .await
    .expect("one creator notification per generation round");
    assert_eq!(notified_rounds, [first_job.1, second_round_id]);
    let study_state: String = sqlx::query_scalar("SELECT state FROM design_studies WHERE id = $1")
        .bind(study)
        .fetch_one(&app.pool)
        .await
        .expect("study state");
    assert_eq!(study_state, "variants_ready");
    assert_no_secret_anywhere(&app, project).await;
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn generation_migration_is_embedded_rerunnable_and_preserves_command_kinds() {
    let Some(db) = migrated_test_db_or_skip(
        "generation_migration_is_embedded_rerunnable_and_preserves_command_kinds",
    )
    .await
    else {
        return;
    };
    let versions = atrium_server::db::migrations::embedded_versions();
    assert!(versions.contains(&83));
    sqlx::raw_sql(include_str!("../migrations/0083_design_capture_source.sql"))
        .execute(&app_pool(&db))
        .await
        .expect("rerun 0083_design_capture_source is idempotent");
    assert!(
        versions.contains(&47),
        "0047_design_generation must be embedded"
    );
    assert!(
        versions.contains(&48),
        "0048_design_generation_idempotency must be embedded"
    );
    let migration_sql = include_str!("../migrations/0047_design_generation.sql");
    sqlx::raw_sql(migration_sql)
        .execute(&app_pool(&db))
        .await
        .expect("rerun 0047_design_generation is idempotent");
    let idempotency_migration_sql =
        include_str!("../migrations/0048_design_generation_idempotency.sql");
    sqlx::raw_sql(idempotency_migration_sql)
        .execute(&app_pool(&db))
        .await
        .expect("rerun 0048_design_generation_idempotency is idempotent");
    atrium_server::db::migrations::run(&app_pool(&db))
        .await
        .expect("migrator rerun");
    let idempotency_columns: Vec<String> = sqlx::query_scalar(
        "SELECT column_name::text FROM information_schema.columns \
         WHERE table_name = 'design_generation_idempotency_keys' ORDER BY ordinal_position",
    )
    .fetch_all(&app_pool(&db))
    .await
    .expect("generation idempotency columns");
    for required in [
        "project_id",
        "idempotency_key",
        "study_id",
        "generation_job_id",
        "request_hash",
        "created_at",
    ] {
        assert!(
            idempotency_columns.iter().any(|column| column == required),
            "missing design_generation_idempotency_keys.{required}"
        );
    }

    let columns: Vec<String> = sqlx::query_scalar(
        "SELECT column_name::text FROM information_schema.columns \
         WHERE table_name = 'design_generation_jobs' ORDER BY ordinal_position",
    )
    .fetch_all(&app_pool(&db))
    .await
    .expect("generation columns");
    for required in [
        "id",
        "project_id",
        "study_id",
        "round_id",
        "task_id",
        "command_id",
        "idempotency_key",
        "plan_hash",
        "request_id",
        "payload",
        "variant_count",
        "source_ref",
        "isolated_ref",
        "isolated_commit",
        "state",
        "attempt",
        "infrastructure_attempts",
        "task_attempts",
        "failure_class",
        "failure_code",
        "failure_message",
        "retryable",
        "result_manifest",
        "warnings",
        "adapter_versions",
        "artifact_refs",
        "metadata",
        "created_by",
        "created_at",
        "started_at",
        "finished_at",
        "updated_at",
    ] {
        assert!(
            columns.iter().any(|column| column == required),
            "missing design_generation_jobs.{required}"
        );
    }
    let indexes: Vec<String> = sqlx::query_scalar(
        "SELECT indexname::text FROM pg_indexes WHERE tablename = 'design_generation_jobs'",
    )
    .fetch_all(&app_pool(&db))
    .await
    .expect("generation indexes");
    for required in [
        "design_generation_jobs_idempotency_key_key",
        "design_generation_jobs_active_study_key",
        "design_generation_jobs_project_created_idx",
        "design_generation_jobs_study_created_idx",
        "design_generation_jobs_round_state_idx",
        "design_generation_jobs_command_idx",
    ] {
        assert!(
            indexes.iter().any(|index| index == required),
            "missing generation index {required}"
        );
    }
    let kind_definition: String = sqlx::query_scalar(
        "SELECT pg_get_constraintdef(oid) FROM pg_constraint \
         WHERE conname = 'worker_commands_kind_check' \
           AND conrelid = 'worker_commands'::regclass",
    )
    .fetch_one(&app_pool(&db))
    .await
    .expect("kind constraint");
    for kind in [
        "'run_task'",
        "'merge_run'",
        "'design.render'",
        "'design.generate'",
        "'worker.update'",
        "'checkout.sync'",
    ] {
        assert!(
            kind_definition.contains(kind),
            "missing command kind {kind}: {kind_definition}"
        );
    }
    let study_columns: Vec<String> = sqlx::query_scalar(
        "SELECT column_name::text FROM information_schema.columns \
         WHERE table_name = 'design_studies'",
    )
    .fetch_all(&app_pool(&db))
    .await
    .expect("study columns");
    for required in [
        "generation_job_id",
        "generation_state",
        "generation_failure_class",
        "generation_failure_code",
        "generation_failure_message",
        "generation_retryable",
    ] {
        assert!(
            study_columns.iter().any(|column| column == required),
            "missing design_studies.{required}"
        );
    }
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn restricted_loop_holds_linked_generation_render_and_new_dispatch_until_explicit_resume() {
    let Some(db) = migrated_test_db_or_skip("restricted_loop_design").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, session, _, _, _) =
        p406::seed_design_project(&app).await;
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
    let kinds = ["design.generate", "design.render"];
    let worker = register_worker_with_kinds(&app, &token, "restricted-design-worker", &kinds).await;
    let selected = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id,project_id,title,role_key,status) \
         VALUES ($1,$2,'Isolated repair','programmer','ready')",
    )
    .bind(selected)
    .bind(project)
    .execute(&app.pool)
    .await
    .unwrap();
    let study = create_study(
        &app,
        &session,
        project,
        "Held generation",
        Some("Generate variants."),
    )
    .await;
    assert_eq!(study.status, StatusCode::OK, "{}", study.text);
    let study = Uuid::parse_str(study.body["id"].as_str().unwrap()).unwrap();
    sqlx::query("UPDATE design_studies SET task_id=$1 WHERE id=$2")
        .bind(selected)
        .bind(study)
        .execute(&app.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE design_generation_jobs SET task_id=$1 WHERE study_id=$2")
        .bind(selected)
        .bind(study)
        .execute(&app.pool)
        .await
        .unwrap();
    let render_study = create_study(
        &app,
        &session,
        project,
        "Held render",
        Some("Render a page."),
    )
    .await;
    let render_id = Uuid::parse_str(render_study.body["id"].as_str().unwrap()).unwrap();
    let render = request_render(
        &app,
        session.mutation_headers(),
        project,
        render_id,
        &p406::render_request(vec![sample_variant("desktop", "Desktop", 1440, 900)], "dev"),
        Some("restricted-render"),
    )
    .await;
    assert_eq!(render.status, StatusCode::OK, "{}", render.text);
    tick(&app).await;
    let held_sql = "SELECT id,kind,status,attempt FROM worker_commands WHERE project_id=$1 \
                    AND kind LIKE 'design.%' ORDER BY kind";
    let before: Vec<(Uuid, String, String, i32)> = sqlx::query_as(held_sql)
        .bind(project)
        .fetch_all(&app.pool)
        .await
        .unwrap();
    assert_eq!(before.len(), 2);
    assert_eq!(before[0].1, "design.generate");
    assert_eq!(before[1].1, "design.render");
    let base = format!("/api/v1/projects/{project}/loop");
    let deadline = atrium_contracts::time::Timestamp::from_unix_millis(
        (OffsetDateTime::now_utc().unix_timestamp() + 1800) * 1000,
    )
    .unwrap()
    .to_string();
    for (action, body) in [
        ("pause", json!({"expected_revision":1})),
        (
            "resume",
            json!({"expected_revision":2,"only_task_id":selected,"deadline_at":deadline}),
        ),
    ] {
        let response = send_json(
            &app,
            Method::POST,
            &format!("{base}/{action}"),
            session.mutation_headers(),
            Some(&body),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }
    let pending = create_study(
        &app,
        &session,
        project,
        "New generation",
        Some("Wait for review."),
    )
    .await;
    assert_eq!(pending.status, StatusCode::OK, "{}", pending.text);
    let pending_id = Uuid::parse_str(pending.body["id"].as_str().unwrap()).unwrap();
    tick(&app).await;
    let detail = send_json(
        &app,
        Method::GET,
        &p406::study_url(project, render_id),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.body["render_availability"]["gate"], "task_only");
    for supported in [&kinds[..], &kinds[1..], &kinds[..1]] {
        let (status, _, text) = claim_worker_with_kinds(&app, &token, worker, supported).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{text}");
    }
    let after: Vec<(Uuid, String, String, i32)> = sqlx::query_as(held_sql)
        .bind(project)
        .fetch_all(&app.pool)
        .await
        .unwrap();
    assert_eq!(before, after);
    let new_job: (String,Option<Uuid>,i64) = sqlx::query_as(
        "SELECT state,command_id,(SELECT COUNT(*) FROM budget_reservations WHERE design_generation_job_id=j.id) \
         FROM design_generation_jobs j WHERE j.study_id=$1",
    ).bind(pending_id).fetch_one(&app.pool).await.unwrap();
    assert_eq!(new_job, ("queued".to_owned(), None, 0));
    for (action, body) in [
        ("pause", json!({"expected_revision":3})),
        (
            "resume",
            json!({"expected_revision":4,"resume_all_tasks":true,"deadline_at":deadline}),
        ),
    ] {
        let response = send_json(
            &app,
            Method::POST,
            &format!("{base}/{action}"),
            session.mutation_headers(),
            Some(&body),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }
    let (status, body, text) = claim_worker_with_kinds(&app, &token, worker, &kinds).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(body["command"]["command_id"], json!(before[0].0));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn worker_advertising_both_kinds_claims_design_generate_for_new_and_retried_studies() {
    let Some(db) = migrated_test_db_or_skip(
        "worker_advertising_both_kinds_claims_design_generate_for_new_and_retried_studies",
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
    let worker_id = register_worker_with_kinds(
        &app,
        &token,
        "p909-both-kinds-worker",
        &["design.render", "design.generate"],
    )
    .await;

    let created = create_study(
        &app,
        &member_session,
        project,
        "Both kinds worker study",
        Some("Ensure generation wins over legacy render claims."),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let study = Uuid::parse_str(created.body["id"].as_str().expect("study id")).expect("uuid");
    let response = send_json(
        &app,
        Method::GET,
        &study_child_url(project, study, "/generations"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        response.body["items"][0]["metadata"]["availability"]["static_html_renderer"],
        true
    );
    let legacy_auto_jobs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM design_render_jobs WHERE study_id = $1 AND auto_generated",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .expect("legacy auto job count");
    assert_eq!(legacy_auto_jobs, 0);

    tick(&app).await;
    let commands = sqlx::query(
        "SELECT id, kind, status FROM worker_commands WHERE project_id = $1 \
         ORDER BY created_at ASC, id ASC",
    )
    .bind(project)
    .fetch_all(&app.pool)
    .await
    .expect("commands");
    assert_eq!(commands.len(), 1, "only design.generate should be queued");
    assert_eq!(commands[0].get::<String, _>("kind"), "design.generate");
    assert_eq!(commands[0].get::<String, _>("status"), "queued");
    let first_command_id = commands[0].get::<Uuid, _>("id");

    let (status, body, text) = claim_worker_with_kinds(
        &app,
        &token,
        worker_id,
        &["design.render", "design.generate"],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let command = body["command"].clone();
    assert_eq!(command["kind"], "design.generate");
    assert_eq!(command["command_id"], json!(first_command_id.to_string()));

    let job_id: Uuid =
        sqlx::query_scalar("SELECT id FROM design_generation_jobs WHERE study_id = $1")
            .bind(study)
            .fetch_one(&app.pool)
            .await
            .expect("job id");
    let command_id = command["command_id"].as_str().expect("command id");
    let failure_body = json!({
        "worker_id": worker_id.to_string(),
        "lease_id": command["lease_id"],
        "lease_token": command["lease_token"],
        "idempotency_key": format!("result:{command_id}:1"),
        "status": "failed",
        "started_at": command["issued_at"],
        "finished_at": p406::wire_ts_now(),
        "error": {
            "code": "opencode_offline",
            "classification": "infrastructure",
            "retryable": true,
            "message": "OpenCode offline on retry fixture.",
            "details": {}
        },
        "artifacts": []
    });
    let failed = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/commands/{command_id}/result"),
        worker_headers(&token),
        Some(&failure_body),
    )
    .await;
    assert_eq!(failed.status, StatusCode::OK, "{}", failed.text);

    let retry = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study, &format!("/generations/{job_id}/retry")),
        member_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(retry.status, StatusCode::OK, "{}", retry.text);
    assert_eq!(retry.body["job"]["state"], "queued");

    tick(&app).await;
    let commands = sqlx::query(
        "SELECT id, kind, status, idempotency_key FROM worker_commands \
         WHERE project_id = $1 ORDER BY created_at ASC, id ASC",
    )
    .bind(project)
    .fetch_all(&app.pool)
    .await
    .expect("commands after retry");
    assert_eq!(commands.len(), 2);
    assert!(
        commands
            .iter()
            .all(|row| row.get::<String, _>("kind") == "design.generate"),
        "retried study must only queue design.generate"
    );
    assert_eq!(commands[1].get::<String, _>("status"), "queued");
    assert_eq!(
        commands[1].get::<String, _>("idempotency_key"),
        format!("design.generate:{job_id}:attempt:2")
    );
    let second_command_id = commands[1].get::<Uuid, _>("id");

    let (status, body, text) = claim_worker_with_kinds(
        &app,
        &token,
        worker_id,
        &["design.render", "design.generate"],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let command2 = body["command"].clone();
    assert_eq!(command2["kind"], "design.generate");
    assert_eq!(command2["command_id"], json!(second_command_id.to_string()));
    assert_eq!(command2["attempt"], 2);
    let legacy_render_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE project_id = $1 AND kind = 'design.render'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("legacy render command count");
    assert_eq!(legacy_render_commands, 0);

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn brief_edit_invalidates_stale_failed_generation_and_blocks_dispatch_and_retry() {
    let Some(db) = migrated_test_db_or_skip(
        "brief_edit_invalidates_stale_failed_generation_and_blocks_dispatch_and_retry",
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
    let worker_id = register_generation_worker(&app, &token).await;

    let created = create_study(
        &app,
        &member_session,
        project,
        "Stale brief edit study",
        Some("Original brief before a failed generation."),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let study = Uuid::parse_str(created.body["id"].as_str().expect("study id")).expect("uuid");
    tick(&app).await;
    let (status, body, text) = claim_generation(&app, &token, worker_id).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let command = body["command"].clone();
    let command_id = command["command_id"].as_str().expect("command id");
    let failure_body = json!({
        "worker_id": worker_id.to_string(),
        "lease_id": command["lease_id"],
        "lease_token": command["lease_token"],
        "idempotency_key": format!("result:{command_id}:1"),
        "status": "failed",
        "started_at": command["issued_at"],
        "finished_at": p406::wire_ts_now(),
        "error": {
            "code": "opencode_timeout",
            "classification": "infrastructure",
            "retryable": true,
            "message": "Generation timed out before brief edit.",
            "details": {}
        },
        "artifacts": []
    });
    let failed = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/commands/{command_id}/result"),
        worker_headers(&token),
        Some(&failure_body),
    )
    .await;
    assert_eq!(failed.status, StatusCode::OK, "{}", failed.text);
    let job_id: Uuid =
        sqlx::query_scalar("SELECT id FROM design_generation_jobs WHERE study_id = $1")
            .bind(study)
            .fetch_one(&app.pool)
            .await
            .expect("job id");

    let edited = p406::update_brief(
        &app,
        &member_session,
        project,
        study,
        json!({"brief": "Edited brief must invalidate stale failed generation."}),
        None,
    )
    .await;
    assert_eq!(edited.status, StatusCode::OK, "{}", edited.text);
    assert_eq!(edited.body["state"], "draft");

    let job_after_edit: (String, Option<String>, bool) = sqlx::query_as(
        "SELECT state, failure_code, retryable FROM design_generation_jobs WHERE id = $1",
    )
    .bind(job_id)
    .fetch_one(&app.pool)
    .await
    .expect("job after edit");
    assert_eq!(job_after_edit.0, "cancelled");
    assert_eq!(job_after_edit.1.as_deref(), Some("cancelled"));
    assert!(!job_after_edit.2);

    tick(&app).await;
    let active_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE project_id = $1 \
         AND kind = 'design.generate' AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("active commands");
    assert_eq!(
        active_commands, 0,
        "stale failed generation must not be dispatched after brief edit"
    );

    let retry = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study, &format!("/generations/{job_id}/retry")),
        member_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(retry.status, StatusCode::CONFLICT, "{}", retry.text);
    let active_after_retry: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE project_id = $1 \
         AND kind = 'design.generate' AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("active commands after retry");
    assert_eq!(active_after_retry, 0);

    assert_generation_event_payloads_conformant(
        &app,
        project,
        &[
            "design.generation_requested",
            "design.generation_started",
            "design.generation_failed",
            "design.generation_cancelled",
        ],
    )
    .await;

    db.cleanup().await.expect("cleanup");
}

async fn fail_generation_infrastructure(
    app: &TestApp,
    token: &str,
    worker_id: Uuid,
    study: Uuid,
) -> Uuid {
    tick(app).await;
    let (status, body, text) = claim_generation(app, token, worker_id).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let command = body["command"].clone();
    assert_eq!(command["kind"], "design.generate");
    assert_eq!(command["payload"]["study_id"], json!(study.to_string()));
    let command_id = command["command_id"].as_str().expect("command id");
    let failure_body = json!({
        "worker_id": worker_id.to_string(),
        "lease_id": command["lease_id"],
        "lease_token": command["lease_token"],
        "idempotency_key": format!("result:{command_id}:1"),
        "status": "failed",
        "started_at": command["issued_at"],
        "finished_at": p406::wire_ts_now(),
        "error": {
            "code": "worker_offline",
            "classification": "infrastructure",
            "retryable": true,
            "message": "Worker offline during generation.",
            "details": {}
        },
        "artifacts": []
    });
    let failed = send_json(
        app,
        Method::POST,
        &format!("/api/v1/worker/commands/{command_id}/result"),
        worker_headers(token),
        Some(&failure_body),
    )
    .await;
    assert_eq!(failed.status, StatusCode::OK, "{}", failed.text);
    sqlx::query_scalar(
        "SELECT id FROM design_generation_jobs WHERE study_id = $1 AND command_id = $2",
    )
    .bind(study)
    .bind(Uuid::parse_str(command_id).unwrap())
    .fetch_one(&app.pool)
    .await
    .expect("job id")
}

#[tokio::test]
async fn changed_study_revision_blocks_supervisor_dispatch_and_retry_of_failed_generation() {
    let Some(db) = migrated_test_db_or_skip(
        "changed_study_revision_blocks_supervisor_dispatch_and_retry_of_failed_generation",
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
    let worker_id = register_generation_worker(&app, &token).await;

    // Supervisor dispatch guard: changing the study revision must invalidate a retryable failed
    // job instead of dispatching a new command for the old brief/revision.
    let created_a = create_study(
        &app,
        &member_session,
        project,
        "Stale dispatch study",
        Some("Brief for stale dispatch guard."),
    )
    .await;
    assert_eq!(created_a.status, StatusCode::OK, "{}", created_a.text);
    let study_a = Uuid::parse_str(created_a.body["id"].as_str().expect("study id")).expect("uuid");
    let job_a = fail_generation_infrastructure(&app, &token, worker_id, study_a).await;
    sqlx::query("UPDATE design_studies SET revision = revision + 1 WHERE id = $1")
        .bind(study_a)
        .execute(&app.pool)
        .await
        .expect("bump study revision");
    tick(&app).await;
    let job_a_state: (String, bool, Option<String>) = sqlx::query_as(
        "SELECT state, retryable, failure_code FROM design_generation_jobs WHERE id = $1",
    )
    .bind(job_a)
    .fetch_one(&app.pool)
    .await
    .expect("job a state");
    assert_eq!(job_a_state.0, "cancelled");
    assert!(!job_a_state.1);
    assert_eq!(job_a_state.2.as_deref(), Some("cancelled"));
    let active_commands_a: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE project_id = $1 \
         AND kind = 'design.generate' AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("active commands a");
    assert_eq!(active_commands_a, 0);

    // Retry guard: a changed study revision must reject retry and invalidate the stale job.
    let created_b = create_study(
        &app,
        &member_session,
        project,
        "Stale retry study",
        Some("Brief for stale retry guard."),
    )
    .await;
    assert_eq!(created_b.status, StatusCode::OK, "{}", created_b.text);
    let study_b = Uuid::parse_str(created_b.body["id"].as_str().expect("study id")).expect("uuid");
    let job_b = fail_generation_infrastructure(&app, &token, worker_id, study_b).await;
    sqlx::query("UPDATE design_studies SET revision = revision + 1 WHERE id = $1")
        .bind(study_b)
        .execute(&app.pool)
        .await
        .expect("bump study b revision");
    let retry = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study_b, &format!("/generations/{job_b}/retry")),
        member_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(retry.status, StatusCode::CONFLICT, "{}", retry.text);
    let job_b_state: (String, bool) =
        sqlx::query_as("SELECT state, retryable FROM design_generation_jobs WHERE id = $1")
            .bind(job_b)
            .fetch_one(&app.pool)
            .await
            .expect("job b state");
    assert_eq!(job_b_state, ("cancelled".to_owned(), false));
    let queued_commands_b: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE project_id = $1 \
         AND kind = 'design.generate' AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("active commands b");
    assert_eq!(queued_commands_b, 0);

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn new_generation_request_supersedes_failed_retryable_generation_job() {
    let Some(db) = migrated_test_db_or_skip(
        "new_generation_request_supersedes_failed_retryable_generation_job",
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
    let worker_id = register_generation_worker(&app, &token).await;

    let created = create_study(
        &app,
        &member_session,
        project,
        "Superseded failed generation study",
        Some("Supersede a failed retryable generation with a fresh request."),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let study = Uuid::parse_str(created.body["id"].as_str().expect("study id")).expect("uuid");
    let old_job = fail_generation_infrastructure(&app, &token, worker_id, study).await;

    let requested = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study, "/generations"),
        member_session.mutation_headers(),
        Some(&json!({"variant_count": 2})),
    )
    .await;
    assert_eq!(requested.status, StatusCode::OK, "{}", requested.text);
    assert_eq!(requested.body["replayed"], false);
    assert_eq!(requested.body["study"]["state"], "generating");
    let new_job =
        Uuid::parse_str(requested.body["job"]["id"].as_str().expect("new job id")).expect("uuid");
    assert_ne!(new_job, old_job);
    assert_eq!(
        requested.body["job"]["variants"]
            .as_array()
            .expect("variants")
            .len(),
        2
    );

    let old_state: (String, bool) =
        sqlx::query_as("SELECT state, retryable FROM design_generation_jobs WHERE id = $1")
            .bind(old_job)
            .fetch_one(&app.pool)
            .await
            .expect("old job state");
    assert_eq!(old_state, ("cancelled".to_owned(), false));
    let new_state: (String, i32) =
        sqlx::query_as("SELECT state, variant_count FROM design_generation_jobs WHERE id = $1")
            .bind(new_job)
            .fetch_one(&app.pool)
            .await
            .expect("new job state");
    assert_eq!(new_state, ("queued".to_owned(), 2));

    let retry_old = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study, &format!("/generations/{old_job}/retry")),
        member_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(retry_old.status, StatusCode::CONFLICT, "{}", retry_old.text);

    tick(&app).await;
    let queued: Vec<String> = sqlx::query_scalar(
        "SELECT idempotency_key FROM worker_commands WHERE project_id = $1 \
         AND kind = 'design.generate' AND status = 'queued'",
    )
    .bind(project)
    .fetch_all(&app.pool)
    .await
    .expect("queued commands");
    assert_eq!(queued, vec![format!("design.generate:{new_job}:attempt:1")]);

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn generation_request_idempotency_key_replays_conflicts_and_sets_replay_header() {
    let Some(db) = migrated_test_db_or_skip(
        "generation_request_idempotency_key_replays_conflicts_and_sets_replay_header",
    )
    .await
    else {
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
        _manager_session,
        member_session,
        _viewer_session,
        _tester_session,
    ) = p406::seed_design_project(&app).await;

    let created = create_study(
        &app,
        &member_session,
        project,
        "Idempotency study",
        Some("Replay explicit generation requests by Idempotency-Key."),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let study =
        Uuid::parse_str(created.body["id"].as_str().expect("study id")).expect("study uuid");
    let generations = send_json(
        &app,
        Method::GET,
        &study_child_url(project, study, "/generations"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(generations.status, StatusCode::OK, "{}", generations.text);
    let initial_job = generations.body["items"][0]["id"]
        .as_str()
        .expect("initial job id")
        .to_owned();
    let cancelled = send_json(
        &app,
        Method::POST,
        &study_child_url(
            project,
            study,
            &format!("/generations/{initial_job}/cancel"),
        ),
        member_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(cancelled.status, StatusCode::OK, "{}", cancelled.text);
    assert_eq!(cancelled.body["job"]["state"], "cancelled");
    let cancelled_round: (String, Option<String>, Option<String>) = sqlx::query_as(
        "SELECT r.state, r.source_ref, j.source_ref FROM design_rounds r \
         JOIN design_generation_jobs j ON j.round_id = r.id WHERE j.id = $1",
    )
    .bind(Uuid::parse_str(&initial_job).expect("initial job uuid"))
    .fetch_one(&app.pool)
    .await
    .expect("cancelled round");
    assert_eq!(cancelled_round.0, "failed");
    assert_eq!(cancelled_round.1, cancelled_round.2);
    assert_eq!(cancelled_round.1.as_deref(), Some("dev"));

    let key = "p909-generation-request-idempotency";
    let request_headers = with_idempotency(member_session.mutation_headers(), key);
    let first = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study, "/generations"),
        request_headers.clone(),
        Some(&json!({"variant_count": 2})),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    assert_eq!(first.body["replayed"], false);
    assert_eq!(first.header("x-atrium-idempotent-replay"), None);
    let job_id = first.body["job"]["id"].as_str().expect("job id").to_owned();
    let revision = first.body["study"]["revision"].clone();
    assert_eq!(
        first.body["job"]["variants"]
            .as_array()
            .expect("variants")
            .len(),
        2
    );
    assert!(first.body["job"]["idempotency_key"].is_string());

    // Same key + same payload replays the original job without bumping the study revision.
    let replay = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study, "/generations"),
        request_headers.clone(),
        Some(&json!({"variant_count": 2})),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body["replayed"], true);
    assert_eq!(replay.body["job"]["id"], json!(job_id));
    assert_eq!(replay.body["study"]["revision"], revision);
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));

    // Same key with a different request payload is an idempotency conflict.
    let conflict = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study, "/generations"),
        request_headers.clone(),
        Some(&json!({"variant_count": 3})),
    )
    .await;
    conflict.assert_error(StatusCode::CONFLICT, "idempotency_conflict");

    // Same key on a different study in the same project is also a conflict.
    let other = create_study(
        &app,
        &member_session,
        project,
        "Other idempotency study",
        Some("A key bound to one study cannot be reused for another."),
    )
    .await;
    assert_eq!(other.status, StatusCode::OK, "{}", other.text);
    let other_study = Uuid::parse_str(other.body["id"].as_str().expect("study id")).expect("uuid");
    let other_generations = send_json(
        &app,
        Method::GET,
        &study_child_url(project, other_study, "/generations"),
        member_session.read_headers(),
        None,
    )
    .await;
    let other_initial = other_generations.body["items"][0]["id"]
        .as_str()
        .expect("other initial job")
        .to_owned();
    let cancelled_other = send_json(
        &app,
        Method::POST,
        &study_child_url(
            project,
            other_study,
            &format!("/generations/{other_initial}/cancel"),
        ),
        member_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(
        cancelled_other.status,
        StatusCode::OK,
        "{}",
        cancelled_other.text
    );
    let cross_study = send_json(
        &app,
        Method::POST,
        &study_child_url(project, other_study, "/generations"),
        request_headers.clone(),
        Some(&json!({"variant_count": 2})),
    )
    .await;
    cross_study.assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    let other_jobs: i64 =
        sqlx::query_scalar("SELECT count(*) FROM design_generation_jobs WHERE study_id = $1")
            .bind(other_study)
            .fetch_one(&app.pool)
            .await
            .expect("other job count");
    assert_eq!(other_jobs, 1);
    let ledger_rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM design_generation_idempotency_keys \
         WHERE project_id = $1 AND idempotency_key = $2",
    )
    .bind(project)
    .bind(key)
    .fetch_one(&app.pool)
    .await
    .expect("ledger count");
    assert_eq!(ledger_rows, 1);

    // Invalid Idempotency-Key headers are rejected with a header validation issue.
    let empty_key = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study, "/generations"),
        with_idempotency(member_session.mutation_headers(), ""),
        Some(&json!({})),
    )
    .await;
    empty_key.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let too_long = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study, "/generations"),
        with_idempotency(member_session.mutation_headers(), &"k".repeat(301)),
        Some(&json!({})),
    )
    .await;
    too_long.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn generation_result_provenance_rejects_default_protected_and_invalid_isolated_refs() {
    let Some(db) = migrated_test_db_or_skip(
        "generation_result_provenance_rejects_default_protected_and_invalid_isolated_refs",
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
    let worker_id = register_generation_worker(&app, &token).await;

    let cases = [
        "default_ref",
        "protected_ref",
        "malformed_ref",
        "wrong_job_ref",
        "invalid_commit",
        "source_equal_commit",
    ];
    let mut studies = Vec::new();
    for case in cases {
        let created = create_study(
            &app,
            &member_session,
            project,
            &format!("Provenance {case}"),
            Some("Reject non-isolated or malformed provenance metadata."),
        )
        .await;
        assert_eq!(created.status, StatusCode::OK, "{}", created.text);
        let study = Uuid::parse_str(created.body["id"].as_str().expect("study id")).expect("uuid");
        let job_id: Uuid =
            sqlx::query_scalar("SELECT id FROM design_generation_jobs WHERE study_id = $1")
                .bind(study)
                .fetch_one(&app.pool)
                .await
                .expect("job id");
        studies.push((case, study, job_id));
    }
    tick(&app).await;
    let mut pending: std::collections::BTreeMap<Uuid, (&str, Uuid)> = studies
        .iter()
        .map(|(case, study, job_id)| (*job_id, (*case, *study)))
        .collect();
    let source_commit = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let good_commit = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    for _ in 0..cases.len() {
        let (status, body, text) = claim_generation(&app, &token, worker_id).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        let command = body["command"].clone();
        let job_id = Uuid::parse_str(
            command["payload"]["job_id"]
                .as_str()
                .expect("payload job id"),
        )
        .expect("job uuid");
        let (case, study) = pending.remove(&job_id).expect("command for created study");
        let expected_ref = format!("atrium/task-design-{job_id}");
        let (isolated_ref, isolated_commit) = match case {
            "default_ref" => ("dev".to_owned(), good_commit.to_owned()),
            "protected_ref" => ("refs/heads/main".to_owned(), good_commit.to_owned()),
            "malformed_ref" => (
                format!("atrium/task-design-{job_id}/../main"),
                good_commit.to_owned(),
            ),
            "wrong_job_ref" => (
                format!("atrium/task-design-{}", Uuid::now_v7()),
                good_commit.to_owned(),
            ),
            "invalid_commit" => (expected_ref.clone(), "not-a-commit".to_owned()),
            "source_equal_commit" => (expected_ref.clone(), source_commit.to_owned()),
            _ => unreachable!("known provenance case"),
        };
        let uploads = upload_variant_previews(&app, &token, &command).await;
        let result = manifest_result(
            &command,
            &uploads,
            source_commit,
            &isolated_ref,
            &isolated_commit,
        );
        let command_id = command["command_id"].as_str().expect("command id");
        let result_body = json!({
            "worker_id": worker_id.to_string(),
            "lease_id": command["lease_id"],
            "lease_token": command["lease_token"],
            "idempotency_key": format!("result:{command_id}:1"),
            "status": "succeeded",
            "started_at": command["issued_at"],
            "finished_at": p406::wire_ts_now(),
            "result": result,
            "artifacts": []
        });
        let response = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/worker/commands/{command_id}/result"),
            worker_headers(&token),
            Some(&result_body),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);

        let job = sqlx::query(
            "SELECT state, failure_class, failure_code, failure_message, retryable, \
                    infrastructure_attempts, task_attempts, isolated_ref, isolated_commit, \
                    result_manifest IS NULL AS no_manifest \
             FROM design_generation_jobs WHERE id = $1",
        )
        .bind(job_id)
        .fetch_one(&app.pool)
        .await
        .expect("failed provenance job");
        assert_eq!(
            job.get::<String, _>("state"),
            "failed",
            "case {case} should reject provenance"
        );
        assert_eq!(job.get::<String, _>("failure_class"), "infrastructure");
        assert_eq!(job.get::<String, _>("failure_code"), "manifest_invalid");
        let message: String = job.get("failure_message");
        assert!(
            message.contains("isolated"),
            "case {case} failure message should explain provenance: {message}"
        );
        assert!(job.get::<bool, _>("retryable"));
        assert_eq!(job.get::<i32, _>("infrastructure_attempts"), 1);
        assert_eq!(job.get::<i32, _>("task_attempts"), 0);
        assert_eq!(job.get::<Option<String>, _>("isolated_ref"), None);
        assert_eq!(job.get::<Option<String>, _>("isolated_commit"), None);
        assert!(job.get::<bool, _>("no_manifest"));

        let study_state = sqlx::query(
            "SELECT state, status, generation_state, generation_failure_class, \
                    generation_failure_code, generation_failure_message, generation_retryable \
             FROM design_studies WHERE id = $1",
        )
        .bind(study)
        .fetch_one(&app.pool)
        .await
        .expect("failed provenance study");
        assert_eq!(study_state.get::<String, _>("state"), "generation_failed");
        assert_eq!(study_state.get::<String, _>("status"), "failed");
        assert_eq!(study_state.get::<String, _>("generation_state"), "failed");
        assert_eq!(
            study_state.get::<String, _>("generation_failure_class"),
            "infrastructure"
        );
        assert_eq!(
            study_state.get::<String, _>("generation_failure_code"),
            "manifest_invalid"
        );
        assert!(
            study_state
                .get::<Option<String>, _>("generation_failure_message")
                .as_deref()
                .is_some_and(|value| value.contains("isolated"))
        );
        assert!(study_state.get::<bool, _>("generation_retryable"));
        let variant_count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM design_variants WHERE study_id = $1")
                .bind(study)
                .fetch_one(&app.pool)
                .await
                .expect("variant count");
        assert_eq!(variant_count, 0);
    }
    assert!(pending.is_empty());
    assert_no_secret_anywhere(&app, project).await;
    db.cleanup().await.expect("cleanup");
}

fn app_pool(db: &support::db::TestDatabase) -> sqlx::PgPool {
    db.pool().clone()
}

async fn configure_priced_design_budget(pool: &PgPool, project: Uuid) {
    sqlx::query("UPDATE projects SET settings = settings || $1::jsonb WHERE id = $2")
        .bind(
            json!({
                "ai_budget": {
                    "agent_input_tokens": 40,
                    "agent_output_tokens": 20,
                    "reviewer_input_tokens": 20,
                    "reviewer_output_tokens": 10,
                    "pricing": {
                        "input_micros_per_million_tokens": 1_000_000,
                        "output_micros_per_million_tokens": 1_000_000
                    }
                }
            })
            .to_string(),
        )
        .bind(project)
        .execute(pool)
        .await
        .expect("design ai budget settings");
    BudgetLimitService::new(pool.clone())
        .replace_limits(
            project,
            &ReplaceBudgetLimitsInput {
                project_limit: BudgetLimit::new(Some(120), None),
                daily_limit: BudgetLimit::new(Some(120), None),
                task_limits: Vec::new(),
                expected_revision: None,
                if_match: None,
            },
            OffsetDateTime::now_utc(),
            None,
            &BudgetActor::system(),
        )
        .await
        .expect("design project/day limits");
}

async fn register_generation_worker_token(
    app: &TestApp,
    created_by: Uuid,
    project: Uuid,
) -> (String, Uuid) {
    let token = create_agent_token(
        &app.pool,
        created_by,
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
    (token, worker_id)
}

async fn managed_designer(app: &TestApp, manager: Uuid, project: Uuid) -> (String, Uuid) {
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
    let worker = register_labelled_worker(
        app,
        &token,
        "managed-designer",
        &["design.generate"],
        &["design-model-v1", "explicit-model-required-v1"],
    )
    .await;
    (token, worker)
}

#[tokio::test]
async fn managed_designer_preflight_preserves_the_brief_and_needs_no_attempt_or_reservation() {
    let Some(db) = migrated_test_db_or_skip("managed_designer").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, other, _, admin, member, _, _) =
        p406::seed_design_project(&app).await;
    let (token, worker) = managed_designer(&app, manager, project).await;
    let response = create_study(
        &app,
        &member,
        project,
        "Board",
        Some("Keep the roster on the left."),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let study = Uuid::parse_str(response.body["id"].as_str().unwrap()).unwrap();
    tick(&app).await;
    tick(&app).await;
    let view = send_json(
        &app,
        Method::GET,
        &study_child_url(project, study, "/generations"),
        member.read_headers(),
        None,
    )
    .await;
    assert_eq!(view.status, StatusCode::OK);
    let failed = &view.body["items"][0];
    assert_eq!(failed["failure_code"], "designer_model_required");
    assert_eq!(failed["failure_class"], "configuration");
    assert_eq!(failed["retryable"], false);
    let safe: bool = sqlx::query_scalar(
        "SELECT s.state='generation_failed' AND s.brief='Keep the roster on the left.' \
            AND j.command_id IS NULL AND j.attempt=0 AND j.task_attempts=0 AND j.infrastructure_attempts=0 \
            AND NOT EXISTS (SELECT 1 FROM budget_reservations WHERE design_generation_job_id=j.id) \
            AND NOT EXISTS (SELECT 1 FROM worker_commands WHERE project_id=s.project_id AND kind='design.generate') \
         FROM design_studies s JOIN design_generation_jobs j ON j.id=s.generation_job_id WHERE s.id=$1")
        .bind(study).fetch_one(&app.pool).await.unwrap();
    assert!(safe);
    assert_eq!(
        claim_generation(&app, &token, worker).await.0,
        StatusCode::NO_CONTENT
    );
    let list = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/roles?role_key=designer"),
        admin.read_headers(),
        None,
    )
    .await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    let role = list.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|role| role["key"] == "designer" && role["team_id"].is_null())
        .unwrap();
    let role_id = role["id"].as_str().unwrap();
    let change = json!({"expected_revision":role["revision"],"model":"example/designer#high"});
    let path = format!("/api/v1/projects/{project}/roles/{role_id}");
    for (url, session) in [
        (path.clone(), &member),
        (format!("/api/v1/projects/{other}/roles/{role_id}"), &admin),
    ] {
        let denied = send_json(
            &app,
            Method::PATCH,
            &url,
            session.mutation_headers(),
            Some(&change),
        )
        .await;
        assert!(matches!(
            denied.status,
            StatusCode::FORBIDDEN | StatusCode::NOT_FOUND
        ));
    }
    let updated = send_json(
        &app,
        Method::PATCH,
        &path,
        admin.mutation_headers(),
        Some(&change),
    )
    .await;
    assert_eq!(updated.status, StatusCode::OK, "{}", updated.text);
    for field in ["id", "agent_name", "prompt", "permissions", "name"] {
        assert_eq!(updated.body[field], role[field]);
    }
    assert_eq!(updated.body["model"], "example/designer#high");
    let regenerated = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study, "/generations"),
        member.mutation_headers(),
        Some(&json!({"variant_count":2})),
    )
    .await;
    assert_eq!(regenerated.status, StatusCode::OK, "{}", regenerated.text);
    assert_ne!(regenerated.body["job"]["id"], failed["id"]);
    tick(&app).await;
    let (status, body, _) = claim_generation(&app, &token, worker).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["command"]["payload"]["model"], "example/designer#high");
    assert_eq!(
        body["command"]["payload"]["brief"],
        "Keep the roster on the left."
    );
    assert_eq!(
        body["command"]["payload"]["variants"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn managed_designer_joining_after_dispatch_cannot_claim_an_unpinned_command() {
    let Some(db) = migrated_test_db_or_skip("late_designer").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, _, _) =
        p406::seed_design_project(&app).await;
    let created = create_study(
        &app,
        &member,
        project,
        "Before register",
        Some("Use the header"),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK);
    tick(&app).await;
    let (token, worker) = managed_designer(&app, manager, project).await;
    assert_eq!(
        claim_generation(&app, &token, worker).await.0,
        StatusCode::NO_CONTENT
    );
    let safe: bool = sqlx::query_scalar(
        "SELECT c.status='cancelled' AND c.worker_id IS NULL AND j.attempt=0 AND j.state='failed' \
           AND j.failure_code='designer_model_required' AND j.task_attempts=0 AND j.infrastructure_attempts=0 \
           AND NOT EXISTS (SELECT 1 FROM budget_reservations WHERE design_generation_job_id=j.id AND status='active') \
         FROM design_generation_jobs j JOIN worker_commands c ON c.id=j.command_id WHERE j.project_id=$1")
        .bind(project).fetch_one(&app.pool).await.unwrap();
    assert!(safe);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn managed_designer_defers_to_an_eligible_worker_with_a_default() {
    let Some(db) = migrated_test_db_or_skip("mixed_designers").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, _, _) =
        p406::seed_design_project(&app).await;
    let (managed, worker) = managed_designer(&app, manager, project).await;
    let (regular, other) = register_generation_worker_token(&app, manager, project).await;
    assert_ne!(worker, other);
    let response = create_study(&app, &member, project, "Mixed", Some("Use the header")).await;
    assert_eq!(response.status, StatusCode::OK);
    tick(&app).await;
    assert_eq!(
        claim_generation(&app, &managed, worker).await.0,
        StatusCode::NO_CONTENT
    );
    let (status, body, _) = claim_generation(&app, &regular, other).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["command"]["payload"]["study_id"], response.body["id"]);
    assert!(body["command"]["payload"]["model"].is_null());
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn designer_model_gate_skips_legacy_and_incompatible_workers_and_never_uses_stale_selection()
{
    let Some(db) = migrated_test_db_or_skip("studio_designer_gate").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member, _, _) =
        p406::seed_design_project(&app).await;
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    sqlx::query(
        "UPDATE roles SET model='example/studio#high' WHERE project_id=$1 AND key='designer'",
    )
    .bind(project)
    .execute(&app.pool)
    .await
    .unwrap();
    let response = create_study(
        &app,
        &member,
        project,
        "Pinned model",
        Some("Generate three designs"),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK);
    let study = Uuid::parse_str(response.body["id"].as_str().unwrap()).unwrap();
    tick(&app).await;
    for enabled in [false, true] {
        if enabled {
            sqlx::query("UPDATE workers SET capability_tags=ARRAY['design-model-v1'], capabilities=jsonb_set(capabilities,'{opencode,models}', '[\"example/studio#low\"]') WHERE id=$1")
                .bind(worker).execute(&app.pool).await.unwrap();
        }
        let (status, _, _) = claim_generation(&app, &token, worker).await;
        assert_eq!(
            status,
            StatusCode::NO_CONTENT,
            "incompatible designer setting"
        );
        let view = send_json(
            &app,
            Method::GET,
            &study_child_url(project, study, "/generations"),
            member.read_headers(),
            None,
        )
        .await;
        assert_eq!(
            view.body["items"][0]["metadata"]["availability"]["generation"],
            "designer_model_unavailable"
        );
        let queued: (String, i32) =
            sqlx::query_as("SELECT state,attempt FROM design_generation_jobs WHERE project_id=$1")
                .bind(project)
                .fetch_one(&app.pool)
                .await
                .unwrap();
        assert_eq!(queued, ("queued".into(), 0));
    }
    sqlx::query("UPDATE workers SET capabilities=jsonb_set(capabilities,'{opencode,models}', '[\"example/studio\"]') WHERE id=$1")
        .bind(worker).execute(&app.pool).await.unwrap();
    sqlx::query("UPDATE roles SET model=NULL WHERE project_id=$1 AND key='designer'")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    assert_eq!(
        claim_generation(&app, &token, worker).await.0,
        StatusCode::NO_CONTENT
    );
    let blocked: (String, String, bool, i32) = sqlx::query_as(
        "SELECT state,failure_class,retryable,attempt FROM design_generation_jobs WHERE project_id=$1")
        .bind(project).fetch_one(&app.pool).await.unwrap();
    assert_eq!(blocked, ("failed".into(), "configuration".into(), false, 0));
    db.cleanup().await.unwrap();
}

async fn start_claimed_design_generation(
    app: &TestApp,
    session: &p207::Session,
    project: Uuid,
    title: &str,
    token: &str,
    worker_id: Uuid,
) -> (Uuid, Uuid, Value) {
    let created = create_study(
        app,
        session,
        project,
        title,
        Some("Generate a budgeted design variant set."),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let study = Uuid::parse_str(created.body["id"].as_str().expect("study id")).expect("uuid");
    let job = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM design_generation_jobs WHERE study_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .expect("job id");
    tick(app).await;
    let (status, body, text) = claim_generation(app, token, worker_id).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let command = body["command"].clone();
    assert_eq!(command["kind"], json!("design.generate"));
    (study, job, command)
}

async fn submit_design_result(
    app: &TestApp,
    token: &str,
    worker_id: Uuid,
    command: &Value,
    status: &str,
    result: Option<Value>,
    error: Option<Value>,
    usage: Option<Value>,
) -> p207::TestResponse {
    let command_id = command["command_id"].as_str().expect("command_id");
    let created_at = command["issued_at"].as_str().expect("issued_at");
    let mut body = json!({
        "worker_id": worker_id.to_string(),
        "lease_id": command["lease_id"],
        "lease_token": command["lease_token"],
        "idempotency_key": format!("result:{command_id}:1"),
        "status": status,
        "started_at": created_at,
        "finished_at": created_at,
        "artifacts": []
    });
    if let Some(result) = result {
        body["result"] = result;
    }
    if let Some(error) = error {
        body["error"] = error;
    }
    if let Some(usage) = usage {
        body["usage"] = usage;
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

async fn design_budget_events(app: &TestApp, project: Uuid) -> (i64, i64) {
    let events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'budget.spend_recorded'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("budget events");
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'budget.spend_recorded'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("budget audits");
    (events, audits)
}

#[allow(clippy::type_complexity)]
#[tokio::test]
async fn run_recovery_preserves_a_live_generation_reservation_linked_to_the_same_task() {
    check_linked_generation_reservation("p909_linked_expiry", false).await;
}

#[tokio::test]
async fn run_cancellation_preserves_a_live_generation_reservation_linked_to_the_same_task() {
    check_linked_generation_reservation("p909_linked_cancel", true).await;
}

async fn check_linked_generation_reservation(slug: &str, cancel: bool) {
    use atrium_server::queue::{CancelCommandRequest, QueueActor, QueueService, QueueTaskRequest};

    let Some(db) = migrated_test_db_or_skip(slug).await else {
        return;
    };
    let base = OffsetDateTime::from_unix_timestamp(OffsetDateTime::now_utc().unix_timestamp())
        .expect("base");
    let clock = Arc::new(ManualClock::new(base));
    let app = TestApp::with_clock(&db, 1024 * 1024, clock.clone());
    let (_, manager, _, _, _, _, project, _, _, manager_session, _, _, _) =
        p406::seed_design_project(&app).await;
    configure_priced_design_budget(&app.pool, project).await;
    BudgetLimitService::new(app.pool.clone())
        .replace_limits(
            project,
            &ReplaceBudgetLimitsInput {
                project_limit: BudgetLimit::new(Some(150), None),
                daily_limit: BudgetLimit::new(Some(150), None),
                task_limits: Vec::new(),
                expected_revision: None,
                if_match: None,
            },
            base,
            None,
            &BudgetActor::system(),
        )
        .await
        .unwrap();
    let task = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, role_key, status) \
                 VALUES ($1, $2, 'Task with concurrent generation', 'programmer', 'ready')",
    )
    .bind(task)
    .bind(project)
    .execute(&app.pool)
    .await
    .unwrap();
    let queue = QueueService::new(app.pool.clone());
    queue
        .queue_task(&QueueTaskRequest {
            task_id: task,
            expected_revision: None,
            payload: None,
            priority: None,
            actor: QueueActor::User(manager),
            now: base,
        })
        .await
        .expect("admit task");
    let run_token = create_agent_token(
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
    let run_worker =
        register_worker_with_kinds(&app, &run_token, "linked-run", &["run_task"]).await;
    let (status, run, text) =
        claim_worker_with_kinds(&app, &run_token, run_worker, &["run_task"]).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(run["command"]["task_id"], json!(task));
    let run_id = Uuid::parse_str(run["command"]["run_id"].as_str().unwrap()).unwrap();

    // Reproduce a legacy task-linked study before dispatch. Both commands go through
    // their real admission, claim, reservation and recovery paths.
    let generation_at = base + Duration::seconds(60);
    clock.set(generation_at);
    let (token, worker) = register_generation_worker_token(&app, manager, project).await;
    let created = create_study(
        &app,
        &manager_session,
        project,
        "Concurrent generation",
        Some("Generate variants for the linked task."),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let study = Uuid::parse_str(created.body["id"].as_str().unwrap()).unwrap();
    sqlx::query("UPDATE design_studies SET task_id = $1 WHERE id = $2")
        .bind(task)
        .bind(study)
        .execute(&app.pool)
        .await
        .unwrap();
    let job: Uuid = sqlx::query_scalar(
        "UPDATE design_generation_jobs SET task_id = $1 WHERE study_id = $2 RETURNING id",
    )
    .bind(task)
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    tick_at(&app, generation_at).await;
    let (status, design, text) = claim_generation(&app, &token, worker).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let command = &design["command"];
    assert_eq!(command["task_id"], json!(task));
    let reservation: Uuid = sqlx::query_scalar(
        "SELECT id FROM budget_reservations WHERE task_id = $1 AND design_generation_job_id = $2 \
         AND phase = 'design' AND status = 'active' AND run_id IS NULL AND cost_micros = 60",
    )
    .bind(task)
    .bind(job)
    .fetch_one(&app.pool)
    .await
    .expect("live generation reservation");
    let now = base + Duration::seconds(if cancel { 61 } else { 121 });
    clock.set(now);
    if cancel {
        let cancelled = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/runs/{run_id}/cancel"),
            manager_session.mutation_headers(),
            Some(&json!({"reason":"cancel only the run"})),
        )
        .await;
        assert_eq!(cancelled.status, StatusCode::OK, "{}", cancelled.text);
        assert_eq!(cancelled.body["run"]["status"], "cancelled");
    } else {
        let recovered = queue.recover_expired(now).await.expect("run recovery");
        assert_eq!(recovered.recovered_commands.len(), 1);
    }
    let reason: String = sqlx::query_scalar(
        "SELECT released_reason FROM budget_reservations WHERE run_id = $1 AND status = 'released'",
    )
    .bind(run_id)
    .fetch_one(&app.pool)
    .await
    .expect("released run reservation");
    assert_eq!(reason, if cancel { "cancelled" } else { "expired" });
    let active: String = sqlx::query_scalar("SELECT status FROM budget_reservations WHERE id = $1")
        .bind(reservation)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(
        active, "active",
        "ending a run must not release another model call"
    );
    let renewal = send_json(
        &app, Method::POST,
        &format!("/api/v1/worker/leases/{}/heartbeat", command["lease_id"].as_str().unwrap()),
        worker_headers(&token),
        Some(&json!({"worker_id": worker, "lease_token": command["lease_token"], "extend_ms": 120_000})),
    ).await;
    assert_eq!(renewal.status, StatusCode::OK, "{}", renewal.text);
    let total: i64 = sqlx::query_scalar(
        "SELECT SUM(cost_micros)::bigint FROM budget_reservations WHERE task_id = $1 AND status = 'active'",
    ).bind(task).fetch_one(&app.pool).await.unwrap();
    if cancel {
        assert_eq!(total, 60);
    } else {
        assert_eq!(
            total, 150,
            "the replacement run and ongoing design occupy all capacity"
        );
        let replacement: Uuid = sqlx::query_scalar(
            "SELECT id FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
             AND status = 'queued' AND run_id IS NULL",
        )
        .bind(task)
        .fetch_one(&app.pool)
        .await
        .expect("queued replacement");
        queue
            .cancel_command(&CancelCommandRequest {
                command_id: replacement,
                reason: None,
                actor: QueueActor::User(manager),
                now,
            })
            .await
            .expect("cancel only the unclaimed replacement");
    }
    let remaining: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM budget_reservations WHERE task_id = $1 AND status = 'active'",
    )
    .bind(task)
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(remaining, [reservation], "only generation remains reserved");
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn design_generation_reserves_shares_capacity_and_settles_usage_once() {
    type DesignSpend = (
        Option<Uuid>,
        Option<Uuid>,
        Option<Uuid>,
        String,
        i64,
        i64,
        i64,
        bool,
        bool,
    );
    let Some(db) = migrated_test_db_or_skip(
        "design_generation_reserves_shares_capacity_and_settles_usage_once",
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
    configure_priced_design_budget(&app.pool, project).await;
    let (token, worker_id) = register_generation_worker_token(&app, manager, project).await;
    let (_study, job, command) = start_claimed_design_generation(
        &app,
        &member_session,
        project,
        "Budgeted design generation",
        &token,
        worker_id,
    )
    .await;

    // Dispatch reserved one designer model call (40 input + 20 output at 1 micro/token = 60)
    // through the shared project/day gate before any worker command existed.
    let reservation: (String, String, i64, i64, bool, bool, Option<Uuid>, Uuid) = sqlx::query_as(
        "SELECT status, phase, cost_micros, tokens, cost_known, tokens_known, task_id, \
                design_generation_job_id \
         FROM budget_reservations WHERE design_generation_job_id = $1",
    )
    .bind(job)
    .fetch_one(&app.pool)
    .await
    .expect("design reservation");
    assert_eq!(reservation.0, "active");
    assert_eq!(reservation.1, "design");
    assert_eq!(reservation.2, 60);
    assert_eq!(reservation.3, 60);
    assert!(reservation.4);
    assert!(reservation.5);
    assert_eq!(reservation.6, None);
    assert_eq!(reservation.7, job);

    // Same remaining project/day capacity: a 90 micro run_task estimate (agent 60 + reviewer 30)
    // cannot be admitted while the 60 micro design reservation is active (60 + 90 > 120).
    let task = Uuid::now_v7();
    sqlx::query("INSERT INTO tasks (id, project_id, title, status) VALUES ($1, $2, $3, 'ready')")
        .bind(task)
        .bind(project)
        .bind("Competing budget task")
        .execute(&app.pool)
        .await
        .expect("competing task");
    let now = OffsetDateTime::now_utc();
    let mut tx = app.pool.begin().await.expect("tx");
    let blocked = ensure_run_admission_reservation_in_tx(&mut tx, project, task, now)
        .await
        .expect("competing run admission");
    tx.commit().await.expect("commit wait");
    assert_eq!(blocked, BudgetGateDecision::Wait);
    let active_run_reservations: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM budget_reservations WHERE task_id = $1 AND phase = 'run' AND status = 'active'",
    )
    .bind(task)
    .fetch_one(&app.pool)
    .await
    .expect("run reservations");
    assert_eq!(active_run_reservations, 0);

    // Successful worker completion records actual usage (30/10/20) once, consumes the design
    // reservation, and emits budget event/audit exactly once.
    let uploads = upload_variant_previews(&app, &token, &command).await;
    let isolated_ref = format!("atrium/task-design-{job}");
    let isolated_commit = "1234567890abcdef1234567890abcdef12345678";
    let source_commit = "abcdef1234567890abcdef1234567890abcdef12";
    let mut result = manifest_result(
        &command,
        &uploads,
        source_commit,
        &isolated_ref,
        isolated_commit,
    );
    result["generation_metadata"]["ai_usage"] = json!({
        "design_generation": {
            "input_tokens": 30,
            "output_tokens": 10,
            "cost_micros": 20,
            "cost_known": true,
            "tokens_known": true
        }
    });
    let usage = json!({"input_tokens": 30, "output_tokens": 10, "cost_micros": 20});
    let result_body = result.clone();
    let response = submit_design_result(
        &app,
        &token,
        worker_id,
        &command,
        "succeeded",
        Some(result),
        None,
        Some(usage.clone()),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);

    let ledger: DesignSpend = sqlx::query_as(
        "SELECT task_id, design_generation_job_id, run_id, source, cost_micros, tokens_in, \
                    tokens_out, cost_known, tokens_known \
             FROM spend_ledger WHERE design_generation_job_id = $1",
    )
    .bind(job)
    .fetch_one(&app.pool)
    .await
    .expect("design ledger row");
    assert_eq!(ledger.0, None);
    assert_eq!(ledger.1, Some(job));
    assert_eq!(ledger.2, None);
    assert_eq!(ledger.3, "design_generation_usage");
    assert_eq!((ledger.4, ledger.5, ledger.6), (20, 30, 10));
    assert!(ledger.7 && ledger.8);
    let reservation_after: (String, Option<String>) = sqlx::query_as(
        "SELECT status, released_reason FROM budget_reservations WHERE design_generation_job_id = $1",
    )
    .bind(job)
    .fetch_one(&app.pool)
    .await
    .expect("consumed design reservation");
    assert_eq!(reservation_after.0, "consumed");
    assert_eq!(reservation_after.1.as_deref(), Some("completed"));
    assert_eq!(design_budget_events(&app, project).await, (1, 1));

    // Exact duplicate completion replay must not duplicate ledger spend/events/audits.
    let replay = submit_design_result(
        &app,
        &token,
        worker_id,
        &command,
        "succeeded",
        Some(result_body),
        None,
        Some(usage),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    let ledger_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM spend_ledger WHERE design_generation_job_id = $1")
            .bind(job)
            .fetch_one(&app.pool)
            .await
            .expect("ledger count");
    assert_eq!(ledger_count, 1);
    assert_eq!(design_budget_events(&app, project).await, (1, 1));

    // Standalone studies have no backing task. Count their variants and spend
    // exactly once in the project view without attributing them to a team.
    let team: Uuid = sqlx::query_scalar("SELECT id FROM teams WHERE project_id=$1 LIMIT 1")
        .bind(project)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    for (query, count) in [(String::new(), 1), (format!("?team_id={team}"), 0)] {
        let response = send(
            &app,
            Method::GET,
            &format!("/api/v1/projects/{project}/metrics{query}"),
            member_session.read_headers(),
            None,
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        let design = &response.body["design"];
        assert_eq!(design["studies_total"], count, "{design}");
        assert_eq!(design["variants_total"], 3 * count, "{design}");
        assert_eq!(design["variants_ready"], 3 * count, "{design}");
        let cost = &response.body["cost"];
        assert_eq!(cost["entries"], count);
        assert_eq!(cost["cost_micros"], 20 * count);
        assert_eq!(cost["total_tokens"], 40 * count);
    }

    // After actual spend 20 (instead of the 60 estimate), the competing 90 micro run_task now
    // fits inside the same 120 project/day capacity (20 + 90 <= 120).
    let mut tx = app.pool.begin().await.expect("tx");
    let allowed =
        ensure_run_admission_reservation_in_tx(&mut tx, project, task, OffsetDateTime::now_utc())
            .await
            .expect("run admission after actual spend");
    tx.commit().await.expect("commit allow");
    assert_eq!(allowed, BudgetGateDecision::Allow);
    let run_reservation: (String, i64) = sqlx::query_as(
        "SELECT status, cost_micros FROM budget_reservations \
         WHERE task_id = $1 AND phase = 'run' ORDER BY created_at DESC LIMIT 1",
    )
    .bind(task)
    .fetch_one(&app.pool)
    .await
    .expect("run reservation");
    assert_eq!(run_reservation, ("active".to_owned(), 90));
}

#[tokio::test]
async fn design_generation_settlement_serializes_with_competing_admission_and_settles_once() {
    let Some(db) = migrated_test_db_or_skip(
        "design_generation_settlement_serializes_with_competing_admission_and_settles_once",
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
    configure_priced_design_budget(&app.pool, project).await;
    let (token, worker_id) = register_generation_worker_token(&app, manager, project).await;
    let (_study, job, command) = start_claimed_design_generation(
        &app,
        &member_session,
        project,
        "Design settlement race",
        &token,
        worker_id,
    )
    .await;

    // The design reservation estimates 60 micros and the shared limit is 120. Actual design usage
    // of 100 micros must be settled atomically with the reservation consumption: a competing
    // 60 micro audit-run admission would fit against the old estimate (60 + 60 = 120) while
    // settlement is uncommitted, but after settlement commits (100 + 60 > 120) it must be denied.
    // The pause trigger holds the consuming UPDATE before commit so the competing admission
    // deterministically starts while settlement is in flight.
    let uploads = upload_variant_previews(&app, &token, &command).await;
    let isolated_ref = format!("atrium/task-design-{job}");
    let isolated_commit = "1234567890abcdef1234567890abcdef12345678";
    let source_commit = "abcdef1234567890abcdef1234567890abcdef12";
    let mut result = manifest_result(
        &command,
        &uploads,
        source_commit,
        &isolated_ref,
        isolated_commit,
    );
    result["generation_metadata"]["ai_usage"] = json!({
        "design_generation": {
            "input_tokens": 30,
            "output_tokens": 10,
            "cost_micros": 100,
            "cost_known": true,
            "tokens_known": true
        }
    });
    let usage = json!({"input_tokens": 30, "output_tokens": 10, "cost_micros": 100});

    let competing_task = insert_ready_audit_task(&app.pool, project, "design settlement").await;
    let competing_at = OffsetDateTime::now_utc() + Duration::seconds(2);
    let pause_key = install_reservation_consumption_pause_trigger(&app.pool)
        .await
        .expect("install design consumption pause trigger");
    let mut pause_conn = acquire_advisory_lock(&app.pool, pause_key)
        .await
        .expect("hold design consumption pause lock");

    let start = Arc::new(Notify::new());
    let start_competing = Arc::clone(&start);
    let competing_pool = app.pool.clone();
    let competing = async move {
        start_competing.notified().await;
        let mut tx = competing_pool.begin().await.expect("competing design tx");
        let outcome =
            ensure_run_admission_reservation_in_tx(&mut tx, project, competing_task, competing_at)
                .await
                .expect("competing admission");
        tx.commit().await.expect("commit competing admission");
        outcome
    };
    let wait_pool = app.pool.clone();
    let control = async {
        wait_for_lock_wait(
            &wait_pool,
            "budget_reservations",
            Some(true),
            "paused design generation settlement",
        )
        .await;
        start.notify_one();
        wait_for_lock_wait(
            &wait_pool,
            "FROM projects",
            Some(false),
            "competing admission waiting on design settlement project lock",
        )
        .await;
        release_advisory_lock(&mut pause_conn, pause_key)
            .await
            .expect("release design consumption pause lock");
    };
    let submission = submit_design_result(
        &app,
        &token,
        worker_id,
        &command,
        "succeeded",
        Some(result.clone()),
        None,
        Some(usage.clone()),
    );
    let (response, competing_outcome, ()) = tokio::join!(
        admission::during_price_edit(&app.pool, job, submission),
        competing,
        control
    );
    drop(pause_conn);
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(
        competing_outcome,
        BudgetGateDecision::Wait,
        "competing admission must be denied after design settlement consumes last capacity"
    );
    let competing_active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM budget_reservations \
         WHERE task_id = $1 AND status = 'active'",
    )
    .bind(competing_task)
    .fetch_one(&app.pool)
    .await
    .expect("competing active reservations");
    assert_eq!(
        competing_active, 0,
        "denied competing admission must not create a reservation"
    );
    let design_reservation: (String, Option<String>) = sqlx::query_as(
        "SELECT status, released_reason FROM budget_reservations \
         WHERE design_generation_job_id = $1",
    )
    .bind(job)
    .fetch_one(&app.pool)
    .await
    .expect("design reservation status");
    assert_eq!(
        design_reservation,
        ("consumed".to_owned(), Some("completed".to_owned()))
    );
    let reservation_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM budget_reservations WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("project reservation count");
    assert_eq!(
        reservation_count, 1,
        "settlement race must not create an excess reservation"
    );
    let active_total: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(cost_micros), 0)::bigint FROM budget_reservations \
         WHERE project_id = $1 AND status = 'active'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("active design capacity");
    assert_eq!(active_total, 0);
    let spend_rows: Vec<(i64, i64, i64, bool, bool)> = sqlx::query_as(
        "SELECT cost_micros, tokens_in, tokens_out, cost_known, tokens_known \
         FROM spend_ledger WHERE design_generation_job_id = $1 ORDER BY id ASC",
    )
    .bind(job)
    .fetch_all(&app.pool)
    .await
    .expect("design spend rows");
    assert_eq!(
        spend_rows,
        vec![(100, 30, 10, true, true)],
        "design actual usage must be recorded exactly once"
    );
    assert_eq!(design_budget_events(&app, project).await, (1, 1));

    // Duplicate result delivery is idempotent after settlement as well.
    let replay = submit_design_result(
        &app,
        &token,
        worker_id,
        &command,
        "succeeded",
        Some(result),
        None,
        Some(usage),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    let ledger_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM spend_ledger WHERE design_generation_job_id = $1")
            .bind(job)
            .fetch_one(&app.pool)
            .await
            .expect("ledger count after replay");
    assert_eq!(ledger_count, 1);
    assert_eq!(design_budget_events(&app, project).await, (1, 1));
    db.cleanup().await.expect("cleanup");
}

async fn assert_no_late_design_spend_without_proof(
    app: &TestApp,
    token: &str,
    worker_id: Uuid,
    job: Uuid,
    command: &Value,
    error: &Value,
) {
    let mut invalid = command.clone();
    invalid["lease_token"] = json!("invalid-test-lease");
    let denied = submit_design_result(
        app,
        token,
        worker_id,
        &invalid,
        "failed",
        None,
        Some(error.clone()),
        None,
    )
    .await;
    assert_eq!(denied.status, StatusCode::CONFLICT);
    assert_eq!(denied.body["error"]["code"], "lease_lost");
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM spend_ledger WHERE design_generation_job_id = $1")
            .bind(job)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(
        count, 0,
        "a closed lease still requires the original proof to report usage"
    );
}

#[tokio::test]
async fn design_generation_cancellation_and_timeout_preserve_late_usage_once() {
    let Some(db) = migrated_test_db_or_skip(
        "design_generation_cancellation_and_timeout_preserve_late_usage_once",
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
    configure_priced_design_budget(&app.pool, project).await;
    let (token, worker_id) = register_generation_worker_token(&app, manager, project).await;

    // Cancellation releases the active reservation; late worker usage is still persisted once.
    let (study, job, command) = start_claimed_design_generation(
        &app,
        &member_session,
        project,
        "Cancelled budgeted generation",
        &token,
        worker_id,
    )
    .await;
    let revision: i64 = sqlx::query_scalar("SELECT revision FROM design_studies WHERE id = $1")
        .bind(study)
        .fetch_one(&app.pool)
        .await
        .expect("study revision");
    let cancel_url =
        format!("/api/v1/projects/{project}/design/studies/{study}/generations/{job}/cancel");
    let cancelled = send_json(
        &app,
        Method::POST,
        &cancel_url,
        member_session.mutation_headers(),
        Some(&json!({"expected_revision": revision})),
    )
    .await;
    assert_eq!(cancelled.status, StatusCode::OK, "{}", cancelled.text);
    let reservation: (String, Option<String>) = sqlx::query_as(
        "SELECT status, released_reason FROM budget_reservations WHERE design_generation_job_id = $1",
    )
    .bind(job)
    .fetch_one(&app.pool)
    .await
    .expect("cancelled reservation");
    assert_eq!(reservation.0, "released");
    assert_eq!(reservation.1.as_deref(), Some("cancelled"));
    let cancelled_error = json!({
        "code": "cancelled",
        "classification": "infrastructure",
        "retryable": false,
        "message": "cancelled after model started",
        "details": {
            "ai_usage": {
                "design_generation": {
                    "input_tokens": 30,
                    "output_tokens": 10,
                    "cost_micros": 20,
                    "cost_known": true,
                    "tokens_known": true
                }
            }
        }
    });
    assert_no_late_design_spend_without_proof(
        &app,
        &token,
        worker_id,
        job,
        &command,
        &cancelled_error,
    )
    .await;
    for _ in 0..2 {
        let late = submit_design_result(
            &app,
            &token,
            worker_id,
            &command,
            "failed",
            None,
            Some(cancelled_error.clone()),
            None,
        )
        .await;
        assert_ne!(late.status, StatusCode::OK);
    }
    let cancelled_ledger: (i64, i64, i64, bool, bool) = sqlx::query_as(
        "SELECT count(*)::bigint, COALESCE(SUM(cost_micros), 0)::bigint, \
                COALESCE(SUM(tokens_in), 0)::bigint, \
                COALESCE(bool_and(cost_known), false), COALESCE(bool_and(tokens_known), false) \
         FROM spend_ledger WHERE design_generation_job_id = $1",
    )
    .bind(job)
    .fetch_one(&app.pool)
    .await
    .expect("late cancelled ledger");
    assert_eq!(cancelled_ledger, (1, 20, 30, true, true));
    assert_eq!(design_budget_events(&app, project).await, (1, 1));

    // Lease timeout/expiry releases reservation capacity; late usage is preserved once and never
    // double counts across duplicate late deliveries.
    let (_study2, job2, command2) = start_claimed_design_generation(
        &app,
        &member_session,
        project,
        "Timed out budgeted generation",
        &token,
        worker_id,
    )
    .await;
    let command2_id =
        Uuid::parse_str(command2["command_id"].as_str().expect("command id")).expect("uuid");
    sqlx::query(
        "UPDATE worker_commands SET lease_expires_at = now() - interval '1 minute' WHERE id = $1",
    )
    .bind(command2_id)
    .execute(&app.pool)
    .await
    .expect("expire design lease");
    // A claim tick runs recovery and records the infrastructure timeout without a task attempt.
    let (status, _body, _text) = claim_generation(&app, &token, worker_id).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let reservation2: (String, Option<String>) = sqlx::query_as(
        "SELECT status, released_reason FROM budget_reservations WHERE design_generation_job_id = $1",
    )
    .bind(job2)
    .fetch_one(&app.pool)
    .await
    .expect("expired reservation");
    assert_eq!(reservation2.0, "released");
    assert_eq!(reservation2.1.as_deref(), Some("expired"));
    let timeout_error = json!({
        "code": "timeout",
        "classification": "infrastructure",
        "retryable": true,
        "message": "generation timed out",
        "details": {
            "ai_usage": {
                "design_generation": {
                    "input_tokens": 40,
                    "output_tokens": 10,
                    "cost_micros": 25,
                    "cost_known": true,
                    "tokens_known": true
                }
            }
        }
    });
    assert_no_late_design_spend_without_proof(
        &app,
        &token,
        worker_id,
        job2,
        &command2,
        &timeout_error,
    )
    .await;
    for _ in 0..2 {
        let late = submit_design_result(
            &app,
            &token,
            worker_id,
            &command2,
            "failed",
            None,
            Some(timeout_error.clone()),
            None,
        )
        .await;
        assert_ne!(late.status, StatusCode::OK);
    }
    let timeout_ledger: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT count(*)::bigint, COALESCE(SUM(cost_micros), 0)::bigint, \
                COALESCE(SUM(tokens_in), 0)::bigint, COALESCE(SUM(tokens_out), 0)::bigint \
         FROM spend_ledger WHERE design_generation_job_id = $1",
    )
    .bind(job2)
    .fetch_one(&app.pool)
    .await
    .expect("late timed out ledger");
    assert_eq!(timeout_ledger, (1, 25, 40, 10));
    assert_eq!(design_budget_events(&app, project).await, (2, 2));
    let command2_status: String =
        sqlx::query_scalar("SELECT status FROM worker_commands WHERE id = $1")
            .bind(command2_id)
            .fetch_one(&app.pool)
            .await
            .expect("command status");
    assert_eq!(command2_status, "failed");
}

#[allow(clippy::type_complexity)]
#[tokio::test]
async fn expired_design_lease_retry_keeps_original_usage_once_and_retry_reservation_active() {
    let Some(db) = migrated_test_db_or_skip(
        "expired_design_lease_retry_keeps_original_usage_once_and_retry_reservation_active",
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
    configure_priced_design_budget(&app.pool, project).await;
    let (token, worker_id) = register_generation_worker_token(&app, manager, project).await;
    let (_study, job, original_command) = start_claimed_design_generation(
        &app,
        &member_session,
        project,
        "Expired lease retry budget generation",
        &token,
        worker_id,
    )
    .await;
    let original_command_id = original_command["command_id"]
        .as_str()
        .expect("original command id")
        .to_owned();
    let original_reservation: (Uuid, String, String, Option<String>) = sqlx::query_as(
        "SELECT id, reservation_key, status, released_reason FROM budget_reservations \
         WHERE design_generation_job_id = $1",
    )
    .bind(job)
    .fetch_one(&app.pool)
    .await
    .expect("original reservation");
    assert_eq!(original_reservation.2, "active");
    assert_eq!(original_reservation.3, None);
    assert!(original_reservation.1.contains(&original_command_id));

    // Expire the original command lease and recover it (infrastructure failure, reservation
    // released, job retryable). The next supervisor tick dispatches a retry with its own command
    // and its own active reservation.
    sqlx::query(
        "UPDATE worker_commands SET lease_expires_at = now() - interval '1 minute' WHERE id = $1",
    )
    .bind(Uuid::parse_str(&original_command_id).expect("original cmd uuid"))
    .execute(&app.pool)
    .await
    .expect("expire original design lease");
    let (status, _body, text) = claim_generation(&app, &token, worker_id).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{text}");
    let original_after_expiry: (String, Option<String>) =
        sqlx::query_as("SELECT status, released_reason FROM budget_reservations WHERE id = $1")
            .bind(original_reservation.0)
            .fetch_one(&app.pool)
            .await
            .expect("expired original reservation");
    assert_eq!(
        original_after_expiry,
        ("released".to_owned(), Some("expired".to_owned()))
    );
    tick(&app).await;

    let retry_row: (
        Uuid,
        String,
        String,
        i64,
        i64,
        bool,
        bool,
        Option<String>,
        Option<OffsetDateTime>,
        OffsetDateTime,
    ) = sqlx::query_as(
        "SELECT id, reservation_key, status, cost_micros, tokens, cost_known, tokens_known, \
                    released_reason, released_at, updated_at \
             FROM budget_reservations \
             WHERE design_generation_job_id = $1 AND reservation_key <> $2",
    )
    .bind(job)
    .bind(&original_reservation.1)
    .fetch_one(&app.pool)
    .await
    .expect("retry reservation");
    assert_eq!(retry_row.2, "active");
    assert_eq!(retry_row.3, 60);
    assert_eq!(retry_row.4, 60);
    assert!(retry_row.5 && retry_row.6);
    assert_eq!(retry_row.7, None);
    assert_eq!(retry_row.8, None);
    let retry_command_id: Uuid = sqlx::query_scalar(
        "SELECT command_id FROM design_generation_jobs WHERE id = $1 AND state = 'queued'",
    )
    .bind(job)
    .fetch_one(&app.pool)
    .await
    .expect("dispatched retry command");
    assert_ne!(retry_command_id.to_string(), original_command_id);
    assert!(retry_row.1.contains(&retry_command_id.to_string()));

    // Late delivery of the original command's actual usage after the retry was dispatched must
    // record exactly one original-command ledger row and must not consume or mutate the active
    // retry reservation even when the same payload is delivered twice.
    let late_usage = json!({
        "code": "lease_expired",
        "classification": "infrastructure",
        "retryable": true,
        "message": "original lease expired",
        "details": {
            "ai_usage": {
                "design_generation": {
                    "input_tokens": 40,
                    "output_tokens": 10,
                    "cost_micros": 25,
                    "cost_known": true,
                    "tokens_known": true
                }
            }
        }
    });
    let original_ledger_key =
        format!("design-generation:{job}:command:{original_command_id}:usage");
    assert_no_late_design_spend_without_proof(
        &app,
        &token,
        worker_id,
        job,
        &original_command,
        &late_usage,
    )
    .await;
    for delivery in 0..2 {
        let submission = submit_design_result(
            &app,
            &token,
            worker_id,
            &original_command,
            "failed",
            None,
            Some(late_usage.clone()),
            None,
        );
        let late = admission::during_price_edit(&app.pool, job, submission).await;
        assert_ne!(late.status, StatusCode::OK);
        let original_rows: Vec<(String, i64, i64, i64, bool, bool)> = sqlx::query_as(
            "SELECT idempotency_key, cost_micros, tokens_in, tokens_out, cost_known, tokens_known \
             FROM spend_ledger WHERE idempotency_key = $1",
        )
        .bind(&original_ledger_key)
        .fetch_all(&app.pool)
        .await
        .expect("original command ledger rows");
        assert_eq!(
            original_rows,
            vec![(original_ledger_key.clone(), 25, 40, 10, true, true)],
            "delivery {delivery} must keep exactly one original-command ledger entry"
        );
        let original_total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM spend_ledger WHERE design_generation_job_id = $1",
        )
        .bind(job)
        .fetch_one(&app.pool)
        .await
        .expect("original total ledger count");
        assert_eq!(original_total, 1);
        let retry_reservation_after_late: (
            Uuid,
            String,
            String,
            i64,
            i64,
            bool,
            bool,
            Option<String>,
            Option<OffsetDateTime>,
            OffsetDateTime,
        ) = sqlx::query_as(
            "SELECT id, reservation_key, status, cost_micros, tokens, cost_known, tokens_known, \
                    released_reason, released_at, updated_at \
             FROM budget_reservations WHERE id = $1",
        )
        .bind(retry_row.0)
        .fetch_one(&app.pool)
        .await
        .expect("unchanged retry reservation");
        assert_eq!(
            retry_reservation_after_late, retry_row,
            "late original usage must leave the active retry reservation unchanged"
        );
    }
    assert_eq!(design_budget_events(&app, project).await, (1, 1));

    // Claim and complete the retry; its own usage records once, consumes only the retry
    // reservation, and totals include both original and retry actual usage exactly once.
    let (status, retry_body, text) = claim_generation(&app, &token, worker_id).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let retry_command = retry_body["command"].clone();
    assert_eq!(retry_command["kind"], json!("design.generate"));
    assert_eq!(
        retry_command["command_id"],
        json!(retry_command_id.to_string())
    );
    let uploads = upload_variant_previews(&app, &token, &retry_command).await;
    let isolated_ref = format!("atrium/task-design-{job}");
    let isolated_commit = "1234567890abcdef1234567890abcdef12345678";
    let source_commit = "abcdef1234567890abcdef1234567890abcdef12";
    let mut retry_result = manifest_result(
        &retry_command,
        &uploads,
        source_commit,
        &isolated_ref,
        isolated_commit,
    );
    retry_result["generation_metadata"]["ai_usage"] = json!({
        "design_generation": {
            "input_tokens": 30,
            "output_tokens": 10,
            "cost_micros": 20,
            "cost_known": true,
            "tokens_known": true
        }
    });
    let retry_result_body = retry_result.clone();
    let retry_response = submit_design_result(
        &app,
        &token,
        worker_id,
        &retry_command,
        "succeeded",
        Some(retry_result),
        None,
        Some(json!({"input_tokens": 30, "output_tokens": 10, "cost_micros": 20})),
    )
    .await;
    assert_eq!(
        retry_response.status,
        StatusCode::OK,
        "{}",
        retry_response.text
    );
    let retry_replay = submit_design_result(
        &app,
        &token,
        worker_id,
        &retry_command,
        "succeeded",
        Some(retry_result_body),
        None,
        Some(json!({"input_tokens": 30, "output_tokens": 10, "cost_micros": 20})),
    )
    .await;
    assert_eq!(retry_replay.status, StatusCode::OK, "{}", retry_replay.text);

    let ledger_rows: Vec<(String, i64, i64, i64, bool, bool)> = sqlx::query_as(
        "SELECT idempotency_key, cost_micros, tokens_in, tokens_out, cost_known, tokens_known \
         FROM spend_ledger WHERE design_generation_job_id = $1 ORDER BY idempotency_key ASC",
    )
    .bind(job)
    .fetch_all(&app.pool)
    .await
    .expect("final job ledger rows");
    let retry_ledger_key = format!("design-generation:{job}:command:{retry_command_id}:usage");
    let mut expected_rows = vec![
        (original_ledger_key, 25, 40, 10, true, true),
        (retry_ledger_key, 20, 30, 10, true, true),
    ];
    expected_rows.sort_by(|left, right| left.0.cmp(&right.0));
    assert_eq!(ledger_rows, expected_rows);
    let totals: (i64, i64, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(cost_micros), 0)::bigint, COALESCE(SUM(tokens_in), 0)::bigint, \
                COALESCE(SUM(tokens_out), 0)::bigint \
         FROM spend_ledger WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("final project ledger totals");
    assert_eq!(totals, (45, 70, 20));
    let consumed_retry: (String, Option<String>) =
        sqlx::query_as("SELECT status, released_reason FROM budget_reservations WHERE id = $1")
            .bind(retry_row.0)
            .fetch_one(&app.pool)
            .await
            .expect("consumed retry reservation");
    assert_eq!(
        consumed_retry,
        ("consumed".to_owned(), Some("completed".to_owned()))
    );
    let job_state: (String, i32, i32) = sqlx::query_as(
        "SELECT state, task_attempts, infrastructure_attempts \
         FROM design_generation_jobs WHERE id = $1",
    )
    .bind(job)
    .fetch_one(&app.pool)
    .await
    .expect("completed retry job");
    assert_eq!(job_state, ("succeeded".to_owned(), 0, 1));
    assert_eq!(design_budget_events(&app, project).await, (2, 2));
}

#[tokio::test]
async fn design_generation_missing_usage_preserves_unknown_flags_without_fabricating_zero() {
    let Some(db) = migrated_test_db_or_skip(
        "design_generation_missing_usage_preserves_unknown_flags_without_fabricating_zero",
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
    configure_priced_design_budget(&app.pool, project).await;
    let (token, worker_id) = register_generation_worker_token(&app, manager, project).await;
    let (_study, job, command) = start_claimed_design_generation(
        &app,
        &member_session,
        project,
        "Missing usage generation",
        &token,
        worker_id,
    )
    .await;
    let error = json!({
        "code": "opencode_failed",
        "classification": "infrastructure",
        "retryable": true,
        "message": "session failed without stats"
    });
    let response = submit_design_result(
        &app,
        &token,
        worker_id,
        &command,
        "failed",
        None,
        Some(error),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let row: (i64, i64, i64, bool, bool) = sqlx::query_as(
        "SELECT cost_micros, tokens_in, tokens_out, cost_known, tokens_known \
         FROM spend_ledger WHERE design_generation_job_id = $1",
    )
    .bind(job)
    .fetch_one(&app.pool)
    .await
    .expect("missing usage ledger row");
    assert_eq!(row, (0, 0, 0, false, false));
    let reservation: (String, Option<String>) = sqlx::query_as(
        "SELECT status, released_reason FROM budget_reservations WHERE design_generation_job_id = $1",
    )
    .bind(job)
    .fetch_one(&app.pool)
    .await
    .expect("reservation");
    assert_eq!(reservation.0, "consumed");
    assert_eq!(reservation.1.as_deref(), Some("completed"));
}

#[tokio::test]
async fn design_generation_partial_usage_keeps_known_subtotals_and_flags_once_on_replay() {
    let Some(db) = migrated_test_db_or_skip(
        "design_generation_partial_usage_keeps_known_subtotals_and_flags_once_on_replay",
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
    configure_priced_design_budget(&app.pool, project).await;
    let (token, worker_id) = register_generation_worker_token(&app, manager, project).await;
    let (_study, job, command) = start_claimed_design_generation(
        &app,
        &member_session,
        project,
        "Partial usage generation",
        &token,
        worker_id,
    )
    .await;
    let partial_error = json!({
        "code": "opencode_failed",
        "classification": "infrastructure",
        "retryable": true,
        "message": "session failed with partial usage",
        "details": {
            "ai_usage": {
                "design_generation": {
                    "input_tokens": 140,
                    "output_tokens": null,
                    "cost_micros": 30,
                    "cost_known": false,
                    "tokens_known": false
                }
            }
        }
    });
    let first = submit_design_result(
        &app,
        &token,
        worker_id,
        &command,
        "failed",
        None,
        Some(partial_error.clone()),
        None,
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let replay = submit_design_result(
        &app,
        &token,
        worker_id,
        &command,
        "failed",
        None,
        Some(partial_error),
        None,
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(
        replay.header("x-atrium-idempotent-replay"),
        Some("true"),
        "{}",
        replay.text
    );

    let rows: Vec<(String, i64, i64, i64, bool, bool)> = sqlx::query_as(
        "SELECT idempotency_key, cost_micros, tokens_in, tokens_out, cost_known, tokens_known \
         FROM spend_ledger WHERE design_generation_job_id = $1",
    )
    .bind(job)
    .fetch_all(&app.pool)
    .await
    .expect("partial design ledger rows");
    let expected_key = format!(
        "design-generation:{job}:command:{}:usage",
        command["command_id"].as_str().expect("command id")
    );
    assert_eq!(
        rows,
        vec![(expected_key, 30, 140, 0, false, false)],
        "exact known subtotals and incomplete flags must be persisted once"
    );
    assert_eq!(design_budget_events(&app, project).await, (1, 1));
    let reservation: (String, Option<String>) = sqlx::query_as(
        "SELECT status, released_reason FROM budget_reservations WHERE design_generation_job_id = $1",
    )
    .bind(job)
    .fetch_one(&app.pool)
    .await
    .expect("partial reservation");
    assert_eq!(reservation.0, "consumed");
    assert_eq!(reservation.1.as_deref(), Some("completed"));
}

#[tokio::test]
async fn concurrent_design_generations_for_last_capacity_reserve_only_one() {
    let Some(db) = migrated_test_db_or_skip(
        "concurrent_design_generations_for_last_capacity_reserve_only_one",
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
    configure_priced_design_budget(&app.pool, project).await;
    // Tighten the shared project/day capacity to exactly one 60 micro design estimate.
    BudgetLimitService::new(app.pool.clone())
        .replace_limits(
            project,
            &ReplaceBudgetLimitsInput {
                project_limit: BudgetLimit::new(Some(60), None),
                daily_limit: BudgetLimit::new(Some(60), None),
                task_limits: Vec::new(),
                expected_revision: None,
                if_match: None,
            },
            OffsetDateTime::now_utc(),
            None,
            &BudgetActor::system(),
        )
        .await
        .expect("tight last-capacity limits");
    let (token, worker_id) = register_generation_worker_token(&app, manager, project).await;

    let first = create_study(
        &app,
        &member_session,
        project,
        "Last capacity generation A",
        Some("First competing generation."),
    )
    .await;
    let second = create_study(
        &app,
        &member_session,
        project,
        "Last capacity generation B",
        Some("Second competing generation."),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    assert_eq!(second.status, StatusCode::OK, "{}", second.text);
    let study_a = Uuid::parse_str(first.body["id"].as_str().expect("study a")).expect("uuid");
    let study_b = Uuid::parse_str(second.body["id"].as_str().expect("study b")).expect("uuid");
    tick(&app).await;

    let active_reservations: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT design_generation_job_id, cost_micros FROM budget_reservations \
         WHERE project_id = $1 AND phase = 'design' AND status = 'active'",
    )
    .bind(project)
    .fetch_all(&app.pool)
    .await
    .expect("active design reservations");
    assert_eq!(
        active_reservations.len(),
        1,
        "two concurrent requests for last capacity must not both reserve"
    );
    let reserved_job = active_reservations[0].0;
    assert_eq!(active_reservations[0].1, 60);
    let queued_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands \
         WHERE project_id = $1 AND kind = 'design.generate' AND status = 'queued'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("queued design commands");
    assert_eq!(queued_commands, 1);
    let waiting_job: (Uuid, Option<Uuid>) = if reserved_job
        == sqlx::query_scalar::<_, Uuid>(
            "SELECT id FROM design_generation_jobs WHERE study_id = $1",
        )
        .bind(study_a)
        .fetch_one(&app.pool)
        .await
        .expect("job a")
    {
        sqlx::query_as("SELECT id, command_id FROM design_generation_jobs WHERE study_id = $1")
            .bind(study_b)
            .fetch_one(&app.pool)
            .await
            .expect("job b")
    } else {
        sqlx::query_as("SELECT id, command_id FROM design_generation_jobs WHERE study_id = $1")
            .bind(study_a)
            .fetch_one(&app.pool)
            .await
            .expect("job a")
    };
    assert_eq!(
        waiting_job.1, None,
        "waiting generation must not have a command"
    );
    let waiting_reservations: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM budget_reservations WHERE design_generation_job_id = $1",
    )
    .bind(waiting_job.0)
    .fetch_one(&app.pool)
    .await
    .expect("waiting job reservations");
    assert_eq!(waiting_reservations, 0);

    let waiting_study: Uuid =
        sqlx::query_scalar("SELECT study_id FROM design_generation_jobs WHERE id=$1")
            .bind(waiting_job.0)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    let diagnostic = || async {
        let response = send_json(
            &app,
            Method::GET,
            &study_child_url(
                project,
                waiting_study,
                &format!("/generations/{}", waiting_job.0),
            ),
            member_session.read_headers(),
            None,
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body["metadata"]["availability"]["generation"].clone()
    };
    assert_eq!(diagnostic().await, "budget_wait");
    assert_eq!(diagnostic().await, "budget_wait");
    assert_single_active_capacity(&app.pool, project, 60).await;

    // Claim the single admitted command, then cancel it so the waiting job can reserve on the
    // next supervisor tick and compete for the same freed capacity.
    let (claim_status, body, text) = claim_generation(&app, &token, worker_id).await;
    assert_eq!(claim_status, StatusCode::OK, "{text}");
    let command = body["command"].clone();
    assert_eq!(command["kind"], json!("design.generate"));
    let reserved_study_id: Uuid =
        sqlx::query_scalar("SELECT study_id FROM design_generation_jobs WHERE id = $1")
            .bind(reserved_job)
            .fetch_one(&app.pool)
            .await
            .expect("reserved study");
    let revision: i64 = sqlx::query_scalar("SELECT revision FROM design_studies WHERE id = $1")
        .bind(reserved_study_id)
        .fetch_one(&app.pool)
        .await
        .expect("revision");
    let cancel_url = format!(
        "/api/v1/projects/{project}/design/studies/{reserved_study_id}/generations/{reserved_job}/cancel"
    );
    let cancelled = send_json(
        &app,
        Method::POST,
        &cancel_url,
        member_session.mutation_headers(),
        Some(&json!({"expected_revision": revision})),
    )
    .await;
    assert_eq!(cancelled.status, StatusCode::OK, "{}", cancelled.text);
    assert_eq!(diagnostic().await, "awaiting_claim");
    tick(&app).await;
    let waiting_after: (Uuid, Option<Uuid>) =
        sqlx::query_as("SELECT id, command_id FROM design_generation_jobs WHERE id = $1")
            .bind(waiting_job.0)
            .fetch_one(&app.pool)
            .await
            .expect("waiting job after cancel");
    assert!(
        waiting_after.1.is_some(),
        "freed capacity must dispatch the waiting generation"
    );
    let waiting_reservation: (String, i64) = sqlx::query_as(
        "SELECT status, cost_micros FROM budget_reservations \
         WHERE design_generation_job_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(waiting_job.0)
    .fetch_one(&app.pool)
    .await
    .expect("re-reserved waiting job");
    assert_eq!(waiting_reservation, ("active".to_owned(), 60));
    assert_eq!(diagnostic().await, "awaiting_claim");
    db.cleanup().await.unwrap();
}

struct DesignBudgetRaceFixture {
    app: TestApp,
    clock: Arc<ManualClock>,
    project: Uuid,
    token: String,
    worker_id: Uuid,
    job: Uuid,
    command_id: Uuid,
    base: OffsetDateTime,
}

async fn seed_design_budget_race_fixture(
    db: &TestDatabase,
    title: &str,
) -> DesignBudgetRaceFixture {
    let base =
        OffsetDateTime::from_unix_timestamp(OffsetDateTime::now_utc().unix_timestamp() - 300)
            .expect("whole-second test base");
    let clock = Arc::new(ManualClock::new(base));
    let app = TestApp::with_clock(db, 1024 * 1024, clock.clone());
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
    configure_priced_design_budget(&app.pool, project).await;
    // Tighten the shared project/day capacity to one 60 micro design estimate. A competing audit
    // run (agent-only estimate 60) then contends for the exact same last capacity.
    BudgetLimitService::new(app.pool.clone())
        .replace_limits(
            project,
            &ReplaceBudgetLimitsInput {
                project_limit: BudgetLimit::new(Some(60), None),
                daily_limit: BudgetLimit::new(Some(60), None),
                task_limits: Vec::new(),
                expected_revision: None,
                if_match: None,
            },
            base,
            None,
            &BudgetActor::system(),
        )
        .await
        .expect("tight race limits");
    let (token, worker_id) = register_generation_worker_token(&app, manager, project).await;
    let created = create_study(
        &app,
        &member_session,
        project,
        title,
        Some("Concurrent expiry and competing admission must conserve last capacity."),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let study = Uuid::parse_str(created.body["id"].as_str().expect("study")).expect("uuid");
    let job: Uuid = sqlx::query_scalar("SELECT id FROM design_generation_jobs WHERE study_id = $1")
        .bind(study)
        .fetch_one(&app.pool)
        .await
        .expect("job");
    tick_at(&app, base).await;
    let command_id: Uuid = sqlx::query_scalar(
        "SELECT command_id FROM design_generation_jobs WHERE id = $1 AND state = 'queued'",
    )
    .bind(job)
    .fetch_one(&app.pool)
    .await
    .expect("dispatched design command id");
    DesignBudgetRaceFixture {
        app,
        clock,
        project,
        token,
        worker_id,
        job,
        command_id,
        base,
    }
}

async fn insert_ready_audit_task(pool: &PgPool, project: Uuid, label: &str) -> Uuid {
    let task = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, kind, status) \
         VALUES ($1, $2, $3, 'audit', 'ready')",
    )
    .bind(task)
    .bind(project)
    .bind(format!("Competing audit task {label}"))
    .execute(pool)
    .await
    .expect("competing audit task");
    task
}

type ActiveReservationRow = (
    String,
    Option<Uuid>,
    Option<Uuid>,
    Option<OffsetDateTime>,
    i64,
);

async fn assert_single_active_capacity(
    pool: &PgPool,
    project: Uuid,
    expected_cost: i64,
) -> ActiveReservationRow {
    let rows: Vec<ActiveReservationRow> = sqlx::query_as(
        "SELECT phase, design_generation_job_id, task_id, expires_at, cost_micros \
         FROM budget_reservations WHERE project_id = $1 AND status = 'active' \
         ORDER BY created_at ASC, id ASC",
    )
    .bind(project)
    .fetch_all(pool)
    .await
    .expect("active reservations");
    assert_eq!(
        rows.len(),
        1,
        "only one request may hold active capacity: {rows:?}"
    );
    assert_eq!(rows[0].4, expected_cost);
    let reserved_total: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(cost_micros), 0)::bigint FROM budget_reservations \
         WHERE project_id = $1 AND status = 'active'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("active reserved total");
    assert!(
        reserved_total <= 60,
        "active reservations must not exceed last capacity: {reserved_total}"
    );
    rows.into_iter().next().expect("single active reservation")
}

async fn claim_design_command_for_race(
    fixture: &DesignBudgetRaceFixture,
    claim_at: OffsetDateTime,
) -> (Value, Uuid) {
    sqlx::query("UPDATE workers SET last_heartbeat_at = $2 WHERE id = $1")
        .bind(fixture.worker_id)
        .bind(claim_at)
        .execute(&fixture.app.pool)
        .await
        .expect("worker heartbeat");
    fixture.clock.set(claim_at);
    let (status, body, text) =
        claim_generation(&fixture.app, &fixture.token, fixture.worker_id).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let command = body["command"].clone();
    let command_id =
        Uuid::parse_str(command["command_id"].as_str().expect("command id")).expect("uuid");
    (command, command_id)
}

#[tokio::test]
async fn design_dispatch_defers_a_price_edit_without_stalling_the_supervisor() {
    let Some(db) = migrated_test_db_or_skip("design_dispatch_price_edit").await else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, _, member_session, _, _) =
        p406::seed_design_project(&app).await;
    configure_priced_design_budget(&app.pool, project).await;
    register_generation_worker_token(&app, manager, project).await;
    let created = create_study(
        &app,
        &member_session,
        project,
        "Updated price",
        Some("Check today's price before reserving a design model call."),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let study = Uuid::parse_str(created.body["id"].as_str().unwrap()).unwrap();
    let mut writer = app.pool.begin().await.unwrap();
    sqlx::query("UPDATE projects SET settings=jsonb_set(settings,'{ai_budget,agent_input_tokens}','30') WHERE id=$1")
        .bind(project).execute(writer.as_mut()).await.unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(3), tick(&app))
        .await
        .expect("dispatch held up unrelated planning for a price edit");
    let deferred: bool = sqlx::query_scalar(
        "SELECT command_id IS NULL AND attempt=0 AND state='queued'
         AND NOT EXISTS(SELECT FROM budget_reservations WHERE design_generation_job_id=j.id)
         FROM design_generation_jobs j WHERE j.study_id=$1",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(deferred);
    writer.commit().await.unwrap();
    tick(&app).await;
    let hold = assert_single_active_capacity(&app.pool, project, 50).await;
    assert_eq!(hold.0, "design");
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn design_claim_rechecks_the_current_price_and_limits_before_spending_an_attempt() {
    for pricing in [true, false] {
        let Some(db) = migrated_test_db_or_skip("design_current_budget").await else {
            return;
        };
        let fixture = seed_design_budget_race_fixture(&db, "Updated generation budget").await;
        let pool = &fixture.app.pool;
        let at = fixture.base + Duration::seconds(1);
        fixture.clock.set(at);
        if pricing {
            sqlx::query("UPDATE projects SET settings=jsonb_set(settings,'{ai_budget,agent_input_tokens}','41') WHERE id=$1")
                .bind(fixture.project).execute(pool).await.unwrap();
        } else {
            BudgetLimitService::new(pool.clone())
                .replace_limits(
                    fixture.project,
                    &ReplaceBudgetLimitsInput {
                        project_limit: BudgetLimit::UNLIMITED,
                        daily_limit: BudgetLimit::new(None, Some(59)),
                        task_limits: vec![],
                        expected_revision: None,
                        if_match: None,
                    },
                    at,
                    None,
                    &BudgetActor::system(),
                )
                .await
                .unwrap();
        }
        let (status, _, _) =
            claim_generation(&fixture.app, &fixture.token, fixture.worker_id).await;
        assert_eq!(
            status,
            StatusCode::NO_CONTENT,
            "stale generation reservation, pricing={pricing}"
        );
        tick_at(&fixture.app, at).await;
        let deferred:bool=sqlx::query_scalar(
            "SELECT j.attempt=0 AND j.state='queued' AND j.command_id IS NULL
             AND c.status='cancelled' AND c.finished_at IS NOT NULL AND c.claimed_at IS NULL
             AND NOT EXISTS(SELECT FROM budget_reservations WHERE design_generation_job_id=j.id AND status='active')
             FROM design_generation_jobs j JOIN worker_commands c ON c.id=$2 WHERE j.id=$1")
            .bind(fixture.job).bind(fixture.command_id).fetch_one(pool).await.unwrap();
        assert!(deferred);
        configure_priced_design_budget(pool, fixture.project).await;
        tick_at(&fixture.app, at + Duration::seconds(1)).await;
        let (_, fresh) = claim_design_command_for_race(&fixture, at + Duration::seconds(2)).await;
        assert_ne!(fresh, fixture.command_id);
        let hold = assert_single_active_capacity(pool, fixture.project, 60).await;
        assert_eq!(hold.1, Some(fixture.job));
        db.cleanup().await.unwrap();
    }
}

#[tokio::test]
async fn concurrent_design_claim_and_expiry_competing_admission_serialize_capacity() {
    let Some(db) = migrated_test_db_or_skip(
        "concurrent_design_claim_and_expiry_competing_admission_serialize_capacity",
    )
    .await
    else {
        return;
    };
    let fixture = seed_design_budget_race_fixture(&db, "Concurrent claim race").await;
    let claim_at = fixture.base + Duration::seconds(10);
    let near_expiry = claim_at + Duration::milliseconds(1);
    set_active_design_reservation_expiry(&fixture.app, fixture.job, near_expiry).await;
    sqlx::query("UPDATE workers SET last_heartbeat_at = $2 WHERE id = $1")
        .bind(fixture.worker_id)
        .bind(claim_at)
        .execute(&fixture.app.pool)
        .await
        .expect("worker heartbeat");
    fixture.clock.set(claim_at);
    let competing_task =
        insert_ready_audit_task(&fixture.app.pool, fixture.project, "claim race").await;
    let competing_at = claim_at + Duration::seconds(2);

    // Hold the competing admission transaction open after it has released the expired design
    // reservation and taken the last capacity. The claim's non-locking validity read would still
    // see the old active row and then overwrite/ignore the release without row locking.
    let mut competing_tx = fixture.app.pool.begin().await.expect("competing tx");
    let competing_outcome = ensure_run_admission_reservation_in_tx(
        &mut competing_tx,
        fixture.project,
        competing_task,
        competing_at,
    )
    .await
    .expect("competing admission");
    assert_eq!(competing_outcome, BudgetGateDecision::Allow);

    let pool = fixture.app.pool.clone();
    let (claim_result, ()) = tokio::join!(
        claim_generation(&fixture.app, &fixture.token, fixture.worker_id),
        async move {
            wait_for_lock_wait(
                &pool,
                "JOIN projects p",
                Some(false),
                "design claim racing expiry",
            )
            .await;
            competing_tx
                .commit()
                .await
                .expect("commit competing admission");
        }
    );
    let (status, _body, text) = claim_result;
    assert_eq!(
        status,
        StatusCode::NO_CONTENT,
        "claim must reject after the competing admission serialized the expired reservation: {text}"
    );
    let command_state: (String, String) =
        sqlx::query_as("SELECT status, idempotency_key FROM worker_commands WHERE id = $1")
            .bind(fixture.command_id)
            .fetch_one(&fixture.app.pool)
            .await
            .expect("cancelled design command");
    assert_eq!(command_state.0, "cancelled");
    assert!(command_state.1.contains(&fixture.command_id.to_string()));
    let design_reservation: (String, Option<String>) = sqlx::query_as(
        "SELECT status, released_reason FROM budget_reservations \
         WHERE design_generation_job_id = $1 ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(fixture.job)
    .fetch_one(&fixture.app.pool)
    .await
    .expect("released design reservation");
    assert_eq!(
        design_reservation,
        ("released".to_owned(), Some("expired".to_owned()))
    );
    let active = assert_single_active_capacity(&fixture.app.pool, fixture.project, 60).await;
    assert_eq!(active.0, "run");
    assert_eq!(active.2, Some(competing_task));
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn design_claim_winning_expiry_race_keeps_active_reservation_covering_lease() {
    let Some(db) = migrated_test_db_or_skip(
        "design_claim_winning_expiry_race_keeps_active_reservation_covering_lease",
    )
    .await
    else {
        return;
    };
    let fixture = seed_design_budget_race_fixture(&db, "Claim wins race").await;
    let claim_at = fixture.base + Duration::seconds(10);
    let near_expiry = claim_at + Duration::milliseconds(1);
    set_active_design_reservation_expiry(&fixture.app, fixture.job, near_expiry).await;
    sqlx::query("UPDATE workers SET last_heartbeat_at = $2 WHERE id = $1")
        .bind(fixture.worker_id)
        .bind(claim_at)
        .execute(&fixture.app.pool)
        .await
        .expect("worker heartbeat");
    fixture.clock.set(claim_at);
    let competing_task =
        insert_ready_audit_task(&fixture.app.pool, fixture.project, "claim wins").await;
    let competing_at = claim_at + Duration::seconds(2);
    let pause_key = install_reservation_expiry_pause_trigger(&fixture.app.pool)
        .await
        .expect("install expiry pause trigger");
    let mut pause_conn = acquire_advisory_lock(&fixture.app.pool, pause_key)
        .await
        .expect("hold expiry pause lock");
    let start = Arc::new(Notify::new());
    let start_competing = Arc::clone(&start);
    let competing_pool = fixture.app.pool.clone();
    let wait_pool = fixture.app.pool.clone();
    let project = fixture.project;
    let (claim_result, competing_outcome, ()) = tokio::join!(
        claim_generation(&fixture.app, &fixture.token, fixture.worker_id),
        async move {
            start_competing.notified().await;
            let mut tx = competing_pool.begin().await.expect("competing tx");
            let outcome = ensure_run_admission_reservation_in_tx(
                &mut tx,
                project,
                competing_task,
                competing_at,
            )
            .await
            .expect("competing admission");
            tx.commit().await.expect("commit competing admission");
            outcome
        },
        async {
            wait_for_lock_wait(
                &wait_pool,
                "budget_reservations",
                Some(true),
                "paused design claim extension",
            )
            .await;
            start.notify_one();
            wait_for_lock_wait(
                &wait_pool,
                "FROM projects",
                Some(false),
                "competing admission waiting on design claim's pricing lock",
            )
            .await;
            release_advisory_lock(&mut pause_conn, pause_key)
                .await
                .expect("release expiry pause");
        }
    );
    drop(pause_conn);
    let (status, body, text) = claim_result;
    assert_eq!(status, StatusCode::OK, "{text}");
    let command_id =
        Uuid::parse_str(body["command"]["command_id"].as_str().expect("command id")).expect("uuid");
    let lease_expires_at: OffsetDateTime =
        sqlx::query_scalar("SELECT lease_expires_at FROM worker_commands WHERE id = $1")
            .bind(command_id)
            .fetch_one(&fixture.app.pool)
            .await
            .expect("lease expiry");
    assert!(lease_expires_at > near_expiry);
    let reservation: (String, Option<OffsetDateTime>) = sqlx::query_as(
        "SELECT status, expires_at FROM budget_reservations WHERE design_generation_job_id = $1",
    )
    .bind(fixture.job)
    .fetch_one(&fixture.app.pool)
    .await
    .expect("active design reservation covering lease");
    assert_eq!(reservation.0, "active");
    assert_eq!(
        reservation.1,
        Some(lease_expires_at),
        "successful claim must retain an active reservation covering the claimed lease"
    );
    assert_eq!(competing_outcome, BudgetGateDecision::Wait);
    let competing_reservations: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM budget_reservations WHERE task_id = $1 AND status = 'active'",
    )
    .bind(competing_task)
    .fetch_one(&fixture.app.pool)
    .await
    .expect("competing reservations");
    assert_eq!(competing_reservations, 0);
    let active = assert_single_active_capacity(&fixture.app.pool, fixture.project, 60).await;
    assert_eq!(active.0, "design");
    assert_eq!(active.1, Some(fixture.job));
    assert_eq!(active.3, Some(lease_expires_at));
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn legacy_generation_deadline_rejects_renewal_and_accounts_before_recovery() {
    let Some(db) = migrated_test_db_or_skip("legacy_generation_deadline").await else {
        return;
    };
    let fixture = seed_design_budget_race_fixture(&db, "Legacy deadline").await;
    let claim_at = fixture.base + Duration::seconds(10);
    let (command, id) = claim_design_command_for_race(&fixture, claim_at).await;
    let deadline = claim_at + atrium_server::queue::DEFAULT_LEASE_TTL;
    let app = &fixture.app;
    sqlx::query("UPDATE worker_commands SET lease_expires_at=$2 WHERE id=$1")
        .bind(id)
        .bind(claim_at + Duration::minutes(90))
        .execute(&app.pool)
        .await
        .unwrap();
    let reservation_end = deadline + Duration::seconds(10);
    set_active_design_reservation_expiry(app, fixture.job, reservation_end).await;
    fixture.clock.set(deadline);
    let lease = command["lease_id"].as_str().unwrap();
    let stale = send_json(
        app,
        Method::POST,
        &format!("/api/v1/worker/leases/{lease}/heartbeat"),
        worker_headers(&fixture.token),
        Some(&json!({"worker_id": fixture.worker_id,
        "lease_token": command["lease_token"], "extend_ms": 120_000})),
    )
    .await;
    assert_eq!(stale.status, StatusCode::CONFLICT, "{}", stale.text);
    assert_eq!(stale.body["error"]["code"], "lease_lost");
    let end: OffsetDateTime = sqlx::query_scalar("SELECT expires_at FROM budget_reservations WHERE design_generation_job_id=$1 AND status='active'")
        .bind(fixture.job).fetch_one(&app.pool).await.unwrap();
    assert_eq!(end, reservation_end);
    let timeout_error = json!({
        "code": "timeout",
        "classification": "infrastructure",
        "retryable": true,
        "message": "generation timed out",
        "details": {
            "ai_usage": {
                "design_generation": {
                    "input_tokens": 40,
                    "output_tokens": 10,
                    "cost_micros": 25,
                    "cost_known": true,
                    "tokens_known": true
                }
            }
        }
    });
    assert_no_late_design_spend_without_proof(
        app,
        &fixture.token,
        fixture.worker_id,
        fixture.job,
        &command,
        &timeout_error,
    )
    .await;
    for _ in 0..2 {
        let submission = submit_design_result(
            app,
            &fixture.token,
            fixture.worker_id,
            &command,
            "failed",
            None,
            Some(timeout_error.clone()),
            None,
        );
        let late = admission::during_price_edit(&app.pool, fixture.job, submission).await;
        assert_eq!(late.status, StatusCode::CONFLICT);
    }
    let timeout_ledger: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT count(*)::bigint, COALESCE(SUM(cost_micros), 0)::bigint, \
                COALESCE(SUM(tokens_in), 0)::bigint, COALESCE(SUM(tokens_out), 0)::bigint \
         FROM spend_ledger WHERE design_generation_job_id = $1",
    )
    .bind(fixture.job)
    .fetch_one(&app.pool)
    .await
    .expect("late timed out ledger");
    assert_eq!(timeout_ledger, (1, 25, 40, 10));
    let status: String = sqlx::query_scalar("SELECT status FROM worker_commands WHERE id=$1")
        .bind(id)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(status, "running");
}

#[tokio::test]
async fn concurrent_design_renewal_and_expiry_competing_admission_serialize_capacity() {
    let Some(db) = migrated_test_db_or_skip(
        "concurrent_design_renewal_and_expiry_competing_admission_serialize_capacity",
    )
    .await
    else {
        return;
    };
    let fixture = seed_design_budget_race_fixture(&db, "Concurrent renewal race").await;
    let claim_at = fixture.base + Duration::seconds(10);
    let (command, command_id) = claim_design_command_for_race(&fixture, claim_at).await;
    let lease_id = command["lease_id"].as_str().expect("lease id").to_owned();
    let lease_token = command["lease_token"].clone();
    let original_expiry = claim_at + Duration::seconds(120);
    sqlx::query("UPDATE worker_commands SET lease_expires_at = $2 WHERE id = $1")
        .bind(command_id)
        .bind(original_expiry)
        .execute(&fixture.app.pool)
        .await
        .expect("set original lease expiry");
    set_active_design_reservation_expiry(&fixture.app, fixture.job, original_expiry).await;
    let renew_at = claim_at + Duration::seconds(60);
    fixture.clock.set(renew_at);
    let competing_task =
        insert_ready_audit_task(&fixture.app.pool, fixture.project, "renewal race").await;
    let competing_at = original_expiry + Duration::seconds(9);

    let mut competing_tx = fixture.app.pool.begin().await.expect("competing tx");
    let competing_outcome = ensure_run_admission_reservation_in_tx(
        &mut competing_tx,
        fixture.project,
        competing_task,
        competing_at,
    )
    .await
    .expect("competing admission");
    assert_eq!(competing_outcome, BudgetGateDecision::Allow);

    let pool = fixture.app.pool.clone();
    let renewal_body = json!({
        "worker_id": fixture.worker_id.to_string(),
        "lease_token": lease_token,
        "extend_ms": 120_000
    });
    let heartbeat_url = format!("/api/v1/worker/leases/{lease_id}/heartbeat");
    let (renewal, ()) = tokio::join!(
        send_json(
            &fixture.app,
            Method::POST,
            &heartbeat_url,
            worker_headers(&fixture.token),
            Some(&renewal_body),
        ),
        async move {
            wait_for_lock_wait(
                &pool,
                "budget_reservations",
                Some(false),
                "design renewal racing expiry",
            )
            .await;
            competing_tx
                .commit()
                .await
                .expect("commit competing admission");
        }
    );
    assert_eq!(
        renewal.status,
        StatusCode::CONFLICT,
        "renewal must lose once the competing admission released the expired reservation: {}",
        renewal.text
    );
    assert_eq!(renewal.body["error"]["code"], json!("lease_lost"));
    let lease_after: OffsetDateTime =
        sqlx::query_scalar("SELECT lease_expires_at FROM worker_commands WHERE id = $1")
            .bind(command_id)
            .fetch_one(&fixture.app.pool)
            .await
            .expect("lease after rejected renewal");
    assert_eq!(
        lease_after, original_expiry,
        "rejected renewal must not extend the lease"
    );
    let design_reservation: (String, Option<String>) = sqlx::query_as(
        "SELECT status, released_reason FROM budget_reservations \
         WHERE design_generation_job_id = $1 ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(fixture.job)
    .fetch_one(&fixture.app.pool)
    .await
    .expect("released design reservation");
    assert_eq!(
        design_reservation,
        ("released".to_owned(), Some("expired".to_owned()))
    );
    let active = assert_single_active_capacity(&fixture.app.pool, fixture.project, 60).await;
    assert_eq!(active.0, "run");
    assert_eq!(active.2, Some(competing_task));
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn design_renewal_winning_expiry_race_keeps_active_reservation_covering_lease() {
    let Some(db) = migrated_test_db_or_skip(
        "design_renewal_winning_expiry_race_keeps_active_reservation_covering_lease",
    )
    .await
    else {
        return;
    };
    let fixture = seed_design_budget_race_fixture(&db, "Renewal wins race").await;
    let claim_at = fixture.base + Duration::seconds(10);
    let (command, command_id) = claim_design_command_for_race(&fixture, claim_at).await;
    let lease_id = command["lease_id"].as_str().expect("lease id").to_owned();
    let lease_token = command["lease_token"].clone();
    let original_expiry = claim_at + Duration::seconds(120);
    sqlx::query("UPDATE worker_commands SET lease_expires_at = $2 WHERE id = $1")
        .bind(command_id)
        .bind(original_expiry)
        .execute(&fixture.app.pool)
        .await
        .expect("set original lease expiry");
    set_active_design_reservation_expiry(&fixture.app, fixture.job, original_expiry).await;
    let renew_at = claim_at + Duration::seconds(60);
    fixture.clock.set(renew_at);
    let competing_task =
        insert_ready_audit_task(&fixture.app.pool, fixture.project, "renewal wins").await;
    let competing_at = original_expiry + Duration::seconds(9);
    let pause_key = install_reservation_expiry_pause_trigger(&fixture.app.pool)
        .await
        .expect("install expiry pause trigger");
    let mut pause_conn = acquire_advisory_lock(&fixture.app.pool, pause_key)
        .await
        .expect("hold expiry pause lock");
    let start = Arc::new(Notify::new());
    let start_competing = Arc::clone(&start);
    let competing_pool = fixture.app.pool.clone();
    let wait_pool = fixture.app.pool.clone();
    let project = fixture.project;
    let renewal_body = json!({
        "worker_id": fixture.worker_id.to_string(),
        "lease_token": lease_token,
        "extend_ms": 120_000
    });
    let heartbeat_url = format!("/api/v1/worker/leases/{lease_id}/heartbeat");
    let (renewal, competing_outcome, ()) = tokio::join!(
        send_json(
            &fixture.app,
            Method::POST,
            &heartbeat_url,
            worker_headers(&fixture.token),
            Some(&renewal_body),
        ),
        async move {
            start_competing.notified().await;
            let mut tx = competing_pool.begin().await.expect("competing tx");
            let outcome = ensure_run_admission_reservation_in_tx(
                &mut tx,
                project,
                competing_task,
                competing_at,
            )
            .await
            .expect("competing admission");
            tx.commit().await.expect("commit competing admission");
            outcome
        },
        async {
            wait_for_lock_wait(
                &wait_pool,
                "budget_reservations",
                Some(true),
                "paused design renewal extension",
            )
            .await;
            start.notify_one();
            wait_for_lock_wait(
                &wait_pool,
                "budget_reservations",
                Some(false),
                "competing admission waiting on renewed design reservation",
            )
            .await;
            release_advisory_lock(&mut pause_conn, pause_key)
                .await
                .expect("release expiry pause");
        }
    );
    drop(pause_conn);
    assert_eq!(renewal.status, StatusCode::OK, "{}", renewal.text);
    let renewed_lease_expiry: OffsetDateTime =
        sqlx::query_scalar("SELECT lease_expires_at FROM worker_commands WHERE id = $1")
            .bind(command_id)
            .fetch_one(&fixture.app.pool)
            .await
            .expect("renewed lease expiry");
    assert_eq!(renewed_lease_expiry, renew_at + Duration::seconds(120));
    let reservation: (String, Option<OffsetDateTime>) = sqlx::query_as(
        "SELECT status, expires_at FROM budget_reservations WHERE design_generation_job_id = $1",
    )
    .bind(fixture.job)
    .fetch_one(&fixture.app.pool)
    .await
    .expect("active design reservation covering renewed lease");
    assert_eq!(reservation.0, "active");
    assert_eq!(
        reservation.1,
        Some(renewed_lease_expiry),
        "successful renewal must retain an active reservation covering the renewed lease"
    );
    assert_eq!(competing_outcome, BudgetGateDecision::Wait);
    let competing_reservations: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM budget_reservations WHERE task_id = $1 AND status = 'active'",
    )
    .bind(competing_task)
    .fetch_one(&fixture.app.pool)
    .await
    .expect("competing reservations");
    assert_eq!(competing_reservations, 0);
    let active = assert_single_active_capacity(&fixture.app.pool, fixture.project, 60).await;
    assert_eq!(active.0, "design");
    assert_eq!(active.1, Some(fixture.job));
    assert_eq!(active.3, Some(renewed_lease_expiry));
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn design_reservation_renewal_does_not_extend_expired_row() {
    let Some(db) =
        migrated_test_db_or_skip("design_reservation_renewal_does_not_extend_expired_row").await
    else {
        return;
    };
    let fixture = seed_design_budget_race_fixture(&db, "Expired extension guard").await;
    let claim_at = fixture.base + Duration::seconds(10);
    let (_command, command_id) = claim_design_command_for_race(&fixture, claim_at).await;
    let expired_at = claim_at + Duration::seconds(20);
    let renewed_lease_expiry = claim_at + Duration::seconds(120);
    set_active_design_reservation_expiry(&fixture.app, fixture.job, expired_at).await;
    let mut tx = fixture.app.pool.begin().await.expect("tx");
    let updated = extend_design_generation_reservation_for_lease_in_tx(
        &mut tx,
        fixture.project,
        fixture.job,
        command_id,
        renewed_lease_expiry,
        claim_at + Duration::seconds(60),
    )
    .await
    .expect("expired design reservation extension");
    tx.commit().await.expect("commit");
    assert_eq!(
        updated, 0,
        "renewal must not extend an expired design reservation row"
    );
    let reservation: (String, Option<OffsetDateTime>) = sqlx::query_as(
        "SELECT status, expires_at FROM budget_reservations WHERE design_generation_job_id = $1",
    )
    .bind(fixture.job)
    .fetch_one(&fixture.app.pool)
    .await
    .expect("design reservation after rejected extension");
    assert_eq!(reservation, ("active".to_owned(), Some(expired_at)));
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn design_claim_releases_expired_rows_in_mixed_expiry_set_without_extending_them() {
    let Some(db) = migrated_test_db_or_skip(
        "design_claim_releases_expired_rows_in_mixed_expiry_set_without_extending_them",
    )
    .await
    else {
        return;
    };
    let fixture = seed_design_budget_race_fixture(&db, "Mixed expiry design claim").await;
    let claim_at = fixture.base + Duration::seconds(10);
    let expired_at = claim_at - Duration::seconds(5);
    let live_reservation: Uuid = sqlx::query_scalar(
        "SELECT id FROM budget_reservations \
         WHERE design_generation_job_id = $1 AND status = 'active'",
    )
    .bind(fixture.job)
    .fetch_one(&fixture.app.pool)
    .await
    .expect("live design reservation");
    let expired_reservation = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO budget_reservations \
         (id, project_id, design_generation_job_id, reservation_key, phase, expires_at) \
         VALUES ($1, $2, $3, $4, 'design', $5)",
    )
    .bind(expired_reservation)
    .bind(fixture.project)
    .bind(fixture.job)
    .bind(format!("mixed-expiry-design:{}", Uuid::now_v7()))
    .bind(expired_at)
    .execute(&fixture.app.pool)
    .await
    .expect("insert expired active design reservation");
    let (_command, command_id) = claim_design_command_for_race(&fixture, claim_at).await;
    let lease_expires_at: OffsetDateTime =
        sqlx::query_scalar("SELECT lease_expires_at FROM worker_commands WHERE id = $1")
            .bind(command_id)
            .fetch_one(&fixture.app.pool)
            .await
            .expect("lease expiry");
    let live_row: (String, Option<OffsetDateTime>) =
        sqlx::query_as("SELECT status, expires_at FROM budget_reservations WHERE id = $1")
            .bind(live_reservation)
            .fetch_one(&fixture.app.pool)
            .await
            .expect("live design reservation row");
    assert_eq!(live_row.0, "active");
    assert!(
        live_row.1.is_some_and(|expiry| expiry >= lease_expires_at),
        "live reservation must cover the claimed lease: {:?}",
        live_row.1
    );
    let expired_row: (String, Option<String>, Option<OffsetDateTime>) = sqlx::query_as(
        "SELECT status, released_reason, expires_at FROM budget_reservations WHERE id = $1",
    )
    .bind(expired_reservation)
    .fetch_one(&fixture.app.pool)
    .await
    .expect("expired mixed design reservation row");
    assert_eq!(
        expired_row,
        (
            "released".to_owned(),
            Some("expired".to_owned()),
            Some(expired_at)
        ),
        "design claim must release expired mixed-expiry rows and never extend them"
    );
    let active_ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM budget_reservations \
         WHERE design_generation_job_id = $1 AND status = 'active'",
    )
    .bind(fixture.job)
    .fetch_all(&fixture.app.pool)
    .await
    .expect("active design reservation ids");
    assert_eq!(active_ids, vec![live_reservation]);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn design_renewal_releases_and_never_extends_expired_rows_in_mixed_expiry_set() {
    let Some(db) = migrated_test_db_or_skip(
        "design_renewal_releases_and_never_extends_expired_rows_in_mixed_expiry_set",
    )
    .await
    else {
        return;
    };
    let fixture = seed_design_budget_race_fixture(&db, "Mixed expiry design renewal").await;
    let claim_at = fixture.base + Duration::seconds(10);
    let (command, command_id) = claim_design_command_for_race(&fixture, claim_at).await;
    let lease_id = command["lease_id"].as_str().expect("lease id").to_owned();
    let lease_token = command["lease_token"].clone();
    let original_expiry = claim_at + Duration::seconds(120);
    sqlx::query("UPDATE worker_commands SET lease_expires_at = $2 WHERE id = $1")
        .bind(command_id)
        .bind(original_expiry)
        .execute(&fixture.app.pool)
        .await
        .expect("set original lease expiry");
    set_active_design_reservation_expiry(&fixture.app, fixture.job, original_expiry).await;
    let live_reservation: Uuid = sqlx::query_scalar(
        "SELECT id FROM budget_reservations \
         WHERE design_generation_job_id = $1 AND status = 'active'",
    )
    .bind(fixture.job)
    .fetch_one(&fixture.app.pool)
    .await
    .expect("live design reservation");
    let renew_at = claim_at + Duration::seconds(60);
    let expired_at = renew_at - Duration::seconds(10);
    let expired_reservation = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO budget_reservations \
         (id, project_id, design_generation_job_id, reservation_key, phase, expires_at) \
         VALUES ($1, $2, $3, $4, 'design', $5)",
    )
    .bind(expired_reservation)
    .bind(fixture.project)
    .bind(fixture.job)
    .bind(format!("mixed-expiry-design-renewal:{}", Uuid::now_v7()))
    .bind(expired_at)
    .execute(&fixture.app.pool)
    .await
    .expect("insert expired active design reservation");

    fixture.clock.set(renew_at);
    let heartbeat_url = format!("/api/v1/worker/leases/{lease_id}/heartbeat");
    let renewal = send_json(
        &fixture.app,
        Method::POST,
        &heartbeat_url,
        worker_headers(&fixture.token),
        Some(&json!({
            "worker_id": fixture.worker_id.to_string(),
            "lease_token": lease_token,
            "extend_ms": 120_000
        })),
    )
    .await;
    assert_eq!(renewal.status, StatusCode::OK, "{}", renewal.text);
    let renewed_lease_expiry = renew_at + Duration::seconds(120);
    let lease_after: OffsetDateTime =
        sqlx::query_scalar("SELECT lease_expires_at FROM worker_commands WHERE id = $1")
            .bind(command_id)
            .fetch_one(&fixture.app.pool)
            .await
            .expect("renewed lease expiry");
    assert_eq!(lease_after, renewed_lease_expiry);
    let live_row: (String, Option<OffsetDateTime>) =
        sqlx::query_as("SELECT status, expires_at FROM budget_reservations WHERE id = $1")
            .bind(live_reservation)
            .fetch_one(&fixture.app.pool)
            .await
            .expect("live design reservation row");
    assert_eq!(live_row.0, "active");
    assert_eq!(live_row.1, Some(renewed_lease_expiry));
    let expired_row: (String, Option<String>, Option<OffsetDateTime>) = sqlx::query_as(
        "SELECT status, released_reason, expires_at FROM budget_reservations WHERE id = $1",
    )
    .bind(expired_reservation)
    .fetch_one(&fixture.app.pool)
    .await
    .expect("expired mixed design reservation row");
    assert_eq!(
        expired_row,
        (
            "released".to_owned(),
            Some("expired".to_owned()),
            Some(expired_at)
        ),
        "design renewal must not extend or reactivate an expired row in a mixed-expiry set"
    );
    let active_ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM budget_reservations \
         WHERE design_generation_job_id = $1 AND status = 'active'",
    )
    .bind(fixture.job)
    .fetch_all(&fixture.app.pool)
    .await
    .expect("active design reservation ids");
    assert_eq!(active_ids, vec![live_reservation]);
    db.cleanup().await.expect("cleanup");
}

async fn set_active_design_reservation_expiry(
    app: &TestApp,
    job: Uuid,
    expires_at: OffsetDateTime,
) {
    let updated = sqlx::query(
        "UPDATE budget_reservations SET expires_at = $2 \
         WHERE design_generation_job_id = $1 AND status = 'active'",
    )
    .bind(job)
    .bind(expires_at)
    .execute(&app.pool)
    .await
    .expect("shorten design reservation expiry");
    assert_eq!(updated.rows_affected(), 1);
}

async fn assert_competing_run_admission_waits(
    app: &TestApp,
    project: Uuid,
    now: OffsetDateTime,
    label: &str,
) {
    let task = Uuid::now_v7();
    sqlx::query("INSERT INTO tasks (id, project_id, title, status) VALUES ($1, $2, $3, 'ready')")
        .bind(task)
        .bind(project)
        .bind(format!("Competing budget task {label}"))
        .execute(&app.pool)
        .await
        .expect("competing task");
    let mut tx = app.pool.begin().await.expect("tx");
    let blocked = ensure_run_admission_reservation_in_tx(&mut tx, project, task, now)
        .await
        .expect("competing run admission");
    tx.commit().await.expect("commit competing wait");
    assert_eq!(
        blocked,
        BudgetGateDecision::Wait,
        "{label}: competing admission must wait while the design reservation is active"
    );
    let active_run_reservations: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM budget_reservations \
         WHERE task_id = $1 AND phase = 'run' AND status = 'active'",
    )
    .bind(task)
    .fetch_one(&app.pool)
    .await
    .expect("active run reservations");
    assert_eq!(active_run_reservations, 0);
}

async fn complete_design_generation_once_and_assert(
    app: &TestApp,
    token: &str,
    worker_id: Uuid,
    command: &Value,
    job: Uuid,
    usage: (i64, i64, i64),
) {
    let uploads = upload_variant_previews(app, token, command).await;
    let isolated_ref = format!("atrium/task-design-{job}");
    let isolated_commit = "1234567890abcdef1234567890abcdef12345678";
    let source_commit = "abcdef1234567890abcdef1234567890abcdef12";
    let mut result = manifest_result(
        command,
        &uploads,
        source_commit,
        &isolated_ref,
        isolated_commit,
    );
    result["generation_metadata"]["ai_usage"] = json!({
        "design_generation": {
            "input_tokens": usage.1,
            "output_tokens": usage.2,
            "cost_micros": usage.0,
            "cost_known": true,
            "tokens_known": true
        }
    });
    let usage_wire = json!({
        "input_tokens": usage.1,
        "output_tokens": usage.2,
        "cost_micros": usage.0
    });
    let first = submit_design_result(
        app,
        token,
        worker_id,
        command,
        "succeeded",
        Some(result.clone()),
        None,
        Some(usage_wire.clone()),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let replay = submit_design_result(
        app,
        token,
        worker_id,
        command,
        "succeeded",
        Some(result),
        None,
        Some(usage_wire),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(
        replay.header("x-atrium-idempotent-replay"),
        Some("true"),
        "{}",
        replay.text
    );
}

async fn assert_design_settlement_exactly_once(
    app: &TestApp,
    project: Uuid,
    job: Uuid,
    expected: (i64, i64, i64),
) {
    let rows: Vec<(i64, i64, i64, bool, bool)> = sqlx::query_as(
        "SELECT cost_micros, tokens_in, tokens_out, cost_known, tokens_known \
         FROM spend_ledger WHERE design_generation_job_id = $1 ORDER BY idempotency_key ASC",
    )
    .bind(job)
    .fetch_all(&app.pool)
    .await
    .expect("design ledger rows");
    assert_eq!(
        rows,
        vec![(expected.0, expected.1, expected.2, true, true)],
        "design actual usage must be recorded exactly once"
    );
    assert_eq!(design_budget_events(app, project).await, (1, 1));
}

#[tokio::test]
async fn design_claim_immediately_before_reservation_expiry_extends_capacity_and_settles_once() {
    let Some(db) = migrated_test_db_or_skip(
        "design_claim_immediately_before_reservation_expiry_extends_capacity_and_settles_once",
    )
    .await
    else {
        return;
    };
    let base =
        OffsetDateTime::from_unix_timestamp(OffsetDateTime::now_utc().unix_timestamp() - 300)
            .expect("whole-second test base");
    let clock = Arc::new(ManualClock::new(base));
    let app = TestApp::with_clock(&db, 1024 * 1024, clock.clone());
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
    configure_priced_design_budget(&app.pool, project).await;
    let (token, worker_id) = register_generation_worker_token(&app, manager, project).await;
    let created = create_study(
        &app,
        &member_session,
        project,
        "Claim before expiry",
        Some("Reservation must cover the claimed lease."),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let study = Uuid::parse_str(created.body["id"].as_str().expect("study")).expect("uuid");
    let job: Uuid = sqlx::query_scalar("SELECT id FROM design_generation_jobs WHERE study_id = $1")
        .bind(study)
        .fetch_one(&app.pool)
        .await
        .expect("job");
    tick_at(&app, base).await;
    let claim_at = base + Duration::seconds(10);
    let near_expiry = claim_at + Duration::milliseconds(1);
    set_active_design_reservation_expiry(&app, job, near_expiry).await;
    sqlx::query("UPDATE workers SET last_heartbeat_at = $2 WHERE id = $1")
        .bind(worker_id)
        .bind(claim_at)
        .execute(&app.pool)
        .await
        .expect("worker heartbeat");
    clock.set(claim_at);
    let (status, body, text) = claim_generation(&app, &token, worker_id).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let command = body["command"].clone();
    let command_id =
        Uuid::parse_str(command["command_id"].as_str().expect("command id")).expect("uuid");
    let lease_expires_at: OffsetDateTime =
        sqlx::query_scalar("SELECT lease_expires_at FROM worker_commands WHERE id = $1")
            .bind(command_id)
            .fetch_one(&app.pool)
            .await
            .expect("lease expiry");
    let reservation: (String, Option<OffsetDateTime>) = sqlx::query_as(
        "SELECT status, expires_at FROM budget_reservations WHERE design_generation_job_id = $1",
    )
    .bind(job)
    .fetch_one(&app.pool)
    .await
    .expect("design reservation after claim");
    assert_eq!(reservation.0, "active");
    assert_eq!(
        reservation.1,
        Some(lease_expires_at),
        "claim immediately before expiry must extend the reservation over the claimed lease"
    );

    // Past the original (1 ms) expiry but inside the extended lease the competing admission must
    // still observe the conserved reservation and wait.
    let competing_at = claim_at + Duration::seconds(2);
    assert_competing_run_admission_waits(&app, project, competing_at, "claim-before-expiry").await;
    let still_active: (String, Option<OffsetDateTime>) = sqlx::query_as(
        "SELECT status, expires_at FROM budget_reservations WHERE design_generation_job_id = $1",
    )
    .bind(job)
    .fetch_one(&app.pool)
    .await
    .expect("reservation after competing admission");
    assert_eq!(still_active.0, "active");
    assert_eq!(still_active.1, Some(lease_expires_at));

    clock.set(claim_at + Duration::seconds(5));
    complete_design_generation_once_and_assert(
        &app,
        &token,
        worker_id,
        &command,
        job,
        (20, 30, 10),
    )
    .await;
    assert_design_settlement_exactly_once(&app, project, job, (20, 30, 10)).await;
    let reservation_after: (String, Option<String>) = sqlx::query_as(
        "SELECT status, released_reason FROM budget_reservations WHERE design_generation_job_id = $1",
    )
    .bind(job)
    .fetch_one(&app.pool)
    .await
    .expect("consumed reservation");
    assert_eq!(
        reservation_after,
        ("consumed".to_owned(), Some("completed".to_owned()))
    );
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn design_lease_renewal_extends_reservation_across_original_expiry_and_blocks_competitor() {
    let Some(db) = migrated_test_db_or_skip(
        "design_lease_renewal_extends_reservation_across_original_expiry_and_blocks_competitor",
    )
    .await
    else {
        return;
    };
    let base =
        OffsetDateTime::from_unix_timestamp(OffsetDateTime::now_utc().unix_timestamp() - 300)
            .expect("whole-second test base");
    let clock = Arc::new(ManualClock::new(base));
    let app = TestApp::with_clock(&db, 1024 * 1024, clock.clone());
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
    configure_priced_design_budget(&app.pool, project).await;
    let (token, worker_id) = register_generation_worker_token(&app, manager, project).await;
    let created = create_study(
        &app,
        &member_session,
        project,
        "Renewal across expiry",
        Some("Lease renewal must keep the design reservation active."),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let study = Uuid::parse_str(created.body["id"].as_str().expect("study")).expect("uuid");
    let job: Uuid = sqlx::query_scalar("SELECT id FROM design_generation_jobs WHERE study_id = $1")
        .bind(study)
        .fetch_one(&app.pool)
        .await
        .expect("job");
    tick_at(&app, base).await;
    let claim_at = base + Duration::seconds(1);
    sqlx::query("UPDATE workers SET last_heartbeat_at = $2 WHERE id = $1")
        .bind(worker_id)
        .bind(claim_at)
        .execute(&app.pool)
        .await
        .expect("worker heartbeat");
    clock.set(claim_at);
    let (status, body, text) = claim_generation(&app, &token, worker_id).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let command = body["command"].clone();
    let command_id =
        Uuid::parse_str(command["command_id"].as_str().expect("command id")).expect("uuid");
    let lease_id = command["lease_id"].as_str().expect("lease id");
    let original_expiry = claim_at + Duration::seconds(120);
    sqlx::query("UPDATE worker_commands SET lease_expires_at = $2 WHERE id = $1")
        .bind(command_id)
        .bind(original_expiry)
        .execute(&app.pool)
        .await
        .expect("set original lease expiry");
    set_active_design_reservation_expiry(&app, job, original_expiry).await;

    let renew_at = claim_at + Duration::seconds(60);
    clock.set(renew_at);
    let renewal = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/leases/{lease_id}/heartbeat"),
        worker_headers(&token),
        Some(&json!({
            "worker_id": worker_id.to_string(),
            "lease_token": command["lease_token"],
            "extend_ms": 120_000
        })),
    )
    .await;
    assert_eq!(renewal.status, StatusCode::OK, "{}", renewal.text);
    let renewed_lease_expiry: OffsetDateTime =
        sqlx::query_scalar("SELECT lease_expires_at FROM worker_commands WHERE id = $1")
            .bind(command_id)
            .fetch_one(&app.pool)
            .await
            .expect("renewed lease expiry");
    assert_eq!(
        renewed_lease_expiry,
        renew_at + Duration::seconds(120),
        "renewal extends the lease across the original expiry without stacking unused TTL"
    );
    let reservation_after_renewal: (String, Option<OffsetDateTime>) = sqlx::query_as(
        "SELECT status, expires_at FROM budget_reservations WHERE design_generation_job_id = $1",
    )
    .bind(job)
    .fetch_one(&app.pool)
    .await
    .expect("renewed reservation");
    assert_eq!(reservation_after_renewal.0, "active");
    assert_eq!(
        reservation_after_renewal.1,
        Some(renewed_lease_expiry),
        "renewal must extend the design budget reservation to the renewed lease expiry"
    );

    // After the original expiry but inside the renewed lease/reservation, competing admission must
    // wait; without reservation extension the expired 60 micro reservation would free 120 capacity.
    let competing_at = original_expiry + Duration::seconds(9);
    assert_competing_run_admission_waits(&app, project, competing_at, "renewed-design").await;
    let reservation_after_competing: (String, Option<OffsetDateTime>) = sqlx::query_as(
        "SELECT status, expires_at FROM budget_reservations WHERE design_generation_job_id = $1",
    )
    .bind(job)
    .fetch_one(&app.pool)
    .await
    .expect("reservation after competing admission");
    assert_eq!(reservation_after_competing.0, "active");
    assert_eq!(reservation_after_competing.1, Some(renewed_lease_expiry));

    clock.set(original_expiry + Duration::seconds(10));
    complete_design_generation_once_and_assert(
        &app,
        &token,
        worker_id,
        &command,
        job,
        (20, 30, 10),
    )
    .await;
    assert_design_settlement_exactly_once(&app, project, job, (20, 30, 10)).await;
    let reservation_after: (String, Option<String>) = sqlx::query_as(
        "SELECT status, released_reason FROM budget_reservations WHERE design_generation_job_id = $1",
    )
    .bind(job)
    .fetch_one(&app.pool)
    .await
    .expect("consumed reservation");
    assert_eq!(
        reservation_after,
        ("consumed".to_owned(), Some("completed".to_owned()))
    );
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn two_consecutive_pre_claim_reservation_expirations_redispatch_and_settle_once() {
    let Some(db) = migrated_test_db_or_skip(
        "two_consecutive_pre_claim_reservation_expirations_redispatch_and_settle_once",
    )
    .await
    else {
        return;
    };
    let base =
        OffsetDateTime::from_unix_timestamp(OffsetDateTime::now_utc().unix_timestamp() - 300)
            .expect("whole-second test base");
    let clock = Arc::new(ManualClock::new(base));
    let app = TestApp::with_clock(&db, 1024 * 1024, clock.clone());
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
    configure_priced_design_budget(&app.pool, project).await;
    let (token, worker_id) = register_generation_worker_token(&app, manager, project).await;
    let created = create_study(
        &app,
        &member_session,
        project,
        "Two pre-claim expirations",
        Some("Expire two dispatched reservations before claim, then succeed."),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let study = Uuid::parse_str(created.body["id"].as_str().expect("study")).expect("uuid");
    let job: Uuid = sqlx::query_scalar("SELECT id FROM design_generation_jobs WHERE study_id = $1")
        .bind(study)
        .fetch_one(&app.pool)
        .await
        .expect("job");

    let mut cancelled_commands = Vec::new();
    for index in 1..=2 {
        let dispatch_at = base + Duration::seconds(i64::from(index) * 10);
        tick_at(&app, dispatch_at).await;
        let command_id: Uuid = sqlx::query_scalar(
            "SELECT command_id FROM design_generation_jobs WHERE id = $1 AND state = 'queued'",
        )
        .bind(job)
        .fetch_one(&app.pool)
        .await
        .expect("dispatched command id");
        let reservation_id: Uuid = sqlx::query_scalar(
            "SELECT id FROM budget_reservations \
             WHERE design_generation_job_id = $1 AND reservation_key LIKE '%' || $2 || '%' \
               AND status = 'active'",
        )
        .bind(job)
        .bind(command_id.to_string())
        .fetch_one(&app.pool)
        .await
        .expect("active dispatch reservation");
        let expired_at = dispatch_at + Duration::seconds(1);
        set_active_design_reservation_expiry(&app, job, expired_at).await;
        let claim_at = dispatch_at + Duration::seconds(2);
        sqlx::query("UPDATE workers SET last_heartbeat_at = $2 WHERE id = $1")
            .bind(worker_id)
            .bind(claim_at)
            .execute(&app.pool)
            .await
            .expect("worker heartbeat");
        clock.set(claim_at);
        let (status, _body, text) = claim_generation(&app, &token, worker_id).await;
        assert_eq!(
            status,
            StatusCode::NO_CONTENT,
            "expired dispatch {index} must not be claimed: {text}"
        );
        let command_state: (String, String) =
            sqlx::query_as("SELECT status, idempotency_key FROM worker_commands WHERE id = $1")
                .bind(command_id)
                .fetch_one(&app.pool)
                .await
                .expect("cancelled pre-claim command");
        assert_eq!(command_state.0, "cancelled");
        assert!(
            command_state.1.contains(&command_id.to_string()),
            "cancelled command key must remain unique per command: {}",
            command_state.1
        );
        cancelled_commands.push(command_state.1);
        let reservation_state: (String, Option<String>) =
            sqlx::query_as("SELECT status, released_reason FROM budget_reservations WHERE id = $1")
                .bind(reservation_id)
                .fetch_one(&app.pool)
                .await
                .expect("released pre-claim reservation");
        assert_eq!(
            reservation_state,
            ("released".to_owned(), Some("expired".to_owned()))
        );
        let job_queued: (String, Option<Uuid>) =
            sqlx::query_as("SELECT state, command_id FROM design_generation_jobs WHERE id = $1")
                .bind(job)
                .fetch_one(&app.pool)
                .await
                .expect("queued job after pre-claim expiry");
        assert_eq!(job_queued, ("queued".to_owned(), None));
    }
    assert_ne!(
        cancelled_commands[0], cancelled_commands[1],
        "consecutive pre-claim cancellations must not collide on idempotency key"
    );

    let third_dispatch = base + Duration::seconds(31);
    tick_at(&app, third_dispatch).await;
    let success_at = base + Duration::seconds(32);
    sqlx::query("UPDATE workers SET last_heartbeat_at = $2 WHERE id = $1")
        .bind(worker_id)
        .bind(success_at)
        .execute(&app.pool)
        .await
        .expect("worker heartbeat");
    clock.set(success_at);
    let (status, body, text) = claim_generation(&app, &token, worker_id).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let command = body["command"].clone();
    let third_command_id =
        Uuid::parse_str(command["command_id"].as_str().expect("command id")).expect("uuid");
    let third_reservation: (String, i64) = sqlx::query_as(
        "SELECT status, cost_micros FROM budget_reservations \
         WHERE design_generation_job_id = $1 AND reservation_key LIKE '%' || $2 || '%'",
    )
    .bind(job)
    .bind(third_command_id.to_string())
    .fetch_one(&app.pool)
    .await
    .expect("third reservation");
    assert_eq!(third_reservation, ("active".to_owned(), 60));

    complete_design_generation_once_and_assert(
        &app,
        &token,
        worker_id,
        &command,
        job,
        (20, 30, 10),
    )
    .await;
    assert_design_settlement_exactly_once(&app, project, job, (20, 30, 10)).await;
    let reservation_statuses: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT status, released_reason FROM budget_reservations \
         WHERE design_generation_job_id = $1 ORDER BY created_at ASC, id ASC",
    )
    .bind(job)
    .fetch_all(&app.pool)
    .await
    .expect("all design reservations");
    assert_eq!(
        reservation_statuses,
        vec![
            ("released".to_owned(), Some("expired".to_owned())),
            ("released".to_owned(), Some("expired".to_owned())),
            ("consumed".to_owned(), Some("completed".to_owned())),
        ]
    );
    let command_statuses: Vec<String> = sqlx::query_scalar(
        "SELECT status FROM worker_commands \
         WHERE project_id = $1 AND kind = 'design.generate' ORDER BY created_at ASC, id ASC",
    )
    .bind(project)
    .fetch_all(&app.pool)
    .await
    .expect("design command statuses");
    assert_eq!(
        command_statuses,
        vec![
            "cancelled".to_owned(),
            "cancelled".to_owned(),
            "completed".to_owned()
        ]
    );
    db.cleanup().await.expect("cleanup");
}

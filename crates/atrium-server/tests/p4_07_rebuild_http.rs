//! P4-07 rebuild/recovery HTTP tests: manager+ auth/CSRF/PAT/read-only/archived, idempotency,
//! concurrent single-active job, retry cap/backoff, typed unrecoverable states, provenance/handoff
//! recovery, audit/events and immutable decisions/history with no merge side effects.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::too_many_arguments
)]

#[path = "p2_07_support/mod.rs"]
mod p207;
use p207 as p2_07_support;
#[path = "p5_02_support/mod.rs"]
mod capture;
#[path = "p4_07_support/decisions.rs"]
mod decisions;
#[path = "p4_07_support/evidence.rs"]
mod evidence;
#[path = "p4_07_support/handoff.rs"]
mod handoff;
#[path = "p4_06_support/mod.rs"]
mod p406;
#[path = "p4_07_support/mod.rs"]
mod p407;
mod support;

use atrium_contracts::design::{CreateDesignDecisionRequest, DesignDecisionKind};
use axum::http::{HeaderMap, Method, StatusCode};
use serde_json::{Value, json};
use sqlx::Row;
use time::OffsetDateTime;
use uuid::Uuid;

use p207::{TestApp, bearer_headers, create_pat, send, send_json};
use p407::{
    approve_variant_decision, assert_preview_headers, complete_rebuild_with_preview,
    design_job_count_for_study, event_types_for_project, fail_rebuild_command, fetch_preview,
    preview_job_count, preview_rebuild_row, rebuild_url, render_one_variant, send_rebuild,
    send_scan, soft_delete_artifact, with_idem, worker_command_count_for_project,
};
use support::db::migrated_test_db_or_skip;

async fn create_handoff(
    app: &TestApp,
    session: &p207::Session,
    project: Uuid,
    study_id: Uuid,
) -> Value {
    let response = send_json(
        app,
        Method::POST,
        &p406::study_child_url(project, study_id, "/decision-handoff"),
        session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response.body
}

#[tokio::test]
async fn rebuild_manual_idempotency_auth_provenance_handoff_and_immutable_history() {
    let Some(db) = migrated_test_db_or_skip(
        "rebuild_manual_idempotency_auth_provenance_handoff_and_immutable_history",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db, 4 * 1024 * 1024);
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
        manager_session,
        member_session,
        viewer_session,
        _tester_session,
    ) = p406::seed_design_project(&app).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member_session,
        project,
        b"<!doctype html><html><body><h1>Original preview</h1></body></html>",
    )
    .await;
    soft_delete_artifact(&app, rendered.preview_artifact_id).await;
    let decision_id = approve_variant_decision(
        &app,
        &member_session,
        project,
        rendered.study_id,
        rendered.variant_id,
    )
    .await;
    let handoff = create_handoff(&app, &member_session, project, rendered.study_id).await;
    assert_eq!(handoff["handoff"]["pending_rebuild"], true);
    let implementation_task_id = handoff["implementation_task"]["id"]
        .as_str()
        .expect("impl task id")
        .to_owned();
    let handoff_id = handoff["handoff"]["id"]
        .as_str()
        .expect("handoff id")
        .to_owned();

    // Snapshot immutable/history state before rebuilding.
    let decision_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM design_decisions WHERE study_id = $1")
            .bind(rendered.study_id)
            .fetch_one(&app.pool)
            .await
            .expect("decision count");
    let decision_id_check: Uuid =
        sqlx::query_scalar("SELECT id FROM design_decisions WHERE study_id = $1")
            .bind(rendered.study_id)
            .fetch_one(&app.pool)
            .await
            .expect("decision id");
    assert_eq!(decision_id_check, decision_id);
    let variant_count_before: i64 =
        sqlx::query_scalar("SELECT count(*) FROM design_variants WHERE study_id = $1")
            .bind(rendered.study_id)
            .fetch_one(&app.pool)
            .await
            .expect("variant count");
    let original_job = sqlx::query(
        "SELECT state, result_manifest::text AS manifest, artifact_refs::text AS refs \
         FROM design_render_jobs WHERE id = $1",
    )
    .bind(rendered.design_job_id)
    .fetch_one(&app.pool)
    .await
    .expect("original job");
    let original_job_state: String = original_job.get("state");
    let original_job_manifest: String = original_job.get("manifest");
    let original_job_refs: String = original_job.get("refs");
    let study_state_before: String =
        sqlx::query_scalar("SELECT state FROM design_studies WHERE id = $1")
            .bind(rendered.study_id)
            .fetch_one(&app.pool)
            .await
            .expect("study state");
    assert_eq!(study_state_before, "approved");

    // Auth matrix: unauthenticated 401, member/viewer 403, CSRF required, PAT scope/read-only.
    let unauth = send(
        &app,
        Method::POST,
        &rebuild_url(project, rendered.variant_id),
        HeaderMap::new(),
        Some(b"{}".to_vec()),
    )
    .await;
    unauth.assert_error(StatusCode::UNAUTHORIZED, "auth_required");
    send_rebuild(
        &app,
        member_session.mutation_headers(),
        project,
        rendered.variant_id,
    )
    .await
    .assert_error(StatusCode::FORBIDDEN, "forbidden");
    send_rebuild(
        &app,
        viewer_session.mutation_headers(),
        project,
        rendered.variant_id,
    )
    .await
    .assert_error(StatusCode::FORBIDDEN, "forbidden");
    send_rebuild(
        &app,
        member_session.read_headers(),
        project,
        rendered.variant_id,
    )
    .await
    .assert_error(StatusCode::FORBIDDEN, "csrf_failed");
    let manager_read_pat = create_pat(
        &app.pool,
        manager,
        &[project],
        &["design:read"],
        false,
        "p407-manager-read",
    )
    .await;
    send_rebuild(
        &app,
        bearer_headers(&manager_read_pat),
        project,
        rendered.variant_id,
    )
    .await
    .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let manager_readonly_pat = create_pat(
        &app.pool,
        manager,
        &[project],
        &["design:write"],
        true,
        "p407-manager-readonly",
    )
    .await;
    send_rebuild(
        &app,
        bearer_headers(&manager_readonly_pat),
        project,
        rendered.variant_id,
    )
    .await
    .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let wrong_project_pat = create_pat(
        &app.pool,
        manager,
        &[project_b],
        &["design:write"],
        false,
        "p407-manager-wrong-project",
    )
    .await;
    send_rebuild(
        &app,
        bearer_headers(&wrong_project_pat),
        project,
        rendered.variant_id,
    )
    .await
    .assert_error(StatusCode::NOT_FOUND, "not_found");

    let manager_write_pat = create_pat(
        &app.pool,
        manager,
        &[project],
        &["design:write"],
        false,
        "p407-manager-write",
    )
    .await;
    let headers = with_idem(bearer_headers(&manager_write_pat), "p407-rebuild-key-1");
    let created = send_json(
        &app,
        Method::POST,
        &rebuild_url(project, rendered.variant_id),
        headers.clone(),
        Some(&json!({ "reason": "handoff pending rebuild" })),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    assert_eq!(created.header("x-atrium-idempotent-replay"), None);
    assert_eq!(created.body["replayed"], false);
    let job = created.body["job"].clone();
    let rebuild_job_id = job["id"].as_str().expect("job id").to_owned();
    assert_eq!(job["state"], "queued");
    assert_eq!(job["trigger"], "manual");
    assert_eq!(job["attempt"], 1);
    assert_eq!(job["max_attempts"], 3);
    assert_eq!(job["adapter"], "static-html");
    assert_eq!(job["source_ref"], "dev");
    assert_eq!(job["variant_id"], rendered.variant_id.to_string());
    assert_eq!(job["study_id"], rendered.study_id.to_string());
    assert!(job["design_render_job_id"].is_string());
    assert!(job["command_id"].is_string());
    assert_eq!(job["idempotency_key"], "p407-rebuild-key-1");
    let original_refs = job["original_artifacts"].as_array().expect("original refs");
    assert!(original_refs.iter().any(|item| {
        item["role"] == "preview" && item["artifact_id"] == rendered.preview_artifact_id.to_string()
    }));
    assert!(
        original_refs
            .iter()
            .any(|item| item["role"] == "screenshot")
    );

    let preview_jobs_after_first = preview_job_count(&app, rendered.variant_id).await;
    let design_jobs_after_first = design_job_count_for_study(&app, rendered.study_id).await;
    let commands_after_first = worker_command_count_for_project(&app, project).await;
    assert_eq!(preview_jobs_after_first, 1);
    assert_eq!(design_jobs_after_first, 2);
    assert_eq!(commands_after_first, 2);

    // Idempotent replay of the same key/body returns the same job and creates no new work.
    let replay = send_json(
        &app,
        Method::POST,
        &rebuild_url(project, rendered.variant_id),
        headers.clone(),
        Some(&json!({ "reason": "handoff pending rebuild" })),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(replay.body["replayed"], true);
    assert_eq!(replay.body["job"]["id"], rebuild_job_id);
    assert_eq!(preview_job_count(&app, rendered.variant_id).await, 1);
    assert_eq!(design_job_count_for_study(&app, rendered.study_id).await, 2);
    assert_eq!(worker_command_count_for_project(&app, project).await, 2);

    // Same idempotency key with different body -> 409 idempotency_conflict.
    let conflict = send_json(
        &app,
        Method::POST,
        &rebuild_url(project, rendered.variant_id),
        headers,
        Some(&json!({ "reason": "different body" })),
    )
    .await;
    conflict.assert_error(StatusCode::CONFLICT, "idempotency_conflict");

    // Worker claims and succeeds the single rebuild command.
    let command = p406::claim_design_render(&app, &rendered.token, rendered.worker_id).await;
    assert_eq!(command["kind"], "design.render");
    assert_eq!(
        command["command_id"].as_str().expect("command id"),
        job["command_id"].as_str().expect("job command id")
    );
    assert_eq!(command["payload"]["adapter"], "static-html");
    assert_eq!(command["payload"]["variants"].as_array().unwrap().len(), 1);
    assert_eq!(command["payload"]["variants"][0]["id"], "desktop");
    assert_eq!(command["payload"]["source_ref"], "dev");
    let completed = complete_rebuild_with_preview(
        &app,
        &rendered.token,
        rendered.worker_id,
        &command,
        b"<!doctype html><html><body><h1>Rebuilt preview</h1></body></html>",
    )
    .await;
    assert_eq!(completed.status, StatusCode::OK, "{}", completed.text);

    // New preview serves sanitized rebuilt content and variant references update with provenance.
    let preview = fetch_preview(&app, member_session.read_headers(), rendered.variant_id).await;
    assert_eq!(preview.status, StatusCode::OK, "{}", preview.text);
    assert_preview_headers(&preview, "text/html; charset=utf-8");
    assert_eq!(preview.header("x-atrium-preview-state"), Some("available"));
    assert!(preview.text.contains("Rebuilt preview"));
    let variants = send_json(
        &app,
        Method::GET,
        &p406::study_child_url(project, rendered.study_id, "/variants"),
        member_session.read_headers(),
        None,
    )
    .await;
    let variant = variants.body["items"]
        .as_array()
        .expect("variants")
        .iter()
        .find(|item| item["id"] == rendered.variant_id.to_string())
        .expect("variant")
        .clone();
    assert_eq!(variant["state"], "approved");
    assert_eq!(variant["status"], "approved");
    let new_preview_id = Uuid::parse_str(
        variant["preview_artifact_id"]
            .as_str()
            .expect("new preview id"),
    )
    .expect("uuid");
    let new_screenshot_id = Uuid::parse_str(
        variant["screenshot_artifact_id"]
            .as_str()
            .expect("new screenshot id"),
    )
    .expect("uuid");
    assert_ne!(new_preview_id, rendered.preview_artifact_id);
    assert_ne!(new_screenshot_id, rendered.screenshot_artifact_id);
    assert_eq!(
        variant["metadata"]["rebuilt_from"]["preview_artifact_id"],
        rendered.preview_artifact_id.to_string()
    );
    assert_eq!(
        variant["metadata"]["rebuilt_from"]["screenshot_artifact_id"],
        rendered.screenshot_artifact_id.to_string()
    );
    assert_eq!(
        variant["metadata"]["rebuilt_from"]["rebuild_job_id"],
        rebuild_job_id
    );
    assert_eq!(
        variant["metadata"]["rebuild_provenance"]["content_hash_equivalent"],
        false
    );
    assert!(
        variant["metadata"]["rebuild_provenance"]["hash_matches"]
            .as_array()
            .is_some_and(|items| !items.is_empty())
    );
    assert!(
        variant["metadata"]["rebuild_provenance"]["rebuilt_from"]["original_artifacts"].is_array()
    );

    let row = preview_rebuild_row(&app, rendered.variant_id).await;
    let state: String = row.get("state");
    let equivalent: Option<bool> = row.get("content_hash_equivalent");
    let provenance: Value = row.get("provenance");
    let history: Value = row.get("attempt_history");
    assert_eq!(state, "succeeded");
    assert_eq!(equivalent, Some(false));
    assert_eq!(
        provenance["rebuilt_from"]["preview_artifact_id"],
        rendered.preview_artifact_id.to_string()
    );
    assert_eq!(provenance["content_hash_equivalent"], false);
    assert!(history.as_array().is_some_and(|items| items.len() == 1));
    assert!(
        row.get::<Option<OffsetDateTime>, _>("finished_at")
            .is_some()
    );

    // Handoff pending_rebuild clears and references new live preview/screenshot artifacts.
    let handoff_after = send_json(
        &app,
        Method::GET,
        &p406::study_child_url(project, rendered.study_id, "/decision-handoff"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        handoff_after.status,
        StatusCode::OK,
        "{}",
        handoff_after.text
    );
    assert_eq!(handoff_after.body["handoff"]["pending_rebuild"], false);
    let refs = handoff_after.body["handoff"]["references"]
        .as_array()
        .expect("refs");
    assert!(refs.iter().any(|item| {
        item["role"] == "preview" && item["artifact_id"] == new_preview_id.to_string()
    }));
    assert!(refs.iter().any(|item| {
        item["role"] == "screenshot" && item["artifact_id"] == new_screenshot_id.to_string()
    }));
    assert!(
        refs.iter()
            .all(|item| item["artifact_id"] != rendered.preview_artifact_id.to_string())
    );
    let handoff_row_check: (bool, Uuid) =
        sqlx::query_as("SELECT pending_rebuild, id FROM design_handoffs WHERE id = $1")
            .bind(Uuid::parse_str(&handoff_id).expect("handoff uuid"))
            .fetch_one(&app.pool)
            .await
            .expect("handoff row");
    assert!(!handoff_row_check.0);

    // Immutable decisions, original job/round/history and no fake variants or merge side effects.
    let decision_count_after: i64 =
        sqlx::query_scalar("SELECT count(*) FROM design_decisions WHERE study_id = $1")
            .bind(rendered.study_id)
            .fetch_one(&app.pool)
            .await
            .expect("decision count");
    assert_eq!(decision_count_after, decision_count);
    let decision_still: Uuid =
        sqlx::query_scalar("SELECT id FROM design_decisions WHERE study_id = $1")
            .bind(rendered.study_id)
            .fetch_one(&app.pool)
            .await
            .expect("decision id");
    assert_eq!(decision_still, decision_id);
    let variant_count_after: i64 =
        sqlx::query_scalar("SELECT count(*) FROM design_variants WHERE study_id = $1")
            .bind(rendered.study_id)
            .fetch_one(&app.pool)
            .await
            .expect("variant count");
    assert_eq!(variant_count_after, variant_count_before);
    let original_job_after = sqlx::query(
        "SELECT state, result_manifest::text AS manifest, artifact_refs::text AS refs \
         FROM design_render_jobs WHERE id = $1",
    )
    .bind(rendered.design_job_id)
    .fetch_one(&app.pool)
    .await
    .expect("original job after");
    assert_eq!(
        original_job_after.get::<String, _>("state"),
        original_job_state
    );
    assert_eq!(
        original_job_after.get::<String, _>("manifest"),
        original_job_manifest
    );
    assert_eq!(
        original_job_after.get::<String, _>("refs"),
        original_job_refs
    );
    let study_state_after: String =
        sqlx::query_scalar("SELECT state FROM design_studies WHERE id = $1")
            .bind(rendered.study_id)
            .fetch_one(&app.pool)
            .await
            .expect("study state");
    assert_eq!(study_state_after, "approved");
    let merge_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE project_id = $1 AND kind = 'merge_run'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("other commands");
    assert_eq!(merge_commands, 0);
    let impl_task_status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id = $1")
        .bind(Uuid::parse_str(&implementation_task_id).expect("task uuid"))
        .fetch_one(&app.pool)
        .await
        .expect("impl task");
    assert_eq!(impl_task_status, "ready");

    // Requested/succeeded events and audit records exist with no path/secret leakage.
    let events = event_types_for_project(&app, project).await;
    assert!(
        events
            .iter()
            .any(|event| event == "preview.rebuild.requested")
    );
    assert!(
        events
            .iter()
            .any(|event| event == "preview.rebuild.dispatched")
    );
    assert!(
        events
            .iter()
            .any(|event| event == "preview.rebuild.succeeded")
    );
    assert!(events.iter().all(|event| !event.contains("merge")));
    let actions = p407::audit_actions_for_project(&app, project).await;
    assert!(
        actions
            .iter()
            .any(|action| action == "preview.rebuild.requested")
    );
    assert!(
        actions
            .iter()
            .any(|action| action == "preview.rebuild.succeeded")
    );
    let event_payloads: Vec<String> =
        sqlx::query_scalar("SELECT payload::text FROM events WHERE project_id = $1")
            .bind(project)
            .fetch_all(&app.pool)
            .await
            .expect("event payloads");
    let audit_meta: Vec<String> =
        sqlx::query_scalar("SELECT metadata::text FROM audit_events WHERE project_id = $1")
            .bind(project)
            .fetch_all(&app.pool)
            .await
            .expect("audit metadata");
    let old_key = p407::artifact_storage_key(&app, rendered.preview_artifact_id).await;
    for text in event_payloads.iter().chain(audit_meta.iter()) {
        assert!(!text.contains(&old_key));
        assert!(!text.contains(p406::host_path_sentinel()));
        assert!(!text.contains(&rendered.token));
    }

    // Rebuild after recovery is idempotent when artifacts are available; stale revision conflicts.
    let repeat = send_rebuild(
        &app,
        manager_session.mutation_headers(),
        project,
        rendered.variant_id,
    )
    .await;
    assert_eq!(repeat.status, StatusCode::OK, "{}", repeat.text);
    assert_eq!(repeat.body["replayed"], true);
    assert_eq!(repeat.body["job"]["state"], "succeeded");
    assert_eq!(repeat.body["job"]["id"], rebuild_job_id);
    assert_eq!(preview_job_count(&app, rendered.variant_id).await, 1);
    let stale = send_json(
        &app,
        Method::POST,
        &rebuild_url(project, rendered.variant_id),
        manager_session.mutation_headers(),
        Some(&json!({ "expected_revision": 999_999 })),
    )
    .await;
    stale.assert_error(StatusCode::CONFLICT, "revision_conflict");

    // Archived project rejects mutations with 409 conflict.
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(project)
        .execute(&app.pool)
        .await
        .expect("archive");
    let archived = send_rebuild(
        &app,
        bearer_headers(&manager_write_pat),
        project,
        rendered.variant_id,
    )
    .await;
    archived.assert_error(StatusCode::CONFLICT, "conflict");

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn rebuild_rechecks_manager_access_after_waiting_for_the_study() {
    let Some(db) = migrated_test_db_or_skip("rebuild_manager_demotion").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member,
        project,
        b"<html><body>Keep this variant</body></html>",
    )
    .await;
    soft_delete_artifact(&app, rendered.preview_artifact_id).await;
    let mut editing = app.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM design_studies WHERE id=$1 FOR UPDATE")
        .bind(rendered.study_id)
        .fetch_one(editing.as_mut())
        .await
        .unwrap();
    let request = send_rebuild(&app, admin.mutation_headers(), project, rendered.variant_id);
    let demote = async {
        support::db::wait_for_lock_wait(
            &app.pool,
            "design_studies",
            Some(false),
            "pending rebuild",
        )
        .await;
        sqlx::query(
            "UPDATE project_memberships SET role='member' WHERE project_id=$1 AND account_id=$2",
        )
        .bind(project)
        .bind(manager)
        .execute(editing.as_mut())
        .await
        .unwrap();
        editing.commit().await.unwrap();
    };
    let (denied, ()) = tokio::join!(request, demote);
    assert_eq!(denied.status, StatusCode::FORBIDDEN);
    assert_eq!(preview_job_count(&app, rendered.variant_id).await, 0);
    assert_eq!(worker_command_count_for_project(&app, project).await, 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn rebuild_blocks_competing_generation_and_cannot_be_replayed_as_a_manual_render() {
    let Some(db) = migrated_test_db_or_skip("rebuild_study_slot").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member,
        project,
        b"<html><body>Keep this variant</body></html>",
    )
    .await;
    soft_delete_artifact(&app, rendered.preview_artifact_id).await;
    let rebuild = send_rebuild(&app, admin.mutation_headers(), project, rendered.variant_id).await;
    assert_eq!(rebuild.status, StatusCode::OK, "{}", rebuild.text);
    let study = rendered.study_id;
    let revision: i64 = sqlx::query_scalar("SELECT revision FROM design_studies WHERE id=$1")
        .bind(study)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let generate = async || {
        send_json(
            &app,
            Method::POST,
            &p406::study_child_url(project, study, "/generations"),
            member.mutation_headers(),
            Some(&json!({"expected_revision":revision})),
        )
        .await
    };
    assert_eq!(generate().await.status, StatusCode::CONFLICT);
    let manual = p406::request_render(
        &app,
        member.mutation_headers(),
        project,
        study,
        &p406::render_request(
            vec![p406::sample_variant("desktop", "Desktop 1440", 1440, 900)],
            "dev",
        ),
        Some("manual-while-rebuilding"),
    )
    .await;
    assert_eq!(manual.status, StatusCode::CONFLICT);
    let command = p406::claim_design_render(&app, &rendered.token, rendered.worker_id).await;
    assert_eq!(generate().await.status, StatusCode::CONFLICT);
    let failed = fail_rebuild_command(
        &app,
        &rendered.token,
        rendered.worker_id,
        &command,
        "sandbox_start_failed",
    )
    .await;
    assert_eq!(failed.status, StatusCode::OK, "{}", failed.text);
    let detail = send_json(
        &app,
        Method::GET,
        &p406::study_url(project, study),
        member.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.body["state"], "variants_ready");
    assert_eq!(detail.body["revision"], revision);
    assert_eq!(worker_command_count_for_project(&app, project).await, 2);
    let now_allowed = generate().await;
    assert_eq!(now_allowed.status, StatusCode::OK, "{}", now_allowed.text);
    assert_eq!(now_allowed.body["study"]["state"], "generating");
    assert_eq!(now_allowed.body["study"]["revision"], revision + 1);
    let another = send_rebuild(&app, admin.mutation_headers(), project, rendered.variant_id).await;
    assert_eq!(another.status, StatusCode::CONFLICT, "{}", another.text);
    assert_eq!(worker_command_count_for_project(&app, project).await, 2);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn rebuild_never_dispatches_a_damaged_original_or_oversized_command() {
    let Some(db) = migrated_test_db_or_skip("rebuild_corrupt_source").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
    for (index, kind) in [
        "too_large",
        "different_source",
        "unreadable",
        "manifest",
        "wrong_round",
        "wrong_request",
        "no_manifest",
        "route",
    ]
    .into_iter()
    .enumerate()
    {
        let rendered = render_one_variant(
            &app,
            manager,
            &member,
            project,
            format!("<html><body>{kind}</body></html>").as_bytes(),
        )
        .await;
        soft_delete_artifact(&app, rendered.preview_artifact_id).await;
        if kind == "wrong_round" {
            sqlx::query("UPDATE design_rounds SET round_number=3 WHERE study_id=$1")
                .bind(rendered.study_id)
                .execute(&app.pool)
                .await
                .unwrap();
            sqlx::query(
                "INSERT INTO design_rounds(id,study_id,round_number,brief_snapshot)
              VALUES(gen_random_uuid(),$1,2,'Different round')",
            )
            .bind(rendered.study_id)
            .execute(&app.pool)
            .await
            .unwrap();
        }
        let query = match kind {
            "wrong_round" => {
                "UPDATE design_render_jobs j SET round_id=(SELECT id FROM design_rounds WHERE study_id=j.study_id AND round_number=2) WHERE id=$1"
            }
            "manifest" => "UPDATE design_render_jobs SET result_manifest='{}' WHERE id=$1",
            "wrong_request" => {
                "UPDATE design_render_jobs SET request_id=gen_random_uuid() WHERE id=$1"
            }
            "no_manifest" => "UPDATE design_render_jobs SET result_manifest=NULL WHERE id=$1",
            "route" => "UPDATE design_variants SET route='/other' WHERE render_job_id=$1",
            "different_source" => "UPDATE design_render_jobs SET source_ref='other' WHERE id=$1",
            "too_large" => {
                "UPDATE design_render_jobs SET adapter_config=jsonb_build_object('options',array_fill(0,ARRAY[21800])) WHERE id=$1"
            }
            _ => "UPDATE design_render_jobs SET variants='[{}]' WHERE id=$1",
        };
        sqlx::query(sqlx::AssertSqlSafe(query))
            .bind(rendered.design_job_id)
            .execute(&app.pool)
            .await
            .unwrap();
        let rebuild =
            send_rebuild(&app, admin.mutation_headers(), project, rendered.variant_id).await;
        assert_eq!(rebuild.status, StatusCode::OK, "{kind}: {}", rebuild.text);
        assert_eq!(rebuild.body["job"]["state"], "unrecoverable", "{kind}");
        assert_eq!(rebuild.body["job"]["failure_class"], "configuration");
        assert_eq!(rebuild.body["job"]["failure_code"], "config_invalid");
        assert_eq!(rebuild.body["job"]["attempt"], 0);
        assert_eq!(
            worker_command_count_for_project(&app, project).await,
            i64::try_from(index + 1).unwrap()
        );
        assert_eq!(design_job_count_for_study(&app, rendered.study_id).await, 1);
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn rebuild_requires_its_capture_for_request_replay_and_dispatch() {
    let Some(db) = migrated_test_db_or_skip("rebuild_capture_required").await else {
        return;
    };
    let app = capture::default_app(&db);
    let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member,
        project,
        b"<html><body>Screenshot</body></html>",
    )
    .await;
    soft_delete_artifact(&app, rendered.preview_artifact_id).await;
    let upload = capture::upload_capture(
        &app,
        project,
        &admin.mutation_headers(),
        &capture::screenshot_metadata(320, 200, vec![]),
        Some(&capture::png_bytes(320, 200, 0)),
        None,
        None,
        "required.png",
        Some("image/png"),
    )
    .await;
    let source = &upload.body["capture"];
    let asset: Uuid = serde_json::from_value(source["media"]["artifact_id"].clone()).unwrap();
    sqlx::query("UPDATE design_studies SET source_capture_id=$2,source_round_id=$3 WHERE id=$1")
        .bind(rendered.study_id)
        .bind(serde_json::from_value::<Uuid>(source["id"].clone()).unwrap())
        .bind(serde_json::from_value::<Uuid>(source["round_id"].clone()).unwrap())
        .execute(&app.pool)
        .await
        .unwrap();
    let post = async |headers| {
        send_rebuild(
            &app,
            with_idem(headers, "screenshot-rebuild"),
            project,
            rendered.variant_id,
        )
        .await
    };
    let pat = create_pat(
        &app.pool,
        manager,
        &[project],
        &["design:write", "design:read", "artifact:read"],
        false,
        "missing-capture",
    )
    .await;
    post(bearer_headers(&pat))
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let first = post(admin.mutation_headers()).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    soft_delete_artifact(&app, asset).await;
    post(admin.mutation_headers())
        .await
        .assert_error(StatusCode::NOT_FOUND, "not_found");
    let decision = send_json(
        &app,
        Method::POST,
        &p406::study_child_url(project, rendered.study_id, "/decisions"),
        member.mutation_headers(),
        Some(&json!({"decision":"approve_variant","variant_id":rendered.variant_id})),
    )
    .await;
    decision.assert_error(StatusCode::NOT_FOUND, "not_found");
    assert_eq!(capture::count_rows(&app.pool, "design_handoffs").await, 0);
    send_rebuild(&app, admin.mutation_headers(), project, rendered.variant_id)
        .await
        .assert_error(StatusCode::NOT_FOUND, "not_found");
    let claim=send_json(&app,Method::POST,"/api/v1/worker/claim",p406::worker_headers(&rendered.token),
        Some(&json!({"worker_id":rendered.worker_id,"available_slots":1,"supported_kinds":["design.render"],"wait_ms":0}))).await;
    assert_eq!(claim.status, StatusCode::NO_CONTENT);
    let closed:bool=sqlx::query_scalar("SELECT r.state='unrecoverable' AND r.failure_code='capture_unavailable'
            AND r.failure_class='configuration' AND NOT r.retryable AND j.task_attempts=0 AND j.infrastructure_attempts=0
            AND s.state='variants_ready' AND c.status='cancelled' AND c.worker_id IS NULL
            FROM preview_rebuild_jobs r JOIN design_studies s ON s.id=r.study_id
            JOIN design_render_jobs j ON j.id=r.design_render_job_id JOIN worker_commands c ON c.id=r.command_id")
        .fetch_one(&app.pool).await.unwrap();
    assert!(closed);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn rebuild_rejects_an_obsolete_or_unapproved_brief_before_dispatch() {
    let Some(db) = migrated_test_db_or_skip("rebuild_stale_brief").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
    for mutation in [
        "UPDATE design_studies SET brief='Later brief' WHERE id=$1",
        "UPDATE design_studies SET brief_approved_at=NULL,brief_approved_by=NULL WHERE id=$1",
        "UPDATE design_rounds SET state='rendering' WHERE study_id=$1",
    ] {
        let rendered = render_one_variant(
            &app,
            manager,
            &member,
            project,
            b"<html><body>Prior brief</body></html>",
        )
        .await;
        sqlx::query(sqlx::AssertSqlSafe(mutation))
            .bind(rendered.study_id)
            .execute(&app.pool)
            .await
            .unwrap();
        let response =
            send_rebuild(&app, admin.mutation_headers(), project, rendered.variant_id).await;
        assert_eq!(
            response.status,
            StatusCode::CONFLICT,
            "{mutation}: {}",
            response.text
        );
        assert_eq!(preview_job_count(&app, rendered.variant_id).await, 0);
        assert_eq!(design_job_count_for_study(&app, rendered.study_id).await, 1);
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn rebuild_rechecks_round_and_brief_before_claim_and_before_replacing_a_variant() {
    let Some(db) = migrated_test_db_or_skip("rebuild_obsolete_result").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
    for after_claim in [false, true] {
        let rendered = render_one_variant(
            &app,
            manager,
            &member,
            project,
            b"<html><body>Prior</body></html>",
        )
        .await;
        let response =
            send_rebuild(&app, admin.mutation_headers(), project, rendered.variant_id).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        let command = if after_claim {
            Some(p406::claim_design_render(&app, &rendered.token, rendered.worker_id).await)
        } else {
            None
        };
        sqlx::query("UPDATE design_rounds SET brief_snapshot='Earlier brief' WHERE study_id=$1")
            .bind(rendered.study_id)
            .execute(&app.pool)
            .await
            .unwrap();
        if let Some(command) = command {
            let result = complete_rebuild_with_preview(
                &app,
                &rendered.token,
                rendered.worker_id,
                &command,
                b"<html><body>Obsolete</body></html>",
            )
            .await;
            assert_eq!(result.status, StatusCode::OK, "{}", result.text);
        } else {
            let claim=send_json(&app,Method::POST,"/api/v1/worker/claim",p406::worker_headers(&rendered.token),
                Some(&json!({"worker_id":rendered.worker_id,"available_slots":1,"supported_kinds":["design.render"],"wait_ms":0}))).await;
            assert_eq!(claim.status, StatusCode::NO_CONTENT);
        }
        let unchanged:bool=sqlx::query_scalar(
            "SELECT v.revision=1 AND v.preview_artifact_id=$2 AND b.state='cancelled'
                AND NOT b.retryable AND j.task_attempts=0 AND j.infrastructure_attempts=0 AND c.status='cancelled'
             FROM design_variants v JOIN preview_rebuild_jobs b ON b.variant_id=v.id
             JOIN design_render_jobs j ON j.id=b.design_render_job_id JOIN worker_commands c ON c.id=b.command_id
             WHERE v.id=$1")
            .bind(rendered.variant_id).bind(rendered.preview_artifact_id).fetch_one(&app.pool).await.unwrap();
        assert!(unchanged);
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn rebuild_preserves_legacy_receipts_and_refuses_a_stale_round() {
    let Some(db) = migrated_test_db_or_skip("rebuild_legacy_keys").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, owner, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member,
        project,
        b"<html><body>First round</body></html>",
    )
    .await;
    soft_delete_artifact(&app, rendered.preview_artifact_id).await;
    let post = async |headers| {
        send_rebuild(
            &app,
            with_idem(headers, "legacy-key"),
            project,
            rendered.variant_id,
        )
        .await
    };
    let initial = post(admin.mutation_headers()).await;
    assert_eq!(initial.status, StatusCode::OK, "{}", initial.text);
    let command = p406::claim_design_render(&app, &rendered.token, rendered.worker_id).await;
    let failed = fail_rebuild_command(
        &app,
        &rendered.token,
        rendered.worker_id,
        &command,
        "sandbox_start_failed",
    )
    .await;
    assert_eq!(failed.status, StatusCode::OK, "{}", failed.text);
    // Reproduce a pre-migration submission; 0093 must recover the historical
    // request hash, including its original account, on repeated upgrades.
    sqlx::query("DELETE FROM preview_rebuild_idempotency_keys")
        .execute(&app.pool)
        .await
        .unwrap();
    for _ in 0..2 {
        sqlx::raw_sql(include_str!(
            "../migrations/0093_design_action_receipts.sql"
        ))
        .execute(&app.pool)
        .await
        .unwrap();
    }
    let replay = post(admin.mutation_headers()).await;
    assert_eq!(replay.body["replayed"], true, "{}", replay.text);
    assert_eq!(replay.body["job"]["id"], initial.body["job"]["id"]);
    assert_eq!(replay.body["job"]["state"], "failed");
    post(owner.mutation_headers())
        .await
        .assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    let pat = create_pat(
        &app.pool,
        manager,
        &[project],
        &["design:write"],
        false,
        "legacy-write",
    )
    .await;
    post(bearer_headers(&pat))
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    sqlx::query(
        "INSERT INTO design_rounds(id,study_id,round_number,brief_snapshot)
              VALUES(gen_random_uuid(),$1,2,'Later round')",
    )
    .bind(rendered.study_id)
    .execute(&app.pool)
    .await
    .unwrap();
    let later = send_rebuild(
        &app,
        with_idem(admin.mutation_headers(), "later"),
        project,
        rendered.variant_id,
    )
    .await;
    assert_eq!(later.status, StatusCode::CONFLICT, "{}", later.text);
    assert_eq!(worker_command_count_for_project(&app, project).await, 2);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM preview_rebuild_idempotency_keys")
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        1
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn rebuild_replay_checks_if_match_and_keeps_each_retry_receipt() {
    let Some(db) = migrated_test_db_or_skip("rebuild_action_identity").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member,
        project,
        b"<html><body>Retry</body></html>",
    )
    .await;
    soft_delete_artifact(&app, rendered.preview_artifact_id).await;
    let revision: i64 = sqlx::query_scalar("SELECT revision FROM design_studies WHERE id=$1")
        .bind(rendered.study_id)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let post = async |key: &str, expected: i64| {
        send_rebuild(
            &app,
            with_idem(
                p406::with_if_match(admin.mutation_headers(), &expected.to_string()),
                key,
            ),
            project,
            rendered.variant_id,
        )
        .await
    };
    for (number, key) in [(1, "original"), (2, "retry")] {
        let accepted = post(key, revision).await;
        assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.text);
        assert_eq!(accepted.body["job"]["attempt"], number);
        assert_eq!(accepted.body["job"]["state"], "queued");
        let command = p406::claim_design_render(&app, &rendered.token, rendered.worker_id).await;
        p406::check_attempt_binding(&app, &rendered.token, rendered.worker_id, &command).await;
        let failed = fail_rebuild_command(
            &app,
            &rendered.token,
            rendered.worker_id,
            &command,
            "sandbox_start_failed",
        )
        .await;
        assert_eq!(failed.status, StatusCode::OK, "{}", failed.text);
        let replay = post(key, revision).await;
        assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
        assert_eq!(replay.body["replayed"], true);
        assert_eq!(replay.body["job"]["attempt"], number);
        assert_eq!(replay.body["job"]["state"], "failed");
        post(key, revision + 1)
            .await
            .assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    }
    let replay = post("original", revision).await;
    assert_eq!(replay.body["replayed"], true);
    assert_eq!(replay.body["job"]["state"], "failed");
    let pat = create_pat(
        &app.pool,
        manager,
        &[project],
        &["design:write"],
        false,
        "rebuild-write",
    )
    .await;
    let headers = with_idem(
        p406::with_if_match(bearer_headers(&pat), &revision.to_string()),
        "original",
    );
    send_rebuild(&app, headers, project, rendered.variant_id)
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    assert_eq!(worker_command_count_for_project(&app, project).await, 3);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn rebuild_with_a_displaced_command_never_exposes_or_cancels_the_other_preview() {
    check_rebuild_binding("command", RebuildStage::Claim).await;
}

#[tokio::test]
async fn rebuild_with_a_displaced_render_job_never_claims_another_study() {
    check_rebuild_binding("render", RebuildStage::Claim).await;
}

#[tokio::test]
async fn rebuild_with_a_displaced_render_command_stops_only_its_original_attempt() {
    check_rebuild_binding("render_command", RebuildStage::Claim).await;
}

#[tokio::test]
async fn rebuild_losing_both_links_cannot_be_redispatched_as_a_new_request() {
    check_rebuild_binding("missing", RebuildStage::Claim).await;
}

#[tokio::test]
async fn running_rebuild_with_lost_links_rejects_renewal_and_preserves_approval_on_expiry() {
    check_rebuild_binding("missing", RebuildStage::Expiry).await;
}

#[tokio::test]
async fn running_rebuild_with_displaced_render_settles_only_its_original_result() {
    check_rebuild_binding("render_command", RebuildStage::Result).await;
}

enum RebuildStage {
    Claim,
    Result,
    Expiry,
}

async fn check_rebuild_binding(damage: &str, stage: RebuildStage) {
    let Some(db) = migrated_test_db_or_skip("rebuild_displaced").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let original = render_one_variant(
        &app,
        manager,
        &member,
        project,
        b"<html><body>First</body></html>",
    )
    .await;
    let neighbour = render_one_variant(
        &app,
        manager,
        &member,
        project,
        b"<html><body>Second</body></html>",
    )
    .await;
    let decision = approve_variant_decision(
        &app,
        &member,
        project,
        original.study_id,
        original.variant_id,
    )
    .await;
    for (variant, key) in [(&original, "own"), (&neighbour, "other")] {
        soft_delete_artifact(&app, variant.preview_artifact_id).await;
        let response = send_rebuild(
            &app,
            with_idem(admin.mutation_headers(), key),
            project,
            variant.variant_id,
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }
    let (own, render, foreign, other_render): (Uuid, Uuid, Uuid, Uuid) = sqlx::query_as(
        "SELECT a.command_id,a.design_render_job_id,b.command_id,b.design_render_job_id
           FROM preview_rebuild_jobs a JOIN preview_rebuild_jobs b ON b.variant_id=$2
           WHERE a.variant_id=$1",
    )
    .bind(original.variant_id)
    .bind(neighbour.variant_id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    let leased = if matches!(stage, RebuildStage::Claim) {
        None
    } else {
        let command = p406::claim_design_render(&app, &original.token, original.worker_id).await;
        assert_eq!(command["command_id"], json!(own));
        Some(command)
    };
    let (update, target, displaced) = match damage {
        "command" => (
            "UPDATE preview_rebuild_jobs SET command_id=$2 WHERE variant_id=$1",
            original.variant_id,
            foreign,
        ),
        "render" => (
            "UPDATE preview_rebuild_jobs SET design_render_job_id=$2 WHERE variant_id=$1",
            original.variant_id,
            other_render,
        ),
        "missing" => (
            "UPDATE preview_rebuild_jobs SET design_render_job_id=NULL,command_id=NULL
             WHERE variant_id=$1 AND command_id<>$2",
            original.variant_id,
            foreign,
        ),
        _ => (
            "UPDATE design_render_jobs SET command_id=$2 WHERE id=$1",
            render,
            foreign,
        ),
    };
    sqlx::query(sqlx::AssertSqlSafe(update))
        .bind(target)
        .bind(displaced)
        .execute(&app.pool)
        .await
        .unwrap();
    let descriptor = send_json(
        &app,
        Method::GET,
        &p407::preview_descriptor_url(original.variant_id),
        member.read_headers(),
        None,
    )
    .await;
    let replay = send_rebuild(
        &app,
        with_idem(admin.mutation_headers(), "own"),
        project,
        original.variant_id,
    )
    .await;
    if damage == "missing" {
        // A missing renderer used to turn this join into a terminal
        // preflight failure, detaching the already queued render.
        sqlx::query("UPDATE workers SET last_heartbeat_at=now()-interval '1 day'")
            .execute(&app.pool)
            .await
            .unwrap();
    }
    let joined = send_rebuild(
        &app,
        with_idem(admin.mutation_headers(), "fresh"),
        project,
        original.variant_id,
    )
    .await;
    if damage == "missing" {
        sqlx::query("UPDATE workers SET last_heartbeat_at=now()")
            .execute(&app.pool)
            .await
            .unwrap();
        assert_eq!(joined.status, StatusCode::CONFLICT);
    }
    if let Some(command) = &leased {
        let snapshot = async || {
            sqlx::query_scalar::<_, Value>(
                "SELECT jsonb_build_array(a.state,a.design_render_job_id,a.command_id,
                        r.command_id,r.state,c.lease_expires_at,c.lease_renewed_at,c.status,
                        c.result IS NULL,b.command_id,b.design_render_job_id,b.state,d.status)
                 FROM preview_rebuild_jobs a JOIN preview_rebuild_jobs b ON b.variant_id=$2
                 JOIN design_render_jobs r ON r.id=$3 JOIN worker_commands c ON c.id=$4
                 JOIN worker_commands d ON d.id=$5 WHERE a.variant_id=$1",
            )
            .bind(original.variant_id)
            .bind(neighbour.variant_id)
            .bind(render)
            .bind(own)
            .bind(foreign)
            .fetch_one(&app.pool)
            .await
            .unwrap()
        };
        let before = snapshot().await;
        p406::assert_lease_inactive(&app, &original.token, original.worker_id, command).await;
        assert_eq!(snapshot().await, before);
        let expired = matches!(stage, RebuildStage::Expiry);
        if expired {
            let queue = atrium_server::queue::QueueService::new(app.pool.clone());
            // Expire only this lease. The worker's current heartbeat must
            // still allow it to pick up the neighbouring study.
            sqlx::query(
                "UPDATE worker_commands SET lease_expires_at=now()-interval '1 second' WHERE id=$1",
            )
            .bind(own)
            .execute(&app.pool)
            .await
            .unwrap();
            let now = OffsetDateTime::now_utc();
            for _ in 0..2 {
                let report = queue.recover_expired(now).await.unwrap();
                assert_eq!(report.workers_marked_offline, Vec::<Uuid>::new());
            }
        }
        for replayed in [false, true] {
            let failed = fail_rebuild_command(
                &app,
                &original.token,
                original.worker_id,
                command,
                "sandbox_start_failed",
            )
            .await;
            if expired {
                failed.assert_error(StatusCode::CONFLICT, "lease_lost");
            } else {
                assert_eq!(failed.status, StatusCode::OK, "{}", failed.text);
                assert_eq!(
                    failed.header("x-atrium-idempotent-replay"),
                    replayed.then_some("true")
                );
            }
        }
    }
    let command = p406::claim_design_render(&app, &original.token, original.worker_id).await;
    assert_eq!(command["command_id"], json!(foreign));
    let safe: bool = sqlx::query_scalar(
        "SELECT a.state='unrecoverable' AND a.failure_class='configuration' AND NOT a.retryable
             AND a.design_render_job_id=$3 AND a.command_id=$4 AND a.attempt=1
             AND j.state='failed' AND j.attempt=CASE WHEN $8 THEN 1 ELSE 0 END AND j.command_id=$4
             AND j.task_attempts=0 AND j.infrastructure_attempts=0
             AND c.status=CASE WHEN $8 THEN 'failed' ELSE 'cancelled' END AND (c.lease_id IS NOT NULL)=$8
             AND v.state='approved' AND EXISTS (SELECT FROM design_decisions WHERE id=$9 AND variant_id=v.id)
             AND jsonb_array_length(a.attempt_history)=1
             AND v.preview_artifact_id=$5 AND b.design_render_job_id=$6 AND b.command_id=$7
             AND b.state='running' AND d.status='running' AND b.attempt=1
             AND (SELECT count(*) FROM preview_rebuild_idempotency_keys)=2
             AND (SELECT count(*) FROM events WHERE type='preview.rebuild.failed'
                  AND payload->>'rebuild_job_id'=a.id::text AND payload->>'command_id'=$4::uuid::text)=1
           FROM preview_rebuild_jobs a JOIN preview_rebuild_jobs b ON b.variant_id=$2
           JOIN design_render_jobs j ON j.id=$3 JOIN worker_commands c ON c.id=$4
           JOIN design_variants v ON v.id=a.variant_id JOIN worker_commands d ON d.id=$7
           WHERE a.variant_id=$1",
    ).bind(original.variant_id).bind(neighbour.variant_id).bind(render).bind(own)
        .bind(original.preview_artifact_id).bind(other_render).bind(foreign)
        .bind(leased.is_some()).bind(decision)
        .fetch_one(&app.pool).await.unwrap();
    assert!(
        safe,
        "A damaged rebuild must release just the original attempt: {damage}"
    );
    assert_eq!(descriptor.status, StatusCode::OK);
    assert!(descriptor.body["latest_rebuild"].is_null());
    for response in [replay, joined] {
        assert_eq!(response.status, StatusCode::CONFLICT);
        assert!(!response.text.contains(&displaced.to_string()));
    }
    let after = send_rebuild(
        &app,
        with_idem(admin.mutation_headers(), "own"),
        project,
        original.variant_id,
    )
    .await;
    assert_eq!(after.status, StatusCode::OK, "{}", after.text);
    assert_eq!(after.body["job"]["state"], "unrecoverable");
    assert_eq!(after.body["job"]["command_id"], json!(own));
    assert_eq!(after.body["job"]["design_render_job_id"], json!(render));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn rebuild_retry_requires_the_previous_render_and_command_before_consuming_an_attempt() {
    let Some(db) = migrated_test_db_or_skip("rebuild_retry_binding").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member,
        project,
        b"<html><body>First</body></html>",
    )
    .await;
    let variant = rendered.variant_id;
    soft_delete_artifact(&app, rendered.preview_artifact_id).await;
    let post = async |key: &str| {
        send_rebuild(
            &app,
            with_idem(admin.mutation_headers(), key),
            project,
            variant,
        )
        .await
    };
    let first = post("original").await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let command = p406::claim_design_render(&app, &rendered.token, rendered.worker_id).await;
    let failed = fail_rebuild_command(
        &app,
        &rendered.token,
        rendered.worker_id,
        &command,
        "sandbox_start_failed",
    )
    .await;
    assert_eq!(failed.status, StatusCode::OK, "{}", failed.text);
    let command_id: Uuid = serde_json::from_value(command["command_id"].clone()).unwrap();
    let render: Uuid =
        serde_json::from_value(first.body["job"]["design_render_job_id"].clone()).unwrap();
    for (job, id) in [(None, Some(command_id)), (Some(render), None), (None, None)] {
        sqlx::query(
            "UPDATE preview_rebuild_jobs SET design_render_job_id=$2,command_id=$3 WHERE variant_id=$1",
        )
        .bind(variant)
        .bind(job)
        .bind(id)
        .execute(&app.pool)
        .await
        .unwrap();
        for key in ["original", "retry"] {
            let rejected = post(key).await;
            assert_eq!(rejected.status, StatusCode::CONFLICT, "{key}");
        }
        let unchanged: bool = sqlx::query_scalar(
            "SELECT state='failed' AND attempt=1 AND retryable AND jsonb_array_length(attempt_history)=1
               AND (SELECT count(*) FROM preview_rebuild_idempotency_keys)=1
               AND (SELECT count(*) FROM worker_commands)=2
               AND (SELECT count(*) FROM design_render_jobs)=2
             FROM preview_rebuild_jobs WHERE variant_id=$1",
        ).bind(variant).fetch_one(&app.pool).await.unwrap();
        assert!(unchanged);
    }
    sqlx::query(
        "UPDATE preview_rebuild_jobs SET design_render_job_id=$2,command_id=$3 WHERE variant_id=$1",
    )
    .bind(variant)
    .bind(render)
    .bind(command_id)
    .execute(&app.pool)
    .await
    .unwrap();
    // A renderer going offline after the first real attempt does not erase
    // that dispatch or spend another attempt when preflight fails.
    sqlx::query("UPDATE workers SET last_heartbeat_at=now()-interval '1 day'")
        .execute(&app.pool)
        .await
        .unwrap();
    let unavailable = post("offline").await;
    assert_eq!(unavailable.status, StatusCode::OK, "{}", unavailable.text);
    assert_eq!(
        unavailable.body["job"]["failure_code"],
        "renderer_unavailable"
    );
    assert_eq!(unavailable.body["job"]["attempt"], 1);
    assert_eq!(unavailable.body["job"]["command_id"], json!(command_id));
    assert_eq!(
        unavailable.body["job"]["design_render_job_id"],
        json!(render)
    );
    sqlx::query("UPDATE workers SET last_heartbeat_at=now()")
        .execute(&app.pool)
        .await
        .unwrap();
    let retry = post("retry").await;
    assert_eq!(retry.status, StatusCode::OK, "{}", retry.text);
    assert_eq!(retry.body["job"]["attempt"], 2);
    assert_ne!(retry.body["job"]["command_id"], command["command_id"]);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn rebuild_does_not_issue_a_lease_from_a_different_render_attempt() {
    let Some(db) = migrated_test_db_or_skip("rebuild_wrong_job_attempt").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member,
        project,
        b"<html><body>Keep the original</body></html>",
    )
    .await;
    soft_delete_artifact(&app, rendered.preview_artifact_id).await;
    let accepted = send_rebuild(&app, admin.mutation_headers(), project, rendered.variant_id).await;
    assert_eq!(accepted.status, StatusCode::OK);
    sqlx::query("UPDATE design_render_jobs SET attempt=8 WHERE state='queued' AND study_id=$1")
        .bind(rendered.study_id)
        .execute(&app.pool)
        .await
        .unwrap();
    let claim=send_json(&app,Method::POST,"/api/v1/worker/claim",p406::worker_headers(&rendered.token),
        Some(&json!({"worker_id":rendered.worker_id,"available_slots":1,"supported_kinds":["design.render"],"wait_ms":0}))).await;
    assert_eq!(claim.status, StatusCode::NO_CONTENT);
    let rejected: bool = sqlx::query_scalar(
        "SELECT r.state='unrecoverable' AND r.failure_class='configuration' AND NOT r.retryable
          AND c.status='cancelled' AND c.attempt=0 AND c.lease_id IS NULL
          AND v.preview_artifact_id=$2 AND v.state='ready'
         FROM preview_rebuild_jobs r JOIN worker_commands c ON c.id=r.command_id
           JOIN design_variants v ON v.id=r.variant_id WHERE r.variant_id=$1",
    )
    .bind(rendered.variant_id)
    .bind(rendered.preview_artifact_id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(rejected);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn rebuild_without_artifacts_fails_the_command_and_keeps_its_exact_receipt() {
    let Some(db) = migrated_test_db_or_skip("rebuild_result_receipt").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member,
        project,
        b"<html><body>Missing</body></html>",
    )
    .await;
    soft_delete_artifact(&app, rendered.preview_artifact_id).await;
    let rebuild = send_rebuild(&app, admin.mutation_headers(), project, rendered.variant_id).await;
    assert_eq!(rebuild.status, StatusCode::OK, "{}", rebuild.text);
    let command = p406::claim_design_render(&app, &rendered.token, rendered.worker_id).await;
    let path = "variants/desktop/index.html";
    let missing = b"<!doctype html><html><body>Never uploaded</body></html>";
    let result = p406::design_render_result(
        command["payload"]["request_id"].as_str().unwrap(),
        "dev",
        vec![p406::manifest_variant(
            "desktop",
            "Desktop 1440",
            1440,
            900,
            path,
            None,
            &[path],
        )],
        vec![p406::manifest_artifact(
            path,
            "preview_html",
            "text/html",
            &p406::sha256_prefixed(missing),
            missing.len(),
            Some("desktop"),
        )],
    );
    for replay in [false, true] {
        let response = p406::send_command_result(
            &app,
            &rendered.token,
            rendered.worker_id,
            &command,
            "succeeded",
            Some(result.clone()),
            None,
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(
            response.header("x-atrium-idempotent-replay"),
            replay.then_some("true")
        );
    }
    let outcome:(String,String,String,i32)=sqlx::query_as(
        "SELECT c.status,c.result->>'status',b.failure_code,jsonb_array_length(b.attempt_history)
         FROM preview_rebuild_jobs b JOIN worker_commands c ON b.command_id=c.id WHERE b.variant_id=$1")
        .bind(rendered.variant_id).fetch_one(&app.pool).await.unwrap();
    assert_eq!(
        outcome,
        (
            "failed".into(),
            "succeeded".into(),
            "artifact_io_failed".into(),
            1
        )
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn rebuild_rejects_a_mutated_lease_payload_without_altering_the_approved_variant() {
    let Some(db) = migrated_test_db_or_skip("rebuild_corrupt_lease").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member,
        project,
        b"<html><body>Approved</body></html>",
    )
    .await;
    approve_variant_decision(
        &app,
        &member,
        project,
        rendered.study_id,
        rendered.variant_id,
    )
    .await;
    soft_delete_artifact(&app, rendered.preview_artifact_id).await;
    let rebuild = send_rebuild(&app, admin.mutation_headers(), project, rendered.variant_id).await;
    assert_eq!(rebuild.status, StatusCode::OK, "{}", rebuild.text);
    let command = p406::claim_design_render(&app, &rendered.token, rendered.worker_id).await;
    sqlx::query("UPDATE worker_commands SET payload=payload||'{\"source_ref\":\"other\"}' WHERE status='running'")
        .execute(&app.pool).await.unwrap();
    let failed = fail_rebuild_command(
        &app,
        &rendered.token,
        rendered.worker_id,
        &command,
        "sandbox_start_failed",
    )
    .await;
    assert_eq!(failed.status, StatusCode::OK, "{}", failed.text);
    let status:(String,String,String,String,bool,Uuid)=sqlx::query_as(
        "SELECT s.state,v.state,b.state,b.failure_class,b.retryable,v.preview_artifact_id FROM design_studies s
         JOIN design_variants v ON v.study_id=s.id JOIN preview_rebuild_jobs b ON b.variant_id=v.id WHERE s.id=$1")
        .bind(rendered.study_id).fetch_one(&app.pool).await.unwrap();
    assert_eq!(
        status,
        (
            "approved".into(),
            "approved".into(),
            "unrecoverable".into(),
            "configuration".into(),
            false,
            rendered.preview_artifact_id
        )
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn rebuild_does_not_dispatch_to_a_worker_with_an_expired_heartbeat() {
    let Some(db) = migrated_test_db_or_skip("rebuild_expired_worker").await else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (_, manager, _, _, _, _, project, _, _, admin, member, ..) =
        p406::seed_design_project(&app).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member,
        project,
        b"<html><body>Check worker</body></html>",
    )
    .await;
    soft_delete_artifact(&app, rendered.preview_artifact_id).await;
    sqlx::query("UPDATE workers SET last_heartbeat_at=now()-interval '1 day' WHERE id=$1")
        .bind(rendered.worker_id)
        .execute(&app.pool)
        .await
        .unwrap();
    let original = || with_idem(admin.mutation_headers(), "missing-renderer");
    let rebuild = send_rebuild(&app, original(), project, rendered.variant_id).await;
    assert_eq!(rebuild.status, StatusCode::OK, "{}", rebuild.text);
    assert_eq!(rebuild.body["job"]["failure_code"], "renderer_unavailable");
    assert_eq!(worker_command_count_for_project(&app, project).await, 1);
    assert_eq!(design_job_count_for_study(&app, rendered.study_id).await, 1);
    sqlx::query("UPDATE workers SET last_heartbeat_at=now() WHERE id=$1")
        .bind(rendered.worker_id)
        .execute(&app.pool)
        .await
        .unwrap();
    let replay = send_rebuild(&app, original(), project, rendered.variant_id).await;
    assert_eq!(replay.body["replayed"], true);
    assert_eq!(replay.body["job"]["id"], rebuild.body["job"]["id"]);
    assert_eq!(worker_command_count_for_project(&app, project).await, 1);
    let retry = send_rebuild(
        &app,
        with_idem(admin.mutation_headers(), "renderer-returned"),
        project,
        rendered.variant_id,
    )
    .await;
    assert_eq!(retry.status, StatusCode::OK, "{}", retry.text);
    assert_eq!(retry.body["job"]["state"], "queued");
    assert_eq!(retry.body["job"]["attempt"], 1);
    assert_eq!(worker_command_count_for_project(&app, project).await, 2);
    let command = p406::claim_design_render(&app, &rendered.token, rendered.worker_id).await;
    assert_eq!(command["command_id"], retry.body["job"]["command_id"]);
    let running = preview_rebuild_row(&app, rendered.variant_id).await;
    assert_eq!(running.get::<String, _>("state"), "running");
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn rebuild_concurrent_requests_single_active_job_and_bounded_retry_cap() {
    let Some(db) = migrated_test_db_or_skip(
        "rebuild_concurrent_requests_single_active_job_and_bounded_retry_cap",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (
        _owner,
        manager,
        _member,
        _viewer,
        _tester,
        _outsider,
        project,
        _project_b,
        _os,
        manager_session,
        member_session,
        _vs,
        _ts,
    ) = p406::seed_design_project(&app).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member_session,
        project,
        b"<!doctype html><html><body><h1>Concurrency original</h1></body></html>",
    )
    .await;
    soft_delete_artifact(&app, rendered.preview_artifact_id).await;

    let h1 = with_idem(manager_session.mutation_headers(), "p407-concurrent-a");
    let h2 = with_idem(manager_session.mutation_headers(), "p407-concurrent-b");
    let (r1, r2) = tokio::join!(
        p407::send_rebuild(&app, h1, project, rendered.variant_id),
        p407::send_rebuild(&app, h2, project, rendered.variant_id)
    );
    assert_eq!(r1.status, StatusCode::OK, "{}", r1.text);
    assert_eq!(r2.status, StatusCode::OK, "{}", r2.text);
    let id1 = r1.body["job"]["id"].as_str().expect("job 1");
    let id2 = r2.body["job"]["id"].as_str().expect("job 2");
    assert_eq!(id1, id2, "concurrent rebuilds must share one job");
    let replays = [
        r1.body["replayed"].as_bool().unwrap_or(false),
        r2.body["replayed"].as_bool().unwrap_or(false),
    ];
    assert!(
        replays.contains(&false) && replays.contains(&true),
        "one request should create the job and the other replay it: {replays:?}"
    );
    assert_eq!(preview_job_count(&app, rendered.variant_id).await, 1);
    assert_eq!(design_job_count_for_study(&app, rendered.study_id).await, 2);
    assert_eq!(worker_command_count_for_project(&app, project).await, 2);

    // Attempt 1 failure: infrastructure -> failed retryable with backoff recorded.
    let command1 = p406::claim_design_render(&app, &rendered.token, rendered.worker_id).await;
    let failed1 = fail_rebuild_command(
        &app,
        &rendered.token,
        rendered.worker_id,
        &command1,
        "sandbox_start_failed",
    )
    .await;
    assert_eq!(failed1.status, StatusCode::OK, "{}", failed1.text);
    let row = preview_rebuild_row(&app, rendered.variant_id).await;
    assert_eq!(row.get::<String, _>("state"), "failed");
    assert!(row.get::<bool, _>("retryable"));
    assert_eq!(row.get::<i32, _>("attempt"), 1);
    assert_eq!(
        row.get::<Option<String>, _>("failure_code").as_deref(),
        Some("sandbox_start_failed")
    );
    assert_eq!(
        row.get::<Option<String>, _>("failure_class").as_deref(),
        Some("infrastructure")
    );
    let next_attempt_at: Option<OffsetDateTime> = row.get("next_attempt_at");
    assert!(next_attempt_at.is_some_and(|value| value > OffsetDateTime::now_utc()));
    assert!(
        row.get::<Value, _>("attempt_history")
            .as_array()
            .is_some_and(|items| items.len() == 1)
    );
    // Failure did not mutate study/variant or fabricate preview artifacts.
    let study_state: String = sqlx::query_scalar("SELECT state FROM design_studies WHERE id = $1")
        .bind(rendered.study_id)
        .fetch_one(&app.pool)
        .await
        .expect("study state");
    assert_eq!(study_state, "variants_ready");
    let variant_preview: Option<Uuid> =
        sqlx::query_scalar("SELECT preview_artifact_id FROM design_variants WHERE id = $1")
            .bind(rendered.variant_id)
            .fetch_one(&app.pool)
            .await
            .expect("variant preview");
    assert_eq!(variant_preview, Some(rendered.preview_artifact_id));

    // Manual retry (human override of backoff) -> attempt 2.
    let retry1 = send_rebuild(
        &app,
        manager_session.mutation_headers(),
        project,
        rendered.variant_id,
    )
    .await;
    assert_eq!(retry1.status, StatusCode::OK, "{}", retry1.text);
    assert_eq!(retry1.body["replayed"], false);
    assert_eq!(retry1.body["job"]["id"], id1);
    assert_eq!(retry1.body["job"]["state"], "queued");
    assert_eq!(retry1.body["job"]["attempt"], 2);
    assert_eq!(design_job_count_for_study(&app, rendered.study_id).await, 3);
    assert_eq!(worker_command_count_for_project(&app, project).await, 3);
    let command2 = p406::claim_design_render(&app, &rendered.token, rendered.worker_id).await;
    let failed2 = fail_rebuild_command(
        &app,
        &rendered.token,
        rendered.worker_id,
        &command2,
        "sandbox_start_failed",
    )
    .await;
    assert_eq!(failed2.status, StatusCode::OK, "{}", failed2.text);
    let row = preview_rebuild_row(&app, rendered.variant_id).await;
    assert_eq!(row.get::<String, _>("state"), "failed");
    assert!(row.get::<bool, _>("retryable"));
    assert_eq!(row.get::<i32, _>("attempt"), 2);
    assert!(
        row.get::<Value, _>("attempt_history")
            .as_array()
            .is_some_and(|items| items.len() == 2)
    );

    // Attempt 3 reaches the cap -> terminal unrecoverable.
    let retry2 = send_rebuild(
        &app,
        manager_session.mutation_headers(),
        project,
        rendered.variant_id,
    )
    .await;
    assert_eq!(retry2.status, StatusCode::OK, "{}", retry2.text);
    assert_eq!(retry2.body["job"]["attempt"], 3);
    let command3 = p406::claim_design_render(&app, &rendered.token, rendered.worker_id).await;
    let failed3 = fail_rebuild_command(
        &app,
        &rendered.token,
        rendered.worker_id,
        &command3,
        "sandbox_start_failed",
    )
    .await;
    assert_eq!(failed3.status, StatusCode::OK, "{}", failed3.text);
    let row = preview_rebuild_row(&app, rendered.variant_id).await;
    assert_eq!(row.get::<String, _>("state"), "unrecoverable");
    assert!(!row.get::<bool, _>("retryable"));
    assert_eq!(row.get::<i32, _>("attempt"), 3);
    assert_eq!(row.get::<i32, _>("max_attempts"), 3);
    assert!(
        row.get::<Option<OffsetDateTime>, _>("next_attempt_at")
            .is_none()
    );
    assert!(
        row.get::<Option<OffsetDateTime>, _>("finished_at")
            .is_some()
    );
    assert!(
        row.get::<Value, _>("attempt_history")
            .as_array()
            .is_some_and(|items| items.len() == 3)
    );
    let design_jobs_before_repeat = design_job_count_for_study(&app, rendered.study_id).await;
    let commands_before_repeat = worker_command_count_for_project(&app, project).await;
    assert_eq!(design_jobs_before_repeat, 4);
    assert_eq!(commands_before_repeat, 4);

    // Further manual requests cannot reset the attempt cap.
    let terminal = send_rebuild(
        &app,
        manager_session.mutation_headers(),
        project,
        rendered.variant_id,
    )
    .await;
    assert_eq!(terminal.status, StatusCode::OK, "{}", terminal.text);
    assert_eq!(terminal.body["replayed"], true);
    assert_eq!(terminal.body["job"]["state"], "unrecoverable");
    assert_eq!(terminal.body["job"]["attempt"], 3);
    assert_eq!(preview_job_count(&app, rendered.variant_id).await, 1);
    assert_eq!(
        design_job_count_for_study(&app, rendered.study_id).await,
        design_jobs_before_repeat
    );
    assert_eq!(
        worker_command_count_for_project(&app, project).await,
        commands_before_repeat
    );

    let events = event_types_for_project(&app, project).await;
    assert!(
        events
            .iter()
            .filter(|event| *event == "preview.rebuild.failed")
            .count()
            >= 3
    );
    let actions = p407::audit_actions_for_project(&app, project).await;
    assert!(
        actions
            .iter()
            .any(|action| action == "preview.rebuild.failed")
    );
    // Preview still serves a safe placeholder, never fabricated content.
    let preview = fetch_preview(&app, member_session.read_headers(), rendered.variant_id).await;
    assert_eq!(preview.header("x-atrium-preview-state"), Some("deleted"));
    assert!(preview.text.contains("Preview unavailable"));

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn rebuild_unavailable_adapter_and_source_are_typed_unrecoverable() {
    let Some(db) =
        migrated_test_db_or_skip("rebuild_unavailable_adapter_and_source_are_typed_unrecoverable")
            .await
    else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (
        _owner,
        manager,
        _member,
        _viewer,
        _tester,
        _outsider,
        project,
        _project_b,
        _os,
        manager_session,
        member_session,
        _vs,
        _ts,
    ) = p406::seed_design_project(&app).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member_session,
        project,
        b"<!doctype html><html><body><h1>Adapter unavailable</h1></body></html>",
    )
    .await;
    soft_delete_artifact(&app, rendered.preview_artifact_id).await;
    approve_variant_decision(
        &app,
        &member_session,
        project,
        rendered.study_id,
        rendered.variant_id,
    )
    .await;
    let handoff = create_handoff(&app, &member_session, project, rendered.study_id).await;
    assert_eq!(handoff["handoff"]["pending_rebuild"], true);

    // Revoke the renderer worker so no active adapter is available.
    sqlx::query("UPDATE workers SET revoked_at = now() WHERE id = $1")
        .bind(rendered.worker_id)
        .execute(&app.pool)
        .await
        .expect("revoke worker");
    let design_jobs_before = design_job_count_for_study(&app, rendered.study_id).await;
    let commands_before = worker_command_count_for_project(&app, project).await;
    let response = send_rebuild(
        &app,
        manager_session.mutation_headers(),
        project,
        rendered.variant_id,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["replayed"], false);
    let job = response.body["job"].clone();
    assert_eq!(job["state"], "unrecoverable");
    assert_eq!(job["retryable"], false);
    assert_eq!(job["failure_code"], "renderer_unavailable");
    assert_eq!(job["failure_class"], "infrastructure");
    assert!(job["design_render_job_id"].is_null());
    assert!(job["command_id"].is_null());
    assert_eq!(job["attempt"], 0);
    assert!(job["finished_at"].is_string());
    assert!(
        job["original_artifacts"]
            .as_array()
            .is_some_and(|items| !items.is_empty())
    );
    assert_eq!(preview_job_count(&app, rendered.variant_id).await, 1);
    assert_eq!(
        design_job_count_for_study(&app, rendered.study_id).await,
        design_jobs_before,
        "unrecoverable rebuild must not create a fake render job"
    );
    assert_eq!(
        worker_command_count_for_project(&app, project).await,
        commands_before,
        "unrecoverable rebuild must not enqueue a worker command"
    );
    let variant_preview: Option<Uuid> =
        sqlx::query_scalar("SELECT preview_artifact_id FROM design_variants WHERE id = $1")
            .bind(rendered.variant_id)
            .fetch_one(&app.pool)
            .await
            .expect("variant preview");
    assert_eq!(variant_preview, Some(rendered.preview_artifact_id));
    let handoff_after = send_json(
        &app,
        Method::GET,
        &p406::study_child_url(project, rendered.study_id, "/decision-handoff"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(handoff_after.body["handoff"]["pending_rebuild"], true);
    let events = event_types_for_project(&app, project).await;
    assert!(events.iter().any(|event| event == "preview.rebuild.failed"));
    let actions = p407::audit_actions_for_project(&app, project).await;
    assert!(
        actions
            .iter()
            .any(|action| action == "preview.rebuild.failed")
    );
    let preview = fetch_preview(&app, member_session.read_headers(), rendered.variant_id).await;
    assert_eq!(preview.header("x-atrium-preview-state"), Some("deleted"));
    assert!(preview.text.contains("Preview unavailable"));

    // Terminal replay is idempotent and creates nothing new.
    let replay = send_rebuild(
        &app,
        manager_session.mutation_headers(),
        project,
        rendered.variant_id,
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body["replayed"], true);
    assert_eq!(replay.body["job"]["state"], "unrecoverable");
    assert_eq!(preview_job_count(&app, rendered.variant_id).await, 1);

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn rebuild_source_unavailable_is_terminal_and_fabricates_nothing() {
    let Some(db) =
        migrated_test_db_or_skip("rebuild_source_unavailable_is_terminal_and_fabricates_nothing")
            .await
    else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (
        _owner,
        manager,
        _member,
        _viewer,
        _tester,
        _outsider,
        project,
        _project_b,
        _os,
        manager_session,
        member_session,
        _vs,
        _ts,
    ) = p406::seed_design_project(&app).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member_session,
        project,
        b"<!doctype html><html><body><h1>Source missing</h1></body></html>",
    )
    .await;
    soft_delete_artifact(&app, rendered.preview_artifact_id).await;
    // Remove the original plan reference and mark the original job non-succeeded.
    sqlx::query("UPDATE design_variants SET render_job_id = NULL WHERE id = $1")
        .bind(rendered.variant_id)
        .execute(&app.pool)
        .await
        .expect("unlink job");
    sqlx::query(
        "UPDATE design_render_jobs SET state = 'failed', failure_class = 'infrastructure', \
         failure_code = 'timeout', \
         finished_at = GREATEST(now(), COALESCE(started_at, now())) WHERE id = $1",
    )
    .bind(rendered.design_job_id)
    .execute(&app.pool)
    .await
    .expect("mark job failed");
    let design_jobs_before = design_job_count_for_study(&app, rendered.study_id).await;
    let response = send_rebuild(
        &app,
        manager_session.mutation_headers(),
        project,
        rendered.variant_id,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let job = &response.body["job"];
    assert_eq!(job["state"], "unrecoverable");
    assert_eq!(job["failure_code"], "source_unavailable");
    assert_eq!(job["failure_class"], "infrastructure");
    assert_eq!(job["retryable"], false);
    assert!(job["design_render_job_id"].is_null());
    assert_eq!(
        design_job_count_for_study(&app, rendered.study_id).await,
        design_jobs_before
    );
    let row = preview_rebuild_row(&app, rendered.variant_id).await;
    assert_eq!(row.get::<String, _>("state"), "unrecoverable");
    assert_eq!(
        row.get::<Option<String>, _>("failure_code").as_deref(),
        Some("source_unavailable")
    );

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn recovery_scan_detects_missing_handoff_enqueues_single_rebuild_and_recovers() {
    let Some(db) = migrated_test_db_or_skip(
        "recovery_scan_detects_missing_handoff_enqueues_single_rebuild_and_recovers",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (
        _owner,
        manager,
        _member,
        _viewer,
        _tester,
        _outsider,
        project,
        _project_b,
        _os,
        manager_session,
        member_session,
        _vs,
        _ts,
    ) = p406::seed_design_project(&app).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member_session,
        project,
        b"<!doctype html><html><body><h1>Scan original</h1></body></html>",
    )
    .await;
    soft_delete_artifact(&app, rendered.preview_artifact_id).await;
    approve_variant_decision(
        &app,
        &member_session,
        project,
        rendered.study_id,
        rendered.variant_id,
    )
    .await;
    let handoff = create_handoff(&app, &member_session, project, rendered.study_id).await;
    assert_eq!(handoff["handoff"]["pending_rebuild"], true);

    // Auth/CSRF/archived checks on the recovery scan endpoint.
    send(
        &app,
        Method::POST,
        &p407::scan_url(project),
        HeaderMap::new(),
        None,
    )
    .await
    .assert_error(StatusCode::UNAUTHORIZED, "auth_required");
    send_scan(&app, member_session.mutation_headers(), project)
        .await
        .assert_error(StatusCode::FORBIDDEN, "forbidden");
    send_scan(&app, manager_session.read_headers(), project)
        .await
        .assert_error(StatusCode::FORBIDDEN, "csrf_failed");
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(project)
        .execute(&app.pool)
        .await
        .expect("archive");
    send_scan(&app, manager_session.mutation_headers(), project)
        .await
        .assert_error(StatusCode::CONFLICT, "conflict");
    sqlx::query("UPDATE projects SET status = 'active', archived_at = NULL WHERE id = $1")
        .bind(project)
        .execute(&app.pool)
        .await
        .expect("restore active");

    let scan = send_scan(&app, manager_session.mutation_headers(), project).await;
    assert_eq!(scan.status, StatusCode::OK, "{}", scan.text);
    assert_eq!(scan.body["scanned_variants"], 1);
    assert_eq!(scan.body["missing_variants"], 1);
    assert_eq!(scan.body["pending_handoffs"], 1);
    let jobs = scan.body["jobs"].as_array().expect("jobs");
    assert_eq!(jobs.len(), 1);
    let job = jobs[0].clone();
    assert_eq!(job["variant_id"], rendered.variant_id.to_string());
    assert_eq!(job["trigger"], "handoff_pending_rebuild");
    assert_eq!(job["state"], "queued");
    assert_eq!(job["attempt"], 1);
    assert!(job["design_render_job_id"].is_string());
    assert!(job["command_id"].is_string());
    assert_eq!(preview_job_count(&app, rendered.variant_id).await, 1);
    assert_eq!(design_job_count_for_study(&app, rendered.study_id).await, 2);
    assert_eq!(worker_command_count_for_project(&app, project).await, 2);
    let events = event_types_for_project(&app, project).await;
    assert!(
        events
            .iter()
            .any(|event| event == "preview.artifact.missing_detected")
    );
    assert!(
        events
            .iter()
            .any(|event| event == "preview.rebuild.requested")
    );
    let actions = p407::audit_actions_for_project(&app, project).await;
    assert!(
        actions
            .iter()
            .any(|action| action == "preview.artifact.missing_detected")
    );
    assert!(
        actions
            .iter()
            .any(|action| action == "preview.rebuild.requested")
    );

    // Repeated/concurrent scan dedupes to the same single active job.
    let second = send_scan(&app, manager_session.mutation_headers(), project).await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.text);
    assert_eq!(second.body["missing_variants"], 1);
    assert_eq!(second.body["jobs"].as_array().map(Vec::len), Some(1));
    assert_eq!(second.body["jobs"][0]["id"], job["id"]);
    assert_eq!(preview_job_count(&app, rendered.variant_id).await, 1);
    assert_eq!(design_job_count_for_study(&app, rendered.study_id).await, 2);
    assert_eq!(worker_command_count_for_project(&app, project).await, 2);

    // Complete rebuild; handoff clears and a later scan reports clean.
    let command = p406::claim_design_render(&app, &rendered.token, rendered.worker_id).await;
    let completed = complete_rebuild_with_preview(
        &app,
        &rendered.token,
        rendered.worker_id,
        &command,
        b"<!doctype html><html><body><h1>Scan rebuilt</h1></body></html>",
    )
    .await;
    assert_eq!(completed.status, StatusCode::OK, "{}", completed.text);
    let handoff_after = send_json(
        &app,
        Method::GET,
        &p406::study_child_url(project, rendered.study_id, "/decision-handoff"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(handoff_after.body["handoff"]["pending_rebuild"], false);
    let preview = fetch_preview(&app, member_session.read_headers(), rendered.variant_id).await;
    assert_eq!(preview.status, StatusCode::OK, "{}", preview.text);
    assert!(preview.text.contains("Scan rebuilt"));
    let clean = send_scan(&app, manager_session.mutation_headers(), project).await;
    assert_eq!(clean.status, StatusCode::OK, "{}", clean.text);
    assert_eq!(clean.body["missing_variants"], 0);
    assert_eq!(clean.body["pending_handoffs"], 0);
    assert_eq!(clean.body["jobs"].as_array().map(Vec::len), Some(0));
    assert_eq!(preview_job_count(&app, rendered.variant_id).await, 1);

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn rebuild_skips_superseded_and_rejected_domain_references() {
    let Some(db) =
        migrated_test_db_or_skip("rebuild_skips_superseded_and_rejected_domain_references").await
    else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (
        _owner,
        manager,
        _member,
        _viewer,
        _tester,
        _outsider,
        project,
        _project_b,
        _os,
        manager_session,
        member_session,
        _vs,
        _ts,
    ) = p406::seed_design_project(&app).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member_session,
        project,
        b"<!doctype html><html><body><h1>Superseded original</h1></body></html>",
    )
    .await;
    soft_delete_artifact(&app, rendered.preview_artifact_id).await;
    let revision = p406::decide(
        &app,
        member_session.mutation_headers(),
        project,
        rendered.study_id,
        &CreateDesignDecisionRequest {
            expected_variant_revision: None,
            decision: DesignDecisionKind::RequestRevision,
            variant_id: Some(
                atrium_contracts::ids::DesignVariantId::parse(&rendered.variant_id.to_string())
                    .expect("variant id"),
            ),
            feedback: Some("Please revise the layout.".to_owned()),
            expected_revision: None,
        },
    )
    .await;
    assert_eq!(revision.status, StatusCode::OK, "{}", revision.text);
    let variant_state: String =
        sqlx::query_scalar("SELECT state FROM design_variants WHERE id = $1")
            .bind(rendered.variant_id)
            .fetch_one(&app.pool)
            .await
            .expect("variant state");
    assert_eq!(variant_state, "superseded");
    let manual = send_rebuild(
        &app,
        manager_session.mutation_headers(),
        project,
        rendered.variant_id,
    )
    .await;
    manual.assert_error(StatusCode::CONFLICT, "conflict");
    let scan = send_scan(&app, manager_session.mutation_headers(), project).await;
    assert_eq!(scan.status, StatusCode::OK, "{}", scan.text);
    assert_eq!(scan.body["scanned_variants"], 0);
    assert_eq!(scan.body["missing_variants"], 0);
    assert_eq!(scan.body["pending_handoffs"], 0);
    assert_eq!(scan.body["jobs"].as_array().map(Vec::len), Some(0));
    assert_eq!(preview_job_count(&app, rendered.variant_id).await, 0);
    // Original artifact metadata was not resurrected or recreated.
    let preview_id: Option<Uuid> =
        sqlx::query_scalar("SELECT preview_artifact_id FROM design_variants WHERE id = $1")
            .bind(rendered.variant_id)
            .fetch_one(&app.pool)
            .await
            .expect("preview id");
    assert_eq!(preview_id, Some(rendered.preview_artifact_id));

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn rebuild_endpoint_rate_limits_repeated_requests() {
    let Some(db) = migrated_test_db_or_skip("rebuild_endpoint_rate_limits_repeated_requests").await
    else {
        return;
    };
    let app = TestApp::new(&db, 2 * 1024 * 1024);
    let (
        _owner,
        manager,
        _member,
        _viewer,
        _tester,
        _outsider,
        project,
        _project_b,
        _os,
        manager_session,
        member_session,
        _vs,
        _ts,
    ) = p406::seed_design_project(&app).await;
    let rendered = render_one_variant(
        &app,
        manager,
        &member_session,
        project,
        b"<!doctype html><html><body><h1>Rate limit</h1></body></html>",
    )
    .await;
    soft_delete_artifact(&app, rendered.preview_artifact_id).await;
    for index in 0..30 {
        let response = send_rebuild(
            &app,
            manager_session.mutation_headers(),
            project,
            rendered.variant_id,
        )
        .await;
        assert_eq!(
            response.status,
            StatusCode::OK,
            "request {index} failed: {}",
            response.text
        );
        assert_eq!(response.body["job"]["state"], "queued");
    }
    assert_eq!(preview_job_count(&app, rendered.variant_id).await, 1);
    let limited = send_rebuild(
        &app,
        manager_session.mutation_headers(),
        project,
        rendered.variant_id,
    )
    .await;
    limited.assert_error(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    assert!(limited.header("retry-after").is_some());
    assert!(
        limited.body["error"]["details"]["retry_after_ms"]
            .as_u64()
            .is_some_and(|value| value > 0)
    );
    assert_eq!(preview_job_count(&app, rendered.variant_id).await, 1);

    db.cleanup().await.expect("cleanup");
}

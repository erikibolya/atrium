//! Design Studio decoupled study lifecycle tests (real PostgreSQL):
//! legacy migration readability/preservation, hidden legacy `DesignStudy` tasks, auto-approved study
//! creation with automatic generation request, human variant approval creating/queueing one linked
//! implementation handoff task, duplicate approval idempotency, project isolation, auth/CSRF/
//! design:decide enforcement, activity projection, and the deterministic supervisor generation
//! trigger.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::too_many_arguments
)]

#[path = "p2_07_support/mod.rs"]
mod p207;
#[path = "p4_06_support/mod.rs"]
mod p406;
mod support;

use atrium_contracts::design::{CreateDesignDecisionRequest, DesignDecisionKind};
use atrium_server::db::migrations;
use atrium_server::supervisor::SupervisorService;
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::Row;
use time::OffsetDateTime;
use uuid::Uuid;

use p207::{TestApp, create_pat, png_bytes, send_json};
use p406::{
    create_study, decide, design_url, pat_headers, study_child_url, study_url, update_brief,
    upload_project_artifact,
};
use support::db::migrated_test_db_or_skip;

const DESIGN_MIGRATION_SQL: &str =
    include_str!("../migrations/0046_design_studies_independent.sql");

#[tokio::test]
async fn legacy_design_studies_remain_readable_and_hidden_from_task_projections() {
    let Some(db) = migrated_test_db_or_skip(
        "legacy_design_studies_remain_readable_and_hidden_from_task_projections",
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
        manager_session,
        member_session,
        _viewer_session,
        _tester_session,
    ) = p406::seed_design_project(&app).await;
    let now = OffsetDateTime::now_utc();

    let artifact = upload_project_artifact(
        &app,
        &member_session,
        project,
        "legacy-preview.html",
        "preview_html",
        b"<!doctype html><html><body><h1>Legacy preview</h1></body></html>",
    )
    .await;
    let preview_id = Uuid::parse_str(artifact["id"].as_str().expect("artifact id")).expect("uuid");

    // Simulate legacy rows created before the decoupling migration: a backing DesignStudy task
    // linked to a study with round, variant, decision, comment and artifact history.
    let legacy_task = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, kind, status, needs_attention_reason, created_by) \
         VALUES ($1, $2, 'Legacy design task', 'design_study', 'review', 'legacy_design_study', $3)",
    )
    .bind(legacy_task)
    .bind(project)
    .bind(manager)
    .execute(&app.pool)
    .await
    .expect("legacy design task");
    let legacy_study = Uuid::now_v7();
    let legacy_round = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO design_studies \
         (id, project_id, task_id, title, brief, status, state, brief_approved_by, \
          brief_approved_at, created_by, revision, created_at, updated_at) \
         VALUES ($1, $2, $3, 'Legacy study', 'Legacy brief', 'brief_ready', 'brief_approved', \
                 $4, $5, $4, 2, $5, $5)",
    )
    .bind(legacy_study)
    .bind(project)
    .bind(legacy_task)
    .bind(manager)
    .bind(now)
    .execute(&app.pool)
    .await
    .expect("legacy study");
    sqlx::query(
        "INSERT INTO design_rounds \
         (id, study_id, round_number, brief_snapshot, adapter, adapter_config, source_ref, state, \
          created_by, created_at, updated_at) \
         VALUES ($1, $2, 1, 'Legacy brief', 'static-html', '{}'::jsonb, 'dev', 'ready', $3, $4, $4)",
    )
    .bind(legacy_round)
    .bind(legacy_study)
    .bind(manager)
    .bind(now)
    .execute(&app.pool)
    .await
    .expect("legacy round");
    let legacy_variant = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO design_variants \
         (id, study_id, round_id, variant_key, name, viewport, route, theme, position, status, \
          state, renderer_adapter, renderer_version, preview_artifact_id, created_at, updated_at) \
         VALUES ($1, $2, $3, 'desktop', 'Legacy Desktop', \
                 '{\"width\":1440,\"height\":900,\"device_scale_factor\":1.0}'::jsonb, '/', 'light', \
                 0, 'ready', 'ready', 'static-html', '0.1.0', $4, $5, $5)",
    )
    .bind(legacy_variant)
    .bind(legacy_study)
    .bind(legacy_round)
    .bind(preview_id)
    .bind(now)
    .execute(&app.pool)
    .await
    .expect("legacy variant");
    let legacy_decision = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO design_decisions \
         (id, project_id, study_id, round_id, decision, verdict, actor_kind, actor_account_id, created_at) \
         VALUES ($1, $2, $3, $4, 'approve_brief', 'approve', 'user', $5, $6)",
    )
    .bind(legacy_decision)
    .bind(project)
    .bind(legacy_study)
    .bind(legacy_round)
    .bind(manager)
    .bind(now)
    .execute(&app.pool)
    .await
    .expect("legacy decision");
    let legacy_comment = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO design_comments \
         (id, study_id, round_id, variant_id, author_account_id, body, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, 'Legacy comment', $6, $6)",
    )
    .bind(legacy_comment)
    .bind(legacy_study)
    .bind(legacy_round)
    .bind(legacy_variant)
    .bind(manager)
    .bind(now)
    .execute(&app.pool)
    .await
    .expect("legacy comment");

    // Replaying the additive migration on populated legacy data must be safe and preserve rows.
    sqlx::raw_sql(DESIGN_MIGRATION_SQL)
        .execute(&app.pool)
        .await
        .expect("replay 0046 on legacy data");
    migrations::run(&app.pool).await.expect("migrator rerun");
    let counts: (i64, i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT \
            (SELECT count(*) FROM tasks WHERE id = $1), \
            (SELECT count(*) FROM design_studies WHERE id = $2 AND task_id = $1), \
            (SELECT count(*) FROM design_variants WHERE study_id = $2), \
            (SELECT count(*) FROM design_decisions WHERE study_id = $2), \
            (SELECT count(*) FROM design_comments WHERE study_id = $2), \
            (SELECT count(*) FROM artifacts WHERE id = $3)",
    )
    .bind(legacy_task)
    .bind(legacy_study)
    .bind(preview_id)
    .fetch_one(&app.pool)
    .await
    .expect("legacy counts");
    assert_eq!(counts, (1, 1, 1, 1, 1, 1));

    // Legacy study/round/variant/decision/comment/artifact history remains readable through APIs.
    let study = send_json(
        &app,
        Method::GET,
        &study_url(project, legacy_study),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(study.status, StatusCode::OK, "{}", study.text);
    assert_eq!(study.body["task_id"], legacy_task.to_string());
    assert_eq!(study.body["state"], "brief_approved");
    assert_eq!(study.body["status"], "brief_ready");
    let variants = send_json(
        &app,
        Method::GET,
        &study_child_url(project, legacy_study, "/variants"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(variants.status, StatusCode::OK, "{}", variants.text);
    assert_eq!(variants.body["items"][0]["id"], legacy_variant.to_string());
    assert_eq!(
        variants.body["items"][0]["preview_artifact_id"],
        preview_id.to_string()
    );
    let decisions = send_json(
        &app,
        Method::GET,
        &study_child_url(project, legacy_study, "/decisions"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(decisions.status, StatusCode::OK, "{}", decisions.text);
    assert_eq!(
        decisions.body["items"][0]["id"],
        legacy_decision.to_string()
    );
    let comments = send_json(
        &app,
        Method::GET,
        &study_child_url(project, legacy_study, "/comments"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(comments.status, StatusCode::OK, "{}", comments.text);
    assert_eq!(comments.body["items"][0]["id"], legacy_comment.to_string());

    // Legacy DesignStudy tasks are hidden from board, task list and needs-attention projections,
    // and are never deleted.
    let board = send_json(
        &app,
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
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/tasks"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(tasks.status, StatusCode::OK, "{}", tasks.text);
    assert_eq!(tasks.body["items"].as_array().expect("tasks").len(), 0);
    let attention = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/needs-attention"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(attention.status, StatusCode::OK, "{}", attention.text);
    assert_eq!(attention.body["total"], 0);
    assert_eq!(
        attention.body["items"]
            .as_array()
            .expect("attention items")
            .len(),
        0
    );
    let delete_legacy = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/tasks/{legacy_task}"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    delete_legacy.assert_error(StatusCode::CONFLICT, "conflict");
    let legacy_exists: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tasks WHERE id = $1 AND deleted_at IS NULL")
            .bind(legacy_task)
            .fetch_one(&app.pool)
            .await
            .expect("legacy task exists");
    assert_eq!(legacy_exists, 1);

    // Activity projection includes the legacy study without creating any task.
    let activity = send_json(
        &app,
        Method::GET,
        &design_url(project, "/activity"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(activity.status, StatusCode::OK, "{}", activity.text);
    assert_eq!(activity.body["counts"]["total"], 1);
    assert_eq!(
        activity.body["studies"][0]["study_id"],
        legacy_study.to_string()
    );
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn study_creation_auto_generation_and_variant_approval_handoff_queue() {
    let Some(db) = migrated_test_db_or_skip(
        "study_creation_auto_generation_and_variant_approval_handoff_queue",
    )
    .await
    else {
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
        _manager_session,
        member_session,
        viewer_session,
        _tester_session,
    ) = p406::seed_design_project(&app).await;

    let created = create_study(
        &app,
        &member_session,
        project,
        "Auto study",
        Some("Generate a cleaner dashboard."),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    assert_eq!(created.body["state"], "generating");
    assert_eq!(created.body["status"], "brief_ready");
    assert!(created.body["task_id"].is_null());
    assert!(created.body["brief_approved_by"].is_string());
    let study = Uuid::parse_str(created.body["id"].as_str().expect("study id")).expect("uuid");
    let task_count: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks WHERE project_id = $1")
        .bind(project)
        .fetch_one(&app.pool)
        .await
        .expect("task count");
    assert_eq!(task_count, 0, "creating a study creates zero task rows");
    let generating_list = send_json(
        &app,
        Method::GET,
        &design_url(project, "/studies?status=generating"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        generating_list.status,
        StatusCode::OK,
        "{}",
        generating_list.text
    );
    assert_eq!(generating_list.body["items"][0]["id"], study.to_string());
    let auto_job = sqlx::query(
        "SELECT id, state, variant_count, command_id FROM design_generation_jobs \
         WHERE study_id = $1",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .expect("auto generation job");
    assert_eq!(auto_job.get::<String, _>("state"), "queued");
    assert_eq!(auto_job.get::<i32, _>("variant_count"), 3);
    assert_eq!(auto_job.get::<Option<Uuid>, _>("command_id"), None);
    let legacy_auto_jobs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM design_render_jobs WHERE study_id = $1 AND auto_generated",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .expect("legacy auto job count");
    assert_eq!(legacy_auto_jobs, 0);
    let generation_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'design.generation_requested'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("generation event");
    assert_eq!(generation_events, 1);

    // Activity rail projection reports the generating study before variants exist.
    let activity_generating = send_json(
        &app,
        Method::GET,
        &design_url(project, "/activity"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        activity_generating.status,
        StatusCode::OK,
        "{}",
        activity_generating.text
    );
    assert_eq!(activity_generating.body["counts"]["generating"], 1);
    assert_eq!(activity_generating.body["counts"]["rendering"], 1);
    assert_eq!(
        activity_generating.body["studies"][0]["state"],
        "generating"
    );
    assert_eq!(activity_generating.body["studies"][0]["generating"], true);
    assert_eq!(
        activity_generating.body["studies"][0]["new_variants_ready"],
        0
    );

    // Prepare a rendered variant with materialized preview/screenshot artifacts.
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
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .expect("round id");
    let variant_id = Uuid::now_v7();
    let metadata = json!({
        "artifacts": [
            {"role": "preview", "artifact_id": preview_id.to_string(), "path": "variants/desktop/index.html"},
            {"role": "screenshot", "artifact_id": screenshot_id.to_string(), "path": "artifacts/desktop.png"}
        ]
    });
    sqlx::query(
        "INSERT INTO design_variants \
         (id, study_id, round_id, variant_key, name, viewport, route, theme, position, status, \
          state, renderer_adapter, renderer_version, preview_artifact_id, screenshot_artifact_id, \
          metadata) \
         VALUES ($1, $2, $3, 'desktop', 'Desktop 1440', \
                 '{\"width\":1440,\"height\":900,\"device_scale_factor\":1.0}'::jsonb, '/', 'light', \
                 0, 'ready', 'ready', 'static-html', '0.1.0', $4, $5, $6)",
    )
    .bind(variant_id)
    .bind(study)
    .bind(round_id)
    .bind(preview_id)
    .bind(screenshot_id)
    .bind(sqlx::types::Json(metadata))
    .execute(&app.pool)
    .await
    .expect("variant insert");
    let auto_job_id: Uuid = auto_job.get("id");
    sqlx::query("UPDATE design_generation_jobs SET state = 'succeeded', finished_at = now(), updated_at = now() WHERE id = $1")
        .bind(auto_job_id)
        .execute(&app.pool)
        .await
        .expect("complete auto job");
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
    .bind(study)
    .execute(&app.pool)
    .await
    .expect("study variants ready");

    let activity_ready = send_json(
        &app,
        Method::GET,
        &design_url(project, "/activity"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        activity_ready.status,
        StatusCode::OK,
        "{}",
        activity_ready.text
    );
    assert_eq!(activity_ready.body["counts"]["awaiting_decision"], 1);
    assert_eq!(activity_ready.body["counts"]["new_variants_ready"], 1);
    assert_eq!(activity_ready.body["studies"][0]["awaiting_decision"], true);
    assert_eq!(activity_ready.body["studies"][0]["new_variants_ready"], 1);
    assert_eq!(activity_ready.body["studies"][0]["variant_count"], 1);

    let decision_body = CreateDesignDecisionRequest {
        expected_variant_revision: None,
        decision: DesignDecisionKind::ApproveVariant,
        variant_id: Some(
            atrium_contracts::ids::DesignVariantId::parse(&variant_id.to_string())
                .expect("variant id"),
        ),
        feedback: Some("Implement this variant.".to_owned()),
        expected_revision: None,
    };
    // CSRF required for session decisions.
    let missing_csrf = send_json(
        &app,
        Method::POST,
        &study_child_url(project, study, "/decisions"),
        member_session.read_headers(),
        Some(&p406::request_json(&decision_body)),
    )
    .await;
    missing_csrf.assert_error(StatusCode::FORBIDDEN, "csrf_failed");
    // Viewer role denied; PAT without design:decide denied; non-member/project isolation 404.
    let viewer_decide = decide(
        &app,
        viewer_session.mutation_headers(),
        project,
        study,
        &decision_body,
    )
    .await;
    viewer_decide.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let pat_write = create_pat(
        &app.pool,
        member,
        &[project],
        &["design:write"],
        false,
        "p908-pat-write",
    )
    .await;
    let write_decide = decide(
        &app,
        pat_headers(&pat_write),
        project,
        study,
        &decision_body,
    )
    .await;
    write_decide.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let foreign_decide = decide(
        &app,
        member_session.mutation_headers(),
        project_b,
        study,
        &decision_body,
    )
    .await;
    foreign_decide.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Human PAT with design:decide approves the variant: one queued implementation task + handoff.
    let pat_decide = create_pat(
        &app.pool,
        member,
        &[project],
        &["design:decide"],
        false,
        "p908-pat-decide",
    )
    .await;
    let approved = decide(
        &app,
        pat_headers(&pat_decide),
        project,
        study,
        &decision_body,
    )
    .await;
    assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);
    assert_eq!(approved.body["study"]["state"], "approved");
    let decision_id = Uuid::parse_str(
        approved.body["decision"]["id"]
            .as_str()
            .expect("decision id"),
    )
    .expect("decision uuid");
    let implementation_task_id = Uuid::parse_str(
        approved.body["implementation_task_id"]
            .as_str()
            .expect("implementation task id"),
    )
    .expect("task uuid");
    assert_eq!(
        approved.body["decision"]["implementation_task_id"],
        implementation_task_id.to_string()
    );
    assert_eq!(approved.body["decision"]["decided_via"], "pat");

    let task_row = sqlx::query(
        "SELECT kind, status, project_id, role_key, design_study_id, design_variant_id, \
                design_decision_id, design_handoff_id, design_review_refs, attempts_used \
         FROM tasks WHERE id = $1",
    )
    .bind(implementation_task_id)
    .fetch_one(&app.pool)
    .await
    .expect("implementation task row");
    assert_eq!(task_row.get::<String, _>("kind"), "implementation");
    assert_eq!(task_row.get::<String, _>("status"), "ready");
    assert_eq!(task_row.get::<Uuid, _>("project_id"), project);
    assert_eq!(
        task_row.get::<Option<String>, _>("role_key").as_deref(),
        Some("designer")
    );
    assert_eq!(
        task_row.get::<Option<Uuid>, _>("design_study_id"),
        Some(study)
    );
    assert_eq!(
        task_row.get::<Option<Uuid>, _>("design_variant_id"),
        Some(variant_id)
    );
    assert_eq!(
        task_row.get::<Option<Uuid>, _>("design_decision_id"),
        Some(decision_id)
    );
    let handoff_id = task_row
        .get::<Option<Uuid>, _>("design_handoff_id")
        .expect("handoff link");
    assert_eq!(task_row.get::<i32, _>("attempts_used"), 0);
    let review_refs: sqlx::types::Json<Value> = task_row.get("design_review_refs");
    let review_refs = review_refs.0;
    assert_eq!(review_refs["design_study_id"], study.to_string());
    assert_eq!(review_refs["design_variant_id"], variant_id.to_string());
    assert!(
        review_refs["artifact_refs"]
            .as_array()
            .expect("review refs")
            .iter()
            .any(|reference| reference["artifact_id"] == preview_id.to_string())
    );

    let handoff_row = sqlx::query(
        "SELECT study_id, variant_id, decision_id, implementation_task_id, pending_rebuild \
         FROM design_handoffs WHERE id = $1",
    )
    .bind(handoff_id)
    .fetch_one(&app.pool)
    .await
    .expect("handoff row");
    assert_eq!(handoff_row.get::<Uuid, _>("study_id"), study);
    assert_eq!(handoff_row.get::<Uuid, _>("variant_id"), variant_id);
    assert_eq!(handoff_row.get::<Uuid, _>("decision_id"), decision_id);
    assert_eq!(
        handoff_row.get::<Uuid, _>("implementation_task_id"),
        implementation_task_id
    );
    assert!(!handoff_row.get::<bool, _>("pending_rebuild"));
    let handoff_refs: Vec<(String, Uuid)> = sqlx::query_as(
        "SELECT role, artifact_id FROM design_handoff_references \
         WHERE handoff_id = $1 ORDER BY role ASC",
    )
    .bind(handoff_id)
    .fetch_all(&app.pool)
    .await
    .expect("handoff refs");
    assert_eq!(handoff_refs.len(), 2);
    assert!(
        handoff_refs
            .iter()
            .any(|(role, id)| role.as_str() == "preview" && *id == preview_id)
    );
    assert!(
        handoff_refs
            .iter()
            .any(|(role, id)| role.as_str() == "screenshot" && *id == screenshot_id)
    );

    let run_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' AND status = 'queued'",
    )
    .bind(implementation_task_id)
    .fetch_one(&app.pool)
    .await
    .expect("queued run task command");
    assert_eq!(run_commands, 1);
    let merge_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE project_id = $1 AND kind = 'merge_run'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("merge commands");
    assert_eq!(merge_commands, 0, "design handoff never enqueues a merge");
    let legacy_design_tasks: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM tasks WHERE project_id = $1 AND kind = 'design_study'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("design study tasks");
    assert_eq!(legacy_design_tasks, 0);
    let handoff_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'design.handoff.created'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("handoff audit");
    assert_eq!(handoff_audit, 1);
    let handoff_event: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'design.handoff_created'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("handoff event");
    assert_eq!(handoff_event, 1);

    // Duplicate approval is idempotent and creates no second task, handoff or command.
    let duplicate = decide(
        &app,
        pat_headers(&pat_decide),
        project,
        study,
        &decision_body,
    )
    .await;
    assert_eq!(duplicate.status, StatusCode::OK, "{}", duplicate.text);
    assert_eq!(
        duplicate.body["implementation_task_id"],
        implementation_task_id.to_string()
    );
    assert_eq!(duplicate.body["decision"]["id"], decision_id.to_string());
    let task_count_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM tasks WHERE project_id = $1 AND design_study_id = $2",
    )
    .bind(project)
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .expect("task count after duplicate");
    assert_eq!(task_count_after, 1);
    let handoff_count_after: i64 =
        sqlx::query_scalar("SELECT count(*) FROM design_handoffs WHERE study_id = $1")
            .bind(study)
            .fetch_one(&app.pool)
            .await
            .expect("handoff count after duplicate");
    assert_eq!(handoff_count_after, 1);
    let run_commands_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task'",
    )
    .bind(implementation_task_id)
    .fetch_one(&app.pool)
    .await
    .expect("run command count after duplicate");
    assert_eq!(run_commands_after, 1);
    // Project isolation: the study is not accessible/decidable through another project path.
    let isolated = send_json(
        &app,
        Method::GET,
        &study_url(project_b, study),
        member_session.read_headers(),
        None,
    )
    .await;
    isolated.assert_error(StatusCode::NOT_FOUND, "not_found");

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn cancelled_auto_generation_on_brief_edit_or_revision_is_not_failed_activity() {
    let Some(db) = migrated_test_db_or_skip(
        "cancelled_auto_generation_on_brief_edit_or_revision_is_not_failed_activity",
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

    let find_entry = |activity: &Value, study: Uuid| -> Value {
        activity["studies"]
            .as_array()
            .expect("activity studies")
            .iter()
            .find(|entry| entry["study_id"] == study.to_string())
            .cloned()
            .expect("activity study entry")
    };

    // Brief edit while automatic generation is active cancels the auto job; it is not a failure.
    let created_a = create_study(
        &app,
        &member_session,
        project,
        "Brief edit study",
        Some("Initial automatic generation brief."),
    )
    .await;
    assert_eq!(created_a.status, StatusCode::OK, "{}", created_a.text);
    let study_a = Uuid::parse_str(created_a.body["id"].as_str().expect("study id")).expect("uuid");
    let auto_job_a: Uuid = sqlx::query_scalar(
        "SELECT id FROM design_generation_jobs WHERE study_id = $1 AND state = 'queued'",
    )
    .bind(study_a)
    .fetch_one(&app.pool)
    .await
    .expect("queued auto job a");
    let edited = update_brief(
        &app,
        &member_session,
        project,
        study_a,
        json!({
            "title": "Brief edit study v2",
            "brief": "Edited brief while generation was active.",
            "expected_revision": 1,
        }),
        None,
    )
    .await;
    assert_eq!(edited.status, StatusCode::OK, "{}", edited.text);
    assert_eq!(edited.body["state"], "draft");
    assert_eq!(edited.body["status"], "draft");
    let job_a = sqlx::query(
        "SELECT state, failure_code, failure_class, command_id \
         FROM design_generation_jobs WHERE id = $1",
    )
    .bind(auto_job_a)
    .fetch_one(&app.pool)
    .await
    .expect("cancelled auto job a");
    assert_eq!(job_a.get::<String, _>("state"), "cancelled");
    assert_eq!(
        job_a.get::<Option<String>, _>("failure_code").as_deref(),
        Some("cancelled")
    );
    assert_eq!(job_a.get::<Option<Uuid>, _>("command_id"), None);

    let activity_a = send_json(
        &app,
        Method::GET,
        &design_url(project, "/activity"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(activity_a.status, StatusCode::OK, "{}", activity_a.text);
    assert_eq!(activity_a.body["counts"]["total"], 1);
    assert_eq!(activity_a.body["counts"]["failed"], 0);
    assert_eq!(activity_a.body["counts"]["rejected"], 0);
    assert_eq!(activity_a.body["counts"]["generating"], 0);
    assert_eq!(activity_a.body["counts"]["rendering"], 0);
    let entry_a = find_entry(&activity_a.body, study_a);
    assert_eq!(entry_a["state"], "draft");
    assert_eq!(entry_a["failed"], false);
    assert_eq!(entry_a["generating"], false);
    assert_eq!(entry_a["rendering"], false);
    assert_eq!(entry_a["latest_job_id"], auto_job_a.to_string());
    assert_eq!(entry_a["latest_job_state"], "cancelled");
    assert!(entry_a["failure_code"].is_null());
    assert!(entry_a["failure_class"].is_null());
    assert_eq!(entry_a["retryable"], false);

    // Request-revision while automatic generation is active cancels the auto job too, creates the
    // next round, and does not report/count the cancelled job as failed.
    let created_b = create_study(
        &app,
        &member_session,
        project,
        "Revision study",
        Some("Automatic generation brief to revise."),
    )
    .await;
    assert_eq!(created_b.status, StatusCode::OK, "{}", created_b.text);
    let study_b = Uuid::parse_str(created_b.body["id"].as_str().expect("study id")).expect("uuid");
    let auto_job_b: Uuid = sqlx::query_scalar(
        "SELECT id FROM design_generation_jobs WHERE study_id = $1 AND state = 'queued'",
    )
    .bind(study_b)
    .fetch_one(&app.pool)
    .await
    .expect("queued auto job b");
    let revision = decide(
        &app,
        member_session.mutation_headers(),
        project,
        study_b,
        &CreateDesignDecisionRequest {
            expected_variant_revision: None,
            decision: DesignDecisionKind::RequestRevision,
            variant_id: None,
            feedback: Some("Rework the layout while generation is active.".to_owned()),
            expected_revision: None,
        },
    )
    .await;
    assert_eq!(revision.status, StatusCode::OK, "{}", revision.text);
    assert_eq!(revision.body["study"]["state"], "revision_requested");
    assert_eq!(revision.body["study"]["status"], "brief_ready");
    let rounds: Vec<(i32, String)> = sqlx::query_as(
        "SELECT round_number, state FROM design_rounds WHERE study_id = $1 ORDER BY round_number ASC",
    )
    .bind(study_b)
    .fetch_all(&app.pool)
    .await
    .expect("revision rounds");
    assert_eq!(
        rounds,
        vec![(1, "superseded".to_owned()), (2, "brief_ready".to_owned())]
    );
    let job_b = sqlx::query(
        "SELECT state, failure_code, failure_class, command_id \
         FROM design_generation_jobs WHERE id = $1",
    )
    .bind(auto_job_b)
    .fetch_one(&app.pool)
    .await
    .expect("cancelled auto job b");
    assert_eq!(job_b.get::<String, _>("state"), "cancelled");
    assert_eq!(
        job_b.get::<Option<String>, _>("failure_code").as_deref(),
        Some("cancelled")
    );
    assert_eq!(job_b.get::<Option<Uuid>, _>("command_id"), None);

    let activity_b = send_json(
        &app,
        Method::GET,
        &design_url(project, "/activity"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(activity_b.status, StatusCode::OK, "{}", activity_b.text);
    assert_eq!(activity_b.body["counts"]["total"], 2);
    assert_eq!(activity_b.body["counts"]["failed"], 0);
    assert_eq!(activity_b.body["counts"]["rejected"], 0);
    assert_eq!(activity_b.body["counts"]["generating"], 0);
    assert_eq!(activity_b.body["counts"]["rendering"], 0);
    let entry_b = find_entry(&activity_b.body, study_b);
    assert_eq!(entry_b["state"], "revision_requested");
    assert_eq!(entry_b["failed"], false);
    assert_eq!(entry_b["generating"], false);
    assert_eq!(entry_b["rendering"], false);
    assert_eq!(entry_b["latest_job_id"], auto_job_b.to_string());
    assert_eq!(entry_b["latest_job_state"], "cancelled");
    assert!(entry_b["failure_code"].is_null());
    assert!(entry_b["failure_class"].is_null());
    assert_eq!(entry_b["retryable"], false);
    let entry_a_after = find_entry(&activity_b.body, study_a);
    assert_eq!(entry_a_after["failed"], false);
    assert!(entry_a_after["failure_code"].is_null());

    // An actually failed latest job is still reported and counted as failed.
    let created_c = create_study(
        &app,
        &member_session,
        project,
        "Failed generation study",
        Some("Automatic generation that fails."),
    )
    .await;
    assert_eq!(created_c.status, StatusCode::OK, "{}", created_c.text);
    let study_c = Uuid::parse_str(created_c.body["id"].as_str().expect("study id")).expect("uuid");
    sqlx::query(
        "UPDATE design_generation_jobs SET state = 'failed', failure_code = 'opencode_failed', \
         failure_class = 'task_attributable', retryable = true, finished_at = now(), updated_at = now() \
         WHERE study_id = $1",
    )
    .bind(study_c)
    .execute(&app.pool)
    .await
    .expect("mark auto job failed");
    sqlx::query(
        "UPDATE design_studies SET state = 'brief_approved', status = 'brief_ready', \
         updated_at = now() WHERE id = $1",
    )
    .bind(study_c)
    .execute(&app.pool)
    .await
    .expect("reset failed study state");
    let activity_c = send_json(
        &app,
        Method::GET,
        &design_url(project, "/activity"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(activity_c.status, StatusCode::OK, "{}", activity_c.text);
    assert_eq!(activity_c.body["counts"]["total"], 3);
    assert_eq!(activity_c.body["counts"]["failed"], 1);
    let entry_c = find_entry(&activity_c.body, study_c);
    assert_eq!(entry_c["failed"], true);
    assert_eq!(entry_c["latest_job_state"], "failed");
    assert_eq!(entry_c["failure_code"], "opencode_failed");
    assert_eq!(entry_c["failure_class"], "task_attributable");
    assert_eq!(entry_c["retryable"], true);
    assert_eq!(find_entry(&activity_c.body, study_a)["failed"], false);
    assert_eq!(find_entry(&activity_c.body, study_b)["failed"], false);

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn supervisor_trigger_reissues_missing_generation_request() {
    let Some(db) =
        migrated_test_db_or_skip("supervisor_trigger_reissues_missing_generation_request").await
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
        "Supervisor generation study",
        Some("Recover automatic generation."),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let study = Uuid::parse_str(created.body["id"].as_str().expect("study id")).expect("uuid");
    sqlx::query(
        "UPDATE design_generation_jobs SET state = 'cancelled', failure_class = 'infrastructure', \
         failure_code = 'cancelled', finished_at = now(), updated_at = now() WHERE study_id = $1",
    )
    .bind(study)
    .execute(&app.pool)
    .await
    .expect("cancel auto job");
    sqlx::query(
        "UPDATE worker_commands SET status = 'cancelled', finished_at = now(), updated_at = now() \
         WHERE id IN (SELECT command_id FROM design_generation_jobs WHERE study_id = $1)",
    )
    .bind(study)
    .execute(&app.pool)
    .await
    .expect("cancel auto command");
    let active_before: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM design_generation_jobs WHERE study_id = $1 AND state IN ('queued', 'running')",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .expect("active before");
    assert_eq!(active_before, 0);
    SupervisorService::new(app.pool.clone())
        .tick(OffsetDateTime::now_utc())
        .await
        .expect("supervisor tick");
    let active_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM design_generation_jobs WHERE study_id = $1 AND state IN ('queued', 'running')",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .expect("active after");
    assert_eq!(active_after, 1);
    let commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands c JOIN design_generation_jobs j ON j.command_id = c.id \
         WHERE j.study_id = $1 AND c.kind = 'design.generate' AND c.status = 'queued' AND c.task_id IS NULL",
    )
    .bind(study)
    .fetch_one(&app.pool)
    .await
    .expect("queued design command");
    assert_eq!(commands, 1);
    db.cleanup().await.expect("cleanup");
}

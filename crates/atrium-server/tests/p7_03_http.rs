//! P7-03 HTTP/API integration tests (real Postgres): admin auth matrix, PAT scopes/read-only,
//! CSRF, agent-token denial, typed reasons/validation, idempotency, audit/event redaction,
//! loop actions + claim gating, stuck-run recover/retry, worker/token/session revocations and
//! backup verify/restore-drill-plan actions.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::unreadable_literal
)]

mod p7_03_support;
mod support;

use atrium_contracts::domain::{FailureReason, RunStatus, TaskStatus};
use atrium_contracts::ops::ProjectLoopState;
use atrium_contracts::ops_actions::{
    OpsBackupVerifyResponse, OpsLoopActionResponse, OpsReasonedActionRequest,
    OpsRestoreDrillPlanResponse, OpsRunActionRequest, OpsRunActionResponse,
};
use atrium_contracts::scopes::Scope;
use atrium_server::queue::{
    ClaimContext, CommandCompletionStatus, CommandKind, CompleteCommandRequest, NoopCompletionHook,
    QueueActor, QueueError, QueueService,
};
use atrium_server::supervisor::SupervisorService;
use atrium_server::tokens::pat_scope_selection_valid;
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use serde_json::{Value, json};
use sqlx::Row;
use sqlx::types::Json;
use uuid::Uuid;

use p7_03_support::{
    TestApp, add_membership, bearer_headers, create_agent_token, create_pat, dt, insert_artifact,
    login, seed_account, seed_command, seed_project, seed_run, seed_task, seed_worker, send_json,
};
use support::db::migrated_test_db_or_skip;

const NOW: &str = "2026-12-15T12:35:00.000Z";

fn now() -> time::OffsetDateTime {
    dt(NOW)
}

fn reason_body(reason: &str) -> Value {
    json!({ "reason_code": reason })
}

async fn audit_rows(pool: &sqlx::PgPool, action: &str) -> Vec<Value> {
    let rows = sqlx::query(
        "SELECT actor_type, actor_id, actor_account_id, actor_token_id, project_id, action, \
                target_type, target_id, outcome, request_id, metadata \
         FROM audit_events WHERE action = $1 ORDER BY seq ASC",
    )
    .bind(action)
    .fetch_all(pool)
    .await
    .expect("audit rows");
    rows.iter()
        .map(|row| {
            let metadata: Json<Value> = row.try_get("metadata").expect("metadata");
            json!({
                "actor_type": row.try_get::<String, _>("actor_type").expect("actor_type"),
                "actor_id": row.try_get::<Option<Uuid>, _>("actor_id").expect("actor_id").map(|v| v.to_string()),
                "actor_account_id": row.try_get::<Option<Uuid>, _>("actor_account_id").expect("account").map(|v| v.to_string()),
                "actor_token_id": row.try_get::<Option<Uuid>, _>("actor_token_id").expect("token").map(|v| v.to_string()),
                "project_id": row.try_get::<Option<Uuid>, _>("project_id").expect("project").map(|v| v.to_string()),
                "target_type": row.try_get::<Option<String>, _>("target_type").expect("target_type"),
                "target_id": row.try_get::<Option<Uuid>, _>("target_id").expect("target_id").map(|v| v.to_string()),
                "outcome": row.try_get::<String, _>("outcome").expect("outcome"),
                "request_id": row.try_get::<Option<Uuid>, _>("request_id").expect("request_id").map(|v| v.to_string()),
                "metadata": metadata.0,
            })
        })
        .collect()
}

async fn event_payloads(pool: &sqlx::PgPool, event_type: &str) -> Vec<Value> {
    let rows = sqlx::query("SELECT payload FROM events WHERE type = $1 ORDER BY seq ASC")
        .bind(event_type)
        .fetch_all(pool)
        .await
        .expect("events");
    rows.iter()
        .map(|row| {
            let payload: Json<Value> = row.try_get("payload").expect("payload");
            payload.0
        })
        .collect()
}

fn claim_ctx(worker: Uuid, project: Uuid, at: time::OffsetDateTime) -> ClaimContext {
    ClaimContext {
        worker_id: worker,
        allowed_project_ids: vec![project],
        supported_kinds: vec![CommandKind::RunTask],
        available_slots: 1,
        now: at,
    }
}

#[tokio::test]
async fn ops_actions_auth_matrix_validation_idempotency_audit_and_loop_controls() {
    let Some(db) = migrated_test_db_or_skip(
        "ops_actions_auth_matrix_validation_idempotency_audit_and_loop_controls",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "p703-owner@example.test", "owner").await;
    let admin = seed_account(&app.pool, "p703-admin@example.test", "admin").await;
    let manager_account = seed_account(&app.pool, "p703-manager@example.test", "member").await;
    let member_account = seed_account(&app.pool, "p703-member@example.test", "member").await;
    let viewer = seed_account(&app.pool, "p703-viewer@example.test", "member").await;
    let project = seed_project(&app.pool, "p703-loop", "P703 Loop Project", owner).await;
    let archived = seed_project(&app.pool, "p703-archived", "P703 Archived", owner).await;
    add_membership(&app.pool, project, manager_account, "manager", owner).await;
    add_membership(&app.pool, project, member_account, "member", owner).await;
    add_membership(&app.pool, project, viewer, "viewer", owner).await;
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(archived)
        .execute(&app.pool)
        .await
        .expect("archive project");
    let owner_session = login(&app, "p703-owner@example.test").await;
    let _admin_session = login(&app, "p703-admin@example.test").await;
    let manager_session = login(&app, "p703-manager@example.test").await;
    let member_session = login(&app, "p703-member@example.test").await;
    let viewer_session = login(&app, "p703-viewer@example.test").await;
    let pause_path = format!("/api/v1/ops/actions/loops/{project}/pause");
    let resume_path = format!("/api/v1/ops/actions/loops/{project}/resume");
    let drain_path = format!("/api/v1/ops/actions/loops/{project}/drain");

    // Unauthenticated -> 401 envelope.
    let response = send_json(
        &app,
        Method::POST,
        &pause_path,
        HeaderMap::new(),
        Some(&reason_body("maintenance")),
    )
    .await;
    response.assert_error(StatusCode::UNAUTHORIZED, "auth_required");

    // Agent token denied on Ops routes (403 insufficient_scope) and audited.
    let (agent_token, _agent_id) =
        create_agent_token(&app.pool, owner, &[project], &["worker:claim"], None).await;
    let response = send_json(
        &app,
        Method::POST,
        &pause_path,
        bearer_headers(&agent_token),
        Some(&reason_body("maintenance")),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    assert_ne!(
        audit_rows(&app.pool, "agent_token.route_denied")
            .await
            .len(),
        0
    );

    // Non-admin sessions get 403 forbidden consistently.
    for session in [&manager_session, &member_session, &viewer_session] {
        let response = send_json(
            &app,
            Method::POST,
            &pause_path,
            session.mutation_headers(),
            Some(&reason_body("maintenance")),
        )
        .await;
        response.assert_error(StatusCode::FORBIDDEN, "forbidden");
    }
    let denied_rows = audit_rows(&app.pool, "ops.action_denied").await;
    assert!(denied_rows.len() >= 3);
    assert!(denied_rows.iter().all(|row| row["outcome"] == "denied"
        && row["metadata"]["attempted_action"] == "ops.loop_paused"));

    // Non-admin session cannot list loops either.
    let response = send_json(
        &app,
        Method::GET,
        "/api/v1/ops/loops",
        member_session.read_headers(),
        None,
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "forbidden");

    // PAT scope matrix.
    let (pat_read, _) =
        create_pat(&app.pool, admin, &[], &["ops:read"], false, "p703 ops read").await;
    let (pat_read_only, _) = create_pat(
        &app.pool,
        admin,
        &[],
        &["ops:read"],
        true,
        "p703 ops read ro",
    )
    .await;
    let (pat_action, pat_action_id) = create_pat(
        &app.pool,
        admin,
        &[],
        &["ops:action"],
        false,
        "p703 ops action",
    )
    .await;
    let (pat_action_ro, _) = create_pat(
        &app.pool,
        admin,
        &[],
        &["ops:action"],
        true,
        "p703 ops action ro",
    )
    .await;
    let (pat_admin, _) = create_pat(
        &app.pool,
        owner,
        &[],
        &["ops:admin"],
        false,
        "p703 ops admin",
    )
    .await;
    let (pat_project, _) = create_pat(
        &app.pool,
        admin,
        &[project],
        &["project:read"],
        false,
        "p703 project only",
    )
    .await;
    let action_scope = Scope::parse("ops:action").expect("scope");
    assert!(pat_scope_selection_valid(&[action_scope]));
    assert!(Scope::parse("ops:action").expect("scope").is_known());

    // GET loops: ops:read (including read-only) and ops:admin allowed; other PATs denied scope.
    for token in [&pat_read, &pat_read_only, &pat_admin] {
        let response = send_json(
            &app,
            Method::GET,
            "/api/v1/ops/loops",
            bearer_headers(token),
            None,
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(response.body["items"][0]["project_id"], project.to_string());
        assert_eq!(response.body["items"][0]["state"], "active");
    }
    let response = send_json(
        &app,
        Method::GET,
        "/api/v1/ops/loops",
        bearer_headers(&pat_project),
        None,
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Mutations: ops:read only, read-only PAT, project scope PAT denied.
    for token in [&pat_read, &pat_read_only, &pat_action_ro, &pat_project] {
        let response = send_json(
            &app,
            Method::POST,
            &pause_path,
            bearer_headers(token),
            Some(&reason_body("maintenance")),
        )
        .await;
        response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    }
    // PAT with ops:action and PAT with ops:admin are allowed.
    let response = send_json(
        &app,
        Method::POST,
        &resume_path,
        bearer_headers(&pat_action),
        Some(&reason_body("maintenance")),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["replayed"], true);
    let response = send_json(
        &app,
        Method::POST,
        &resume_path,
        bearer_headers(&pat_admin),
        Some(&reason_body("maintenance")),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);

    // Cookie mutations require CSRF.
    let response = send_json(
        &app,
        Method::POST,
        &pause_path,
        owner_session.read_headers(),
        Some(&reason_body("maintenance")),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "csrf_failed");
    let mut bad_csrf = owner_session.mutation_headers();
    bad_csrf.insert(
        HeaderName::from_static("x-csrf-token"),
        HeaderValue::from_static("wrong-csrf"),
    );
    let response = send_json(
        &app,
        Method::POST,
        &pause_path,
        bad_csrf,
        Some(&reason_body("maintenance")),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "csrf_failed");

    // Body validation: missing reason, unknown field, invalid enum, note limits/control chars.
    let response = send_json(
        &app,
        Method::POST,
        &pause_path,
        owner_session.mutation_headers(),
        Some(&json!({ "note": "missing reason" })),
    )
    .await;
    response.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let response = send_json(
        &app,
        Method::POST,
        &pause_path,
        owner_session.mutation_headers(),
        Some(&json!({ "reason_code": "maintenance", "force": true })),
    )
    .await;
    response.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let response = send_json(
        &app,
        Method::POST,
        &pause_path,
        owner_session.mutation_headers(),
        Some(&reason_body("not_a_reason")),
    )
    .await;
    response.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let response = send_json(
        &app,
        Method::POST,
        &pause_path,
        owner_session.mutation_headers(),
        Some(&json!({ "reason_code": "maintenance", "note": "x".repeat(501) })),
    )
    .await;
    response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        response.body["error"]["details"]["issues"][0]["path"],
        "/note"
    );
    let response = send_json(
        &app,
        Method::POST,
        &pause_path,
        owner_session.mutation_headers(),
        Some(&json!({ "reason_code": "maintenance", "note": "bad\nnote" })),
    )
    .await;
    response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    // Archived/unknown project conflicts.
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/loops/{archived}/pause"),
        owner_session.mutation_headers(),
        Some(&reason_body("maintenance")),
    )
    .await;
    response.assert_error(StatusCode::CONFLICT, "conflict");
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/loops/{}/pause", Uuid::now_v7()),
        owner_session.mutation_headers(),
        Some(&reason_body("maintenance")),
    )
    .await;
    response.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Successful pause with typed reason + note + redaction of injected fake secrets.
    let fake_secret_note = "incident token atr_pat_TEST_p703leak password=TEST_p703secret";
    let request_id = Uuid::now_v7();
    let mut headers = owner_session.mutation_headers();
    headers.insert(
        HeaderName::from_static("x-request-id"),
        HeaderValue::from_str(&request_id.to_string()).expect("request id header"),
    );
    let response = send_json(
        &app,
        Method::POST,
        &pause_path,
        headers,
        Some(&json!({
            "reason_code": "maintenance",
            "note": fake_secret_note,
            "expected_revision": 1
        })),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let parsed: OpsLoopActionResponse =
        serde_json::from_value(response.body.clone()).expect("loop response");
    assert_eq!(
        parsed.action,
        atrium_contracts::ops_actions::OpsLoopActionKind::Pause
    );
    assert_eq!(parsed.state, ProjectLoopState::Paused);
    assert_eq!(parsed.revision, 2);
    assert!(!parsed.replayed);
    assert_eq!(parsed.project_id.as_uuid(), project);
    assert_eq!(response.request_id(), request_id);
    assert!(!response.text.contains("atr_pat_TEST_p703leak"));
    assert!(!response.text.contains("TEST_p703secret"));
    let loop_state: String =
        sqlx::query_scalar("SELECT state FROM project_loops WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("loop state");
    assert_eq!(loop_state, "paused");

    // Audit row carries actor/target/outcome/request_id/reason and redacted note.
    let audits = audit_rows(&app.pool, "ops.loop_paused").await;
    let audit = audits
        .iter()
        .find(|row| row["metadata"]["replayed"] == false)
        .expect("executed pause audit");
    assert_eq!(audit["actor_account_id"], owner.to_string());
    assert_eq!(audit["actor_type"], "user");
    assert_eq!(audit["target_type"], "project_loop");
    assert_eq!(audit["target_id"], project.to_string());
    assert_eq!(audit["project_id"], project.to_string());
    assert_eq!(audit["outcome"], "success");
    assert_eq!(audit["request_id"], request_id.to_string());
    assert_eq!(audit["metadata"]["reason_code"], "maintenance");
    assert_eq!(audit["metadata"]["operation"], "pause");
    let audit_text = serde_json::to_string(audit).expect("audit json");
    assert!(!audit_text.contains("atr_pat_TEST_p703leak"));
    assert!(!audit_text.contains("TEST_p703secret"));
    let events = event_payloads(&app.pool, "ops.action_performed").await;
    let event = events.last().expect("ops event");
    assert_eq!(event["reason_code"], "maintenance");
    assert_eq!(event["target_kind"], "project_loop");
    assert_eq!(event["target_id"], project.to_string());
    let event_text = serde_json::to_string(event).expect("event json");
    assert!(!event_text.contains("atr_pat_TEST_p703leak"));
    assert!(!event_text.contains("TEST_p703secret"));
    let loop_events = event_payloads(&app.pool, "loop.updated").await;
    assert!(
        loop_events
            .iter()
            .any(|payload| payload["state"] == "paused")
    );

    // Semantic idempotent replay (same state) returns replayed=true without revision bump.
    let response = send_json(
        &app,
        Method::POST,
        &pause_path,
        owner_session.mutation_headers(),
        Some(&reason_body("maintenance")),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let replayed: OpsLoopActionResponse =
        serde_json::from_value(response.body.clone()).expect("replay response");
    assert!(replayed.replayed);
    assert_eq!(replayed.revision, 2);

    // Idempotency-Key returns first response verbatim with replay header; different body conflicts.
    let key = Uuid::now_v7().to_string();
    let mut idem_headers = owner_session.mutation_headers();
    idem_headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_str(&key).expect("idem header"),
    );
    let body = json!({ "reason_code": "deploy", "note": "resume for deploy" });
    let first = send_json(
        &app,
        Method::POST,
        &resume_path,
        idem_headers.clone(),
        Some(&body),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    assert_eq!(first.body["state"], "active");
    assert_eq!(first.body["replayed"], false);
    let first_value = first.body.clone();
    let second = send_json(
        &app,
        Method::POST,
        &resume_path,
        idem_headers.clone(),
        Some(&body),
    )
    .await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.text);
    assert_eq!(second.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(second.body, first_value);
    let resumed_audits = audit_rows(&app.pool, "ops.loop_resumed").await;
    let executed_resume = resumed_audits
        .iter()
        .filter(|row| row["metadata"]["replayed"] == false)
        .count();
    assert_eq!(executed_resume, 1);
    let conflict = send_json(
        &app,
        Method::POST,
        &resume_path,
        idem_headers,
        Some(&json!({ "reason_code": "other" })),
    )
    .await;
    conflict.assert_error(StatusCode::CONFLICT, "idempotency_conflict");

    // Expected revision conflict.
    let response = send_json(
        &app,
        Method::POST,
        &drain_path,
        owner_session.mutation_headers(),
        Some(&json!({ "reason_code": "deploy", "expected_revision": 1 })),
    )
    .await;
    response.assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(response.body["error"]["details"]["revision"], 3);

    // PAT actor token id is audited (id only, never hash/plaintext).
    let action_audits = audit_rows(&app.pool, "ops.loop_resumed").await;
    let pat_audit = action_audits
        .iter()
        .find(|row| row["actor_token_id"] == pat_action_id.to_string())
        .expect("pat actor audit");
    let text = serde_json::to_string(pat_audit).expect("pat audit json");
    assert!(!text.contains(&pat_action));
    assert!(!text.contains("token_hash"));
    assert!(
        action_audits
            .iter()
            .any(|row| row["actor_account_id"] == owner.to_string())
    );

    drop(app);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn loop_controls_drive_claim_gating_drain_and_completion_real_db() {
    let Some(db) =
        migrated_test_db_or_skip("loop_controls_drive_claim_gating_drain_and_completion_real_db")
            .await
    else {
        return;
    };
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "p703-loop-owner2@example.test", "owner").await;
    let owner_session = login(&app, "p703-loop-owner2@example.test").await;
    let project = seed_project(&app.pool, "p703-gating", "P703 Gating", owner).await;
    let worker = seed_worker(&app.pool, "p703-gating-worker").await;
    let queue = QueueService::new(app.pool.clone());

    let task1 = seed_task(&app.pool, project, "Task one", "ready", 0, 0, 3, 3).await;
    let enqueue1 = queue
        .enqueue_run_task(&atrium_server::queue::EnqueueRunTaskRequest {
            task_id: task1,
            idempotency_key: None,
            payload: json!({}),
            priority: None,
            actor: QueueActor::User(owner),
            now: now(),
        })
        .await
        .expect("enqueue task1");

    // Pause via Ops action blocks claims.
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/loops/{project}/pause"),
        owner_session.mutation_headers(),
        Some(&json!({ "reason_code": "incident", "note": "halt claims" })),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["state"], "paused");
    assert_eq!(response.body["counts"]["queued"], 1);
    assert_eq!(response.body["counts"]["ready"], 1);
    assert!(
        queue
            .claim_next(&claim_ctx(worker, project, now()))
            .await
            .expect("claim")
            .is_none(),
        "paused loop must not claim"
    );
    let command_status: String =
        sqlx::query_scalar("SELECT status FROM worker_commands WHERE id = $1")
            .bind(enqueue1.command.id)
            .fetch_one(&app.pool)
            .await
            .expect("command status");
    assert_eq!(command_status, "queued");

    // Resume via Ops action allows the claim.
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/loops/{project}/resume"),
        owner_session.mutation_headers(),
        Some(&reason_body("deploy")),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["state"], "active");
    let claimed1 = queue
        .claim_next(&claim_ctx(worker, project, now()))
        .await
        .expect("claim")
        .expect("claim during active loop");
    assert_eq!(claimed1.command.id, enqueue1.command.id);
    let attempts_after_claim: i32 =
        sqlx::query_scalar("SELECT attempts_used FROM tasks WHERE id = $1")
            .bind(task1)
            .fetch_one(&app.pool)
            .await
            .expect("attempts");
    assert_eq!(attempts_after_claim, 1);

    // Queue a second task, then drain: new claims blocked, active lease can finish.
    let task2 = seed_task(&app.pool, project, "Task two", "ready", 0, 0, 3, 3).await;
    let enqueue2 = queue
        .enqueue_run_task(&atrium_server::queue::EnqueueRunTaskRequest {
            task_id: task2,
            idempotency_key: None,
            payload: json!({}),
            priority: None,
            actor: QueueActor::User(owner),
            now: now(),
        })
        .await
        .expect("enqueue task2");
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/loops/{project}/drain"),
        owner_session.mutation_headers(),
        Some(&reason_body("deploy")),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["state"], "draining");
    assert_eq!(response.body["counts"]["running"], 1);
    assert!(
        queue
            .claim_next(&claim_ctx(worker, project, now()))
            .await
            .expect("claim")
            .is_none(),
        "draining loop must not claim new work"
    );
    let drains_row = sqlx::query(
        "SELECT active_leases, drained_at FROM supervisor_project_drains WHERE project_id = $1",
    )
    .bind(project)
    .fetch_optional(&app.pool)
    .await
    .expect("drain row")
    .expect("drain bookkeeping");
    assert_eq!(drains_row.get::<i32, _>("active_leases"), 1);
    assert!(
        drains_row
            .get::<Option<time::OffsetDateTime>, _>("drained_at")
            .is_none()
    );

    // Complete the active command through the real queue completion path; drain then completes.
    let complete = CompleteCommandRequest {
        command_id: claimed1.command.id,
        worker_id: worker,
        lease_id: claimed1.lease_id,
        lease_token: claimed1.lease_token.clone(),
        idempotency_key: Some(claimed1.command.idempotency_key.clone()),
        status: CommandCompletionStatus::Succeeded,
        result: Some(json!({ "summary": "done" })),
        error: None,
        usage: None,
        artifacts: Vec::new(),
        started_at: claimed1.command.started_at.or(Some(now())),
        finished_at: Some(now()),
        now: now(),
    };
    queue
        .complete_command(&complete, &NoopCompletionHook)
        .await
        .expect("complete active command");
    let drained = SupervisorService::new(app.pool.clone())
        .evaluate_project_drain(project, now())
        .await
        .expect("evaluate drain");
    assert!(
        drained.is_some(),
        "drain should complete with zero active leases"
    );
    assert_ne!(
        event_payloads(&app.pool, "supervisor.project_drained")
            .await
            .len(),
        0
    );

    // Resume re-enables claims for the second task.
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/loops/{project}/resume"),
        owner_session.mutation_headers(),
        Some(&reason_body("deploy")),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["state"], "active");
    let claimed2 = queue
        .claim_next(&claim_ctx(worker, project, now()))
        .await
        .expect("claim")
        .expect("claim task2 after resume");
    assert_eq!(claimed2.command.id, enqueue2.command.id);

    // GET loops reflects state/counts.
    let response = send_json(
        &app,
        Method::GET,
        "/api/v1/ops/loops",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["items"][0]["state"], "active");
    assert_eq!(response.body["items"][0]["counts"]["queued"], 0);
    assert!(
        response.body["items"][0]["counts"]["running"]
            .as_u64()
            .unwrap_or(0)
            >= 1
    );

    drop(app);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn retry_revalidates_its_session_before_committing_the_admission() {
    revoked_during_run_action(false).await;
}

#[tokio::test]
async fn recovery_revalidates_its_ops_token_before_committing_the_refund() {
    revoked_during_run_action(true).await;
}

async fn revoked_during_run_action(recover: bool) {
    let Some(db) = migrated_test_db_or_skip("ops_run_revoked").await else {
        return;
    };
    let app = TestApp::new(&db, now());
    let pool = &app.pool;
    let owner = seed_account(pool, "ops@example.test", "owner").await;
    let project = seed_project(pool, "ops", "Ops", owner).await;
    let worker = seed_worker(pool, "ops").await;
    let (action, status) = if recover {
        ("recover", "running")
    } else {
        ("retry", "blocked")
    };
    let task = seed_task(pool, project, "Interrupted", status, 1, 0, 3, 3).await;
    let (run, mut headers, token) = if recover {
        let run = seed_run(pool, task, Some(worker), "running", None, None).await;
        seed_command(
            pool,
            project,
            task,
            Some(run),
            Some(worker),
            "running",
            Some(now() - time::Duration::minutes(1)),
            Some(&"a".repeat(64)),
        )
        .await;
        let (pat, id) = create_pat(pool, owner, &[], &["ops:action"], false, "run recovery").await;
        (run, bearer_headers(&pat), Some(id))
    } else {
        let run = seed_run(
            pool,
            task,
            Some(worker),
            "failed",
            Some("task_attributable"),
            Some("verify_failed"),
        )
        .await;
        (
            run,
            login(&app, "ops@example.test").await.mutation_headers(),
            None,
        )
    };
    headers.insert("idempotency-key", "retry-after-revocation".parse().unwrap());
    let path = format!("/api/v1/ops/actions/runs/{run}/{action}");
    let body = reason_body("incident");
    let response = support::db::during_write(
        pool,
        "audit_events",
        send_json(&app, Method::POST, &path, headers.clone(), Some(&body)),
        async {
            if let Some(id) = token {
                sqlx::query(
                    "UPDATE personal_access_tokens SET revoked_at=now() WHERE id=$1 RETURNING id",
                )
                .bind(id)
                .fetch_one(pool)
                .await
                .unwrap();
            } else {
                sqlx::query(
                    "UPDATE sessions SET revoked_at=now() WHERE account_id=$1 RETURNING id",
                )
                .bind(owner)
                .fetch_one(pool)
                .await
                .unwrap();
            }
        },
    )
    .await;
    response.assert_error(
        StatusCode::UNAUTHORIZED,
        if recover {
            "invalid_token"
        } else {
            "session_expired"
        },
    );
    let intact:bool=sqlx::query_scalar("SELECT status=$2 AND revision=1 AND attempts_used=1 AND infra_attempts=0 AND
        NOT EXISTS(SELECT FROM worker_commands WHERE task_id=$1 AND status<>'running') AND
        NOT EXISTS(SELECT FROM knowledge_idempotency_keys) AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=$1)
        FROM tasks WHERE id=$1").bind(task).bind(status).fetch_one(pool).await.unwrap();
    assert!(intact);
    let (fresh, _) = create_pat(pool, owner, &[], &["ops:admin"], false, "resubmitted").await;
    let mut again = bearer_headers(&fresh);
    again.insert("idempotency-key", "retry-after-revocation".parse().unwrap());
    for replay in [false, true] {
        let result = send_json(&app, Method::POST, &path, again.clone(), Some(&body)).await;
        assert_eq!(result.status, StatusCode::OK, "{}", result.text);
        assert_eq!(
            result.header("x-atrium-idempotent-replay"),
            replay.then_some("true")
        );
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn recover_checks_the_run_revision_after_waiting_for_the_lease() {
    check_concurrent_run_edit(true).await;
}

#[tokio::test]
async fn retry_checks_the_run_revision_after_waiting_for_the_task() {
    check_concurrent_run_edit(false).await;
}

async fn check_concurrent_run_edit(recover: bool) {
    let Some(db) = migrated_test_db_or_skip("p703_stale_run").await else {
        return;
    };
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let session = login(&app, "owner@example.test").await;
    let project = seed_project(&app.pool, "ops-lock", "Ops Lock", owner).await;
    let worker = seed_worker(&app.pool, "ops-lock").await;
    let (action, status) = if recover {
        ("recover", "running")
    } else {
        ("retry", "blocked")
    };
    let task = seed_task(
        &app.pool,
        project,
        "Changed during recovery",
        status,
        1,
        0,
        3,
        3,
    )
    .await;
    let run = if recover {
        seed_run(&app.pool, task, Some(worker), "running", None, None).await
    } else {
        seed_run(
            &app.pool,
            task,
            Some(worker),
            "failed",
            Some("task_attributable"),
            Some("verify_failed"),
        )
        .await
    };
    let mut edit = app.pool.begin().await.unwrap();
    let wait = if recover {
        let cmd = seed_command(
            &app.pool,
            project,
            task,
            Some(run),
            Some(worker),
            "running",
            Some(now() - time::Duration::minutes(1)),
            Some(&"a".repeat(64)),
        )
        .await;
        sqlx::query("SELECT id FROM worker_commands WHERE id=$1 FOR UPDATE")
            .bind(cmd)
            .fetch_one(edit.as_mut())
            .await
            .unwrap();
        "FROM worker_commands"
    } else {
        sqlx::query("SELECT id FROM tasks WHERE id=$1 FOR UPDATE")
            .bind(task)
            .fetch_one(edit.as_mut())
            .await
            .unwrap();
        "FROM tasks"
    };
    sqlx::query("UPDATE runs SET revision=revision+1 WHERE id=$1")
        .bind(run)
        .execute(edit.as_mut())
        .await
        .unwrap();
    let path = format!("/api/v1/ops/actions/runs/{run}/{action}");
    let body =
        json!({"reason_code":"incident","expected_run_revision":1,"expected_task_revision":1});
    let request = send_json(
        &app,
        Method::POST,
        &path,
        session.mutation_headers(),
        Some(&body),
    );
    tokio::pin!(request);
    tokio::select! {
        response=&mut request => panic!("operation skipped lock: {}",response.text),
        ()=support::db::wait_for_lock_wait(&app.pool,wait,Some(false),"Ops action")=>{}
    }
    edit.commit().await.unwrap();
    let response = request.await;
    response.assert_error(StatusCode::CONFLICT, "revision_conflict");
    let untouched:bool=sqlx::query_scalar(
        "SELECT t.status=$3 AND t.revision=1 AND t.attempts_used=1 AND t.infra_attempts=0 AND r.revision=2
         AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id)
         AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=t.id AND status<>'running')
         FROM tasks t JOIN runs r ON r.task_id=t.id WHERE t.id=$1 AND r.id=$2"
    ).bind(task).bind(run).bind(status).fetch_one(&app.pool).await.unwrap();
    assert!(untouched);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn stuck_run_recover_and_retry_actions_use_real_queue_rules() {
    let Some(db) =
        migrated_test_db_or_skip("stuck_run_recover_and_retry_actions_use_real_queue_rules").await
    else {
        return;
    };
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "p703-run-owner@example.test", "owner").await;
    let owner_session = login(&app, "p703-run-owner@example.test").await;
    let project = seed_project(&app.pool, "p703-runs", "P703 Runs", owner).await;
    let archived = seed_project(&app.pool, "p703-runs-arch", "P703 Archived", owner).await;
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(archived)
        .execute(&app.pool)
        .await
        .expect("archive");
    let worker = seed_worker(&app.pool, "p703-run-worker").await;

    // 1. Expired lease stuck run -> recover reconciles without consuming the agent attempt.
    let task1 = seed_task(&app.pool, project, "Stuck expired", "running", 1, 0, 3, 3).await;
    let run1 = seed_run(&app.pool, task1, Some(worker), "running", None, None).await;
    let old_cmd = seed_command(
        &app.pool,
        project,
        task1,
        Some(run1),
        Some(worker),
        "running",
        Some(now() - time::Duration::seconds(30)),
        Some(&"a".repeat(64)),
    )
    .await;
    let response = support::db::with_project_reader(
        &app.pool,
        project,
        task1,
        send_json(
            &app,
            Method::POST,
            &format!("/api/v1/ops/actions/runs/{run1}/recover"),
            owner_session.mutation_headers(),
            Some(&json!({
                "reason_code": "stuck_lease",
                "note": "expired worker lease",
                "expected_run_revision": 1
            })),
        ),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let parsed: OpsRunActionResponse =
        serde_json::from_value(response.body.clone()).expect("recover response");
    assert_eq!(
        parsed.action,
        atrium_contracts::ops_actions::OpsRunActionKind::Recover
    );
    assert_eq!(parsed.run_status, RunStatus::Failed);
    assert_eq!(parsed.failure_reason, Some(FailureReason::LeaseExpired));
    assert_eq!(parsed.task_status, TaskStatus::Ready);
    assert_eq!(parsed.attempts_used, 0);
    assert_eq!(parsed.infra_attempts, 1);
    assert!(!parsed.replayed);
    let new_command_id = parsed
        .new_command_id
        .expect("replacement command")
        .as_uuid();
    let run_row =
        sqlx::query("SELECT status, failure_class, failure_reason FROM runs WHERE id = $1")
            .bind(run1)
            .fetch_one(&app.pool)
            .await
            .expect("run row");
    assert_eq!(run_row.get::<String, _>("status"), "failed");
    assert_eq!(
        run_row.get::<Option<String>, _>("failure_class").as_deref(),
        Some("infrastructure")
    );
    assert_eq!(
        run_row
            .get::<Option<String>, _>("failure_reason")
            .as_deref(),
        Some("lease_expired")
    );
    let task_row =
        sqlx::query("SELECT status, attempts_used, infra_attempts FROM tasks WHERE id = $1")
            .bind(task1)
            .fetch_one(&app.pool)
            .await
            .expect("task row");
    assert_eq!(task_row.get::<String, _>("status"), "ready");
    assert_eq!(task_row.get::<i32, _>("attempts_used"), 0);
    assert_eq!(task_row.get::<i32, _>("infra_attempts"), 1);
    let old_status: String = sqlx::query_scalar("SELECT status FROM worker_commands WHERE id = $1")
        .bind(old_cmd)
        .fetch_one(&app.pool)
        .await
        .expect("old command status");
    assert_eq!(old_status, "failed");
    let new_status: String = sqlx::query_scalar("SELECT status FROM worker_commands WHERE id = $1")
        .bind(new_command_id)
        .fetch_one(&app.pool)
        .await
        .expect("new command status");
    assert_eq!(new_status, "queued");

    let audit = audit_rows(&app.pool, "ops.run_recovered")
        .await
        .into_iter()
        .find(|row| row["metadata"]["replayed"] == false)
        .expect("recovered audit");
    assert_eq!(audit["target_type"], "run");
    assert_eq!(audit["target_id"], run1.to_string());
    assert_eq!(audit["project_id"], project.to_string());
    assert_eq!(audit["metadata"]["reason_code"], "stuck_lease");
    assert_eq!(audit["metadata"]["operation"], "recover");
    assert_eq!(audit["metadata"]["run_status"], "failed");
    let events = event_payloads(&app.pool, "ops.action_performed").await;
    assert!(
        events
            .iter()
            .any(|payload| payload["target_id"] == run1.to_string()
                && payload["reason_code"] == "stuck_lease")
    );
    assert!(
        audit_rows(&app.pool, "queue.lease_expired")
            .await
            .iter()
            .any(|row| row["target_id"] == old_cmd.to_string())
    );

    // Semantic idempotent replay of recover returns replayed=true with same command id.
    let replay = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/runs/{run1}/recover"),
        owner_session.mutation_headers(),
        Some(&reason_body("stuck_lease")),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    let replayed: OpsRunActionResponse =
        serde_json::from_value(replay.body.clone()).expect("replay response");
    assert!(replayed.replayed);
    assert_eq!(
        replayed.new_command_id.expect("command").as_uuid(),
        new_command_id
    );

    // 2. Active valid lease is refused with 409 conflict active_lease.
    let task2 = seed_task(&app.pool, project, "Active lease", "running", 1, 0, 3, 3).await;
    let run2 = seed_run(&app.pool, task2, Some(worker), "running", None, None).await;
    seed_command(
        &app.pool,
        project,
        task2,
        Some(run2),
        Some(worker),
        "running",
        Some(now() + time::Duration::seconds(60)),
        Some(&"b".repeat(64)),
    )
    .await;
    let refused = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/runs/{run2}/recover"),
        owner_session.mutation_headers(),
        Some(&reason_body("stuck_lease")),
    )
    .await;
    refused.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        refused.body["error"]["details"]["reason_code"],
        "active_lease"
    );
    let run2_status: String = sqlx::query_scalar("SELECT status FROM runs WHERE id = $1")
        .bind(run2)
        .fetch_one(&app.pool)
        .await
        .expect("run2 status");
    assert_eq!(run2_status, "running");

    // 3. Orphan active run with no active command is recovered through core run/task rules.
    let task3 = seed_task(&app.pool, project, "Orphan active", "running", 2, 0, 3, 3).await;
    let run3 = seed_run(&app.pool, task3, Some(worker), "starting", None, None).await;
    let response = support::db::with_project_reader(
        &app.pool,
        project,
        task3,
        send_json(
            &app,
            Method::POST,
            &format!("/api/v1/ops/actions/runs/{run3}/recover"),
            owner_session.mutation_headers(),
            Some(&reason_body("stuck_lease")),
        ),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let parsed: OpsRunActionResponse =
        serde_json::from_value(response.body.clone()).expect("orphan recover");
    assert_eq!(parsed.run_status, RunStatus::Failed);
    assert_eq!(parsed.task_status, TaskStatus::Ready);
    assert_eq!(parsed.attempts_used, 1);
    assert_eq!(parsed.infra_attempts, 1);
    assert!(parsed.new_command_id.is_some());

    // 4. Infrastructure budget exhausted blocks the task without a fake retry command.
    let task4 = seed_task(&app.pool, project, "Infra exhausted", "running", 2, 2, 3, 3).await;
    let run4 = seed_run(&app.pool, task4, Some(worker), "running", None, None).await;
    seed_command(
        &app.pool,
        project,
        task4,
        Some(run4),
        Some(worker),
        "running",
        Some(now() - time::Duration::seconds(5)),
        Some(&"c".repeat(64)),
    )
    .await;
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/runs/{run4}/recover"),
        owner_session.mutation_headers(),
        Some(&reason_body("stuck_lease")),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let parsed: OpsRunActionResponse =
        serde_json::from_value(response.body.clone()).expect("exhausted recover");
    assert_eq!(parsed.task_status, TaskStatus::Blocked);
    assert_eq!(parsed.attempts_used, 1);
    assert_eq!(parsed.infra_attempts, 3);
    assert!(parsed.new_command_id.is_none());
    let attention: Option<String> =
        sqlx::query_scalar("SELECT needs_attention_reason FROM tasks WHERE id = $1")
            .bind(task4)
            .fetch_one(&app.pool)
            .await
            .expect("attention");
    assert_eq!(attention.as_deref(), Some("infrastructure_exhausted"));

    // 5. Retry failed run through real task/enqueue rules; idempotent double submit.
    let task5 = seed_task(&app.pool, project, "Retry failed", "blocked", 3, 0, 3, 3).await;
    let run5 = seed_run(
        &app.pool,
        task5,
        Some(worker),
        "failed",
        Some("task_attributable"),
        Some("verify_failed"),
    )
    .await;
    let response = support::db::with_project_reader(
        &app.pool,
        project,
        task5,
        send_json(
            &app,
            Method::POST,
            &format!("/api/v1/ops/actions/runs/{run5}/retry"),
            owner_session.mutation_headers(),
            Some(&json!({ "reason_code": "incident", "note": "manual retry after fix" })),
        ),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let parsed: OpsRunActionResponse =
        serde_json::from_value(response.body.clone()).expect("retry response");
    assert_eq!(
        parsed.action,
        atrium_contracts::ops_actions::OpsRunActionKind::Retry
    );
    assert_eq!(parsed.run_status, RunStatus::Failed);
    assert_eq!(parsed.failure_reason, Some(FailureReason::VerifyFailed));
    assert_eq!(parsed.task_status, TaskStatus::Ready);
    assert_eq!(parsed.attempts_used, 3);
    assert_eq!(parsed.infra_attempts, 0);
    assert!(!parsed.replayed);
    let retry_command = parsed.new_command_id.expect("retry command").as_uuid();
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/runs/{run5}/retry"),
        owner_session.mutation_headers(),
        Some(&reason_body("incident")),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let replayed: OpsRunActionResponse =
        serde_json::from_value(response.body.clone()).expect("retry replay");
    assert!(replayed.replayed);
    assert_eq!(
        replayed.new_command_id.expect("command").as_uuid(),
        retry_command
    );
    let retry_status: String =
        sqlx::query_scalar("SELECT status FROM worker_commands WHERE id = $1")
            .bind(retry_command)
            .fetch_one(&app.pool)
            .await
            .expect("retry command status");
    assert_eq!(retry_status, "queued");
    // Only one active run_task command for the task.
    let active_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(task5)
    .fetch_one(&app.pool)
    .await
    .expect("active commands");
    assert_eq!(active_commands, 1);

    // Retry conflicts: active run -> 409 run_active, succeeded run -> run_not_failed,
    // archived project -> archived conflict, stale expected revision -> revision_conflict.
    let active_retry = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/runs/{run2}/retry"),
        owner_session.mutation_headers(),
        Some(&reason_body("incident")),
    )
    .await;
    active_retry.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        active_retry.body["error"]["details"]["reason_code"],
        "run_active"
    );
    let task6 = seed_task(&app.pool, project, "Succeeded run", "done", 1, 0, 3, 3).await;
    let run6 = seed_run(&app.pool, task6, Some(worker), "succeeded", None, None).await;
    let succeeded_retry = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/runs/{run6}/retry"),
        owner_session.mutation_headers(),
        Some(&reason_body("incident")),
    )
    .await;
    succeeded_retry.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        succeeded_retry.body["error"]["details"]["reason_code"],
        "run_not_failed"
    );
    let task7 = seed_task(&app.pool, archived, "Archived retry", "blocked", 1, 0, 3, 3).await;
    let run7 = seed_run(
        &app.pool,
        task7,
        None,
        "failed",
        Some("task_attributable"),
        Some("verify_failed"),
    )
    .await;
    let archived_retry = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/runs/{run7}/retry"),
        owner_session.mutation_headers(),
        Some(&reason_body("incident")),
    )
    .await;
    archived_retry.assert_error(StatusCode::CONFLICT, "conflict");
    let revision_conflict = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/runs/{run5}/retry"),
        owner_session.mutation_headers(),
        Some(&json!({ "reason_code": "incident", "expected_task_revision": 999 })),
    )
    .await;
    revision_conflict.assert_error(StatusCode::CONFLICT, "revision_conflict");
    let unknown = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/runs/{}/recover", Uuid::now_v7()),
        owner_session.mutation_headers(),
        Some(&reason_body("stuck_lease")),
    )
    .await;
    unknown.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Idempotency-Key on recover replays response verbatim with header.
    let task8 = seed_task(
        &app.pool,
        project,
        "Idempotent recover",
        "running",
        1,
        0,
        3,
        3,
    )
    .await;
    let run8 = seed_run(&app.pool, task8, Some(worker), "running", None, None).await;
    seed_command(
        &app.pool,
        project,
        task8,
        Some(run8),
        Some(worker),
        "running",
        Some(now() - time::Duration::seconds(1)),
        Some(&"d".repeat(64)),
    )
    .await;
    let key = Uuid::now_v7().to_string();
    let mut headers = owner_session.mutation_headers();
    headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_str(&key).expect("idem"),
    );
    let first = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/runs/{run8}/recover"),
        headers.clone(),
        Some(&json!({ "reason_code": "stuck_lease" })),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let replay = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/runs/{run8}/recover"),
        headers,
        Some(&json!({ "reason_code": "stuck_lease" })),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(replay.body, first.body);

    drop(app);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn worker_token_session_revocations_are_immediate_audited_and_secret_free() {
    let Some(db) = migrated_test_db_or_skip(
        "worker_token_session_revocations_are_immediate_audited_and_secret_free",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "p703-rev-owner@example.test", "owner").await;
    let admin = seed_account(&app.pool, "p703-rev-admin@example.test", "admin").await;
    let project = seed_project(&app.pool, "p703-rev", "P703 Revocations", owner).await;
    let owner_session = login(&app, "p703-rev-owner@example.test").await;
    let admin_session = login(&app, "p703-rev-admin@example.test").await;

    // --- Worker revoke: worker + bound agent token + active lease ---
    let worker = seed_worker(&app.pool, "p703-rev-worker").await;
    let (worker_token, worker_token_id) = create_agent_token(
        &app.pool,
        owner,
        &[project],
        &["worker:heartbeat", "worker:claim", "worker:result"],
        Some(worker),
    )
    .await;
    let task = seed_task(
        &app.pool,
        project,
        "Revoked worker task",
        "running",
        1,
        0,
        3,
        3,
    )
    .await;
    let run = seed_run(&app.pool, task, Some(worker), "running", None, None).await;
    let command = seed_command(
        &app.pool,
        project,
        task,
        Some(run),
        Some(worker),
        "running",
        Some(now() + time::Duration::seconds(60)),
        Some(&"e".repeat(64)),
    )
    .await;
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/workers/{worker}/revoke"),
        owner_session.mutation_headers(),
        Some(&json!({
            "reason_code": "worker_compromised",
            "note": "compromised host; token atr_agt_TEST_p703worker"
        })),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["status"], "offline");
    assert_eq!(response.body["revoked_agent_tokens"], 1);
    assert_eq!(response.body["active_leases"], 1);
    assert_eq!(response.body["replayed"], false);
    assert!(!response.text.contains(&worker_token));
    assert!(!response.text.contains("atr_agt_TEST_p703worker"));
    let worker_revoked_at = response.body["revoked_at"].clone();
    let worker_row = sqlx::query("SELECT status, revoked_at FROM workers WHERE id = $1")
        .bind(worker)
        .fetch_one(&app.pool)
        .await
        .expect("worker row");
    assert_eq!(worker_row.get::<String, _>("status"), "offline");
    assert!(
        worker_row
            .get::<Option<time::OffsetDateTime>, _>("revoked_at")
            .is_some()
    );
    let token_revoked: Option<time::OffsetDateTime> =
        sqlx::query_scalar("SELECT revoked_at FROM agent_tokens WHERE id = $1")
            .bind(worker_token_id)
            .fetch_one(&app.pool)
            .await
            .expect("token revoked");
    assert!(token_revoked.is_some());
    // Immediate claim rejection by the real queue service.
    let queue = QueueService::new(app.pool.clone());
    let claim_error = queue
        .claim_next(&claim_ctx(worker, project, now()))
        .await
        .expect_err("revoked worker cannot claim");
    assert!(matches!(claim_error, QueueError::WorkerRevoked));
    // Immediate worker HTTP rejection: bound token revoked -> 401 invalid_token.
    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/claim",
        {
            let mut headers = bearer_headers(&worker_token);
            headers.insert(
                HeaderName::from_static("x-atrium-protocol"),
                HeaderValue::from_static("1"),
            );
            headers
        },
        Some(&json!({
            "worker_id": worker,
            "available_slots": 1,
            "supported_kinds": ["run_task"]
        })),
    )
    .await;
    response.assert_error(StatusCode::UNAUTHORIZED, "invalid_token");
    let worker_audit = audit_rows(&app.pool, "ops.worker_revoked").await;
    let last_worker_audit = worker_audit.last().expect("worker audit");
    assert_eq!(last_worker_audit["target_type"], "worker");
    assert_eq!(last_worker_audit["target_id"], worker.to_string());
    assert_eq!(
        last_worker_audit["metadata"]["reason_code"],
        "worker_compromised"
    );
    assert_eq!(last_worker_audit["metadata"]["operation"], "worker_revoke");
    let audit_text = serde_json::to_string(last_worker_audit).expect("audit json");
    assert!(!audit_text.contains(&worker_token));
    assert!(!audit_text.contains("atr_agt_TEST_p703worker"));
    // Replayed revoke returns existing timestamp and replayed=true.
    let replay = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/workers/{worker}/revoke"),
        owner_session.mutation_headers(),
        Some(&reason_body("worker_compromised")),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body["replayed"], true);
    assert_eq!(replay.body["revoked_at"], worker_revoked_at);
    let unknown_worker = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/workers/{}/revoke", Uuid::now_v7()),
        owner_session.mutation_headers(),
        Some(&reason_body("incident")),
    )
    .await;
    unknown_worker.assert_error(StatusCode::NOT_FOUND, "not_found");
    // Active lease command unchanged; recovery is P2-01 policy (not fabricated by revoke).
    let command_status: String =
        sqlx::query_scalar("SELECT status FROM worker_commands WHERE id = $1")
            .bind(command)
            .fetch_one(&app.pool)
            .await
            .expect("command status");
    assert_eq!(command_status, "running");

    // --- PAT revoke immediate ---
    let (pat_token, pat_id) = create_pat(
        &app.pool,
        admin,
        &[],
        &["ops:read", "project:read"],
        false,
        "p703 revoke pat",
    )
    .await;
    let ok = send_json(
        &app,
        Method::GET,
        "/api/v1/ops/overview",
        bearer_headers(&pat_token),
        None,
    )
    .await;
    assert_eq!(ok.status, StatusCode::OK, "{}", ok.text);
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/pat-tokens/{pat_id}/revoke"),
        owner_session.mutation_headers(),
        Some(&json!({
            "reason_code": "token_leak",
            "note": "leaked token atr_pat_TEST_p703leak"
        })),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["token_id"], pat_id.to_string());
    assert_eq!(response.body["replayed"], false);
    assert!(!response.text.contains(&pat_token));
    let denied = send_json(
        &app,
        Method::GET,
        "/api/v1/ops/overview",
        bearer_headers(&pat_token),
        None,
    )
    .await;
    denied.assert_error(StatusCode::UNAUTHORIZED, "invalid_token");
    let replay = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/pat-tokens/{pat_id}/revoke"),
        owner_session.mutation_headers(),
        Some(&reason_body("token_leak")),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body["replayed"], true);
    assert_eq!(replay.body["revoked_at"], response.body["revoked_at"]);
    let unknown_pat = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/pat-tokens/{}/revoke", Uuid::now_v7()),
        owner_session.mutation_headers(),
        Some(&reason_body("token_leak")),
    )
    .await;
    unknown_pat.assert_error(StatusCode::NOT_FOUND, "not_found");
    let pat_audit = audit_rows(&app.pool, "ops.pat_revoked").await;
    let text = serde_json::to_string(pat_audit.last().expect("pat audit")).expect("audit json");
    assert!(!text.contains(&pat_token));
    assert!(!text.contains("atr_pat_TEST_p703leak"));
    assert!(!text.contains("token_hash"));

    // --- Agent token revoke immediate ---
    let (agent_token, agent_token_id) =
        create_agent_token(&app.pool, owner, &[project], &["worker:heartbeat"], None).await;
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/agent-tokens/{agent_token_id}/revoke"),
        owner_session.mutation_headers(),
        Some(&reason_body("token_leak")),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["token_id"], agent_token_id.to_string());
    assert!(!response.text.contains(&agent_token));
    let denied = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/heartbeat",
        bearer_headers(&agent_token),
        Some(&json!({
            "worker_id": Uuid::now_v7(),
            "status": "idle",
            "active_leases": [],
            "load": { "used_slots": 0, "capacity_slots": 1 },
            "build_commit": "abc",
            "version": "0.1.0"
        })),
    )
    .await;
    denied.assert_error(StatusCode::UNAUTHORIZED, "invalid_token");
    let replay = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/agent-tokens/{agent_token_id}/revoke"),
        owner_session.mutation_headers(),
        Some(&reason_body("token_leak")),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body["replayed"], true);

    // --- Session revoke single + own current session + account sessions ---
    let admin_session_b = login(&app, "p703-rev-admin@example.test").await;
    assert_ne!(admin_session.session_id, admin_session_b.session_id);
    let response = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/ops/actions/sessions/{}/revoke",
            admin_session_b.session_id
        ),
        owner_session.mutation_headers(),
        Some(&reason_body("session_risk")),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["revoked_current_session"], false);
    assert_eq!(response.body["replayed"], false);
    let expired = send_json(
        &app,
        Method::GET,
        "/api/v1/ops/loops",
        admin_session_b.read_headers(),
        None,
    )
    .await;
    expired.assert_error(StatusCode::UNAUTHORIZED, "session_expired");
    let replay = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/ops/actions/sessions/{}/revoke",
            admin_session_b.session_id
        ),
        owner_session.mutation_headers(),
        Some(&reason_body("session_risk")),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body["replayed"], true);

    // Revoke own current session: response succeeds, next request is 401 session_expired.
    let admin_session_b2 = login(&app, "p703-rev-admin@example.test").await;
    let response = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/ops/actions/sessions/{}/revoke",
            admin_session_b2.session_id
        ),
        admin_session_b2.mutation_headers(),
        Some(&reason_body("session_risk")),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["revoked_current_session"], true);
    let expired = send_json(
        &app,
        Method::GET,
        "/api/v1/ops/loops",
        admin_session_b2.read_headers(),
        None,
    )
    .await;
    expired.assert_error(StatusCode::UNAUTHORIZED, "session_expired");

    // Revoke all sessions for an account.
    let admin_session_c = login(&app, "p703-rev-admin@example.test").await;
    let admin_session_d = login(&app, "p703-rev-admin@example.test").await;
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/accounts/{admin}/sessions/revoke"),
        owner_session.mutation_headers(),
        Some(&reason_body("session_risk")),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["includes_current_session"], false);
    assert!(response.body["revoked_count"].as_u64().unwrap_or(0) >= 2);
    assert_eq!(response.body["replayed"], false);
    for session in [&admin_session, &admin_session_c, &admin_session_d] {
        let expired = send_json(
            &app,
            Method::GET,
            "/api/v1/ops/loops",
            session.read_headers(),
            None,
        )
        .await;
        expired.assert_error(StatusCode::UNAUTHORIZED, "session_expired");
    }
    let replay = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/accounts/{admin}/sessions/revoke"),
        owner_session.mutation_headers(),
        Some(&reason_body("session_risk")),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body["replayed"], true);
    assert_eq!(replay.body["revoked_count"], 0);
    let unknown_account = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/ops/actions/accounts/{}/sessions/revoke",
            Uuid::now_v7()
        ),
        owner_session.mutation_headers(),
        Some(&reason_body("session_risk")),
    )
    .await;
    unknown_account.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Self revoke-all includes current session and invalidates it afterwards.
    let owner_session_b = login(&app, "p703-rev-owner@example.test").await;
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/accounts/{owner}/sessions/revoke"),
        owner_session.mutation_headers(),
        Some(&reason_body("session_risk")),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["includes_current_session"], true);
    assert!(response.body["revoked_count"].as_u64().unwrap_or(0) >= 2);
    let expired = send_json(
        &app,
        Method::GET,
        "/api/v1/ops/loops",
        owner_session_b.read_headers(),
        None,
    )
    .await;
    expired.assert_error(StatusCode::UNAUTHORIZED, "session_expired");

    // Ops audit rows for session revokes carry target/outcome/request_id/reason and no hashes.
    let session_audits = audit_rows(&app.pool, "ops.session_revoked").await;
    assert!(
        session_audits
            .iter()
            .any(|row| row["metadata"]["self_session_revoked"] == true),
        "session audits: {session_audits:?}"
    );
    let session_audit_text = serde_json::to_string(&session_audits).expect("session audit json");
    assert!(!session_audit_text.contains("csrf"));
    assert!(!session_audit_text.contains("token_hash"));
    assert!(
        audit_rows(&app.pool, "ops.account_sessions_revoked")
            .await
            .len()
            >= 2
    );
    let events = event_payloads(&app.pool, "ops.action_performed").await;
    assert!(
        events
            .iter()
            .any(|payload| payload["action"] == "ops.worker_revoked")
    );
    assert!(
        events
            .iter()
            .any(|payload| payload["action"] == "ops.pat_revoked")
    );
    assert!(
        events
            .iter()
            .any(|payload| payload["action"] == "ops.agent_token_revoked")
    );
    assert!(
        events
            .iter()
            .any(|payload| payload["action"] == "ops.session_revoked")
    );
    assert!(
        events
            .iter()
            .any(|payload| payload["action"] == "ops.account_sessions_revoked")
    );

    drop(app);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn backup_verify_and_restore_plan_actions_report_safe_counts_and_hashes() {
    let Some(db) = migrated_test_db_or_skip(
        "backup_verify_and_restore_plan_actions_report_safe_counts_and_hashes",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "p703-backup-owner@example.test", "owner").await;
    let owner_session = login(&app, "p703-backup-owner@example.test").await;
    let project = seed_project(&app.pool, "p703-backup", "P703 Backup", owner).await;
    let (artifact_id, storage_key, sha256) =
        insert_artifact(&app, project, "note.txt", b"p703 backup artifact").await;

    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/actions/backup/verify",
        owner_session.mutation_headers(),
        Some(&json!({
            "reason_code": "backup_restore",
            "note": "scheduled verification"
        })),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let parsed: OpsBackupVerifyResponse =
        serde_json::from_value(response.body.clone()).expect("verify response");
    assert!(parsed.healthy);
    assert_eq!(parsed.report.total_artifacts, 1);
    assert_eq!(parsed.report.active_artifacts, 1);
    assert_eq!(parsed.report.referenced_blobs, 1);
    assert_eq!(parsed.report.verified_blobs, 1);
    assert_eq!(parsed.report.missing_blobs, 0);
    assert_eq!(parsed.report.hash_mismatches, 0);
    assert_eq!(parsed.report.size_mismatches, 0);
    assert_eq!(parsed.report.unsafe_blobs, 0);
    assert_ne!(parsed.metadata_digest.len(), 0);
    assert!(!parsed.replayed);
    assert!(
        !response
            .text
            .contains(&app.artifact_root.to_string_lossy().to_string())
    );
    assert!(!response.text.contains(&storage_key));
    assert!(!response.text.contains("postgres://"));
    let verify_audit = audit_rows(&app.pool, "ops.backup_verified").await;
    let audit = verify_audit.last().expect("backup audit");
    assert_eq!(audit["metadata"]["reason_code"], "backup_restore");
    assert_eq!(audit["metadata"]["operation"], "backup_verify");
    assert!(audit["metadata"]["healthy"].as_bool().unwrap_or(false));
    assert_eq!(audit["outcome"], "success");

    // Idempotency replay for backup verify.
    let key = Uuid::now_v7().to_string();
    let mut headers = owner_session.mutation_headers();
    headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_str(&key).expect("idem"),
    );
    let body = json!({ "reason_code": "backup_restore" });
    let first = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/actions/backup/verify",
        headers.clone(),
        Some(&body),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let replay = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/actions/backup/verify",
        headers,
        Some(&body),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(replay.body, first.body);

    // Tamper with the blob -> unhealthy counts reported (no paths leaked).
    let blob_path = app.artifact_root.join(&storage_key);
    let original = std::fs::read(&blob_path).expect("blob bytes");
    let mut corrupted = original.clone();
    corrupted[0] ^= 0x5a;
    std::fs::write(&blob_path, &corrupted).expect("corrupt blob");
    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/actions/backup/verify",
        owner_session.mutation_headers(),
        Some(&reason_body("incident")),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let parsed: OpsBackupVerifyResponse =
        serde_json::from_value(response.body.clone()).expect("unhealthy verify");
    assert!(!parsed.healthy);
    assert_eq!(parsed.report.hash_mismatches, 1);
    assert!(
        !response
            .text
            .contains(&app.artifact_root.to_string_lossy().to_string())
    );
    std::fs::write(&blob_path, &original).expect("restore blob");
    let _ = (artifact_id, sha256);

    // Restore drill plan action is safe, requires owner approval and is audited/idempotent.
    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/actions/backup/restore-drill-plan",
        owner_session.mutation_headers(),
        Some(&reason_body("backup_restore")),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let plan: OpsRestoreDrillPlanResponse =
        serde_json::from_value(response.body.clone()).expect("plan response");
    assert_eq!(plan.plan.plan_version, 1);
    assert!(plan.plan.requires_owner_approval);
    assert!(plan.plan.uses_disposable_database_and_artifact_root);
    assert_ne!(plan.plan.steps.len(), 0);
    assert!(plan.plan.cli_command_template.contains("restore-drill"));
    assert!(
        plan.plan
            .cli_command_template
            .contains("--admin-database-url-env")
    );
    assert!(
        plan.plan
            .verification_checks
            .iter()
            .any(|check| check == "verify_backup_healthy")
    );
    assert_eq!(
        audit_rows(&app.pool, "ops.restore_drill_planned")
            .await
            .len(),
        1
    );

    // Non-admin cannot invoke backup actions.
    let member = seed_account(&app.pool, "p703-backup-member@example.test", "member").await;
    add_membership(&app.pool, project, member, "manager", owner).await;
    let member_session = login(&app, "p703-backup-member@example.test").await;
    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/actions/backup/verify",
        member_session.mutation_headers(),
        Some(&reason_body("backup_restore")),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "forbidden");

    // Request DTO strictness check on unknown fields and empty/invalid bodies.
    let response = send_raw_json(
        &app,
        Method::POST,
        "/api/v1/ops/actions/backup/verify",
        owner_session.mutation_headers(),
        br#"{"reason_code":"backup_restore","extra":1}"#,
    )
    .await;
    response.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let response = send_raw_json(
        &app,
        Method::POST,
        "/api/v1/ops/actions/backup/verify",
        owner_session.mutation_headers(),
        b"{}",
    )
    .await;
    response.assert_error(StatusCode::BAD_REQUEST, "malformed_request");

    // Ensure DTOs with strict parsing accept the exact request bodies used above.
    assert!(serde_json::from_value::<OpsReasonedActionRequest>(reason_body("incident")).is_ok());
    assert!(
        serde_json::from_value::<OpsRunActionRequest>(json!({
            "reason_code": "stuck_lease",
            "expected_run_revision": 1
        }))
        .is_ok()
    );

    drop(app);
    db.cleanup().await.expect("cleanup");
}

async fn send_raw_json(
    app: &TestApp,
    method: Method,
    uri: &str,
    mut headers: HeaderMap,
    body: &[u8],
) -> p7_03_support::TestResponse {
    if !headers.contains_key(axum::http::header::CONTENT_TYPE) {
        headers.insert(
            axum::http::header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
    }
    let mut builder = axum::http::Request::builder().method(method).uri(uri);
    for (name, value) in &headers {
        builder = builder.header(name, value);
    }
    if !headers.contains_key(axum::http::header::USER_AGENT) {
        builder = builder.header(axum::http::header::USER_AGENT, "AtriumP703Test/1.0");
    }
    let request = builder
        .body(axum::body::Body::from(body.to_vec()))
        .expect("request");
    let response = app.router.clone().oneshot(request).await.expect("response");
    let status = response.status();
    let response_headers = response.headers().clone();
    let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("body")
        .to_vec();
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    p7_03_support::TestResponse {
        status,
        headers: response_headers,
        body,
        text,
    }
}

use tower::ServiceExt as _;

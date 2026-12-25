//! P9-05b worker capacity control plane tests (real Postgres + HTTP):
//! migration defaults/checks, Ops capacity action auth/CSRF/validation/idempotency/audit/events,
//! heartbeat/register override reporting + persisted effective capacity, claim enforcement and
//! Ops metrics/detail projection.

#![allow(clippy::too_many_lines, clippy::similar_names)]

mod p7_03_support;
mod support;

use atrium_contracts::ops_actions::OpsWorkerCapacityResponse;
use atrium_contracts::worker::{
    OpencodeCapability, RegisterRequest, RegisterResponse, SandboxMode, ToolchainInfo,
    ToolchainPathClass, WORKER_PROTOCOL_VERSION, WorkerCapabilities, WorkerCapacity,
    WorkerRuntimeStatus,
};
use atrium_core::TaskKind;
use atrium_server::queue::{
    ClaimContext, CommandKind, CreateTaskInput, QueueActor, QueueService, QueueTaskRequest,
};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use serde_json::{Value, json};
use sqlx::Row;
use sqlx::types::Json;
use time::OffsetDateTime;
use uuid::Uuid;

use p7_03_support::{
    TestApp, add_membership, bearer_headers, create_agent_token, create_pat, dt, login,
    seed_account, seed_project, seed_worker, send_json,
};
use support::db::migrated_test_db_or_skip;

const NOW: &str = "2026-12-15T12:35:00.000Z";
const ALL_WORKER_SCOPES: &[&str] = &[
    "worker:register",
    "worker:heartbeat",
    "worker:claim",
    "worker:lease",
    "worker:events",
    "worker:result",
];

fn now() -> OffsetDateTime {
    dt(NOW)
}

fn worker_headers(token: &str) -> HeaderMap {
    let mut headers = bearer_headers(token);
    headers.insert(
        HeaderName::from_static("x-atrium-protocol"),
        HeaderValue::from_static("1"),
    );
    headers
}

fn worker_capabilities() -> WorkerCapabilities {
    WorkerCapabilities {
        disk: None,
        opencode_live: None,
        hardware: None,
        labels: Vec::new(),
        command_kinds: vec![
            atrium_contracts::worker::CommandKind::RunTask,
            atrium_contracts::worker::CommandKind::MergeRun,
        ],
        sandboxes: vec![SandboxMode::Process],
        toolchains: vec![ToolchainInfo {
            name: "git".to_owned(),
            version: "2.43.0".to_owned(),
            path_class: ToolchainPathClass::System,
        }],
        renderers: Vec::new(),
        opencode: OpencodeCapability {
            models: None,
            version: "0.15.2".to_owned(),
        },
        git: None,
        shell: Some("sh".to_owned()),
    }
}

fn register_body(
    worker_key: &str,
    slots: u32,
    recommended_slots: Option<u32>,
    build_capacity_slots: Option<u32>,
) -> Value {
    serde_json::to_value(RegisterRequest {
        protocol_version: WORKER_PROTOCOL_VERSION,
        worker_id: None,
        worker_key: Some(worker_key.to_owned()),
        name: format!("p905b-{worker_key}"),
        version: "0.1.0".to_owned(),
        build_commit: "abc1234".to_owned(),
        os: "linux".to_owned(),
        arch: "x86_64".to_owned(),
        capabilities: worker_capabilities(),
        capacity: WorkerCapacity {
            slots,
            recommended_slots,
            build_capacity_slots,
            labels: vec!["wsl".to_owned()],
        },
    })
    .expect("register body")
}

async fn audit_rows(pool: &sqlx::PgPool, action: &str) -> Vec<Value> {
    let rows = sqlx::query(
        "SELECT actor_type, actor_account_id, action, target_type, target_id, outcome, \
                request_id, metadata \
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
                "actor_account_id": row
                    .try_get::<Option<Uuid>, _>("actor_account_id")
                    .expect("actor_account_id")
                    .map(|value| value.to_string()),
                "action": row.try_get::<String, _>("action").expect("action"),
                "target_type": row.try_get::<Option<String>, _>("target_type").expect("target_type"),
                "target_id": row
                    .try_get::<Option<Uuid>, _>("target_id")
                    .expect("target_id")
                    .map(|value| value.to_string()),
                "outcome": row.try_get::<String, _>("outcome").expect("outcome"),
                "request_id": row
                    .try_get::<Option<Uuid>, _>("request_id")
                    .expect("request_id")
                    .map(|value| value.to_string()),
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

fn db_error_code(result: Result<sqlx::postgres::PgQueryResult, sqlx::Error>) -> Option<String> {
    match result {
        Ok(_) => None,
        Err(error) => error
            .as_database_error()
            .and_then(sqlx::error::DatabaseError::code)
            .map(std::borrow::Cow::into_owned),
    }
}

async fn create_queued_task(
    service: &QueueService,
    project_id: Uuid,
    account_id: Uuid,
    title: &str,
    at: OffsetDateTime,
) -> Uuid {
    let task = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id,
            parent_id: None,
            title: title.to_owned(),
            description: Some("Capacity test task".to_owned()),
            kind: TaskKind::Implementation,
            priority: 0,
            role_key: Some("programmer".to_owned()),
            acceptance_criteria: Some("Tests pass".to_owned()),
            retry_guidance: Some("Keep changes focused.".to_owned()),
            actor: QueueActor::User(account_id),
            now: at,
        })
        .await
        .expect("create task");
    service
        .queue_task(&QueueTaskRequest {
            task_id: task.id,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(account_id),
            now: at,
        })
        .await
        .expect("queue task");
    task.id
}

fn claim_ctx(worker: Uuid, project: Uuid, at: OffsetDateTime) -> ClaimContext {
    ClaimContext {
        worker_id: worker,
        allowed_project_ids: vec![project],
        supported_kinds: vec![CommandKind::RunTask],
        available_slots: 1,
        now: at,
    }
}

#[tokio::test]
async fn capacity_migration_defaults_preserves_workers_and_checks_bounds() {
    let Some(db) = migrated_test_db_or_skip("p905b_capacity_migration").await else {
        return;
    };
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "p905b-mig-owner@example.test", "owner").await;
    let _ = owner;
    let worker = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO workers (id, worker_key, name, capacity_slots) \
         VALUES ($1, 'p905b-old-worker', 'Old Worker', 3)",
    )
    .bind(worker)
    .execute(&app.pool)
    .await
    .expect("insert legacy-style worker");
    let row = sqlx::query(
        "SELECT capacity_slots, capacity_override, build_capacity_slots, \
                build_capacity_override, recommended_capacity_slots \
         FROM workers WHERE id = $1",
    )
    .bind(worker)
    .fetch_one(&app.pool)
    .await
    .expect("worker row");
    assert_eq!(row.get::<i32, _>("capacity_slots"), 3);
    assert_eq!(row.get::<Option<i32>, _>("capacity_override"), None);
    assert_eq!(row.get::<i32, _>("build_capacity_slots"), 2);
    assert_eq!(row.get::<Option<i32>, _>("build_capacity_override"), None);
    assert_eq!(
        row.get::<Option<i32>, _>("recommended_capacity_slots"),
        None
    );

    // Re-applying the migration is idempotent.
    sqlx::raw_sql(include_str!(
        "../migrations/0032_worker_capacity_control.sql"
    ))
    .execute(&app.pool)
    .await
    .expect("reapply 0029");

    for (column, value) in [
        ("capacity_override", 0_i32),
        ("capacity_override", 65_i32),
        ("build_capacity_override", 0_i32),
        ("build_capacity_override", 13_i32),
        ("build_capacity_slots", 0_i32),
        ("build_capacity_slots", 13_i32),
        ("recommended_capacity_slots", 0_i32),
        ("recommended_capacity_slots", 65_i32),
    ] {
        let sql = format!("UPDATE workers SET {column} = $2 WHERE id = $1");
        let code = db_error_code(
            sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(worker)
                .bind(value)
                .execute(&app.pool)
                .await,
        );
        assert_eq!(code.as_deref(), Some("23514"), "{column}={value}");
    }
    // Valid bounds update cleanly.
    sqlx::query(
        "UPDATE workers SET capacity_override = 64, build_capacity_override = 12, \
                build_capacity_slots = 1, recommended_capacity_slots = 12 WHERE id = $1",
    )
    .bind(worker)
    .execute(&app.pool)
    .await
    .expect("valid bounds");
}

#[tokio::test]
async fn capacity_action_enforces_ops_auth_validation_idempotency_audit_events_and_clears() {
    let Some(db) = migrated_test_db_or_skip("p905b_capacity_action").await else {
        return;
    };
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "p905b-owner@example.test", "owner").await;
    let admin = seed_account(&app.pool, "p905b-admin@example.test", "admin").await;
    let member = seed_account(&app.pool, "p905b-member@example.test", "member").await;
    let project = seed_project(&app.pool, "p905b-proj", "P905b Project", owner).await;
    add_membership(&app.pool, project, member, "manager", owner).await;
    let owner_session = login(&app, "p905b-owner@example.test").await;
    let admin_session = login(&app, "p905b-admin@example.test").await;
    let member_session = login(&app, "p905b-member@example.test").await;
    let worker = seed_worker(&app.pool, "p905b-capacity-worker").await;
    let path = format!("/api/v1/ops/actions/workers/{worker}/capacity");

    // CSRF required for cookie sessions on unsafe methods.
    let response = send_json(
        &app,
        Method::POST,
        &path,
        owner_session.read_headers(),
        Some(&json!({ "reason_code": "maintenance", "capacity_override": 1 })),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "csrf_failed");

    // Non-admin member denied; read-only/ops:read PATs denied; agent tokens denied.
    let response = send_json(
        &app,
        Method::POST,
        &path,
        member_session.mutation_headers(),
        Some(&json!({ "reason_code": "maintenance", "capacity_override": 1 })),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let (read_pat, _) =
        create_pat(&app.pool, admin, &[], &["ops:read"], true, "p905b-read-pat").await;
    let response = send_json(
        &app,
        Method::POST,
        &path,
        bearer_headers(&read_pat),
        Some(&json!({ "reason_code": "maintenance", "capacity_override": 1 })),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let (agent_token, _) =
        create_agent_token(&app.pool, owner, &[project], ALL_WORKER_SCOPES, None).await;
    let response = send_json(
        &app,
        Method::POST,
        &path,
        bearer_headers(&agent_token),
        Some(&json!({ "reason_code": "maintenance", "capacity_override": 1 })),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Validation: require at least one override, bound values, reject unknown fields/too-long note.
    for body in [
        json!({ "reason_code": "maintenance" }),
        json!({ "reason_code": "maintenance", "capacity_override": 0 }),
        json!({ "reason_code": "maintenance", "capacity_override": 65 }),
        json!({ "reason_code": "maintenance", "build_capacity_override": 0 }),
        json!({ "reason_code": "maintenance", "build_capacity_override": 13 }),
        json!({ "reason_code": "maintenance", "capacity_override": 2, "note": "x".repeat(501) }),
    ] {
        let response = send_json(
            &app,
            Method::POST,
            &path,
            owner_session.mutation_headers(),
            Some(&body),
        )
        .await;
        response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
    let response = send_json(
        &app,
        Method::POST,
        &path,
        owner_session.mutation_headers(),
        Some(&json!({ "reason_code": "maintenance", "capacity_override": 2, "unknown": true })),
    )
    .await;
    response.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/workers/{}/capacity", Uuid::now_v7()),
        owner_session.mutation_headers(),
        Some(&json!({ "reason_code": "maintenance", "capacity_override": 2 })),
    )
    .await;
    response.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Successful set with explicit idempotency key.
    let mut headers = admin_session.mutation_headers();
    headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("p905b-capacity-set-1"),
    );
    let body = json!({
        "reason_code": "maintenance",
        "note": "tune capacity; secret atr_pat_TEST_p905b_capacity",
        "capacity_override": 1,
        "build_capacity_override": 3
    });
    let response = send_json(&app, Method::POST, &path, headers.clone(), Some(&body)).await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let parsed: OpsWorkerCapacityResponse =
        serde_json::from_value(response.body.clone()).expect("capacity response");
    assert_eq!(parsed.worker_id.as_uuid(), worker);
    assert_eq!(parsed.capacity_slots, 2);
    assert_eq!(parsed.recommended_capacity_slots, 2);
    assert_eq!(parsed.build_capacity_slots, 2);
    assert_eq!(parsed.capacity_override, Some(1));
    assert_eq!(parsed.build_capacity_override, Some(3));
    assert!(parsed.changed);
    assert!(!parsed.replayed);
    assert!(!response.text.contains("atr_pat_TEST_p905b_capacity"));
    let row = sqlx::query(
        "SELECT capacity_override, build_capacity_override, build_capacity_slots \
         FROM workers WHERE id = $1",
    )
    .bind(worker)
    .fetch_one(&app.pool)
    .await
    .expect("worker row");
    assert_eq!(row.get::<Option<i32>, _>("capacity_override"), Some(1));
    assert_eq!(
        row.get::<Option<i32>, _>("build_capacity_override"),
        Some(3)
    );
    assert_eq!(row.get::<i32, _>("build_capacity_slots"), 2);

    // Audit + event in the same transaction, with redacted note.
    let audits = audit_rows(&app.pool, "ops.worker_capacity_updated").await;
    assert_eq!(audits.len(), 1);
    let audit = &audits[0];
    assert_eq!(audit["target_type"], "worker");
    assert_eq!(audit["target_id"], worker.to_string());
    assert_eq!(audit["metadata"]["operation"], "worker_capacity_update");
    assert_eq!(audit["metadata"]["changed"], true);
    assert_eq!(audit["metadata"]["capacity_override"], 1);
    assert_eq!(audit["metadata"]["build_capacity_override"], 3);
    let audit_text = serde_json::to_string(audit).expect("audit json");
    assert!(!audit_text.contains("atr_pat_TEST_p905b_capacity"));
    assert!(audit_text.contains("[REDACTED]"));
    let events = event_payloads(&app.pool, "ops.action_performed").await;
    assert!(events.iter().any(|payload| {
        payload["action"] == "ops.worker_capacity_updated"
            && payload["target_id"] == worker.to_string()
    }));

    // Idempotent replay returns the stored response without another audit row.
    let replay = send_json(&app, Method::POST, &path, headers.clone(), Some(&body)).await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(
        replay
            .header("x-atrium-idempotent-replay")
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("true")
    );
    assert_eq!(replay.body["capacity_override"], 1);
    assert_eq!(
        audit_rows(&app.pool, "ops.worker_capacity_updated")
            .await
            .len(),
        1
    );
    let conflict = send_json(
        &app,
        Method::POST,
        &path,
        headers,
        Some(&json!({ "reason_code": "maintenance", "capacity_override": 2 })),
    )
    .await;
    conflict.assert_error(StatusCode::CONFLICT, "idempotency_conflict");

    // Three-state update: absent build override stays unchanged; explicit null clears it.
    let response = send_json(
        &app,
        Method::POST,
        &path,
        owner_session.mutation_headers(),
        Some(&json!({ "reason_code": "maintenance", "capacity_override": null })),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let parsed: OpsWorkerCapacityResponse =
        serde_json::from_value(response.body).expect("partial clear");
    assert_eq!(parsed.capacity_override, None);
    assert_eq!(parsed.build_capacity_override, Some(3));
    assert!(parsed.changed);

    // Writable ops:action PAT may clear build override too.
    let (action_pat, _) = create_pat(
        &app.pool,
        owner,
        &[],
        &["ops:action"],
        false,
        "p905b-action-pat",
    )
    .await;
    let response = send_json(
        &app,
        Method::POST,
        &path,
        bearer_headers(&action_pat),
        Some(&json!({
            "reason_code": "deploy",
            "capacity_override": null,
            "build_capacity_override": null
        })),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert!(response.body.get("capacity_override").is_none());
    assert!(response.body.get("build_capacity_override").is_none());
    assert_eq!(response.body["changed"], true);

    // Clearing already-cleared overrides is an audited no-op (`changed = false`).
    let response = send_json(
        &app,
        Method::POST,
        &path,
        owner_session.mutation_headers(),
        Some(&json!({
            "reason_code": "other",
            "capacity_override": null,
            "build_capacity_override": null
        })),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let parsed: OpsWorkerCapacityResponse =
        serde_json::from_value(response.body).expect("noop clear");
    assert!(!parsed.changed);
    assert_eq!(parsed.capacity_override, None);
    assert_eq!(parsed.build_capacity_override, None);
}

#[tokio::test]
async fn register_heartbeat_overrides_metrics_detail_and_claim_enforcement() {
    let Some(db) = migrated_test_db_or_skip("p905b_heartbeat_claims").await else {
        return;
    };
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "p905b-hb-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p905b-hb-proj", "P905b Heartbeat", owner).await;
    // Keep an eligible agent available for each reported worker slot.
    support::provision_programmers(&app.pool, project, 3).await;
    let owner_session = login(&app, "p905b-hb-owner@example.test").await;
    let (token, _) =
        create_agent_token(&app.pool, owner, &[project], ALL_WORKER_SCOPES, None).await;

    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/register",
        worker_headers(&token),
        Some(&register_body("p905b-hb-worker", 3, Some(4), Some(2))),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let registered: RegisterResponse =
        serde_json::from_value(response.body).expect("register response");
    let worker = registered.worker_id.as_uuid();
    assert_eq!(registered.capacity_override, None);
    assert_eq!(registered.build_capacity_override, None);
    let row = sqlx::query(
        "SELECT capacity_slots, recommended_capacity_slots, build_capacity_slots, \
                capacity_override, build_capacity_override FROM workers WHERE id = $1",
    )
    .bind(worker)
    .fetch_one(&app.pool)
    .await
    .expect("worker row");
    assert_eq!(row.get::<i32, _>("capacity_slots"), 3);
    assert_eq!(
        row.get::<Option<i32>, _>("recommended_capacity_slots"),
        Some(4)
    );
    assert_eq!(row.get::<i32, _>("build_capacity_slots"), 2);
    assert_eq!(row.get::<Option<i32>, _>("capacity_override"), None);

    // Persist desired overrides via Ops action.
    let capacity_path = format!("/api/v1/ops/actions/workers/{worker}/capacity");
    let response = send_json(
        &app,
        Method::POST,
        &capacity_path,
        owner_session.mutation_headers(),
        Some(&json!({
            "reason_code": "maintenance",
            "capacity_override": 3,
            "build_capacity_override": 4
        })),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);

    // Heartbeat reports effective capacity/build (2/3) and receives desired overrides (3/4).
    let heartbeat_body = json!({
        "worker_id": worker,
        "status": WorkerRuntimeStatus::Busy,
        "active_leases": [],
        "load": {
            "used_slots": 0,
            "capacity_slots": 2,
            "recommended_capacity_slots": 4,
            "build_capacity_slots": 3
        },
        "version": "0.1.0",
        "build_commit": "abc1234",
        "capabilities_digest": "sha256:fixture"
    });
    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/heartbeat",
        worker_headers(&token),
        Some(&heartbeat_body),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let heartbeat: atrium_contracts::worker::HeartbeatResponse =
        serde_json::from_value(response.body).expect("heartbeat response");
    assert_eq!(heartbeat.capacity_override, Some(3));
    assert_eq!(heartbeat.build_capacity_override, Some(4));
    let row = sqlx::query(
        "SELECT capacity_slots, recommended_capacity_slots, build_capacity_slots, \
                capacity_override, build_capacity_override FROM workers WHERE id = $1",
    )
    .bind(worker)
    .fetch_one(&app.pool)
    .await
    .expect("worker row");
    assert_eq!(row.get::<i32, _>("capacity_slots"), 2);
    assert_eq!(
        row.get::<Option<i32>, _>("recommended_capacity_slots"),
        Some(4)
    );
    assert_eq!(row.get::<i32, _>("build_capacity_slots"), 3);
    assert_eq!(row.get::<Option<i32>, _>("capacity_override"), Some(3));
    assert_eq!(
        row.get::<Option<i32>, _>("build_capacity_override"),
        Some(4)
    );

    // Re-registration (idempotent) also carries persisted overrides without overwriting them.
    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/register",
        worker_headers(&token),
        Some(&register_body("p905b-hb-worker", 3, Some(4), Some(2))),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let registered: RegisterResponse =
        serde_json::from_value(response.body).expect("re-register response");
    assert_eq!(registered.capacity_override, Some(3));
    assert_eq!(registered.build_capacity_override, Some(4));
    let row =
        sqlx::query("SELECT capacity_override, build_capacity_override FROM workers WHERE id = $1")
            .bind(worker)
            .fetch_one(&app.pool)
            .await
            .expect("worker row");
    assert_eq!(row.get::<Option<i32>, _>("capacity_override"), Some(3));
    assert_eq!(
        row.get::<Option<i32>, _>("build_capacity_override"),
        Some(4)
    );

    // Ops metrics/detail projections expose effective/recommended/build capacity + overrides.
    let response = send_json(
        &app,
        Method::GET,
        "/api/v1/ops/workers",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let worker_view = response.body["workers"]
        .as_array()
        .and_then(|items| {
            items
                .iter()
                .find(|item| item["worker_id"] == worker.to_string())
        })
        .expect("worker in ops list");
    assert_eq!(worker_view["capacity_slots"], 3);
    assert_eq!(worker_view["recommended_capacity_slots"], 4);
    assert_eq!(worker_view["build_capacity_slots"], 2);
    assert_eq!(worker_view["capacity_override"], 3);
    assert_eq!(worker_view["build_capacity_override"], 4);
    let response = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/ops/workers/{worker}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["capacity_slots"], 3);
    assert_eq!(response.body["recommended_capacity_slots"], 4);
    assert_eq!(response.body["build_capacity_slots"], 2);
    assert_eq!(response.body["capacity_override"], 3);
    assert_eq!(response.body["build_capacity_override"], 4);

    // Worker reports its effective capacity 2 (after applying the override value it can use) and
    // build capacity 3; claims enforce min(reported, override) = 2 until it reports a raise.
    let heartbeat_reported_2 = json!({
        "worker_id": worker,
        "status": WorkerRuntimeStatus::Idle,
        "active_leases": [],
        "load": {
            "used_slots": 0,
            "capacity_slots": 2,
            "recommended_capacity_slots": 4,
            "build_capacity_slots": 3
        },
        "version": "0.1.0",
        "build_commit": "abc1234",
        "capabilities_digest": "sha256:fixture"
    });
    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/heartbeat",
        worker_headers(&token),
        Some(&heartbeat_reported_2),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);

    // Claim enforcement: server stored reported capacity 2 from heartbeat; override 3 does not
    // widen claims past the last reported effective capacity (min(2, 3) = 2).
    let service = QueueService::new(app.pool.clone());
    for index in 0..4 {
        create_queued_task(
            &service,
            project,
            owner,
            &format!("Capacity task {index}"),
            now(),
        )
        .await;
    }
    let first = service
        .claim_next(&claim_ctx(worker, project, now()))
        .await
        .expect("claim query")
        .expect("first claim");
    let second = service
        .claim_next(&claim_ctx(worker, project, now()))
        .await
        .expect("claim query")
        .expect("second claim");
    assert!(
        service
            .claim_next(&claim_ctx(worker, project, now()))
            .await
            .expect("claim query")
            .is_none()
    );
    assert_ne!(first.command.id, second.command.id);

    // Heartbeat now reports raised effective capacity 3 (used 2): third claim succeeds.
    let heartbeat_raised = json!({
        "worker_id": worker,
        "status": WorkerRuntimeStatus::Busy,
        "active_leases": [],
        "load": {
            "used_slots": 2,
            "capacity_slots": 3,
            "recommended_capacity_slots": 4,
            "build_capacity_slots": 3
        },
        "version": "0.1.0",
        "build_commit": "abc1234",
        "capabilities_digest": "sha256:fixture"
    });
    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/heartbeat",
        worker_headers(&token),
        Some(&heartbeat_raised),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let third = service
        .claim_next(&claim_ctx(worker, project, now()))
        .await
        .expect("claim query")
        .expect("third claim at raised reported capacity");
    assert_ne!(third.command.id, first.command.id);

    // Lower override to 1: claims stop immediately while active leases are above the limit,
    // even before the worker reports a lower capacity.
    let response = send_json(
        &app,
        Method::POST,
        &capacity_path,
        owner_session.mutation_headers(),
        Some(&json!({ "reason_code": "incident", "capacity_override": 1 })),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert!(
        service
            .claim_next(&claim_ctx(worker, project, now()))
            .await
            .expect("claim query")
            .is_none()
    );

    // Worker heartbeat lowering effective capacity below active count is accepted (active runs
    // finish) and stored; the response still carries desired override 1.
    let heartbeat_lowered = json!({
        "worker_id": worker,
        "status": WorkerRuntimeStatus::Busy,
        "active_leases": [],
        "load": {
            "used_slots": 3,
            "capacity_slots": 1,
            "recommended_capacity_slots": 4,
            "build_capacity_slots": 3
        },
        "version": "0.1.0",
        "build_commit": "abc1234",
        "capabilities_digest": "sha256:fixture"
    });
    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/heartbeat",
        worker_headers(&token),
        Some(&heartbeat_lowered),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let heartbeat: atrium_contracts::worker::HeartbeatResponse =
        serde_json::from_value(response.body).expect("lowered heartbeat response");
    assert_eq!(heartbeat.capacity_override, Some(1));
    let stored: i32 = sqlx::query_scalar("SELECT capacity_slots FROM workers WHERE id = $1")
        .bind(worker)
        .fetch_one(&app.pool)
        .await
        .expect("stored capacity");
    assert_eq!(stored, 1);
    assert!(
        service
            .claim_next(&claim_ctx(worker, project, now()))
            .await
            .expect("claim query")
            .is_none()
    );

    // Active runs finish: once no active leases remain, capacity 1 allows the final queued task.
    sqlx::query(
        "UPDATE worker_commands SET status = 'completed', finished_at = $2 \
         WHERE worker_id = $1 AND status IN ('claimed', 'running')",
    )
    .bind(worker)
    .bind(now())
    .execute(&app.pool)
    .await
    .expect("finish active commands");
    sqlx::query(
        "UPDATE runs SET status = 'succeeded', finished_at = $2 \
         WHERE worker_id = $1 AND status IN ('starting', 'running', 'waiting_for_approval')",
    )
    .bind(worker)
    .bind(now())
    .execute(&app.pool)
    .await
    .expect("finish active runs");
    let fourth = service
        .claim_next(&claim_ctx(worker, project, now()))
        .await
        .expect("claim query")
        .expect("claim after active runs finish at capacity 1");
    assert_ne!(fourth.command.id, first.command.id);
    assert!(
        service
            .claim_next(&claim_ctx(worker, project, now()))
            .await
            .expect("claim query")
            .is_none()
    );
}

#[tokio::test]
async fn registration_persists_hardware_profile_and_rejects_invalid_bounds() {
    let Some(db) = migrated_test_db_or_skip("p905b_worker_hardware").await else {
        return;
    };
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "p905b-hw-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p905b-hw-proj", "P905b Hardware", owner).await;
    let owner_session = login(&app, "p905b-hw-owner@example.test").await;
    let (token, _) =
        create_agent_token(&app.pool, owner, &[project], ALL_WORKER_SCOPES, None).await;

    let mut body = register_body("p905b-hw-worker", 4, Some(8), Some(2));
    body["capabilities"]["hardware"] = json!({
        "logical_cores": 16,
        "physical_cores": 8,
        "total_ram_bytes": 68_719_476_736_u64
    });
    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/register",
        worker_headers(&token),
        Some(&body),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let registered: RegisterResponse =
        serde_json::from_value(response.body).expect("register response");
    let worker = registered.worker_id.as_uuid();

    let row = sqlx::query("SELECT capabilities FROM workers WHERE id = $1")
        .bind(worker)
        .fetch_one(&app.pool)
        .await
        .expect("worker row");
    let capabilities: Json<Value> = row.get("capabilities");
    assert_eq!(capabilities.0["hardware"]["logical_cores"], 16);
    assert_eq!(capabilities.0["hardware"]["physical_cores"], 8);
    assert_eq!(
        capabilities.0["hardware"]["total_ram_bytes"],
        68_719_476_736_u64
    );

    let detail = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/ops/workers/{worker}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
    assert_eq!(detail.body["capabilities"]["hardware"]["logical_cores"], 16);
    assert_eq!(detail.body["capabilities"]["hardware"]["physical_cores"], 8);
    assert_eq!(
        detail.body["capabilities"]["hardware"]["total_ram_bytes"],
        68_719_476_736_u64
    );

    // Out-of-range hardware values fail contract validation instead of persisting.
    let mut invalid = register_body("p905b-hw-invalid", 2, Some(2), Some(2));
    invalid["capabilities"]["hardware"] = json!({
        "logical_cores": 0,
        "physical_cores": 8192,
        "total_ram_bytes": 1_099_511_627_777_u64
    });
    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/register",
        worker_headers(&token),
        Some(&invalid),
    )
    .await;
    response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
}

#[tokio::test]
async fn heartbeat_persists_bounded_opencode_live_probe_and_ops_detail_exposes_it() {
    let Some(db) = migrated_test_db_or_skip("p905b_worker_live").await else {
        return;
    };
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "p905b-live-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p905b-live-proj", "P905b Live", owner).await;
    let owner_session = login(&app, "p905b-live-owner@example.test").await;
    let (token, _) =
        create_agent_token(&app.pool, owner, &[project], ALL_WORKER_SCOPES, None).await;
    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/register",
        worker_headers(&token),
        Some(&register_body("p905b-live-worker", 2, Some(2), Some(2))),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let registered: RegisterResponse =
        serde_json::from_value(response.body).expect("register response");
    let worker = registered.worker_id.as_uuid();

    let live = json!({
        "online": true,
        "version": "0.15.2",
        "message": "OpenCode API reachable.",
        "sessions": [{
            "session_id": "ses_live_1",
            "status": "busy",
            "title": "Builder session"
        }],
        "probed_at": NOW
    });
    let disk = json!({
        "pressure": "stop", "local_free_bytes": 100_000_000_000_u64,
        "host_free_bytes": 31_000_000_000_u64, "host_required": true,
        "cleanup_enabled": true, "removed_bytes": 1_048_576, "cache_gib": 20
    });
    let mut heartbeat = json!({
        "worker_id": worker,
        "status": WorkerRuntimeStatus::Idle,
        "active_leases": [],
        "load": { "used_slots": 0, "capacity_slots": 2, "recommended_capacity_slots": 2, "build_capacity_slots": 2 },
        "version": "0.1.0",
        "build_commit": "abc1234",
        "capabilities_digest": "sha256:p905b-live",
        "opencode_live": live, "disk": disk
    });
    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/heartbeat",
        worker_headers(&token),
        Some(&heartbeat),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);

    let row = sqlx::query("SELECT capabilities FROM workers WHERE id = $1")
        .bind(worker)
        .fetch_one(&app.pool)
        .await
        .expect("worker row");
    let capabilities: Json<Value> = row.get("capabilities");
    assert_eq!(capabilities.0["opencode_live"]["online"], true);
    assert_eq!(capabilities.0["disk"], disk);
    assert_eq!(capabilities.0["opencode_live"]["version"], "0.15.2");
    assert_eq!(
        capabilities.0["opencode_live"]["sessions"][0]["session_id"],
        "ses_live_1"
    );

    let detail = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/ops/workers/{worker}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
    assert_eq!(detail.body["capabilities"]["opencode_live"]["online"], true);
    assert_eq!(detail.body["capabilities"]["disk"], disk);
    assert_eq!(
        detail.body["capabilities"]["opencode_live"]["message"],
        "OpenCode API reachable."
    );
    assert_eq!(
        detail.body["capabilities"]["opencode_live"]["sessions"][0]["title"],
        "Builder session"
    );

    // A legacy heartbeat must clear stale disk and probe data together.
    let mut legacy = heartbeat.clone();
    legacy.as_object_mut().unwrap().remove("disk");
    legacy.as_object_mut().unwrap().remove("opencode_live");
    // Too many sessions fail contract validation before persistence.
    let sessions: Vec<Value> = (0..17)
        .map(|index| json!({"session_id": format!("ses_{index}")}))
        .collect();
    heartbeat["opencode_live"] = json!({
        "online": true,
        "message": "too many",
        "sessions": sessions,
        "probed_at": NOW
    });
    let invalid = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/heartbeat",
        worker_headers(&token),
        Some(&heartbeat),
    )
    .await;
    invalid.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let row = sqlx::query("SELECT capabilities FROM workers WHERE id = $1")
        .bind(worker)
        .fetch_one(&app.pool)
        .await
        .expect("worker row");
    let capabilities: Json<Value> = row.get("capabilities");
    assert_eq!(
        capabilities.0["opencode_live"]["sessions"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
    assert_eq!(capabilities.0["disk"], disk);
    let cleared = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/heartbeat",
        worker_headers(&token),
        Some(&legacy),
    )
    .await;
    assert_eq!(cleared.status, StatusCode::OK, "{}", cleared.text);
    let (capabilities,): (Json<Value>,) =
        sqlx::query_as("SELECT capabilities FROM workers WHERE id=$1")
            .bind(worker)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert!(capabilities.get("disk").is_none());
    assert!(capabilities.get("opencode_live").is_none());
    assert!(capabilities.get("opencode").is_some());
}

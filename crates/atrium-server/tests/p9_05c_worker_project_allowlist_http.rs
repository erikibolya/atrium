//! Worker project-allowlist extension Ops action tests (real PostgreSQL + HTTP).
//!
//! Covers interactive-session-only authorization/CSRF, validation of worker/token/project/loop
//! state, one-row allowlist expansion without token rotation or loop start, audit/event and
//! idempotent replay, unchanged identity/secrets, redaction, and a subsequent claim of work in
//! the newly allowed project after a separate loop resume.

#![allow(clippy::too_many_lines, clippy::similar_names)]

mod p7_03_support;
mod support;

use std::sync::Arc;

use atrium_contracts::ops_actions::OpsWorkerProjectAllowResponse;
use atrium_contracts::worker::{ClaimRequest, ClaimResponse, CommandKind};
use atrium_core::TaskKind;
use atrium_server::queue::{CreateTaskInput, QueueActor, QueueService, QueueTaskRequest};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use serde_json::{Value, json};
use sqlx::types::Json;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use p7_03_support::{
    TestApp, add_membership, bearer_headers, create_agent_token, create_pat, dt, login,
    seed_account, seed_project, seed_worker_at, send_json,
};
use support::db::TestDatabase;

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

/// These regression tests must never pass silently before their first assertion: require an
/// isolated PostgreSQL database (`TEST_DATABASE_URL` or `DATABASE_URL`) and fail loudly otherwise.
async fn migrated_test_db(test_name: &str) -> TestDatabase {
    TestDatabase::create_migrated()
        .await
        .unwrap_or_else(|error| {
            panic!(
                "{test_name}: requires isolated PostgreSQL via TEST_DATABASE_URL or DATABASE_URL: {error}"
            )
        })
}

fn worker_headers(token: &str) -> HeaderMap {
    let mut headers = bearer_headers(token);
    headers.insert(
        HeaderName::from_static("x-atrium-protocol"),
        HeaderValue::from_static("1"),
    );
    headers
}

async fn set_loop_state(pool: &PgPool, project_id: Uuid, state: &str) {
    sqlx::query(
        "UPDATE project_loops SET state = $2, revision = revision + 1, updated_at = $3 \
         WHERE project_id = $1",
    )
    .bind(project_id)
    .bind(state)
    .bind(now())
    .execute(pool)
    .await
    .expect("update loop state");
}

async fn binding_rows(pool: &PgPool, token_id: Uuid) -> Vec<Uuid> {
    sqlx::query_scalar(
        "SELECT project_id FROM agent_token_projects WHERE token_id = $1 ORDER BY project_id",
    )
    .bind(token_id)
    .fetch_all(pool)
    .await
    .expect("binding rows")
}

async fn action_audit_rows(pool: &PgPool, action: &str) -> Vec<Value> {
    let rows = sqlx::query(
        "SELECT actor_type, actor_account_id, action, target_type, target_id, project_id, outcome, \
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
                "project_id": row
                    .try_get::<Option<Uuid>, _>("project_id")
                    .expect("project_id")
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

async fn wait_for_blocked_query(pool: &PgPool, needle: &str) {
    for _ in 0..300 {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity \
             WHERE datname = current_database() AND pid <> pg_backend_pid() \
               AND wait_event_type = 'Lock' AND query ILIKE '%' || $1 || '%'",
        )
        .bind(needle)
        .fetch_one(pool)
        .await
        .expect("pg_stat_activity");
        if waiting > 0 {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("expected a request blocked on a lock matching {needle}");
}

async fn idempotency_row_count(pool: &PgPool, key: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM knowledge_idempotency_keys WHERE idempotency_key = $1")
        .bind(key)
        .fetch_one(pool)
        .await
        .expect("idempotency row count")
}

async fn action_event_rows(pool: &PgPool) -> Vec<(Option<Uuid>, Option<Uuid>, Value)> {
    let rows = sqlx::query(
        "SELECT project_id, worker_id, payload FROM events \
         WHERE type = 'ops.action_performed' ORDER BY seq ASC",
    )
    .fetch_all(pool)
    .await
    .expect("events");
    rows.iter()
        .map(|row| {
            let payload: Json<Value> = row.try_get("payload").expect("payload");
            (
                row.try_get::<Option<Uuid>, _>("project_id")
                    .expect("project_id"),
                row.try_get::<Option<Uuid>, _>("worker_id")
                    .expect("worker_id"),
                payload.0,
            )
        })
        .collect()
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
            description: Some("Project allowlist test task".to_owned()),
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

async fn worker_snapshot(pool: &PgPool, worker_id: Uuid) -> Vec<String> {
    let row = sqlx::query(
        "SELECT worker_key, name, version, build_commit, status, capacity_slots, \
                registered_at::text AS registered_at, updated_at::text AS updated_at, \
                revoked_at::text AS revoked_at \
         FROM workers WHERE id = $1",
    )
    .bind(worker_id)
    .fetch_one(pool)
    .await
    .expect("worker snapshot");
    vec![
        row.get::<String, _>("worker_key"),
        row.get::<String, _>("name"),
        row.get::<String, _>("version"),
        row.get::<String, _>("build_commit"),
        row.get::<String, _>("status"),
        row.get::<i32, _>("capacity_slots").to_string(),
        row.get::<String, _>("registered_at"),
        row.get::<String, _>("updated_at"),
        format!("{:?}", row.get::<Option<String>, _>("revoked_at")),
    ]
}

async fn token_snapshot(pool: &PgPool, token_id: Uuid) -> Vec<String> {
    let row = sqlx::query(
        "SELECT worker_id::text AS worker_id, token_hash, token_prefix, array_to_string(scopes, ',') AS scopes, \
                expires_at::text AS expires_at, revoked_at::text AS revoked_at, \
                created_by::text AS created_by, created_at::text AS created_at, \
                updated_at::text AS updated_at, name \
         FROM agent_tokens WHERE id = $1",
    )
    .bind(token_id)
    .fetch_one(pool)
    .await
    .expect("token snapshot");
    vec![
        row.get::<Option<String>, _>("worker_id")
            .unwrap_or_default(),
        row.get::<String, _>("token_hash"),
        row.get::<String, _>("token_prefix"),
        row.get::<String, _>("scopes"),
        format!("{:?}", row.get::<Option<String>, _>("expires_at")),
        format!("{:?}", row.get::<Option<String>, _>("revoked_at")),
        row.get::<String, _>("created_by"),
        row.get::<String, _>("created_at"),
        row.get::<String, _>("updated_at"),
        row.get::<String, _>("name"),
    ]
}

#[tokio::test]
async fn project_allowlist_action_grants_one_project_preserves_identity_audits_replays_and_enables_claims()
 {
    let db = migrated_test_db("p950c_allow_success").await;
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "p950c-owner@example.test", "owner").await;
    let admin = seed_account(&app.pool, "p950c-admin@example.test", "admin").await;
    let existing = seed_project(&app.pool, "p950c-existing", "Existing Project", owner).await;
    let target = seed_project(&app.pool, "p950c-target", "Target Project B", owner).await;
    let other = seed_project(&app.pool, "p950c-other", "Other Project C", owner).await;
    set_loop_state(&app.pool, target, "paused").await;
    support::provision_programmers(&app.pool, target, 1).await;
    let _ = admin;
    let owner_session = login(&app, "p950c-owner@example.test").await;
    let admin_session = login(&app, "p950c-admin@example.test").await;
    let worker = seed_worker_at(&app.pool, "p950c-main-worker", now(), &["run_task"]).await;
    let (token_plain, token_id) = create_agent_token(
        &app.pool,
        owner,
        &[existing],
        ALL_WORKER_SCOPES,
        Some(worker),
    )
    .await;
    let expires_at = now() + time::Duration::days(2);
    sqlx::query("UPDATE agent_tokens SET expires_at = $2 WHERE id = $1")
        .bind(token_id)
        .bind(expires_at)
        .execute(&app.pool)
        .await
        .expect("set token expiry");

    let worker_before = worker_snapshot(&app.pool, worker).await;
    let token_before = token_snapshot(&app.pool, token_id).await;
    let token_hash = token_before[1].clone();
    let worker_count_before: i64 = sqlx::query_scalar("SELECT count(*) FROM workers")
        .fetch_one(&app.pool)
        .await
        .expect("worker count");
    let token_count_before: i64 = sqlx::query_scalar("SELECT count(*) FROM agent_tokens")
        .fetch_one(&app.pool)
        .await
        .expect("token count");
    assert_eq!(binding_rows(&app.pool, token_id).await, vec![existing]);

    let detail_before = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/ops/workers/{worker}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        detail_before.status,
        StatusCode::OK,
        "{}",
        detail_before.text
    );
    let allowlist_before = detail_before.body["project_allowlist"]
        .as_array()
        .expect("allowlist before");
    assert_eq!(allowlist_before.len(), 1);
    assert_eq!(allowlist_before[0]["project_id"], existing.to_string());
    assert_eq!(allowlist_before[0]["name"], "Existing Project");

    let path = format!("/api/v1/ops/actions/workers/{worker}/project-allowlist");
    let note_secret = format!("{token_plain} atr_pat_TEST_p950c_secret");
    let body = json!({
        "reason_code": "maintenance",
        "note": note_secret,
        "project_id": target,
        "confirm_project_name": "Target Project B",
        "confirm_worker_name": "Worker p950c-main-worker"
    });
    let mut headers = admin_session.mutation_headers();
    headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("p950c-allow-project-1"),
    );
    let response = send_json(&app, Method::POST, &path, headers.clone(), Some(&body)).await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let parsed: OpsWorkerProjectAllowResponse =
        serde_json::from_value(response.body.clone()).expect("allow response");
    assert_eq!(parsed.worker_id.as_uuid(), worker);
    assert_eq!(parsed.project_id.as_uuid(), target);
    assert_eq!(parsed.project_name, "Target Project B");
    assert!(parsed.added);
    assert_eq!(parsed.allowlist_count, 2);
    assert!(!parsed.replayed);
    assert!(!response.text.contains(&token_plain));
    assert!(!response.text.contains(&token_hash));
    assert!(!response.text.contains("atr_pat_TEST_p950c_secret"));

    // Identity, token secret/scopes/expiry, worker registration and unrelated projects stay intact.
    assert_eq!(worker_snapshot(&app.pool, worker).await, worker_before);
    assert_eq!(token_snapshot(&app.pool, token_id).await, token_before);
    let mut expected_bindings = vec![existing, target];
    expected_bindings.sort_unstable();
    assert_eq!(binding_rows(&app.pool, token_id).await, expected_bindings);
    assert!(!binding_rows(&app.pool, token_id).await.contains(&other));
    let team_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM agent_token_teams WHERE token_id = $1")
            .bind(token_id)
            .fetch_one(&app.pool)
            .await
            .expect("team count");
    assert_eq!(team_count, 0);
    let worker_count_after: i64 = sqlx::query_scalar("SELECT count(*) FROM workers")
        .fetch_one(&app.pool)
        .await
        .expect("worker count");
    let token_count_after: i64 = sqlx::query_scalar("SELECT count(*) FROM agent_tokens")
        .fetch_one(&app.pool)
        .await
        .expect("token count");
    assert_eq!(worker_count_after, worker_count_before);
    assert_eq!(token_count_after, token_count_before);
    let loop_state: String =
        sqlx::query_scalar("SELECT state FROM project_loops WHERE project_id = $1")
            .bind(target)
            .fetch_one(&app.pool)
            .await
            .expect("loop state");
    assert_eq!(
        loop_state, "paused",
        "adding a project must not start the loop"
    );

    // Audit + realtime event are written once in the action transaction, redacted, secret-free.
    let audits = action_audit_rows(&app.pool, "ops.worker_project_allowed").await;
    assert_eq!(audits.len(), 1);
    let audit = &audits[0];
    assert_eq!(audit["target_type"], "worker");
    assert_eq!(audit["target_id"], worker.to_string());
    assert_eq!(audit["project_id"], target.to_string());
    assert_eq!(audit["metadata"]["operation"], "worker_project_allow");
    assert_eq!(audit["metadata"]["project_id"], target.to_string());
    assert_eq!(audit["metadata"]["added"], true);
    assert_eq!(audit["metadata"]["allowlist_count"], 2);
    assert_eq!(audit["metadata"]["loop_state"], "paused");
    let audit_text = serde_json::to_string(audit).expect("audit json");
    assert!(audit_text.contains("[REDACTED]"));
    assert!(!audit_text.contains(&token_plain));
    assert!(!audit_text.contains(&token_hash));
    assert!(!audit_text.contains("atr_pat_TEST_p950c_secret"));
    let events = action_event_rows(&app.pool).await;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].0, Some(target));
    assert_eq!(events[0].1, Some(worker));
    assert_eq!(events[0].2["action"], "ops.worker_project_allowed");
    assert_eq!(events[0].2["target_id"], worker.to_string());
    let event_text = serde_json::to_string(&events[0].2).expect("event json");
    assert!(!event_text.contains(&token_plain));
    assert!(!event_text.contains(&token_hash));

    // A normal GET reflects the persisted binding for the existing project plus exactly one new one.
    let detail_after = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/ops/workers/{worker}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail_after.status, StatusCode::OK, "{}", detail_after.text);
    let allowlist_after = detail_after.body["project_allowlist"]
        .as_array()
        .expect("allowlist after");
    assert_eq!(allowlist_after.len(), 2);
    let names: Vec<&str> = allowlist_after
        .iter()
        .filter_map(|item| item["name"].as_str())
        .collect();
    assert!(names.contains(&"Existing Project"));
    assert!(names.contains(&"Target Project B"));
    assert!(!detail_after.text.contains(&token_plain));
    assert!(!detail_after.text.contains(&token_hash));

    // Same Idempotency-Key replays the stored response without another row/audit/event.
    let replay = send_json(&app, Method::POST, &path, headers.clone(), Some(&body)).await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(
        replay
            .header("x-atrium-idempotent-replay")
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("true")
    );
    assert_eq!(replay.body["added"], true);
    assert_eq!(replay.body["allowlist_count"], 2);
    assert_eq!(binding_rows(&app.pool, token_id).await.len(), 2);
    assert_eq!(
        action_audit_rows(&app.pool, "ops.worker_project_allowed")
            .await
            .len(),
        1
    );
    assert_eq!(action_event_rows(&app.pool).await.len(), 1);

    let conflict = send_json(
        &app,
        Method::POST,
        &path,
        headers,
        Some(&json!({
            "reason_code": "maintenance",
            "project_id": other,
            "confirm_project_name": "Other Project C",
            "confirm_worker_name": "Worker p950c-main-worker"
        })),
    )
    .await;
    conflict.assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    assert_eq!(binding_rows(&app.pool, token_id).await.len(), 2);

    // A new key repeating the same logical allow is an audited no-op with no duplicate binding.
    let repeat = send_json(
        &app,
        Method::POST,
        &path,
        admin_session.mutation_headers(),
        Some(&body),
    )
    .await;
    assert_eq!(repeat.status, StatusCode::OK, "{}", repeat.text);
    let repeated: OpsWorkerProjectAllowResponse =
        serde_json::from_value(repeat.body).expect("repeat response");
    assert!(!repeated.added);
    assert!(repeated.replayed);
    assert_eq!(repeated.allowlist_count, 2);
    assert_eq!(binding_rows(&app.pool, token_id).await.len(), 2);
    let audits = action_audit_rows(&app.pool, "ops.worker_project_allowed").await;
    assert_eq!(audits.len(), 2);
    assert_eq!(audits[1]["metadata"]["added"], false);
    assert_eq!(audits[1]["metadata"]["replayed"], true);
    assert_eq!(action_event_rows(&app.pool).await.len(), 2);

    // The queued work is not claimable while the target loop remains paused.
    let service = QueueService::new(app.pool.clone());
    let task_id = create_queued_task(&service, target, owner, "New project task", now()).await;
    let claim_body = serde_json::to_value(ClaimRequest {
        worker_id: atrium_contracts::ids::WorkerId::from_uuid(worker),
        available_slots: 1,
        supported_kinds: vec![CommandKind::RunTask],
        wait_ms: 0,
    })
    .expect("claim body");
    let paused_claim = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/claim",
        worker_headers(&token_plain),
        Some(&claim_body),
    )
    .await;
    assert_eq!(
        paused_claim.status,
        StatusCode::NO_CONTENT,
        "paused loop must not dispatch: {}",
        paused_claim.text
    );

    // Separately start the target loop, then the same worker and token claim its work.
    let resumed = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/loops/{target}/resume"),
        admin_session.mutation_headers(),
        Some(&json!({ "reason_code": "deploy", "note": "start after clone prepared" })),
    )
    .await;
    assert_eq!(resumed.status, StatusCode::OK, "{}", resumed.text);
    assert_eq!(resumed.body["state"], "active");
    let claimed = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/claim",
        worker_headers(&token_plain),
        Some(&claim_body),
    )
    .await;
    assert_eq!(claimed.status, StatusCode::OK, "{}", claimed.text);
    let claim: ClaimResponse = serde_json::from_value(claimed.body).expect("claim response");
    assert_eq!(claim.command.project_id.as_uuid(), target);
    assert_eq!(
        claim.command.task_id.map(atrium_contracts::TaskId::as_uuid),
        Some(task_id)
    );
    // The original identity and token secret/expiry remain unchanged after the claim too.
    assert_eq!(worker_snapshot(&app.pool, worker).await, worker_before);
    assert_eq!(token_snapshot(&app.pool, token_id).await, token_before);
}

#[tokio::test]
async fn project_allowlist_action_rejects_unauthorized_and_invalid_cases_without_changes() {
    let db = migrated_test_db("p950c_allow_rejections").await;
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "p950c-rej-owner@example.test", "owner").await;
    let admin = seed_account(&app.pool, "p950c-rej-admin@example.test", "admin").await;
    let member = seed_account(&app.pool, "p950c-rej-member@example.test", "member").await;
    let existing = seed_project(&app.pool, "p950c-rej-existing", "Existing Project", owner).await;
    let target = seed_project(&app.pool, "p950c-rej-target", "Paused Target", owner).await;
    let active_project = seed_project(&app.pool, "p950c-rej-active", "Active Loop", owner).await;
    let archived = seed_project(&app.pool, "p950c-rej-archived", "Archived Project", owner).await;
    let deleted = seed_project(&app.pool, "p950c-rej-deleted", "Deleted Project", owner).await;
    add_membership(&app.pool, existing, member, "manager", owner).await;
    set_loop_state(&app.pool, target, "paused").await;
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = $2 WHERE id = $1")
        .bind(archived)
        .bind(now())
        .execute(&app.pool)
        .await
        .expect("archive project");
    sqlx::query("UPDATE projects SET deleted_at = $2 WHERE id = $1")
        .bind(deleted)
        .bind(now())
        .execute(&app.pool)
        .await
        .expect("delete project");
    let owner_session = login(&app, "p950c-rej-owner@example.test").await;
    let member_session = login(&app, "p950c-rej-member@example.test").await;
    let _ = admin;
    let worker = seed_worker_at(&app.pool, "p950c-rej-worker", now(), &["run_task"]).await;
    let (token_plain, token_id) = create_agent_token(
        &app.pool,
        owner,
        &[existing],
        ALL_WORKER_SCOPES,
        Some(worker),
    )
    .await;
    sqlx::query("UPDATE agent_tokens SET expires_at = $2 WHERE id = $1")
        .bind(token_id)
        .bind(now() + time::Duration::days(2))
        .execute(&app.pool)
        .await
        .expect("set token expiry");
    let path = format!("/api/v1/ops/actions/workers/{worker}/project-allowlist");
    let valid_body = json!({
        "reason_code": "maintenance",
        "project_id": target,
        "confirm_project_name": "Paused Target",
        "confirm_worker_name": "Worker p950c-rej-worker"
    });
    let assert_unchanged = |bindings: &[Uuid]| {
        assert_eq!(bindings, &[existing]);
    };

    // CSRF is required for cookie sessions on unsafe methods.
    let response = send_json(
        &app,
        Method::POST,
        &path,
        owner_session.read_headers(),
        Some(&valid_body),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "csrf_failed");
    assert_unchanged(&binding_rows(&app.pool, token_id).await);

    // Ordinary member session denied.
    let response = send_json(
        &app,
        Method::POST,
        &path,
        member_session.mutation_headers(),
        Some(&valid_body),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "forbidden");
    assert_unchanged(&binding_rows(&app.pool, token_id).await);

    // PATs (even writable ops:action or ops:admin owners) are denied: interactive session only.
    let (action_pat, _) = create_pat(
        &app.pool,
        owner,
        &[],
        &["ops:action"],
        false,
        "p950c-action-pat",
    )
    .await;
    let response = send_json(
        &app,
        Method::POST,
        &path,
        bearer_headers(&action_pat),
        Some(&valid_body),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    assert_unchanged(&binding_rows(&app.pool, token_id).await);
    let (admin_pat, _) = create_pat(
        &app.pool,
        owner,
        &[],
        &["ops:admin"],
        false,
        "p950c-admin-pat",
    )
    .await;
    let response = send_json(
        &app,
        Method::POST,
        &path,
        bearer_headers(&admin_pat),
        Some(&valid_body),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    assert_unchanged(&binding_rows(&app.pool, token_id).await);

    // Agent tokens are restricted to worker routes.
    let response = send_json(
        &app,
        Method::POST,
        &path,
        bearer_headers(&token_plain),
        Some(&valid_body),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    assert_unchanged(&binding_rows(&app.pool, token_id).await);

    // Validation rejects missing/unknown fields and over-long notes before any lock/write.
    let response = send_json(
        &app,
        Method::POST,
        &path,
        owner_session.mutation_headers(),
        Some(&json!({
            "reason_code": "maintenance",
            "project_id": target,
            "confirm_project_name": "Paused Target"
        })),
    )
    .await;
    response.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    assert_unchanged(&binding_rows(&app.pool, token_id).await);
    for invalid in [
        json!({
            "reason_code": "maintenance",
            "project_id": target,
            "confirm_project_name": "   ",
            "confirm_worker_name": "Worker p950c-rej-worker"
        }),
        json!({
            "reason_code": "maintenance",
            "project_id": target,
            "confirm_project_name": "Paused Target",
            "confirm_worker_name": "Worker p950c-rej-worker",
            "note": "x".repeat(501)
        }),
    ] {
        let response = send_json(
            &app,
            Method::POST,
            &path,
            owner_session.mutation_headers(),
            Some(&invalid),
        )
        .await;
        response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        assert_unchanged(&binding_rows(&app.pool, token_id).await);
    }
    let response = send_json(
        &app,
        Method::POST,
        &path,
        owner_session.mutation_headers(),
        Some(&json!({
            "reason_code": "maintenance",
            "project_id": target,
            "confirm_project_name": "Paused Target",
            "confirm_worker_name": "Worker p950c-rej-worker",
            "unexpected": true
        })),
    )
    .await;
    response.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    assert_unchanged(&binding_rows(&app.pool, token_id).await);

    // Unknown worker.
    let response = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/ops/actions/workers/{}/project-allowlist",
            Uuid::now_v7()
        ),
        owner_session.mutation_headers(),
        Some(&valid_body),
    )
    .await;
    response.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Confirmation mismatches.
    for body in [
        json!({
            "reason_code": "maintenance",
            "project_id": target,
            "confirm_project_name": "Wrong Project",
            "confirm_worker_name": "Worker p950c-rej-worker"
        }),
        json!({
            "reason_code": "maintenance",
            "project_id": target,
            "confirm_project_name": "Paused Target",
            "confirm_worker_name": "Wrong Worker"
        }),
    ] {
        let response = send_json(
            &app,
            Method::POST,
            &path,
            owner_session.mutation_headers(),
            Some(&body),
        )
        .await;
        response.assert_error(StatusCode::CONFLICT, "conflict");
        assert_eq!(
            response.body["error"]["details"]["reason_code"],
            "confirmation_mismatch"
        );
        assert_unchanged(&binding_rows(&app.pool, token_id).await);
    }

    // Target loop active/draining, archived or deleted.
    for state in ["active", "draining"] {
        set_loop_state(&app.pool, target, state).await;
        let response = send_json(
            &app,
            Method::POST,
            &path,
            owner_session.mutation_headers(),
            Some(&valid_body),
        )
        .await;
        response.assert_error(StatusCode::CONFLICT, "conflict");
        assert_eq!(
            response.body["error"]["details"]["reason_code"],
            "loop_not_paused"
        );
        assert_unchanged(&binding_rows(&app.pool, token_id).await);
    }
    set_loop_state(&app.pool, target, "paused").await;
    let response = send_json(
        &app,
        Method::POST,
        &path,
        owner_session.mutation_headers(),
        Some(&json!({
            "reason_code": "maintenance",
            "project_id": active_project,
            "confirm_project_name": "Active Loop",
            "confirm_worker_name": "Worker p950c-rej-worker"
        })),
    )
    .await;
    response.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        response.body["error"]["details"]["reason_code"],
        "loop_not_paused"
    );
    assert_unchanged(&binding_rows(&app.pool, token_id).await);
    let response = send_json(
        &app,
        Method::POST,
        &path,
        owner_session.mutation_headers(),
        Some(&json!({
            "reason_code": "maintenance",
            "project_id": archived,
            "confirm_project_name": "Archived Project",
            "confirm_worker_name": "Worker p950c-rej-worker"
        })),
    )
    .await;
    response.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        response.body["error"]["details"]["reason_code"],
        "project_not_active"
    );
    assert_unchanged(&binding_rows(&app.pool, token_id).await);
    let response = send_json(
        &app,
        Method::POST,
        &path,
        owner_session.mutation_headers(),
        Some(&json!({
            "reason_code": "maintenance",
            "project_id": deleted,
            "confirm_project_name": "Deleted Project",
            "confirm_worker_name": "Worker p950c-rej-worker"
        })),
    )
    .await;
    response.assert_error(StatusCode::NOT_FOUND, "not_found");
    assert_unchanged(&binding_rows(&app.pool, token_id).await);

    // Worker revoked.
    sqlx::query("UPDATE workers SET revoked_at = $2, status = 'offline' WHERE id = $1")
        .bind(worker)
        .bind(now())
        .execute(&app.pool)
        .await
        .expect("revoke worker");
    let response = send_json(
        &app,
        Method::POST,
        &path,
        owner_session.mutation_headers(),
        Some(&valid_body),
    )
    .await;
    response.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        response.body["error"]["details"]["reason_code"],
        "worker_revoked"
    );
    sqlx::query("UPDATE workers SET revoked_at = NULL, status = 'idle' WHERE id = $1")
        .bind(worker)
        .execute(&app.pool)
        .await
        .expect("restore worker");
    assert_unchanged(&binding_rows(&app.pool, token_id).await);

    // Worker with no bound agent token.
    let unbound_worker = seed_worker_at(&app.pool, "p950c-rej-unbound", now(), &["run_task"]).await;
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/workers/{unbound_worker}/project-allowlist"),
        owner_session.mutation_headers(),
        Some(&json!({
            "reason_code": "maintenance",
            "project_id": target,
            "confirm_project_name": "Paused Target",
            "confirm_worker_name": "Worker p950c-rej-unbound"
        })),
    )
    .await;
    response.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        response.body["error"]["details"]["reason_code"],
        "worker_token_binding_missing"
    );

    // Token revoked, expired, missing claim scope or team-restricted.
    sqlx::query("UPDATE agent_tokens SET revoked_at = $2 WHERE id = $1")
        .bind(token_id)
        .bind(now())
        .execute(&app.pool)
        .await
        .expect("revoke token");
    let response = send_json(
        &app,
        Method::POST,
        &path,
        owner_session.mutation_headers(),
        Some(&valid_body),
    )
    .await;
    response.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        response.body["error"]["details"]["reason_code"],
        "agent_token_revoked"
    );
    sqlx::query("UPDATE agent_tokens SET revoked_at = NULL WHERE id = $1")
        .bind(token_id)
        .execute(&app.pool)
        .await
        .expect("restore token revocation");

    sqlx::query("UPDATE agent_tokens SET expires_at = $2 WHERE id = $1")
        .bind(token_id)
        .bind(now() - time::Duration::hours(1))
        .execute(&app.pool)
        .await
        .expect("expire token");
    let response = send_json(
        &app,
        Method::POST,
        &path,
        owner_session.mutation_headers(),
        Some(&valid_body),
    )
    .await;
    response.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        response.body["error"]["details"]["reason_code"],
        "agent_token_expired"
    );
    sqlx::query("UPDATE agent_tokens SET expires_at = $2 WHERE id = $1")
        .bind(token_id)
        .bind(now() + time::Duration::days(2))
        .execute(&app.pool)
        .await
        .expect("restore token expiry");

    sqlx::query("UPDATE agent_tokens SET scopes = ARRAY['worker:register','worker:heartbeat'] WHERE id = $1")
        .bind(token_id)
        .execute(&app.pool)
        .await
        .expect("remove claim scope");
    let response = send_json(
        &app,
        Method::POST,
        &path,
        owner_session.mutation_headers(),
        Some(&valid_body),
    )
    .await;
    response.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        response.body["error"]["details"]["reason_code"],
        "agent_token_missing_claim_scope"
    );
    let scopes: Vec<String> = ALL_WORKER_SCOPES
        .iter()
        .map(|scope| (*scope).to_owned())
        .collect();
    sqlx::query("UPDATE agent_tokens SET scopes = $2 WHERE id = $1")
        .bind(token_id)
        .bind(&scopes)
        .execute(&app.pool)
        .await
        .expect("restore token scopes");

    let team_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM teams WHERE project_id = $1 ORDER BY is_default DESC, id LIMIT 1",
    )
    .bind(target)
    .fetch_one(&app.pool)
    .await
    .expect("team id");
    sqlx::query(
        "INSERT INTO agent_token_teams (token_id, team_id, created_at) VALUES ($1, $2, $3)",
    )
    .bind(token_id)
    .bind(team_id)
    .bind(now())
    .execute(&app.pool)
    .await
    .expect("restrict token to team");
    let response = send_json(
        &app,
        Method::POST,
        &path,
        owner_session.mutation_headers(),
        Some(&valid_body),
    )
    .await;
    response.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        response.body["error"]["details"]["reason_code"],
        "agent_token_team_restricted"
    );
    sqlx::query("DELETE FROM agent_token_teams WHERE token_id = $1")
        .bind(token_id)
        .execute(&app.pool)
        .await
        .expect("remove team restriction");
    assert_unchanged(&binding_rows(&app.pool, token_id).await);

    // Ambiguous binding (two rows bound to one worker, only possible if the unique index is absent).
    sqlx::query("DROP INDEX agent_tokens_worker_id_key")
        .execute(&app.pool)
        .await
        .expect("drop unique binding index for fixture");
    let (_second_plain, second_id) = create_agent_token(
        &app.pool,
        owner,
        &[existing],
        ALL_WORKER_SCOPES,
        Some(worker),
    )
    .await;
    let response = send_json(
        &app,
        Method::POST,
        &path,
        owner_session.mutation_headers(),
        Some(&valid_body),
    )
    .await;
    response.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        response.body["error"]["details"]["reason_code"],
        "worker_token_binding_ambiguous"
    );
    assert_eq!(binding_rows(&app.pool, token_id).await, vec![existing]);
    assert_eq!(binding_rows(&app.pool, second_id).await, vec![existing]);
    assert!(
        action_audit_rows(&app.pool, "ops.worker_project_allowed")
            .await
            .is_empty(),
        "rejected cases must not write success audits"
    );
}

#[tokio::test]
async fn project_allowlist_action_rolls_back_when_token_expires_during_lock_wait() {
    let db = migrated_test_db("p950c_allow_clock_token").await;
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "p950c-clock-token-owner@example.test", "owner").await;
    let existing = seed_project(&app.pool, "p950c-clock-existing", "Existing Project", owner).await;
    let target = seed_project(&app.pool, "p950c-clock-target", "Clock Target", owner).await;
    set_loop_state(&app.pool, target, "paused").await;
    let owner_session = login(&app, "p950c-clock-token-owner@example.test").await;
    let worker = seed_worker_at(&app.pool, "p950c-clock-token-worker", now(), &["run_task"]).await;
    let (_token_plain, token_id) = create_agent_token(
        &app.pool,
        owner,
        &[existing],
        ALL_WORKER_SCOPES,
        Some(worker),
    )
    .await;
    sqlx::query("UPDATE agent_tokens SET expires_at = $2 WHERE id = $1")
        .bind(token_id)
        .bind(now() + time::Duration::minutes(30))
        .execute(&app.pool)
        .await
        .expect("set short token expiry");

    let path = format!("/api/v1/ops/actions/workers/{worker}/project-allowlist");
    let body = json!({
        "reason_code": "maintenance",
        "project_id": target,
        "confirm_project_name": "Clock Target",
        "confirm_worker_name": "Worker p950c-clock-token-worker"
    });
    let mut headers = owner_session.mutation_headers();
    headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("p950c-clock-token-1"),
    );

    // The request passes authentication and locks the worker/token, then waits on the project
    // row while the manual clock moves past the bound token expiry.
    let mut lock_tx = app.pool.begin().await.expect("lock tx");
    sqlx::query("SELECT id FROM projects WHERE id = $1 FOR UPDATE")
        .bind(target)
        .execute(lock_tx.as_mut())
        .await
        .expect("hold target project lock");
    let app = Arc::new(app);
    let task_app = app.clone();
    let task_path = path.clone();
    let task_headers = headers.clone();
    let task_body = body.clone();
    let task = tokio::spawn(async move {
        send_json(
            &task_app,
            Method::POST,
            &task_path,
            task_headers,
            Some(&task_body),
        )
        .await
    });
    wait_for_blocked_query(&app.pool, "FROM projects").await;
    app.set_now(now() + time::Duration::hours(1));
    lock_tx.commit().await.expect("release project lock");
    let response = task.await.expect("join action task");
    response.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        response.body["error"]["details"]["reason_code"],
        "agent_token_expired"
    );

    // The binding, audit/event and idempotency writes rolled back together.
    assert_eq!(binding_rows(&app.pool, token_id).await, vec![existing]);
    assert_eq!(
        action_audit_rows(&app.pool, "ops.worker_project_allowed")
            .await
            .len(),
        0
    );
    assert_eq!(action_event_rows(&app.pool).await.len(), 0);
    assert_eq!(
        idempotency_row_count(&app.pool, "p950c-clock-token-1").await,
        0
    );
}

#[tokio::test]
async fn project_allowlist_idempotency_replay_rechecks_session_after_lock_wait() {
    let db = migrated_test_db("p950c_allow_clock_replay").await;
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "p950c-clock-replay-owner@example.test", "owner").await;
    let existing = seed_project(&app.pool, "p950c-clock-replay-existing", "Existing", owner).await;
    let target = seed_project(
        &app.pool,
        "p950c-clock-replay-target",
        "Replay Target",
        owner,
    )
    .await;
    set_loop_state(&app.pool, target, "paused").await;
    let owner_session = login(&app, "p950c-clock-replay-owner@example.test").await;
    let worker = seed_worker_at(&app.pool, "p950c-clock-replay-worker", now(), &["run_task"]).await;
    let (_token_plain, token_id) = create_agent_token(
        &app.pool,
        owner,
        &[existing],
        ALL_WORKER_SCOPES,
        Some(worker),
    )
    .await;
    sqlx::query("UPDATE agent_tokens SET expires_at = $2 WHERE id = $1")
        .bind(token_id)
        .bind(now() + time::Duration::days(10))
        .execute(&app.pool)
        .await
        .expect("set token expiry");

    let path = format!("/api/v1/ops/actions/workers/{worker}/project-allowlist");
    let body = json!({
        "reason_code": "maintenance",
        "project_id": target,
        "confirm_project_name": "Replay Target",
        "confirm_worker_name": "Worker p950c-clock-replay-worker"
    });
    let mut headers = owner_session.mutation_headers();
    headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("p950c-clock-replay-1"),
    );
    let first = send_json(&app, Method::POST, &path, headers.clone(), Some(&body)).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let mut expected_bindings = vec![existing, target];
    expected_bindings.sort_unstable();
    assert_eq!(binding_rows(&app.pool, token_id).await, expected_bindings);

    // Hold the idempotency row so the replay request enters the handler at the original time and
    // then waits while the session expires.
    let mut lock_tx = app.pool.begin().await.expect("lock tx");
    sqlx::query(
        "SELECT idempotency_key FROM knowledge_idempotency_keys \
         WHERE idempotency_key = $1 FOR UPDATE",
    )
    .bind("p950c-clock-replay-1")
    .execute(lock_tx.as_mut())
    .await
    .expect("hold idempotency row lock");
    let app = Arc::new(app);
    let task_app = app.clone();
    let task_path = path.clone();
    let task_headers = headers.clone();
    let task_body = body.clone();
    let task = tokio::spawn(async move {
        send_json(
            &task_app,
            Method::POST,
            &task_path,
            task_headers,
            Some(&task_body),
        )
        .await
    });
    wait_for_blocked_query(&app.pool, "knowledge_idempotency_keys").await;
    app.set_now(now() + time::Duration::days(8));
    lock_tx.commit().await.expect("release idempotency lock");
    let replay = task.await.expect("join replay task");
    replay.assert_error(StatusCode::UNAUTHORIZED, "session_expired");
    assert_eq!(binding_rows(&app.pool, token_id).await, expected_bindings);
    assert_eq!(
        action_audit_rows(&app.pool, "ops.worker_project_allowed")
            .await
            .len(),
        1
    );
    assert_eq!(action_event_rows(&app.pool).await.len(), 1);
}

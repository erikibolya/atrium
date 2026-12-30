//! P7-03 real-Postgres concurrency/lease-race tests: expired-lease recovery, late stale results,
//! concurrent idempotent recover requests, worker revoke immediate claim/token rejection and
//! P2-01 expiry recovery without consuming task attempts.

#![allow(clippy::too_many_lines, clippy::similar_names)]

mod p7_03_support;
mod support;

use atrium_contracts::domain::{FailureReason, RunStatus};
use atrium_contracts::ops_actions::OpsRunActionResponse;
use atrium_server::queue::{
    AppendWorkerEventsRequest, ClaimContext, CommandCompletionStatus, CommandKind,
    CompleteCommandRequest, EnqueueRunTaskRequest, QueueActor, QueueError, QueueService,
    WorkerEventInput,
};
use axum::http::{HeaderName, HeaderValue, Method, StatusCode};
use serde_json::{Value, json};
use sqlx::Row;
use time::Duration;
use uuid::Uuid;

use p7_03_support::{
    TestApp, add_membership, bearer_headers, create_agent_token, dt, login, seed_account,
    seed_project, seed_task, seed_worker, send_json,
};
use support::db::migrated_test_db_or_skip;

const NOW: &str = "2026-12-15T12:35:00.000Z";

fn now() -> time::OffsetDateTime {
    dt(NOW)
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

async fn count_ops_audits(pool: &sqlx::PgPool, action: &str, target_id: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = $1 AND target_id = $2 \
         AND (metadata->>'replayed') = 'false'",
    )
    .bind(action)
    .bind(target_id)
    .fetch_one(pool)
    .await
    .expect("audit count")
}

#[tokio::test]
async fn lease_race_recovery_rejects_late_stale_results_and_is_concurrency_safe() {
    let Some(db) = migrated_test_db_or_skip(
        "lease_race_recovery_rejects_late_stale_results_and_is_concurrency_safe",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "p703-race-owner@example.test", "owner").await;
    let owner_session = login(&app, "p703-race-owner@example.test").await;
    let project = seed_project(&app.pool, "p703-race", "P703 Race", owner).await;
    let worker = seed_worker(&app.pool, "p703-race-worker").await;
    let queue = QueueService::new(app.pool.clone());

    // Scenario 1: claimed lease expires, recover succeeds, late stale result/event rejected.
    let task1 = seed_task(&app.pool, project, "Race one", "ready", 0, 0, 3, 3).await;
    let enqueue1 = queue
        .enqueue_run_task(&EnqueueRunTaskRequest {
            task_id: task1,
            idempotency_key: None,
            payload: json!({}),
            priority: None,
            actor: QueueActor::User(owner),
            now: now(),
        })
        .await
        .expect("enqueue1");
    let claimed1 = queue
        .claim_next(&claim_ctx(worker, project, now()))
        .await
        .expect("claim1")
        .expect("claimed1");
    let run1 = claimed1.run.as_ref().expect("run1").id;
    assert_eq!(claimed1.command.id, enqueue1.command.id);
    let claimed_attempts: i32 = sqlx::query_scalar("SELECT attempts_used FROM tasks WHERE id = $1")
        .bind(task1)
        .fetch_one(&app.pool)
        .await
        .expect("attempts");
    assert_eq!(claimed_attempts, 1);

    // Advance the manual server clock past the 120s lease TTL and recover via Ops HTTP action.
    let expired_at = now() + Duration::seconds(121);
    app.set_now(expired_at);
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/runs/{run1}/recover"),
        owner_session.mutation_headers(),
        Some(&json!({
            "reason_code": "stuck_lease",
            "note": "expired lease race",
            "expected_run_revision": 1
        })),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let parsed: OpsRunActionResponse =
        serde_json::from_value(response.body.clone()).expect("recover response");
    assert_eq!(parsed.run_status, RunStatus::Failed);
    assert_eq!(parsed.failure_reason, Some(FailureReason::LeaseExpired));
    assert_eq!(
        parsed.task_status,
        atrium_contracts::domain::TaskStatus::Ready
    );
    assert_eq!(parsed.attempts_used, 0);
    assert_eq!(parsed.infra_attempts, 1);
    assert!(!parsed.replayed);
    let new_command_id = parsed.new_command_id.expect("new command").as_uuid();

    // Late stale result with the original valid lease token is rejected as lease_lost and
    // cannot mutate the recovered run/task/command.
    let late_result = CompleteCommandRequest {
        command_id: claimed1.command.id,
        worker_id: worker,
        lease_id: claimed1.lease_id,
        lease_token: claimed1.lease_token.clone(),
        idempotency_key: Some(claimed1.command.idempotency_key.clone()),
        status: CommandCompletionStatus::Succeeded,
        result: Some(json!({ "summary": "too late" })),
        error: None,
        usage: None,
        artifacts: Vec::new(),
        started_at: claimed1.command.started_at,
        finished_at: Some(expired_at),
        now: expired_at,
    };
    let late_error = queue
        .complete_command_noop(&late_result)
        .await
        .expect_err("late stale result must be rejected");
    assert!(matches!(late_error, QueueError::LeaseLost));
    let late_events = AppendWorkerEventsRequest {
        command_id: claimed1.command.id,
        worker_id: worker,
        lease_id: claimed1.lease_id,
        lease_token: claimed1.lease_token.clone(),
        events: vec![WorkerEventInput {
            worker_seq: 1,
            event_type: "run.log".to_owned(),
            occurred_at: expired_at,
            payload: json!({ "message": "late event" }),
        }],
        now: expired_at,
    };
    let late_event_error = queue
        .append_worker_events(&late_events)
        .await
        .expect_err("late stale event batch must be rejected");
    assert!(matches!(late_event_error, QueueError::LeaseLost));

    // No duplicate runs/attempts were fabricated; exactly one fresh queued command exists.
    let run_count: i64 = sqlx::query_scalar("SELECT count(*) FROM runs WHERE task_id = $1")
        .bind(task1)
        .fetch_one(&app.pool)
        .await
        .expect("run count");
    assert_eq!(run_count, 1);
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
    let task_row = sqlx::query(
        "SELECT status, attempts_used, infra_attempts, queue_epoch FROM tasks WHERE id = $1",
    )
    .bind(task1)
    .fetch_one(&app.pool)
    .await
    .expect("task row");
    assert_eq!(task_row.get::<String, _>("status"), "ready");
    assert_eq!(task_row.get::<i32, _>("attempts_used"), 0);
    assert_eq!(task_row.get::<i32, _>("infra_attempts"), 1);
    let queued_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(task1)
    .fetch_one(&app.pool)
    .await
    .expect("queued count");
    assert_eq!(queued_count, 1);
    let new_command_status: String =
        sqlx::query_scalar("SELECT status FROM worker_commands WHERE id = $1")
            .bind(new_command_id)
            .fetch_one(&app.pool)
            .await
            .expect("new command status");
    assert_eq!(new_command_status, "queued");
    assert_eq!(
        count_ops_audits(&app.pool, "ops.run_recovered", run1).await,
        1
    );

    // Scenario 2: concurrent recover requests with the same Idempotency-Key produce one action.
    let task2 = seed_task(&app.pool, project, "Race two", "ready", 0, 0, 3, 3).await;
    sqlx::query("UPDATE tasks SET priority = 50 WHERE id = $1")
        .bind(task2)
        .execute(&app.pool)
        .await
        .expect("priority task2");
    let enqueue2 = queue
        .enqueue_run_task(&EnqueueRunTaskRequest {
            task_id: task2,
            idempotency_key: None,
            payload: json!({}),
            priority: None,
            actor: QueueActor::User(owner),
            now: expired_at,
        })
        .await
        .expect("enqueue2");
    let claimed2 = queue
        .claim_next(&claim_ctx(worker, project, expired_at))
        .await
        .expect("claim2")
        .expect("claimed2");
    let run2 = claimed2.run.as_ref().expect("run2").id;
    assert_eq!(claimed2.command.id, enqueue2.command.id);
    let expired_at_2 = expired_at + Duration::seconds(121);
    app.set_now(expired_at_2);
    let key = Uuid::now_v7().to_string();
    let mut headers = owner_session.mutation_headers();
    headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_str(&key).expect("idem key"),
    );
    let body = json!({ "reason_code": "stuck_lease", "note": "concurrent recover" });
    let uri = format!("/api/v1/ops/actions/runs/{run2}/recover");
    // Hold the first recovery at its command lock until the other request is
    // waiting on the same idempotency key. This forces a real overlap at
    // recovery admission even when one HTTP request authenticates faster.
    let mut blocker = app.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM worker_commands WHERE id=$1 FOR UPDATE")
        .bind(claimed2.command.id)
        .fetch_one(blocker.as_mut())
        .await
        .unwrap();
    let release = async {
        support::db::wait_for_row_waiter(&mut blocker, "recover command").await;
        support::db::wait_for_lock_wait(
            &app.pool,
            "INSERT INTO knowledge_idempotency_keys",
            Some(false),
            "concurrent recovery idempotency claim",
        )
        .await;
        blocker.commit().await.unwrap();
    };
    let (first, second, ()) = tokio::join!(
        send_json(&app, Method::POST, &uri, headers.clone(), Some(&body)),
        send_json(&app, Method::POST, &uri, headers.clone(), Some(&body)),
        release,
    );
    assert_eq!(first.status, StatusCode::OK, "first: {}", first.text);
    assert_eq!(second.status, StatusCode::OK, "second: {}", second.text);
    assert_eq!(first.body, second.body);
    let replay_headers = [
        first.header("x-atrium-idempotent-replay"),
        second.header("x-atrium-idempotent-replay"),
    ];
    assert_eq!(
        replay_headers
            .iter()
            .filter(|value| **value == Some("true"))
            .count(),
        1,
        "exactly one response is the idempotent replay"
    );
    assert_eq!(
        count_ops_audits(&app.pool, "ops.run_recovered", run2).await,
        1
    );
    let run2_count: i64 = sqlx::query_scalar("SELECT count(*) FROM runs WHERE task_id = $1")
        .bind(task2)
        .fetch_one(&app.pool)
        .await
        .expect("run2 count");
    assert_eq!(run2_count, 1);
    let task2_row =
        sqlx::query("SELECT status, attempts_used, infra_attempts FROM tasks WHERE id = $1")
            .bind(task2)
            .fetch_one(&app.pool)
            .await
            .expect("task2 row");
    assert_eq!(task2_row.get::<String, _>("status"), "ready");
    assert_eq!(task2_row.get::<i32, _>("attempts_used"), 0);
    assert_eq!(task2_row.get::<i32, _>("infra_attempts"), 1);
    let active2: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(task2)
    .fetch_one(&app.pool)
    .await
    .expect("active2");
    assert_eq!(active2, 1);

    // Scenario 3: result submission and recover race on the same expired lease. The result can
    // never succeed; recover reconciles once and late result is lease_lost.
    let task3 = seed_task(&app.pool, project, "Race three", "ready", 0, 0, 3, 3).await;
    sqlx::query("UPDATE tasks SET priority = 100 WHERE id = $1")
        .bind(task3)
        .execute(&app.pool)
        .await
        .expect("priority task3");
    let enqueue3 = queue
        .enqueue_run_task(&EnqueueRunTaskRequest {
            task_id: task3,
            idempotency_key: None,
            payload: json!({}),
            priority: None,
            actor: QueueActor::User(owner),
            now: expired_at_2,
        })
        .await
        .expect("enqueue3");
    let claimed3 = queue
        .claim_next(&claim_ctx(worker, project, expired_at_2))
        .await
        .expect("claim3")
        .expect("claimed3");
    let run3 = claimed3.run.as_ref().expect("run3").id;
    assert_eq!(claimed3.command.id, enqueue3.command.id);
    let expired_at_3 = expired_at_2 + Duration::seconds(121);
    app.set_now(expired_at_3);
    let queue_race = queue.clone();
    let result_request = CompleteCommandRequest {
        command_id: claimed3.command.id,
        worker_id: worker,
        lease_id: claimed3.lease_id,
        lease_token: claimed3.lease_token.clone(),
        idempotency_key: Some(claimed3.command.idempotency_key.clone()),
        status: CommandCompletionStatus::Succeeded,
        result: Some(json!({ "summary": "racing result" })),
        error: None,
        usage: None,
        artifacts: Vec::new(),
        started_at: claimed3.command.started_at,
        finished_at: Some(expired_at_3),
        now: expired_at_3,
    };
    let race_uri = format!("/api/v1/ops/actions/runs/{run3}/recover");
    let race_headers = owner_session.mutation_headers();
    let race_body = json!({ "reason_code": "stuck_lease" });
    let (http_result, queue_result) = tokio::join!(
        send_json(
            &app,
            Method::POST,
            &race_uri,
            race_headers,
            Some(&race_body)
        ),
        queue_race.complete_command_noop(&result_request)
    );
    assert_eq!(http_result.status, StatusCode::OK, "{}", http_result.text);
    assert!(
        matches!(queue_result, Err(QueueError::LeaseLost)),
        "racing result must be lease_lost: {queue_result:?}"
    );
    let task3_row =
        sqlx::query("SELECT status, attempts_used, infra_attempts FROM tasks WHERE id = $1")
            .bind(task3)
            .fetch_one(&app.pool)
            .await
            .expect("task3 row");
    assert_eq!(task3_row.get::<String, _>("status"), "ready");
    assert_eq!(task3_row.get::<i32, _>("attempts_used"), 0);
    assert_eq!(task3_row.get::<i32, _>("infra_attempts"), 1);
    let active3: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(task3)
    .fetch_one(&app.pool)
    .await
    .expect("active3");
    assert_eq!(active3, 1);

    // Audit/events for the raced recover are redacted and singular.
    let events: Vec<Value> = sqlx::query_scalar::<_, sqlx::types::Json<Value>>(
        "SELECT payload FROM events WHERE type = 'ops.action_performed' \
         AND payload->>'target_id' = $1",
    )
    .bind(run3.to_string())
    .fetch_all(&app.pool)
    .await
    .expect("events")
    .into_iter()
    .map(|value| value.0)
    .collect();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["reason_code"], "stuck_lease");
    let _ = task2;

    drop(app);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn worker_revoke_blocks_worker_routes_and_recovers_active_lease_without_attempt_loss() {
    let Some(db) = migrated_test_db_or_skip(
        "worker_revoke_blocks_worker_routes_and_recovers_active_lease_without_attempt_loss",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "p703-wrev-owner@example.test", "owner").await;
    let owner_session = login(&app, "p703-wrev-owner@example.test").await;
    let project = seed_project(&app.pool, "p703-wrev", "P703 Worker Revoke", owner).await;
    add_membership(&app.pool, project, owner, "manager", owner).await;
    let worker = seed_worker(&app.pool, "p703-wrev-worker").await;
    let (agent_token, agent_token_id) = create_agent_token(
        &app.pool,
        owner,
        &[project],
        &[
            "worker:heartbeat",
            "worker:claim",
            "worker:lease",
            "worker:events",
            "worker:result",
        ],
        Some(worker),
    )
    .await;
    let queue = QueueService::new(app.pool.clone());
    let task = seed_task(&app.pool, project, "Revoke active", "ready", 0, 0, 3, 3).await;
    let enqueue = queue
        .enqueue_run_task(&EnqueueRunTaskRequest {
            task_id: task,
            idempotency_key: None,
            payload: json!({}),
            priority: None,
            actor: QueueActor::User(owner),
            now: now(),
        })
        .await
        .expect("enqueue");
    let claimed = queue
        .claim_next(&claim_ctx(worker, project, now()))
        .await
        .expect("claim")
        .expect("claimed active command");
    assert_eq!(claimed.command.id, enqueue.command.id);
    let run_id = claimed.run.as_ref().expect("run").id;

    // Heartbeat/lease extend works before revocation (handler reachable with token).
    let mut lease_headers = bearer_headers(&agent_token);
    lease_headers.insert(
        HeaderName::from_static("x-atrium-protocol"),
        HeaderValue::from_static("1"),
    );
    let before = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/leases/{}/extend", claimed.lease_id),
        lease_headers.clone(),
        Some(&json!({
            "worker_id": worker,
            "lease_token": claimed.lease_token,
            "extend_ms": 30_000
        })),
    )
    .await;
    assert_eq!(before.status, StatusCode::OK, "{}", before.text);

    // Ops revoke: worker row/status/token revoked immediately and audited.
    let response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/workers/{worker}/revoke"),
        owner_session.mutation_headers(),
        Some(&json!({
            "reason_code": "worker_compromised",
            "note": "revoke during active lease"
        })),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["status"], "offline");
    assert_eq!(response.body["revoked_agent_tokens"], 1);
    assert_eq!(response.body["active_leases"], 1);
    assert!(!response.text.contains(&agent_token));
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
    let token_row = sqlx::query("SELECT revoked_at, token_hash FROM agent_tokens WHERE id = $1")
        .bind(agent_token_id)
        .fetch_one(&app.pool)
        .await
        .expect("token row");
    assert!(
        token_row
            .get::<Option<time::OffsetDateTime>, _>("revoked_at")
            .is_some()
    );
    let token_hash: String = token_row.get("token_hash");
    assert!(!response.text.contains(&token_hash));
    let audit_text: String = sqlx::query_scalar(
        "SELECT metadata::text FROM audit_events WHERE action = 'ops.worker_revoked' ORDER BY seq DESC LIMIT 1",
    )
    .fetch_one(&app.pool)
    .await
    .expect("audit metadata");
    assert!(!audit_text.contains(&token_hash));
    assert!(!audit_text.contains(&agent_token));
    let event_text: String = sqlx::query_scalar(
        "SELECT payload::text FROM events WHERE type = 'ops.action_performed' \
         AND payload->>'target_id' = $1 ORDER BY seq DESC LIMIT 1",
    )
    .bind(worker.to_string())
    .fetch_one(&app.pool)
    .await
    .expect("event payload");
    assert!(!event_text.contains(&token_hash));
    assert!(!event_text.contains(&agent_token));

    // Every worker route using the bound token is rejected immediately (401 invalid_token),
    // and the queue service refuses claims/renewals logically through the revoked worker row.
    let after_heartbeat = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/heartbeat",
        lease_headers.clone(),
        Some(&json!({
            "worker_id": worker,
            "status": "busy",
            "active_leases": [{
                "command_id": claimed.command.id,
                "lease_id": claimed.lease_id,
                "progress": 0.5,
                "started_at": NOW
            }],
            "load": { "used_slots": 1, "capacity_slots": 2 },
            "build_commit": "abc123",
            "version": "0.1.0"
        })),
    )
    .await;
    after_heartbeat.assert_error(StatusCode::UNAUTHORIZED, "invalid_token");
    let after_extend = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/leases/{}/extend", claimed.lease_id),
        lease_headers.clone(),
        Some(&json!({
            "worker_id": worker,
            "lease_token": claimed.lease_token,
            "extend_ms": 30_000
        })),
    )
    .await;
    after_extend.assert_error(StatusCode::UNAUTHORIZED, "invalid_token");
    let after_claim = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/claim",
        lease_headers.clone(),
        Some(&json!({
            "worker_id": worker,
            "available_slots": 1,
            "supported_kinds": ["run_task"]
        })),
    )
    .await;
    after_claim.assert_error(StatusCode::UNAUTHORIZED, "invalid_token");
    let after_events = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/commands/{}/events", claimed.command.id),
        lease_headers.clone(),
        Some(&json!({
            "worker_id": worker,
            "lease_id": claimed.lease_id,
            "lease_token": claimed.lease_token,
            "events": [{
                "worker_seq": 1,
                "type": "run.log",
                "occurred_at": NOW,
                "payload": { "message": "after revoke" }
            }]
        })),
    )
    .await;
    after_events.assert_error(StatusCode::UNAUTHORIZED, "invalid_token");
    let claim_error = queue
        .claim_next(&claim_ctx(worker, project, now()))
        .await
        .expect_err("revoked worker claim rejected");
    assert!(matches!(claim_error, QueueError::WorkerRevoked));

    // Active lease expires per P2-01 policy (extended by 30s above -> 150s TTL); recovery
    // requeues without consuming the task attempt.
    let after_ttl = now() + Duration::seconds(200);
    app.set_now(after_ttl);
    let report = queue
        .recover_expired(after_ttl)
        .await
        .expect("recover expired after revoke");
    assert!(
        report
            .recovered_commands
            .iter()
            .any(|command| command.command_id == claimed.command.id
                && command.run_id == Some(run_id)
                && command.failure_reason.as_str() == "lease_expired")
    );
    let task_row =
        sqlx::query("SELECT status, attempts_used, infra_attempts FROM tasks WHERE id = $1")
            .bind(task)
            .fetch_one(&app.pool)
            .await
            .expect("task row");
    assert_eq!(task_row.get::<String, _>("status"), "ready");
    assert_eq!(task_row.get::<i32, _>("attempts_used"), 0);
    assert_eq!(task_row.get::<i32, _>("infra_attempts"), 1);
    let run_row =
        sqlx::query("SELECT status, failure_class, failure_reason FROM runs WHERE id = $1")
            .bind(run_id)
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
    let active_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(task)
    .fetch_one(&app.pool)
    .await
    .expect("active commands");
    assert_eq!(active_commands, 1);
    let new_command_status: String = sqlx::query_scalar(
        "SELECT status FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status IN ('queued', 'claimed', 'running') LIMIT 1",
    )
    .bind(task)
    .fetch_one(&app.pool)
    .await
    .expect("new command status");
    assert_eq!(new_command_status, "queued");
    // Revoked worker still cannot claim the new command.
    let claim_error = queue
        .claim_next(&claim_ctx(worker, project, after_ttl))
        .await
        .expect_err("revoked worker still rejected");
    assert!(matches!(claim_error, QueueError::WorkerRevoked));

    // Late stale result with the old lease is rejected after expiry recovery.
    let late = CompleteCommandRequest {
        command_id: claimed.command.id,
        worker_id: worker,
        lease_id: claimed.lease_id,
        lease_token: claimed.lease_token.clone(),
        idempotency_key: Some(claimed.command.idempotency_key.clone()),
        status: CommandCompletionStatus::Succeeded,
        result: Some(json!({ "summary": "late" })),
        error: None,
        usage: None,
        artifacts: Vec::new(),
        started_at: claimed.command.started_at,
        finished_at: Some(after_ttl),
        now: after_ttl,
    };
    let late_error = queue
        .complete_command_noop(&late)
        .await
        .expect_err("late result rejected");
    assert!(matches!(late_error, QueueError::LeaseLost));

    // Replay of revoke is idempotent and audited once with replayed=false.
    let replay = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/workers/{worker}/revoke"),
        owner_session.mutation_headers(),
        Some(&json!({ "reason_code": "worker_compromised" })),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body["replayed"], true);
    let executed_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'ops.worker_revoked' \
         AND target_id = $1 AND (metadata->>'replayed') = 'false'",
    )
    .bind(worker)
    .fetch_one(&app.pool)
    .await
    .expect("audit count");
    assert_eq!(executed_audits, 1);

    drop(app);
    db.cleanup().await.expect("cleanup");
}

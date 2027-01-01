//! P3-08 HTTP/API integration tests: project metrics auth matrix (roles, PAT scopes, read-only,
//! allowlist, agent token, non-member 404, archived read), Ops global admin/PAT `ops:read` matrix,
//! response values matching seeded DB, filters/validation error envelopes, no-secret snapshots and
//! read-only behavior.

#![allow(clippy::too_many_lines, clippy::similar_names)]

mod p3_08_support;
mod support;

use atrium_contracts::common::TokenUsage;
use atrium_server::budgets::{RunSpendRecord, record_run_spend_in_tx};
use axum::http::{HeaderMap, Method, StatusCode};
use serde_json::Value;
use sqlx::{PgPool, Row};
use uuid::Uuid;

use p3_08_support::{
    TestApp, add_membership, bearer_headers, create_agent_token, create_pat, dt, login,
    seed_account, seed_project, send_json,
};
use support::db::{TestDatabase, migrated_test_db_or_skip};

const NOW: &str = "2026-12-15T12:35:00.000Z";
const FROM: &str = "2026-12-15T10:00:00.000Z";
const TO: &str = "2026-12-15T13:00:00.000Z";

#[tokio::test]
async fn project_and_ops_count_verification_timeouts_as_failed() {
    let Some(db) =
        migrated_test_db_or_skip("project_and_ops_count_verification_timeouts_as_failed").await
    else {
        return;
    };
    let fx = fixture(&db).await;
    let inserted = sqlx::query(
        r#"INSERT INTO worker_commands
        (id, project_id, task_id, run_id, kind, status, idempotency_key, result)
        SELECT gen_random_uuid(), t.project_id, t.id, r.id, 'run_task', 'completed', r.id::text,
               '{"verify":{"timed_out":true}}'::jsonb
        FROM runs r JOIN tasks t ON t.id = r.task_id
        WHERE t.project_id = $1 AND (r.verify_exit_code = 0 OR r.verify_exit_code IS NULL)"#,
    )
    .bind(fx.project)
    .execute(db.pool())
    .await
    .expect("timeout receipts");
    assert_eq!(inserted.rows_affected(), 2);
    let owner = login(&fx.app, "owner@p308.test").await;
    for uri in [project_uri(fx.project), ops_metrics_uri()] {
        let read = send_json(&fx.app, Method::GET, &uri, owner.read_headers(), None).await;
        assert_eq!(read.status, StatusCode::OK, "{}", read.text);
        assert_eq!(
            read.body["runs"]["verify"],
            serde_json::json!({
                "passed":0, "failed":3, "not_run":0, "total":3
            }),
            "{uri}"
        );
        assert_eq!(read.body["runs"]["by_status"]["succeeded"], 1);
        assert_eq!(read.body["runs"]["by_status"]["failed"], 2);
    }
    for (code, expected) in [
        ("0", (1, 2, 0)),
        ("-1", (0, 3, 0)),
        ("\"0\"", (0, 2, 1)),
        ("0.0", (0, 2, 1)),
        ("1e100000", (0, 2, 1)),
    ] {
        let updated = sqlx::query(
            "UPDATE worker_commands c SET result=$2::text::jsonb FROM runs r
             WHERE c.project_id=$1 AND c.run_id=r.id AND r.verify_exit_code IS NULL
             AND c.kind='run_task'",
        )
        .bind(fx.project)
        .bind(format!(r#"{{"payload":{{"result":{{"verify":{{"exit_code":{code},"output":"private-verify-output"}}}}}}}}"#))
        .execute(db.pool()).await.unwrap();
        assert_eq!(updated.rows_affected(), 1);
        let (passed, failed, not_run) = expected;
        for uri in [project_uri(fx.project), ops_metrics_uri()] {
            let read = send_json(&fx.app, Method::GET, &uri, owner.read_headers(), None).await;
            assert_eq!(read.status, StatusCode::OK, "{}", read.text);
            assert!(!read.text.contains("private-verify-output"));
            assert_eq!(
                read.body["runs"]["verify"],
                serde_json::json!({
                    "passed":passed, "failed":failed, "not_run":not_run, "total":3
                }),
                "{uri}: {code}"
            );
        }
    }
}

struct Fixture {
    app: TestApp,
    project: Uuid,
    other_project: Uuid,
    owner: Uuid,
    admin: Uuid,
    manager: Uuid,
    member: Uuid,
    viewer: Uuid,
    tester: Uuid,
    outsider: Uuid,
}

#[allow(clippy::too_many_arguments)]
async fn insert_task(
    pool: &PgPool,
    project: Uuid,
    title: &str,
    status: &str,
    attempts: i32,
    infra: i32,
    same_streak: i32,
    feedback: Option<&str>,
    attention: Option<&str>,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, status, attempts_used, infra_attempts, \
         same_signature_streak, last_feedback_signature, needs_attention_reason) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(id)
    .bind(project)
    .bind(title)
    .bind(status)
    .bind(attempts)
    .bind(infra)
    .bind(same_streak)
    .bind(feedback)
    .bind(attention)
    .execute(pool)
    .await
    .expect("insert task");
    id
}

#[allow(clippy::too_many_arguments)]
async fn insert_run(
    pool: &PgPool,
    task: Uuid,
    attempt: i32,
    status: &str,
    failure_class: Option<&str>,
    failure_reason: Option<&str>,
    verify_exit: Option<i32>,
    merge_commit: Option<&str>,
    created: &str,
    started: &str,
    finished: &str,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status, failure_class, failure_reason, \
         verify_exit_code, merge_commit, verify_output, started_at, finished_at, created_at, \
         updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $12)",
    )
    .bind(id)
    .bind(task)
    .bind(attempt)
    .bind(status)
    .bind(failure_class)
    .bind(failure_reason)
    .bind(verify_exit)
    .bind(merge_commit)
    .bind("verify output with atr_pat_TEST_http_verify_secret")
    .bind(dt(started))
    .bind(dt(finished))
    .bind(dt(created))
    .execute(pool)
    .await
    .expect("insert run");
    id
}

async fn append_usage(
    pool: &PgPool,
    project: Uuid,
    task: Uuid,
    run: Uuid,
    attempt: u32,
    usage: Option<TokenUsage>,
    occurred: &str,
) {
    let mut tx = pool.begin().await.expect("tx");
    record_run_spend_in_tx(
        &mut tx,
        RunSpendRecord {
            project_id: project,
            task_id: task,
            run_id: run,
            attempt,
            usage,
            occurred_at: dt(occurred),
            source: None,
            actor: None,
        },
    )
    .await
    .expect("record spend");
    tx.commit().await.expect("commit");
}

#[allow(clippy::too_many_arguments)]
async fn seed_worker(
    pool: &PgPool,
    key: &str,
    name: &str,
    status: &str,
    capacity: i32,
    heartbeat: &str,
    build_commit: &str,
    stale_build: bool,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO workers (id, worker_key, name, version, build_commit, platform, \
         capacity_slots, status, last_heartbeat_at, registered_at, updated_at, stale_build) \
         VALUES ($1, $2, $3, '0.1.0', $4, 'linux', $5, $6, $7, $7, $7, $8)",
    )
    .bind(id)
    .bind(key)
    .bind(name)
    .bind(build_commit)
    .bind(capacity)
    .bind(status)
    .bind(dt(heartbeat))
    .bind(stale_build)
    .execute(pool)
    .await
    .expect("insert worker");
    id
}

async fn seed_queued_command(pool: &PgPool, project: Uuid, task: Uuid, key: &str, created: &str) {
    sqlx::query(
        "INSERT INTO worker_commands (id, project_id, task_id, kind, status, idempotency_key, \
         payload, created_at, updated_at) \
         VALUES ($1, $2, $3, 'run_task', 'queued', $4, '{}'::jsonb, $5, $5)",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .bind(task)
    .bind(key)
    .bind(dt(created))
    .execute(pool)
    .await
    .expect("insert queued command");
}

async fn fixture(db: &TestDatabase) -> Fixture {
    let now = dt(NOW);
    let app = TestApp::new(db, now, Some("abcde0308"));
    let pool = db.pool();
    let owner = seed_account(pool, "owner@p308.test", "owner").await;
    let admin = seed_account(pool, "admin@p308.test", "admin").await;
    let manager = seed_account(pool, "manager@p308.test", "member").await;
    let member = seed_account(pool, "member@p308.test", "member").await;
    let viewer = seed_account(pool, "viewer@p308.test", "member").await;
    let tester = seed_account(pool, "tester@p308.test", "member").await;
    let outsider = seed_account(pool, "outsider@p308.test", "member").await;
    let project = seed_project(pool, "p308-http", "HTTP Metrics Project", manager).await;
    for (account, role) in [
        (manager, "manager"),
        (member, "member"),
        (viewer, "viewer"),
        (tester, "tester"),
    ] {
        add_membership(pool, project, account, role, manager).await;
    }
    let other_project = seed_project(pool, "p308-http-other", "Other HTTP Project", owner).await;

    let task_ready = insert_task(
        pool,
        project,
        "Secret task atr_pat_TEST_http_task_secret",
        "ready",
        0,
        0,
        0,
        None,
        None,
    )
    .await;
    let task_blocked = insert_task(
        pool,
        project,
        "Blocked task",
        "blocked",
        2,
        1,
        2,
        Some("sig-a"),
        Some("max_attempts"),
    )
    .await;
    let _other_task = insert_task(
        pool,
        other_project,
        "Other project secret task",
        "backlog",
        0,
        0,
        0,
        None,
        None,
    )
    .await;

    let run1 = insert_run(
        pool,
        task_ready,
        1,
        "succeeded",
        None,
        None,
        Some(0),
        Some("mergehttp"),
        "2026-12-15T10:05:00.000Z",
        "2026-12-15T10:10:00.000Z",
        "2026-12-15T10:15:00.000Z",
    )
    .await;
    let run2 = insert_run(
        pool,
        task_blocked,
        1,
        "failed",
        Some("infrastructure"),
        Some("timeout"),
        None,
        None,
        "2026-12-15T11:00:00.000Z",
        "2026-12-15T11:05:00.000Z",
        "2026-12-15T11:35:00.000Z",
    )
    .await;
    let _run3 = insert_run(
        pool,
        task_blocked,
        2,
        "failed",
        Some("task_attributable"),
        Some("verify_failed"),
        Some(1),
        None,
        "2026-12-15T12:00:00.000Z",
        "2026-12-15T12:01:00.000Z",
        "2026-12-15T12:02:00.000Z",
    )
    .await;
    append_usage(
        pool,
        project,
        task_ready,
        run1,
        1,
        Some(TokenUsage {
            input_tokens: 400,
            output_tokens: 100,
            cost_micros: 125_000,
        }),
        "2026-12-15T10:20:00.000Z",
    )
    .await;
    append_usage(
        pool,
        project,
        task_blocked,
        run2,
        1,
        None,
        "2026-12-15T11:20:00.000Z",
    )
    .await;

    sqlx::query(
        "INSERT INTO review_decisions (id, run_id, task_id, source, verdict, feedback_signature, \
         created_at) VALUES ($1, $2, $3, 'reviewer_agent', 'approve', NULL, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(run1)
    .bind(task_ready)
    .bind(dt("2026-12-15T10:16:00.000Z"))
    .execute(pool)
    .await
    .expect("insert review");

    seed_worker(
        pool,
        "p308-http-worker-1",
        "atr_pat_TEST_http_worker_secret",
        "idle",
        2,
        "2026-12-15T12:34:30.000Z",
        "abcde0308",
        false,
    )
    .await;
    seed_worker(
        pool,
        "p308-http-worker-2",
        "Offline worker",
        "idle",
        4,
        "2026-12-15T12:20:00.000Z",
        "old-http-commit",
        true,
    )
    .await;
    seed_queued_command(
        pool,
        project,
        task_ready,
        "p308:http:cmd:queued",
        "2026-12-15T12:30:00.000Z",
    )
    .await;
    sqlx::query(
        "INSERT INTO events (event_id, type, project_id, task_id, actor_type, actor_id, payload) \
         VALUES ($1, 'task.updated', $2, $3, 'system', 'system', '{}'::jsonb)",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .bind(task_ready)
    .execute(pool)
    .await
    .expect("insert event");

    Fixture {
        app,
        project,
        other_project,
        owner,
        admin,
        manager,
        member,
        viewer,
        tester,
        outsider,
    }
}

fn project_uri(project: Uuid) -> String {
    format!("/api/v1/projects/{project}/metrics?from={FROM}&to={TO}&bucket=hour")
}

fn ops_metrics_uri() -> String {
    format!("/api/v1/ops/metrics?from={FROM}&to={TO}&bucket=hour")
}

async fn domain_counts(pool: &PgPool) -> Vec<i64> {
    let row = sqlx::query(
        "SELECT \
            (SELECT count(*) FROM tasks)::bigint AS tasks, \
            (SELECT count(*) FROM runs)::bigint AS runs, \
            (SELECT count(*) FROM worker_commands)::bigint AS commands, \
            (SELECT count(*) FROM workers)::bigint AS workers, \
            (SELECT count(*) FROM events)::bigint AS events, \
            (SELECT count(*) FROM audit_events)::bigint AS audits, \
            (SELECT count(*) FROM spend_ledger)::bigint AS ledger",
    )
    .fetch_one(pool)
    .await
    .expect("counts");
    [
        "tasks", "runs", "commands", "workers", "events", "audits", "ledger",
    ]
    .into_iter()
    .map(|column| row.get::<i64, _>(column))
    .collect()
}

fn assert_no_secrets(text: &str) {
    for marker in [
        "atr_pat_TEST",
        "atr_agt_TEST",
        "lease_token",
        "Bearer ",
        "http_verify_secret",
        "http_task_secret",
        "http_worker_secret",
    ] {
        assert!(
            !text.contains(marker),
            "response leaked marker {marker}: {text}"
        );
    }
}

#[tokio::test]
async fn project_metrics_http_auth_values_and_validation() {
    let Some(db) =
        migrated_test_db_or_skip("project_metrics_http_auth_values_and_validation").await
    else {
        return;
    };
    let fx = fixture(&db).await;
    let pool = db.pool();
    let uri = project_uri(fx.project);

    // Successful reads do not mutate domain/event/audit rows (login audits happen before baseline).
    let manager_session = login(&fx.app, "manager@p308.test").await;
    let owner_session = login(&fx.app, "owner@p308.test").await;
    let before_reads = domain_counts(pool).await;
    let read = send_json(
        &fx.app,
        Method::GET,
        &uri,
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(read.status, StatusCode::OK, "{}", read.text);
    for path in [
        ops_metrics_uri(),
        "/api/v1/ops/workers".to_owned(),
        "/api/v1/ops/queue".to_owned(),
    ] {
        let ops_read = send_json(
            &fx.app,
            Method::GET,
            &path,
            owner_session.read_headers(),
            None,
        )
        .await;
        assert_eq!(ops_read.status, StatusCode::OK, "{path}: {}", ops_read.text);
    }
    assert_eq!(domain_counts(pool).await, before_reads);

    // Response values match the seeded database exactly.
    assert_eq!(read.body["project_id"], fx.project.to_string());
    assert_eq!(read.body["server_time"], NOW);
    assert_eq!(read.body["as_of"], NOW);
    assert!(read.body["as_of_seq"].as_u64().unwrap_or(0) >= 1);
    assert_eq!(read.body["window"]["from"], FROM);
    assert_eq!(read.body["window"]["to"], TO);
    assert_eq!(read.body["window"]["bucket"], "hour");
    let runs = &read.body["runs"];
    assert_eq!(runs["total_runs"], 3);
    assert_eq!(runs["tasks_with_runs"], 2);
    assert_eq!(runs["by_status"]["succeeded"], 1);
    assert_eq!(runs["by_status"]["failed"], 2);
    assert_eq!(runs["by_status"]["total"], 3);
    assert_eq!(runs["active_runs"], 0);
    assert_eq!(runs["retry_runs"], 1);
    assert_eq!(runs["max_attempt_number"], 2);
    assert_eq!(runs["verify"]["passed"], 1);
    assert_eq!(runs["verify"]["failed"], 1);
    assert_eq!(runs["verify"]["not_run"], 1);
    assert_eq!(runs["durations"]["timed_runs"], 3);
    assert_eq!(runs["durations"]["total_ms"], 2_160_000);
    assert_eq!(runs["durations"]["average_ms"], 720_000);
    assert_eq!(runs["durations"]["max_ms"], 1_800_000);
    assert_eq!(runs["completed_runs"], 3);
    assert_eq!(runs["merged_runs"], 1);
    assert_eq!(read.body["throughput"].as_array().map(Vec::len), Some(3));
    assert_eq!(read.body["throughput"][1]["runs_finished"], 1);
    assert_eq!(read.body["throughput"][1]["runs_failed"], 1);
    assert_eq!(read.body["throughput"][2]["runs_finished"], 1);
    assert_eq!(read.body["throughput"][2]["runs_failed"], 1);
    let tasks = &read.body["tasks"];
    assert_eq!(tasks["total_tasks"], 2);
    assert_eq!(tasks["by_status"]["ready"], 1);
    assert_eq!(tasks["by_status"]["blocked"], 1);
    assert_eq!(tasks["blocked_tasks"], 1);
    assert_eq!(tasks["needs_attention_tasks"], 1);
    assert_eq!(tasks["repeated_failure_tasks"], 1);
    assert_eq!(tasks["agent_attempts_total"], 2);
    assert_eq!(tasks["infra_attempts_total"], 1);
    let failures = &read.body["failures"];
    assert_eq!(failures["classified_failures"], 2);
    assert_eq!(failures["infrastructure"], 1);
    assert_eq!(failures["task_attributable"], 1);
    assert_eq!(failures["non_infrastructure"], 1);
    assert_eq!(failures["by_reason"][0]["reason"], "timeout");
    assert_eq!(failures["by_reason"][1]["reason"], "verify_failed");
    assert_eq!(read.body["reviews"]["total_decisions"], 1);
    assert_eq!(read.body["reviews"]["approve"], 1);
    let cost = &read.body["cost"];
    assert_eq!(cost["entries"], 2);
    assert_eq!(cost["cost_micros"], 125_000);
    assert_eq!(cost["tokens_in"], 400);
    assert_eq!(cost["tokens_out"], 100);
    assert_eq!(cost["total_tokens"], 500);
    assert_eq!(cost["known_cost_entries"], 1);
    assert_eq!(cost["unknown_cost_entries"], 1);
    assert_eq!(cost["known_token_entries"], 1);
    assert_eq!(cost["unknown_token_entries"], 1);
    assert_eq!(cost["by_bucket"].as_array().map(Vec::len), Some(3));
    assert_eq!(read.body["loop_summary"]["state"], "active");
    assert_eq!(read.body["loop_summary"]["queued_commands"], 1);
    assert_no_secrets(&read.text);

    // Role sessions: all project membership roles and global owner/admin may read.
    for email in [
        "owner@p308.test",
        "admin@p308.test",
        "manager@p308.test",
        "member@p308.test",
        "viewer@p308.test",
        "tester@p308.test",
    ] {
        let session = login(&fx.app, email).await;
        let response = send_json(&fx.app, Method::GET, &uri, session.read_headers(), None).await;
        assert_eq!(
            response.status,
            StatusCode::OK,
            "{email}: {}",
            response.text
        );
        assert_eq!(response.body["project_id"], fx.project.to_string());
    }
    // Non-member (global member without project membership) gets 404, not 403.
    let outsider_session = login(&fx.app, "outsider@p308.test").await;
    let outsider_read = send_json(
        &fx.app,
        Method::GET,
        &uri,
        outsider_session.read_headers(),
        None,
    )
    .await;
    outsider_read.assert_error(StatusCode::NOT_FOUND, "not_found");
    // Global member reading another project without membership also gets 404.
    let other_uri = project_uri(fx.other_project);
    let member_other = send_json(
        &fx.app,
        Method::GET,
        &other_uri,
        login(&fx.app, "member@p308.test").await.read_headers(),
        None,
    )
    .await;
    member_other.assert_error(StatusCode::NOT_FOUND, "not_found");
    let malformed = send_json(
        &fx.app,
        Method::GET,
        "/api/v1/projects/not-a-uuid/metrics",
        manager_session.read_headers(),
        None,
    )
    .await;
    malformed.assert_error(StatusCode::NOT_FOUND, "not_found");

    // PAT matrix.
    let pat_project_read_ro = create_pat(
        pool,
        fx.manager,
        &[fx.project],
        &["project:read"],
        true,
        "p308 project read ro",
    )
    .await;
    let response = send_json(
        &fx.app,
        Method::GET,
        &uri,
        bearer_headers(&pat_project_read_ro),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let pat_run_read = create_pat(
        pool,
        fx.member,
        &[fx.project],
        &["run:read"],
        false,
        "p308 run read",
    )
    .await;
    let response = send_json(
        &fx.app,
        Method::GET,
        &uri,
        bearer_headers(&pat_run_read),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let pat_run_read_ro = create_pat(
        pool,
        fx.viewer,
        &[fx.project],
        &["run:read"],
        true,
        "p308 run read ro",
    )
    .await;
    let response = send_json(
        &fx.app,
        Method::GET,
        &uri,
        bearer_headers(&pat_run_read_ro),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let pat_not_allowlisted_project = create_pat(
        pool,
        fx.manager,
        &[fx.other_project],
        &["project:read"],
        false,
        "p308 project read other allowlist",
    )
    .await;
    send_json(
        &fx.app,
        Method::GET,
        &uri,
        bearer_headers(&pat_not_allowlisted_project),
        None,
    )
    .await
    .assert_error(StatusCode::NOT_FOUND, "not_found");
    let pat_not_allowlisted_run = create_pat(
        pool,
        fx.member,
        &[fx.other_project],
        &["run:read"],
        false,
        "p308 run read other allowlist",
    )
    .await;
    send_json(
        &fx.app,
        Method::GET,
        &uri,
        bearer_headers(&pat_not_allowlisted_run),
        None,
    )
    .await
    .assert_error(StatusCode::NOT_FOUND, "not_found");
    let pat_task_read = create_pat(
        pool,
        fx.manager,
        &[fx.project],
        &["task:read"],
        false,
        "p308 task read only",
    )
    .await;
    send_json(
        &fx.app,
        Method::GET,
        &uri,
        bearer_headers(&pat_task_read),
        None,
    )
    .await
    .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let pat_write_only = create_pat(
        pool,
        fx.manager,
        &[fx.project],
        &["project:write"],
        false,
        "p308 project write only",
    )
    .await;
    send_json(
        &fx.app,
        Method::GET,
        &uri,
        bearer_headers(&pat_write_only),
        None,
    )
    .await
    .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let pat_owner_other_allowlist = create_pat(
        pool,
        fx.owner,
        &[fx.other_project],
        &["run:read"],
        false,
        "p308 owner allowlist other",
    )
    .await;
    send_json(
        &fx.app,
        Method::GET,
        &uri,
        bearer_headers(&pat_owner_other_allowlist),
        None,
    )
    .await
    .assert_error(StatusCode::NOT_FOUND, "not_found");
    let pat_outsider_allowlisted = create_pat(
        pool,
        fx.outsider,
        &[fx.project],
        &["run:read"],
        false,
        "p308 outsider allowlisted",
    )
    .await;
    send_json(
        &fx.app,
        Method::GET,
        &uri,
        bearer_headers(&pat_outsider_allowlisted),
        None,
    )
    .await
    .assert_error(StatusCode::NOT_FOUND, "not_found");
    let agent_token = create_agent_token(pool, fx.owner, &[fx.project], &["worker:claim"]).await;
    send_json(
        &fx.app,
        Method::GET,
        &uri,
        bearer_headers(&agent_token),
        None,
    )
    .await
    .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    send_json(&fx.app, Method::GET, &uri, HeaderMap::new(), None)
        .await
        .assert_error(StatusCode::UNAUTHORIZED, "auth_required");

    // Query/filter validation and error envelopes.
    let base = format!("/api/v1/projects/{}/metrics", fx.project);
    send_json(
        &fx.app,
        Method::GET,
        &format!("{base}?extra=1"),
        manager_session.read_headers(),
        None,
    )
    .await
    .assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let bad_format = send_json(
        &fx.app,
        Method::GET,
        &format!("{base}?from=not-a-time"),
        manager_session.read_headers(),
        None,
    )
    .await;
    bad_format.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        bad_format.body["error"]["details"]["issues"][0]["location"],
        "query"
    );
    assert_eq!(
        bad_format.body["error"]["details"]["issues"][0]["path"],
        "/from"
    );
    let bad_bucket = send_json(
        &fx.app,
        Method::GET,
        &format!("{base}?bucket=minute"),
        manager_session.read_headers(),
        None,
    )
    .await;
    bad_bucket.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        bad_bucket.body["error"]["details"]["issues"][0]["path"],
        "/bucket"
    );
    let reversed = send_json(
        &fx.app,
        Method::GET,
        &format!("{base}?from={TO}&to={FROM}&bucket=hour"),
        manager_session.read_headers(),
        None,
    )
    .await;
    reversed.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        reversed.body["error"]["details"]["issues"][0]["path"],
        "/to"
    );
    assert_eq!(
        reversed.body["error"]["details"]["issues"][0]["code"],
        "invalid_range"
    );
    let too_many = send_json(
        &fx.app,
        Method::GET,
        &format!("{base}?from=2026-12-01T00:00:00.000Z&to=2027-01-11T17:00:00.000Z&bucket=hour"),
        manager_session.read_headers(),
        None,
    )
    .await;
    too_many.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        too_many.body["error"]["details"]["issues"][0]["code"],
        "too_many_buckets"
    );
    let repeated = send_json(
        &fx.app,
        Method::GET,
        &format!("{base}?from={FROM}&from={TO}"),
        manager_session.read_headers(),
        None,
    )
    .await;
    repeated.assert_error(StatusCode::BAD_REQUEST, "malformed_request");

    // Empty/future window and daily bucket filters.
    let empty = send_json(
        &fx.app,
        Method::GET,
        &format!("{base}?from=2026-12-16T00:00:00.000Z&to=2026-12-16T03:00:00.000Z&bucket=hour"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(empty.status, StatusCode::OK, "{}", empty.text);
    assert_eq!(empty.body["runs"]["total_runs"], 0);
    assert_eq!(empty.body["throughput"].as_array().map(Vec::len), Some(3));
    assert_eq!(empty.body["throughput"][0]["runs_finished"], 0);
    assert_eq!(empty.body["cost"]["entries"], 0);
    assert_eq!(
        empty.body["cost"]["by_bucket"].as_array().map(Vec::len),
        Some(3)
    );
    let day = send_json(
        &fx.app,
        Method::GET,
        &format!("{base}?from=2026-12-14T00:00:00.000Z&to=2026-12-15T00:00:00.000Z&bucket=day"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(day.status, StatusCode::OK, "{}", day.text);
    assert_eq!(day.body["window"]["bucket"], "day");
    assert_eq!(day.body["throughput"].as_array().map(Vec::len), Some(1));
    assert_eq!(day.body["runs"]["total_runs"], 0);

    // Archived projects stay readable for sessions and PATs.
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(fx.project)
        .execute(pool)
        .await
        .expect("archive project");
    let archived = send_json(
        &fx.app,
        Method::GET,
        &uri,
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(archived.status, StatusCode::OK, "{}", archived.text);
    let archived_pat = send_json(
        &fx.app,
        Method::GET,
        &uri,
        bearer_headers(&pat_run_read),
        None,
    )
    .await;
    assert_eq!(archived_pat.status, StatusCode::OK, "{}", archived_pat.text);
    let archived_outside = send_json(
        &fx.app,
        Method::GET,
        &uri,
        outsider_session.read_headers(),
        None,
    )
    .await;
    archived_outside.assert_error(StatusCode::NOT_FOUND, "not_found");
}

#[tokio::test]
async fn ops_metrics_http_auth_matrix_values_validation_and_redaction() {
    let Some(db) =
        migrated_test_db_or_skip("ops_metrics_http_auth_matrix_values_validation_and_redaction")
            .await
    else {
        return;
    };
    let fx = fixture(&db).await;
    let pool = db.pool();
    let endpoints = [
        ops_metrics_uri(),
        "/api/v1/ops/workers".to_owned(),
        "/api/v1/ops/queue".to_owned(),
    ];
    let owner_session = login(&fx.app, "owner@p308.test").await;
    let admin_session = login(&fx.app, "admin@p308.test").await;

    // Owner/admin sessions succeed and values match seeded DB.
    let metrics = send_json(
        &fx.app,
        Method::GET,
        &endpoints[0],
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(metrics.status, StatusCode::OK, "{}", metrics.text);
    assert_eq!(metrics.body["server_time"], NOW);
    assert_eq!(metrics.body["as_of"], NOW);
    assert_eq!(metrics.body["runs"]["total_runs"], 3);
    assert_eq!(metrics.body["failures"]["infrastructure"], 1);
    assert_eq!(metrics.body["cost"]["cost_micros"], 125_000);
    assert_eq!(metrics.body["cost"]["unknown_cost_entries"], 1);
    assert_eq!(metrics.body["workers"]["registered"], 2);
    assert_eq!(metrics.body["workers"]["online"], 1);
    assert_eq!(metrics.body["workers"]["offline"], 1);
    assert_eq!(metrics.body["workers"]["stale_build"], 1);
    assert_eq!(metrics.body["queue"]["commands"]["queued"], 1);
    assert_eq!(metrics.body["queue"]["oldest_queued_age_ms"], 300_000);
    assert_eq!(metrics.body["queue"]["stuck_runs"], 0);
    assert_eq!(metrics.body["projects"].as_array().map(Vec::len), Some(2));
    assert_no_secrets(&metrics.text);

    let workers = send_json(
        &fx.app,
        Method::GET,
        &endpoints[1],
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(workers.status, StatusCode::OK, "{}", workers.text);
    assert_eq!(workers.body["expected_commit"], "abcde0308");
    assert_eq!(workers.body["workers"].as_array().map(Vec::len), Some(2));
    assert_eq!(workers.body["summary"]["registered"], 2);
    assert_eq!(workers.body["summary"]["online"], 1);
    assert_eq!(workers.body["summary"]["idle"], 1);
    assert_eq!(workers.body["summary"]["offline"], 1);
    assert_eq!(workers.body["summary"]["stale_build"], 1);
    assert_eq!(workers.body["summary"]["total_capacity_slots"], 2);
    let online_worker = workers.body["workers"]
        .as_array()
        .expect("workers")
        .iter()
        .find(|worker| worker["status"] == "idle")
        .expect("idle worker");
    assert_eq!(online_worker["wire_status"], "online");
    assert_eq!(online_worker["last_heartbeat_age_ms"], 30_000);
    assert_eq!(online_worker["active_leases"], 0);
    assert_eq!(online_worker["capacity_slots"], 2);
    assert!(
        online_worker["name"]
            .as_str()
            .expect("worker name")
            .contains("[REDACTED]")
    );
    let offline_worker = workers.body["workers"]
        .as_array()
        .expect("workers")
        .iter()
        .find(|worker| worker["status"] == "offline")
        .expect("offline worker");
    assert_eq!(offline_worker["wire_status"], "offline");
    assert_eq!(offline_worker["last_heartbeat_age_ms"], 900_000);
    assert_eq!(offline_worker["stale_build"], true);
    assert_no_secrets(&workers.text);

    let queue = send_json(
        &fx.app,
        Method::GET,
        &endpoints[2],
        admin_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(queue.status, StatusCode::OK, "{}", queue.text);
    assert_eq!(queue.body["health"]["commands"]["queued"], 1);
    assert_eq!(queue.body["health"]["commands"]["total"], 1);
    assert_eq!(queue.body["health"]["tasks"]["total"], 3);
    assert_eq!(queue.body["health"]["tasks"]["ready"], 1);
    assert_eq!(queue.body["health"]["tasks"]["blocked"], 1);
    assert_eq!(queue.body["health"]["tasks"]["backlog"], 1);
    assert_eq!(queue.body["health"]["oldest_queued_age_ms"], 300_000);
    assert_eq!(
        queue.body["health"]["oldest_queued_at"],
        "2026-12-15T12:30:00.000Z"
    );
    assert_eq!(queue.body["health"]["loops"]["active"], 2);
    assert_eq!(queue.body["health"]["loops"]["total"], 2);
    assert_eq!(queue.body["projects"].as_array().map(Vec::len), Some(2));
    let project_summary = queue.body["projects"]
        .as_array()
        .expect("projects")
        .iter()
        .find(|entry| entry["project_id"] == fx.project.to_string())
        .expect("project summary");
    assert_eq!(project_summary["loop_state"], "active");
    assert_eq!(project_summary["ready_tasks"], 1);
    assert_eq!(project_summary["blocked_tasks"], 1);
    assert_eq!(project_summary["needs_attention_tasks"], 1);
    assert_eq!(project_summary["queued_commands"], 1);
    assert_eq!(project_summary["active_commands"], 0);
    assert_no_secrets(&queue.text);

    // Non-admin sessions and non-admin PATs are denied with 403 forbidden on every endpoint.
    for endpoint in &endpoints {
        for email in [
            "manager@p308.test",
            "member@p308.test",
            "viewer@p308.test",
            "tester@p308.test",
            "outsider@p308.test",
        ] {
            let session = login(&fx.app, email).await;
            let response =
                send_json(&fx.app, Method::GET, endpoint, session.read_headers(), None).await;
            response.assert_error(StatusCode::FORBIDDEN, "forbidden");
        }
        let admin_response = send_json(
            &fx.app,
            Method::GET,
            endpoint,
            admin_session.read_headers(),
            None,
        )
        .await;
        assert_eq!(
            admin_response.status,
            StatusCode::OK,
            "{endpoint}: {}",
            admin_response.text
        );
        send_json(&fx.app, Method::GET, endpoint, HeaderMap::new(), None)
            .await
            .assert_error(StatusCode::UNAUTHORIZED, "auth_required");
        let agent_token =
            create_agent_token(pool, fx.owner, &[fx.project], &["worker:claim"]).await;
        send_json(
            &fx.app,
            Method::GET,
            endpoint,
            bearer_headers(&agent_token),
            None,
        )
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    }

    // PAT matrix: global-admin-owned PAT with ops:read/ops:admin (read-only allowed, empty
    // allowlist) succeeds; missing scope is insufficient_scope; non-admin owner is forbidden.
    let pat_ops_read_ro =
        create_pat(pool, fx.owner, &[], &["ops:read"], true, "p308 ops read ro").await;
    let pat_ops_admin = create_pat(
        pool,
        fx.admin,
        &[fx.project],
        &["ops:admin"],
        false,
        "p308 ops admin",
    )
    .await;
    let pat_ops_read_rw = create_pat(
        pool,
        fx.admin,
        &[],
        &["ops:read"],
        false,
        "p308 ops read rw",
    )
    .await;
    for endpoint in &endpoints {
        for token in [&pat_ops_read_ro, &pat_ops_admin, &pat_ops_read_rw] {
            let response =
                send_json(&fx.app, Method::GET, endpoint, bearer_headers(token), None).await;
            assert_eq!(
                response.status,
                StatusCode::OK,
                "{endpoint}: {}",
                response.text
            );
            assert_no_secrets(&response.text);
        }
    }
    let pat_project_read = create_pat(
        pool,
        fx.admin,
        &[fx.project],
        &["project:read"],
        false,
        "p308 ops wrong scope",
    )
    .await;
    let pat_member_ops = create_pat(
        pool,
        fx.member,
        &[],
        &["ops:read"],
        false,
        "p308 member ops read",
    )
    .await;
    for endpoint in &endpoints {
        send_json(
            &fx.app,
            Method::GET,
            endpoint,
            bearer_headers(&pat_project_read),
            None,
        )
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
        send_json(
            &fx.app,
            Method::GET,
            endpoint,
            bearer_headers(&pat_member_ops),
            None,
        )
        .await
        .assert_error(StatusCode::FORBIDDEN, "forbidden");
    }

    // Strict query validation on ops endpoints.
    send_json(
        &fx.app,
        Method::GET,
        "/api/v1/ops/metrics?extra=1",
        owner_session.read_headers(),
        None,
    )
    .await
    .assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let bad_ops_bucket = send_json(
        &fx.app,
        Method::GET,
        "/api/v1/ops/metrics?bucket=minute",
        owner_session.read_headers(),
        None,
    )
    .await;
    bad_ops_bucket.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        bad_ops_bucket.body["error"]["details"]["issues"][0]["location"],
        "query"
    );
    for endpoint in ["/api/v1/ops/workers", "/api/v1/ops/queue"] {
        send_json(
            &fx.app,
            Method::GET,
            &format!("{endpoint}?limit=10"),
            owner_session.read_headers(),
            None,
        )
        .await
        .assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    }
    let _ = (fx.owner, fx.manager, fx.tester);
}

#[test]
fn fixture_now_is_canonical() {
    let value = serde_json::to_value(atrium_contracts::time::Timestamp::parse(NOW).expect("now"))
        .expect("serialize");
    assert_eq!(value, Value::String(NOW.to_owned()));
}

//! P7-01 HTTP/API integration tests (real Postgres): admin-only auth matrix, snapshots,
//! worker detail, runs/stuck/leases, storage/backup verification, logs API filters/caps/
//! redaction, health safety and strictly read-only behavior.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::unreadable_literal
)]

mod p7_01_support;
mod support;

use std::sync::OnceLock;

use atrium_contracts::ops::{
    OpsAlertKind, OpsAlertState, OpsLogEntry, OpsLogLevel, OpsLogListQuery,
};
use atrium_contracts::time::Timestamp;
use atrium_server::artifacts::sha256_hex;
use atrium_server::observability::init_tracing;
use atrium_server::observability::logging::{LogStoreConfig, global_log_store};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use p7_01_support::{
    TestApp, add_membership, bearer_headers, create_agent_token, create_pat, dt, login,
    seed_account, seed_project, send, send_json,
};
use support::db::{TestDatabase, migrated_test_db_or_skip};

const NOW: &str = "2026-12-15T12:35:00.000Z";
const EXPECTED_COMMIT: &str = "expected-p701-commit";

fn init_log_capture() {
    static INIT: OnceLock<()> = OnceLock::new();
    INIT.get_or_init(|| {
        let _ = init_tracing("atrium_server::http=info", LogStoreConfig::default());
    });
}

fn ts(value: &str) -> Timestamp {
    Timestamp::parse(value).expect("timestamp")
}

struct Fixture {
    app: TestApp,
    project1: Uuid,
    project2: Uuid,
    owner: Uuid,
    admin: Uuid,
    manager: Uuid,
    member: Uuid,
    viewer: Uuid,
    tester: Uuid,
    outsider: Uuid,
    worker_online: Uuid,
    worker_offline: Uuid,
    stuck_run: Uuid,
    leased_run: Uuid,
    awaiting_run: Uuid,
    recent_failed_run: Uuid,
}

async fn insert_task(pool: &PgPool, project: Uuid, title: &str, status: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO tasks (id, project_id, title, status) VALUES ($1, $2, $3, $4)")
        .bind(id)
        .bind(project)
        .bind(title)
        .bind(status)
        .execute(pool)
        .await
        .expect("insert task");
    id
}

#[allow(clippy::too_many_arguments)]
async fn insert_run(
    pool: &PgPool,
    task: Uuid,
    status: &str,
    worker: Option<Uuid>,
    failure_class: Option<&str>,
    failure_reason: Option<&str>,
    created: &str,
    finished: Option<&str>,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, worker_id, status, failure_class, \
         failure_reason, started_at, finished_at, created_at, updated_at) \
         VALUES ($1, $2, 1, $3, $4, $5, $6, $7, $8, $9, $9)",
    )
    .bind(id)
    .bind(task)
    .bind(worker)
    .bind(status)
    .bind(failure_class)
    .bind(failure_reason)
    .bind(Some(dt(created)))
    .bind(finished.map(dt))
    .bind(dt(created))
    .execute(pool)
    .await
    .expect("insert run");
    id
}

#[allow(clippy::too_many_arguments)]
async fn seed_worker(
    pool: &PgPool,
    key: &str,
    name: &str,
    status: &str,
    heartbeat: &str,
    build_commit: &str,
    stale_build: bool,
    capabilities: Value,
    toolchains: Value,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO workers (id, worker_key, name, version, build_commit, opencode_version, \
         platform, arch, protocol_version, capabilities, toolchains, capacity_slots, status, \
         last_heartbeat_at, registered_at, updated_at, stale_build) \
         VALUES ($1, $2, $3, '0.9.0', $4, '1.2.3', 'linux', 'x86_64', 1, $5, $6, 2, $7, $8, $8, \
                 $8, $9)",
    )
    .bind(id)
    .bind(key)
    .bind(name)
    .bind(build_commit)
    .bind(capabilities)
    .bind(toolchains)
    .bind(status)
    .bind(dt(heartbeat))
    .bind(stale_build)
    .execute(pool)
    .await
    .expect("insert worker");
    id
}

async fn bind_worker_agent_token(
    pool: &PgPool,
    worker_id: Uuid,
    created_by: Uuid,
    projects: &[Uuid],
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO agent_tokens (id, name, token_hash, token_prefix, scopes, created_by, \
         created_at, updated_at, worker_id) \
         VALUES ($1, 'bound worker token', $2, 'atr_agt_TESTbindp701', ARRAY['worker:claim'], \
                 $3, now(), now(), $4)",
    )
    .bind(id)
    .bind("b".repeat(64))
    .bind(created_by)
    .bind(worker_id)
    .execute(pool)
    .await
    .expect("insert bound agent token");
    for project in projects {
        sqlx::query("INSERT INTO agent_token_projects (token_id, project_id) VALUES ($1, $2)")
            .bind(id)
            .bind(project)
            .execute(pool)
            .await
            .expect("insert agent token project");
    }
    id
}

async fn insert_artifact(
    app: &TestApp,
    id: Uuid,
    project: Uuid,
    filename: &str,
    bytes: &[u8],
    purged: bool,
) {
    let hex = sha256_hex(bytes);
    let size = i64::try_from(bytes.len()).expect("size");
    if purged {
        sqlx::query(
            "INSERT INTO artifacts (id, project_id, filename, mime, size_bytes, sha256, \
             storage_key, kind, created_at, deleted_at, purged_at) \
             VALUES ($1, $2, $3, 'application/octet-stream', 5, 'sha256:' || $4, $5, 'log', now(), \
                     now(), now())",
        )
        .bind(id)
        .bind(project)
        .bind(filename)
        .bind("c".repeat(64))
        .bind(format!("sha256/dd/ee/{}", "d".repeat(64)))
        .execute(&app.pool)
        .await
        .expect("insert purged artifact");
    } else {
        let storage_key = app
            .state
            .artifact_store()
            .store_blob(&hex, bytes)
            .expect("store blob");
        sqlx::query(
            "INSERT INTO artifacts (id, project_id, filename, mime, size_bytes, sha256, \
             storage_key, kind, created_at, source) \
             VALUES ($1, $2, $3, 'text/plain', $4, 'sha256:' || $5, $6, 'log', now(), 'upload')",
        )
        .bind(id)
        .bind(project)
        .bind(filename)
        .bind(size)
        .bind(&hex)
        .bind(&storage_key)
        .execute(&app.pool)
        .await
        .expect("insert artifact");
    }
}

async fn fixture(db: &TestDatabase) -> Fixture {
    let app = TestApp::new(db, dt(NOW), Some(EXPECTED_COMMIT));
    let pool = db.pool();
    let owner = seed_account(pool, "owner@p701.test", "owner").await;
    let admin = seed_account(pool, "admin@p701.test", "admin").await;
    let manager = seed_account(pool, "manager@p701.test", "member").await;
    let member = seed_account(pool, "member@p701.test", "member").await;
    let viewer = seed_account(pool, "viewer@p701.test", "member").await;
    let tester = seed_account(pool, "tester@p701.test", "member").await;
    let outsider = seed_account(pool, "outsider@p701.test", "member").await;
    let project1 = seed_project(
        pool,
        "p701-http",
        "P701 Project atr_pat_TEST_project_secret",
        manager,
    )
    .await;
    let project2 = seed_project(pool, "p701-other", "Other P701 Project", owner).await;
    for (account, role) in [
        (manager, "manager"),
        (member, "member"),
        (viewer, "viewer"),
        (tester, "tester"),
    ] {
        add_membership(pool, project1, account, role, manager).await;
    }

    let capabilities = json!({
        "command_kinds": ["run_task", "merge_run"],
        "sandboxes": ["bubblewrap"],
        "toolchains": [{"name": "node", "version": "22.11.0", "path_class": "project_local"}],
        "renderers": [],
        "opencode": {"version": "0.15.2"},
        "git": {"version": "2.44.0"}
    });
    let toolchains = json!([
        {"name": "node", "version": "22.11.0", "path_class": "project_local"},
        {"name": "dotnet", "version": "10.0.100", "path_class": "project_local"}
    ]);
    let worker_online = seed_worker(
        pool,
        "p701-worker-online",
        "Worker atr_pat_TEST_worker_secret",
        "idle",
        "2026-12-15T12:34:30.000Z",
        EXPECTED_COMMIT,
        false,
        capabilities.clone(),
        toolchains.clone(),
    )
    .await;
    let worker_offline = seed_worker(
        pool,
        "p701-worker-offline",
        "Offline worker",
        "idle",
        "2026-12-15T12:20:00.000Z",
        "old-p701-commit",
        true,
        json!({"command_kinds": ["run_task"], "opencode": {"version": "0.14.0"}}),
        json!([]),
    )
    .await;
    bind_worker_agent_token(pool, worker_online, owner, &[project1, project2]).await;

    let task_stuck = insert_task(
        pool,
        project1,
        "Stuck task atr_pat_TEST_task_title_secret",
        "running",
    )
    .await;
    let task_leased = insert_task(pool, project1, "Leased task", "running").await;
    let task_awaiting = insert_task(pool, project1, "Awaiting review task", "review").await;
    let task_failed_recent = insert_task(pool, project1, "Recent failed task", "blocked").await;
    let task_failed_old = insert_task(pool, project1, "Old failed task", "blocked").await;
    let task_queued = insert_task(pool, project1, "Queued task", "ready").await;

    let stuck_run = insert_run(
        pool,
        task_stuck,
        "starting",
        None,
        None,
        None,
        "2026-12-15T12:20:00.000Z",
        None,
    )
    .await;
    let leased_run = insert_run(
        pool,
        task_leased,
        "running",
        Some(worker_online),
        None,
        None,
        "2026-12-15T12:25:00.000Z",
        None,
    )
    .await;
    let awaiting_run = insert_run(
        pool,
        task_awaiting,
        "waiting_for_approval",
        Some(worker_online),
        None,
        None,
        "2026-12-15T12:10:00.000Z",
        None,
    )
    .await;
    let recent_failed_run = insert_run(
        pool,
        task_failed_recent,
        "failed",
        Some(worker_online),
        Some("infrastructure"),
        Some("timeout"),
        "2026-12-15T12:00:00.000Z",
        Some("2026-12-15T12:05:00.000Z"),
    )
    .await;
    let _old_failed_run = insert_run(
        pool,
        task_failed_old,
        "failed",
        None,
        Some("task_attributable"),
        Some("verify_failed"),
        "2026-12-10T12:00:00.000Z",
        Some("2026-12-10T12:05:00.000Z"),
    )
    .await;

    let lease_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO worker_commands (id, project_id, task_id, run_id, kind, status, \
         idempotency_key, payload, priority, worker_id, lease_id, lease_token_hash, \
         lease_expires_at, attempt, claimed_at, started_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'run_task', 'running', 'p701:leased:run', '{}'::jsonb, 0, $5, $6, \
                 $7, $8, 1, $9, $9, $9, $10)",
    )
    .bind(Uuid::now_v7())
    .bind(project1)
    .bind(task_leased)
    .bind(leased_run)
    .bind(worker_online)
    .bind(lease_id)
    .bind("e".repeat(64))
    .bind(dt("2026-12-15T12:40:00.000Z"))
    .bind(dt("2026-12-15T12:25:00.000Z"))
    .bind(dt("2026-12-15T12:34:00.000Z")) // last renewal, nine minutes after claim
    .execute(pool)
    .await
    .expect("insert running lease command");
    sqlx::query(
        "INSERT INTO worker_commands (id, project_id, task_id, kind, status, idempotency_key, \
         payload, priority, created_at, updated_at) \
         VALUES ($1, $2, $3, 'run_task', 'queued', 'p701:queued:task', '{}'::jsonb, 0, $4, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(project1)
    .bind(task_queued)
    .bind(dt("2026-12-15T12:20:00.000Z"))
    .execute(pool)
    .await
    .expect("insert queued command");

    sqlx::query(
        "INSERT INTO events (event_id, type, project_id, task_id, run_id, actor_type, actor_id, \
         payload, occurred_at) \
         VALUES ($1, 'run.log', $2, $3, $4, 'worker', $5, $6, $7)",
    )
    .bind(Uuid::now_v7())
    .bind(project1)
    .bind(task_stuck)
    .bind(stuck_run)
    .bind(worker_online.to_string())
    .bind(json!({
        "summary": "worker timeout atr_pat_TEST_event_secret",
        "prompt": "SHOULD_NOT_LEAK_raw_prompt"
    }))
    .bind(dt("2026-12-15T12:22:00.000Z"))
    .execute(pool)
    .await
    .expect("insert stuck run event");
    sqlx::query(
        "INSERT INTO events (event_id, type, project_id, task_id, run_id, actor_type, actor_id, \
         payload, occurred_at) \
         VALUES ($1, 'run.progress', $2, $3, $4, 'worker', $5, $6, $7)",
    )
    .bind(Uuid::now_v7())
    .bind(project1)
    .bind(task_leased)
    .bind(leased_run)
    .bind(worker_online.to_string())
    .bind(json!({"phase": "verify"}))
    .bind(dt("2026-12-15T12:30:00.000Z"))
    .execute(pool)
    .await
    .expect("insert leased run event");

    insert_artifact(
        &app,
        Uuid::now_v7(),
        project1,
        "atr_pat_TEST_artifact_name.txt",
        &[b'a'; 60],
        false,
    )
    .await;
    insert_artifact(
        &app,
        Uuid::now_v7(),
        project2,
        "second.txt",
        &[b'b'; 30],
        false,
    )
    .await;
    insert_artifact(
        &app,
        Uuid::now_v7(),
        project1,
        "purged.txt",
        &[b'c'; 5],
        true,
    )
    .await;
    sqlx::query(
        "INSERT INTO project_artifact_quotas (project_id, max_bytes, max_count, updated_at) \
         VALUES ($1, 60, 10, $2)",
    )
    .bind(project1)
    .bind(dt("2026-12-15T11:00:00.000Z"))
    .execute(pool)
    .await
    .expect("insert project quota");
    sqlx::query(
        "INSERT INTO audit_events (id, actor_type, action, outcome, metadata, created_at) \
         VALUES ($1, 'system', 'artifact.cleanup', 'success', '{}'::jsonb, $2)",
    )
    .bind(Uuid::now_v7())
    .bind(dt("2026-12-15T11:30:00.000Z"))
    .execute(pool)
    .await
    .expect("insert cleanup audit");

    Fixture {
        app,
        project1,
        project2,
        owner,
        admin,
        manager,
        member,
        viewer,
        tester,
        outsider,
        worker_online,
        worker_offline,
        stuck_run,
        leased_run,
        awaiting_run,
        recent_failed_run,
    }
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
            (SELECT count(*) FROM artifacts)::bigint AS artifacts",
    )
    .fetch_one(pool)
    .await
    .expect("counts");
    [
        "tasks",
        "runs",
        "commands",
        "workers",
        "events",
        "audits",
        "artifacts",
    ]
    .into_iter()
    .map(|column| {
        use sqlx::Row as _;
        row.get::<i64, _>(column)
    })
    .collect()
}

fn assert_no_secrets(text: &str, artifact_root: &str) {
    for marker in [
        "atr_pat_TEST",
        "atr_agt_TEST",
        "TEST_HEADER",
        "TEST_COOKIE",
        "TEST_DB_SECRET",
        "TEST_PASSWORD_SECRET",
        "SHOULD_NOT_LEAK_raw_prompt",
        "storage_key",
        "sha256/",
        artifact_root,
    ] {
        assert!(
            !text.contains(marker),
            "response leaked marker {marker}: {text}"
        );
    }
}

#[tokio::test]
async fn ops_read_api_auth_matrix_snapshots_logs_storage_and_no_mutation() {
    let Some(db) =
        migrated_test_db_or_skip("ops_read_api_auth_matrix_snapshots_logs_storage_and_no_mutation")
            .await
    else {
        return;
    };
    init_log_capture();
    let fx = fixture(&db).await;
    let pool = db.pool();
    let app = &fx.app;
    let artifact_root = app.artifact_root.to_string_lossy().into_owned();

    let endpoints = [
        "/api/v1/ops/overview".to_owned(),
        "/api/v1/ops/version".to_owned(),
        "/api/v1/ops/logs".to_owned(),
        "/api/v1/ops/alerts".to_owned(),
        "/api/v1/ops/runs".to_owned(),
        "/api/v1/ops/storage".to_owned(),
        format!("/api/v1/ops/workers/{}", fx.worker_online),
    ];
    let owner_session = login(app, "owner@p701.test").await;
    let admin_session = login(app, "admin@p701.test").await;

    // Admin sessions succeed on every endpoint.
    for endpoint in &endpoints {
        let response = send(
            app,
            Method::GET,
            endpoint,
            owner_session.read_headers(),
            None,
        )
        .await;
        assert_eq!(
            response.status,
            StatusCode::OK,
            "{endpoint}: {}",
            response.text
        );
        assert_no_secrets(&response.text, &artifact_root);
        let response = send(
            app,
            Method::GET,
            endpoint,
            admin_session.read_headers(),
            None,
        )
        .await;
        assert_eq!(
            response.status,
            StatusCode::OK,
            "{endpoint}: {}",
            response.text
        );
    }

    // Non-admin sessions are consistently 403 forbidden; unauthenticated is 401 auth_required.
    for endpoint in &endpoints {
        for email in [
            "manager@p701.test",
            "member@p701.test",
            "viewer@p701.test",
            "tester@p701.test",
            "outsider@p701.test",
        ] {
            let session = login(app, email).await;
            send(app, Method::GET, endpoint, session.read_headers(), None)
                .await
                .assert_error(StatusCode::FORBIDDEN, "forbidden");
        }
        send(app, Method::GET, endpoint, HeaderMap::new(), None)
            .await
            .assert_error(StatusCode::UNAUTHORIZED, "auth_required");
    }

    // Agent tokens are denied on all Ops routes by the global token policy.
    let agent_token = create_agent_token(pool, fx.owner, &[fx.project1], &["worker:claim"]).await;
    for endpoint in &endpoints {
        send(
            app,
            Method::GET,
            endpoint,
            bearer_headers(&agent_token),
            None,
        )
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    }

    // PAT matrix: owner/admin account + ops:read/ops:admin; read-only PAT allowed for GET.
    let pat_ops_read_ro =
        create_pat(pool, fx.owner, &[], &["ops:read"], true, "p701 ops read ro").await;
    let pat_ops_admin =
        create_pat(pool, fx.admin, &[], &["ops:admin"], false, "p701 ops admin").await;
    let pat_wrong_scope = create_pat(
        pool,
        fx.admin,
        &[fx.project1],
        &["project:read"],
        false,
        "p701 wrong scope",
    )
    .await;
    let pat_member_ops = create_pat(
        pool,
        fx.member,
        &[],
        &["ops:read"],
        false,
        "p701 member ops read",
    )
    .await;
    for endpoint in &endpoints {
        for token in [&pat_ops_read_ro, &pat_ops_admin] {
            let response = send(app, Method::GET, endpoint, bearer_headers(token), None).await;
            assert_eq!(
                response.status,
                StatusCode::OK,
                "{endpoint}: {}",
                response.text
            );
            assert_no_secrets(&response.text, &artifact_root);
        }
        send(
            app,
            Method::GET,
            endpoint,
            bearer_headers(&pat_wrong_scope),
            None,
        )
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
        send(
            app,
            Method::GET,
            endpoint,
            bearer_headers(&pat_member_ops),
            None,
        )
        .await
        .assert_error(StatusCode::FORBIDDEN, "forbidden");
    }

    // Reads are strictly read-only: domain/event/audit counts stay identical.
    let before_reads = domain_counts(pool).await;
    for endpoint in &endpoints {
        let response = send(
            app,
            Method::GET,
            endpoint,
            owner_session.read_headers(),
            None,
        )
        .await;
        assert_eq!(
            response.status,
            StatusCode::OK,
            "{endpoint}: {}",
            response.text
        );
    }
    assert_eq!(
        domain_counts(pool).await,
        before_reads,
        "Ops GET endpoints must not write domain/event/audit rows"
    );

    // Overview snapshot values, explicit now and alert summary.
    let overview = send(
        app,
        Method::GET,
        "/api/v1/ops/overview",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(overview.status, StatusCode::OK, "{}", overview.text);
    assert_eq!(overview.body["server_time"], NOW);
    assert_eq!(overview.body["as_of"], NOW);
    assert!(overview.body["as_of_seq"].as_u64().unwrap_or(0) >= 1);
    assert_eq!(overview.body["runtime"]["service"], "atrium-server");
    assert_eq!(
        overview.body["runtime"]["version"],
        env!("CARGO_PKG_VERSION")
    );
    assert_eq!(
        overview.body["runtime"]["expected_worker_commit"],
        EXPECTED_COMMIT
    );
    assert!(
        overview.body["runtime"]["build_commit"].is_null()
            || overview.body["runtime"]["build_commit"].is_string()
    );
    assert!(overview.body["runtime"]["started_at"].is_string());
    assert!(overview.body["runtime"]["uptime_ms"].is_u64());
    assert_eq!(
        overview.body["runtime"]["config"]["supervisor_enabled"],
        true
    );
    assert_eq!(
        overview.body["runtime"]["config"]["worker_offline_after_ms"],
        300_000
    );
    assert!(
        overview.body["runtime"]["migration_version"]
            .as_u64()
            .unwrap_or(0)
            >= 14
    );
    assert_eq!(overview.body["readiness"]["status"], "ready");
    assert_eq!(overview.body["readiness"]["checks"]["database"], "ok");
    assert_eq!(overview.body["readiness"]["checks"]["migrations"], "ok");
    assert_eq!(overview.body["readiness"]["checks"]["artifact_store"], "ok");
    assert_eq!(overview.body["readiness"]["artifact_root_writable"], true);
    assert!(overview.body["readiness"]["db_latency_ms"].is_u64());
    assert_eq!(overview.body["workers"]["registered"], 2);
    assert_eq!(overview.body["workers"]["online"], 1);
    assert_eq!(overview.body["workers"]["offline"], 1);
    assert_eq!(overview.body["workers"]["stale_build"], 1);
    assert_eq!(overview.body["queue"]["commands"]["queued"], 1);
    assert_eq!(overview.body["queue"]["oldest_queued_age_ms"], 900_000);
    assert_eq!(overview.body["queue"]["stuck_runs"], 1);
    assert_eq!(overview.body["queue"]["expired_leases"], 0);
    assert_eq!(overview.body["runs"]["active"], 2);
    assert_eq!(overview.body["runs"]["stuck"], 1);
    assert_eq!(overview.body["runs"]["awaiting_review"], 1);
    assert_eq!(overview.body["runs"]["recent_failed"], 1);
    assert_eq!(overview.body["runs"]["expired_leases"], 0);
    assert_eq!(overview.body["storage"]["active_artifacts"], 2);
    assert_eq!(overview.body["storage"]["total_artifacts"], 3);
    assert_eq!(overview.body["storage"]["purged_artifacts"], 1);
    assert_eq!(overview.body["storage"]["total_metadata_bytes"], 90);
    assert_eq!(overview.body["storage"]["artifact_root_writable"], true);
    assert!(overview.body["storage"]["total_quota"]["max_bytes"].is_u64());
    assert_eq!(overview.body["alerts"]["total"], 9);
    assert_eq!(overview.body["alerts"]["highest"], "critical");
    assert!(overview.body["alerts"]["critical"].as_u64().unwrap_or(0) >= 1);
    assert!(overview.body["alerts"]["warning"].as_u64().unwrap_or(0) >= 3);

    // Version endpoint.
    let version = send(
        app,
        Method::GET,
        "/api/v1/ops/version",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(version.status, StatusCode::OK, "{}", version.text);
    assert_eq!(version.body["server_time"], NOW);
    assert_eq!(version.body["as_of"], NOW);
    assert_eq!(version.body["runtime"]["service"], "atrium-server");
    assert_ne!(version.body["runtime"]["build_commit"], "unknown");
    assert_eq!(
        version.body["runtime"]["config"]["log_ring_capacity_entries"],
        2_000
    );
    assert_no_secrets(&version.text, &artifact_root);

    // Worker detail.
    let detail = send(
        app,
        Method::GET,
        &format!("/api/v1/ops/workers/{}", fx.worker_online),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
    assert_eq!(detail.body["worker_id"], fx.worker_online.to_string());
    assert_eq!(detail.body["status"], "idle");
    assert_eq!(detail.body["protocol_version"], 1);
    assert_eq!(detail.body["desired_state"], "run");
    assert_eq!(detail.body["capacity_slots"], 2);
    assert_eq!(detail.body["capabilities"]["opencode"]["version"], "0.15.2");
    assert_eq!(detail.body["toolchains"].as_array().map(Vec::len), Some(2));
    assert_eq!(detail.body["toolchains"][0]["name"], "node");
    assert_eq!(
        detail.body["project_allowlist"].as_array().map(Vec::len),
        Some(2)
    );
    assert!(
        detail.body["project_allowlist"]
            .as_array()
            .expect("allowlist")
            .iter()
            .any(|entry| entry["name"].as_str().unwrap_or("").contains("[REDACTED]"))
    );
    assert_no_secrets(&detail.text, &artifact_root);
    let offline_detail = send(
        app,
        Method::GET,
        &format!("/api/v1/ops/workers/{}", fx.worker_offline),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        offline_detail.status,
        StatusCode::OK,
        "{}",
        offline_detail.text
    );
    assert_eq!(offline_detail.body["status"], "offline");
    assert_eq!(offline_detail.body["stale_build"], true);
    assert_eq!(offline_detail.body["last_heartbeat_age_ms"], 900_000);
    send(
        app,
        Method::GET,
        &format!("/api/v1/ops/workers/{}", Uuid::now_v7()),
        owner_session.read_headers(),
        None,
    )
    .await
    .assert_error(StatusCode::NOT_FOUND, "not_found");
    send(
        app,
        Method::GET,
        "/api/v1/ops/workers/not-a-uuid",
        owner_session.read_headers(),
        None,
    )
    .await
    .assert_error(StatusCode::NOT_FOUND, "not_found");

    // Runs snapshot and filters.
    let runs = send(
        app,
        Method::GET,
        "/api/v1/ops/runs",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(runs.status, StatusCode::OK, "{}", runs.text);
    assert_eq!(runs.body["server_time"], NOW);
    assert_eq!(runs.body["summary"]["active"], 2);
    assert_eq!(runs.body["summary"]["stuck"], 1);
    assert_eq!(runs.body["summary"]["awaiting_review"], 1);
    assert_eq!(runs.body["summary"]["recent_failed"], 1);
    assert_eq!(runs.body["summary"]["expired_leases"], 0);
    assert!(
        runs.body["stuck_criteria"]
            .as_str()
            .unwrap_or("")
            .contains("lease_expires_at")
    );
    let items = runs.body["items"].as_array().expect("run items");
    assert_eq!(items.len(), 4);
    assert_eq!(items[0]["run_id"], fx.leased_run.to_string());
    assert_eq!(items[1]["run_id"], fx.stuck_run.to_string());
    assert_eq!(items[2]["run_id"], fx.awaiting_run.to_string());
    assert_eq!(items[3]["run_id"], fx.recent_failed_run.to_string());
    let leased = &items[0];
    assert_eq!(leased["status"], "running");
    assert_eq!(leased["stuck"], false);
    assert_eq!(leased["awaiting_review"], false);
    assert!(leased["lease_id"].is_string());
    assert_eq!(leased["lease_expires_at"], "2026-12-15T12:36:00.000Z");
    assert_eq!(leased["lease_age_ms"], 600_000);
    assert_eq!(leased["lease_expired"], false);
    assert_eq!(leased["worker_id"], fx.worker_online.to_string());
    assert_eq!(leased["worker_heartbeat_age_ms"], 30_000);
    assert_eq!(leased["last_event_type"], "run.progress");
    assert_eq!(leased["last_event_summary"], "verify");
    let stuck = &items[1];
    assert_eq!(stuck["stuck"], true);
    assert!(stuck["lease_id"].is_null());
    assert!(
        stuck["task_title"]
            .as_str()
            .unwrap_or("")
            .contains("[REDACTED]")
    );
    assert_eq!(stuck["last_event_type"], "run.log");
    assert!(
        stuck["last_event_summary"]
            .as_str()
            .unwrap_or("")
            .contains("[REDACTED]")
    );
    let failed = &items[3];
    assert_eq!(failed["status"], "failed");
    assert_eq!(failed["failure_class"], "infrastructure");
    assert_eq!(failed["failure_reason"], "timeout");
    assert_eq!(failed["finished_at"], "2026-12-15T12:05:00.000Z");
    assert_no_secrets(&runs.text, &artifact_root);

    let active = send(
        app,
        Method::GET,
        "/api/v1/ops/runs?category=active",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(active.status, StatusCode::OK, "{}", active.text);
    assert_eq!(active.body["items"].as_array().map(Vec::len), Some(2));
    let stuck_only = send(
        app,
        Method::GET,
        "/api/v1/ops/runs?category=stuck",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(stuck_only.status, StatusCode::OK, "{}", stuck_only.text);
    assert_eq!(stuck_only.body["items"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        stuck_only.body["items"][0]["run_id"],
        fx.stuck_run.to_string()
    );
    let review = send(
        app,
        Method::GET,
        "/api/v1/ops/runs?category=awaiting_review",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(review.status, StatusCode::OK, "{}", review.text);
    assert_eq!(
        review.body["items"][0]["run_id"],
        fx.awaiting_run.to_string()
    );
    let recent_failed = send(
        app,
        Method::GET,
        "/api/v1/ops/runs?category=recent_failed",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        recent_failed.status,
        StatusCode::OK,
        "{}",
        recent_failed.text
    );
    assert_eq!(
        recent_failed.body["items"][0]["run_id"],
        fx.recent_failed_run.to_string()
    );
    let other_project = send(
        app,
        Method::GET,
        &format!("/api/v1/ops/runs?project_id={}", fx.project2),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        other_project.status,
        StatusCode::OK,
        "{}",
        other_project.text
    );
    assert_eq!(
        other_project.body["items"].as_array().map(Vec::len),
        Some(0)
    );
    assert_eq!(other_project.body["summary"]["active"], 0);

    // Runs cursor pagination + cursor binding + validation envelopes.
    let page1 = send(
        app,
        Method::GET,
        "/api/v1/ops/runs?limit=2",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(page1.status, StatusCode::OK, "{}", page1.text);
    assert_eq!(page1.body["items"].as_array().map(Vec::len), Some(2));
    assert_eq!(page1.body["has_more"], true);
    let cursor = page1.body["next_cursor"]
        .as_str()
        .expect("next_cursor")
        .to_owned();
    let page2 = send(
        app,
        Method::GET,
        &format!("/api/v1/ops/runs?limit=2&cursor={cursor}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(page2.status, StatusCode::OK, "{}", page2.text);
    assert_eq!(page2.body["items"].as_array().map(Vec::len), Some(2));
    assert_eq!(page2.body["has_more"], false);
    assert!(page2.body["next_cursor"].is_null());
    send(
        app,
        Method::GET,
        &format!("/api/v1/ops/runs?category=active&limit=2&cursor={cursor}"),
        owner_session.read_headers(),
        None,
    )
    .await
    .assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");
    send(
        app,
        Method::GET,
        "/api/v1/ops/runs?cursor=not-a-cursor",
        owner_session.read_headers(),
        None,
    )
    .await
    .assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");
    send(
        app,
        Method::GET,
        "/api/v1/ops/runs?limit=0",
        owner_session.read_headers(),
        None,
    )
    .await
    .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    send(
        app,
        Method::GET,
        "/api/v1/ops/runs?limit=201",
        owner_session.read_headers(),
        None,
    )
    .await
    .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    send(
        app,
        Method::GET,
        "/api/v1/ops/runs?category=bogus",
        owner_session.read_headers(),
        None,
    )
    .await
    .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    send(
        app,
        Method::GET,
        "/api/v1/ops/runs?extra=1",
        owner_session.read_headers(),
        None,
    )
    .await
    .assert_error(StatusCode::BAD_REQUEST, "malformed_request");

    // Storage snapshot from P4-01 services + backup verification.
    let storage = send(
        app,
        Method::GET,
        "/api/v1/ops/storage",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(storage.status, StatusCode::OK, "{}", storage.text);
    assert_eq!(storage.body["server_time"], NOW);
    assert_eq!(storage.body["summary"]["active_artifacts"], 2);
    assert_eq!(storage.body["summary"]["total_artifacts"], 3);
    assert_eq!(storage.body["summary"]["purged_artifacts"], 1);
    assert_eq!(storage.body["summary"]["total_metadata_bytes"], 90);
    assert_eq!(storage.body["last_cleanup_at"], "2026-12-15T11:30:00.000Z");
    assert_eq!(
        storage.body["retention"]["soft_delete_grace_seconds"],
        7 * 24 * 60 * 60
    );
    let backup = &storage.body["backup_verification"];
    assert_eq!(backup["healthy"], true);
    assert_eq!(backup["active_artifacts"], 2);
    assert_eq!(backup["referenced_blobs"], 2);
    assert_eq!(backup["verified_blobs"], 2);
    assert_eq!(backup["stored_blobs"], 2);
    assert_eq!(backup["stored_bytes"], 90);
    assert_eq!(backup["missing_blobs"], 0);
    assert_eq!(backup["hash_mismatches"], 0);
    assert_eq!(backup["orphan_blobs"], 0);
    assert_eq!(backup["temp_files"], 0);
    let projects = storage.body["projects"].as_array().expect("projects");
    assert_eq!(projects.len(), 2);
    assert_eq!(projects[0]["project_id"], fx.project1.to_string());
    assert_eq!(projects[0]["artifact_count"], 1);
    assert_eq!(projects[0]["total_bytes"], 60);
    assert_eq!(projects[0]["quota"]["max_bytes"], 60);
    assert_eq!(projects[0]["quota"]["max_count"], 10);
    assert_eq!(projects[0]["bytes_usage_bps"], 10_000);
    assert_eq!(projects[0]["count_usage_bps"], 1_000);
    assert_eq!(projects[0]["over_quota"], false);
    assert_eq!(projects[1]["project_id"], fx.project2.to_string());
    assert_eq!(projects[1]["total_bytes"], 30);
    assert_no_secrets(&storage.text, &artifact_root);
    let storage_limit = send(
        app,
        Method::GET,
        "/api/v1/ops/storage?limit=1",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        storage_limit.status,
        StatusCode::OK,
        "{}",
        storage_limit.text
    );
    assert_eq!(
        storage_limit.body["projects"].as_array().map(Vec::len),
        Some(1)
    );
    send(
        app,
        Method::GET,
        "/api/v1/ops/storage?limit=0",
        owner_session.read_headers(),
        None,
    )
    .await
    .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    send(
        app,
        Method::GET,
        "/api/v1/ops/storage?limit=101",
        owner_session.read_headers(),
        None,
    )
    .await
    .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    send(
        app,
        Method::GET,
        "/api/v1/ops/storage?extra=1",
        owner_session.read_headers(),
        None,
    )
    .await
    .assert_error(StatusCode::BAD_REQUEST, "malformed_request");

    // Alerts endpoint: deterministic states, thresholds, summary and read-only transitions.
    let alerts = send(
        app,
        Method::GET,
        "/api/v1/ops/alerts",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(alerts.status, StatusCode::OK, "{}", alerts.text);
    assert_eq!(alerts.body["server_time"], NOW);
    let alert_items = alerts.body["items"].as_array().expect("alerts");
    assert_eq!(alert_items.len(), 9);
    let find_alert = |kind: &str| {
        alert_items
            .iter()
            .find(|alert| alert["kind"] == kind)
            .unwrap_or_else(|| panic!("missing alert {kind}"))
    };
    assert_eq!(find_alert("workers_offline")["state"], "warning");
    assert_eq!(find_alert("workers_offline")["measured_value"], 1);
    assert_eq!(find_alert("workers_stale_build")["state"], "warning");
    assert_eq!(find_alert("queue_oldest_age")["state"], "warning");
    assert_eq!(find_alert("queue_oldest_age")["measured_value"], 900_000);
    assert_eq!(find_alert("stuck_runs")["state"], "warning");
    assert_eq!(find_alert("artifact_quota_usage")["state"], "critical");
    assert_eq!(find_alert("artifact_quota_usage")["measured_value"], 10_000);
    assert_eq!(find_alert("failed_rate")["state"], "normal");
    assert_eq!(find_alert("database_not_ready")["state"], "normal");
    assert_eq!(find_alert("artifact_root_unwritable")["state"], "normal");
    assert!(alert_items.iter().all(|alert| alert["since"] == NOW
        && alert["last_changed"] == NOW
        && alert["evaluated_at"] == NOW));
    assert_eq!(alerts.body["summary"]["total"], 9);
    assert_eq!(alerts.body["summary"]["highest"], "critical");
    let alerts_again = send(
        app,
        Method::GET,
        "/api/v1/ops/alerts",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(alerts_again.status, StatusCode::OK, "{}", alerts_again.text);
    assert_eq!(alerts_again.body["items"], alerts.body["items"]);
    assert_no_secrets(&alerts.text, &artifact_root);
    assert_eq!(
        domain_counts(pool).await,
        before_reads,
        "alert evaluation must not write DB rows"
    );
    let _ = (fx.manager, fx.member, fx.viewer, fx.tester, fx.outsider);

    // Logs API: request middleware capture (request_id propagation, no headers/bodies).
    let request_id = Uuid::now_v7().to_string();
    let mut headers = owner_session.read_headers();
    headers.insert(
        HeaderName::from_static("x-request-id"),
        HeaderValue::from_str(&request_id).expect("request id header"),
    );
    let version = send(app, Method::GET, "/api/v1/ops/version", headers, None).await;
    assert_eq!(version.status, StatusCode::OK, "{}", version.text);
    let captured = send(
        app,
        Method::GET,
        &format!("/api/v1/ops/logs?request_id={request_id}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(captured.status, StatusCode::OK, "{}", captured.text);
    let captured_items = captured.body["items"].as_array().expect("captured logs");
    assert!(
        !captured_items.is_empty(),
        "request log was not captured: {}",
        captured.text
    );
    let request_log = captured_items
        .iter()
        .find(|entry| entry["target"] == "atrium_server::http")
        .expect("http request log");
    assert_eq!(request_log["level"], "info");
    assert_eq!(request_log["request_id"], request_id);
    assert_eq!(request_log["action"], "http.request");
    assert_eq!(request_log["status"], "200");
    assert!(request_log["latency_ms"].is_u64());
    assert_eq!(request_log["message"], "http request completed");
    assert_eq!(captured.body["retention"]["persistent"], false);
    assert_eq!(captured.body["retention"]["single_process"], true);
    assert_no_secrets(&captured.text, &artifact_root);

    // Logs API: manual redaction fixture, filters, cursor pagination and validation.
    let manual_request_id = Uuid::now_v7().to_string();
    let manual_now = ts(NOW);
    let make_entry = |level: OpsLogLevel, target: &str, message: &str, timestamp: Timestamp| {
        let mut entry: OpsLogEntry = serde_json::from_value(json!({
            "seq": 0,
            "timestamp": timestamp,
            "level": level,
            "target": target,
            "message": message,
            "request_id": manual_request_id,
            "actor_id": "actor-p701",
            "worker_id": "worker-p701",
            "action": "auth.login",
            "status": "401",
            "latency_ms": 12,
            "fields": {
                "authorization": "Bearer TEST_HEADER",
                "cookie": "atrium_session=TEST_COOKIE",
                "detail": "password=TEST_PASSWORD_SECRET postgres://atrium:TEST_DB_SECRET@localhost:5432/db"
            }
        }))
        .expect("entry fixture");
        entry.project_id = None;
        entry
    };
    global_log_store().push(
        make_entry(
            OpsLogLevel::Warn,
            "atrium_server::manual::secret",
            "login failed atr_pat_TEST_log_secret Authorization: Bearer TEST_HEADER",
            manual_now,
        ),
        manual_now,
    );
    let later = ts("2026-12-15T12:36:00.000Z");
    global_log_store().push(
        make_entry(
            OpsLogLevel::Error,
            "atrium_server::manual::other",
            "second manual error",
            later,
        ),
        later,
    );
    let manual = send(
        app,
        Method::GET,
        &format!("/api/v1/ops/logs?request_id={manual_request_id}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(manual.status, StatusCode::OK, "{}", manual.text);
    let manual_items = manual.body["items"].as_array().expect("manual items");
    assert_eq!(manual_items.len(), 2);
    assert_eq!(manual_items[0]["level"], "error");
    assert_eq!(manual_items[1]["level"], "warn");
    for entry in manual_items {
        assert_eq!(entry["request_id"], manual_request_id);
        assert_eq!(entry["actor_id"], "actor-p701");
        assert_eq!(entry["worker_id"], "worker-p701");
    }
    let warn = send(
        app,
        Method::GET,
        &format!("/api/v1/ops/logs?request_id={manual_request_id}&level=warn"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(warn.body["items"].as_array().map(Vec::len), Some(1));
    let by_target = send(
        app,
        Method::GET,
        &format!("/api/v1/ops/logs?request_id={manual_request_id}&target=atrium_server::manual"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(by_target.body["items"].as_array().map(Vec::len), Some(2));
    let by_q = send(
        app,
        Method::GET,
        &format!("/api/v1/ops/logs?request_id={manual_request_id}&q=MANUAL%20ERROR"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(by_q.body["items"].as_array().map(Vec::len), Some(1));
    let by_since = send(
        app,
        Method::GET,
        &format!("/api/v1/ops/logs?request_id={manual_request_id}&since=2026-12-15T12:35:30.000Z"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(by_since.body["items"].as_array().map(Vec::len), Some(1));
    let log_page1 = send(
        app,
        Method::GET,
        &format!("/api/v1/ops/logs?request_id={manual_request_id}&limit=1"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(log_page1.status, StatusCode::OK, "{}", log_page1.text);
    assert_eq!(log_page1.body["items"].as_array().map(Vec::len), Some(1));
    assert_eq!(log_page1.body["has_more"], true);
    let log_cursor = log_page1.body["next_cursor"]
        .as_str()
        .expect("log cursor")
        .to_owned();
    let log_page2 = send(
        app,
        Method::GET,
        &format!("/api/v1/ops/logs?request_id={manual_request_id}&limit=1&cursor={log_cursor}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(log_page2.status, StatusCode::OK, "{}", log_page2.text);
    assert_eq!(log_page2.body["items"].as_array().map(Vec::len), Some(1));
    assert_eq!(log_page2.body["has_more"], false);
    send(
        app,
        Method::GET,
        &format!(
            "/api/v1/ops/logs?request_id={manual_request_id}&level=error&limit=1&cursor={log_cursor}"
        ),
        owner_session.read_headers(),
        None,
    )
    .await
    .assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");
    send(
        app,
        Method::GET,
        "/api/v1/ops/logs?cursor=garbage",
        owner_session.read_headers(),
        None,
    )
    .await
    .assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");
    send(
        app,
        Method::GET,
        "/api/v1/ops/logs?level=fatal",
        owner_session.read_headers(),
        None,
    )
    .await
    .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    send(
        app,
        Method::GET,
        "/api/v1/ops/logs?limit=0",
        owner_session.read_headers(),
        None,
    )
    .await
    .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    send(
        app,
        Method::GET,
        "/api/v1/ops/logs?limit=201",
        owner_session.read_headers(),
        None,
    )
    .await
    .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    send(
        app,
        Method::GET,
        "/api/v1/ops/logs?since=not-a-time",
        owner_session.read_headers(),
        None,
    )
    .await
    .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    send(
        app,
        Method::GET,
        "/api/v1/ops/logs?extra=1",
        owner_session.read_headers(),
        None,
    )
    .await
    .assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    assert_no_secrets(&manual.text, &artifact_root);
    for secret in [
        "TEST_HEADER",
        "TEST_COOKIE",
        "TEST_PASSWORD_SECRET",
        "TEST_DB_SECRET",
        "atr_pat_TEST_log_secret",
    ] {
        assert!(
            !manual.text.contains(secret),
            "logs leaked {secret}: {}",
            manual.text
        );
    }

    // Auth/token routes never log request/response bodies, cookies or authorization headers.
    let http_logs = send(
        app,
        Method::GET,
        "/api/v1/ops/logs?target=atrium_server::http&limit=200",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(http_logs.status, StatusCode::OK, "{}", http_logs.text);
    for marker in [
        "TEST_P701_Password",
        "atrium_session",
        "atrium_csrf",
        "Bearer ",
        "Authorization",
        "password",
    ] {
        assert!(
            !http_logs.text.contains(marker),
            "auth route logs leaked request body/cookie/header marker {marker}: {}",
            http_logs.text
        );
    }

    // Health endpoints remain unauthenticated and safe.
    let live = send(app, Method::GET, "/health/live", HeaderMap::new(), None).await;
    assert_eq!(live.status, StatusCode::OK, "{}", live.text);
    assert_eq!(live.body, json!({"status": "ok"}));
    let ready = send(app, Method::GET, "/health/ready", HeaderMap::new(), None).await;
    assert_eq!(ready.status, StatusCode::OK, "{}", ready.text);
    assert_eq!(ready.body, json!({"status": "ready"}));
    assert_no_secrets(&live.text, &artifact_root);
    assert_no_secrets(&ready.text, &artifact_root);

    // No unsafe route was introduced: POST on a read endpoint does not mutate rows.
    let before_post = domain_counts(pool).await;
    let post = send_json(
        app,
        Method::POST,
        "/api/v1/ops/logs",
        owner_session.mutation_headers(),
        Some(&json!({"message": "mutate"})),
    )
    .await;
    assert!(post.status.is_client_error());
    assert_eq!(domain_counts(pool).await, before_post);
    let _ = (
        OpsAlertKind::WorkersOffline,
        OpsAlertState::Normal,
        OpsLogListQuery::default(),
    );
}

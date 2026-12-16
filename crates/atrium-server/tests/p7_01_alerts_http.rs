//! P7-01 real-Postgres alert evaluation test: empty/healthy state, exact threshold boundary
//! transitions, stable `since`/`last_changed` without spam, recovery and read-only behavior.

#![allow(clippy::too_many_lines)]

mod p7_01_support;
mod support;

use atrium_contracts::time::Timestamp;
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::Row;
use uuid::Uuid;

use p7_01_support::{TestApp, dt, login, seed_account, seed_project, send_json};
use support::db::migrated_test_db_or_skip;

async fn insert_task(pool: &sqlx::PgPool, project: Uuid, title: &str, status: &str) -> Uuid {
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

async fn insert_run(
    pool: &sqlx::PgPool,
    task: Uuid,
    status: &str,
    failure_class: Option<&str>,
    failure_reason: Option<&str>,
    created: &str,
) {
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status, failure_class, failure_reason, \
         started_at, finished_at, created_at, updated_at) \
         VALUES ($1, $2, 1, $3, $4, $5, $6, $6, $6, $6)",
    )
    .bind(Uuid::now_v7())
    .bind(task)
    .bind(status)
    .bind(failure_class)
    .bind(failure_reason)
    .bind(dt(created))
    .execute(pool)
    .await
    .expect("insert run");
}

async fn counts(pool: &sqlx::PgPool) -> Vec<i64> {
    let row = sqlx::query(
        "SELECT (SELECT count(*) FROM events)::bigint AS events, \
                (SELECT count(*) FROM audit_events)::bigint AS audits, \
                (SELECT count(*) FROM workers)::bigint AS workers, \
                (SELECT count(*) FROM runs)::bigint AS runs",
    )
    .fetch_one(pool)
    .await
    .expect("counts");
    vec![
        row.get("events"),
        row.get("audits"),
        row.get("workers"),
        row.get("runs"),
    ]
}

fn alert<'a>(body: &'a Value, kind: &str) -> &'a Value {
    body["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["kind"] == kind)
        .unwrap_or_else(|| panic!("missing alert {kind} in {body}"))
}

#[tokio::test]
async fn alert_states_boundaries_transitions_and_no_spam() {
    let Some(db) =
        migrated_test_db_or_skip("alert_states_boundaries_transitions_and_no_spam").await
    else {
        return;
    };
    let t0 = "2026-12-15T12:00:00.000Z";
    let app = TestApp::new(&db, dt(t0), None);
    let pool = db.pool();
    let owner = seed_account(pool, "owner@p701alerts.test", "owner").await;
    let session = login(&app, "owner@p701alerts.test").await;
    let read_headers = session.read_headers();

    // Empty state: all alerts normal, summary consistent, since anchored at explicit now.
    let empty = send_json(
        &app,
        Method::GET,
        "/api/v1/ops/alerts",
        read_headers.clone(),
        None,
    )
    .await;
    assert_eq!(empty.status, StatusCode::OK, "{}", empty.text);
    assert_eq!(empty.body["server_time"], t0);
    assert_eq!(empty.body["as_of"], t0);
    assert_eq!(empty.body["items"].as_array().map(Vec::len), Some(9));
    assert!(
        empty.body["items"]
            .as_array()
            .expect("items")
            .iter()
            .all(|item| item["state"] == "normal"
                && item["since"] == t0
                && item["last_changed"] == t0)
    );
    assert_eq!(empty.body["summary"]["total"], 9);
    assert_eq!(empty.body["summary"]["normal"], 9);
    assert_eq!(empty.body["summary"]["warning"], 0);
    assert_eq!(empty.body["summary"]["critical"], 0);
    assert_eq!(empty.body["summary"]["highest"], "normal");
    let baseline = counts(pool).await;
    assert_eq!(baseline.len(), 4);

    // Queue oldest-age warning boundary: 4m normal, 5m exactly warning, repeat stable.
    let project = seed_project(pool, "p701-alerts", "P701 alerts project", owner).await;
    let queued_task = insert_task(pool, project, "Queued task", "ready").await;
    sqlx::query(
        "INSERT INTO worker_commands (id, project_id, task_id, kind, status, idempotency_key, \
         payload, priority, created_at, updated_at) \
         VALUES ($1, $2, $3, 'run_task', 'queued', 'p701:alerts:queued', '{}'::jsonb, 0, $4, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .bind(queued_task)
    .bind(dt(t0))
    .execute(pool)
    .await
    .expect("insert queued command");

    app.set_now(dt("2026-12-15T12:04:00.000Z"));
    let t1 = "2026-12-15T12:04:00.000Z";
    let before_warning = send_json(
        &app,
        Method::GET,
        "/api/v1/ops/alerts",
        read_headers.clone(),
        None,
    )
    .await;
    assert_eq!(
        alert(&before_warning.body, "queue_oldest_age")["state"],
        "normal"
    );
    assert_eq!(
        alert(&before_warning.body, "queue_oldest_age")["measured_value"],
        240_000
    );
    assert_eq!(alert(&before_warning.body, "queue_oldest_age")["since"], t0);
    assert_eq!(
        alert(&before_warning.body, "queue_oldest_age")["last_changed"],
        t0
    );
    assert_eq!(
        alert(&before_warning.body, "queue_oldest_age")["evaluated_at"],
        t1
    );

    let t2 = "2026-12-15T12:05:00.000Z";
    app.set_now(dt(t2));
    let warning = send_json(
        &app,
        Method::GET,
        "/api/v1/ops/alerts",
        read_headers.clone(),
        None,
    )
    .await;
    assert_eq!(warning.status, StatusCode::OK, "{}", warning.text);
    let queue_alert = alert(&warning.body, "queue_oldest_age");
    assert_eq!(queue_alert["state"], "warning");
    assert_eq!(queue_alert["measured_value"], 300_000);
    assert_eq!(queue_alert["warning_threshold"], 300_000);
    assert_eq!(queue_alert["critical_threshold"], 1_800_000);
    assert_eq!(queue_alert["unit"], "milliseconds");
    assert_eq!(queue_alert["since"], t2);
    assert_eq!(queue_alert["last_changed"], t2);
    assert_eq!(queue_alert["evaluated_at"], t2);

    let t3 = "2026-12-15T12:06:00.000Z";
    app.set_now(dt(t3));
    // Workers: 2 offline (critical at default threshold 2), one with stale_build (warning).
    for (index, stale) in [(1, false), (2, true)] {
        sqlx::query(
            "INSERT INTO workers (id, worker_key, name, version, build_commit, platform, \
             capacity_slots, status, last_heartbeat_at, registered_at, updated_at, stale_build) \
             VALUES ($1, $2, $3, '0.1.0', 'old', 'linux', 1, 'idle', $4, $4, $4, $5)",
        )
        .bind(Uuid::now_v7())
        .bind(format!("p701-alerts-worker-{index}"))
        .bind(format!("Worker {index}"))
        .bind(dt("2026-12-15T11:50:00.000Z"))
        .bind(stale)
        .execute(pool)
        .await
        .expect("insert worker");
    }
    let stable = send_json(
        &app,
        Method::GET,
        "/api/v1/ops/alerts",
        read_headers.clone(),
        None,
    )
    .await;
    assert_eq!(stable.status, StatusCode::OK, "{}", stable.text);
    let queue_alert = alert(&stable.body, "queue_oldest_age");
    assert_eq!(queue_alert["state"], "warning");
    assert_eq!(queue_alert["since"], t2);
    assert_eq!(queue_alert["last_changed"], t2);
    assert_eq!(queue_alert["evaluated_at"], t3);
    assert_eq!(alert(&stable.body, "workers_offline")["state"], "critical");
    assert_eq!(alert(&stable.body, "workers_offline")["measured_value"], 2);
    assert_eq!(alert(&stable.body, "workers_offline")["since"], t3);
    assert_eq!(
        alert(&stable.body, "workers_stale_build")["state"],
        "warning"
    );
    assert_eq!(
        alert(&stable.body, "workers_stale_build")["measured_value"],
        1
    );

    // Add stuck run, 3/5 failed completed runs in window and 90% project quota usage.
    let t4 = "2026-12-15T12:30:00.000Z";
    app.set_now(dt(t4));
    let stuck_task = insert_task(pool, project, "Stuck task", "running").await;
    insert_run(
        pool,
        stuck_task,
        "starting",
        None,
        None,
        "2026-12-15T12:20:00.000Z",
    )
    .await;
    for (index, status) in [
        (1, "failed"),
        (2, "failed"),
        (3, "failed"),
        (4, "succeeded"),
        (5, "succeeded"),
    ] {
        let task = insert_task(pool, project, &format!("Completed task {index}"), "done").await;
        let (class, reason) = if status == "failed" {
            (Some("infrastructure"), Some("timeout"))
        } else {
            (None, None)
        };
        insert_run(
            pool,
            task,
            status,
            class,
            reason,
            "2026-12-15T12:20:00.000Z",
        )
        .await;
    }
    sqlx::query(
        "INSERT INTO project_artifact_quotas (project_id, max_bytes, max_count, updated_at) \
         VALUES ($1, 100, NULL, $2)",
    )
    .bind(project)
    .bind(dt("2026-12-15T12:00:00.000Z"))
    .execute(pool)
    .await
    .expect("insert quota");
    sqlx::query(
        "INSERT INTO artifacts (id, project_id, filename, mime, size_bytes, sha256, storage_key) \
         VALUES ($1, $2, 'quota.bin', 'text/plain', 90, 'sha256:' || $3, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .bind("d".repeat(64))
    .bind(format!("sha256/dd/ee/{}", "d".repeat(64)))
    .execute(pool)
    .await
    .expect("insert artifact");

    let before_calls = counts(pool).await;
    let full = send_json(
        &app,
        Method::GET,
        "/api/v1/ops/alerts",
        read_headers.clone(),
        None,
    )
    .await;
    assert_eq!(full.status, StatusCode::OK, "{}", full.text);
    let queue_alert = alert(&full.body, "queue_oldest_age");
    assert_eq!(queue_alert["state"], "critical");
    assert_eq!(queue_alert["measured_value"], 1_800_000);
    assert_eq!(queue_alert["since"], t4);
    assert_eq!(queue_alert["last_changed"], t4);
    assert_eq!(alert(&full.body, "workers_offline")["state"], "critical");
    assert_eq!(alert(&full.body, "workers_offline")["since"], t3);
    assert_eq!(alert(&full.body, "stuck_runs")["state"], "warning");
    assert_eq!(alert(&full.body, "stuck_runs")["measured_value"], 1);
    assert_eq!(alert(&full.body, "stuck_runs")["since"], t4);
    let failed_rate = alert(&full.body, "failed_rate");
    assert_eq!(failed_rate["state"], "critical");
    assert_eq!(failed_rate["measured_value"], 6_000);
    assert_eq!(failed_rate["unit"], "basis_points");
    assert_eq!(failed_rate["warning_threshold"], 2_500);
    assert_eq!(failed_rate["critical_threshold"], 5_000);
    assert_eq!(failed_rate["since"], t4);
    let quota = alert(&full.body, "artifact_quota_usage");
    assert_eq!(quota["state"], "warning");
    assert_eq!(quota["measured_value"], 9_000);
    assert_eq!(quota["since"], t4);
    assert_eq!(full.body["summary"]["highest"], "critical");
    assert_eq!(full.body["summary"]["total"], 9);
    assert_eq!(
        full.body["summary"]["critical"].as_u64().unwrap_or(0)
            + full.body["summary"]["warning"].as_u64().unwrap_or(0)
            + full.body["summary"]["normal"].as_u64().unwrap_or(0),
        9
    );
    assert!(full.body["summary"]["critical"].as_u64().unwrap_or(0) >= 3);
    assert!(full.body["summary"]["warning"].as_u64().unwrap_or(0) >= 2);

    // Repeat same-state evaluation: no timestamps change and no DB rows are written.
    let repeated = send_json(
        &app,
        Method::GET,
        "/api/v1/ops/alerts",
        read_headers.clone(),
        None,
    )
    .await;
    assert_eq!(repeated.body["items"], full.body["items"]);
    assert_eq!(counts(pool).await, before_calls);

    // Advance time with unchanged state: since/last_changed remain stable, evaluated_at advances.
    app.set_now(dt("2026-12-15T12:31:00.000Z"));
    let tick = send_json(
        &app,
        Method::GET,
        "/api/v1/ops/alerts",
        read_headers.clone(),
        None,
    )
    .await;
    assert_eq!(tick.status, StatusCode::OK, "{}", tick.text);
    for kind in [
        "queue_oldest_age",
        "workers_offline",
        "workers_stale_build",
        "stuck_runs",
        "failed_rate",
        "artifact_quota_usage",
    ] {
        let current = alert(&tick.body, kind);
        let previous = alert(&full.body, kind);
        assert_eq!(current["state"], previous["state"], "{kind} state");
        assert_eq!(current["since"], previous["since"], "{kind} since");
        assert_eq!(
            current["last_changed"], previous["last_changed"],
            "{kind} last_changed"
        );
        assert_eq!(current["evaluated_at"], "2026-12-15T12:31:00.000Z");
    }

    // Recover stuck run and queue: transitions only for those incidents at the new evaluation.
    let t5 = "2026-12-15T12:32:00.000Z";
    app.set_now(dt(t5));
    sqlx::query("UPDATE runs SET status = 'cancelled', finished_at = $1 WHERE task_id = $2")
        .bind(dt(t5))
        .bind(stuck_task)
        .execute(pool)
        .await
        .expect("cancel stuck run");
    sqlx::query("UPDATE worker_commands SET status = 'cancelled' WHERE idempotency_key = 'p701:alerts:queued'")
        .execute(pool)
        .await
        .expect("cancel queued command");
    let recovered = send_json(
        &app,
        Method::GET,
        "/api/v1/ops/alerts",
        read_headers.clone(),
        None,
    )
    .await;
    assert_eq!(recovered.status, StatusCode::OK, "{}", recovered.text);
    for kind in ["stuck_runs", "queue_oldest_age"] {
        let current = alert(&recovered.body, kind);
        assert_eq!(current["state"], "normal", "{kind}");
        assert_eq!(current["since"], t5, "{kind} since");
        assert_eq!(current["last_changed"], t5, "{kind} last_changed");
    }
    // Unrelated alerts keep their original transition timestamps.
    assert_eq!(alert(&recovered.body, "workers_offline")["since"], t3);
    assert_eq!(
        alert(&recovered.body, "workers_offline")["state"],
        "critical"
    );
    assert_eq!(alert(&recovered.body, "stuck_runs")["measured_value"], 0);
    assert_eq!(
        alert(&recovered.body, "queue_oldest_age")["measured_value"],
        0
    );
    let _: Timestamp = Timestamp::parse(t5).expect("timestamp");
    let _ = json!({});
}

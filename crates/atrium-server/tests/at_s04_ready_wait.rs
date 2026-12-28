//! AT-S04 real-PostgreSQL + controlled-time tests for the supervisor long-waiting Ready check:
//! one incident per episode, automatic resolution on pickup, no false alarms for backlog/paused/
//! legitimate waits, and no work enqueued by the check itself.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::unreadable_literal
)]

#[path = "p7_03_support/mod.rs"]
mod p7_03_support;
#[path = "support/mod.rs"]
mod support;

use atrium_contracts::supervisor::{
    ReadyWaitCause as WireCause, ReadyWaitIncidentStatus, ReadyWaitResolution, ReadyWaitState,
};
use atrium_core::TaskStatus;
use atrium_server::queue::{
    ClaimContext, CommandKind, QueueActor, QueueService, QueueTaskRequest, TaskTransitionInput,
};
use atrium_server::supervisor::{SupervisorConfig, SupervisorService};
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::types::Json;
use sqlx::{PgPool, Row};
use std::time::Duration;
use time::OffsetDateTime;
use uuid::Uuid;

use p7_03_support::{TestApp, add_membership, login, seed_account, seed_project, send};
use support::db::migrated_test_db_or_skip;

const BASE_UNIX: i64 = 1_800_000_000;

fn fixed(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(BASE_UNIX + seconds).expect("fixed time")
}

fn config_with_threshold(seconds: i64) -> SupervisorConfig {
    SupervisorConfig {
        ready_wait_threshold: Duration::from_secs(u64::try_from(seconds).expect("positive")),
        ..SupervisorConfig::default()
    }
}

async fn seed_account_project(pool: &PgPool, slug: &str) -> (Uuid, Uuid) {
    let account = Uuid::now_v7();
    sqlx::query("INSERT INTO accounts (id, email, display_name) VALUES ($1, $2, 'AT-S04 User')")
        .bind(account)
        .bind(format!("{slug}@example.test"))
        .execute(pool)
        .await
        .expect("account");
    let project = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, default_branch, created_by) \
         VALUES ($1, $2, $3, 'dev', $4)",
    )
    .bind(project)
    .bind(format!("Project {slug}"))
    .bind(slug)
    .bind(account)
    .execute(pool)
    .await
    .expect("project");
    (account, project)
}

async fn seed_task(
    pool: &PgPool,
    project: Uuid,
    title: &str,
    status: &str,
    parent_id: Option<Uuid>,
    created_seconds: i64,
) -> Uuid {
    let task = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, parent_id, title, kind, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'implementation', $5, $6, $6)",
    )
    .bind(task)
    .bind(project)
    .bind(parent_id)
    .bind(title)
    .bind(status)
    .bind(fixed(created_seconds))
    .execute(pool)
    .await
    .expect("task");
    task
}

async fn seed_task_with_description(
    pool: &PgPool,
    project: Uuid,
    title: &str,
    status: &str,
    description: &str,
    created_seconds: i64,
) -> Uuid {
    let task = seed_task(pool, project, title, status, None, created_seconds).await;
    sqlx::query("UPDATE tasks SET description = $2 WHERE id = $1")
        .bind(task)
        .bind(description)
        .execute(pool)
        .await
        .expect("task description");
    task
}

async fn seed_brief(pool: &PgPool, project: Uuid, title: &str) -> Uuid {
    let brief = Uuid::now_v7();
    sqlx::query("INSERT INTO brief_documents (id, project_id, title) VALUES ($1, $2, $3)")
        .bind(brief)
        .bind(project)
        .bind(title)
        .execute(pool)
        .await
        .expect("brief");
    brief
}

async fn seed_brief_link(
    pool: &PgPool,
    brief: Uuid,
    project: Uuid,
    revision: i64,
    node_id: &str,
    task: Uuid,
) {
    sqlx::query(
        "INSERT INTO brief_node_links (id, brief_id, project_id, revision, node_id, task_id) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(Uuid::now_v7())
    .bind(brief)
    .bind(project)
    .bind(revision)
    .bind(node_id)
    .bind(task)
    .execute(pool)
    .await
    .expect("brief node link");
}

async fn seed_worker_custom(
    pool: &PgPool,
    key: &str,
    slots: i32,
    heartbeat_seconds: i64,
    allowed_projects: &[Uuid],
    scopes: &[&str],
    capabilities: serde_json::Value,
) -> Uuid {
    let worker = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO workers (id, worker_key, name, version, platform, status, capacity_slots, \
         last_heartbeat_at, capabilities) \
         VALUES ($1, $2, 'AT-S04 Worker', '0.1.0', 'linux', 'idle', $3, $4, $5)",
    )
    .bind(worker)
    .bind(key)
    .bind(slots)
    .bind(fixed(heartbeat_seconds))
    .bind(sqlx::types::Json(capabilities))
    .execute(pool)
    .await
    .expect("worker");
    let first_project = *allowed_projects
        .first()
        .expect("worker needs a project allowlist");
    let creator: Uuid = sqlx::query_scalar("SELECT created_by FROM projects WHERE id = $1")
        .bind(first_project)
        .fetch_one(pool)
        .await
        .expect("project creator");
    let token = Uuid::now_v7();
    let token_hash = format!("{key}-{:0>64}", "")
        .chars()
        .take(64)
        .collect::<String>();
    let scopes: Vec<String> = scopes.iter().map(|scope| (*scope).to_owned()).collect();
    sqlx::query(
        "INSERT INTO agent_tokens (id, name, token_hash, token_prefix, scopes, created_by, \
         worker_id) VALUES ($1, 'AT-S04 bound token', $2, 'atr_agt_ats04', $3, $4, $5)",
    )
    .bind(token)
    .bind(token_hash)
    .bind(scopes)
    .bind(creator)
    .bind(worker)
    .execute(pool)
    .await
    .expect("worker token");
    for project in allowed_projects {
        sqlx::query("INSERT INTO agent_token_projects (token_id, project_id) VALUES ($1, $2)")
            .bind(token)
            .bind(project)
            .execute(pool)
            .await
            .expect("worker project allowlist");
    }
    worker
}

async fn seed_worker(
    pool: &PgPool,
    key: &str,
    slots: i32,
    heartbeat_seconds: i64,
    allowed_projects: &[Uuid],
) -> Uuid {
    seed_worker_custom(
        pool,
        key,
        slots,
        heartbeat_seconds,
        allowed_projects,
        &[
            "worker:claim",
            "worker:heartbeat",
            "worker:lease",
            "worker:result",
        ],
        json!({}),
    )
    .await
}

async fn incident_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM supervisor_ready_incidents")
        .fetch_one(pool)
        .await
        .expect("incident count")
}

struct PersistedIncident {
    cause: String,
    status: String,
    resolution: Option<String>,
    ready_task_count: i32,
    oldest_ready_at: OffsetDateTime,
    oldest_wait_ms: i64,
    task_ids: Vec<String>,
    details: Value,
    opened_at: OffsetDateTime,
    last_observed_at: OffsetDateTime,
    resolved_at: Option<OffsetDateTime>,
    revision: i64,
}

async fn persisted_incident(pool: &PgPool, incident_id: Uuid) -> PersistedIncident {
    let row = sqlx::query(
        "SELECT cause, status, resolution, ready_task_count, oldest_ready_at, oldest_wait_ms, \
                task_ids, details, opened_at, last_observed_at, resolved_at, revision \
         FROM supervisor_ready_incidents WHERE id = $1",
    )
    .bind(incident_id)
    .fetch_one(pool)
    .await
    .expect("persisted incident");
    let task_ids: Json<Value> = row.try_get("task_ids").expect("task ids");
    let details: Json<Value> = row.try_get("details").expect("incident details");
    PersistedIncident {
        cause: row.try_get("cause").expect("cause"),
        status: row.try_get("status").expect("status"),
        resolution: row.try_get("resolution").expect("resolution"),
        ready_task_count: row.try_get("ready_task_count").expect("count"),
        oldest_ready_at: row.try_get("oldest_ready_at").expect("oldest ready"),
        oldest_wait_ms: row.try_get("oldest_wait_ms").expect("oldest wait"),
        task_ids: task_ids
            .0
            .as_array()
            .expect("task ids array")
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        details: details.0,
        opened_at: row.try_get("opened_at").expect("opened at"),
        last_observed_at: row.try_get("last_observed_at").expect("last observed"),
        resolved_at: row.try_get("resolved_at").expect("resolved at"),
        revision: row.try_get("revision").expect("revision"),
    }
}

async fn incident_event_rows(pool: &PgPool, incident_id: &str) -> Vec<(String, Option<i64>)> {
    sqlx::query_as(
        "SELECT type, resource_revision FROM events \
         WHERE resource_kind = 'supervisor_ready_incident' AND resource_id = $1 \
         ORDER BY seq ASC",
    )
    .bind(incident_id)
    .fetch_all(pool)
    .await
    .expect("incident events")
}

async fn incident_audit_count(pool: &PgPool, incident_id: Uuid, action: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM audit_events \
         WHERE target_type = 'supervisor_ready_incident' AND target_id = $1 AND action = $2",
    )
    .bind(incident_id)
    .bind(action)
    .fetch_one(pool)
    .await
    .expect("incident audits")
}

#[tokio::test]
async fn ready_wait_opens_one_incident_marks_explanation_and_resolves_on_pickup() {
    let Some(db) =
        migrated_test_db_or_skip("ready_wait_opens_one_incident_and_resolves_on_pickup").await
    else {
        return;
    };
    let pool = db.pool();
    let (account, project) = seed_account_project(pool, "ats04-lifecycle").await;
    let task = seed_task(pool, project, "Waiting ready task", "ready", None, 0).await;
    let service = SupervisorService::with_config(pool.clone(), config_with_threshold(60));

    // Below the threshold: healthy, no incident.
    let early = service
        .project_ready_wait(project, fixed(30))
        .await
        .expect("early check");
    assert_eq!(early.state, ReadyWaitState::Healthy);
    assert!(!early.alert);
    assert!(early.open_incident.is_none());
    assert_eq!(early.total_ready_count, 1);
    assert_eq!(early.long_waiting_count, 0);
    assert_eq!(incident_count(pool).await, 0);

    // Once long-waiting with no worker: one durable incident with explanation/recommendation.
    let changed = service
        .check_ready_wait(fixed(61))
        .await
        .expect("open check");
    assert!(changed >= 1);
    let opened = service
        .project_ready_wait(project, fixed(61))
        .await
        .expect("opened view");
    assert_eq!(opened.state, ReadyWaitState::Alert);
    assert_eq!(opened.cause, Some(WireCause::WorkerUnavailable));
    assert!(opened.alert);
    assert!(opened.summary.contains("no active worker"));
    assert!(opened.explanation.contains("did not enqueue"));
    assert!(opened.recommendation.contains("worker"));
    let incident = opened.open_incident.expect("open incident");
    assert_eq!(incident.cause, WireCause::WorkerUnavailable);
    assert_eq!(incident.status, ReadyWaitIncidentStatus::Open);
    assert_eq!(incident.ready_task_count, 1);
    assert_eq!(incident.task_ids.len(), 1);
    assert_eq!(incident_count(pool).await, 1);

    // The check itself never enqueues work or mutates the Ready task.
    let commands: i64 = sqlx::query_scalar("SELECT count(*) FROM worker_commands")
        .fetch_one(pool)
        .await
        .expect("commands");
    assert_eq!(commands, 0, "check must not enqueue run_task work");
    let (status, revision): (String, i64) =
        sqlx::query_as("SELECT status, revision FROM tasks WHERE id = $1")
            .bind(task)
            .fetch_one(pool)
            .await
            .expect("task row");
    assert_eq!(status, "ready");
    assert_eq!(revision, 1);
    let opened_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'supervisor.ready_incident_opened'",
    )
    .fetch_one(pool)
    .await
    .expect("opened events");
    assert_eq!(opened_events, 1);
    let opened_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'supervisor.ready_incident_opened'",
    )
    .fetch_one(pool)
    .await
    .expect("opened audits");
    assert_eq!(opened_audits, 1);

    // Repeated deterministic checks update the same single open incident (no duplicate alert).
    service.check_ready_wait(fixed(120)).await.expect("repeat");
    let repeated = service
        .project_ready_wait(project, fixed(120))
        .await
        .expect("repeated view");
    assert_eq!(
        repeated.open_incident.expect("same incident").id,
        incident.id
    );
    assert_eq!(incident_count(pool).await, 1);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM events WHERE type = 'supervisor.ready_incident_opened'"
        )
        .fetch_one(pool)
        .await
        .expect("opened events"),
        1
    );

    // Real claim/pickup of the Ready task automatically resolves the incident.
    seed_worker(pool, "ats04-lifecycle-worker", 1, 130, &[project]).await;
    let queue = QueueService::new(pool.clone());
    queue
        .queue_task(&QueueTaskRequest {
            task_id: task,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(account),
            now: fixed(130),
        })
        .await
        .expect("queue task");
    let worker: Uuid = sqlx::query_scalar("SELECT id FROM workers WHERE worker_key = $1")
        .bind("ats04-lifecycle-worker")
        .fetch_one(pool)
        .await
        .expect("worker id");
    let claimed = QueueService::new(pool.clone())
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: fixed(131),
        })
        .await
        .expect("claim")
        .expect("claimed command");
    assert_eq!(claimed.command.task_id, Some(task));

    service
        .check_ready_wait(fixed(140))
        .await
        .expect("resolve check");
    let resolved = service
        .project_ready_wait(project, fixed(140))
        .await
        .expect("resolved view");
    assert_eq!(resolved.state, ReadyWaitState::Healthy);
    assert!(!resolved.alert);
    assert!(resolved.open_incident.is_none());
    assert_eq!(resolved.incidents.len(), 1);
    assert_eq!(
        resolved.incidents[0].status,
        ReadyWaitIncidentStatus::Resolved
    );
    assert_eq!(
        resolved.incidents[0].resolution,
        Some(ReadyWaitResolution::PickedUp)
    );
    assert_eq!(resolved.incidents[0].id, incident.id);
    assert!(resolved.incidents[0].resolved_at.is_some());
    assert_eq!(incident_count(pool).await, 1);
    let resolved_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'supervisor.ready_incident_resolved'",
    )
    .fetch_one(pool)
    .await
    .expect("resolved events");
    assert_eq!(resolved_events, 1);
    let picked_up: String =
        sqlx::query_scalar("SELECT resolution FROM supervisor_ready_incidents WHERE id = $1")
            .bind(incident.id.parse::<Uuid>().expect("incident uuid"))
            .fetch_one(pool)
            .await
            .expect("resolution");
    assert_eq!(picked_up, "picked_up");

    // Realtime reconciliation requires strictly increasing resource revisions per incident.
    let incident_events: Vec<(String, Option<i64>)> = sqlx::query_as(
        "SELECT type, resource_revision FROM events \
         WHERE resource_kind = 'supervisor_ready_incident' AND resource_id = $1 \
         ORDER BY seq ASC",
    )
    .bind(&incident.id)
    .fetch_all(pool)
    .await
    .expect("incident events");
    assert_eq!(
        incident_events
            .iter()
            .map(|(event_type, _)| event_type.as_str())
            .collect::<Vec<_>>(),
        vec![
            "supervisor.ready_incident_opened",
            "supervisor.ready_incident_resolved"
        ]
    );
    let opened_revision = incident_events[0].1.expect("opened revision");
    let resolved_revision = incident_events[1].1.expect("resolved revision");
    assert_eq!(opened_revision, 1);
    assert!(
        resolved_revision > opened_revision,
        "resolved event revision {resolved_revision} must advance past opened revision {opened_revision}"
    );
    let stored_revision: i64 =
        sqlx::query_scalar("SELECT revision FROM supervisor_ready_incidents WHERE id = $1")
            .bind(incident.id.parse::<Uuid>().expect("incident uuid"))
            .fetch_one(pool)
            .await
            .expect("incident revision");
    assert_eq!(resolved_revision, stored_revision);

    drop(service);
    drop(queue);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn pickup_attribution_tracks_tasks_beyond_bounded_presentation_ids() {
    let Some(db) = migrated_test_db_or_skip("pickup_attribution_beyond_presentation_bound").await
    else {
        return;
    };
    let pool = db.pool();
    let (account, project) = seed_account_project(pool, "ats04-pickup-bound").await;
    let mut tasks = Vec::new();
    for index in 0..55 {
        let task = seed_task(
            pool,
            project,
            &format!("Ready bounded {index}"),
            "ready",
            None,
            0,
        )
        .await;
        tasks.push(task);
    }
    let service = SupervisorService::with_config(pool.clone(), config_with_threshold(60));

    service
        .check_ready_wait(fixed(61))
        .await
        .expect("open bounded incident");
    let opened_view = service
        .project_ready_wait(project, fixed(61))
        .await
        .expect("opened bounded view");
    assert_eq!(opened_view.state, ReadyWaitState::Alert);
    assert_eq!(opened_view.cause, Some(WireCause::WorkerUnavailable));
    assert_eq!(opened_view.primary_task_count, 55);
    let incident_view = opened_view.open_incident.expect("bounded incident");
    assert_eq!(incident_view.ready_task_count, 55);
    assert_eq!(
        incident_view.task_ids.len(),
        50,
        "presentation task ids remain bounded to 50"
    );
    let incident_id = incident_view.id.parse::<Uuid>().expect("incident uuid");
    let pickup_rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM supervisor_ready_incident_pickup_tasks WHERE incident_id = $1",
    )
    .bind(incident_id)
    .fetch_one(pool)
    .await
    .expect("pickup attribution rows");
    assert_eq!(
        pickup_rows, 55,
        "complete pickup attribution must cover every actionable task"
    );
    let mut sorted_tasks = tasks.clone();
    sorted_tasks.sort_unstable();
    let picked_task = *sorted_tasks.last().expect("55 seeded tasks");
    assert!(
        !incident_view
            .task_ids
            .iter()
            .any(|id| id.to_string() == picked_task.to_string()),
        "test must claim a task outside the bounded presentation list"
    );

    // Updating the same open incident preserves the complete attribution set without duplicates.
    service
        .check_ready_wait(fixed(100))
        .await
        .expect("repeat check");
    let pickup_rows_after_update: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM supervisor_ready_incident_pickup_tasks WHERE incident_id = $1",
    )
    .bind(incident_id)
    .fetch_one(pool)
    .await
    .expect("pickup attribution rows after update");
    assert_eq!(pickup_rows_after_update, 55);
    assert_eq!(incident_count(pool).await, 1);

    // Claim the 55th task (outside presentation) with a fresh multi-slot worker; automatic
    // resolution must attribute the pickup from the complete set rather than the bounded list.
    seed_worker(pool, "ats04-pickup-bound-worker", 60, 130, &[project]).await;
    let queue = QueueService::new(pool.clone());
    queue
        .queue_task(&QueueTaskRequest {
            task_id: picked_task,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(account),
            now: fixed(130),
        })
        .await
        .expect("queue picked task");
    let worker: Uuid = sqlx::query_scalar("SELECT id FROM workers WHERE worker_key = $1")
        .bind("ats04-pickup-bound-worker")
        .fetch_one(pool)
        .await
        .expect("worker id");
    let claimed = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 60,
            now: fixed(131),
        })
        .await
        .expect("claim picked task")
        .expect("claimed picked task");
    assert_eq!(claimed.command.task_id, Some(picked_task));

    service
        .check_ready_wait(fixed(140))
        .await
        .expect("resolve pickup beyond presentation bound");
    let resolved_view = service
        .project_ready_wait(project, fixed(140))
        .await
        .expect("resolved bounded view");
    assert!(!resolved_view.alert);
    assert!(resolved_view.open_incident.is_none());
    assert_eq!(resolved_view.incidents.len(), 1);
    assert_eq!(
        resolved_view.incidents[0].resolution,
        Some(ReadyWaitResolution::PickedUp),
        "pickup of a task outside the bounded presentation ids must resolve as picked_up"
    );
    assert_eq!(resolved_view.incidents[0].id, incident_id.to_string());
    assert_eq!(resolved_view.incidents[0].task_ids.len(), 50);
    assert_eq!(incident_count(pool).await, 1);

    let resolved = persisted_incident(pool, incident_id).await;
    assert_eq!(resolved.status, "resolved");
    assert_eq!(resolved.resolution.as_deref(), Some("picked_up"));
    assert_eq!(resolved.opened_at, fixed(61));
    assert_eq!(resolved.resolved_at, Some(fixed(140)));
    assert_eq!(resolved.revision, 3);
    assert_eq!(resolved.ready_task_count, 55);
    assert_eq!(resolved.task_ids.len(), 50);
    assert_eq!(
        incident_event_rows(pool, &incident_id.to_string()).await,
        vec![
            ("supervisor.ready_incident_opened".to_owned(), Some(1)),
            ("supervisor.ready_incident_resolved".to_owned(), Some(3)),
        ]
    );
    let commands: i64 = sqlx::query_scalar("SELECT count(*) FROM worker_commands")
        .fetch_one(pool)
        .await
        .expect("commands");
    assert_eq!(commands, 1, "check must not enqueue extra work");
    let picked_status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id = $1")
        .bind(picked_task)
        .fetch_one(pool)
        .await
        .expect("picked task status");
    assert_eq!(picked_status, "running");
    let remaining = tasks
        .iter()
        .copied()
        .find(|id| *id != picked_task)
        .expect("remaining task");
    let (remaining_status, remaining_revision): (String, i64) =
        sqlx::query_as("SELECT status, revision FROM tasks WHERE id = $1")
            .bind(remaining)
            .fetch_one(pool)
            .await
            .expect("remaining task state");
    assert_eq!(remaining_status, "ready");
    assert_eq!(remaining_revision, 1);

    drop(queue);
    drop(service);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn mixed_queue_pickup_resolves_incident_as_picked_up() {
    let Some(db) = migrated_test_db_or_skip("mixed_queue_pickup_attribution_regression").await
    else {
        return;
    };
    let pool = db.pool();
    let (account, project) = seed_account_project(pool, "ats04-mixed-pickup").await;
    // Mixed Ready queue: one actionable task (no worker) and one legitimate budget wait.
    let actionable = seed_task(pool, project, "Actionable ready", "ready", None, 0).await;
    let budget_pending = seed_task(pool, project, "Budget waiting ready", "ready", None, 0).await;
    sqlx::query(
        "INSERT INTO budget_waits (id, task_id, project_id, reason_code, started_at) \
         VALUES ($1, $2, $3, 'daily_budget_exceeded', $4)",
    )
    .bind(Uuid::now_v7())
    .bind(budget_pending)
    .bind(project)
    .bind(fixed(0))
    .execute(pool)
    .await
    .expect("budget wait");
    let service = SupervisorService::with_config(pool.clone(), config_with_threshold(60));

    service
        .check_ready_wait(fixed(61))
        .await
        .expect("mixed queue alert check");
    let alert_view = service
        .project_ready_wait(project, fixed(61))
        .await
        .expect("mixed queue alert view");
    assert_eq!(alert_view.state, ReadyWaitState::Alert);
    assert_eq!(alert_view.cause, Some(WireCause::WorkerUnavailable));
    let incident = alert_view.open_incident.expect("mixed queue incident");
    assert_eq!(incident.task_ids.len(), 1);
    assert_eq!(
        incident.task_ids[0].to_string(),
        actionable.to_string(),
        "incident must list only the actionable task, not the budget-waiting task"
    );
    assert_eq!(incident_count(pool).await, 1);

    // A worker appears and claims the actionable task; the budget task remains legitimately
    // waiting. The aggregate state is `waiting`, so pickup attribution must still come from the
    // incident's own task list rather than defaulting to `legitimate_wait`.
    seed_worker(pool, "ats04-mixed-pickup-worker", 1, 130, &[project]).await;
    let queue = QueueService::new(pool.clone());
    queue
        .queue_task(&QueueTaskRequest {
            task_id: actionable,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(account),
            now: fixed(130),
        })
        .await
        .expect("queue actionable task");
    let worker: Uuid = sqlx::query_scalar("SELECT id FROM workers WHERE worker_key = $1")
        .bind("ats04-mixed-pickup-worker")
        .fetch_one(pool)
        .await
        .expect("worker id");
    let claimed = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: fixed(131),
        })
        .await
        .expect("claim actionable")
        .expect("claimed mixed queue task");
    assert_eq!(claimed.command.task_id, Some(actionable));

    service
        .check_ready_wait(fixed(140))
        .await
        .expect("mixed queue resolution check");
    let resolved_view = service
        .project_ready_wait(project, fixed(140))
        .await
        .expect("mixed queue resolved view");
    assert_eq!(resolved_view.state, ReadyWaitState::Waiting);
    assert_eq!(resolved_view.cause, Some(WireCause::Budget));
    assert!(!resolved_view.alert);
    assert!(resolved_view.open_incident.is_none());
    assert_eq!(resolved_view.incidents.len(), 1);
    assert_eq!(
        resolved_view.incidents[0].status,
        ReadyWaitIncidentStatus::Resolved
    );
    assert_eq!(
        resolved_view.incidents[0].resolution,
        Some(ReadyWaitResolution::PickedUp),
        "mixed-queue pickup must attribute the resolution to the claimed incident task"
    );
    assert_eq!(resolved_view.incidents[0].id, incident.id);
    assert_eq!(incident_count(pool).await, 1);

    let commands: i64 = sqlx::query_scalar("SELECT count(*) FROM worker_commands")
        .fetch_one(pool)
        .await
        .expect("commands");
    assert_eq!(commands, 1, "check must not enqueue extra work");
    let (budget_status, budget_revision): (String, i64) =
        sqlx::query_as("SELECT status, revision FROM tasks WHERE id = $1")
            .bind(budget_pending)
            .fetch_one(pool)
            .await
            .expect("budget task row");
    assert_eq!(budget_status, "ready");
    assert_eq!(budget_revision, 1);
    let (actionable_status, _revision): (String, i64) =
        sqlx::query_as("SELECT status, revision FROM tasks WHERE id = $1")
            .bind(actionable)
            .fetch_one(pool)
            .await
            .expect("actionable task row");
    assert_eq!(actionable_status, "running");

    drop(queue);
    drop(service);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn claimed_task_retried_before_next_check_resolves_picked_up_and_bounds_episodes() {
    let Some(db) = migrated_test_db_or_skip("claimed_task_retried_before_next_check").await else {
        return;
    };
    let pool = db.pool();
    let (account, project) = seed_account_project(pool, "ats04-retry-pickup").await;
    let task = seed_task(pool, project, "Claimed then retried", "ready", None, 0).await;
    let service = SupervisorService::with_config(pool.clone(), config_with_threshold(60));
    let queue = QueueService::new(pool.clone());

    // Open an incident for the long-waiting Ready task with no worker.
    service
        .check_ready_wait(fixed(61))
        .await
        .expect("open check");
    let opened = service
        .project_ready_wait(project, fixed(61))
        .await
        .expect("opened view");
    let first_incident = opened
        .open_incident
        .expect("first incident")
        .id
        .parse::<Uuid>()
        .expect("incident uuid");
    let first_persisted = persisted_incident(pool, first_incident).await;
    assert_eq!(first_persisted.cause, "worker_unavailable");
    assert_eq!(first_persisted.status, "open");
    assert_eq!(first_persisted.ready_task_count, 1);
    assert_eq!(first_persisted.oldest_ready_at, fixed(0));
    assert_eq!(first_persisted.oldest_wait_ms, 61_000);
    assert_eq!(first_persisted.task_ids, vec![task.to_string()]);
    assert_eq!(
        first_persisted.details["cause_counts"],
        json!({"worker_unavailable": 1})
    );
    assert_eq!(first_persisted.opened_at, fixed(61));
    assert_eq!(first_persisted.revision, 1);

    // A worker claims the task at t=131, then the task is retried back to Ready at t=132 before
    // the next supervisor check at t=140.
    seed_worker(pool, "ats04-retry-worker", 1, 131, &[project]).await;
    queue
        .queue_task(&QueueTaskRequest {
            task_id: task,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(account),
            now: fixed(130),
        })
        .await
        .expect("queue retry task");
    let worker: Uuid = sqlx::query_scalar("SELECT id FROM workers WHERE worker_key = $1")
        .bind("ats04-retry-worker")
        .fetch_one(pool)
        .await
        .expect("worker id");
    let claimed = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: fixed(131),
        })
        .await
        .expect("claim retry task")
        .expect("claimed retry task");
    assert_eq!(claimed.command.task_id, Some(task));
    let retried = queue
        .transition_task(&TaskTransitionInput {
            task_id: task,
            expected_status: Some(TaskStatus::Running),
            expected_revision: None,
            to: TaskStatus::Ready,
            reason: Some("retry".to_owned()),
            attempt_budget: None,
            actor: QueueActor::System,
            now: fixed(132),
        })
        .await
        .expect("retry transition");
    assert_eq!(retried.status, TaskStatus::Ready);
    assert_eq!(retried.revision, 3);

    // At t=140 the retried Ready task is below the threshold (Healthy), but the claim must still
    // resolve the incident as picked_up exactly once.
    service
        .check_ready_wait(fixed(140))
        .await
        .expect("resolution check");
    let resolved_view = service
        .project_ready_wait(project, fixed(140))
        .await
        .expect("resolved view");
    assert_eq!(resolved_view.state, ReadyWaitState::Healthy);
    assert!(!resolved_view.alert);
    assert!(resolved_view.open_incident.is_none());
    assert_eq!(resolved_view.incidents.len(), 1);
    assert_eq!(resolved_view.incidents[0].id, first_incident.to_string());
    assert_eq!(
        resolved_view.incidents[0].status,
        ReadyWaitIncidentStatus::Resolved
    );
    assert_eq!(
        resolved_view.incidents[0].resolution,
        Some(ReadyWaitResolution::PickedUp)
    );

    let resolved = persisted_incident(pool, first_incident).await;
    assert_eq!(resolved.status, "resolved");
    assert_eq!(resolved.resolution.as_deref(), Some("picked_up"));
    assert_eq!(resolved.opened_at, fixed(61));
    assert_eq!(resolved.resolved_at, Some(fixed(140)));
    assert_eq!(resolved.last_observed_at, fixed(140));
    assert_eq!(resolved.revision, 2);
    assert_eq!(resolved.ready_task_count, 1);
    assert_eq!(resolved.task_ids, vec![task.to_string()]);
    assert_eq!(
        incident_event_rows(pool, &first_incident.to_string()).await,
        vec![
            ("supervisor.ready_incident_opened".to_owned(), Some(1)),
            ("supervisor.ready_incident_resolved".to_owned(), Some(2)),
        ]
    );
    assert_eq!(
        incident_audit_count(pool, first_incident, "supervisor.ready_incident_opened").await,
        1
    );
    assert_eq!(
        incident_audit_count(pool, first_incident, "supervisor.ready_incident_resolved").await,
        1
    );

    // The supervisor check itself only wrote incident bookkeeping; the retry task, the single
    // claimed command and the task revision remain untouched by the check.
    let commands: i64 = sqlx::query_scalar("SELECT count(*) FROM worker_commands")
        .fetch_one(pool)
        .await
        .expect("commands");
    assert_eq!(commands, 1, "check must not enqueue extra work");
    let (status, revision): (String, i64) =
        sqlx::query_as("SELECT status, revision FROM tasks WHERE id = $1")
            .bind(task)
            .fetch_one(pool)
            .await
            .expect("retried task row");
    assert_eq!(status, "ready");
    assert_eq!(revision, 3);

    // A later check at t=500 sees a new actionable wait episode (worker heartbeat is stale and
    // the retried Ready task has now waited past the threshold again). It must open a distinct
    // incident rather than mutating or reopening the resolved one.
    service
        .check_ready_wait(fixed(500))
        .await
        .expect("second episode check");
    let second_view = service
        .project_ready_wait(project, fixed(500))
        .await
        .expect("second episode view");
    assert_eq!(second_view.state, ReadyWaitState::Alert);
    assert_eq!(second_view.cause, Some(WireCause::WorkerUnavailable));
    let second_incident = second_view
        .open_incident
        .expect("second incident")
        .id
        .parse::<Uuid>()
        .expect("second incident uuid");
    assert_ne!(second_incident, first_incident);
    assert_eq!(incident_count(pool).await, 2);
    let second_persisted = persisted_incident(pool, second_incident).await;
    assert_eq!(second_persisted.status, "open");
    assert_eq!(second_persisted.opened_at, fixed(500));
    assert_eq!(second_persisted.oldest_ready_at, fixed(132));
    assert_eq!(second_persisted.oldest_wait_ms, 368_000);
    assert_eq!(second_persisted.ready_task_count, 1);
    assert_eq!(second_persisted.task_ids, vec![task.to_string()]);
    assert_eq!(second_persisted.revision, 1);
    assert_eq!(
        incident_event_rows(pool, &second_incident.to_string()).await,
        vec![("supervisor.ready_incident_opened".to_owned(), Some(1))]
    );
    let bounded_first = persisted_incident(pool, first_incident).await;
    assert_eq!(bounded_first.status, "resolved");
    assert_eq!(bounded_first.resolution.as_deref(), Some("picked_up"));
    assert_eq!(bounded_first.resolved_at, Some(fixed(140)));
    assert_eq!(bounded_first.revision, 2);

    drop(queue);
    drop(service);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn retried_task_claimed_before_attribution_does_not_resolve_existing_incident() {
    let Some(db) = migrated_test_db_or_skip("retried_task_claimed_before_attribution").await else {
        return;
    };
    let pool = db.pool();
    let (account, project) = seed_account_project(pool, "ats04-attribution-time").await;
    // `primary` opens the incident at t=61. `later` is created at t=70, claimed at t=80 while the
    // incident is open, retried back to Ready at t=81, and only joins the incident attribution
    // once it waits past the 60s threshold at the t=142 check.
    let primary = seed_task(pool, project, "Primary waiting ready", "ready", None, 0).await;
    let later = seed_task(
        pool,
        project,
        "Retried claimed before attribution",
        "ready",
        None,
        70,
    )
    .await;
    let service = SupervisorService::with_config(
        pool.clone(),
        SupervisorConfig {
            ready_wait_threshold: Duration::from_secs(60),
            worker_offline_after: Duration::from_secs(30),
            ..SupervisorConfig::default()
        },
    );
    let queue = QueueService::new(pool.clone());

    service
        .check_ready_wait(fixed(61))
        .await
        .expect("open incident check");
    let opened_view = service
        .project_ready_wait(project, fixed(61))
        .await
        .expect("opened view");
    assert_eq!(opened_view.state, ReadyWaitState::Alert);
    assert_eq!(opened_view.cause, Some(WireCause::WorkerUnavailable));
    let incident_id = opened_view
        .open_incident
        .expect("open incident")
        .id
        .parse::<Uuid>()
        .expect("incident uuid");
    let opened = persisted_incident(pool, incident_id).await;
    assert_eq!(opened.status, "open");
    assert_eq!(opened.opened_at, fixed(61));
    assert_eq!(opened.revision, 1);
    assert_eq!(opened.task_ids, vec![primary.to_string()]);
    assert_eq!(incident_count(pool).await, 1);

    // A worker claims `later` at t=80 (after incident opening, before its attribution) and the
    // task is retried back to Ready at t=81.
    seed_worker(pool, "ats04-attribution-worker", 1, 80, &[project]).await;
    queue
        .queue_task(&QueueTaskRequest {
            task_id: later,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(account),
            now: fixed(79),
        })
        .await
        .expect("queue later task");
    let worker: Uuid = sqlx::query_scalar("SELECT id FROM workers WHERE worker_key = $1")
        .bind("ats04-attribution-worker")
        .fetch_one(pool)
        .await
        .expect("worker id");
    let claimed = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: fixed(80),
        })
        .await
        .expect("claim later task")
        .expect("claimed later task");
    assert_eq!(claimed.command.task_id, Some(later));
    let retried = queue
        .transition_task(&TaskTransitionInput {
            task_id: later,
            expected_status: Some(TaskStatus::Running),
            expected_revision: None,
            to: TaskStatus::Ready,
            reason: Some("retry".to_owned()),
            attempt_budget: None,
            actor: QueueActor::System,
            now: fixed(81),
        })
        .await
        .expect("retry later transition");
    assert_eq!(retried.status, TaskStatus::Ready);

    // At t=142 the worker is stale and both Ready tasks are long-waiting; `later` joins the
    // existing incident attribution at t=142, after its t=80 claim event.
    service
        .check_ready_wait(fixed(142))
        .await
        .expect("attribution update check");
    let updated = persisted_incident(pool, incident_id).await;
    assert_eq!(updated.status, "open");
    assert_eq!(updated.opened_at, fixed(61));
    assert_eq!(updated.last_observed_at, fixed(142));
    assert_eq!(updated.revision, 2);
    assert_eq!(updated.ready_task_count, 2);
    let mut expected_tasks = vec![primary.to_string(), later.to_string()];
    expected_tasks.sort();
    let mut actual_tasks = updated.task_ids.clone();
    actual_tasks.sort();
    assert_eq!(actual_tasks, expected_tasks);
    assert_eq!(incident_count(pool).await, 1);
    let attribution_rows: Vec<(Uuid, OffsetDateTime)> = sqlx::query_as(
        "SELECT task_id, attributed_at FROM supervisor_ready_incident_pickup_tasks \
         WHERE incident_id = $1 ORDER BY task_id",
    )
    .bind(incident_id)
    .fetch_all(pool)
    .await
    .expect("attribution rows");
    let mut expected_rows = vec![(primary, fixed(61)), (later, fixed(142))];
    expected_rows.sort_by_key(|(task_id, _)| *task_id);
    assert_eq!(attribution_rows, expected_rows);
    assert_eq!(
        incident_event_rows(pool, &incident_id.to_string()).await,
        vec![("supervisor.ready_incident_opened".to_owned(), Some(1))]
    );

    // Repeated checks must preserve the same incident and its single opened event: the t=80
    // claim happened before `later` was attributed at t=142 and cannot resolve the episode.
    for (seconds, revision) in [(150, 3), (160, 4)] {
        service
            .check_ready_wait(fixed(seconds))
            .await
            .expect("repeated preservation check");
        let preserved = persisted_incident(pool, incident_id).await;
        assert_eq!(preserved.status, "open");
        assert_eq!(preserved.opened_at, fixed(61));
        assert_eq!(preserved.last_observed_at, fixed(seconds));
        assert_eq!(preserved.revision, revision);
        assert_eq!(preserved.resolved_at, None);
        assert_eq!(preserved.resolution, None);
        assert_eq!(preserved.ready_task_count, 2);
        assert_eq!(incident_count(pool).await, 1);
        assert_eq!(
            incident_event_rows(pool, &incident_id.to_string()).await,
            vec![("supervisor.ready_incident_opened".to_owned(), Some(1))]
        );
    }

    // Actually claiming an attributed task at t=200 (after attribution) resolves the same
    // incident automatically; the check itself enqueues no work and mutates no task.
    seed_worker(pool, "ats04-attribution-pickup-worker", 5, 200, &[project]).await;
    queue
        .queue_task(&QueueTaskRequest {
            task_id: primary,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(account),
            now: fixed(199),
        })
        .await
        .expect("queue primary task");
    let pickup_worker: Uuid = sqlx::query_scalar("SELECT id FROM workers WHERE worker_key = $1")
        .bind("ats04-attribution-pickup-worker")
        .fetch_one(pool)
        .await
        .expect("pickup worker id");
    let picked = queue
        .claim_next(&ClaimContext {
            worker_id: pickup_worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 5,
            now: fixed(200),
        })
        .await
        .expect("claim attributed task")
        .expect("claimed attributed task");
    assert_eq!(picked.command.task_id, Some(primary));
    let commands_before_check: i64 = sqlx::query_scalar("SELECT count(*) FROM worker_commands")
        .fetch_one(pool)
        .await
        .expect("commands before check");
    let task_states_before_check: Vec<(Uuid, String, i64)> =
        sqlx::query_as("SELECT id, status, revision FROM tasks WHERE id = ANY($1) ORDER BY id")
            .bind(vec![primary, later])
            .fetch_all(pool)
            .await
            .expect("task states before check");

    service
        .check_ready_wait(fixed(210))
        .await
        .expect("pickup resolution check");
    let resolved = persisted_incident(pool, incident_id).await;
    assert_eq!(resolved.status, "resolved");
    assert_eq!(resolved.resolution.as_deref(), Some("picked_up"));
    assert_eq!(resolved.opened_at, fixed(61));
    assert_eq!(resolved.resolved_at, Some(fixed(210)));
    assert_eq!(resolved.last_observed_at, fixed(210));
    assert_eq!(resolved.revision, 5);
    assert_eq!(incident_count(pool).await, 1);
    assert_eq!(
        incident_event_rows(pool, &incident_id.to_string()).await,
        vec![
            ("supervisor.ready_incident_opened".to_owned(), Some(1)),
            ("supervisor.ready_incident_resolved".to_owned(), Some(5)),
        ]
    );
    assert_eq!(
        incident_audit_count(pool, incident_id, "supervisor.ready_incident_opened").await,
        1
    );
    assert_eq!(
        incident_audit_count(pool, incident_id, "supervisor.ready_incident_resolved").await,
        1
    );
    let commands_after_check: i64 = sqlx::query_scalar("SELECT count(*) FROM worker_commands")
        .fetch_one(pool)
        .await
        .expect("commands after check");
    assert_eq!(
        commands_after_check, commands_before_check,
        "check must not enqueue work"
    );
    let task_states_after_check: Vec<(Uuid, String, i64)> =
        sqlx::query_as("SELECT id, status, revision FROM tasks WHERE id = ANY($1) ORDER BY id")
            .bind(vec![primary, later])
            .fetch_all(pool)
            .await
            .expect("task states after check");
    assert_eq!(
        task_states_after_check, task_states_before_check,
        "check must not mutate task state"
    );

    drop(queue);
    drop(service);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn claimed_task_blocked_before_next_check_resolves_picked_up() {
    let Some(db) = migrated_test_db_or_skip("claimed_task_blocked_before_next_check").await else {
        return;
    };
    let pool = db.pool();
    let (account, project) = seed_account_project(pool, "ats04-blocked-pickup").await;
    let task = seed_task(pool, project, "Claimed then blocked", "ready", None, 0).await;
    let service = SupervisorService::with_config(pool.clone(), config_with_threshold(60));
    let queue = QueueService::new(pool.clone());

    service
        .check_ready_wait(fixed(61))
        .await
        .expect("open check");
    let opened = service
        .project_ready_wait(project, fixed(61))
        .await
        .expect("opened view");
    let incident_id = opened
        .open_incident
        .expect("incident")
        .id
        .parse::<Uuid>()
        .expect("incident uuid");

    seed_worker(pool, "ats04-blocked-worker", 1, 131, &[project]).await;
    queue
        .queue_task(&QueueTaskRequest {
            task_id: task,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(account),
            now: fixed(130),
        })
        .await
        .expect("queue blocked task");
    let worker: Uuid = sqlx::query_scalar("SELECT id FROM workers WHERE worker_key = $1")
        .bind("ats04-blocked-worker")
        .fetch_one(pool)
        .await
        .expect("worker id");
    let claimed = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: fixed(131),
        })
        .await
        .expect("claim blocked task")
        .expect("claimed blocked task");
    assert_eq!(claimed.command.task_id, Some(task));
    let blocked = queue
        .transition_task(&TaskTransitionInput {
            task_id: task,
            expected_status: Some(TaskStatus::Running),
            expected_revision: None,
            to: TaskStatus::Blocked,
            reason: Some("attempts_exhausted".to_owned()),
            attempt_budget: None,
            actor: QueueActor::System,
            now: fixed(132),
        })
        .await
        .expect("block transition");
    assert_eq!(blocked.status, TaskStatus::Blocked);
    assert_eq!(blocked.revision, 3);

    service
        .check_ready_wait(fixed(140))
        .await
        .expect("resolution check");
    let resolved_view = service
        .project_ready_wait(project, fixed(140))
        .await
        .expect("resolved view");
    assert_eq!(resolved_view.state, ReadyWaitState::Healthy);
    assert!(resolved_view.open_incident.is_none());
    assert_eq!(resolved_view.incidents.len(), 1);
    assert_eq!(
        resolved_view.incidents[0].resolution,
        Some(ReadyWaitResolution::PickedUp)
    );

    let persisted = persisted_incident(pool, incident_id).await;
    assert_eq!(persisted.status, "resolved");
    assert_eq!(persisted.resolution.as_deref(), Some("picked_up"));
    assert_eq!(persisted.opened_at, fixed(61));
    assert_eq!(persisted.resolved_at, Some(fixed(140)));
    assert_eq!(persisted.last_observed_at, fixed(140));
    assert_eq!(persisted.revision, 2);
    assert_eq!(persisted.ready_task_count, 1);
    assert_eq!(persisted.task_ids, vec![task.to_string()]);
    assert_eq!(
        incident_event_rows(pool, &incident_id.to_string()).await,
        vec![
            ("supervisor.ready_incident_opened".to_owned(), Some(1)),
            ("supervisor.ready_incident_resolved".to_owned(), Some(2)),
        ]
    );
    assert_eq!(
        incident_audit_count(pool, incident_id, "supervisor.ready_incident_opened").await,
        1
    );
    assert_eq!(
        incident_audit_count(pool, incident_id, "supervisor.ready_incident_resolved").await,
        1
    );

    // A later check sees no Ready work, opens no second incident, and leaves the blocked task and
    // the single claimed command untouched.
    service
        .check_ready_wait(fixed(500))
        .await
        .expect("post-block check");
    let later = service
        .project_ready_wait(project, fixed(500))
        .await
        .expect("later view");
    assert_eq!(later.state, ReadyWaitState::Healthy);
    assert!(later.open_incident.is_none());
    assert_eq!(incident_count(pool).await, 1);
    let commands: i64 = sqlx::query_scalar("SELECT count(*) FROM worker_commands")
        .fetch_one(pool)
        .await
        .expect("commands");
    assert_eq!(commands, 1, "check must not enqueue extra work");
    let (status, revision): (String, i64) =
        sqlx::query_as("SELECT status, revision FROM tasks WHERE id = $1")
            .bind(task)
            .fetch_one(pool)
            .await
            .expect("blocked task row");
    assert_eq!(status, "blocked");
    assert_eq!(revision, 3);

    drop(queue);
    drop(service);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn older_legitimate_wait_alongside_newer_actionable_task_bounds_incident() {
    let Some(db) = migrated_test_db_or_skip("older_legitimate_wait_newer_actionable").await else {
        return;
    };
    let pool = db.pool();
    let (account, project) = seed_account_project(pool, "ats04-older-legit").await;
    // Older task: legitimate open budget wait since t=0.
    let budget_task = seed_task(pool, project, "Older budget wait", "ready", None, 0).await;
    sqlx::query(
        "INSERT INTO budget_waits (id, task_id, project_id, reason_code, started_at) \
         VALUES ($1, $2, $3, 'daily_budget_exceeded', $4)",
    )
    .bind(Uuid::now_v7())
    .bind(budget_task)
    .bind(project)
    .bind(fixed(0))
    .execute(pool)
    .await
    .expect("budget wait");
    // Newer task: actionable worker-unavailable wait since t=50.
    let actionable = seed_task(pool, project, "Newer actionable", "ready", None, 50).await;
    let service = SupervisorService::with_config(pool.clone(), config_with_threshold(60));

    service
        .check_ready_wait(fixed(120))
        .await
        .expect("mixed age alert check");
    let alert_view = service
        .project_ready_wait(project, fixed(120))
        .await
        .expect("mixed age alert view");
    assert_eq!(alert_view.state, ReadyWaitState::Alert);
    assert_eq!(alert_view.cause, Some(WireCause::WorkerUnavailable));
    assert_eq!(alert_view.total_ready_count, 2);
    assert_eq!(alert_view.long_waiting_count, 2);
    assert_eq!(alert_view.oldest_wait_ms, Some(120_000));
    // Live Hub metrics scoped to the actionable cause exclude the older legitimate budget wait.
    assert_eq!(alert_view.primary_task_count, 1);
    assert_eq!(alert_view.primary_oldest_wait_ms, Some(70_000));
    assert_eq!(
        alert_view.cause_counts.get("worker_unavailable"),
        Some(&json!(1))
    );
    assert_eq!(alert_view.cause_counts.get("budget"), Some(&json!(1)));
    let primary_oldest_ready_at = alert_view
        .primary_oldest_ready_at
        .expect("primary oldest ready timestamp");
    let incident_view = alert_view.open_incident.expect("mixed age incident");
    assert_eq!(primary_oldest_ready_at, incident_view.oldest_ready_at);
    assert_eq!(
        alert_view.primary_oldest_wait_ms,
        Some(incident_view.oldest_wait_ms)
    );
    assert_eq!(incident_view.task_ids.len(), 1);
    assert_eq!(
        incident_view.task_ids[0].to_string(),
        actionable.to_string()
    );
    assert_eq!(incident_view.ready_task_count, 1);
    let incident_id = incident_view.id.parse::<Uuid>().expect("incident uuid");

    let opened = persisted_incident(pool, incident_id).await;
    assert_eq!(opened.cause, "worker_unavailable");
    assert_eq!(opened.status, "open");
    assert_eq!(opened.opened_at, fixed(120));
    assert_eq!(opened.ready_task_count, 1);
    assert_eq!(opened.oldest_ready_at, fixed(50));
    assert_eq!(opened.oldest_wait_ms, 70_000);
    assert_eq!(opened.task_ids, vec![actionable.to_string()]);
    assert_eq!(
        opened.details["cause_counts"],
        json!({"worker_unavailable": 1, "budget": 1})
    );
    assert_eq!(opened.details["workers_active"], json!(0));
    assert_eq!(opened.details["review_pending"], json!(0));
    assert_eq!(opened.revision, 1);
    assert_eq!(incident_count(pool).await, 1);

    // A worker claims the newer actionable task at t=131 while the older budget wait remains
    // Ready. The incident must resolve as picked_up and stay bounded to its actionable task.
    seed_worker(pool, "ats04-older-legit-worker", 1, 131, &[project]).await;
    let queue = QueueService::new(pool.clone());
    queue
        .queue_task(&QueueTaskRequest {
            task_id: actionable,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(account),
            now: fixed(130),
        })
        .await
        .expect("queue newer actionable");
    let worker: Uuid = sqlx::query_scalar("SELECT id FROM workers WHERE worker_key = $1")
        .bind("ats04-older-legit-worker")
        .fetch_one(pool)
        .await
        .expect("worker id");
    let claimed = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: fixed(131),
        })
        .await
        .expect("claim newer actionable")
        .expect("claimed newer actionable");
    assert_eq!(claimed.command.task_id, Some(actionable));

    service
        .check_ready_wait(fixed(140))
        .await
        .expect("mixed age resolution check");
    let resolved_view = service
        .project_ready_wait(project, fixed(140))
        .await
        .expect("mixed age resolved view");
    assert_eq!(resolved_view.state, ReadyWaitState::Waiting);
    assert_eq!(resolved_view.cause, Some(WireCause::Budget));
    assert!(!resolved_view.alert);
    assert!(resolved_view.open_incident.is_none());
    assert_eq!(resolved_view.incidents.len(), 1);
    assert_eq!(
        resolved_view.incidents[0].status,
        ReadyWaitIncidentStatus::Resolved
    );
    assert_eq!(
        resolved_view.incidents[0].resolution,
        Some(ReadyWaitResolution::PickedUp)
    );

    let resolved = persisted_incident(pool, incident_id).await;
    assert_eq!(resolved.status, "resolved");
    assert_eq!(resolved.resolution.as_deref(), Some("picked_up"));
    assert_eq!(resolved.opened_at, fixed(120));
    assert_eq!(resolved.resolved_at, Some(fixed(140)));
    assert_eq!(resolved.last_observed_at, fixed(140));
    assert_eq!(resolved.revision, 2);
    assert_eq!(resolved.ready_task_count, 1);
    assert_eq!(resolved.oldest_ready_at, fixed(50));
    assert_eq!(resolved.oldest_wait_ms, 70_000);
    assert_eq!(resolved.task_ids, vec![actionable.to_string()]);
    assert_eq!(
        incident_event_rows(pool, &incident_id.to_string()).await,
        vec![
            ("supervisor.ready_incident_opened".to_owned(), Some(1)),
            ("supervisor.ready_incident_resolved".to_owned(), Some(2)),
        ]
    );
    assert_eq!(
        incident_audit_count(pool, incident_id, "supervisor.ready_incident_opened").await,
        1
    );
    assert_eq!(
        incident_audit_count(pool, incident_id, "supervisor.ready_incident_resolved").await,
        1
    );

    // Repeated checks while the older budget wait continues must not open a new incident or
    // mutate the resolved one, and the check must not enqueue additional work.
    service
        .check_ready_wait(fixed(300))
        .await
        .expect("repeat older legitimate check");
    let repeat_view = service
        .project_ready_wait(project, fixed(300))
        .await
        .expect("repeat older legitimate view");
    assert_eq!(repeat_view.state, ReadyWaitState::Waiting);
    assert_eq!(repeat_view.cause, Some(WireCause::Budget));
    assert!(repeat_view.open_incident.is_none());
    assert_eq!(incident_count(pool).await, 1);
    let commands: i64 = sqlx::query_scalar("SELECT count(*) FROM worker_commands")
        .fetch_one(pool)
        .await
        .expect("commands");
    assert_eq!(commands, 1, "check must not enqueue extra work");
    let (budget_status, budget_revision): (String, i64) =
        sqlx::query_as("SELECT status, revision FROM tasks WHERE id = $1")
            .bind(budget_task)
            .fetch_one(pool)
            .await
            .expect("budget task row");
    assert_eq!(budget_status, "ready");
    assert_eq!(budget_revision, 1);
    let (actionable_status, _revision): (String, i64) =
        sqlx::query_as("SELECT status, revision FROM tasks WHERE id = $1")
            .bind(actionable)
            .fetch_one(pool)
            .await
            .expect("actionable task row");
    assert_eq!(actionable_status, "running");

    drop(queue);
    drop(service);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn expired_and_stopped_loops_never_blame_the_worker_for_unclaimable_work() {
    let Some(db) = migrated_test_db_or_skip("ready_wait_expired").await else {
        return;
    };
    let pool = db.pool();
    let (_, project) = seed_account_project(pool, "ready-expired").await;
    let service = SupervisorService::with_config(pool.clone(), config_with_threshold(60));
    seed_task(pool, project, "Deferred", "ready", None, 0).await;
    service.check_ready_wait(fixed(65)).await.unwrap();
    assert!(
        service
            .project_ready_wait(project, fixed(65))
            .await
            .unwrap()
            .alert
    );
    for (state, deadline) in [("stopped", None), ("active", Some(fixed(70)))] {
        sqlx::query(
            "UPDATE project_loops SET state=$2,deadline_at=$3,
                    stop_reason=CASE WHEN $2='stopped' THEN 'deadline' END,
                    stopped_at=CASE WHEN $2='stopped' THEN $4 END WHERE project_id=$1",
        )
        .bind(project)
        .bind(state)
        .bind(deadline)
        .bind(fixed(70))
        .execute(pool)
        .await
        .unwrap();
        service.check_ready_wait(fixed(70)).await.unwrap();
        let view = service
            .project_ready_wait(project, fixed(70))
            .await
            .unwrap();
        assert_eq!(view.total_ready_count, 1);
        assert!(!view.alert, "{state}: {:?}", view.cause);
        assert!(view.open_incident.is_none());
        assert_eq!(view.state, ReadyWaitState::Suppressed);
        assert!(view.summary.contains("stopped"));
        let hold = &serde_json::to_value(&view).unwrap()["hold"];
        assert_eq!(hold["reason"], "deadline");
        assert_eq!(hold["ready_count"], 1);
        assert!(hold["preview_revision"].is_null());
    }
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM supervisor_ready_incidents WHERE project_id=$1 AND status='resolved'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(count, 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn ready_wait_tracks_explicit_dependencies_until_done_even_after_cancellation() {
    let Some(db) = migrated_test_db_or_skip("ready_wait_explicit_edges").await else {
        return;
    };
    let pool = db.pool();
    let (_, project) = seed_account_project(pool, "ready-edges").await;
    let service = SupervisorService::with_config(pool.clone(), config_with_threshold(60));
    let first = seed_task(pool, project, "Required", "blocked", None, 0).await;
    let second = seed_task(pool, project, "Dependent", "ready", None, 0).await;
    sqlx::query(
        "INSERT INTO task_dependencies(task_id,depends_on_task_id,project_id) VALUES($1,$2,$3)",
    )
    .bind(second)
    .bind(first)
    .bind(project)
    .execute(pool)
    .await
    .unwrap();
    for (at, status) in [(61, "blocked"), (62, "cancelled"), (63, "done")] {
        sqlx::query("UPDATE tasks SET status=$2 WHERE id=$1")
            .bind(first)
            .bind(status)
            .execute(pool)
            .await
            .unwrap();
        service.check_ready_wait(fixed(at)).await.unwrap();
        let view = service
            .project_ready_wait(project, fixed(at))
            .await
            .unwrap();
        assert_eq!(view.total_ready_count, 1);
        if status == "done" {
            assert_eq!(view.cause, Some(WireCause::WorkerUnavailable));
            assert_eq!(incident_count(pool).await, 1);
        } else {
            assert_eq!(view.cause, Some(WireCause::Dependencies), "{status}");
            assert!(!view.alert);
            assert_eq!(incident_count(pool).await, 0);
        }
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn ready_wait_excludes_work_held_by_an_operator_selection() {
    let Some(db) = migrated_test_db_or_skip("ready_wait_selection").await else {
        return;
    };
    let pool = db.pool();
    let (_, project) = seed_account_project(pool, "ready-selection").await;
    let service = SupervisorService::with_config(pool.clone(), config_with_threshold(60));
    let _held = seed_task(pool, project, "Held", "ready", None, 0).await;
    let selected = seed_task(pool, project, "Recent", "ready", None, 50).await;
    sqlx::query("UPDATE project_loops SET only_task_id=$2,deadline_at=$3 WHERE project_id=$1")
        .bind(project)
        .bind(selected)
        .bind(fixed(900))
        .execute(pool)
        .await
        .unwrap();
    service.check_ready_wait(fixed(61)).await.unwrap();
    let view = service
        .project_ready_wait(project, fixed(61))
        .await
        .unwrap();
    assert_eq!(view.total_ready_count, 1);
    assert_eq!(view.long_waiting_count, 0);
    assert_eq!(incident_count(pool).await, 0);
    service.check_ready_wait(fixed(120)).await.unwrap();
    let view = service
        .project_ready_wait(project, fixed(120))
        .await
        .unwrap();
    assert!(view.alert);
    assert_eq!(view.open_incident.unwrap().task_ids.len(), 1);
    sqlx::query(
        "UPDATE project_loops SET only_task_id=NULL,only_generation_job_id=$2,
                 generation_attempts_used=0 WHERE project_id=$1",
    )
    .bind(project)
    .bind(Uuid::now_v7())
    .execute(pool)
    .await
    .unwrap();
    service.check_ready_wait(fixed(125)).await.unwrap();
    let view = service
        .project_ready_wait(project, fixed(125))
        .await
        .unwrap();
    assert_eq!(view.total_ready_count, 0);
    assert!(!view.alert);
    assert!(view.open_incident.is_none());
    let held: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tasks WHERE project_id=$1 AND status='ready'")
            .bind(project)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(held, 2);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn backlog_pause_and_legitimate_waits_do_not_raise_false_alarms() {
    let Some(db) =
        migrated_test_db_or_skip("backlog_pause_and_legitimate_waits_do_not_alert").await
    else {
        return;
    };
    let pool = db.pool();
    let service = SupervisorService::with_config(pool.clone(), config_with_threshold(60));

    // Backlog work is never Ready work.
    let (_account, backlog_project) = seed_account_project(pool, "ats04-backlog").await;
    let _backlog = seed_task(pool, backlog_project, "Backlog task", "backlog", None, 0).await;

    // Explicit project pause suppresses alerts (explanation still available).
    let (_account, paused_project) = seed_account_project(pool, "ats04-paused").await;
    let _paused = seed_task(pool, paused_project, "Paused ready", "ready", None, 0).await;
    sqlx::query("UPDATE project_loops SET state = 'paused' WHERE project_id = $1")
        .bind(paused_project)
        .execute(pool)
        .await
        .expect("pause loop");

    // Closed working-hours schedule is a legitimate wait.
    let (_account, schedule_project) = seed_account_project(pool, "ats04-schedule").await;
    let _schedule_task = seed_task(pool, schedule_project, "Outside hours", "ready", None, 0).await;
    sqlx::query(
        "INSERT INTO project_schedules (project_id, enabled, timezone, windows) \
         VALUES ($1, true, 'UTC', '[]'::jsonb)",
    )
    .bind(schedule_project)
    .execute(pool)
    .await
    .expect("closed schedule");

    // Open budget wait is a legitimate wait.
    let (_account, budget_project) = seed_account_project(pool, "ats04-budget").await;
    let budget_task = seed_task(pool, budget_project, "Budget wait", "ready", None, 0).await;
    sqlx::query(
        "INSERT INTO budget_waits (id, task_id, project_id, reason_code, started_at) \
         VALUES ($1, $2, $3, 'daily_budget_exceeded', $4)",
    )
    .bind(Uuid::now_v7())
    .bind(budget_task)
    .bind(budget_project)
    .bind(fixed(0))
    .execute(pool)
    .await
    .expect("budget wait");

    // A Ready parent goal with an open child is a dependency wait.
    let (_account, dependency_project) = seed_account_project(pool, "ats04-deps").await;
    let parent = seed_task(pool, dependency_project, "Goal parent", "ready", None, 0).await;
    let _child = seed_task(
        pool,
        dependency_project,
        "Open child",
        "backlog",
        Some(parent),
        0,
    )
    .await;

    // Review work occupying saturated project capacity is a legitimate review wait.
    let (_account, review_project) = seed_account_project(pool, "ats04-review").await;
    let review_task = seed_task(
        pool,
        review_project,
        "Ready behind review",
        "ready",
        None,
        0,
    )
    .await;
    let reviewing_task =
        seed_task(pool, review_project, "Awaiting review", "review", None, 0).await;
    seed_worker(pool, "ats04-review-worker", 1, 100, &[review_project]).await;
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status, started_at) \
         VALUES ($1, $2, 1, 'waiting_for_approval', $3)",
    )
    .bind(Uuid::now_v7())
    .bind(reviewing_task)
    .bind(fixed(80))
    .execute(pool)
    .await
    .expect("waiting run");

    let now = fixed(100);
    service.check_ready_wait(now).await.expect("check all");
    assert_eq!(
        incident_count(pool).await,
        0,
        "backlog, pause and legitimate waits must not open incidents"
    );

    let backlog_view = service
        .project_ready_wait(backlog_project, now)
        .await
        .expect("backlog view");
    assert_eq!(backlog_view.state, ReadyWaitState::Healthy);
    assert!(!backlog_view.alert);
    assert_eq!(backlog_view.total_ready_count, 0);

    let paused_view = service
        .project_ready_wait(paused_project, now)
        .await
        .expect("paused view");
    assert_eq!(paused_view.state, ReadyWaitState::Suppressed);
    assert!(!paused_view.alert);
    assert!(paused_view.open_incident.is_none());
    assert_ne!(paused_view.explanation, "");
    assert_ne!(paused_view.recommendation, "");

    let schedule_view = service
        .project_ready_wait(schedule_project, now)
        .await
        .expect("schedule view");
    assert_eq!(schedule_view.state, ReadyWaitState::Waiting);
    assert_eq!(schedule_view.cause, Some(WireCause::WorkingHours));
    assert!(!schedule_view.alert);
    assert!(schedule_view.recommendation.contains("schedule"));

    let budget_view = service
        .project_ready_wait(budget_project, now)
        .await
        .expect("budget view");
    assert_eq!(budget_view.state, ReadyWaitState::Waiting);
    assert_eq!(budget_view.cause, Some(WireCause::Budget));
    assert!(!budget_view.alert);
    assert!(budget_view.recommendation.contains("budget"));

    let dependency_view = service
        .project_ready_wait(dependency_project, now)
        .await
        .expect("dependency view");
    assert_eq!(dependency_view.state, ReadyWaitState::Waiting);
    assert_eq!(dependency_view.cause, Some(WireCause::Dependencies));
    assert!(!dependency_view.alert);
    assert!(dependency_view.recommendation.contains("dependency"));

    let review_view = service
        .project_ready_wait(review_project, now)
        .await
        .expect("review view");
    assert_eq!(review_view.state, ReadyWaitState::Waiting);
    assert_eq!(review_view.cause, Some(WireCause::Review));
    assert!(!review_view.alert);
    assert!(review_view.recommendation.contains("review"));

    let commands: i64 = sqlx::query_scalar("SELECT count(*) FROM worker_commands")
        .fetch_one(pool)
        .await
        .expect("commands");
    assert_eq!(commands, 0, "checks must never enqueue work");
    let _ = review_task;

    drop(service);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn ready_diagnostics_planning_and_drain_share_the_heartbeat_deadline() {
    let Some(db) = migrated_test_db_or_skip("ats04_heartbeat_boundary").await else {
        return;
    };
    let pool = db.pool();
    let (_, project) = seed_account_project(pool, "ats04-boundary").await;
    seed_worker(pool, "boundary", 1, 0, &[project]).await;
    let task = seed_task(pool, project, "Ready", "ready", None, 0).await;
    let service = SupervisorService::with_config(
        pool.clone(),
        SupervisorConfig {
            worker_offline_after: Duration::from_secs(30),
            ..config_with_threshold(10)
        },
    );
    let active = service
        .project_ready_wait(project, fixed(29))
        .await
        .unwrap();
    assert!(
        active.explanation.contains("free slots: 1"),
        "{}",
        active.explanation
    );
    assert_eq!(
        service
            .deploy_drain_status(fixed(29))
            .await
            .unwrap()
            .active_workers,
        1
    );
    // A row locked by some other transaction can still say 'idle' after
    // recovery. Every capacity calculation must apply the time cutoff itself.
    let expired = service
        .project_ready_wait(project, fixed(30))
        .await
        .unwrap();
    assert_eq!(expired.cause, Some(WireCause::WorkerUnavailable));
    assert_eq!(
        service
            .deploy_drain_status(fixed(30))
            .await
            .unwrap()
            .active_workers,
        0
    );
    let tick = service.tick(fixed(30)).await.unwrap();
    assert_eq!(tick.deploy_drain.active_workers, 0);
    let pending: bool = sqlx::query_scalar(
        "SELECT status='ready' AND attempts_used=0 AND NOT EXISTS
         (SELECT FROM worker_commands WHERE task_id=$1) FROM tasks WHERE id=$1",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(pending);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn capacity_override_matches_the_claim_limit_in_ready_diagnostics() {
    let Some(db) = migrated_test_db_or_skip("ats04_override").await else {
        return;
    };
    let pool = db.pool();
    let (_, project) = seed_account_project(pool, "ats04-override").await;
    let worker = seed_worker(pool, "ats04-override-worker", 3, 0, &[project]).await;
    seed_task(pool, project, "Ready", "ready", None, 0).await;
    let service = SupervisorService::with_config(pool.clone(), config_with_threshold(60));
    for (limit, expected) in [(1, 1), (4, 3)] {
        sqlx::query("UPDATE workers SET capacity_override=$1 WHERE id=$2")
            .bind(limit)
            .bind(worker)
            .execute(pool)
            .await
            .unwrap();
        let view = service
            .project_ready_wait(project, fixed(61))
            .await
            .unwrap();
        assert!(
            view.explanation
                .contains(&format!("free slots: {expected}")),
            "{}",
            view.explanation
        );
        assert!(
            view.explanation
                .contains(&format!("project in flight: 0/{expected}"))
        );
    }
    assert_eq!(incident_count(pool).await, 0);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn saturated_capacity_opens_capacity_incident_without_enqueuing() {
    let Some(db) = migrated_test_db_or_skip("saturated_capacity_opens_capacity_incident").await
    else {
        return;
    };
    let pool = db.pool();
    let (_account, project) = seed_account_project(pool, "ats04-capacity").await;
    seed_worker(pool, "ats04-capacity-worker", 1, 0, &[project]).await;
    let running = seed_task(pool, project, "Running task", "running", None, 0).await;
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status, started_at) \
         VALUES ($1, $2, 1, 'running', $3)",
    )
    .bind(Uuid::now_v7())
    .bind(running)
    .bind(fixed(0))
    .execute(pool)
    .await
    .expect("running run");
    let ready = seed_task(pool, project, "Ready behind capacity", "ready", None, 0).await;

    let service = SupervisorService::with_config(pool.clone(), config_with_threshold(60));
    service
        .check_ready_wait(fixed(61))
        .await
        .expect("capacity check");
    let view = service
        .project_ready_wait(project, fixed(61))
        .await
        .expect("capacity view");
    assert_eq!(view.state, ReadyWaitState::Alert);
    assert_eq!(view.cause, Some(WireCause::Capacity));
    assert!(view.alert);
    let incident = view.open_incident.expect("capacity incident");
    assert_eq!(incident.cause, WireCause::Capacity);
    assert_eq!(incident.task_ids.len(), 1);
    assert!(incident.explanation.contains("capacity"));
    assert!(
        incident.recommendation.contains("boost") || incident.recommendation.contains("capacity")
    );
    assert_eq!(incident_count(pool).await, 1);
    let commands: i64 = sqlx::query_scalar("SELECT count(*) FROM worker_commands")
        .fetch_one(pool)
        .await
        .expect("commands");
    assert_eq!(commands, 0, "check must not enqueue run_task work");
    let status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id = $1")
        .bind(ready)
        .fetch_one(pool)
        .await
        .expect("task status");
    assert_eq!(status, "ready");

    drop(service);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn free_worker_with_queued_command_is_not_occupied_and_claim_saturates() {
    let Some(db) = migrated_test_db_or_skip("free_worker_with_queued_command_occupancy").await
    else {
        return;
    };
    let pool = db.pool();
    let (account, project) = seed_account_project(pool, "ats04-queued-capacity").await;
    let first = seed_task(pool, project, "Queued ready one", "ready", None, 0).await;
    let second = seed_task(pool, project, "Queued ready two", "ready", None, 0).await;
    let worker = seed_worker(pool, "ats04-queued-worker", 1, 100, &[project]).await;
    let service = SupervisorService::with_config(pool.clone(), config_with_threshold(60));
    let queue = QueueService::new(pool.clone());
    for task_id in [first, second] {
        queue
            .queue_task(&QueueTaskRequest {
                task_id,
                expected_revision: None,
                payload: Some(json!({})),
                priority: None,
                actor: QueueActor::User(account),
                now: fixed(100),
            })
            .await
            .expect("queue ready task");
    }
    // Queueing a Ready task leaves it Ready with a pending command; no worker lease exists yet.
    let queued: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE project_id = $1 AND status = 'queued'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("queued commands");
    assert_eq!(queued, 2);
    let still_ready: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tasks WHERE project_id = $1 AND status = 'ready'")
            .bind(project)
            .fetch_one(pool)
            .await
            .expect("ready tasks");
    assert_eq!(still_ready, 2);

    // The eligible worker is idle/free; queued commands must not count as occupied capacity.
    service
        .check_ready_wait(fixed(100))
        .await
        .expect("queued check");
    let view = service
        .project_ready_wait(project, fixed(100))
        .await
        .expect("queued view");
    assert_eq!(view.state, ReadyWaitState::Waiting);
    assert_eq!(view.cause, None);
    assert!(!view.alert);
    assert!(view.open_incident.is_none());
    assert!(
        view.explanation.contains("free slots: 1"),
        "{}",
        view.explanation
    );
    assert!(
        view.explanation.contains("project in flight: 0/1"),
        "{}",
        view.explanation
    );
    assert_eq!(incident_count(pool).await, 0);

    // Once the worker really claims one command, its active lease occupies the single lane.
    let claimed = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: fixed(101),
        })
        .await
        .expect("claim queued command")
        .expect("claimed one queued command");
    let claimed_task = claimed.command.task_id.expect("claimed task id");
    let remaining_ready = if claimed_task == first { second } else { first };
    let remaining_view = service
        .project_ready_wait(project, fixed(102))
        .await
        .expect("saturated view");
    assert_eq!(remaining_view.state, ReadyWaitState::Alert);
    assert_eq!(remaining_view.cause, Some(WireCause::Capacity));
    assert!(remaining_view.alert);
    assert!(
        remaining_view.explanation.contains("free slots: 0"),
        "{}",
        remaining_view.explanation
    );
    assert!(
        remaining_view
            .explanation
            .contains("project in flight: 1/1"),
        "{}",
        remaining_view.explanation
    );
    service
        .check_ready_wait(fixed(102))
        .await
        .expect("saturated check");
    let remaining_task = service
        .project_ready_wait(project, fixed(102))
        .await
        .expect("saturated persisted view");
    assert_eq!(remaining_task.task_ids.len(), 1);
    assert_eq!(
        remaining_task.task_ids[0].to_string(),
        remaining_ready.to_string()
    );
    assert_eq!(incident_count(pool).await, 1);

    // The check still never enqueues work: only the two explicitly queued commands exist.
    let commands: i64 = sqlx::query_scalar("SELECT count(*) FROM worker_commands")
        .fetch_one(pool)
        .await
        .expect("commands");
    assert_eq!(commands, 2, "checks must not enqueue extra work");

    drop(queue);
    drop(service);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn ready_wait_http_endpoint_is_project_scoped_and_returns_explanation() {
    let Some(db) = migrated_test_db_or_skip("ready_wait_http_endpoint_scoped").await else {
        return;
    };
    let now = fixed(400);
    let app = TestApp::new(&db, now);
    app.set_now(now);
    let owner = seed_account(&app.pool, "ats04-http-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "ats04-http", "HTTP Wait", owner).await;
    let stranger = seed_account(&app.pool, "ats04-http-stranger@example.test", "member").await;
    add_membership(&app.pool, project, stranger, "viewer", owner).await;
    // Remove the stranger's membership to verify project isolation returns 404.
    sqlx::query("DELETE FROM project_memberships WHERE project_id = $1 AND account_id = $2")
        .bind(project)
        .bind(stranger)
        .execute(&app.pool)
        .await
        .expect("remove membership");
    let task = seed_task(&app.pool, project, "HTTP ready", "ready", None, 0).await;
    let owner_session = login(&app, "ats04-http-owner@example.test").await;
    let stranger_session = login(&app, "ats04-http-stranger@example.test").await;
    let owner_response = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/supervisor/ready-wait"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        owner_response.status,
        StatusCode::OK,
        "{}",
        owner_response.text
    );
    assert_eq!(owner_response.body["state"], "alert");
    assert_eq!(owner_response.body["cause"], "worker_unavailable");
    assert_eq!(owner_response.body["alert"], true);
    assert!(
        owner_response.body["explanation"]
            .as_str()
            .unwrap_or("")
            .contains("did not enqueue")
    );
    assert!(
        owner_response.body["recommendation"]
            .as_str()
            .unwrap_or("")
            .contains("worker")
    );
    assert_eq!(owner_response.body["task_ids"][0], task.to_string());
    assert_eq!(owner_response.body["primary_task_count"], 1);
    assert_eq!(owner_response.body["primary_oldest_wait_ms"], 400_000);
    assert!(owner_response.body["hold"].is_null());

    // Filtering out unrelated queue entries must never make the queue look
    // empty or resumed. The diagnostic only exposes counts and loop revision.
    let preview = Uuid::now_v7();
    sqlx::query("INSERT INTO project_loops(project_id,state,only_generation_job_id,generation_attempts_used,revision,deadline_at,updated_at)
        VALUES ($1,'active',$2,0,9,$3,$4)
        ON CONFLICT(project_id) DO UPDATE SET only_generation_job_id=$2,generation_attempts_used=0,
            state='active',revision=9,deadline_at=$3,updated_at=$4")
        .bind(project).bind(preview).bind(fixed(600)).bind(now).execute(&app.pool).await.unwrap();
    let read = async || {
        send(
            &app,
            Method::GET,
            &format!("/api/v1/projects/{project}/supervisor/ready-wait"),
            owner_session.read_headers(),
            None,
        )
        .await
    };
    let active = read().await;
    assert_eq!(active.status, StatusCode::OK, "{}", active.text);
    assert_eq!(active.body["total_ready_count"], 0);
    assert_eq!(
        active.body["hold"],
        serde_json::json!({"reason":"preview_only","ready_count":1})
    );
    assert!(!active.text.contains(&preview.to_string()));
    assert!(!active.text.contains(&task.to_string()));
    for (revision, scheduled) in [(10_i64, true), (11, false)] {
        sqlx::query("UPDATE project_loops SET state='paused', revision=$2, paused_by_schedule=$3 WHERE project_id=$1")
            .bind(project).bind(revision).bind(scheduled).execute(&app.pool).await.unwrap();
        let paused = read().await;
        assert_eq!(paused.status, StatusCode::OK);
        let hold = &paused.body["hold"];
        assert_eq!(hold["ready_count"], 1);
        if scheduled {
            assert_eq!(hold["reason"], "working_hours");
            assert!(hold["preview_revision"].is_null());
        } else {
            assert_eq!(hold["reason"], "preview_paused");
            assert_eq!(hold["preview_revision"], revision);
        }
        assert!(!paused.text.contains(&preview.to_string()));
        assert!(!paused.text.contains(&task.to_string()));
    }

    let stranger_response = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/supervisor/ready-wait"),
        stranger_session.read_headers(),
        None,
    )
    .await;
    stranger_response.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Public endpoint / unauthenticated request is rejected.
    let unauth = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/supervisor/ready-wait"),
        axum::http::HeaderMap::new(),
        None,
    )
    .await;
    assert_eq!(unauth.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn review_pending_does_not_mask_worker_outage_or_free_capacity() {
    let Some(db) = migrated_test_db_or_skip("review_pending_classification_regressions").await
    else {
        return;
    };
    let pool = db.pool();
    let service = SupervisorService::with_config(pool.clone(), config_with_threshold(60));

    // A project with pending review work but no fresh worker is still a worker outage.
    let (_account, outage_project) = seed_account_project(pool, "ats04-review-outage").await;
    let outage_ready = seed_task(
        pool,
        outage_project,
        "Ready during outage",
        "ready",
        None,
        0,
    )
    .await;
    let _outage_review =
        seed_task(pool, outage_project, "Awaiting review", "review", None, 0).await;

    service
        .check_ready_wait(fixed(100))
        .await
        .expect("outage check");
    let outage_view = service
        .project_ready_wait(outage_project, fixed(100))
        .await
        .expect("outage view");
    assert_eq!(outage_view.state, ReadyWaitState::Alert);
    assert_eq!(outage_view.cause, Some(WireCause::WorkerUnavailable));
    assert!(outage_view.alert);
    let outage_incident = outage_view.open_incident.expect("worker outage incident");
    assert_eq!(outage_incident.cause, WireCause::WorkerUnavailable);
    assert_eq!(outage_incident.task_ids.len(), 1);
    assert_eq!(
        outage_incident.task_ids[0].to_string(),
        outage_ready.to_string()
    );

    // With an active worker and free capacity, pending review does not explain the wait.
    let (_account, free_project) = seed_account_project(pool, "ats04-review-free").await;
    let _free_ready = seed_task(pool, free_project, "Ready with free lane", "ready", None, 0).await;
    let _free_review = seed_task(
        pool,
        free_project,
        "Review without saturation",
        "review",
        None,
        0,
    )
    .await;
    // Project-level capacity saturation triggers a capacity alert even when the shared worker pool
    // has free slots for other projects.
    let (_account, capped_project) = seed_account_project(pool, "ats04-project-cap").await;
    sqlx::query(
        "UPDATE projects SET settings = '{\"max_concurrent_runs\": 1}'::jsonb WHERE id = $1",
    )
    .bind(capped_project)
    .execute(pool)
    .await
    .expect("project cap");
    let running = seed_task(
        pool,
        capped_project,
        "Running at project cap",
        "running",
        None,
        0,
    )
    .await;
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status, started_at) \
         VALUES ($1, $2, 1, 'running', $3)",
    )
    .bind(Uuid::now_v7())
    .bind(running)
    .bind(fixed(0))
    .execute(pool)
    .await
    .expect("running run");
    let capped_ready = seed_task(
        pool,
        capped_project,
        "Ready behind project cap",
        "ready",
        None,
        0,
    )
    .await;
    seed_worker(
        pool,
        "ats04-review-free-worker",
        2,
        100,
        &[free_project, capped_project],
    )
    .await;
    service
        .check_ready_wait(fixed(100))
        .await
        .expect("capped check");
    let free_view = service
        .project_ready_wait(free_project, fixed(100))
        .await
        .expect("free view");
    assert_eq!(free_view.state, ReadyWaitState::Waiting);
    assert_eq!(free_view.cause, None);
    assert!(!free_view.alert);
    assert!(free_view.open_incident.is_none());
    assert!(!free_view.cause_counts.contains_key("review"));

    let capped_view = service
        .project_ready_wait(capped_project, fixed(100))
        .await
        .expect("capped view");
    assert_eq!(capped_view.state, ReadyWaitState::Alert);
    assert_eq!(capped_view.cause, Some(WireCause::Capacity));
    assert!(capped_view.alert);
    let capped_incident = capped_view.open_incident.expect("capacity incident");
    assert_eq!(capped_incident.cause, WireCause::Capacity);
    assert_eq!(capped_incident.task_ids.len(), 1);
    assert_eq!(
        capped_incident.task_ids[0].to_string(),
        capped_ready.to_string()
    );

    // Neither classification opens duplicate incidents or enqueues work.
    service
        .check_ready_wait(fixed(110))
        .await
        .expect("repeat checks");
    assert_eq!(incident_count(pool).await, 2);
    let commands: i64 = sqlx::query_scalar("SELECT count(*) FROM worker_commands")
        .fetch_one(pool)
        .await
        .expect("commands");
    assert_eq!(commands, 0, "checks must never enqueue work");
    for ready_task in [outage_ready, capped_ready] {
        let (status, revision): (String, i64) =
            sqlx::query_as("SELECT status, revision FROM tasks WHERE id = $1")
                .bind(ready_task)
                .fetch_one(pool)
                .await
                .expect("ready task state");
        assert_eq!(status, "ready");
        assert_eq!(revision, 1);
    }

    drop(service);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn worker_allowlist_is_project_specific_and_revoked_or_expired_tokens_are_ineligible() {
    let Some(db) =
        migrated_test_db_or_skip("worker_allowlist_is_project_specific_and_token_state").await
    else {
        return;
    };
    let pool = db.pool();
    let service = SupervisorService::with_config(pool.clone(), config_with_threshold(60));
    let (_account, project_a) = seed_account_project(pool, "ats04-eligibility-a").await;
    let (_account, project_b) = seed_account_project(pool, "ats04-eligibility-b").await;
    let task_a = seed_task(pool, project_a, "Ready in A", "ready", None, 0).await;
    let task_b = seed_task(pool, project_b, "Ready in B", "ready", None, 0).await;
    // Worker is fresh and has capacity, but its bound agent token allowlist only covers project B.
    let worker = seed_worker(pool, "ats04-eligibility-worker", 2, 100, &[project_b]).await;

    service
        .check_ready_wait(fixed(100))
        .await
        .expect("initial eligibility check");
    let view_a = service
        .project_ready_wait(project_a, fixed(100))
        .await
        .expect("project A view");
    assert_eq!(view_a.state, ReadyWaitState::Alert);
    assert_eq!(view_a.cause, Some(WireCause::WorkerUnavailable));
    assert!(view_a.alert);
    let incident_a = view_a.open_incident.expect("worker unavailable incident");
    assert_eq!(incident_a.cause, WireCause::WorkerUnavailable);
    assert_eq!(incident_a.task_ids.len(), 1);
    assert_eq!(incident_a.task_ids[0].to_string(), task_a.to_string());
    let view_b = service
        .project_ready_wait(project_b, fixed(100))
        .await
        .expect("project B view");
    assert_eq!(view_b.state, ReadyWaitState::Waiting);
    assert_eq!(view_b.cause, None);
    assert!(!view_b.alert);
    assert!(view_b.open_incident.is_none());
    assert_eq!(incident_count(pool).await, 1);

    // Extending the bound token allowlist to project A makes the worker eligible there.
    let token: Uuid = sqlx::query_scalar("SELECT id FROM agent_tokens WHERE worker_id = $1")
        .bind(worker)
        .fetch_one(pool)
        .await
        .expect("bound token");
    sqlx::query("INSERT INTO agent_token_projects (token_id, project_id) VALUES ($1, $2)")
        .bind(token)
        .bind(project_a)
        .execute(pool)
        .await
        .expect("allow project A");
    service
        .check_ready_wait(fixed(110))
        .await
        .expect("allowlisted check");
    let view_a_allowed = service
        .project_ready_wait(project_a, fixed(110))
        .await
        .expect("allowed project A view");
    assert_eq!(view_a_allowed.state, ReadyWaitState::Waiting);
    assert_eq!(view_a_allowed.cause, None);
    assert!(!view_a_allowed.alert);
    assert!(view_a_allowed.open_incident.is_none());
    assert_eq!(view_a_allowed.incidents.len(), 1);
    assert_eq!(
        view_a_allowed.incidents[0].resolution,
        Some(ReadyWaitResolution::LegitimateWait)
    );

    // Revoking the bound token removes project eligibility even while the worker heartbeats.
    sqlx::query("UPDATE agent_tokens SET revoked_at = $2 WHERE id = $1")
        .bind(token)
        .bind(fixed(120))
        .execute(pool)
        .await
        .expect("revoke token");
    service
        .check_ready_wait(fixed(125))
        .await
        .expect("revoked token check");
    let view_a_revoked = service
        .project_ready_wait(project_a, fixed(125))
        .await
        .expect("revoked project A view");
    assert_eq!(view_a_revoked.state, ReadyWaitState::Alert);
    assert_eq!(view_a_revoked.cause, Some(WireCause::WorkerUnavailable));
    assert!(view_a_revoked.alert);
    assert!(view_a_revoked.open_incident.is_some());

    // An expired token is likewise ineligible; restoring it clears the incident.
    sqlx::query("UPDATE agent_tokens SET revoked_at = NULL, expires_at = $2 WHERE id = $1")
        .bind(token)
        .bind(fixed(130))
        .execute(pool)
        .await
        .expect("expire token");
    service
        .check_ready_wait(fixed(131))
        .await
        .expect("expired token check");
    let view_a_expired = service
        .project_ready_wait(project_a, fixed(131))
        .await
        .expect("expired project A view");
    assert_eq!(view_a_expired.state, ReadyWaitState::Alert);
    assert_eq!(view_a_expired.cause, Some(WireCause::WorkerUnavailable));
    sqlx::query("UPDATE agent_tokens SET expires_at = NULL WHERE id = $1")
        .bind(token)
        .execute(pool)
        .await
        .expect("unexpire token");
    service
        .check_ready_wait(fixed(140))
        .await
        .expect("restored token check");
    let view_a_restored = service
        .project_ready_wait(project_a, fixed(140))
        .await
        .expect("restored project A view");
    assert_eq!(view_a_restored.state, ReadyWaitState::Waiting);
    assert!(!view_a_restored.alert);
    assert!(view_a_restored.open_incident.is_none());
    assert_eq!(view_a_restored.incidents.len(), 2);

    // Re-evaluating never enqueues work or mutates Ready tasks.
    let commands: i64 = sqlx::query_scalar("SELECT count(*) FROM worker_commands")
        .fetch_one(pool)
        .await
        .expect("commands");
    assert_eq!(commands, 0, "eligibility checks must not enqueue work");
    for task in [task_a, task_b] {
        let (status, revision): (String, i64) =
            sqlx::query_as("SELECT status, revision FROM tasks WHERE id = $1")
                .bind(task)
                .fetch_one(pool)
                .await
                .expect("ready task state");
        assert_eq!(status, "ready");
        assert_eq!(revision, 1);
    }

    drop(service);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn claim_scope_eligibility_requires_worker_claim_scope_and_run_task_capability() {
    let Some(db) = migrated_test_db_or_skip("claim_scope_eligibility_and_capability").await else {
        return;
    };
    let pool = db.pool();
    let (_account, project) = seed_account_project(pool, "ats04-claim-scope").await;
    let task = seed_task(pool, project, "Ready behind claim scope", "ready", None, 0).await;
    // Fresh, bound, allowlisted worker whose token only carries heartbeat scope cannot claim.
    let worker = seed_worker_custom(
        pool,
        "ats04-claim-scope-worker",
        1,
        100,
        &[project],
        &["worker:heartbeat"],
        json!({}),
    )
    .await;
    let service = SupervisorService::with_config(pool.clone(), config_with_threshold(60));

    service
        .check_ready_wait(fixed(100))
        .await
        .expect("missing claim scope check");
    let unscope_view = service
        .project_ready_wait(project, fixed(100))
        .await
        .expect("missing claim scope view");
    assert_eq!(unscope_view.state, ReadyWaitState::Alert);
    assert_eq!(unscope_view.cause, Some(WireCause::WorkerUnavailable));
    assert!(unscope_view.alert);
    assert_eq!(incident_count(pool).await, 1);
    let opened = unscope_view.open_incident.expect("claim scope incident");
    assert_eq!(opened.cause, WireCause::WorkerUnavailable);

    // The `worker:*` wildcard satisfies the claim route's `worker:claim` requirement.
    let token: Uuid = sqlx::query_scalar("SELECT id FROM agent_tokens WHERE worker_id = $1")
        .bind(worker)
        .fetch_one(pool)
        .await
        .expect("bound token");
    sqlx::query("UPDATE agent_tokens SET scopes = ARRAY['worker:*'] WHERE id = $1")
        .bind(token)
        .execute(pool)
        .await
        .expect("grant wildcard scope");
    service
        .check_ready_wait(fixed(110))
        .await
        .expect("wildcard scope check");
    let wildcard_view = service
        .project_ready_wait(project, fixed(110))
        .await
        .expect("wildcard scope view");
    assert_eq!(wildcard_view.state, ReadyWaitState::Waiting);
    assert_eq!(wildcard_view.cause, None);
    assert!(!wildcard_view.alert);
    assert!(wildcard_view.open_incident.is_none());
    assert_eq!(wildcard_view.incidents.len(), 1);
    assert_eq!(
        wildcard_view.incidents[0].resolution,
        Some(ReadyWaitResolution::LegitimateWait)
    );

    // A worker that cannot advertise `run_task` is not eligible for Ready run_task work.
    sqlx::query("UPDATE workers SET capabilities = $2 WHERE id = $1")
        .bind(worker)
        .bind(sqlx::types::Json(
            json!({"command_kinds": ["design.generate"]}),
        ))
        .execute(pool)
        .await
        .expect("restrict capabilities");
    service
        .check_ready_wait(fixed(120))
        .await
        .expect("capability mismatch check");
    let capability_view = service
        .project_ready_wait(project, fixed(120))
        .await
        .expect("capability mismatch view");
    assert_eq!(capability_view.state, ReadyWaitState::Alert);
    assert_eq!(capability_view.cause, Some(WireCause::WorkerUnavailable));
    assert!(capability_view.alert);
    assert_eq!(capability_view.incidents.len(), 2);
    assert_eq!(incident_count(pool).await, 2);

    // Advertising run_task restores eligibility and resolves the incident.
    sqlx::query("UPDATE workers SET capabilities = $2 WHERE id = $1")
        .bind(worker)
        .bind(sqlx::types::Json(json!({"command_kinds": ["run_task"]})))
        .execute(pool)
        .await
        .expect("restore run_task capability");
    service
        .check_ready_wait(fixed(130))
        .await
        .expect("restored capability check");
    let restored_view = service
        .project_ready_wait(project, fixed(130))
        .await
        .expect("restored capability view");
    assert_eq!(restored_view.state, ReadyWaitState::Waiting);
    assert!(!restored_view.alert);
    assert!(restored_view.open_incident.is_none());
    assert_eq!(restored_view.incidents.len(), 2);

    // Eligibility diagnostics never enqueue work or mutate Ready tasks.
    let commands: i64 = sqlx::query_scalar("SELECT count(*) FROM worker_commands")
        .fetch_one(pool)
        .await
        .expect("commands");
    assert_eq!(commands, 0, "eligibility checks must not enqueue work");
    let (status, revision): (String, i64) =
        sqlx::query_as("SELECT status, revision FROM tasks WHERE id = $1")
            .bind(task)
            .fetch_one(pool)
            .await
            .expect("ready task state");
    assert_eq!(status, "ready");
    assert_eq!(revision, 1);

    drop(service);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn review_occupancy_attribution_never_masks_capacity_saturation() {
    let Some(db) = migrated_test_db_or_skip("review_occupancy_attribution").await else {
        return;
    };
    let pool = db.pool();
    let service = SupervisorService::with_config(pool.clone(), config_with_threshold(60));

    // Project 1: project cap saturated by a non-review run while a task merely sits in `review`
    // status without occupying any lane. This must be Capacity, never a legitimate Review wait.
    let (_account, capped_project) = seed_account_project(pool, "ats04-review-occupancy-cap").await;
    sqlx::query(
        "UPDATE projects SET settings = '{\"max_concurrent_runs\": 1}'::jsonb WHERE id = $1",
    )
    .bind(capped_project)
    .execute(pool)
    .await
    .expect("project cap");
    let running_task = seed_task(
        pool,
        capped_project,
        "Running non-review lane",
        "running",
        None,
        0,
    )
    .await;
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status, started_at) \
         VALUES ($1, $2, 1, 'running', $3)",
    )
    .bind(Uuid::now_v7())
    .bind(running_task)
    .bind(fixed(0))
    .execute(pool)
    .await
    .expect("running run");
    let _capped_review = seed_task(
        pool,
        capped_project,
        "Review without run",
        "review",
        None,
        0,
    )
    .await;
    let capped_ready = seed_task(
        pool,
        capped_project,
        "Ready behind capped project",
        "ready",
        None,
        0,
    )
    .await;

    // Project 2: review lane occupies 1 of 2 project lanes while the global worker pool is full
    // because of other projects' claimed commands. Since the project is below its own cap, the
    // wait is global capacity saturation, not a legitimate review gate.
    let (_account, global_project) =
        seed_account_project(pool, "ats04-review-occupancy-global").await;
    let global_review_task =
        seed_task(pool, global_project, "Awaiting approval", "review", None, 0).await;
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status, started_at) \
         VALUES ($1, $2, 1, 'waiting_for_approval', $3)",
    )
    .bind(Uuid::now_v7())
    .bind(global_review_task)
    .bind(fixed(0))
    .execute(pool)
    .await
    .expect("waiting run");
    let global_ready = seed_task(
        pool,
        global_project,
        "Ready while pool busy",
        "ready",
        None,
        0,
    )
    .await;

    let worker = seed_worker(
        pool,
        "ats04-review-occupancy-worker",
        2,
        100,
        &[capped_project, global_project],
    )
    .await;
    for index in 0..2 {
        let busy_task = seed_task(
            pool,
            capped_project,
            &format!("Claimed busy lane {index}"),
            "running",
            None,
            0,
        )
        .await;
        sqlx::query(
            "INSERT INTO worker_commands (id, project_id, task_id, kind, status, \
             idempotency_key, worker_id, lease_id, lease_expires_at, claimed_at, created_at, \
             updated_at) \
             VALUES ($1, $2, $3, 'run_task', 'claimed', $4, $5, $6, $7, $8, $8, $8)",
        )
        .bind(Uuid::now_v7())
        .bind(capped_project)
        .bind(busy_task)
        .bind(format!("ats04-review-occupancy-{index}"))
        .bind(worker)
        .bind(Uuid::now_v7())
        .bind(fixed(1_000))
        .bind(fixed(100))
        .execute(pool)
        .await
        .expect("active worker command");
    }

    service
        .check_ready_wait(fixed(100))
        .await
        .expect("review occupancy check");
    assert_eq!(incident_count(pool).await, 2);

    let capped_view = service
        .project_ready_wait(capped_project, fixed(100))
        .await
        .expect("capped view");
    assert_eq!(capped_view.state, ReadyWaitState::Alert);
    assert_eq!(capped_view.cause, Some(WireCause::Capacity));
    assert!(capped_view.alert);
    assert!(!capped_view.cause_counts.contains_key("review"));
    let capped_incident = capped_view.open_incident.expect("capped capacity incident");
    assert_eq!(capped_incident.cause, WireCause::Capacity);
    assert_eq!(capped_incident.task_ids.len(), 1);
    assert_eq!(
        capped_incident.task_ids[0].to_string(),
        capped_ready.to_string()
    );

    let global_view = service
        .project_ready_wait(global_project, fixed(100))
        .await
        .expect("global view");
    assert_eq!(global_view.state, ReadyWaitState::Alert);
    assert_eq!(global_view.cause, Some(WireCause::Capacity));
    assert!(global_view.alert);
    assert!(!global_view.cause_counts.contains_key("review"));
    let global_incident = global_view.open_incident.expect("global capacity incident");
    assert_eq!(global_incident.cause, WireCause::Capacity);
    assert_eq!(global_incident.task_ids.len(), 1);
    assert_eq!(
        global_incident.task_ids[0].to_string(),
        global_ready.to_string()
    );

    // The regression setup's two claimed commands are the only commands; no work was enqueued.
    let commands: i64 = sqlx::query_scalar("SELECT count(*) FROM worker_commands")
        .fetch_one(pool)
        .await
        .expect("commands");
    assert_eq!(commands, 2, "checks must not enqueue extra work");
    for ready_task in [capped_ready, global_ready] {
        let (status, revision): (String, i64) =
            sqlx::query_as("SELECT status, revision FROM tasks WHERE id = $1")
                .bind(ready_task)
                .fetch_one(pool)
                .await
                .expect("ready task state");
        assert_eq!(status, "ready");
        assert_eq!(revision, 1);
    }

    drop(service);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn diagnostics_get_is_read_only_and_never_reconciles_incidents() {
    let Some(db) = migrated_test_db_or_skip("diagnostics_get_is_read_only").await else {
        return;
    };
    let now = fixed(400);
    let app = TestApp::new(&db, now);
    app.set_now(now);
    let owner = seed_account(&app.pool, "ats04-get-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "ats04-get-readonly", "GET Readonly", owner).await;
    let task = seed_task(&app.pool, project, "Ready for GET", "ready", None, 0).await;
    let owner_session = login(&app, "ats04-get-owner@example.test").await;
    let path = format!("/api/v1/projects/{project}/supervisor/ready-wait");

    // First GET evaluates live diagnostics but must not open an incident, event or audit row.
    let first = send(&app, Method::GET, &path, owner_session.read_headers(), None).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    assert_eq!(first.body["state"], "alert");
    assert_eq!(first.body["cause"], "worker_unavailable");
    assert!(first.body.get("open_incident").is_none());
    assert_eq!(first.body["incidents"], json!([]));
    assert_eq!(incident_count(&app.pool).await, 0);
    let events_after_get: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'supervisor.ready_incident_opened'",
    )
    .fetch_one(&app.pool)
    .await
    .expect("events");
    assert_eq!(events_after_get, 0);
    let audits_after_get: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'supervisor.ready_incident_opened'",
    )
    .fetch_one(&app.pool)
    .await
    .expect("audits");
    assert_eq!(audits_after_get, 0);

    // The supervisor check opens exactly one incident at the controlled clock time.
    let service = SupervisorService::new(app.pool.clone());
    service
        .check_ready_wait(now)
        .await
        .expect("open incident check");
    assert_eq!(incident_count(&app.pool).await, 1);
    let (incident_id, opened_last_observed, opened_updated_at): (
        Uuid,
        OffsetDateTime,
        OffsetDateTime,
    ) = sqlx::query_as(
        "SELECT id, last_observed_at, updated_at FROM supervisor_ready_incidents \
         WHERE project_id = $1 AND status = 'open'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("open incident row");
    assert_eq!(opened_last_observed, fixed(400));
    assert_eq!(opened_updated_at, fixed(400));

    let after_check = send(&app, Method::GET, &path, owner_session.read_headers(), None).await;
    assert_eq!(after_check.status, StatusCode::OK, "{}", after_check.text);
    let baseline_incident = after_check.body["open_incident"].clone();
    assert_eq!(baseline_incident["id"], incident_id.to_string());
    assert_eq!(baseline_incident["status"], "open");

    // A later GET at a later clock time must stay read-only: evaluated_at advances, but the
    // persisted incident row (last_observed_at/updated_at), events, audits and Ready task do not.
    app.set_now(fixed(500));
    let later = send(&app, Method::GET, &path, owner_session.read_headers(), None).await;
    assert_eq!(later.status, StatusCode::OK, "{}", later.text);
    assert_ne!(later.body["evaluated_at"], after_check.body["evaluated_at"]);
    assert_eq!(later.body["open_incident"], baseline_incident);
    let (last_observed_at, updated_at): (OffsetDateTime, OffsetDateTime) = sqlx::query_as(
        "SELECT last_observed_at, updated_at FROM supervisor_ready_incidents WHERE id = $1",
    )
    .bind(incident_id)
    .fetch_one(&app.pool)
    .await
    .expect("incident row after GET");
    assert_eq!(last_observed_at, fixed(400));
    assert_eq!(updated_at, fixed(400));
    assert_eq!(incident_count(&app.pool).await, 1);
    let events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'supervisor.ready_incident_opened'",
    )
    .fetch_one(&app.pool)
    .await
    .expect("events");
    assert_eq!(events, 1);
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'supervisor.ready_incident_opened'",
    )
    .fetch_one(&app.pool)
    .await
    .expect("audits");
    assert_eq!(audits, 1);
    let commands: i64 = sqlx::query_scalar("SELECT count(*) FROM worker_commands")
        .fetch_one(&app.pool)
        .await
        .expect("commands");
    assert_eq!(commands, 0);
    let (status, revision): (String, i64) =
        sqlx::query_as("SELECT status, revision FROM tasks WHERE id = $1")
            .bind(task)
            .fetch_one(&app.pool)
            .await
            .expect("ready task state");
    assert_eq!(status, "ready");
    assert_eq!(revision, 1);

    drop(service);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn brief_dependencies_are_scoped_to_originating_brief_and_revision() {
    let Some(db) = migrated_test_db_or_skip("brief_dependencies_are_scoped").await else {
        return;
    };
    let pool = db.pool();
    let service = SupervisorService::with_config(pool.clone(), config_with_threshold(60));

    // Same project: two unrelated briefs reuse node id "shared-1". Brief A's dependency is done,
    // while Brief B still has an open task for the same node id; Brief A's Ready task must not
    // inherit Brief B's open node as its dependency.
    let (_account, project) = seed_account_project(pool, "ats04-brief-scope").await;
    let brief_a = seed_brief(pool, project, "Brief A").await;
    let brief_b = seed_brief(pool, project, "Brief B").await;
    let done_dep = seed_task(pool, project, "Brief A dep", "done", None, 0).await;
    let ready_a = seed_task_with_description(
        pool,
        project,
        "Brief A consumer",
        "ready",
        "Consumes shared work.\n\nDependencies:\n- Shared dep (shared-1)\n",
        0,
    )
    .await;
    let open_dep_b = seed_task(pool, project, "Brief B dep", "backlog", None, 0).await;
    seed_brief_link(pool, brief_a, project, 1, "shared-1", done_dep).await;
    seed_brief_link(pool, brief_a, project, 1, "consumer", ready_a).await;
    seed_brief_link(pool, brief_b, project, 1, "shared-1", open_dep_b).await;

    // Same brief, different revision: revision 1 still has an open "dep-node" task, but the Ready
    // consumer comes from revision 2 which no longer links that dependency.
    let (_account, revision_project) = seed_account_project(pool, "ats04-brief-revision").await;
    let brief_c = seed_brief(pool, revision_project, "Brief C").await;
    let old_rev_dep = seed_task(pool, revision_project, "Rev 1 dep", "backlog", None, 0).await;
    let ready_rev2 = seed_task_with_description(
        pool,
        revision_project,
        "Rev 2 consumer",
        "ready",
        "Dependencies:\n- Old rev dep (dep-node)\n",
        0,
    )
    .await;
    seed_brief_link(pool, brief_c, revision_project, 1, "dep-node", old_rev_dep).await;
    seed_brief_link(pool, brief_c, revision_project, 2, "consumer", ready_rev2).await;

    // Positive control: same brief and same revision with an open linked dependency stays a
    // legitimate Dependencies wait.
    let (_account, control_project) = seed_account_project(pool, "ats04-brief-control").await;
    let brief_d = seed_brief(pool, control_project, "Brief D").await;
    let open_control_dep =
        seed_task(pool, control_project, "Control dep", "backlog", None, 0).await;
    let ready_control = seed_task_with_description(
        pool,
        control_project,
        "Control consumer",
        "ready",
        "Dependencies:\n- Control dep (dep-node)\n",
        0,
    )
    .await;
    seed_brief_link(
        pool,
        brief_d,
        control_project,
        1,
        "dep-node",
        open_control_dep,
    )
    .await;
    seed_brief_link(pool, brief_d, control_project, 1, "consumer", ready_control).await;

    seed_worker(
        pool,
        "ats04-brief-scope-worker",
        3,
        100,
        &[project, revision_project, control_project],
    )
    .await;
    let now = fixed(100);
    service.check_ready_wait(now).await.expect("check all");

    let unrelated_view = service
        .project_ready_wait(project, now)
        .await
        .expect("unrelated brief view");
    assert_eq!(unrelated_view.state, ReadyWaitState::Waiting);
    assert_ne!(
        unrelated_view.cause,
        Some(WireCause::Dependencies),
        "an unrelated brief sharing a node id must not satisfy Brief A's dependency"
    );
    assert_eq!(unrelated_view.cause, None);
    assert!(!unrelated_view.alert);
    assert_eq!(unrelated_view.long_waiting_count, 1);

    let revision_view = service
        .project_ready_wait(revision_project, now)
        .await
        .expect("other revision view");
    assert_eq!(revision_view.state, ReadyWaitState::Waiting);
    assert_ne!(
        revision_view.cause,
        Some(WireCause::Dependencies),
        "a dangling link from another brief revision must not satisfy revision 2's dependency"
    );
    assert_eq!(revision_view.cause, None);
    assert!(!revision_view.alert);

    let control_view = service
        .project_ready_wait(control_project, now)
        .await
        .expect("positive control view");
    assert_eq!(control_view.state, ReadyWaitState::Waiting);
    assert_eq!(control_view.cause, Some(WireCause::Dependencies));
    assert!(!control_view.alert);
    assert!(control_view.recommendation.contains("dependency"));

    assert_eq!(incident_count(pool).await, 0);
    let commands: i64 = sqlx::query_scalar("SELECT count(*) FROM worker_commands")
        .fetch_one(pool)
        .await
        .expect("commands");
    assert_eq!(
        commands, 0,
        "dependency classification must not enqueue work"
    );

    drop(service);
    db.cleanup().await.expect("cleanup");
}

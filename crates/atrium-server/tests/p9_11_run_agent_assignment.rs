//! P9-11 follow-up: deterministic run-to-agent assignment, temporary agent claim gating,
//! legacy capacity accounting and starting->running status transitions (real Postgres + HTTP).

#![allow(clippy::too_many_lines, clippy::similar_names)]

mod p7_03_support;
mod support;

use atrium_core::TaskKind;
use atrium_server::queue::{
    AppendWorkerEventsRequest, ClaimContext, CommandKind, CreateTaskInput, QueueActor,
    QueueService, QueueTaskRequest, WorkerEventInput,
};
use atrium_server::supervisor::{PlanDecision, SupervisorService};
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use p7_03_support::{TestApp, dt, login, seed_account, seed_project, send, send_json};
use support::db::migrated_test_db_or_skip;

async fn insert_worker(pool: &PgPool, key: &str, now: OffsetDateTime) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO workers (id, worker_key, name, status, capacity_slots, last_heartbeat_at) \
         VALUES ($1, $2, 'P911 Assignment Worker', 'idle', 4, $3)",
    )
    .bind(id)
    .bind(key)
    .bind(now)
    .execute(pool)
    .await
    .expect("insert worker");
    id
}

async fn insert_agent(
    pool: &PgPool,
    project: Uuid,
    name: &str,
    role_key: &str,
    created_at: OffsetDateTime,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO agent_instances (id, project_id, role_key, name, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'active', $5, $5)",
    )
    .bind(id)
    .bind(project)
    .bind(role_key)
    .bind(name)
    .bind(created_at)
    .execute(pool)
    .await
    .expect("insert agent");
    id
}

async fn clear_default_agents(pool: &PgPool, project: Uuid) {
    support::db::clear_bootstrap_roster(pool, project).await;
}

async fn queue_task(
    service: &QueueService,
    project: Uuid,
    owner: Uuid,
    title: &str,
    role_key: Option<&str>,
    now: OffsetDateTime,
) -> Uuid {
    let task = service
        .create_task(&CreateTaskInput {
            project_id: project,
            parent_id: None,
            team_id: None,
            required_capabilities: Vec::new(),
            title: title.to_owned(),
            description: Some("P9-11 agent assignment task".to_owned()),
            kind: TaskKind::Implementation,
            priority: 1,
            role_key: role_key.map(str::to_owned),
            acceptance_criteria: Some("Tests pass".to_owned()),
            retry_guidance: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("create task");
    service
        .queue_task(&QueueTaskRequest {
            task_id: task.id,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("queue task");
    task.id
}

fn claim_ctx(worker: Uuid, project: Uuid, now: OffsetDateTime) -> ClaimContext {
    ClaimContext {
        worker_id: worker,
        allowed_project_ids: vec![project],
        supported_kinds: vec![CommandKind::RunTask],
        available_slots: 1,
        now,
    }
}

async fn insert_ready_task(
    pool: &PgPool,
    project: Uuid,
    title: &str,
    role_key: Option<&str>,
    priority: i32,
    now: OffsetDateTime,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, status, priority, role_key, created_at, updated_at) \
         VALUES ($1, $2, $3, 'ready', $4, $5, $6, $6)",
    )
    .bind(id)
    .bind(project)
    .bind(title)
    .bind(priority)
    .bind(role_key)
    .bind(now)
    .execute(pool)
    .await
    .expect("insert ready task");
    id
}

async fn insert_legacy_active_run(
    pool: &PgPool,
    project: Uuid,
    title: &str,
    role_key: Option<&str>,
    now: OffsetDateTime,
) -> Uuid {
    let task_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, status, role_key, priority, created_at, updated_at) \
         VALUES ($1, $2, $3, 'running', $4, 0, $5, $5)",
    )
    .bind(task_id)
    .bind(project)
    .bind(title)
    .bind(role_key)
    .bind(now)
    .execute(pool)
    .await
    .expect("insert legacy task");
    let run_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status, started_at, created_at, updated_at) \
         VALUES ($1, $2, 1, 'running', $3, $3, $3)",
    )
    .bind(run_id)
    .bind(task_id)
    .bind(now)
    .execute(pool)
    .await
    .expect("insert legacy run");
    run_id
}

#[tokio::test]
async fn deterministic_assignment_serialization_status_transition_and_roster_api() {
    let Some(db) = migrated_test_db_or_skip("p911_assignment_deterministic").await else {
        return;
    };
    let now = dt("2026-12-18T10:00:00.000Z");
    let app = TestApp::new(&db, now);
    sqlx::raw_sql(include_str!("../migrations/0037_run_agent_assignment.sql"))
        .execute(&app.pool)
        .await
        .expect("reapply 0037 migration idempotently");
    let owner = seed_account(&app.pool, "p911a-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p911a-assign", "P911 Assignment", owner).await;
    let session = login(&app, "p911a-owner@example.test").await;
    clear_default_agents(&app.pool, project).await;
    let agent_first = insert_agent(
        &app.pool,
        project,
        "Programmer One",
        "programmer",
        now - time::Duration::seconds(20),
    )
    .await;
    let agent_second = insert_agent(
        &app.pool,
        project,
        "Programmer Two",
        "programmer",
        now - time::Duration::seconds(10),
    )
    .await;
    sqlx::query("UPDATE agent_instances SET model = 'provider/run-model' WHERE id = $1")
        .bind(agent_first)
        .execute(&app.pool)
        .await
        .unwrap();
    let service = QueueService::new(app.pool.clone());
    let task_one = queue_task(
        &service,
        project,
        owner,
        "Programmer task one",
        Some("programmer"),
        now,
    )
    .await;
    let task_two = queue_task(
        &service,
        project,
        owner,
        "Programmer task two",
        Some("programmer"),
        now,
    )
    .await;
    let task_three = queue_task(
        &service,
        project,
        owner,
        "Programmer task three",
        Some("programmer"),
        now,
    )
    .await;

    let worker_one = insert_worker(&app.pool, "p911a-worker-1", now).await;
    let worker_two = insert_worker(&app.pool, "p911a-worker-2", now).await;
    let worker_three = insert_worker(&app.pool, "p911a-worker-3", now).await;

    // Deterministic first assignment: oldest programmer agent, run persisted with agent_id.
    let claim_one = service
        .claim_next(&claim_ctx(
            worker_one,
            project,
            now + time::Duration::seconds(1),
        ))
        .await
        .expect("claim one")
        .expect("first programmer task claimable");
    assert_eq!(claim_one.command.task_id, Some(task_one));
    let run_one = claim_one.run.as_ref().expect("run one");
    assert_eq!(run_one.status.as_str(), "starting");
    assert_eq!(run_one.agent_id, Some(agent_first));
    assert_eq!(run_one.temporary_agent_id, None);

    // run.created event exposes the persisted assignment.
    let created_payload: Value = sqlx::query_scalar(
        "SELECT payload FROM events WHERE type = 'run.created' AND run_id = $1 \
         ORDER BY seq DESC LIMIT 1",
    )
    .bind(run_one.id)
    .fetch_one(&app.pool)
    .await
    .expect("run.created payload");
    assert_eq!(created_payload["agent_id"], agent_first.to_string());

    // API run views (task runs endpoint and run detail) expose agent_id.
    let task_runs = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_one}/runs"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(task_runs.status, StatusCode::OK, "{}", task_runs.text);
    assert_eq!(
        task_runs.body["items"][0]["agent_id"],
        agent_first.to_string()
    );
    let detail = send(
        &app,
        Method::GET,
        &format!("/api/v1/runs/{}", run_one.id),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
    assert_eq!(detail.body["run"]["agent_id"], agent_first.to_string());
    assert_eq!(detail.body["run"]["status"], "starting");

    // Second programmer task parallelizes onto the second agent; third is gated by role capacity.
    let claim_two = service
        .claim_next(&claim_ctx(
            worker_two,
            project,
            now + time::Duration::seconds(2),
        ))
        .await
        .expect("claim two")
        .expect("second programmer task claimable");
    assert_eq!(claim_two.command.task_id, Some(task_two));
    let run_two = claim_two.run.as_ref().expect("run two");
    assert_eq!(run_two.agent_id, Some(agent_second));
    let blocked = service
        .claim_next(&claim_ctx(
            worker_three,
            project,
            now + time::Duration::seconds(3),
        ))
        .await
        .expect("claim three query");
    assert!(
        blocked.is_none(),
        "third same-role run must wait for an available agent"
    );

    // Worker `run.started` event transitions starting -> running before completion.
    let ack = service
        .append_worker_events(&AppendWorkerEventsRequest {
            command_id: claim_one.command.id,
            worker_id: worker_one,
            lease_id: claim_one.lease_id,
            lease_token: claim_one.lease_token.clone(),
            events: vec![WorkerEventInput {
                worker_seq: 1,
                event_type: "run.started".to_owned(),
                occurred_at: now + time::Duration::seconds(1),
                payload: json!({"phase": "starting"}),
            }],
            now: now + time::Duration::seconds(2),
        })
        .await
        .expect("append run.started");
    assert_eq!(ack.appended, 1);
    let run_status: String = sqlx::query_scalar("SELECT status FROM runs WHERE id = $1")
        .bind(run_one.id)
        .fetch_one(&app.pool)
        .await
        .expect("run status");
    assert_eq!(run_status, "running");
    let status_event: Value = sqlx::query_scalar(
        "SELECT payload FROM events WHERE type = 'run.status_changed' AND run_id = $1 \
         ORDER BY seq DESC LIMIT 1",
    )
    .bind(run_one.id)
    .fetch_one(&app.pool)
    .await
    .expect("run.status_changed payload");
    assert_eq!(status_event["from_status"], "starting");
    assert_eq!(status_event["to_status"], "running");
    let status_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'run.status_changed' AND target_id = $1",
    )
    .bind(run_one.id)
    .fetch_one(&app.pool)
    .await
    .expect("status audit");
    assert_eq!(status_audit, 1);
    let detail_after = send(
        &app,
        Method::GET,
        &format!("/api/v1/runs/{}", run_one.id),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail_after.body["run"]["status"], "running");

    // Roster API exposes the persisted active run only on the assigned agent.
    sqlx::query("UPDATE agent_instances SET model = 'provider/next-model' WHERE id = $1")
        .bind(agent_first)
        .execute(&app.pool)
        .await
        .unwrap();
    let roster = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/agents"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(roster.status, StatusCode::OK, "{}", roster.text);
    let agents = roster.body["items"].as_array().expect("agents list");
    let first_view = agents
        .iter()
        .find(|agent| agent["id"] == agent_first.to_string())
        .expect("first agent");
    let second_view = agents
        .iter()
        .find(|agent| agent["id"] == agent_second.to_string())
        .expect("second agent");
    assert_eq!(first_view["active_run_id"], run_one.id.to_string());
    assert_eq!(first_view["active_model"], "provider/run-model");
    assert_eq!(first_view["effective_model"], "provider/next-model");
    assert_eq!(run_one.agent_model_source.as_deref(), Some("agent"));
    assert_eq!(
        run_two.agent_model_source.as_deref(),
        Some("global_default")
    );
    assert_eq!(second_view["active_model"], "deepseek/deepseek-flash");
    assert_eq!(second_view["active_model"], json!(run_two.agent_model));
    assert_eq!(first_view["active_task_id"], task_one.to_string());
    assert_eq!(first_view["active_run_status"], "running");
    assert_eq!(second_view["active_run_id"], run_two.id.to_string());
    assert_eq!(second_view["active_task_id"], task_two.to_string());
    assert_eq!(second_view["active_run_status"], "starting");

    // Completing the second run frees its agent; the third task claims deterministically onto it.
    sqlx::query("UPDATE runs SET status = 'succeeded', finished_at = $2 WHERE id = $1")
        .bind(run_two.id)
        .bind(now + time::Duration::seconds(4))
        .execute(&app.pool)
        .await
        .expect("finish run two");
    let claim_three = service
        .claim_next(&claim_ctx(
            worker_three,
            project,
            now + time::Duration::seconds(5),
        ))
        .await
        .expect("claim after completion")
        .expect("third task claimable after agent freed");
    assert_eq!(claim_three.command.task_id, Some(task_three));
    assert_eq!(
        claim_three.run.as_ref().and_then(|run| run.agent_id),
        Some(agent_second),
        "freed deterministic agent is reassigned"
    );

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn temporary_boost_agents_are_claim_assigned_gated_and_visible() {
    let Some(db) = migrated_test_db_or_skip("p911_assignment_temporary").await else {
        return;
    };
    let now = dt("2026-12-18T10:05:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "p911t-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p911t-boost", "P911 Temp Assignment", owner).await;
    let session = login(&app, "p911t-owner@example.test").await;
    clear_default_agents(&app.pool, project).await;
    let permanent = insert_agent(
        &app.pool,
        project,
        "Permanent Programmer",
        "programmer",
        now - time::Duration::seconds(30),
    )
    .await;
    let worker = insert_worker(&app.pool, "p911t-worker", now).await;

    // Start a Duration programmer boost: one temporary agent joins the role pool.
    let boost = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/temporary-agent-boosts"),
        session.mutation_headers(),
        Some(&json!({
            "mode": "duration",
            "duration_minutes": 30,
            "roles": [{ "role_key": "programmer", "agents": 1 }]
        })),
    )
    .await;
    assert_eq!(boost.status, StatusCode::OK, "{}", boost.text);
    assert_eq!(boost.body["boost"]["status"], "active");
    let temporary_agent_id = boost.body["boost"]["agents"][0]["id"]
        .as_str()
        .expect("temporary agent id")
        .to_owned();

    let service = QueueService::new(app.pool.clone());
    let task_one = queue_task(
        &service,
        project,
        owner,
        "Temporary boost task one",
        Some("programmer"),
        now,
    )
    .await;
    let task_two = queue_task(
        &service,
        project,
        owner,
        "Temporary boost task two",
        Some("programmer"),
        now,
    )
    .await;
    let task_three = queue_task(
        &service,
        project,
        owner,
        "Temporary boost task three",
        Some("programmer"),
        now,
    )
    .await;

    // Permanent agent is preferred first, temporary boost agent takes the second lane.
    let claim_one = service
        .claim_next(&claim_ctx(
            worker,
            project,
            now + time::Duration::seconds(1),
        ))
        .await
        .expect("claim one")
        .expect("permanent lane claimable");
    assert_eq!(claim_one.command.task_id, Some(task_one));
    let run_one = claim_one.run.as_ref().expect("run one");
    assert_eq!(run_one.agent_id, Some(permanent));
    assert_eq!(run_one.temporary_agent_id, None);

    let claim_two = service
        .claim_next(&claim_ctx(
            worker,
            project,
            now + time::Duration::seconds(2),
        ))
        .await
        .expect("claim two")
        .expect("temporary lane claimable");
    assert_eq!(claim_two.command.task_id, Some(task_two));
    let run_two = claim_two.run.as_ref().expect("run two");
    assert_eq!(run_two.agent_id, None);
    assert_eq!(
        run_two.temporary_agent_id,
        Some(Uuid::parse_str(&temporary_agent_id).unwrap())
    );

    // Third task cannot claim: permanent + temporary capacity is exhausted.
    assert!(
        service
            .claim_next(&claim_ctx(
                worker,
                project,
                now + time::Duration::seconds(3)
            ))
            .await
            .expect("claim three")
            .is_none()
    );

    // Run API exposes temporary_agent_id and the boost list shows the temp agent busy.
    let run_detail = send(
        &app,
        Method::GET,
        &format!("/api/v1/runs/{}", run_two.id),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(run_detail.status, StatusCode::OK, "{}", run_detail.text);
    assert_eq!(
        run_detail.body["run"]["temporary_agent_id"],
        temporary_agent_id
    );
    assert!(run_detail.body["run"].get("agent_id").is_none());
    let list = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/temporary-agent-boosts"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    let temp_view = list.body["boosts"][0]["agents"]
        .as_array()
        .expect("temp agents")
        .iter()
        .find(|agent| agent["id"] == temporary_agent_id)
        .expect("temp agent view");
    assert_eq!(temp_view["active_run_id"], run_two.id.to_string());
    assert_eq!(temp_view["active_task_id"], task_two.to_string());

    // Metrics count temporary agents as extra active role capacity.
    let metrics = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/metrics?role_key=programmer"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(metrics.status, StatusCode::OK, "{}", metrics.text);
    let role = &metrics.body["role_metrics"][0];
    assert_eq!(role["capacity"]["active_agents"], 2);
    assert_eq!(role["capacity"]["active_runs"], 2);

    // Stop-all releases the temporary agent; once both active runs finish only the permanent lane
    // remains and the next task is assigned to the permanent agent again.
    let stopped = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/temporary-agent-boosts/stop-all"),
        session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(stopped.status, StatusCode::OK, "{}", stopped.text);
    sqlx::query(
        "UPDATE runs SET status = 'succeeded', finished_at = $1 \
         WHERE id = ANY($2)",
    )
    .bind(now + time::Duration::seconds(5))
    .bind(vec![run_one.id, run_two.id])
    .execute(&app.pool)
    .await
    .expect("finish active runs");
    let claim_three = service
        .claim_next(&claim_ctx(
            worker,
            project,
            now + time::Duration::seconds(6),
        ))
        .await
        .expect("claim after stop-all")
        .expect("third task claimable on permanent lane");
    assert_eq!(claim_three.command.task_id, Some(task_three));
    assert_eq!(
        claim_three.run.as_ref().and_then(|run| run.agent_id),
        Some(permanent)
    );
    assert_eq!(
        claim_three
            .run
            .as_ref()
            .and_then(|run| run.temporary_agent_id),
        None
    );

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn legacy_unassigned_runs_consume_capacity_and_zero_agent_projects_fallback() {
    let Some(db) = migrated_test_db_or_skip("p911_assignment_legacy").await else {
        return;
    };
    let now = dt("2026-12-18T10:10:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "p911l-owner@example.test", "owner").await;
    let service = QueueService::new(app.pool.clone());

    // Project 1: role capacity is consumed by a legacy unassigned programmer run.
    let project = seed_project(&app.pool, "p911l-role", "P911 Legacy Role", owner).await;
    clear_default_agents(&app.pool, project).await;
    let programmer = insert_agent(
        &app.pool,
        project,
        "Legacy Programmer",
        "programmer",
        now - time::Duration::seconds(10),
    )
    .await;
    let worker = insert_worker(&app.pool, "p911l-worker", now).await;
    let legacy_run = insert_legacy_active_run(
        &app.pool,
        project,
        "Legacy running programmer task",
        Some("programmer"),
        now,
    )
    .await;
    let queued = queue_task(
        &service,
        project,
        owner,
        "Blocked by legacy run",
        Some("programmer"),
        now,
    )
    .await;
    assert!(
        service
            .claim_next(&claim_ctx(
                worker,
                project,
                now + time::Duration::seconds(1)
            ))
            .await
            .expect("claim blocked by legacy run")
            .is_none(),
        "legacy active run must consume role capacity"
    );

    // Finishing the legacy run frees the role slot; the new run gets the matching agent.
    sqlx::query("UPDATE runs SET status = 'succeeded', finished_at = $2 WHERE id = $1")
        .bind(legacy_run)
        .bind(now + time::Duration::seconds(2))
        .execute(&app.pool)
        .await
        .expect("finish legacy run");
    let claimed = service
        .claim_next(&claim_ctx(
            worker,
            project,
            now + time::Duration::seconds(2),
        ))
        .await
        .expect("claim after legacy run")
        .expect("task claimable after legacy run finishes");
    assert_eq!(claimed.command.task_id, Some(queued));
    assert_eq!(
        claimed.run.as_ref().and_then(|run| run.agent_id),
        Some(programmer)
    );

    // Zero active agents in the project fall back to legacy unassigned claims.
    clear_default_agents(&app.pool, project).await;
    let fallback_task = queue_task(
        &service,
        project,
        owner,
        "Zero-agent fallback task",
        Some("programmer"),
        now,
    )
    .await;
    let worker_two = insert_worker(&app.pool, "p911l-worker-2", now).await;
    let fallback = service
        .claim_next(&claim_ctx(
            worker_two,
            project,
            now + time::Duration::seconds(3),
        ))
        .await
        .expect("zero-agent fallback claim")
        .expect("zero-agent project stays claimable");
    assert_eq!(fallback.command.task_id, Some(fallback_task));
    let fallback_run = fallback.run.as_ref().expect("fallback run");
    assert_eq!(fallback_run.agent_id, None);
    assert_eq!(fallback_run.temporary_agent_id, None);

    // Project 2: legacy unassigned runs of other roles consume project-wide total availability.
    let project_two = seed_project(&app.pool, "p911l-total", "P911 Legacy Total", owner).await;
    clear_default_agents(&app.pool, project_two).await;
    let programmer_two = insert_agent(
        &app.pool,
        project_two,
        "Total Programmer",
        "programmer",
        now - time::Duration::seconds(10),
    )
    .await;
    let _qa = insert_agent(
        &app.pool,
        project_two,
        "Total QA",
        "qa",
        now - time::Duration::seconds(9),
    )
    .await;
    let qa_legacy_one =
        insert_legacy_active_run(&app.pool, project_two, "Legacy QA one", Some("qa"), now).await;
    let _qa_legacy_two =
        insert_legacy_active_run(&app.pool, project_two, "Legacy QA two", Some("qa"), now).await;
    let total_task = queue_task(
        &service,
        project_two,
        owner,
        "Blocked by project total legacy runs",
        Some("programmer"),
        now,
    )
    .await;
    let worker_three = insert_worker(&app.pool, "p911l-worker-3", now).await;
    assert!(
        service
            .claim_next(&claim_ctx(
                worker_three,
                project_two,
                now + time::Duration::seconds(4)
            ))
            .await
            .expect("claim blocked by total legacy runs")
            .is_none(),
        "legacy unassigned runs must consume project-wide total availability"
    );
    sqlx::query("UPDATE runs SET status = 'succeeded', finished_at = $2 WHERE id = $1")
        .bind(qa_legacy_one)
        .bind(now + time::Duration::seconds(5))
        .execute(&app.pool)
        .await
        .expect("finish one legacy run");
    let total_claim = service
        .claim_next(&claim_ctx(
            worker_three,
            project_two,
            now + time::Duration::seconds(5),
        ))
        .await
        .expect("claim after total headroom")
        .expect("task claimable after legacy total frees");
    assert_eq!(total_claim.command.task_id, Some(total_task));
    assert_eq!(
        total_claim.run.as_ref().and_then(|run| run.agent_id),
        Some(programmer_two)
    );

    // Roleless tasks keep legacy unassigned claims and remain visible with no assignment.
    let roleless_task = queue_task(
        &service,
        project_two,
        owner,
        "Roleless legacy task",
        None,
        now,
    )
    .await;
    // Newly created tasks are routed by default. Only migrated rows can still lack a role.
    sqlx::query("UPDATE tasks SET role_key = NULL WHERE id = $1")
        .bind(roleless_task)
        .execute(&app.pool)
        .await
        .expect("prepare a legacy roleless task");
    let worker_four = insert_worker(&app.pool, "p911l-worker-4", now).await;
    let roleless = service
        .claim_next(&claim_ctx(
            worker_four,
            project_two,
            now + time::Duration::seconds(6),
        ))
        .await
        .expect("roleless claim")
        .expect("roleless task claimable");
    assert_eq!(roleless.command.task_id, Some(roleless_task));
    let roleless_run = roleless.run.as_ref().expect("roleless run");
    assert_eq!(roleless_run.agent_id, None);
    assert_eq!(roleless_run.temporary_agent_id, None);

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn supervisor_plans_role_temp_and_total_agent_capacity_without_overcommit() {
    let Some(db) = migrated_test_db_or_skip("p911_supervisor_agent_capacity").await else {
        return;
    };
    let now = dt("2026-12-18T12:00:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "p911s-owner@example.test", "owner").await;
    let project = seed_project(
        &app.pool,
        "p911s-capacity",
        "P911 Supervisor Capacity",
        owner,
    )
    .await;
    let session = login(&app, "p911s-owner@example.test").await;
    clear_default_agents(&app.pool, project).await;
    let _programmer = insert_agent(
        &app.pool,
        project,
        "Planner Programmer",
        "programmer",
        now - time::Duration::seconds(20),
    )
    .await;
    let _qa = insert_agent(
        &app.pool,
        project,
        "Planner QA",
        "qa",
        now - time::Duration::seconds(19),
    )
    .await;
    let supervisor_worker = insert_worker(&app.pool, "p911s-worker", now).await;
    sqlx::query("UPDATE workers SET capacity_slots = 16 WHERE id = $1")
        .bind(supervisor_worker)
        .execute(&app.pool)
        .await
        .expect("raise supervisor pool capacity");

    // One legacy unassigned programmer run consumes the only programmer lane.
    let _legacy = insert_legacy_active_run(
        &app.pool,
        project,
        "Legacy programmer run",
        Some("programmer"),
        now,
    )
    .await;
    let programmer_one = insert_ready_task(
        &app.pool,
        project,
        "Programmer ready one",
        Some("programmer"),
        5,
        now,
    )
    .await;
    let qa_ready = insert_ready_task(&app.pool, project, "QA ready", Some("qa"), 4, now).await;
    let programmer_two = insert_ready_task(
        &app.pool,
        project,
        "Programmer ready two",
        Some("programmer"),
        3,
        now,
    )
    .await;

    let supervisor = SupervisorService::new(app.pool.clone());
    let first = supervisor
        .tick(now + time::Duration::seconds(1))
        .await
        .expect("tick one");
    let first_plan = first.plan.expect("first plan");
    let entry = |task_id: Uuid| {
        first_plan
            .entries
            .iter()
            .find(|entry| entry.task_id == task_id)
            .expect("plan entry")
    };
    assert_eq!(entry(qa_ready).decision, PlanDecision::Scheduled);
    assert_eq!(entry(qa_ready).reason, "new_enqueue");
    assert_eq!(entry(programmer_one).decision, PlanDecision::NoCapacity);
    assert_eq!(entry(programmer_one).reason, "agent_capacity_exhausted");
    assert_eq!(entry(programmer_two).decision, PlanDecision::NoCapacity);
    assert_eq!(entry(programmer_two).reason, "agent_capacity_exhausted");
    assert_eq!(first.enqueued_command_ids.len(), 1);
    let queued_task_ids = |project: Uuid| {
        let pool = app.pool.clone();
        async move {
            sqlx::query_scalar::<_, Uuid>(
                "SELECT task_id FROM worker_commands \
                 WHERE project_id = $1 AND kind = 'run_task' AND status = 'queued' \
                 ORDER BY task_id",
            )
            .bind(project)
            .fetch_all(&pool)
            .await
            .expect("queued task ids")
        }
    };
    assert_eq!(queued_task_ids(project).await, vec![qa_ready]);

    // A temporary programmer boost adds one role lane; the next tick schedules exactly one more
    // programmer task (legacy run + existing QA command already consume total capacity).
    let boost = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/temporary-agent-boosts"),
        session.mutation_headers(),
        Some(&json!({
            "mode": "duration",
            "duration_minutes": 30,
            "roles": [{ "role_key": "programmer", "agents": 1 }]
        })),
    )
    .await;
    assert_eq!(boost.status, StatusCode::OK, "{}", boost.text);
    let second = supervisor
        .tick(now + time::Duration::seconds(3))
        .await
        .expect("tick two");
    let second_plan = second.plan.expect("second plan");
    let second_entry = |task_id: Uuid| {
        second_plan
            .entries
            .iter()
            .find(|entry| entry.task_id == task_id)
            .expect("plan entry")
    };
    assert_eq!(second.enqueued_command_ids.len(), 1);
    assert_eq!(
        second_entry(programmer_one).decision,
        PlanDecision::Scheduled
    );
    assert_eq!(second_entry(programmer_one).reason, "new_enqueue");
    assert_eq!(second_entry(qa_ready).decision, PlanDecision::Scheduled);
    assert_eq!(second_entry(qa_ready).reason, "existing_command");
    assert_eq!(
        second_entry(programmer_two).decision,
        PlanDecision::NoCapacity
    );
    assert_eq!(
        second_entry(programmer_two).reason,
        "agent_capacity_exhausted"
    );
    let mut expected_queued = vec![qa_ready, programmer_one];
    expected_queued.sort();
    assert_eq!(queued_task_ids(project).await, expected_queued);

    // Stopping the boost removes the temporary lane; no further programmer work is planned.
    let stopped = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/temporary-agent-boosts/stop-all"),
        session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(stopped.status, StatusCode::OK, "{}", stopped.text);
    let third = supervisor
        .tick(now + time::Duration::seconds(5))
        .await
        .expect("tick three");
    assert_eq!(third.enqueued_command_ids, [] as [uuid::Uuid; 0]);
    assert_eq!(queued_task_ids(project).await, expected_queued);

    // Project-wide total agent capacity also gates role tasks when legacy/queued work consumes
    // every active agent, while roleless tasks keep the legacy ungated path.
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = $2 WHERE id = $1")
        .bind(project)
        .bind(now)
        .execute(&app.pool)
        .await
        .expect("archive first project");
    let total_project =
        seed_project(&app.pool, "p911s-total", "P911 Supervisor Total", owner).await;
    clear_default_agents(&app.pool, total_project).await;
    let _programmer_two = insert_agent(
        &app.pool,
        total_project,
        "Total Planner Programmer",
        "programmer",
        now - time::Duration::seconds(18),
    )
    .await;
    let _qa_two = insert_agent(
        &app.pool,
        total_project,
        "Total Planner QA",
        "qa",
        now - time::Duration::seconds(17),
    )
    .await;
    let _legacy_roleless_one =
        insert_legacy_active_run(&app.pool, total_project, "Legacy roleless one", None, now).await;
    let _legacy_roleless_two =
        insert_legacy_active_run(&app.pool, total_project, "Legacy roleless two", None, now).await;
    let gated_programmer = insert_ready_task(
        &app.pool,
        total_project,
        "Gated programmer",
        Some("programmer"),
        9,
        now,
    )
    .await;
    let ungated_roleless =
        insert_ready_task(&app.pool, total_project, "Ungated roleless", None, 1, now).await;
    let fourth = supervisor
        .tick(now + time::Duration::seconds(7))
        .await
        .expect("tick four");
    let fourth_plan = fourth.plan.expect("fourth plan");
    let fourth_entry = |task_id: Uuid| {
        fourth_plan
            .entries
            .iter()
            .find(|entry| entry.task_id == task_id)
            .expect("plan entry")
    };
    assert_eq!(
        fourth_entry(gated_programmer).decision,
        PlanDecision::NoCapacity
    );
    assert_eq!(
        fourth_entry(gated_programmer).reason,
        "agent_capacity_exhausted"
    );
    assert_eq!(
        fourth_entry(ungated_roleless).decision,
        PlanDecision::Scheduled
    );
    assert_eq!(fourth.enqueued_command_ids.len(), 1);
    assert_eq!(queued_task_ids(total_project).await, vec![ungated_roleless]);

    db.cleanup().await.expect("cleanup");
}

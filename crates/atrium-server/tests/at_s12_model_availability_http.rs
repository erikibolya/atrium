//! AT-S12 model source at agents and model availability warnings:
//! - effective model/variant/source API indication and distinct claimed-run model snapshots;
//! - unavailable agent and reviewer models pause only the affected task before claim (no attempt
//!   spent), notify admins with role and worker names, and let other tasks continue;
//! - safe recovery after a model/capability fix resolves the pause without model switching;
//! - missing prescribed configuration fails without consuming an attempt.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::single_match_else
)]

#[path = "p7_03_support/mod.rs"]
mod p7_03_support;
#[path = "support/mod.rs"]
mod support;

use atrium_contracts::ids::WorkerId;
use atrium_contracts::scopes::Scope;
use atrium_contracts::worker::{
    ClaimRequest, ClaimResponse, CommandKind, CommandPayload, RunTaskPayload,
};
use atrium_server::queue::{CreateTaskInput, QueueActor, QueueService, QueueTaskRequest};
use atrium_server::tokens::{NewPat, TokenKind, TokenRepository, generate_token};
use axum::http::{HeaderName, HeaderValue, Method, StatusCode};
use p7_03_support::{
    TestApp, TestResponse, add_membership, bearer_headers, create_agent_token, login, seed_account,
    seed_project, send, send_json,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use support::db::migrated_test_db_or_skip;

type StoredScopedRun = (
    Option<String>,
    Option<String>,
    Option<Uuid>,
    Option<Uuid>,
    Option<Uuid>,
    Option<Uuid>,
);

fn dt(value: &str) -> OffsetDateTime {
    let ts = atrium_contracts::time::Timestamp::parse(value).expect("parse timestamp");
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(ts.unix_millis()) * 1_000_000)
        .expect("convert timestamp")
}

fn role_item<'a>(body: &'a Value, key: &str) -> &'a Value {
    body["items"]
        .as_array()
        .expect("role items")
        .iter()
        .find(|item| item["key"] == key && item.get("team_id").is_none())
        .unwrap_or_else(|| panic!("missing shared role {key} in {body}"))
}

fn agent_item<'a>(body: &'a Value, name: &str) -> &'a Value {
    body["items"]
        .as_array()
        .expect("agent items")
        .iter()
        .find(|item| item["name"] == name)
        .unwrap_or_else(|| panic!("missing agent {name} in {body}"))
}

async fn roles_page(app: &TestApp, session: &p7_03_support::Session, project: Uuid) -> Value {
    let response = send(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/roles?limit=100"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response.body
}

async fn agents_page(app: &TestApp, session: &p7_03_support::Session, project: Uuid) -> Value {
    let response = send(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/agents?limit=100"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response.body
}

async fn default_team_id(app: &TestApp, session: &p7_03_support::Session, project: Uuid) -> Uuid {
    let response = send(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/teams?limit=100"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response.body["items"]
        .as_array()
        .expect("team items")
        .iter()
        .find(|item| item["is_default"] == true)
        .and_then(|item| item["id"].as_str())
        .and_then(|raw| Uuid::parse_str(raw).ok())
        .expect("default team id")
}

async fn patch_role(
    app: &TestApp,
    session: &p7_03_support::Session,
    project: Uuid,
    role_id: &str,
    body: Value,
) -> TestResponse {
    send_json(
        app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/roles/{role_id}"),
        session.mutation_headers(),
        Some(&body),
    )
    .await
}

async fn patch_agent(
    app: &TestApp,
    session: &p7_03_support::Session,
    project: Uuid,
    agent_id: &str,
    body: Value,
) -> TestResponse {
    send_json(
        app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/agents/{agent_id}"),
        session.mutation_headers(),
        Some(&body),
    )
    .await
}

async fn queue_task(
    app: &TestApp,
    project_id: Uuid,
    owner: Uuid,
    role_key: &str,
    title: &str,
    priority: i32,
    now: OffsetDateTime,
) -> Uuid {
    let service = QueueService::new(app.pool.clone());
    let task = service
        .create_task(&CreateTaskInput {
            project_id,
            parent_id: None,
            team_id: None,
            required_capabilities: Vec::new(),
            title: title.to_owned(),
            description: Some("AT-S12 model availability task".to_owned()),
            kind: atrium_core::TaskKind::Implementation,
            priority,
            role_key: Some(role_key.to_owned()),
            acceptance_criteria: Some("Session runs with the exact configured models.".to_owned()),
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

async fn seed_worker_with_models(
    pool: &PgPool,
    key: &str,
    name: &str,
    models: Option<&[&str]>,
) -> Uuid {
    let id = Uuid::now_v7();
    let capabilities = match models {
        Some(models) => json!({
            "command_kinds": ["run_task"],
            "sandboxes": ["process"],
            "toolchains": [],
            "renderers": [],
            "opencode": { "version": "0.15.2", "models": models }
        }),
        None => json!({
            "command_kinds": ["run_task"],
            "sandboxes": ["process"],
            "toolchains": [],
            "renderers": [],
            "opencode": { "version": "0.15.2" }
        }),
    };
    sqlx::query(
        "INSERT INTO workers (id, worker_key, name, version, platform, status, \
         capabilities, capacity_slots, last_heartbeat_at) \
         VALUES ($1, $2, $3, '0.1.0', 'linux', 'idle', $4, 10, $5)",
    )
    .bind(id)
    .bind(key)
    .bind(name)
    .bind(capabilities)
    .bind(OffsetDateTime::now_utc())
    .execute(pool)
    .await
    .expect("insert worker with models");
    id
}

async fn worker_token(app: &TestApp, owner: Uuid, project: Uuid, worker: Uuid) -> String {
    let (token, _) = create_agent_token(
        &app.pool,
        owner,
        &[project],
        &["worker:claim"],
        Some(worker),
    )
    .await;
    token
}

async fn claim(app: &TestApp, token: &str, worker_id: Uuid, available_slots: u32) -> TestResponse {
    let mut headers = bearer_headers(token);
    headers.insert(
        HeaderName::from_static("x-atrium-protocol"),
        HeaderValue::from_static("1"),
    );
    let body = serde_json::to_value(ClaimRequest {
        worker_id: WorkerId::from_uuid(worker_id),
        available_slots,
        supported_kinds: vec![CommandKind::RunTask],
        wait_ms: 0,
    })
    .expect("claim body");
    send_json(
        app,
        Method::POST,
        "/api/v1/worker/commands/claim",
        headers,
        Some(&body),
    )
    .await
}

fn claimed_run_task(response: &TestResponse) -> (RunTaskPayload, Uuid) {
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let parsed: ClaimResponse =
        serde_json::from_value(response.body.clone()).expect("claim response");
    let run_id = parsed
        .command
        .run_id
        .expect("claimed run_task has run id")
        .as_uuid();
    match parsed.command.payload {
        CommandPayload::RunTask(payload) => (payload, run_id),
        other => panic!("expected run_task payload, got {other:?}"),
    }
}

async fn availability(
    app: &TestApp,
    session: &p7_03_support::Session,
    project: Uuid,
    include_resolved: bool,
) -> Value {
    let response = send(
        app,
        Method::GET,
        &format!(
            "/api/v1/projects/{project}/model-availability{}",
            if include_resolved {
                "?include_resolved=true"
            } else {
                ""
            }
        ),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response.body
}

async fn run_view(app: &TestApp, session: &p7_03_support::Session, run_id: Uuid) -> Value {
    let response = send(
        app,
        Method::GET,
        &format!("/api/v1/runs/{run_id}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response.body["run"].clone()
}

async fn notifications(app: &TestApp, session: &p7_03_support::Session) -> Vec<Value> {
    let response = send(
        app,
        Method::GET,
        "/api/v1/me/notifications?limit=50",
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response.body["items"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

async fn task_state(pool: &PgPool, task_id: Uuid) -> (String, i32, i64) {
    let (status, attempts): (String, i32) =
        sqlx::query_as("SELECT status, attempts_used FROM tasks WHERE id = $1")
            .bind(task_id)
            .fetch_one(pool)
            .await
            .expect("task state");
    let runs: i64 = sqlx::query_scalar("SELECT count(*) FROM runs WHERE task_id = $1")
        .bind(task_id)
        .fetch_one(pool)
        .await
        .expect("run count");
    (status, attempts, runs)
}

async fn patch_model_defaults(
    app: &TestApp,
    session: &p7_03_support::Session,
    role_key: &str,
    model: &str,
) -> Value {
    let current = send(
        app,
        Method::GET,
        "/api/v1/settings/model-defaults",
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(current.status, StatusCode::OK, "{}", current.text);
    let revision = current.body["revision"].as_u64().expect("revision");
    let response = send_json(
        app,
        Method::PATCH,
        "/api/v1/settings/model-defaults",
        session.mutation_headers(),
        Some(&json!({
            "expected_revision": revision,
            "roles": { role_key: { "model": model } }
        })),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response.body
}

#[tokio::test]
async fn model_edit_between_claim_and_prompt_keeps_both_dispatch_snapshots() {
    let Some(db) = migrated_test_db_or_skip("ats12_claim_dispatch").await else {
        return;
    };
    let now = dt("2026-11-02T09:00:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "ats12-dispatch@example.test", "owner").await;
    let project = seed_project(&app.pool, "ats12-dispatch", "Dispatch", owner).await;
    let session = login(&app, "ats12-dispatch@example.test").await;
    let worker = seed_worker_with_models(
        &app.pool,
        "dispatch-worker",
        "Dispatch Worker",
        Some(&["deepseek/deepseek-flash", "openai/gpt-6.3-astra#high"]),
    )
    .await;
    let token = worker_token(&app, owner, project, worker).await;
    let task = queue_task(&app, project, owner, "programmer", "Dispatch race", 5, now).await;
    // Change real agent settings at a deterministic boundary in this isolated database.
    // The trigger never writes to the run, command, budget or task.
    sqlx::raw_sql(
        "CREATE FUNCTION edit_after_snapshot() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
          UPDATE agent_instances SET model = 'acme/next-work#low'
          WHERE id IN (NEW.agent_id, NEW.reviewer_agent_id);
          RETURN NEW;
        END; $$;
        CREATE TRIGGER edit_after_snapshot AFTER INSERT ON runs
        FOR EACH ROW EXECUTE FUNCTION edit_after_snapshot();",
    )
    .execute(&app.pool)
    .await
    .unwrap();
    let (payload, run) = claimed_run_task(&claim(&app, &token, worker, 1).await);
    let view = run_view(&app, &session, run).await;
    let roster = agents_page(&app, &session, project).await;
    for (name, phase, key, expected) in [
        (
            "Milo",
            payload.implementation.as_ref().unwrap(),
            "agent",
            "deepseek/deepseek-flash",
        ),
        (
            "Vera",
            payload.reviewer.as_ref().unwrap(),
            "reviewer",
            "openai/gpt-6.3-astra#high",
        ),
    ] {
        let agent = agent_item(&roster, name);
        assert_eq!(agent["effective_model"], "acme/next-work#low");
        assert_eq!(agent["id"], json!(phase.agent_id));
        assert_eq!(phase.model.as_deref(), Some(expected));
        assert_eq!(view[format!("{key}_model")], expected);
        assert_eq!(view[format!("{key}_model_source")], "global_default");
    }
    assert_eq!(
        agent_item(&roster, "Milo")["active_model"],
        "deepseek/deepseek-flash"
    );
    assert_eq!(payload.model, payload.agent_model);
    assert_eq!(
        payload.agent_model.as_deref(),
        Some("deepseek/deepseek-flash")
    );
    assert_eq!(
        payload.reviewer_model.as_deref(),
        Some("openai/gpt-6.3-astra#high")
    );
    assert_eq!(
        task_state(&app.pool, task).await,
        ("running".to_owned(), 1, 1)
    );
}

#[tokio::test]
async fn agent_effective_model_source_and_run_model_snapshot_are_distinct() {
    let Some(db) = migrated_test_db_or_skip("ats12_source_and_run_snapshot").await else {
        return;
    };
    let now = dt("2026-11-02T09:00:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "ats12-owner-source@example.test", "owner").await;
    let project = seed_project(&app.pool, "ats12-source", "AT-S12 Source", owner).await;
    let session = login(&app, "ats12-owner-source@example.test").await;

    // Worker advertises all defaults plus the explicit overrides used below.
    let worker = seed_worker_with_models(
        &app.pool,
        "ats12-source-worker",
        "WSL Source Worker",
        Some(&[
            "deepseek/deepseek-flash",
            "openai/gpt-6.3-astra",
            "deepseek/programmer-role",
            "deepseek/next-work",
            "deepseek/milo-agent",
        ]),
    )
    .await;
    let token = worker_token(&app, owner, project, worker).await;

    // Initial inherited agent state exposes effective model, variant and source.
    let agents = agents_page(&app, &session, project).await;
    let milo = agent_item(&agents, "Milo");
    assert_eq!(milo["effective_model"], "deepseek/deepseek-flash");
    assert_eq!(milo["effective_model_source"], "global_default");
    assert_eq!(milo["effective_source"], "global_default");
    let vera = agent_item(&agents, "Vera");
    assert_eq!(vera["effective_model"], "openai/gpt-6.3-astra#high");
    assert_eq!(vera["effective_variant"], "high");
    assert_eq!(vera["effective_model_variant"], "high");
    assert_eq!(vera["effective_model_source"], "global_default");

    // Project role override changes the inheritance indication.
    let roles = roles_page(&app, &session, project).await;
    let programmer_role_id = role_item(&roles, "programmer")["id"]
        .as_str()
        .expect("programmer role id")
        .to_owned();
    let project_patch = patch_role(
        &app,
        &session,
        project,
        &programmer_role_id,
        json!({"model": "deepseek/programmer-role", "expected_revision": 1}),
    )
    .await;
    assert_eq!(
        project_patch.status,
        StatusCode::OK,
        "{}",
        project_patch.text
    );
    let agents = agents_page(&app, &session, project).await;
    let milo = agent_item(&agents, "Milo");
    assert_eq!(milo["effective_model"], "deepseek/programmer-role");
    assert_eq!(milo["effective_model_source"], "project_role");

    // Agent override wins and reports source=agent.
    let milo_id = milo["id"].as_str().expect("Milo id").to_owned();
    let agent_patch = patch_agent(
        &app,
        &session,
        project,
        &milo_id,
        json!({"model": "deepseek/milo-agent#low"}),
    )
    .await;
    assert_eq!(agent_patch.status, StatusCode::OK, "{}", agent_patch.text);
    assert_eq!(
        agent_patch.body["effective_model"],
        "deepseek/milo-agent#low"
    );
    assert_eq!(agent_patch.body["effective_model_source"], "agent");
    assert_eq!(agent_patch.body["effective_variant"], "low");

    // Claim snapshots the exact models onto the run row and API.
    let task_one = queue_task(
        &app,
        project,
        owner,
        "programmer",
        "Snapshot run one",
        5,
        now,
    )
    .await;
    let (payload_one, run_one) = claimed_run_task(&claim(&app, &token, worker, 1).await);
    assert_eq!(payload_one.task.title, "Snapshot run one");
    assert_eq!(
        payload_one.agent_model.as_deref(),
        Some("deepseek/milo-agent#low")
    );
    assert_eq!(
        payload_one.reviewer_model.as_deref(),
        Some("openai/gpt-6.3-astra#high")
    );
    let run_one_view = run_view(&app, &session, run_one).await;
    assert_eq!(run_one_view["agent_model"], "deepseek/milo-agent#low");
    assert_eq!(run_one_view["agent_model_source"], "agent");
    assert_eq!(run_one_view["reviewer_model"], "openai/gpt-6.3-astra#high");
    assert_eq!(run_one_view["reviewer_model_source"], "global_default");
    // Task-scoped run listing must expose the same persisted snapshot attribution (not stale or
    // missing columns) as the run read endpoints.
    let task_runs = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_one}/runs"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(task_runs.status, StatusCode::OK, "{}", task_runs.text);
    let listed = &task_runs.body["items"].as_array().expect("task runs")[0];
    assert_eq!(listed["id"], run_one.to_string());
    assert_eq!(listed["agent_model"], "deepseek/milo-agent#low");
    assert_eq!(listed["agent_model_source"], "agent");
    assert_eq!(listed["reviewer_model"], "openai/gpt-6.3-astra#high");
    assert_eq!(listed["reviewer_model_source"], "global_default");
    let stored_run: (
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    ) = sqlx::query_as(
        "SELECT agent_model, agent_model_source, reviewer_model, reviewer_model_source \
             FROM runs WHERE id = $1",
    )
    .bind(run_one)
    .fetch_one(&app.pool)
    .await
    .expect("stored run model snapshot");
    assert_eq!(
        stored_run,
        (
            Some("deepseek/milo-agent#low".to_owned()),
            Some("agent".to_owned()),
            Some("openai/gpt-6.3-astra#high".to_owned()),
            Some("global_default".to_owned()),
        )
    );

    // Change the model configured for future work; the existing run keeps its recorded snapshot.
    let clear_agent = patch_agent(&app, &session, project, &milo_id, json!({"model": null})).await;
    assert_eq!(clear_agent.status, StatusCode::OK, "{}", clear_agent.text);
    let next_patch = patch_role(
        &app,
        &session,
        project,
        &programmer_role_id,
        json!({"model": "deepseek/next-work", "expected_revision": 1}),
    )
    .await;
    assert_eq!(next_patch.status, StatusCode::OK, "{}", next_patch.text);
    let agents = agents_page(&app, &session, project).await;
    assert_eq!(
        agent_item(&agents, "Milo")["effective_model"],
        "deepseek/next-work"
    );
    assert_eq!(
        agent_item(&agents, "Milo")["effective_model_source"],
        "project_role"
    );
    let run_one_after = run_view(&app, &session, run_one).await;
    assert_eq!(
        run_one_after["agent_model"], "deepseek/milo-agent#low",
        "existing run must keep the model recorded at claim time"
    );

    // Keep Milo busy; a distinct free desk must inherit the new project role.
    let next_desk = send_json(&app, Method::POST,
        &format!("/api/v1/projects/{project}/agents"), session.mutation_headers(),
        Some(&json!({"name": "Second Builder", "role_key": "programmer", "team_id": milo["team_id"], "desk_index": 8})),
    ).await;
    assert_eq!(next_desk.status, StatusCode::OK, "{}", next_desk.text);
    // Next work uses the newly configured model and records it on the new run.
    let task_two = queue_task(
        &app,
        project,
        owner,
        "programmer",
        "Snapshot run two",
        4,
        now,
    )
    .await;
    let (payload_two, run_two) = claimed_run_task(&claim(&app, &token, worker, 1).await);
    assert_eq!(
        payload_two.agent_model.as_deref(),
        Some("deepseek/next-work")
    );
    let run_two_view = run_view(&app, &session, run_two).await;
    assert_eq!(run_two_view["agent_id"], next_desk.body["id"]);
    assert_ne!(run_two_view["agent_id"], run_one_after["agent_id"]);
    assert_eq!(run_two_view["agent_model"], "deepseek/next-work");
    assert_eq!(run_two_view["agent_model_source"], "project_role");
    assert_ne!(run_two_view["agent_model"], run_one_after["agent_model"]);
    let (status_one, attempts_one, runs_one) = task_state(&app.pool, task_one).await;
    assert_eq!(status_one, "running");
    assert_eq!(attempts_one, 1);
    assert_eq!(runs_one, 1);
    let (status_two, attempts_two, runs_two) = task_state(&app.pool, task_two).await;
    assert_eq!(status_two, "running");
    assert_eq!(attempts_two, 1);
    assert_eq!(runs_two, 1);
}

#[tokio::test]
async fn unavailable_agent_model_pauses_only_affected_task_warns_admins_and_recovers_safely() {
    let Some(db) = migrated_test_db_or_skip("ats12_unavailable_agent_model").await else {
        return;
    };
    let now = dt("2026-11-03T09:00:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "ats12-owner-pause@example.test", "owner").await;
    let manager = seed_account(&app.pool, "ats12-manager@example.test", "member").await;
    let project = seed_project(&app.pool, "ats12-pause", "AT-S12 Pause", owner).await;
    add_membership(&app.pool, project, manager, "manager", owner).await;
    sqlx::query(
        "INSERT INTO account_preferences \
            (account_id, schema_version, theme_schema_version, preferences, revision, updated_at) \
         VALUES ($1, 1, 1, $2, 1, $3)",
    )
    .bind(manager)
    .bind(sqlx::types::Json(json!({
        "schema_version": 1,
        "theme_id": "atrium-dark",
        "density": "compact",
        "locale": "cs"
    })))
    .bind(now)
    .execute(&app.pool)
    .await
    .expect("manager Czech preferences");
    let session = login(&app, "ats12-owner-pause@example.test").await;

    // QA project role is available on the worker; programmer default Flash is not offered.
    let roles = roles_page(&app, &session, project).await;
    let qa_id = role_item(&roles, "qa")["id"]
        .as_str()
        .expect("qa role id")
        .to_owned();
    let qa_patch = patch_role(
        &app,
        &session,
        project,
        &qa_id,
        json!({"model": "openai/gpt-6.3-astra", "expected_revision": 1}),
    )
    .await;
    assert_eq!(qa_patch.status, StatusCode::OK, "{}", qa_patch.text);

    let worker = seed_worker_with_models(
        &app.pool,
        "ats12-offer-limited",
        "WSL Limited Worker",
        Some(&["openai/gpt-6.3-astra"]),
    )
    .await;
    let token = worker_token(&app, owner, project, worker).await;

    let blocked_task = queue_task(
        &app,
        project,
        owner,
        "programmer",
        "Needs unavailable Flash",
        10,
        now,
    )
    .await;
    let available_task = queue_task(&app, project, owner, "qa", "Available QA task", 5, now).await;

    // The unsupported programmer task is skipped/paused while the available QA task is claimed.
    let response = claim(&app, &token, worker, 1).await;
    let (payload, qa_run) = claimed_run_task(&response);
    assert_eq!(payload.task.title, "Available QA task");
    assert_eq!(payload.agent_model.as_deref(), Some("openai/gpt-6.3-astra"));
    assert!(
        qa_run != Uuid::nil(),
        "available task produced its run exactly once"
    );
    let (q_state, q_attempts, q_runs) = task_state(&app.pool, available_task).await;
    assert_eq!(q_state, "running");
    assert_eq!(q_attempts, 1);
    assert_eq!(q_runs, 1);

    // The unsupported task stayed Ready/queued with no run and no attempt spent.
    let (p_state, p_attempts, p_runs) = task_state(&app.pool, blocked_task).await;
    assert_eq!(p_state, "ready");
    assert_eq!(p_attempts, 0, "paused work must not consume an attempt");
    assert_eq!(p_runs, 0, "paused work must not create a run");
    let command_status: (String,) = sqlx::query_as(
        "SELECT status FROM worker_commands WHERE task_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(blocked_task)
    .fetch_one(&app.pool)
    .await
    .expect("blocked command");
    assert_eq!(command_status.0, "queued");

    // Persistent pause row + API indicate inheritance role/worker and why it is paused.
    let pause_list = availability(&app, &session, project, false).await;
    let items = pause_list["items"].as_array().expect("pause items");
    assert_eq!(items.len(), 1, "pause list: {pause_list}");
    let pause = &items[0];
    assert_eq!(pause["task_id"], blocked_task.to_string());
    assert_eq!(pause["task_title"], "Needs unavailable Flash");
    assert_eq!(pause["role_key"], "programmer");
    assert_eq!(pause["role_name"], "Programmer");
    assert_eq!(pause["worker_name"], "WSL Limited Worker");
    assert_eq!(pause["required_model"], "deepseek/deepseek-flash");
    assert_eq!(pause["reviewer_model"], "openai/gpt-6.3-astra#high");
    assert_eq!(pause["reason"], "agent_model_not_offered");
    assert_eq!(pause["status"], "active");
    let stored_pause: (String, String, String, String, Option<String>) = sqlx::query_as(
        "SELECT status, role_key, role_name, worker_name, required_model \
         FROM model_availability_pauses WHERE task_id = $1",
    )
    .bind(blocked_task)
    .fetch_one(&app.pool)
    .await
    .expect("stored pause");
    assert_eq!(
        stored_pause,
        (
            "active".to_owned(),
            "programmer".to_owned(),
            "Programmer".to_owned(),
            "WSL Limited Worker".to_owned(),
            Some("deepseek/deepseek-flash".to_owned()),
        )
    );

    // Admin warning notification names the role and worker, sent to owner and project manager.
    let owner_notes = notifications(&app, &session).await;
    let warning = owner_notes
        .iter()
        .find(|item| {
            item["title"]
                .as_str()
                .is_some_and(|t| t.contains("Programmer"))
        })
        .unwrap_or_else(|| panic!("missing warning notification: {owner_notes:?}"));
    let title = warning["title"].as_str().expect("title");
    let summary = warning["summary"].as_str().expect("summary");
    assert_eq!(warning["kind"], "system");
    assert!(title.contains("Programmer"), "title: {title}");
    assert!(title.contains("WSL Limited Worker"), "title: {title}");
    assert!(
        summary.contains("deepseek/deepseek-flash"),
        "summary: {summary}"
    );
    assert!(
        summary.contains("no attempt was consumed"),
        "summary: {summary}"
    );
    // Czech recipient gets a localized administrator notification naming the role and worker.
    let manager_notes: Vec<(String, String)> = sqlx::query_as(
        "SELECT title, summary FROM notifications WHERE account_id = $1 AND kind = 'system'",
    )
    .bind(manager)
    .fetch_all(&app.pool)
    .await
    .expect("manager warning rows");
    assert_eq!(manager_notes.len(), 1);
    let (manager_title, manager_summary) = &manager_notes[0];
    assert_eq!(
        manager_title,
        "Model není dostupný pro roli Programmer na workeru WSL Limited Worker"
    );
    assert!(manager_summary.contains("deepseek/deepseek-flash"));
    assert!(manager_summary.contains("žádný pokus nebyl spotřebován"));
    assert!(manager_summary.contains("Pozastaven je pouze tento úkol"));

    // Another claim by the same worker stays paused/idempotent (no duplicate warning).
    let repeat = claim(&app, &token, worker, 1).await;
    assert_eq!(repeat.status, StatusCode::NO_CONTENT, "{}", repeat.text);
    let owner_warning_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM notifications WHERE account_id = $1 AND kind = 'system' \
         AND title LIKE '%Programmer%' AND summary LIKE '%WSL Limited Worker%'",
    )
    .bind(owner)
    .fetch_one(&app.pool)
    .await
    .expect("owner warning count");
    assert_eq!(owner_warning_count, 1);
    let (repeat_state, repeat_attempts, repeat_runs) = task_state(&app.pool, blocked_task).await;
    assert_eq!(repeat_state, "ready");
    assert_eq!(repeat_attempts, 0);
    assert_eq!(repeat_runs, 0);

    // Remedy: point the project programmer role at a model the worker offers (no automatic
    // fallback occurred before this explicit configuration change).
    let roles = roles_page(&app, &session, project).await;
    let programmer_id = role_item(&roles, "programmer")["id"]
        .as_str()
        .expect("programmer role id")
        .to_owned();
    let remedy = patch_role(
        &app,
        &session,
        project,
        &programmer_id,
        json!({"model": "openai/gpt-6.3-astra", "expected_revision": 1}),
    )
    .await;
    assert_eq!(remedy.status, StatusCode::OK, "{}", remedy.text);

    let recovered = claim(&app, &token, worker, 1).await;
    let (recovered_payload, recovered_run) = claimed_run_task(&recovered);
    assert_eq!(recovered_payload.task.title, "Needs unavailable Flash");
    assert_eq!(
        recovered_payload.agent_model.as_deref(),
        Some("openai/gpt-6.3-astra")
    );
    assert_eq!(
        recovered_payload.reviewer_model.as_deref(),
        Some("openai/gpt-6.3-astra#high")
    );
    let (r_state, r_attempts, r_runs) = task_state(&app.pool, blocked_task).await;
    assert_eq!(r_state, "running");
    assert_eq!(
        r_attempts, 1,
        "recovery starts the task once without consuming extra attempts"
    );
    assert_eq!(r_runs, 1);
    let run_snapshot = run_view(&app, &session, recovered_run).await;
    assert_eq!(run_snapshot["agent_model"], "openai/gpt-6.3-astra");
    assert_eq!(run_snapshot["agent_model_source"], "project_role");
    assert_eq!(run_snapshot["reviewer_model"], "openai/gpt-6.3-astra#high");

    // Active pause is gone; resolved history and audit evidence remain.
    let active_after = availability(&app, &session, project, false).await;
    assert_eq!(active_after["items"].as_array().expect("items").len(), 0);
    let history = availability(&app, &session, project, true).await;
    let resolved = history["items"]
        .as_array()
        .expect("history")
        .iter()
        .find(|item| item["task_id"] == blocked_task.to_string())
        .expect("resolved pause");
    assert_eq!(resolved["status"], "resolved");
    assert!(
        resolved["resolved_at"].is_string(),
        "resolved pause: {resolved}"
    );
    let audit_actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit_events WHERE project_id = $1 \
         AND action LIKE 'model.availability.%' ORDER BY seq ASC",
    )
    .bind(project)
    .fetch_all(&app.pool)
    .await
    .expect("model availability audit actions");
    assert_eq!(
        audit_actions,
        vec![
            "model.availability.paused".to_owned(),
            "model.availability.resolved".to_owned(),
        ]
    );
}

#[tokio::test]
async fn cancelled_model_pause_requeues_on_same_worker_with_independent_reviewer() {
    let Some(db) = migrated_test_db_or_skip("ats12_manual_resume").await else {
        return;
    };
    let now = dt("2026-11-02T09:00:00.000Z");
    let app = TestApp::new(&db, now);
    let email = "ats12-resume@example.test";
    let version: String = sqlx::query_scalar("SHOW server_version")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    eprintln!("AT-S12 manual resume: PostgreSQL {version}");
    let owner = seed_account(&app.pool, email, "owner").await;
    let project = seed_project(&app.pool, "ats12-resume", "Resume", owner).await;
    let session = login(&app, email).await;
    let worker = seed_worker_with_models(
        &app.pool,
        "ats12-resume-worker",
        "Resume Worker",
        Some(&["deepseek/repaired", "openai/gpt-6.3-astra"]),
    )
    .await;
    let token = worker_token(&app, owner, project, worker).await;
    let task = queue_task(&app, project, owner, "programmer", "Manual resume", 5, now).await;
    assert_eq!(
        claim(&app, &token, worker, 1).await.status,
        StatusCode::NO_CONTENT
    );
    let active = availability(&app, &session, project, false).await;
    let pause = &active["items"][0];
    assert_eq!(pause["task_id"], json!(task));
    assert_eq!(pause["worker_id"], json!(worker));
    assert_eq!(pause["reason"], "agent_model_not_offered");
    assert_eq!(pause["status"], "active");
    assert_eq!(task_state(&app.pool, task).await, ("ready".into(), 0, 0));
    let old: Uuid = serde_json::from_value(pause["command_id"].clone()).unwrap();

    // Only the queue service exposes command cancellation. HTTP task cancellation is terminal.
    QueueService::new(app.pool.clone())
        .cancel_command(&atrium_server::queue::CancelCommandRequest {
            command_id: old,
            reason: Some("Manual resume".into()),
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("cancel paused command");
    assert_eq!(
        availability(&app, &session, project, false).await["items"],
        json!([])
    );
    let queued = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task}/queue"),
        session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(queued.status, StatusCode::OK, "{}", queued.text);
    assert_eq!(queued.body["task"]["attempts_used"], 0);
    assert_eq!(task_state(&app.pool, task).await, ("ready".into(), 0, 0));
    let replacement: Uuid = sqlx::query_scalar(
        "SELECT id FROM worker_commands WHERE task_id = $1 AND status = 'queued'",
    )
    .bind(task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_ne!(replacement, old);

    let agents = agents_page(&app, &session, project).await;
    let milo = &agent_item(&agents, "Milo")["id"];
    let vera = &agent_item(&agents, "Vera")["id"];
    assert_ne!(milo, vera);
    let model = "deepseek/repaired#low";
    let review = "openai/gpt-6.3-astra#high";
    let fix = patch_agent(
        &app,
        &session,
        project,
        milo.as_str().unwrap(),
        json!({"model": model}),
    )
    .await;
    assert_eq!(fix.status, StatusCode::OK, "{}", fix.text);
    let response = claim(&app, &token, worker, 1).await;
    let (payload, run) = claimed_run_task(&response);
    assert_eq!(response.body["command"]["command_id"], json!(replacement));
    assert_eq!(payload.task.attempts_used, 1);
    assert_eq!(payload.agent_model.as_deref(), Some(model));
    assert_eq!(payload.reviewer_model.as_deref(), Some(review));
    assert_eq!(task_state(&app.pool, task).await, ("running".into(), 1, 1));
    let snapshot = run_view(&app, &session, run).await;
    let stored: Value = sqlx::query_scalar(
        "SELECT to_jsonb(r) FROM runs r WHERE id = $1 AND task_id = $2 AND worker_id = $3",
    )
    .bind(run)
    .bind(task)
    .bind(worker)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    for row in [&snapshot, &stored] {
        assert_eq!(row["attempt_number"], 1);
        assert_eq!(&row["agent_id"], milo);
        assert_eq!(&row["reviewer_agent_id"], vera);
        assert_eq!(row["agent_model"], model);
        assert_eq!(row["agent_model_source"], "agent");
        assert_eq!(row["reviewer_model"], review);
        assert_eq!(row["reviewer_model_source"], "global_default");
    }
    let history = availability(&app, &session, project, true).await;
    assert_eq!(history["items"].as_array().unwrap().len(), 1);
    let resolved = &history["items"][0];
    assert_eq!(resolved["id"], pause["id"]);
    assert_eq!(resolved["command_id"], json!(old));
    assert_eq!(resolved["status"], "resolved");
    assert!(resolved["resolved_at"].is_string());
    let rows: Vec<Uuid> = sqlx::query_scalar(
        "SELECT p.id FROM model_availability_pauses p JOIN worker_commands c ON c.id = p.command_id \
         WHERE c.id = $1 AND c.status = 'cancelled' AND c.run_id IS NULL \
         AND p.status = 'resolved' AND p.resolved_at IS NOT NULL",
    ).bind(old).fetch_all(&app.pool).await.unwrap();
    assert_eq!(json!(rows), json!([pause["id"]]));
    let actors: Vec<Uuid> = sqlx::query_scalar(
        "SELECT actor_account_id FROM audit_events WHERE project_id = $1 \
         AND action = 'model.availability.resolved'",
    )
    .bind(project)
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(actors, vec![owner]);
}

#[tokio::test]
async fn cancelled_task_closes_missing_reviewer_pause_over_http() {
    let Some(db) = migrated_test_db_or_skip("ats12_cancel_task").await else {
        return;
    };
    let now = dt("2026-11-02T09:00:00.000Z");
    let app = TestApp::new(&db, now);
    let email = "ats12-cancel@example.test";
    let owner = seed_account(&app.pool, email, "owner").await;
    let project = seed_project(&app.pool, "ats12-cancel", "Cancel", owner).await;
    let session = login(&app, email).await;
    let worker = seed_worker_with_models(
        &app.pool,
        "ats12-cancel",
        "Cancel Worker",
        Some(&["deepseek/deepseek-flash"]),
    )
    .await;
    let token = worker_token(&app, owner, project, worker).await;
    let task = queue_task(&app, project, owner, "programmer", "Cancel", 5, now).await;
    assert_eq!(
        claim(&app, &token, worker, 1).await.status,
        StatusCode::NO_CONTENT
    );
    let active = availability(&app, &session, project, false).await;
    assert_eq!(active["items"][0]["role_key"], "reviewer");
    let cancelled = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task}/cancel"),
        session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(cancelled.status, StatusCode::OK, "{}", cancelled.text);
    assert_eq!(cancelled.body["task"]["attempts_used"], 0);
    assert_eq!(
        task_state(&app.pool, task).await,
        ("cancelled".into(), 0, 0)
    );
    assert_eq!(
        availability(&app, &session, project, false).await["items"],
        json!([])
    );
    let history = availability(&app, &session, project, true).await;
    assert_eq!(history["items"][0]["id"], active["items"][0]["id"]);
    assert_eq!(history["items"][0]["status"], "resolved");
}

#[tokio::test]
async fn unavailable_reviewer_model_blocks_independent_review_and_recovers_after_catalog_fix() {
    let Some(db) = migrated_test_db_or_skip("ats12_unavailable_reviewer_model").await else {
        return;
    };
    let now = dt("2026-11-04T09:00:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "ats12-owner-reviewer@example.test", "owner").await;
    let project = seed_project(&app.pool, "ats12-reviewer", "AT-S12 Reviewer", owner).await;
    let session = login(&app, "ats12-owner-reviewer@example.test").await;

    let roles = roles_page(&app, &session, project).await;
    let reviewer_id = role_item(&roles, "reviewer")["id"]
        .as_str()
        .expect("reviewer role id")
        .to_owned();
    let reviewer_patch = patch_role(
        &app,
        &session,
        project,
        &reviewer_id,
        json!({"model": "anthropic/reviewer-only", "variant": "high", "expected_revision": 1}),
    )
    .await;
    assert_eq!(
        reviewer_patch.status,
        StatusCode::OK,
        "{}",
        reviewer_patch.text
    );

    // Worker offers the programmer model but not the independent reviewer model.
    let worker = seed_worker_with_models(
        &app.pool,
        "ats12-no-reviewer-model",
        "WSL Reviewer-limited Worker",
        Some(&["deepseek/deepseek-flash"]),
    )
    .await;
    let token = worker_token(&app, owner, project, worker).await;
    let task = queue_task(
        &app,
        project,
        owner,
        "programmer",
        "Reviewer unavailable task",
        5,
        now,
    )
    .await;

    let blocked = claim(&app, &token, worker, 1).await;
    assert_eq!(blocked.status, StatusCode::NO_CONTENT, "{}", blocked.text);
    let (state, attempts, runs) = task_state(&app.pool, task).await;
    assert_eq!(state, "ready");
    assert_eq!(attempts, 0);
    assert_eq!(runs, 0);

    let pause_list = availability(&app, &session, project, false).await;
    let pause = &pause_list["items"].as_array().expect("items")[0];
    assert_eq!(pause["role_key"], "reviewer");
    assert_eq!(pause["role_name"], "Reviewer");
    assert_eq!(pause["worker_name"], "WSL Reviewer-limited Worker");
    assert_eq!(pause["required_model"], "anthropic/reviewer-only#high");
    assert_eq!(pause["reason"], "reviewer_model_not_offered");
    let notes = notifications(&app, &session).await;
    let warning = notes
        .iter()
        .find(|item| {
            item["title"]
                .as_str()
                .is_some_and(|t| t.contains("Reviewer"))
        })
        .unwrap_or_else(|| panic!("missing reviewer warning: {notes:?}"));
    assert!(
        warning["title"]
            .as_str()
            .expect("title")
            .contains("WSL Reviewer-limited Worker")
    );

    // Remedy by updating the worker's advertised catalog to include the reviewer model.
    let capabilities = json!({
        "command_kinds": ["run_task"],
        "sandboxes": ["process"],
        "toolchains": [],
        "renderers": [],
        "opencode": {
            "version": "0.15.2",
            "models": ["deepseek/deepseek-flash", "anthropic/reviewer-only#high"]
        }
    });
    sqlx::query("UPDATE workers SET capabilities = $2, updated_at = $3 WHERE id = $1")
        .bind(worker)
        .bind(capabilities)
        .bind(now)
        .execute(&app.pool)
        .await
        .expect("update worker model catalog");

    let recovered = claim(&app, &token, worker, 1).await;
    let (payload, run_id) = claimed_run_task(&recovered);
    assert_eq!(payload.task.title, "Reviewer unavailable task");
    assert_eq!(
        payload.agent_model.as_deref(),
        Some("deepseek/deepseek-flash")
    );
    assert_eq!(
        payload.reviewer_model.as_deref(),
        Some("anthropic/reviewer-only#high")
    );
    let (state, attempts, runs) = task_state(&app.pool, task).await;
    assert_eq!(state, "running");
    assert_eq!(attempts, 1);
    assert_eq!(runs, 1);
    let run = run_view(&app, &session, run_id).await;
    assert_eq!(run["reviewer_model"], "anthropic/reviewer-only#high");
    assert_eq!(run["reviewer_model_source"], "project_role");
    let active_after = availability(&app, &session, project, false).await;
    assert_eq!(active_after["items"].as_array().expect("items").len(), 0);
}

#[tokio::test]
async fn missing_prescribed_agent_and_reviewer_models_isolate_only_affected_tasks() {
    let Some(db) = migrated_test_db_or_skip("ats12_missing_prescribed").await else {
        return;
    };
    let now = dt("2026-11-05T09:00:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "ats12-owner-missing@example.test", "owner").await;
    let project = seed_project(&app.pool, "ats12-missing", "AT-S12 Missing", owner).await;
    let other_project =
        seed_project(&app.pool, "ats12-missing-ok", "AT-S12 Missing OK", owner).await;
    let session = login(&app, "ats12-owner-missing@example.test").await;

    // The second project has an explicit reviewer override so its work remains claimable while
    // the instance reviewer default is missing.
    let other_roles = roles_page(&app, &session, other_project).await;
    let other_reviewer_id = role_item(&other_roles, "reviewer")["id"]
        .as_str()
        .expect("other reviewer role id")
        .to_owned();
    let override_patch = patch_role(
        &app,
        &session,
        other_project,
        &other_reviewer_id,
        json!({"model": "openai/gpt-6.3-astra", "expected_revision": 1}),
    )
    .await;
    assert_eq!(
        override_patch.status,
        StatusCode::OK,
        "{}",
        override_patch.text
    );

    let worker = seed_worker_with_models(
        &app.pool,
        "ats12-missing-worker",
        "WSL Missing-config Worker",
        Some(&["deepseek/deepseek-flash", "openai/gpt-6.3-astra"]),
    )
    .await;
    let (token, _) = create_agent_token(
        &app.pool,
        owner,
        &[project, other_project],
        &["worker:claim"],
        Some(worker),
    )
    .await;

    // Missing task-role prescribed model pauses only that task and lets another task continue in
    // the same claim call without spending an attempt on the paused task.
    sqlx::query("DELETE FROM instance_role_model_defaults WHERE role_key = 'qa'")
        .execute(&app.pool)
        .await
        .expect("delete qa default");
    let agent_task = queue_task(
        &app,
        project,
        owner,
        "qa",
        "Missing agent model task",
        8,
        now,
    )
    .await;
    let available_task = queue_task(
        &app,
        project,
        owner,
        "programmer",
        "Available programmer task",
        5,
        now,
    )
    .await;
    let (payload, _run_id) = claimed_run_task(&claim(&app, &token, worker, 1).await);
    assert_eq!(payload.task.title, "Available programmer task");
    let (state, attempts, runs) = task_state(&app.pool, agent_task).await;
    assert_eq!(state, "ready");
    assert_eq!(attempts, 0);
    assert_eq!(runs, 0);
    let (state, attempts, runs) = task_state(&app.pool, available_task).await;
    assert_eq!(state, "running");
    assert_eq!(attempts, 1);
    assert_eq!(runs, 1);
    let agent_pause: (String, String, String, String, Option<String>) = sqlx::query_as(
        "SELECT status, role_key, role_name, worker_name, required_model \
         FROM model_availability_pauses WHERE task_id = $1",
    )
    .bind(agent_task)
    .fetch_one(&app.pool)
    .await
    .expect("agent missing pause");
    assert_eq!(agent_pause.0, "active");
    assert_eq!(agent_pause.1, "qa");
    assert_ne!(agent_pause.2, "");
    assert_eq!(agent_pause.3, "WSL Missing-config Worker");
    assert_eq!(agent_pause.4, None);
    let missing_warning = notifications(&app, &session)
        .await
        .into_iter()
        .find(|item| {
            item["title"]
                .as_str()
                .is_some_and(|title| title.contains("QA"))
        })
        .expect("missing agent model warning");
    assert!(
        missing_warning["summary"]
            .as_str()
            .expect("summary")
            .contains("missing model configuration")
    );
    assert!(
        missing_warning["summary"]
            .as_str()
            .expect("summary")
            .contains("no attempt was consumed")
    );

    // Repeating the claim does not consume attempts or duplicate notifications.
    let repeated = claim(&app, &token, worker, 1).await;
    assert_eq!(repeated.status, StatusCode::NO_CONTENT, "{}", repeated.text);
    let (state, attempts, runs) = task_state(&app.pool, agent_task).await;
    assert_eq!(state, "ready");
    assert_eq!(attempts, 0);
    assert_eq!(runs, 0);

    // Restore via the model-defaults API and recover with a single attempt.
    patch_model_defaults(&app, &session, "qa", "deepseek/deepseek-flash").await;
    let recovered = claim(&app, &token, worker, 1).await;
    let (payload, _run_id) = claimed_run_task(&recovered);
    assert_eq!(payload.task.title, "Missing agent model task");
    assert_eq!(
        payload.agent_model.as_deref(),
        Some("deepseek/deepseek-flash")
    );
    let (state, attempts, runs) = task_state(&app.pool, agent_task).await;
    assert_eq!(state, "running");
    assert_eq!(attempts, 1);
    assert_eq!(runs, 1);

    // Release the programmer desk before testing the next programmer claim.
    p7_03_support::cancel_running_task(&app, &session, available_task).await;
    // Missing independent reviewer configuration also pauses only that task; work in the second
    // project with an explicit reviewer override is claimed in the same call.
    sqlx::query("DELETE FROM instance_role_model_defaults WHERE role_key = 'reviewer'")
        .execute(&app.pool)
        .await
        .expect("delete reviewer default");
    let reviewer_task = queue_task(
        &app,
        project,
        owner,
        "programmer",
        "Missing reviewer model task",
        7,
        now,
    )
    .await;
    let other_task = queue_task(
        &app,
        other_project,
        owner,
        "programmer",
        "Reviewer override available task",
        4,
        now,
    )
    .await;
    let (payload, _run_id) = claimed_run_task(&claim(&app, &token, worker, 1).await);
    assert_eq!(payload.task.title, "Reviewer override available task");
    assert_eq!(
        payload.reviewer_model.as_deref(),
        Some("openai/gpt-6.3-astra")
    );
    let (state, attempts, runs) = task_state(&app.pool, reviewer_task).await;
    assert_eq!(state, "ready");
    assert_eq!(attempts, 0);
    assert_eq!(runs, 0);
    let (state, attempts, runs) = task_state(&app.pool, other_task).await;
    assert_eq!(state, "running");
    assert_eq!(attempts, 1);
    assert_eq!(runs, 1);
    let reviewer_pause: (
        String,
        String,
        String,
        Option<String>,
        Option<String>,
        String,
    ) = sqlx::query_as(
        "SELECT status, role_key, reason, required_model, reviewer_model, role_name \
         FROM model_availability_pauses WHERE task_id = $1",
    )
    .bind(reviewer_task)
    .fetch_one(&app.pool)
    .await
    .expect("reviewer missing pause");
    assert_eq!(
        reviewer_pause,
        (
            "active".to_owned(),
            "reviewer".to_owned(),
            "reviewer_model_missing".to_owned(),
            None,
            None,
            "Reviewer".to_owned(),
        ),
        "missing reviewer metadata must not attribute the agent model snapshot to the reviewer"
    );
    let reviewer_pause_api = availability(&app, &session, project, false).await;
    let missing_reviewer_view = reviewer_pause_api["items"]
        .as_array()
        .expect("pause items")
        .iter()
        .find(|item| item["task_id"] == reviewer_task.to_string())
        .expect("missing reviewer pause view");
    assert_eq!(missing_reviewer_view["role_key"], "reviewer");
    assert_eq!(missing_reviewer_view["reason"], "reviewer_model_missing");
    assert!(missing_reviewer_view.get("required_model").is_none());
    assert!(missing_reviewer_view.get("reviewer_model").is_none());
    let missing_reviewer_audit: Option<String> = sqlx::query_scalar(
        "SELECT metadata->>'reviewer_model' FROM audit_events \
         WHERE project_id = $1 AND action = 'model.availability.paused' \
           AND metadata->>'task_id' = $2 ORDER BY seq DESC LIMIT 1",
    )
    .bind(project)
    .bind(reviewer_task.to_string())
    .fetch_one(&app.pool)
    .await
    .expect("missing reviewer audit metadata");
    assert_eq!(missing_reviewer_audit, None);
    let review_warning = notifications(&app, &session)
        .await
        .into_iter()
        .find(|item| {
            item["title"]
                .as_str()
                .is_some_and(|title| title.contains("Reviewer"))
        })
        .expect("reviewer missing warning mentions role");
    assert!(
        review_warning["title"]
            .as_str()
            .expect("title")
            .contains("WSL Missing-config Worker")
    );
    assert!(
        review_warning["summary"]
            .as_str()
            .expect("summary")
            .contains("missing model configuration")
    );

    // Restore reviewer default and recover safely with a single attempt.
    patch_model_defaults(&app, &session, "reviewer", "openai/gpt-6.3-astra").await;
    let recovered = claim(&app, &token, worker, 1).await;
    let (payload, _run_id) = claimed_run_task(&recovered);
    assert_eq!(payload.task.title, "Missing reviewer model task");
    assert_eq!(
        payload.reviewer_model.as_deref(),
        Some("openai/gpt-6.3-astra#high")
    );
    let (state, attempts, runs) = task_state(&app.pool, reviewer_task).await;
    assert_eq!(state, "running");
    assert_eq!(attempts, 1);
    assert_eq!(runs, 1);
}

#[tokio::test]
async fn two_teams_sharing_role_key_scope_snapshots_and_warnings_to_resolved_agents() {
    let Some(db) = migrated_test_db_or_skip("ats12_two_teams_role_key_scope").await else {
        return;
    };
    let now = dt("2026-11-06T09:00:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "ats12-owner-teams@example.test", "owner").await;
    let project = seed_project(&app.pool, "ats12-teams", "AT-S12 Two Teams", owner).await;
    let session = login(&app, "ats12-owner-teams@example.test").await;
    let alpha_team = default_team_id(&app, &session, project).await;

    let beta_team_response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/teams"),
        session.mutation_headers(),
        Some(&json!({"name": "Operations"})),
    )
    .await;
    assert_eq!(
        beta_team_response.status,
        StatusCode::OK,
        "{}",
        beta_team_response.text
    );
    let beta_team = Uuid::parse_str(
        beta_team_response.body["id"]
            .as_str()
            .expect("Operations team id"),
    )
    .expect("Operations team uuid");
    assert_ne!(alpha_team, beta_team);

    // Two teams share the same custom role key with different team-scoped models.
    let role_key = "release_builder";
    let alpha_role = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/roles"),
        session.mutation_headers(),
        Some(&json!({
            "key": role_key,
            "name": "Release Builder",
            "team_id": alpha_team,
            "model": "openai/alpha-only"
        })),
    )
    .await;
    assert_eq!(alpha_role.status, StatusCode::OK, "{}", alpha_role.text);
    let beta_role = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/roles"),
        session.mutation_headers(),
        Some(&json!({
            "key": role_key,
            "name": "Release Builder",
            "team_id": beta_team,
            "model": "anthropic/beta-only"
        })),
    )
    .await;
    assert_eq!(beta_role.status, StatusCode::OK, "{}", beta_role.text);

    // One concrete agent per team. Beta has the lower desk index so a task without an explicit
    // team deterministically resolves the Beta agent/team role.
    let alpha_agent = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/agents"),
        session.mutation_headers(),
        Some(&json!({
            "name": "Alpha Release Builder",
            "role_key": role_key,
            "team_id": alpha_team,
            "desk_index": 901
        })),
    )
    .await;
    assert_eq!(alpha_agent.status, StatusCode::OK, "{}", alpha_agent.text);
    assert_eq!(
        alpha_agent.body["effective_model"], "openai/alpha-only",
        "{}",
        alpha_agent.text
    );
    assert_eq!(alpha_agent.body["effective_model_source"], "team_role");
    let alpha_agent_id = alpha_agent.body["id"]
        .as_str()
        .expect("alpha agent id")
        .to_owned();
    let beta_agent = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/agents"),
        session.mutation_headers(),
        Some(&json!({
            "name": "Beta Release Builder",
            "role_key": role_key,
            "team_id": beta_team,
            "desk_index": 900
        })),
    )
    .await;
    assert_eq!(beta_agent.status, StatusCode::OK, "{}", beta_agent.text);
    assert_eq!(
        beta_agent.body["effective_model"], "anthropic/beta-only",
        "{}",
        beta_agent.text
    );
    assert_eq!(beta_agent.body["effective_model_source"], "team_role");
    let beta_agent_id = beta_agent.body["id"]
        .as_str()
        .expect("beta agent id")
        .to_owned();
    let agents = agents_page(&app, &session, project).await;
    assert_eq!(
        agent_item(&agents, "Alpha Release Builder")["effective_model"],
        "openai/alpha-only"
    );
    assert_eq!(
        agent_item(&agents, "Beta Release Builder")["effective_model"],
        "anthropic/beta-only"
    );
    let reviewer_agent_id = agent_item(&agents, "Vera")["id"]
        .as_str()
        .expect("reviewer agent id")
        .to_owned();

    // Worker offers the Beta team model and reviewer default, but not the Alpha team model.
    let worker = seed_worker_with_models(
        &app.pool,
        "ats12-two-teams-worker",
        "WSL Team-scoped Worker",
        Some(&["anthropic/beta-only", "openai/gpt-6.3-astra"]),
    )
    .await;
    let token = worker_token(&app, owner, project, worker).await;

    // Alpha task (created through the API without a team, stamped with the default team) is
    // unavailable; the task without an explicit team resolves the Beta agent/team model.
    let alpha_task = queue_task(
        &app,
        project,
        owner,
        role_key,
        "Alpha team unavailable task",
        20,
        now,
    )
    .await;
    let no_team_task = queue_task(
        &app,
        project,
        owner,
        role_key,
        "No-team resolved Beta task",
        10,
        now,
    )
    .await;
    sqlx::query("UPDATE tasks SET team_id = NULL WHERE id = $1")
        .bind(no_team_task)
        .execute(&app.pool)
        .await
        .expect("clear explicit task team");

    // One claim call pauses only the Alpha task and still claims the no-team Beta task.
    let (payload, beta_run) = claimed_run_task(&claim(&app, &token, worker, 10).await);
    assert_eq!(payload.task.title, "No-team resolved Beta task");
    assert_eq!(payload.agent_model.as_deref(), Some("anthropic/beta-only"));
    assert_eq!(
        payload.reviewer_model.as_deref(),
        Some("openai/gpt-6.3-astra#high")
    );
    let (alpha_state, alpha_attempts, alpha_runs) = task_state(&app.pool, alpha_task).await;
    assert_eq!(alpha_state, "ready");
    assert_eq!(alpha_attempts, 0, "paused work must not consume an attempt");
    assert_eq!(alpha_runs, 0, "paused work must not create a run");
    let (beta_state, beta_attempts, beta_runs) = task_state(&app.pool, no_team_task).await;
    assert_eq!(beta_state, "running");
    assert_eq!(beta_attempts, 1);
    assert_eq!(beta_runs, 1);

    // The run snapshot is attributed only to the resolved Beta agent/team (and the resolved
    // reviewer agent/team for the independent review snapshot).
    let run_snapshot = run_view(&app, &session, beta_run).await;
    assert_eq!(run_snapshot["agent_model"], "anthropic/beta-only");
    assert_eq!(run_snapshot["agent_model_source"], "team_role");
    assert_eq!(run_snapshot["agent_id"], beta_agent_id);
    assert_eq!(run_snapshot["agent_team_id"], beta_team.to_string());
    assert_eq!(run_snapshot["reviewer_model"], "openai/gpt-6.3-astra#high");
    assert_eq!(run_snapshot["reviewer_model_source"], "global_default");
    assert_eq!(run_snapshot["reviewer_agent_id"], reviewer_agent_id);
    assert_eq!(run_snapshot["reviewer_team_id"], alpha_team.to_string());
    assert_ne!(run_snapshot["agent_id"], alpha_agent_id);
    let task_runs = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{no_team_task}/runs"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(task_runs.status, StatusCode::OK, "{}", task_runs.text);
    let listed = &task_runs.body["items"].as_array().expect("task runs")[0];
    assert_eq!(listed["id"], beta_run.to_string());
    assert_eq!(listed["agent_id"], beta_agent_id);
    assert_eq!(listed["agent_team_id"], beta_team.to_string());
    assert_eq!(listed["reviewer_agent_id"], reviewer_agent_id);
    assert_eq!(listed["reviewer_team_id"], alpha_team.to_string());
    let stored_run: StoredScopedRun = sqlx::query_as(
        "SELECT agent_model, agent_model_source, agent_id, agent_team_id, \
                reviewer_agent_id, reviewer_team_id FROM runs WHERE id = $1",
    )
    .bind(beta_run)
    .fetch_one(&app.pool)
    .await
    .expect("stored scoped run snapshot");
    assert_eq!(
        stored_run,
        (
            Some("anthropic/beta-only".to_owned()),
            Some("team_role".to_owned()),
            Uuid::parse_str(&beta_agent_id).ok(),
            Some(beta_team),
            Uuid::parse_str(&reviewer_agent_id).ok(),
            Some(alpha_team),
        )
    );

    // Only the Alpha team/agent pause is recorded and warned about.
    let pause_list = availability(&app, &session, project, false).await;
    let items = pause_list["items"].as_array().expect("pause items");
    assert_eq!(items.len(), 1, "pause list: {pause_list}");
    let pause = &items[0];
    assert_eq!(pause["task_id"], alpha_task.to_string());
    assert_eq!(pause["role_key"], role_key);
    assert_eq!(pause["role_name"], "Release Builder");
    assert_eq!(pause["worker_name"], "WSL Team-scoped Worker");
    assert_eq!(pause["required_model"], "openai/alpha-only");
    assert_eq!(pause["reason"], "agent_model_not_offered");
    assert_eq!(pause["team_id"], alpha_team.to_string());
    assert_eq!(pause["agent_id"], alpha_agent_id);
    assert_ne!(pause["agent_id"], beta_agent_id);
    // Even an owner must see only the tasks and snapshots in the credential's team.
    for (team, expected_count) in [(beta_team, 0), (alpha_team, 1)] {
        let token = generate_token(TokenKind::Pat).unwrap();
        TokenRepository::new(app.pool.clone())
            .create_pat(&NewPat {
                id: Uuid::now_v7(),
                account_id: owner,
                name: format!("Availability {team}"),
                token_hash: token.token_hash,
                token_prefix: token.token_prefix,
                scopes: vec![Scope::parse("project:read").unwrap()],
                project_ids: vec![project],
                team_ids: vec![team],
                read_only: true,
                expires_at: None,
                created_at: now,
            })
            .await
            .unwrap();
        for suffix in ["", "?include_resolved=true"] {
            let response = send(
                &app,
                Method::GET,
                &format!("/api/v1/projects/{project}/model-availability{suffix}"),
                bearer_headers(&token.token),
                None,
            )
            .await;
            assert_eq!(response.status, StatusCode::OK, "{}", response.text);
            assert_eq!(
                response.body["items"].as_array().unwrap().len(),
                expected_count
            );
            if team == beta_team {
                assert!(!response.text.contains("alpha-only"));
                assert!(!response.text.contains(&alpha_task.to_string()));
            }
        }
    }
    let stored_pause: (
        String,
        Option<Uuid>,
        Option<Uuid>,
        Option<String>,
        Option<Uuid>,
    ) = sqlx::query_as(
        "SELECT status, team_id, agent_id, required_model, worker_id \
         FROM model_availability_pauses WHERE task_id = $1",
    )
    .bind(alpha_task)
    .fetch_one(&app.pool)
    .await
    .expect("stored scoped pause");
    assert_eq!(
        stored_pause,
        (
            "active".to_owned(),
            Some(alpha_team),
            Uuid::parse_str(&alpha_agent_id).ok(),
            Some("openai/alpha-only".to_owned()),
            Some(worker),
        )
    );
    let notes = notifications(&app, &session).await;
    let warning = notes
        .iter()
        .find(|item| {
            item["title"]
                .as_str()
                .is_some_and(|title| title.contains("Release Builder"))
        })
        .unwrap_or_else(|| panic!("missing scoped warning notification: {notes:?}"));
    let title = warning["title"].as_str().expect("warning title");
    let summary = warning["summary"].as_str().expect("warning summary");
    assert!(title.contains("Release Builder"), "title: {title}");
    assert!(title.contains("WSL Team-scoped Worker"), "title: {title}");
    assert!(summary.contains("openai/alpha-only"), "summary: {summary}");
    assert!(
        summary.contains("no attempt was consumed"),
        "summary: {summary}"
    );

    // Remediation: offer the Alpha model on the worker; only the paused task recovers and the
    // earlier no-team Beta run snapshot remains unchanged.
    let capabilities = json!({
        "command_kinds": ["run_task"],
        "sandboxes": ["process"],
        "toolchains": [],
        "renderers": [],
        "opencode": {
            "version": "0.15.2",
            "models": [
                "anthropic/beta-only",
                "openai/alpha-only",
                "openai/gpt-6.3-astra"
            ]
        }
    });
    sqlx::query("UPDATE workers SET capabilities = $2, updated_at = $3 WHERE id = $1")
        .bind(worker)
        .bind(capabilities)
        .bind(now)
        .execute(&app.pool)
        .await
        .expect("remedy worker model catalog");
    let (recovered_payload, recovered_run) =
        claimed_run_task(&claim(&app, &token, worker, 10).await);
    assert_eq!(recovered_payload.task.title, "Alpha team unavailable task");
    assert_eq!(
        recovered_payload.agent_model.as_deref(),
        Some("openai/alpha-only")
    );
    let recovered_snapshot = run_view(&app, &session, recovered_run).await;
    assert_eq!(recovered_snapshot["agent_model"], "openai/alpha-only");
    assert_eq!(recovered_snapshot["agent_model_source"], "team_role");
    assert_eq!(recovered_snapshot["agent_id"], alpha_agent_id);
    assert_eq!(recovered_snapshot["agent_team_id"], alpha_team.to_string());
    let (alpha_state, alpha_attempts, alpha_runs) = task_state(&app.pool, alpha_task).await;
    assert_eq!(alpha_state, "running");
    assert_eq!(
        alpha_attempts, 1,
        "recovery starts once without consuming extra attempts"
    );
    assert_eq!(alpha_runs, 1);
    let beta_after = run_view(&app, &session, beta_run).await;
    assert_eq!(beta_after["agent_id"], beta_agent_id);
    assert_eq!(beta_after["agent_team_id"], beta_team.to_string());
    assert_eq!(beta_after["agent_model"], "anthropic/beta-only");
    let active_after = availability(&app, &session, project, false).await;
    assert_eq!(active_after["items"].as_array().expect("items").len(), 0);
    let history = availability(&app, &session, project, true).await;
    let resolved = history["items"]
        .as_array()
        .expect("history")
        .iter()
        .find(|item| item["task_id"] == alpha_task.to_string())
        .expect("resolved pause");
    assert_eq!(resolved["status"], "resolved");
    assert_eq!(resolved["team_id"], alpha_team.to_string());
    assert_eq!(resolved["agent_id"], alpha_agent_id);
}

#[tokio::test]
async fn migration_0079_is_idempotent_and_preserves_run_model_snapshots() {
    let Some(db) = migrated_test_db_or_skip("ats12_migration_0079").await else {
        return;
    };
    let owner = seed_account(db.pool(), "ats12-mig@example.test", "owner").await;
    let project = seed_project(db.pool(), "ats12-mig", "AT-S12 Migration", owner).await;
    let task_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, kind, status, priority) \
         VALUES ($1, $2, 'Migration task', 'implementation', 'ready', 1)",
    )
    .bind(task_id)
    .bind(project)
    .execute(db.pool())
    .await
    .expect("insert task");
    let run_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status, agent_model, \
         agent_model_source, reviewer_model, reviewer_model_source) \
         VALUES ($1, $2, 1, 'running', 'deepseek/deepseek-flash', 'global_default', \
                 'openai/gpt-6.3-astra#high', 'global_default')",
    )
    .bind(run_id)
    .bind(task_id)
    .execute(db.pool())
    .await
    .expect("insert run with snapshot");
    let migration = include_str!("../migrations/0079_model_availability_and_run_models.sql");
    sqlx::raw_sql(migration)
        .execute(db.pool())
        .await
        .expect("reapply 0079 once");
    sqlx::raw_sql(migration)
        .execute(db.pool())
        .await
        .expect("reapply 0079 twice");
    let stored: (
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    ) = sqlx::query_as(
        "SELECT agent_model, agent_model_source, reviewer_model, reviewer_model_source \
             FROM runs WHERE id = $1",
    )
    .bind(run_id)
    .fetch_one(db.pool())
    .await
    .expect("run snapshot survives reapply");
    assert_eq!(
        stored,
        (
            Some("deepseek/deepseek-flash".to_owned()),
            Some("global_default".to_owned()),
            Some("openai/gpt-6.3-astra#high".to_owned()),
            Some("global_default".to_owned()),
        )
    );
    let pause_table: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('public.model_availability_pauses')::text")
            .fetch_one(db.pool())
            .await
            .expect("pause table exists");
    assert_eq!(pause_table.as_deref(), Some("model_availability_pauses"));
    let migration_0080 = include_str!("../migrations/0080_model_snapshot_and_pause_scope.sql");
    sqlx::raw_sql(migration_0080)
        .execute(db.pool())
        .await
        .expect("apply 0080 once");
    sqlx::raw_sql(migration_0080)
        .execute(db.pool())
        .await
        .expect("reapply 0080 twice");
    let scope_columns: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.columns \
         WHERE table_schema = 'public' AND ((table_name = 'runs' AND column_name IN ( \
             'agent_id', 'agent_team_id', 'reviewer_agent_id', 'reviewer_team_id')) \
           OR (table_name = 'model_availability_pauses' AND column_name IN ('team_id', 'agent_id')))",
    )
    .fetch_one(db.pool())
    .await
    .expect("scope columns exist");
    assert_eq!(scope_columns, 6);
}

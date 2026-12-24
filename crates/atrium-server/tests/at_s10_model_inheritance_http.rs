//! AT-S10 unified model selection across agent -> team role -> project role -> global role default
//! for two isolated projects (Atria and ORCHID), including exception clearing, global changes
//! without overwriting exceptions, `reviewer_model` propagation, ongoing-run stability and
//! fail-closed handling of missing/invalid prescribed models.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::single_match_else
)]

#[path = "at_s10_worker_support/mod.rs"]
mod at_s10_worker_support;
#[path = "p7_03_support/mod.rs"]
mod p7_03_support;
#[path = "support/mod.rs"]
mod support;

use at_s10_worker_support::WorkerDispatchHarness;
use atrium_contracts::ids::WorkerId;
use atrium_contracts::validation::Validate;
use atrium_contracts::worker::{
    ClaimRequest, ClaimResponse, CommandKind, CommandPayload, RunTaskPayload,
};
use atrium_server::queue::{CreateTaskInput, QueueActor, QueueService, QueueTaskRequest};
use axum::http::{HeaderName, HeaderValue, Method, StatusCode};
use p7_03_support::{
    TestApp, bearer_headers, create_agent_token, login, seed_account, seed_project, seed_worker,
    send, send_json,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use support::db::migrated_test_db_or_skip;

const ENDPOINT: &str = "/api/v1/settings/model-defaults";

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

fn role_item_for_team<'a>(body: &'a Value, key: &str, team_id: &str) -> &'a Value {
    body["items"]
        .as_array()
        .expect("role items")
        .iter()
        .find(|item| item["key"] == key && item["team_id"].as_str() == Some(team_id))
        .unwrap_or_else(|| panic!("missing team role {key}/{team_id} in {body}"))
}

fn agent_item<'a>(body: &'a Value, name: &str) -> &'a Value {
    body["items"]
        .as_array()
        .expect("agent items")
        .iter()
        .find(|item| item["name"] == name)
        .unwrap_or_else(|| panic!("missing agent {name} in {body}"))
}

async fn default_team_id(app: &TestApp, session: &p7_03_support::Session, project: Uuid) -> Uuid {
    let teams = send(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/teams?limit=100"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(teams.status, StatusCode::OK, "{}", teams.text);
    teams.body["items"]
        .as_array()
        .expect("team items")
        .iter()
        .find(|item| item["is_default"] == true)
        .and_then(|item| item["id"].as_str())
        .and_then(|raw| Uuid::parse_str(raw).ok())
        .expect("default team id")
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

async fn patch_role(
    app: &TestApp,
    session: &p7_03_support::Session,
    project: Uuid,
    role_id: &str,
    body: Value,
) -> p7_03_support::TestResponse {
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
) -> p7_03_support::TestResponse {
    send_json(
        app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/agents/{agent_id}"),
        session.mutation_headers(),
        Some(&body),
    )
    .await
}

fn assert_effective(
    item: &Value,
    full: &str,
    base: &str,
    variant: Option<&str>,
    source: &str,
    context: &str,
) {
    assert_eq!(item["effective_model"], full, "{context}: {item}");
    assert_eq!(item["effective_model_name"], base, "{context}: {item}");
    assert_eq!(item["effective_model_source"], source, "{context}: {item}");
    assert_eq!(item["effective_source"], source, "{context}: {item}");
    match variant {
        Some(variant) => {
            assert_eq!(item["effective_variant"], variant, "{context}: {item}");
            assert_eq!(
                item["effective_model_variant"], variant,
                "{context}: {item}"
            );
        }
        None => {
            assert!(item.get("effective_variant").is_none(), "{context}: {item}");
            assert!(
                item.get("effective_model_variant").is_none(),
                "{context}: {item}"
            );
        }
    }
}

async fn queue_task(
    app: &TestApp,
    project_id: Uuid,
    owner: Uuid,
    role_key: &str,
    title: &str,
    now: OffsetDateTime,
) -> Uuid {
    let service = QueueService::new(app.pool.clone());
    let task = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id,
            parent_id: None,
            title: title.to_owned(),
            description: Some("AT-S10 model inheritance task".to_owned()),
            kind: atrium_core::TaskKind::Implementation,
            priority: 5,
            role_key: Some(role_key.to_owned()),
            acceptance_criteria: Some("Payload carries effective models.".to_owned()),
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

async fn new_worker_token(app: &TestApp, owner: Uuid, project: Uuid, key: &str) -> (Uuid, String) {
    let worker = seed_worker(&app.pool, key).await;
    let (token, _) = create_agent_token(
        &app.pool,
        owner,
        &[project],
        &["worker:claim"],
        Some(worker),
    )
    .await;
    (worker, token)
}

async fn claim_payload(app: &TestApp, token: &str, worker_id: Uuid) -> RunTaskPayload {
    let mut headers = bearer_headers(token);
    headers.insert(
        HeaderName::from_static("x-atrium-protocol"),
        HeaderValue::from_static("1"),
    );
    let body = serde_json::to_value(ClaimRequest {
        worker_id: WorkerId::from_uuid(worker_id),
        available_slots: 1,
        supported_kinds: vec![CommandKind::RunTask],
        wait_ms: 0,
    })
    .expect("claim body");
    let response = send_json(
        app,
        Method::POST,
        "/api/v1/worker/commands/claim",
        headers,
        Some(&body),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let parsed: ClaimResponse = serde_json::from_value(response.body).expect("claim response");
    match parsed.command.payload {
        CommandPayload::RunTask(payload) => payload,
        other => panic!("expected run_task payload, got {other:?}"),
    }
}

#[tokio::test]
async fn two_isolated_projects_resolve_all_layers_and_clear_exceptions() {
    let Some(db) = migrated_test_db_or_skip("ats10_layers_two_projects").await else {
        return;
    };
    let now = dt("2026-10-01T09:00:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "ats10-owner@example.test", "owner").await;
    let atria = seed_project(&app.pool, "atria", "Atria", owner).await;
    let orchid = seed_project(&app.pool, "orchid", "ORCHID", owner).await;
    let session = login(&app, "ats10-owner@example.test").await;
    let orchid_team = default_team_id(&app, &session, orchid).await;
    let orchid_team_text = orchid_team.to_string();

    // Initial state: ORCHID reviewer without exception inherits Astra High; programmer/QA Flash.
    let orchid_roles = roles_page(&app, &session, orchid).await;
    assert_effective(
        role_item(&orchid_roles, "reviewer"),
        "openai/gpt-6.3-astra#high",
        "openai/gpt-6.3-astra",
        Some("high"),
        "global_default",
        "ORCHID reviewer initial",
    );
    assert_effective(
        role_item(&orchid_roles, "programmer"),
        "deepseek/deepseek-flash",
        "deepseek/deepseek-flash",
        None,
        "global_default",
        "ORCHID programmer initial",
    );
    assert_effective(
        role_item(&orchid_roles, "qa"),
        "deepseek/deepseek-flash",
        "deepseek/deepseek-flash",
        None,
        "global_default",
        "ORCHID qa initial",
    );
    let orchid_agents = agents_page(&app, &session, orchid).await;
    assert_effective(
        agent_item(&orchid_agents, "Vera"),
        "openai/gpt-6.3-astra#high",
        "openai/gpt-6.3-astra",
        Some("high"),
        "global_default",
        "ORCHID Vera initial",
    );
    assert_effective(
        agent_item(&orchid_agents, "Milo"),
        "deepseek/deepseek-flash",
        "deepseek/deepseek-flash",
        None,
        "global_default",
        "ORCHID Milo initial",
    );
    assert_effective(
        agent_item(&orchid_agents, "Quinn"),
        "deepseek/deepseek-flash",
        "deepseek/deepseek-flash",
        None,
        "global_default",
        "ORCHID Quinn initial",
    );

    // Atria project-role exception is isolated from ORCHID.
    let atria_roles = roles_page(&app, &session, atria).await;
    let atria_reviewer_id = role_item(&atria_roles, "reviewer")["id"]
        .as_str()
        .expect("Atria reviewer id")
        .to_owned();
    let atria_patch = patch_role(
        &app,
        &session,
        atria,
        &atria_reviewer_id,
        json!({"model": "anthropic/claude-atria", "variant": "high", "expected_revision": 1}),
    )
    .await;
    assert_eq!(atria_patch.status, StatusCode::OK, "{}", atria_patch.text);
    assert_effective(
        &atria_patch.body,
        "anthropic/claude-atria#high",
        "anthropic/claude-atria",
        Some("high"),
        "project_role",
        "Atria reviewer project override",
    );
    let orchid_after_atria = roles_page(&app, &session, orchid).await;
    assert_effective(
        role_item(&orchid_after_atria, "reviewer"),
        "openai/gpt-6.3-astra#high",
        "openai/gpt-6.3-astra",
        Some("high"),
        "global_default",
        "ORCHID reviewer isolated from Atria override",
    );

    // ORCHID project role override.
    let orchid_reviewer_id = role_item(&orchid_roles, "reviewer")["id"]
        .as_str()
        .expect("ORCHID reviewer id")
        .to_owned();
    let project_patch = patch_role(
        &app,
        &session,
        orchid,
        &orchid_reviewer_id,
        json!({"model": "anthropic/claude-project", "variant": "max", "expected_revision": 1}),
    )
    .await;
    assert_eq!(
        project_patch.status,
        StatusCode::OK,
        "{}",
        project_patch.text
    );
    assert_effective(
        &project_patch.body,
        "anthropic/claude-project#max",
        "anthropic/claude-project",
        Some("max"),
        "project_role",
        "ORCHID reviewer project override",
    );
    let orchid_agents = agents_page(&app, &session, orchid).await;
    assert_effective(
        agent_item(&orchid_agents, "Vera"),
        "anthropic/claude-project#max",
        "anthropic/claude-project",
        Some("max"),
        "project_role",
        "ORCHID Vera inherits project role",
    );

    // ORCHID team role override with the same canonical key coexists with the project role.
    let team_role = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{orchid}/roles"),
        session.mutation_headers(),
        Some(&json!({
            "key": "reviewer",
            "name": "ORCHID Team Reviewer",
            "team_id": orchid_team,
            "model": "google/gemini-team",
            "variant": "low"
        })),
    )
    .await;
    assert_eq!(team_role.status, StatusCode::OK, "{}", team_role.text);
    assert_eq!(team_role.body["team_id"], orchid_team_text);
    assert_effective(
        &team_role.body,
        "google/gemini-team#low",
        "google/gemini-team",
        Some("low"),
        "team_role",
        "ORCHID team reviewer role",
    );
    let team_role_id = team_role.body["id"]
        .as_str()
        .expect("team role id")
        .to_owned();
    let orchid_roles = roles_page(&app, &session, orchid).await;
    assert_effective(
        role_item_for_team(&orchid_roles, "reviewer", &orchid_team_text),
        "google/gemini-team#low",
        "google/gemini-team",
        Some("low"),
        "team_role",
        "ORCHID team reviewer role view",
    );
    assert_effective(
        role_item(&orchid_roles, "reviewer"),
        "anthropic/claude-project#max",
        "anthropic/claude-project",
        Some("max"),
        "project_role",
        "ORCHID shared reviewer role still project override",
    );
    let orchid_agents = agents_page(&app, &session, orchid).await;
    assert_effective(
        agent_item(&orchid_agents, "Vera"),
        "google/gemini-team#low",
        "google/gemini-team",
        Some("low"),
        "team_role",
        "ORCHID Vera inherits team role",
    );

    // Agent override wins over team role.
    let vera_id = agent_item(&orchid_agents, "Vera")["id"]
        .as_str()
        .expect("Vera id")
        .to_owned();
    let agent_patch = patch_agent(
        &app,
        &session,
        orchid,
        &vera_id,
        json!({"model": "deepseek/deepseek-agent", "variant": "low", "expected_revision": 1}),
    )
    .await;
    assert_eq!(agent_patch.status, StatusCode::OK, "{}", agent_patch.text);
    assert_effective(
        &agent_patch.body,
        "deepseek/deepseek-agent#low",
        "deepseek/deepseek-agent",
        Some("low"),
        "agent",
        "ORCHID Vera agent override",
    );

    // Clearing each exception falls through to the next configured layer.
    let clear_agent = patch_agent(&app, &session, orchid, &vera_id, json!({"model": null})).await;
    assert_eq!(clear_agent.status, StatusCode::OK, "{}", clear_agent.text);
    assert_effective(
        &clear_agent.body,
        "google/gemini-team#low",
        "google/gemini-team",
        Some("low"),
        "team_role",
        "clear agent falls to team role",
    );
    let clear_team = patch_role(
        &app,
        &session,
        orchid,
        &team_role_id,
        json!({"model": null, "expected_revision": 1}),
    )
    .await;
    assert_eq!(clear_team.status, StatusCode::OK, "{}", clear_team.text);
    assert_effective(
        &clear_team.body,
        "anthropic/claude-project#max",
        "anthropic/claude-project",
        Some("max"),
        "project_role",
        "clear team role falls to project role",
    );
    let orchid_agents = agents_page(&app, &session, orchid).await;
    assert_effective(
        agent_item(&orchid_agents, "Vera"),
        "anthropic/claude-project#max",
        "anthropic/claude-project",
        Some("max"),
        "project_role",
        "Vera after team role cleared",
    );
    let clear_project = patch_role(
        &app,
        &session,
        orchid,
        &orchid_reviewer_id,
        json!({"model": null, "expected_revision": 1}),
    )
    .await;
    assert_eq!(
        clear_project.status,
        StatusCode::OK,
        "{}",
        clear_project.text
    );
    assert_effective(
        &clear_project.body,
        "openai/gpt-6.3-astra#high",
        "openai/gpt-6.3-astra",
        Some("high"),
        "global_default",
        "clear project role falls to global default",
    );
    let orchid_agents = agents_page(&app, &session, orchid).await;
    assert_effective(
        agent_item(&orchid_agents, "Vera"),
        "openai/gpt-6.3-astra#high",
        "openai/gpt-6.3-astra",
        Some("high"),
        "global_default",
        "ORCHID reviewer without exception inherits Astra High again",
    );
    let stored: (Option<String>, Option<String>) = sqlx::query_as(
        "SELECT (SELECT model FROM roles WHERE project_id = $1 AND key = 'reviewer' AND team_id IS NULL), \
                (SELECT model FROM agent_instances WHERE project_id = $1 AND name = 'Vera')",
    )
    .bind(orchid)
    .fetch_one(&app.pool)
    .await
    .expect("stored reviewer models");
    assert_eq!(stored, (None, None));

    // Atria remains isolated with its explicit exception.
    let atria_roles_after = roles_page(&app, &session, atria).await;
    assert_effective(
        role_item(&atria_roles_after, "reviewer"),
        "anthropic/claude-atria#high",
        "anthropic/claude-atria",
        Some("high"),
        "project_role",
        "Atria reviewer exception remains isolated",
    );
}

#[tokio::test]
async fn global_change_keeps_exceptions_and_new_runs_use_new_models_while_running_stays_stable() {
    let Some(db) = migrated_test_db_or_skip("ats10_global_change_stability").await else {
        return;
    };
    let now = dt("2026-10-02T09:00:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "ats10-owner2@example.test", "owner").await;
    let atria = seed_project(&app.pool, "atria", "Atria", owner).await;
    let orchid = seed_project(&app.pool, "orchid", "ORCHID", owner).await;
    sqlx::query("UPDATE projects SET verify_command = 'echo verify-ok' WHERE id = $1")
        .bind(orchid)
        .execute(&app.pool)
        .await
        .expect("set project verify command for worker dispatch");
    let session = login(&app, "ats10-owner2@example.test").await;
    let orchid_team = default_team_id(&app, &session, orchid).await;

    // ORCHID reviewer without exception inherits Astra High; programmer/QA Flash in payloads.
    let (worker0, token0) = new_worker_token(&app, owner, orchid, "ats10-w0").await;
    let initial_task = queue_task(
        &app,
        orchid,
        owner,
        "programmer",
        "Initial inheritance",
        now,
    )
    .await;
    let payload_initial = claim_payload(&app, &token0, worker0).await;
    assert_eq!(
        payload_initial.agent_model.as_deref(),
        Some("deepseek/deepseek-flash")
    );
    assert_eq!(
        payload_initial.reviewer_model.as_deref(),
        Some("openai/gpt-6.3-astra#high")
    );

    p7_03_support::cancel_running_task(&app, &session, initial_task).await;

    // Configure exceptions at project role, team role and agent levels.
    let orchid_roles = roles_page(&app, &session, orchid).await;
    let programmer_role_id = role_item(&orchid_roles, "programmer")["id"]
        .as_str()
        .expect("programmer role id")
        .to_owned();
    let qa_role_id = role_item(&orchid_roles, "qa")["id"]
        .as_str()
        .expect("qa role id")
        .to_owned();
    assert_eq!(qa_role_id.len(), 36);
    let programmer_patch = patch_role(
        &app,
        &session,
        orchid,
        &programmer_role_id,
        json!({"model": "anthropic/claude-programmer#max", "expected_revision": 1}),
    )
    .await;
    assert_eq!(
        programmer_patch.status,
        StatusCode::OK,
        "{}",
        programmer_patch.text
    );
    let qa_team_role = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{orchid}/roles"),
        session.mutation_headers(),
        Some(&json!({
            "key": "qa",
            "name": "ORCHID Team QA",
            "team_id": orchid_team,
            "model": "google/gemini-qa",
            "variant": "low"
        })),
    )
    .await;
    assert_eq!(qa_team_role.status, StatusCode::OK, "{}", qa_team_role.text);
    let orchid_agents = agents_page(&app, &session, orchid).await;
    let milo_id = agent_item(&orchid_agents, "Milo")["id"]
        .as_str()
        .expect("Milo id")
        .to_owned();
    let quinn_id = agent_item(&orchid_agents, "Quinn")["id"]
        .as_str()
        .expect("Quinn id")
        .to_owned();
    let milo_patch = patch_agent(
        &app,
        &session,
        orchid,
        &milo_id,
        json!({"model": "deepseek/milo-agent", "variant": "low"}),
    )
    .await;
    assert_eq!(milo_patch.status, StatusCode::OK, "{}", milo_patch.text);
    let quinn_patch = patch_agent(
        &app,
        &session,
        orchid,
        &quinn_id,
        json!({"model": "deepseek/quinn-agent"}),
    )
    .await;
    assert_eq!(quinn_patch.status, StatusCode::OK, "{}", quinn_patch.text);

    // Change the global defaults: exceptions stay verbatim, non-exceptions follow the new global.
    let put = send_json(
        &app,
        Method::PUT,
        ENDPOINT,
        session.mutation_headers(),
        Some(&json!({
            "expected_revision": 1,
            "roles": {
                "orchestrator": {"model": "openai/gpt-6.3-astra", "variant": "high"},
                "reviewer": {"model": "openai/gpt-7", "variant": "max"},
                "programmer": {"model": "deepseek/deepseek-v5", "variant": "low"},
                "qa": {"model": "deepseek/deepseek-qa", "variant": "medium"}
            }
        })),
    )
    .await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.text);

    let orchid_roles_after = roles_page(&app, &session, orchid).await;
    assert_effective(
        role_item(&orchid_roles_after, "programmer"),
        "anthropic/claude-programmer#max",
        "anthropic/claude-programmer",
        Some("max"),
        "project_role",
        "ORCHID programmer exception preserved after global change",
    );
    assert_effective(
        role_item_for_team(&orchid_roles_after, "qa", &orchid_team.to_string()),
        "google/gemini-qa#low",
        "google/gemini-qa",
        Some("low"),
        "team_role",
        "ORCHID QA team role exception preserved",
    );
    assert_effective(
        role_item(&orchid_roles_after, "reviewer"),
        "openai/gpt-7#max",
        "openai/gpt-7",
        Some("max"),
        "global_default",
        "ORCHID reviewer follows new global",
    );
    let orchid_agents_after = agents_page(&app, &session, orchid).await;
    assert_effective(
        agent_item(&orchid_agents_after, "Milo"),
        "deepseek/milo-agent#low",
        "deepseek/milo-agent",
        Some("low"),
        "agent",
        "Milo agent exception preserved",
    );
    assert_effective(
        agent_item(&orchid_agents_after, "Vera"),
        "openai/gpt-7#max",
        "openai/gpt-7",
        Some("max"),
        "global_default",
        "Vera reviewer follows new global",
    );
    assert_effective(
        agent_item(&orchid_agents_after, "Quinn"),
        "deepseek/quinn-agent",
        "deepseek/quinn-agent",
        None,
        "agent",
        "Quinn agent exception preserved",
    );
    // Persisted exceptions are untouched by global writes.
    let persisted: (Option<String>, Option<String>, Option<String>) = sqlx::query_as(
        "SELECT \
            (SELECT model FROM roles WHERE project_id = $1 AND key = 'programmer' AND team_id IS NULL), \
            (SELECT model FROM agent_instances WHERE project_id = $1 AND name = 'Milo'), \
            (SELECT model FROM roles WHERE project_id = $1 AND key = 'qa' AND team_id = $2)",
    )
    .bind(orchid)
    .bind(orchid_team)
    .fetch_one(&app.pool)
    .await
    .expect("persisted exceptions");
    assert_eq!(
        persisted,
        (
            Some("anthropic/claude-programmer#max".to_owned()),
            Some("deepseek/milo-agent#low".to_owned()),
            Some("google/gemini-qa#low".to_owned()),
        )
    );

    // Atria has no exceptions and inherits the new globals independently.
    let atria_roles = roles_page(&app, &session, atria).await;
    assert_effective(
        role_item(&atria_roles, "reviewer"),
        "openai/gpt-7#max",
        "openai/gpt-7",
        Some("max"),
        "global_default",
        "Atria reviewer follows global",
    );
    assert_effective(
        role_item(&atria_roles, "programmer"),
        "deepseek/deepseek-v5#low",
        "deepseek/deepseek-v5",
        Some("low"),
        "global_default",
        "Atria programmer follows global",
    );
    assert_effective(
        role_item(&atria_roles, "qa"),
        "deepseek/deepseek-qa#medium",
        "deepseek/deepseek-qa",
        Some("medium"),
        "global_default",
        "Atria qa follows global",
    );

    // A new run after the change sees global reviewer and role/agent-specific programmer models.
    let (worker1, token1) = new_worker_token(&app, owner, orchid, "ats10-w1").await;
    let next_task = queue_task(
        &app,
        orchid,
        owner,
        "programmer",
        "Next run after global change",
        now,
    )
    .await;
    let payload_next = claim_payload(&app, &token1, worker1).await;
    assert_eq!(
        payload_next.agent_model.as_deref(),
        Some("deepseek/milo-agent#low")
    );
    assert_eq!(
        payload_next.reviewer_model.as_deref(),
        Some("openai/gpt-7#max")
    );
    assert!(payload_next.validate().is_ok());
    p7_03_support::cancel_running_task(&app, &session, next_task).await;

    // Ongoing run stability: a claimed payload does not change when globals change again, while a
    // subsequent run uses the new values. Explicit exceptions still survive the second change.
    let (worker2, token2) = new_worker_token(&app, owner, orchid, "ats10-w2").await;
    let ongoing_task = queue_task(&app, orchid, owner, "programmer", "Ongoing run", now).await;
    let ongoing = claim_payload(&app, &token2, worker2).await;
    assert_eq!(
        ongoing.agent_model.as_deref(),
        Some("deepseek/milo-agent#low")
    );
    assert_eq!(ongoing.reviewer_model.as_deref(), Some("openai/gpt-7#max"));

    let second_put = send_json(
        &app,
        Method::PUT,
        ENDPOINT,
        session.mutation_headers(),
        Some(&json!({
            "expected_revision": 2,
            "roles": {
                "orchestrator": {"model": "openai/gpt-6.3-astra", "variant": "high"},
                "reviewer": {"model": "openai/gpt-8", "variant": "high"},
                "programmer": {"model": "deepseek/deepseek-v6", "variant": "max"},
                "qa": {"model": "deepseek/deepseek-qa-v2", "variant": "medium"}
            }
        })),
    )
    .await;
    assert_eq!(second_put.status, StatusCode::OK, "{}", second_put.text);

    // The already-claimed payload object is unchanged.
    assert_eq!(
        ongoing.agent_model.as_deref(),
        Some("deepseek/milo-agent#low")
    );
    assert_eq!(ongoing.reviewer_model.as_deref(), Some("openai/gpt-7#max"));

    // Execute that already-claimed payload after the global change: the real worker executor must
    // dispatch the independent reviewer session with the model snapshot captured at claim time
    // (Astra gpt-7 max), not the newly configured global (gpt-8 high).
    let harness = WorkerDispatchHarness::new(orchid);
    let ongoing_dispatch = harness
        .execute_claimed_payload(orchid, ongoing_task, ongoing.clone())
        .await;
    assert!(
        ongoing_dispatch.execution_succeeded,
        "ongoing run execution failed: {:?}",
        ongoing_dispatch.execution_error
    );
    assert_eq!(
        ongoing_dispatch.agent_session_model.as_deref(),
        Some("deepseek/milo-agent#low"),
        "ongoing agent session must use the claimed agent model"
    );
    assert_eq!(
        ongoing_dispatch.reviewer_session_model.as_deref(),
        Some("openai/gpt-7#max"),
        "ongoing independent review must use the claimed reviewer model snapshot"
    );
    assert!(
        ongoing_dispatch
            .reviewer_session_title
            .as_deref()
            .is_some_and(|title| title.ends_with(":reviewer")),
        "unexpected reviewer session title: {:?}",
        ongoing_dispatch.reviewer_session_title
    );
    assert!(
        ongoing_dispatch
            .reviewer_prompt
            .as_deref()
            .is_some_and(|prompt| prompt.contains("read-only reviewer")
                && prompt.contains("=== EVIDENCE ===")),
        "reviewer session did not receive the independent review prompt"
    );

    p7_03_support::cancel_running_task(&app, &session, ongoing_task).await;
    let (worker3, token3) = new_worker_token(&app, owner, orchid, "ats10-w3").await;
    let latest_task = queue_task(
        &app,
        orchid,
        owner,
        "programmer",
        "Run after second change",
        now,
    )
    .await;
    let payload_latest = claim_payload(&app, &token3, worker3).await;
    assert_eq!(
        payload_latest.agent_model.as_deref(),
        Some("deepseek/milo-agent#low")
    );
    assert_eq!(
        payload_latest.reviewer_model.as_deref(),
        Some("openai/gpt-8#high")
    );
    // A new run claimed after the second global change dispatches the new reviewer model to the
    // independent review session while still preserving the programmer agent exception.
    let latest_dispatch = harness
        .execute_claimed_payload(orchid, latest_task, payload_latest.clone())
        .await;
    assert!(
        latest_dispatch.execution_succeeded,
        "latest run execution failed: {:?}",
        latest_dispatch.execution_error
    );
    assert_eq!(
        latest_dispatch.agent_session_model.as_deref(),
        Some("deepseek/milo-agent#low")
    );
    assert_eq!(
        latest_dispatch.reviewer_session_model.as_deref(),
        Some("openai/gpt-8#high"),
        "new run independent review must use the updated global reviewer model"
    );
    let orchid_roles_latest = roles_page(&app, &session, orchid).await;
    assert_effective(
        role_item(&orchid_roles_latest, "programmer"),
        "anthropic/claude-programmer#max",
        "anthropic/claude-programmer",
        Some("max"),
        "project_role",
        "programmer exception still preserved after second global change",
    );
    assert_effective(
        role_item(&orchid_roles_latest, "qa"),
        "deepseek/deepseek-qa-v2#medium",
        "deepseek/deepseek-qa-v2",
        Some("medium"),
        "global_default",
        "ORCHID qa role is not overridden at project level",
    );
}

#[tokio::test]
async fn missing_or_invalid_prescribed_models_fail_without_silent_fallback() {
    let Some(db) = migrated_test_db_or_skip("ats10_missing_prescribed").await else {
        return;
    };
    let now = dt("2026-10-03T09:00:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "ats10-owner3@example.test", "owner").await;
    let orchid = seed_project(&app.pool, "orchid", "ORCHID", owner).await;
    let session = login(&app, "ats10-owner3@example.test").await;

    // Invalid model references are rejected on write with no persisted change.
    let roles = roles_page(&app, &session, orchid).await;
    let reviewer_id = role_item(&roles, "reviewer")["id"]
        .as_str()
        .expect("reviewer id")
        .to_owned();
    for invalid in [
        json!({"model": "not-a-model"}),
        json!({"model": "openai/gpt-7#"}),
        json!({"model": "openai/gpt-7", "variant": "bad variant"}),
    ] {
        let response = patch_role(&app, &session, orchid, &reviewer_id, invalid).await;
        response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
    let stored: Option<String> = sqlx::query_scalar(
        "SELECT model FROM roles WHERE project_id = $1 AND key = 'reviewer' AND team_id IS NULL",
    )
    .bind(orchid)
    .fetch_one(&app.pool)
    .await
    .expect("stored reviewer model");
    assert_eq!(stored, None);

    // A configured but malformed/blank higher-layer setting must fail, not fall through to global.
    sqlx::query("UPDATE roles SET model = '' WHERE project_id = $1 AND key = 'reviewer' AND team_id IS NULL")
        .bind(orchid)
        .execute(&app.pool)
        .await
        .expect("corrupt reviewer role model");
    let response = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{orchid}/roles?limit=100"),
        session.read_headers(),
        None,
    )
    .await;
    response.assert_error(StatusCode::CONFLICT, "conflict");
    sqlx::query("UPDATE roles SET model = NULL WHERE project_id = $1 AND key = 'reviewer' AND team_id IS NULL")
        .bind(orchid)
        .execute(&app.pool)
        .await
        .expect("clear corrupted reviewer role model");

    // A missing canonical global default must not silently pick another model or worker default.
    sqlx::query("DELETE FROM instance_role_model_defaults WHERE role_key = 'qa'")
        .execute(&app.pool)
        .await
        .expect("delete qa global default");
    let response = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{orchid}/agents?limit=100"),
        session.read_headers(),
        None,
    )
    .await;
    response.assert_error(StatusCode::CONFLICT, "conflict");
    let (worker, token) = new_worker_token(&app, owner, orchid, "ats10-missing-w").await;
    queue_task(
        &app,
        orchid,
        owner,
        "qa",
        "QA with missing prescribed model",
        now,
    )
    .await;
    let mut headers = bearer_headers(&token);
    headers.insert(
        HeaderName::from_static("x-atrium-protocol"),
        HeaderValue::from_static("1"),
    );
    let body = serde_json::to_value(ClaimRequest {
        worker_id: WorkerId::from_uuid(worker),
        available_slots: 1,
        supported_kinds: vec![CommandKind::RunTask],
        wait_ms: 0,
    })
    .expect("claim body");
    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/commands/claim",
        headers,
        Some(&body),
    )
    .await;
    assert_eq!(response.status, StatusCode::NO_CONTENT, "{}", response.text);
    let (state, attempts): (String, i32) =
        sqlx::query_as("SELECT status, attempts_used FROM tasks WHERE title = $1")
            .bind("QA with missing prescribed model")
            .fetch_one(&app.pool)
            .await
            .expect("paused QA task state");
    assert_eq!(state, "ready");
    assert_eq!(attempts, 0);
}

#[tokio::test]
async fn blank_or_whitespace_model_writes_are_rejected_preserving_overrides() {
    let Some(db) = migrated_test_db_or_skip("ats10_blank_model_writes").await else {
        return;
    };
    let now = dt("2026-10-04T09:00:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "ats10-owner4@example.test", "owner").await;
    let atria = seed_project(&app.pool, "atria", "Atria", owner).await;
    let orchid = seed_project(&app.pool, "orchid", "ORCHID", owner).await;
    sqlx::query("UPDATE projects SET verify_command = 'echo verify-ok' WHERE id = $1")
        .bind(orchid)
        .execute(&app.pool)
        .await
        .expect("set project verify command");
    let session = login(&app, "ats10-owner4@example.test").await;

    // Atria remains on the global defaults; ORCHID gets explicit role and agent overrides.
    let atria_roles = roles_page(&app, &session, atria).await;
    assert_effective(
        role_item(&atria_roles, "reviewer"),
        "openai/gpt-6.3-astra#high",
        "openai/gpt-6.3-astra",
        Some("high"),
        "global_default",
        "Atria reviewer baseline",
    );

    let orchid_roles = roles_page(&app, &session, orchid).await;
    let reviewer_role_id = role_item(&orchid_roles, "reviewer")["id"]
        .as_str()
        .expect("ORCHID reviewer role id")
        .to_owned();
    let programmer_role_id = role_item(&orchid_roles, "programmer")["id"]
        .as_str()
        .expect("ORCHID programmer role id")
        .to_owned();
    let reviewer_override = patch_role(
        &app,
        &session,
        orchid,
        &reviewer_role_id,
        json!({"model": "anthropic/claude-review#max", "expected_revision": 1}),
    )
    .await;
    assert_eq!(
        reviewer_override.status,
        StatusCode::OK,
        "{}",
        reviewer_override.text
    );
    let programmer_override = patch_role(
        &app,
        &session,
        orchid,
        &programmer_role_id,
        json!({"model": "deepseek/programmer-override#low", "expected_revision": 1}),
    )
    .await;
    assert_eq!(
        programmer_override.status,
        StatusCode::OK,
        "{}",
        programmer_override.text
    );
    let orchid_agents = agents_page(&app, &session, orchid).await;
    let vera_id = agent_item(&orchid_agents, "Vera")["id"]
        .as_str()
        .expect("ORCHID Vera id")
        .to_owned();
    let milo_id = agent_item(&orchid_agents, "Milo")["id"]
        .as_str()
        .expect("ORCHID Milo id")
        .to_owned();
    let vera_override = patch_agent(
        &app,
        &session,
        orchid,
        &vera_id,
        json!({"model": "google/vera-review#low"}),
    )
    .await;
    assert_eq!(
        vera_override.status,
        StatusCode::OK,
        "{}",
        vera_override.text
    );
    assert_effective(
        &vera_override.body,
        "google/vera-review#low",
        "google/vera-review",
        Some("low"),
        "agent",
        "Vera reviewer agent override",
    );
    let milo_override = patch_agent(
        &app,
        &session,
        orchid,
        &milo_id,
        json!({"model": "deepseek/milo-programmer#max"}),
    )
    .await;
    assert_eq!(
        milo_override.status,
        StatusCode::OK,
        "{}",
        milo_override.text
    );

    // Baseline payload uses both explicit overrides, including reviewer_model from reviewer agent.
    let (worker0, token0) = new_worker_token(&app, owner, orchid, "ats10-blank-w0").await;
    let baseline_task = queue_task(
        &app,
        orchid,
        owner,
        "programmer",
        "Blank write baseline",
        now,
    )
    .await;
    let baseline = claim_payload(&app, &token0, worker0).await;
    assert_eq!(
        baseline.agent_model.as_deref(),
        Some("deepseek/milo-programmer#max")
    );
    assert_eq!(
        baseline.reviewer_model.as_deref(),
        Some("google/vera-review#low")
    );

    // Blank and whitespace-only role writes are rejected and preserve the stored override.
    for blank in ["", " ", "   ", "\t\n "] {
        let response = patch_role(
            &app,
            &session,
            orchid,
            &reviewer_role_id,
            json!({"model": blank, "expected_revision": 1}),
        )
        .await;
        response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        let response = patch_role(
            &app,
            &session,
            orchid,
            &programmer_role_id,
            json!({"model": blank, "expected_revision": 1}),
        )
        .await;
        response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        let created_role = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/projects/{orchid}/roles"),
            session.mutation_headers(),
            Some(&json!({
                "key": "blank_model_role",
                "name": "Blank Model Role",
                "model": blank
            })),
        )
        .await;
        created_role.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }

    // Blank and whitespace-only agent writes are rejected and preserve the stored override.
    for blank in ["", " ", "   ", "\t\n "] {
        let response = patch_agent(
            &app,
            &session,
            orchid,
            &vera_id,
            json!({"model": blank, "expected_revision": 1}),
        )
        .await;
        response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        let response = patch_agent(
            &app,
            &session,
            orchid,
            &milo_id,
            json!({"model": blank, "expected_revision": 1}),
        )
        .await;
        response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        let created_agent = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/projects/{orchid}/agents"),
            session.mutation_headers(),
            Some(&json!({
                "name": "Blank Model Agent",
                "role_key": "programmer",
                "model": blank
            })),
        )
        .await;
        created_agent.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }

    // No rejected write persisted a row or changed any existing override.
    assert_eq!(
        roles_page(&app, &session, orchid).await["items"]
            .as_array()
            .expect("role items")
            .iter()
            .filter(|item| item["key"] == "blank_model_role")
            .count(),
        0
    );
    assert_eq!(
        agents_page(&app, &session, orchid).await["items"]
            .as_array()
            .expect("agent items")
            .iter()
            .filter(|item| item["name"] == "Blank Model Agent")
            .count(),
        0
    );
    let persisted: (Option<String>, Option<String>, Option<String>, Option<String>) = sqlx::query_as(
        "SELECT \
            (SELECT model FROM roles WHERE project_id = $1 AND key = 'reviewer' AND team_id IS NULL), \
            (SELECT model FROM roles WHERE project_id = $1 AND key = 'programmer' AND team_id IS NULL), \
            (SELECT model FROM agent_instances WHERE project_id = $1 AND name = 'Vera'), \
            (SELECT model FROM agent_instances WHERE project_id = $1 AND name = 'Milo')",
    )
    .bind(orchid)
    .fetch_one(&app.pool)
    .await
    .expect("persisted overrides");
    assert_eq!(
        persisted,
        (
            Some("anthropic/claude-review#max".to_owned()),
            Some("deepseek/programmer-override#low".to_owned()),
            Some("google/vera-review#low".to_owned()),
            Some("deepseek/milo-programmer#max".to_owned()),
        )
    );
    let orchid_roles = roles_page(&app, &session, orchid).await;
    assert_effective(
        role_item(&orchid_roles, "reviewer"),
        "anthropic/claude-review#max",
        "anthropic/claude-review",
        Some("max"),
        "project_role",
        "rejected blank role writes preserve reviewer override",
    );
    assert_effective(
        role_item(&orchid_roles, "programmer"),
        "deepseek/programmer-override#low",
        "deepseek/programmer-override",
        Some("low"),
        "project_role",
        "rejected blank role writes preserve programmer override",
    );
    assert_effective(
        role_item(&orchid_roles, "qa"),
        "deepseek/deepseek-flash",
        "deepseek/deepseek-flash",
        None,
        "global_default",
        "QA still inherits Flash",
    );
    let orchid_agents = agents_page(&app, &session, orchid).await;
    assert_effective(
        agent_item(&orchid_agents, "Vera"),
        "google/vera-review#low",
        "google/vera-review",
        Some("low"),
        "agent",
        "rejected blank agent writes preserve Vera override",
    );
    assert_effective(
        agent_item(&orchid_agents, "Milo"),
        "deepseek/milo-programmer#max",
        "deepseek/milo-programmer",
        Some("max"),
        "agent",
        "rejected blank agent writes preserve Milo override",
    );

    // reviewer_model in the next queued run still reflects the preserved reviewer override.
    p7_03_support::cancel_running_task(&app, &session, baseline_task).await;
    let (worker1, token1) = new_worker_token(&app, owner, orchid, "ats10-blank-w1").await;
    let preserved_task = queue_task(
        &app,
        orchid,
        owner,
        "programmer",
        "After rejected blank writes",
        now,
    )
    .await;
    let preserved = claim_payload(&app, &token1, worker1).await;
    assert_eq!(
        preserved.agent_model.as_deref(),
        Some("deepseek/milo-programmer#max")
    );
    assert_eq!(
        preserved.reviewer_model.as_deref(),
        Some("google/vera-review#low")
    );

    // Only explicit model:null clears an override and starts inheritance.
    let clear_vera = patch_agent(&app, &session, orchid, &vera_id, json!({"model": null})).await;
    assert_eq!(clear_vera.status, StatusCode::OK, "{}", clear_vera.text);
    assert_effective(
        &clear_vera.body,
        "anthropic/claude-review#max",
        "anthropic/claude-review",
        Some("max"),
        "project_role",
        "clear Vera inherits reviewer project role",
    );
    let clear_milo = patch_agent(&app, &session, orchid, &milo_id, json!({"model": null})).await;
    assert_eq!(clear_milo.status, StatusCode::OK, "{}", clear_milo.text);
    assert_effective(
        &clear_milo.body,
        "deepseek/programmer-override#low",
        "deepseek/programmer-override",
        Some("low"),
        "project_role",
        "clear Milo inherits programmer project role",
    );
    p7_03_support::cancel_running_task(&app, &session, preserved_task).await;
    let (worker2, token2) = new_worker_token(&app, owner, orchid, "ats10-blank-w2").await;
    let cleared_task = queue_task(
        &app,
        orchid,
        owner,
        "programmer",
        "After agent null clears",
        now,
    )
    .await;
    let after_agent_clear = claim_payload(&app, &token2, worker2).await;
    assert_eq!(
        after_agent_clear.agent_model.as_deref(),
        Some("deepseek/programmer-override#low")
    );
    assert_eq!(
        after_agent_clear.reviewer_model.as_deref(),
        Some("anthropic/claude-review#max")
    );

    let clear_reviewer_role = patch_role(
        &app,
        &session,
        orchid,
        &reviewer_role_id,
        json!({"model": null, "expected_revision": 1}),
    )
    .await;
    assert_eq!(
        clear_reviewer_role.status,
        StatusCode::OK,
        "{}",
        clear_reviewer_role.text
    );
    assert_effective(
        &clear_reviewer_role.body,
        "openai/gpt-6.3-astra#high",
        "openai/gpt-6.3-astra",
        Some("high"),
        "global_default",
        "clear reviewer role inherits Astra High",
    );
    let clear_programmer_role = patch_role(
        &app,
        &session,
        orchid,
        &programmer_role_id,
        json!({"model": null, "expected_revision": 1}),
    )
    .await;
    assert_eq!(
        clear_programmer_role.status,
        StatusCode::OK,
        "{}",
        clear_programmer_role.text
    );
    assert_effective(
        &clear_programmer_role.body,
        "deepseek/deepseek-flash",
        "deepseek/deepseek-flash",
        None,
        "global_default",
        "clear programmer role inherits Flash",
    );
    let orchid_roles = roles_page(&app, &session, orchid).await;
    assert_effective(
        role_item(&orchid_roles, "reviewer"),
        "openai/gpt-6.3-astra#high",
        "openai/gpt-6.3-astra",
        Some("high"),
        "global_default",
        "ORCHID reviewer without exception inherits Astra High",
    );
    assert_effective(
        role_item(&orchid_roles, "programmer"),
        "deepseek/deepseek-flash",
        "deepseek/deepseek-flash",
        None,
        "global_default",
        "ORCHID programmer without exception inherits Flash",
    );
    assert_effective(
        role_item(&orchid_roles, "qa"),
        "deepseek/deepseek-flash",
        "deepseek/deepseek-flash",
        None,
        "global_default",
        "ORCHID QA without exception inherits Flash",
    );
    let cleared: (Option<String>, Option<String>, Option<String>, Option<String>) = sqlx::query_as(
        "SELECT \
            (SELECT model FROM roles WHERE project_id = $1 AND key = 'reviewer' AND team_id IS NULL), \
            (SELECT model FROM roles WHERE project_id = $1 AND key = 'programmer' AND team_id IS NULL), \
            (SELECT model FROM agent_instances WHERE project_id = $1 AND name = 'Vera'), \
            (SELECT model FROM agent_instances WHERE project_id = $1 AND name = 'Milo')",
    )
    .bind(orchid)
    .fetch_one(&app.pool)
    .await
    .expect("cleared overrides");
    assert_eq!(cleared, (None, None, None, None));
    p7_03_support::cancel_running_task(&app, &session, cleared_task).await;
    let (worker3, token3) = new_worker_token(&app, owner, orchid, "ats10-blank-w3").await;
    queue_task(
        &app,
        orchid,
        owner,
        "programmer",
        "After explicit null clears",
        now,
    )
    .await;
    let inherited = claim_payload(&app, &token3, worker3).await;
    assert_eq!(
        inherited.agent_model.as_deref(),
        Some("deepseek/deepseek-flash")
    );
    assert_eq!(
        inherited.reviewer_model.as_deref(),
        Some("openai/gpt-6.3-astra#high")
    );
    assert!(inherited.validate().is_ok());

    // Atria stayed isolated from all ORCHID writes and clearing.
    let atria_roles = roles_page(&app, &session, atria).await;
    assert_effective(
        role_item(&atria_roles, "reviewer"),
        "openai/gpt-6.3-astra#high",
        "openai/gpt-6.3-astra",
        Some("high"),
        "global_default",
        "Atria reviewer remains isolated",
    );
}

#[tokio::test]
async fn identical_custom_role_keys_in_two_teams_resolve_by_effective_team() {
    let Some(db) = migrated_test_db_or_skip("ats10_team_role_key_resolution").await else {
        return;
    };
    let now = dt("2026-10-05T09:00:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "ats10-owner5@example.test", "owner").await;
    let orchid = seed_project(&app.pool, "orchid", "ORCHID", owner).await;
    let session = login(&app, "ats10-owner5@example.test").await;

    let team_alpha = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{orchid}/teams"),
        session.mutation_headers(),
        Some(&json!({"name": "Team Alpha"})),
    )
    .await;
    assert_eq!(team_alpha.status, StatusCode::OK, "{}", team_alpha.text);
    let team_alpha_id = team_alpha.body["id"]
        .as_str()
        .expect("Team Alpha id")
        .to_owned();
    let team_beta = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{orchid}/teams"),
        session.mutation_headers(),
        Some(&json!({"name": "Team Beta"})),
    )
    .await;
    assert_eq!(team_beta.status, StatusCode::OK, "{}", team_beta.text);
    let team_beta_id = team_beta.body["id"]
        .as_str()
        .expect("Team Beta id")
        .to_owned();

    // Two teams define the same custom role key with independent model overrides.
    let alpha_role = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{orchid}/roles"),
        session.mutation_headers(),
        Some(&json!({
            "key": "release_captain",
            "name": "Alpha Release Captain",
            "team_id": team_alpha_id,
            "model": "openai/team-alpha",
            "variant": "low"
        })),
    )
    .await;
    assert_eq!(alpha_role.status, StatusCode::OK, "{}", alpha_role.text);
    let alpha_role_id = alpha_role.body["id"]
        .as_str()
        .expect("Alpha role id")
        .to_owned();
    let beta_role = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{orchid}/roles"),
        session.mutation_headers(),
        Some(&json!({
            "key": "release_captain",
            "name": "Beta Release Captain",
            "team_id": team_beta_id,
            "model": "anthropic/team-beta",
            "variant": "high"
        })),
    )
    .await;
    assert_eq!(beta_role.status, StatusCode::OK, "{}", beta_role.text);
    let beta_role_id = beta_role.body["id"]
        .as_str()
        .expect("Beta role id")
        .to_owned();
    assert_ne!(alpha_role_id, beta_role_id);

    // Create the beta agent first: it must bind the beta role, not the earlier-created alpha role.
    let beta_agent = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{orchid}/agents"),
        session.mutation_headers(),
        Some(&json!({
            "name": "Beta Captain",
            "role_key": "release_captain",
            "team_id": team_beta_id
        })),
    )
    .await;
    assert_eq!(beta_agent.status, StatusCode::OK, "{}", beta_agent.text);
    assert_eq!(beta_agent.body["team_id"], team_beta_id);
    assert_eq!(beta_agent.body["role_id"], beta_role_id);
    assert_eq!(beta_agent.body["role_key"], "release_captain");
    assert_effective(
        &beta_agent.body,
        "anthropic/team-beta#high",
        "anthropic/team-beta",
        Some("high"),
        "team_role",
        "Beta Captain inherits Team Beta role model",
    );
    let beta_agent_id = beta_agent.body["id"]
        .as_str()
        .expect("Beta Captain id")
        .to_owned();

    let alpha_agent = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{orchid}/agents"),
        session.mutation_headers(),
        Some(&json!({
            "name": "Alpha Captain",
            "role_key": "release_captain",
            "team_id": team_alpha_id
        })),
    )
    .await;
    assert_eq!(alpha_agent.status, StatusCode::OK, "{}", alpha_agent.text);
    assert_eq!(alpha_agent.body["team_id"], team_alpha_id);
    assert_eq!(alpha_agent.body["role_id"], alpha_role_id);
    assert_eq!(alpha_agent.body["role_key"], "release_captain");
    assert_effective(
        &alpha_agent.body,
        "openai/team-alpha#low",
        "openai/team-alpha",
        Some("low"),
        "team_role",
        "Alpha Captain inherits Team Alpha role model",
    );
    let alpha_agent_id = alpha_agent.body["id"]
        .as_str()
        .expect("Alpha Captain id")
        .to_owned();

    // Persisted role IDs and teams match the resolved effective teams.
    let stored_beta: (Option<Uuid>, Option<Uuid>, Option<String>) = sqlx::query_as(
        "SELECT role_id, team_id, role_key FROM agent_instances WHERE project_id = $1 AND name = 'Beta Captain'",
    )
    .bind(orchid)
    .fetch_one(&app.pool)
    .await
    .expect("persisted Beta Captain");
    assert_eq!(
        stored_beta,
        (
            Uuid::parse_str(&beta_role_id).ok(),
            Uuid::parse_str(&team_beta_id).ok(),
            Some("release_captain".to_owned()),
        )
    );
    let stored_alpha: (Option<Uuid>, Option<Uuid>, Option<String>) = sqlx::query_as(
        "SELECT role_id, team_id, role_key FROM agent_instances WHERE project_id = $1 AND name = 'Alpha Captain'",
    )
    .bind(orchid)
    .fetch_one(&app.pool)
    .await
    .expect("persisted Alpha Captain");
    assert_eq!(
        stored_alpha,
        (
            Uuid::parse_str(&alpha_role_id).ok(),
            Uuid::parse_str(&team_alpha_id).ok(),
            Some("release_captain".to_owned()),
        )
    );

    // Updates resolving the same role key must use the requested effective team, moving the
    // agent to the matching team role and persisted role id in both directions.
    let moved_alpha = patch_agent(
        &app,
        &session,
        orchid,
        &alpha_agent_id,
        json!({"role_key": "release_captain", "team_id": team_beta_id}),
    )
    .await;
    assert_eq!(moved_alpha.status, StatusCode::OK, "{}", moved_alpha.text);
    assert_eq!(moved_alpha.body["team_id"], team_beta_id);
    assert_eq!(moved_alpha.body["role_id"], beta_role_id);
    assert_effective(
        &moved_alpha.body,
        "anthropic/team-beta#high",
        "anthropic/team-beta",
        Some("high"),
        "team_role",
        "moved Alpha Captain inherits Team Beta role model",
    );

    let returned_alpha = patch_agent(
        &app,
        &session,
        orchid,
        &alpha_agent_id,
        json!({"role_key": "release_captain", "team_id": team_alpha_id}),
    )
    .await;
    assert_eq!(
        returned_alpha.status,
        StatusCode::OK,
        "{}",
        returned_alpha.text
    );
    assert_eq!(returned_alpha.body["team_id"], team_alpha_id);
    assert_eq!(returned_alpha.body["role_id"], alpha_role_id);
    assert_effective(
        &returned_alpha.body,
        "openai/team-alpha#low",
        "openai/team-alpha",
        Some("low"),
        "team_role",
        "returned Alpha Captain inherits Team Alpha role model",
    );

    let agents = agents_page(&app, &session, orchid).await;
    assert_effective(
        agent_item(&agents, "Alpha Captain"),
        "openai/team-alpha#low",
        "openai/team-alpha",
        Some("low"),
        "team_role",
        "Alpha Captain stays on Team Alpha role model",
    );
    assert_effective(
        agent_item(&agents, "Beta Captain"),
        "anthropic/team-beta#high",
        "anthropic/team-beta",
        Some("high"),
        "team_role",
        "Beta Captain stays on Team Beta role model",
    );
    let final_alpha: (Option<Uuid>, Option<Uuid>) = sqlx::query_as(
        "SELECT role_id, team_id FROM agent_instances WHERE project_id = $1 AND id = $2",
    )
    .bind(orchid)
    .bind(Uuid::parse_str(&alpha_agent_id).expect("alpha agent uuid"))
    .fetch_one(&app.pool)
    .await
    .expect("final Alpha Captain");
    assert_eq!(
        final_alpha,
        (
            Uuid::parse_str(&alpha_role_id).ok(),
            Uuid::parse_str(&team_alpha_id).ok(),
        )
    );
    let final_beta: (Option<Uuid>, Option<Uuid>) = sqlx::query_as(
        "SELECT role_id, team_id FROM agent_instances WHERE project_id = $1 AND id = $2",
    )
    .bind(orchid)
    .bind(Uuid::parse_str(&beta_agent_id).expect("beta agent uuid"))
    .fetch_one(&app.pool)
    .await
    .expect("final Beta Captain");
    assert_eq!(
        final_beta,
        (
            Uuid::parse_str(&beta_role_id).ok(),
            Uuid::parse_str(&team_beta_id).ok(),
        )
    );
}

#[tokio::test]
async fn migration_0051_is_idempotent_and_keeps_explicit_exceptions() {
    let Some(db) = migrated_test_db_or_skip("ats10_migration_0051").await else {
        return;
    };
    let owner = seed_account(db.pool(), "ats10-mig@example.test", "owner").await;
    let project = seed_project(db.pool(), "ats10-mig", "AT-S10 Migration", owner).await;
    sqlx::query("UPDATE roles SET model = 'anthropic/explicit-role#max' WHERE project_id = $1 AND key = 'reviewer'")
        .bind(project)
        .execute(db.pool())
        .await
        .expect("set explicit role model");
    sqlx::query("UPDATE agent_instances SET model = 'google/explicit-agent' WHERE project_id = $1 AND name = 'Vera'")
        .bind(project)
        .execute(db.pool())
        .await
        .expect("set explicit agent model");
    let migration = include_str!("../migrations/0051_role_model_inheritance.sql");
    sqlx::raw_sql(migration)
        .execute(db.pool())
        .await
        .expect("reapply 0051 once");
    sqlx::raw_sql(migration)
        .execute(db.pool())
        .await
        .expect("reapply 0051 twice");

    let team_id = default_team_for_project(db.pool(), project).await;
    let inserted = sqlx::query(
        "INSERT INTO roles (id, project_id, key, name, system, status, team_id, agent_name, model, prompt, permissions) \
         VALUES ($1, $2, 'reviewer', 'Team Reviewer', false, 'active', $3, '', 'openai/team-review', '', '{}'::jsonb)",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .bind(team_id)
    .execute(db.pool())
    .await;
    assert!(
        inserted.is_ok(),
        "team role with same key should coexist: {inserted:?}"
    );

    let role_model: Option<String> = sqlx::query_scalar(
        "SELECT model FROM roles WHERE project_id = $1 AND key = 'reviewer' AND team_id IS NULL",
    )
    .bind(project)
    .fetch_one(db.pool())
    .await
    .expect("role model");
    assert_eq!(role_model.as_deref(), Some("anthropic/explicit-role#max"));
    let agent_model: Option<String> = sqlx::query_scalar(
        "SELECT model FROM agent_instances WHERE project_id = $1 AND name = 'Vera'",
    )
    .bind(project)
    .fetch_one(db.pool())
    .await
    .expect("agent model");
    assert_eq!(agent_model.as_deref(), Some("google/explicit-agent"));
    assert!(atrium_server::db::migrations::embedded_versions().contains(&51));
}

async fn default_team_for_project(pool: &PgPool, project: Uuid) -> Uuid {
    sqlx::query_scalar("SELECT id FROM teams WHERE project_id = $1 AND is_default LIMIT 1")
        .bind(project)
        .fetch_one(pool)
        .await
        .expect("default team")
}

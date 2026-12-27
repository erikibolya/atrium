//! AT-S03 API + real-Postgres integration coverage: agent -> role -> worker-default model
//! resolution for implementation and independent review, instruction transfer, unavailable model
//! passthrough (no silent server substitution) and actual model in run detail.

#![allow(clippy::too_many_lines, clippy::similar_names)]

#[path = "p7_03_support/mod.rs"]
mod p7_03_support;
#[path = "support/mod.rs"]
mod support;

use atrium_contracts::common::{Metadata, TokenUsage};
use atrium_contracts::domain::{
    FailureReason as WireFailureReason, ProtocolFailureClass, ReviewFinding, ReviewVerdict,
};
use atrium_contracts::worker::{
    AgentRunStats, ClaimResponse, CommandEnvelope, CommandError, CommandKind, CommandPayload,
    CommitSummary, RegisterRequest, RunTaskFailure, RunTaskModelSource, RunTaskPayload,
    RunTaskResult, VerifyEvidence, WORKER_PROTOCOL_VERSION, WorkerCapabilities, WorkerCapacity,
};
use atrium_core::TaskKind;
use atrium_server::queue::{
    CommandCompletionStatus, CompleteCommandRequest, CreateTaskInput, QueueActor, QueueService,
    QueueTaskRequest,
};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use p7_03_support::{
    TestApp, bearer_headers, cancel_running_task, create_agent_token, login, seed_account, send,
    send_json,
};
use support::db::migrated_test_db_or_skip;

fn dt(value: &str) -> OffsetDateTime {
    let ts = atrium_contracts::time::Timestamp::parse(value).expect("parse timestamp");
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(ts.unix_millis()) * 1_000_000)
        .expect("convert timestamp")
}

async fn get_item(app: &TestApp, headers: HeaderMap, path: &str, key: &str, value: &str) -> Value {
    let response = send(app, Method::GET, path, headers, None).await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item[key] == value)
        .unwrap_or_else(|| panic!("missing {key}={value} in {}", response.text))
        .clone()
}

async fn queue_task(
    pool: &PgPool,
    project: Uuid,
    owner: Uuid,
    now: OffsetDateTime,
    title: &str,
) -> (Uuid, Uuid) {
    queue_task_for_role(pool, project, owner, now, title, "programmer").await
}

async fn queue_task_for_role(
    pool: &PgPool,
    project: Uuid,
    owner: Uuid,
    now: OffsetDateTime,
    title: &str,
    role_key: &str,
) -> (Uuid, Uuid) {
    let service = QueueService::new(pool.clone());
    let task = service
        .create_task(&CreateTaskInput {
            project_id: project,
            team_id: None,
            required_capabilities: vec![],
            parent_id: None,
            title: title.to_owned(),
            description: Some("AT-S03 model routing task.".to_owned()),
            kind: TaskKind::Implementation,
            priority: 1,
            role_key: Some(role_key.to_owned()),
            acceptance_criteria: Some("Verify passes and reviewer approves.".to_owned()),
            retry_guidance: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("create task");
    let queued = service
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
    (task.id, queued.command.id)
}

async fn create_project_fixture(
    app: &TestApp,
    email: &str,
    slug: &str,
) -> (Uuid, p7_03_support::Session, Uuid) {
    let owner = seed_account(&app.pool, email, "owner").await;
    let session = login(app, email).await;
    let project_response = send_json(
        app,
        Method::POST,
        "/api/v1/projects",
        session.mutation_headers(),
        Some(&json!({"name": format!("AT-S03 {slug}"), "slug": slug})),
    )
    .await;
    assert_eq!(
        project_response.status,
        StatusCode::OK,
        "{}",
        project_response.text
    );
    let project = Uuid::parse_str(project_response.body["id"].as_str().expect("project id"))
        .expect("project uuid");
    sqlx::query("UPDATE projects SET verify_command = 'echo verify-ok' WHERE id = $1")
        .bind(project)
        .execute(&app.pool)
        .await
        .expect("set verify command");
    (owner, session, project)
}

async fn issue_worker(app: &TestApp, owner: Uuid, project: Uuid, key: &str) -> (Uuid, String) {
    let (worker_token, _) = create_agent_token(
        &app.pool,
        owner,
        &[project],
        &[
            "worker:register",
            "worker:heartbeat",
            "worker:claim",
            "worker:lease",
            "worker:events",
            "worker:result",
        ],
        None,
    )
    .await;
    let worker_id = register_worker(app, &worker_token, key).await;
    (worker_id, worker_token)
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

fn worker_headers(token: &str) -> HeaderMap {
    let mut headers = bearer_headers(token);
    headers.insert(
        header::USER_AGENT,
        HeaderValue::from_static("AtriumAtS03Test/1.0"),
    );
    headers.insert(
        HeaderName::from_static("x-atrium-protocol"),
        HeaderValue::from_static("1"),
    );
    headers
}

async fn register_worker(app: &TestApp, token: &str, key: &str) -> Uuid {
    let body = serde_json::to_value(RegisterRequest {
        protocol_version: WORKER_PROTOCOL_VERSION,
        worker_id: None,
        worker_key: Some(key.to_owned()),
        name: "at-s03-worker".to_owned(),
        version: "0.1.0".to_owned(),
        build_commit: "abc1234".to_owned(),
        os: "linux".to_owned(),
        arch: "x86_64".to_owned(),
        capabilities: WorkerCapabilities {
            hardware: None,
            labels: Vec::new(),
            disk: None,
            opencode_live: None,
            command_kinds: CommandKind::P2_KINDS.to_vec(),
            sandboxes: vec![atrium_contracts::worker::SandboxMode::Process],
            toolchains: Vec::new(),
            renderers: Vec::new(),
            opencode: atrium_contracts::worker::OpencodeCapability {
                models: None,
                version: "0.15.2".to_owned(),
            },
            git: None,
            shell: None,
        },
        capacity: WorkerCapacity {
            build_capacity_slots: None,
            recommended_slots: None,
            slots: 10,
            labels: vec!["at-s03".to_owned()],
        },
    })
    .expect("register payload");
    let response = send_json(
        app,
        Method::POST,
        "/api/v1/worker/register",
        worker_headers(token),
        Some(&body),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    Uuid::parse_str(response.body["worker_id"].as_str().expect("worker id")).expect("worker uuid")
}

async fn claim_payload(
    app: &TestApp,
    token: &str,
    worker_id: Uuid,
) -> (CommandEnvelope, RunTaskPayload) {
    let response = send_json(
        app,
        Method::POST,
        "/api/v1/worker/commands/claim",
        worker_headers(token),
        Some(&json!({
            "worker_id": worker_id,
            "available_slots": 10,
            "supported_kinds": ["run_task"],
            "wait_ms": 0
        })),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let claim: ClaimResponse = serde_json::from_value(response.body).expect("claim response");
    let payload = match &claim.command.payload {
        CommandPayload::RunTask(payload) => payload.clone(),
        other => panic!("expected run_task payload, got {other:?}"),
    };
    // Assert the same invariant for competing desks, temporary boosts, team overrides,
    // role inheritance and an explicit worker default (NULL model).
    let run_id = claim
        .command
        .run_id
        .as_ref()
        .expect("claimed run")
        .as_uuid();
    let persisted: serde_json::Value = sqlx::query_scalar(
        "SELECT jsonb_build_object('agent', COALESCE(agent_id, temporary_agent_id), \
           'model', agent_model, 'dispatch', dispatched_model, 'source', agent_model_source, \
           'reviewer', reviewer_agent_id, 'review', reviewer_model, 'review_source', reviewer_model_source) \
         FROM runs WHERE id = $1",
    ).bind(run_id).fetch_one(&app.pool).await.expect("read committed run snapshot");
    for (phase, id, model, source) in [
        (
            payload.implementation.as_ref().unwrap(),
            "agent",
            "model",
            "source",
        ),
        (
            payload.reviewer.as_ref().unwrap(),
            "reviewer",
            "review",
            "review_source",
        ),
    ] {
        assert_eq!(persisted[id], json!(phase.agent_id));
        assert_eq!(persisted[model], json!(phase.model));
        let expected = match persisted[source].as_str() {
            Some("agent") => RunTaskModelSource::Agent,
            Some("escalation") => RunTaskModelSource::Escalation,
            Some("worker_default") => RunTaskModelSource::WorkerDefault,
            Some("team_role" | "project_role" | "global_default") => RunTaskModelSource::Role,
            other => panic!("missing or unknown phase source: {other:?}"),
        };
        assert_eq!(phase.model_source, Some(expected));
    }
    assert_eq!(persisted["model"], json!(payload.agent_model));
    assert_eq!(persisted["dispatch"], json!(payload.model));
    assert_eq!(persisted["review"], json!(payload.reviewer_model));
    (claim.command, payload)
}

#[tokio::test]
async fn escalation_keeps_assigned_desk_and_reviewer_and_records_actual_dispatch() {
    let Some(db) = migrated_test_db_or_skip("ats05_dispatch_identity").await else {
        return;
    };
    let now = dt("2026-12-22T10:00:00.000Z");
    let app = TestApp::new(&db, now);
    let (owner, session, project) =
        create_project_fixture(&app, "ats05-http@example.test", "ats05-http").await;
    let team = default_team_id(&app, &session, project).await;
    let (worker_id, token) = issue_worker(&app, owner, project, "wk_ats05_identity").await;
    sqlx::query("UPDATE projects SET settings = $2 WHERE id = $1")
        .bind(project)
        .bind(json!({"escalation":{"enabled":true,"model":"acme/strong",
            "approved_models":["acme/strong"],"estimated_cost_micros":500_000}}))
        .execute(&app.pool)
        .await
        .unwrap();
    let (task, _) = queue_task(&app.pool, project, owner, now, "Escalation identity").await;
    let (first, original) = claim_payload(&app, &token, worker_id).await;
    let trigger = first.run_id.unwrap().as_uuid();
    let reviewer_model = original
        .reviewer_model
        .as_deref()
        .expect("assigned reviewer");
    // The target remains available while the reviewer temporarily disappears.
    sqlx::query("UPDATE workers SET capabilities = jsonb_set(capabilities, '{opencode,models}', $2) WHERE id = $1")
        .bind(worker_id)
        .bind(json!(["acme/strong"]))
        .execute(&app.pool)
        .await
        .unwrap();
    QueueService::new(app.pool.clone())
        .complete_command(
            &CompleteCommandRequest {
                command_id: first.command_id.as_uuid(),
                worker_id,
                lease_id: first.lease_id.as_uuid(),
                lease_token: first.lease_token,
                idempotency_key: Some(first.idempotency_key),
                status: CommandCompletionStatus::Succeeded,
                result: Some(json!({
                    "branch_name":format!("atrium/task-{task}"), "base_branch":"dev",
                    "base_commit":"base111","head_commit":"head222","commits":[],
                    "changed_files":["src/lib.rs"],"dirty_tree":false,"artifacts":[],
                    "verify":{"command":"echo verify-ok","exit_code":1,"timed_out":false,
                        "duration_ms":1,"output":"assertion failed at parser.rs:42: left != right",
                        "output_truncated":false}
                })),
                error: None,
                usage: Some(json!({"input_tokens":10,"output_tokens":5,"cost_micros":100})),
                artifacts: vec![],
                started_at: Some(now),
                finished_at: Some(now),
                now,
            },
            app.state.worker_completion_hook(),
        )
        .await
        .unwrap();
    let before: (i32, i64, Option<Uuid>) = sqlx::query_as(
        "SELECT t.attempts_used, b.cost_micros, e.escalated_run_id FROM tasks t
         JOIN budget_reservations b ON b.task_id = t.id AND b.status='active'
         JOIN task_escalations e ON e.task_id = t.id WHERE t.id = $1",
    )
    .bind(task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    let denied = send_json(
        &app, Method::POST, "/api/v1/worker/commands/claim", worker_headers(&token),
        Some(&json!({"worker_id": worker_id, "available_slots": 1, "supported_kinds": ["run_task"], "wait_ms": 0})),
    ).await;
    assert_eq!(
        denied.status,
        StatusCode::NO_CONTENT,
        "reviewer unavailable"
    );
    let after: (i32, i64, Option<Uuid>) = sqlx::query_as(
        "SELECT t.attempts_used, b.cost_micros, e.escalated_run_id FROM tasks t
         JOIN budget_reservations b ON b.task_id = t.id AND b.status='active'
         JOIN task_escalations e ON e.task_id = t.id WHERE t.id = $1 AND t.status='ready'
         AND e.invalidated_at IS NULL AND b.run_id IS NULL",
    )
    .bind(task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(after, before);
    // The worker can now execute the approved retry plus review, even though
    // the original builder model is no longer offered.
    sqlx::query("UPDATE workers SET capabilities = jsonb_set(capabilities, '{opencode,models}', $2) WHERE id = $1")
        .bind(worker_id)
        .bind(json!(["acme/strong", reviewer_model]))
        .execute(&app.pool)
        .await
        .unwrap();
    let (second, payload) = claim_payload(&app, &token, worker_id).await;
    let run = second.run_id.unwrap().as_uuid();
    assert_eq!(payload.task.model.as_deref(), Some("acme/strong"));
    assert_eq!(payload.model, payload.task.model);
    assert_eq!(payload.agent_model, payload.task.model);
    let implementation = payload.implementation.unwrap();
    assert_eq!(implementation.model, payload.task.model);
    assert_eq!(
        implementation.model_source,
        Some(RunTaskModelSource::Escalation)
    );
    assert_eq!(implementation.role_key.as_deref(), Some("programmer"));
    assert_eq!(payload.reviewer, original.reviewer);
    let (desk, assigned_team, dispatched): (Uuid,Uuid,String) = sqlx::query_as(
        "SELECT r.agent_id, t.team_id, r.dispatched_model FROM runs r JOIN tasks t ON t.id=r.task_id WHERE r.id=$1 AND t.id=$2")
        .bind(run).bind(task).fetch_one(&app.pool).await.unwrap();
    assert_eq!(implementation.agent_id, Some(desk.to_string()));
    assert_eq!(assigned_team, team);
    assert_eq!(dispatched, "acme/strong");
    let detail = send(
        &app,
        Method::GET,
        &format!("/api/v1/runs/{run}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.status, StatusCode::OK);
    assert_eq!(detail.body["run"]["agent_model"], "acme/strong");
    assert_eq!(detail.body["run"]["agent_model_source"], "escalation");
    assert_eq!(detail.body["run"]["reviewer_model"], reviewer_model);
    let escalation = &detail.body["run"]["escalation"];
    assert_eq!(escalation["trigger_run_id"], trigger.to_string());
    assert_eq!(escalation["estimated_cost_micros"], 500_000);
    assert_eq!(escalation["failure_reason"], "verify_failed");
    let history = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task}/runs"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(history.status, StatusCode::OK);
    let items = history.body["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    for id in [trigger, run] {
        let item = items
            .iter()
            .find(|item| item["id"] == id.to_string())
            .unwrap();
        assert_eq!(&item["escalation"], escalation);
    }
}

#[tokio::test]
async fn api_resolves_agent_role_worker_default_models_instructions_and_independent_reviewer() {
    let Some(db) = migrated_test_db_or_skip("at_s03_api_role_model_instructions").await else {
        return;
    };
    let now = dt("2026-12-22T10:00:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "at-s03-owner@example.test", "owner").await;
    let session = login(&app, "at-s03-owner@example.test").await;
    let project_response = send_json(
        &app,
        Method::POST,
        "/api/v1/projects",
        session.mutation_headers(),
        Some(&json!({"name": "AT-S03 Models", "slug": "at-s03-models"})),
    )
    .await;
    assert_eq!(
        project_response.status,
        StatusCode::OK,
        "{}",
        project_response.text
    );
    let project = Uuid::parse_str(project_response.body["id"].as_str().expect("project id"))
        .expect("project uuid");
    sqlx::query("UPDATE projects SET verify_command = 'echo verify-ok' WHERE id = $1")
        .bind(project)
        .execute(&app.pool)
        .await
        .expect("set verify command");

    let roles_path = format!("/api/v1/projects/{project}/roles");
    let agents_path = format!("/api/v1/projects/{project}/agents");
    let programmer_role = get_item(
        &app,
        session.read_headers(),
        &roles_path,
        "key",
        "programmer",
    )
    .await;
    let reviewer_role =
        get_item(&app, session.read_headers(), &roles_path, "key", "reviewer").await;
    let programmer_agent =
        get_item(&app, session.read_headers(), &agents_path, "name", "Milo").await;
    let reviewer_agent = get_item(&app, session.read_headers(), &agents_path, "name", "Vera").await;
    let programmer_role_id = programmer_role["id"].as_str().unwrap();
    let reviewer_role_id = reviewer_role["id"].as_str().unwrap();
    let programmer_agent_id = programmer_agent["id"].as_str().unwrap();
    let reviewer_agent_id = reviewer_agent["id"].as_str().unwrap();
    assert_ne!(programmer_agent_id, reviewer_agent_id);

    // Configure all three levels via the real API.
    let role_patch = |model: Option<&str>, prompt: &str| {
        json!({
            "model": model,
            "prompt": prompt,
            "expected_revision": 1
        })
    };
    let response = send_json(
        &app,
        Method::PATCH,
        &format!("{roles_path}/{programmer_role_id}"),
        session.mutation_headers(),
        Some(&role_patch(
            Some(" acme / role-programmer #fast "),
            "PROGRAMMER_ROLE_MARKER: implement carefully.",
        )),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let response = send_json(
        &app,
        Method::PATCH,
        &format!("{roles_path}/{reviewer_role_id}"),
        session.mutation_headers(),
        Some(&role_patch(
            Some(" acme / role-reviewer "),
            "REVIEWER_ROLE_MARKER: review read-only and independently.",
        )),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);

    let agent_patch = |model: Option<&str>, instructions: &str| {
        json!({
            "model": model,
            "config": {"instructions": instructions},
            "expected_revision": 1
        })
    };
    let response = send_json(
        &app,
        Method::PATCH,
        &format!("{agents_path}/{programmer_agent_id}"),
        session.mutation_headers(),
        Some(&agent_patch(
            Some(" acme / agent-programmer #fast "),
            "MILO_AGENT_MARKER: keep the diff focused.",
        )),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let response = send_json(
        &app,
        Method::PATCH,
        &format!("{agents_path}/{reviewer_agent_id}"),
        session.mutation_headers(),
        Some(&agent_patch(
            Some(" acme / agent-reviewer "),
            "VERA_AGENT_MARKER: reject unverified or out-of-scope changes.",
        )),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);

    // Worker token and registration.
    let (worker_token, _) = create_agent_token(
        &app.pool,
        owner,
        &[project],
        &[
            "worker:register",
            "worker:heartbeat",
            "worker:claim",
            "worker:lease",
            "worker:events",
            "worker:result",
        ],
        None,
    )
    .await;
    let worker_id = register_worker(&app, &worker_token, "wk_at_s03_models").await;

    // Level 1: agent overrides role on both implementation and independent review.
    let (task1, _) = queue_task(&app.pool, project, owner, now, "Agent level task").await;
    let (claimed, payload) = claim_payload(&app, &worker_token, worker_id).await;
    assert_eq!(claimed.task_id.expect("task").as_uuid(), task1);
    let implementation = payload
        .implementation
        .as_ref()
        .expect("implementation selection");
    assert_eq!(
        implementation.model.as_deref(),
        Some("acme/agent-programmer#fast")
    );
    assert_eq!(implementation.model_source, Some(RunTaskModelSource::Agent));
    assert_eq!(implementation.role_key.as_deref(), Some("programmer"));
    assert_eq!(implementation.agent_name.as_deref(), Some("programmer"));
    assert_eq!(
        implementation.agent_id.as_deref(),
        Some(programmer_agent_id)
    );
    let reviewer = payload.reviewer.as_ref().expect("reviewer selection");
    assert_eq!(reviewer.model.as_deref(), Some("acme/agent-reviewer"));
    assert_eq!(reviewer.model_source, Some(RunTaskModelSource::Agent));
    assert_eq!(reviewer.role_key.as_deref(), Some("reviewer"));
    assert_eq!(reviewer.agent_name.as_deref(), Some("reviewer"));
    assert_eq!(reviewer.agent_id.as_deref(), Some(reviewer_agent_id));
    assert_ne!(implementation.agent_id, reviewer.agent_id);
    assert_ne!(implementation.model, reviewer.model);

    // Instructions from the configured role and selected agent are transferred to the right phase.
    let agent_prompt = &payload.agent_prompt.text;
    assert!(agent_prompt.contains("PROGRAMMER_ROLE_MARKER"));
    assert!(agent_prompt.contains("MILO_AGENT_MARKER"));
    assert!(!agent_prompt.contains("REVIEWER_ROLE_MARKER"));
    assert!(!agent_prompt.contains("VERA_AGENT_MARKER"));
    assert!(agent_prompt.contains("=== POLICY ==="));
    let reviewer_prompt = &payload.reviewer_template.prompt.text;
    assert!(reviewer_prompt.contains("REVIEWER_ROLE_MARKER"));
    assert!(reviewer_prompt.contains("VERA_AGENT_MARKER"));
    assert!(!reviewer_prompt.contains("PROGRAMMER_ROLE_MARKER"));
    assert!(!reviewer_prompt.contains("MILO_AGENT_MARKER"));
    assert!(reviewer_prompt.contains("=== POLICY ==="));
    assert!(reviewer_prompt.contains("=== VERDICT CONTRACT ==="));
    assert!(reviewer_prompt.contains("Do not edit, create or delete files"));

    // Run detail reports the actual runtime-reported implementation and reviewer models.
    sqlx::query("UPDATE worker_commands SET status = 'running' WHERE id = $1")
        .bind(claimed.command_id.as_uuid())
        .execute(&app.pool)
        .await
        .expect("mark command running");
    let run_id = claimed.run_id.expect("run id").as_uuid();
    let result = RunTaskResult {
        orchestrator_plan: None,
        branch_name: Some(format!("atrium/task-{task1}")),
        base_branch: Some("dev".to_owned()),
        base_commit: Some("base111".to_owned()),
        head_commit: Some("head222".to_owned()),
        commits: vec![CommitSummary {
            sha: "head222".to_owned(),
            subject: "AT-S03 change".to_owned(),
        }],
        changed_files: vec!["src/lib.rs".to_owned()],
        diff_stat: Some("1 file changed".to_owned()),
        diff_summary: Some("AT-S03 change".to_owned()),
        verify: Some(VerifyEvidence {
            command: "echo verify-ok".to_owned(),
            exit_code: Some(0),
            timed_out: false,
            duration_ms: 5,
            output: "verify-ok".to_owned(),
            output_truncated: false,
        }),
        agent: Some(AgentRunStats {
            session_id: Some("ses_at_s03".to_owned()),
            model: Some("acme/actual-implementation-model".to_owned()),
            duration_ms: Some(20),
            usage: TokenUsage {
                input_tokens: 10,
                output_tokens: 5,
                cost_micros: 100,
            },
            stats: serde_json::Map::new(),
        }),
        reviewer: Some(atrium_contracts::worker::ReviewerOutcome {
            verdict: Some(ReviewVerdict::Approve),
            findings: Vec::<ReviewFinding>::new(),
            feedback: Some("Approved".to_owned()),
            summary: Some("Approved".to_owned()),
            failure: None,
            session_id: Some("rev_at_s03".to_owned()),
            model: Some("acme/actual-reviewer-model".to_owned()),
        }),
        failure: None,
        dirty_tree: false,
        summary: Some("AT-S03 completed".to_owned()),
        artifacts: Vec::new(),
        audit_report: None,
    };
    let service = QueueService::new(app.pool.clone());
    service
        .complete_command(
            &CompleteCommandRequest {
                command_id: claimed.command_id.as_uuid(),
                worker_id,
                lease_id: claimed.lease_id.as_uuid(),
                lease_token: claimed.lease_token.clone(),
                idempotency_key: Some(claimed.idempotency_key.clone()),
                status: CommandCompletionStatus::Succeeded,
                result: Some(serde_json::to_value(&result).expect("result json")),
                error: None,
                usage: None,
                artifacts: Vec::new(),
                started_at: Some(now),
                finished_at: Some(now + time::Duration::seconds(5)),
                now: now + time::Duration::seconds(5),
            },
            app.state.worker_completion_hook(),
        )
        .await
        .expect("complete run_task");

    let detail = send(
        &app,
        Method::GET,
        &format!("/api/v1/runs/{run_id}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
    assert_eq!(
        detail.body["evidence"]["agent_model"],
        "acme/actual-implementation-model"
    );
    assert_eq!(
        detail.body["evidence"]["reviewer_model"],
        "acme/actual-reviewer-model"
    );
    assert_eq!(detail.body["run"]["status"], "waiting_for_approval");

    // Events/evidence payload also records the reviewer actual model.
    let events = send(
        &app,
        Method::GET,
        &format!("/api/v1/runs/{run_id}/events?limit=200"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(events.status, StatusCode::OK, "{}", events.text);
    let evidence_event = events.body["items"]
        .as_array()
        .expect("events")
        .iter()
        .find(|event| {
            event["type"] == "run.event"
                && event["payload"]["event_type"] == "run.evidence_recorded"
        })
        .expect("evidence event");
    assert_eq!(
        evidence_event["payload"]["agent"]["model"],
        "acme/actual-implementation-model"
    );
    assert_eq!(
        evidence_event["payload"]["reviewer"]["model"],
        "acme/actual-reviewer-model"
    );

    // Cancelling a task after the command already succeeded must release the
    // waiting-for-approval run; otherwise the only programmer desk is stuck forever.
    cancel_running_task(&app, &session, task1).await;
    let status: String = sqlx::query_scalar("SELECT status FROM runs WHERE id = $1")
        .bind(run_id)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(
        status, "cancelled",
        "cancelled reviews must release agent capacity"
    );

    // Level 2: clearing agent overrides falls back to the role model, still separately per role.
    for (agent_id, instructions) in [
        (
            programmer_agent_id,
            "MILO_AGENT_MARKER: keep the diff focused.",
        ),
        (
            reviewer_agent_id,
            "VERA_AGENT_MARKER: reject unverified or out-of-scope changes.",
        ),
    ] {
        let response = send_json(
            &app,
            Method::PATCH,
            &format!("{agents_path}/{agent_id}"),
            session.mutation_headers(),
            Some(&agent_patch(None, instructions)),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }
    let (task2, _) = queue_task(&app.pool, project, owner, now, "Role level task").await;
    let (claimed2, payload2) = claim_payload(&app, &worker_token, worker_id).await;
    assert_eq!(claimed2.task_id.expect("task").as_uuid(), task2);
    let implementation2 = payload2.implementation.as_ref().expect("implementation");
    assert_eq!(
        implementation2.model.as_deref(),
        Some("acme/role-programmer#fast")
    );
    assert_eq!(implementation2.model_source, Some(RunTaskModelSource::Role));
    let reviewer2 = payload2.reviewer.as_ref().expect("reviewer");
    assert_eq!(reviewer2.model.as_deref(), Some("acme/role-reviewer"));
    assert_eq!(reviewer2.model_source, Some(RunTaskModelSource::Role));
    assert_ne!(implementation2.agent_id, reviewer2.agent_id);
    assert!(
        payload2
            .agent_prompt
            .text
            .contains("PROGRAMMER_ROLE_MARKER")
    );
    assert!(payload2.agent_prompt.text.contains("MILO_AGENT_MARKER"));
    assert!(
        payload2
            .reviewer_template
            .prompt
            .text
            .contains("REVIEWER_ROLE_MARKER")
    );
    assert!(
        payload2
            .reviewer_template
            .prompt
            .text
            .contains("VERA_AGENT_MARKER")
    );

    cancel_running_task(&app, &session, task2).await;

    // Level 3: clearing role models falls back to the instance global role defaults, keeping the
    // implementation and reviewer selections independent and never leaking one into the other.
    for (role_id, prompt) in [
        (
            programmer_role_id,
            "PROGRAMMER_ROLE_MARKER: implement carefully.",
        ),
        (
            reviewer_role_id,
            "REVIEWER_ROLE_MARKER: review read-only and independently.",
        ),
    ] {
        let response = send_json(
            &app,
            Method::PATCH,
            &format!("{roles_path}/{role_id}"),
            session.mutation_headers(),
            Some(&role_patch(None, prompt)),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }
    let (task3, _) = queue_task(&app.pool, project, owner, now, "Global default task").await;
    let (claimed3, payload3) = claim_payload(&app, &worker_token, worker_id).await;
    assert_eq!(claimed3.task_id.expect("task").as_uuid(), task3);
    let implementation3 = payload3.implementation.as_ref().expect("implementation");
    assert_eq!(
        implementation3.model.as_deref(),
        Some("deepseek/deepseek-flash")
    );
    assert_eq!(implementation3.model_source, Some(RunTaskModelSource::Role));
    let reviewer3 = payload3.reviewer.as_ref().expect("reviewer");
    assert_eq!(
        reviewer3.model.as_deref(),
        Some("openai/gpt-6.3-astra#high")
    );
    assert_eq!(reviewer3.model_source, Some(RunTaskModelSource::Role));
    assert_eq!(
        payload3.agent_model.as_deref(),
        implementation3.model.as_deref()
    );
    assert_eq!(
        payload3.reviewer_model.as_deref(),
        reviewer3.model.as_deref()
    );
    assert_ne!(implementation3.model, reviewer3.model);
    assert_ne!(implementation3.agent_id, reviewer3.agent_id);
    assert!(
        payload3
            .reviewer_template
            .prompt
            .text
            .contains("=== VERDICT CONTRACT ===")
    );

    cancel_running_task(&app, &session, task3).await;

    // Unavailable model selections are passed through unchanged (and evaluated by the worker)
    // instead of being silently substituted by the server.
    let response = send_json(
        &app,
        Method::PATCH,
        &format!("{agents_path}/{programmer_agent_id}"),
        session.mutation_headers(),
        Some(&agent_patch(
            Some(" unavailable / provider-model "),
            "MILO_AGENT_MARKER: keep the diff focused.",
        )),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let (task4, _) = queue_task(&app.pool, project, owner, now, "Unavailable model task").await;
    let (claimed4, payload4) = claim_payload(&app, &worker_token, worker_id).await;
    assert_eq!(claimed4.task_id.expect("task").as_uuid(), task4);
    assert_eq!(
        payload4
            .implementation
            .as_ref()
            .and_then(|selection| selection.model.as_deref()),
        Some("unavailable/provider-model")
    );
    assert_eq!(
        payload4
            .implementation
            .as_ref()
            .and_then(|selection| selection.model_source),
        Some(RunTaskModelSource::Agent)
    );
    assert_eq!(
        payload4
            .reviewer
            .as_ref()
            .and_then(|selection| selection.model.as_deref()),
        Some("openai/gpt-6.3-astra#high"),
        "unavailable implementation model must never leak into reviewer selection"
    );

    // A rejected unexpected provider substitution keeps the runtime-reported model in the
    // persisted run detail and evidence event while surfacing the explicit configuration failure.
    sqlx::query("UPDATE worker_commands SET status = 'running' WHERE id = $1")
        .bind(claimed4.command_id.as_uuid())
        .execute(&app.pool)
        .await
        .expect("mark substitution command running");
    let run4 = claimed4.run_id.expect("run id").as_uuid();
    let mut failed_stats = Metadata::new();
    failed_stats.insert(
        "requested_model".to_owned(),
        serde_json::json!("unavailable/provider-model"),
    );
    failed_stats.insert("model_source".to_owned(), serde_json::json!("agent"));
    let failed_result = RunTaskResult {
        orchestrator_plan: None,
        branch_name: Some(format!("atrium/task-{task4}")),
        base_branch: Some("dev".to_owned()),
        base_commit: Some("base111".to_owned()),
        head_commit: None,
        commits: Vec::new(),
        changed_files: Vec::new(),
        diff_stat: None,
        diff_summary: None,
        verify: None,
        agent: Some(AgentRunStats {
            session_id: Some("ses_at_s03_substituted".to_owned()),
            model: Some("anthropic/runtime-reported-model".to_owned()),
            duration_ms: Some(15),
            usage: TokenUsage {
                input_tokens: 4,
                output_tokens: 2,
                cost_micros: 50,
            },
            stats: failed_stats,
        }),
        reviewer: None,
        failure: Some(RunTaskFailure {
            reason: WireFailureReason::ConfigurationFailed,
            classification: ProtocolFailureClass::Infrastructure,
            message: "Unexpected provider substitution was rejected explicitly.".to_owned(),
            diagnostics: Metadata::new(),
            retryable: false,
        }),
        dirty_tree: false,
        summary: Some("Run failed: unexpected provider substitution.".to_owned()),
        artifacts: Vec::new(),
        audit_report: None,
    };
    service
        .complete_command(
            &CompleteCommandRequest {
                command_id: claimed4.command_id.as_uuid(),
                worker_id,
                lease_id: claimed4.lease_id.as_uuid(),
                lease_token: claimed4.lease_token.clone(),
                idempotency_key: Some(claimed4.idempotency_key.clone()),
                status: CommandCompletionStatus::Failed,
                result: Some(serde_json::to_value(&failed_result).expect("failed result json")),
                error: Some(
                    serde_json::to_value(CommandError::new(
                        "model_provider_substituted",
                        ProtocolFailureClass::Infrastructure,
                        false,
                        "Unexpected provider substitution was rejected explicitly.",
                    ))
                    .expect("error json"),
                ),
                usage: None,
                artifacts: Vec::new(),
                started_at: Some(now),
                finished_at: Some(now + time::Duration::seconds(4)),
                now: now + time::Duration::seconds(4),
            },
            app.state.worker_completion_hook(),
        )
        .await
        .expect("complete rejected run_task");

    let failed_detail = send(
        &app,
        Method::GET,
        &format!("/api/v1/runs/{run4}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        failed_detail.status,
        StatusCode::OK,
        "{}",
        failed_detail.text
    );
    assert_eq!(
        failed_detail.body["evidence"]["agent_model"], "anthropic/runtime-reported-model",
        "runtime-reported model evidence must survive rejected provider substitution"
    );
    assert_eq!(
        failed_detail.body["evidence"]["failure"]["reason"],
        "configuration_failed"
    );
    let failed_events = send(
        &app,
        Method::GET,
        &format!("/api/v1/runs/{run4}/events?limit=200"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        failed_events.status,
        StatusCode::OK,
        "{}",
        failed_events.text
    );
    let failed_evidence_event = failed_events.body["items"]
        .as_array()
        .expect("events")
        .iter()
        .find(|event| {
            event["type"] == "run.event"
                && event["payload"]["event_type"] == "run.evidence_recorded"
        })
        .expect("failed evidence event");
    assert_eq!(
        failed_evidence_event["payload"]["agent"]["model"],
        "anthropic/runtime-reported-model"
    );
}

async fn claim_during_routing_edits(
    app: &TestApp,
    session: &p7_03_support::Session,
    task: Uuid,
    team: Uuid,
    token: &str,
    worker: Uuid,
) -> RunTaskPayload {
    // Both prompts are now prepared inside the claim transaction. An edit
    // started during assembly must wait, then see the active assignment.
    let queue = QueueService::new(app.pool.clone());
    let initial = queue.get_task(task).await.unwrap().unwrap();
    let path = format!("/api/v1/tasks/{task}");
    let mut barrier = app.pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE review_decisions IN ACCESS EXCLUSIVE MODE")
        .execute(barrier.as_mut())
        .await
        .unwrap();
    let ((_, payload), conflict) = tokio::join!(claim_payload(app, token, worker), async {
        support::db::wait_for_lock_wait(&app.pool, "FROM review_decisions", None, "envelope").await;
        let visible = queue.get_task(task).await.unwrap().unwrap();
        assert_eq!(visible.revision, initial.revision);
        assert_eq!(visible.attempts_used, 0);
        let change = json!({"role_key":"reviewer", "title":"must roll back"});
        let edit = send_json(
            app,
            Method::PATCH,
            &path,
            session.mutation_headers(),
            Some(&change),
        );
        tokio::pin!(edit);
        tokio::select! {
            result = &mut edit => panic!("routing edit raced the claim: {}", result.status),
            () = support::db::wait_for_lock_wait(
                &app.pool, "FROM projects p JOIN tasks t", Some(false), "routing edit"
            ) => {}
        }
        barrier.commit().await.unwrap();
        edit.await
    });
    assert_eq!(conflict.status, StatusCode::CONFLICT, "{}", conflict.text);
    let before = queue.get_task(task).await.unwrap().unwrap();
    assert_eq!(before.title, initial.title);
    assert_eq!(before.attempts_used, 1);
    assert_eq!(before.role_key, initial.role_key);
    assert_ne!(before.team_id, Some(team));
    let outsider = login(app, "routing-outsider@example.test").await;
    let denied = send_json(
        app,
        Method::PATCH,
        &path,
        outsider.mutation_headers(),
        Some(&json!({"role_key":"reviewer"})),
    )
    .await;
    assert_eq!(denied.status, StatusCode::NOT_FOUND, "{}", denied.text);
    let unknown = send_json(
        app,
        Method::PATCH,
        &path,
        session.mutation_headers(),
        Some(&json!({"team_id":Uuid::now_v7()})),
    )
    .await;
    assert_eq!(
        unknown.body["error"]["code"], "validation_failed",
        "{}",
        unknown.text
    );
    for change in [
        json!({"role_key":"reviewer", "title":"must roll back"}),
        json!({"role_key":null}),
        json!({"team_id":team}),
        json!({"required_capabilities":["gpu"]}),
    ] {
        let result = send_json(
            app,
            Method::PATCH,
            &path,
            session.mutation_headers(),
            Some(&change),
        )
        .await;
        assert_eq!(
            result.status,
            StatusCode::CONFLICT,
            "{change}: {}",
            result.text
        );
    }
    let after = queue.get_task(task).await.unwrap().unwrap();
    assert_eq!(after.revision, before.revision);
    assert_eq!(after.title, before.title);
    assert_eq!(after.role_key.as_deref(), Some("programmer"));
    assert_eq!(after.team_id, before.team_id);
    assert_eq!(after.required_capabilities, before.required_capabilities);
    let result = send_json(
        app,
        Method::PATCH,
        &path,
        session.mutation_headers(),
        Some(&json!({"priority":7,"role_key":"programmer","required_capabilities":[]})),
    )
    .await;
    assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    assert_eq!(queue.get_task(task).await.unwrap().unwrap().priority, 7);
    payload
}

#[tokio::test]
async fn temporary_desk_does_not_inherit_the_busy_permanent_agents_private_overrides() {
    let Some(db) = migrated_test_db_or_skip("at_s03_temporary_model").await else {
        return;
    };
    let now = dt("2026-12-22T11:00:00.000Z");
    let app = TestApp::new(&db, now);
    let (owner, session, project) =
        create_project_fixture(&app, "at-s03-temp@example.test", "at-s03-temp").await;
    let permanent: Uuid = sqlx::query_scalar(
        "UPDATE agent_instances SET model = 'acme/desk-only', config = $2 \
         WHERE project_id = $1 AND role_key = 'programmer' RETURNING id",
    )
    .bind(project)
    .bind(json!({"instructions":"PERMANENT_DESK_ONLY"}))
    .fetch_one(&app.pool)
    .await
    .unwrap();
    let response = send_json(&app, Method::POST,
        &format!("/api/v1/projects/{project}/temporary-agent-boosts"),
        session.mutation_headers(),
        Some(&json!({"mode":"duration","duration_minutes":30,"roles":[{"role_key":"programmer","agents":1}]})),
    ).await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let temp_id = response.body["boost"]["agents"][0]["id"].as_str().unwrap();
    let (worker, token) = issue_worker(&app, owner, project, "wk_at_s03_temp").await;
    seed_account(&app.pool, "routing-outsider@example.test", "member").await;
    let team = Uuid::now_v7();
    sqlx::query("INSERT INTO teams (id,project_id,name,slug) VALUES ($1,$2,'Other','other')")
        .bind(team)
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    let (first_task, _) = queue_task(&app.pool, project, owner, now, "Permanent desk").await;
    let first = claim_during_routing_edits(&app, &session, first_task, team, &token, worker).await;
    assert_eq!(
        first.implementation.as_ref().unwrap().agent_id,
        Some(permanent.to_string())
    );
    assert_eq!(first.model.as_deref(), Some("acme/desk-only"));
    assert!(first.agent_prompt.text.contains("PERMANENT_DESK_ONLY"));
    let (task, _) = queue_task(&app.pool, project, owner, now, "Temporary desk").await;
    // The permanent desk is busy and its private model is still advertised. A
    // temporary agent must wait for the inherited role model without taking a slot.
    sqlx::query("UPDATE workers SET capabilities = jsonb_set(capabilities, '{opencode,models}', $2) WHERE id = $1")
        .bind(worker)
        .bind(json!(["acme/desk-only", "openai/gpt-6.3-astra"]))
        .execute(&app.pool)
        .await
        .unwrap();
    let response = send_json(
        &app, Method::POST, "/api/v1/worker/commands/claim", worker_headers(&token),
        Some(&json!({"worker_id":worker, "available_slots":1, "supported_kinds":["run_task"], "wait_ms":0})),
    ).await;
    assert_eq!(response.status, StatusCode::NO_CONTENT, "{}", response.text);
    let paused: (String, i32, bool, Option<Uuid>, String) = sqlx::query_as(
        "SELECT t.status, t.attempts_used, EXISTS(SELECT 1 FROM runs WHERE task_id=t.id),
                p.agent_id, p.required_model FROM tasks t JOIN model_availability_pauses p
                ON p.task_id=t.id WHERE t.id=$1 AND p.status='active'",
    )
    .bind(task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        paused,
        (
            "ready".into(),
            0,
            false,
            None,
            "deepseek/deepseek-flash".into()
        )
    );
    sqlx::query("UPDATE workers SET capabilities = jsonb_set(capabilities, '{opencode,models}', $2) WHERE id = $1")
        .bind(worker)
        .bind(json!(["deepseek/deepseek-flash", "openai/gpt-6.3-astra"]))
        .execute(&app.pool)
        .await
        .unwrap();
    let second = claim_during_routing_edits(&app, &session, task, team, &token, worker).await;
    let resolved: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM model_availability_pauses WHERE task_id=$1 AND status='resolved'",
    )
    .bind(task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(resolved, 1);
    let assignment: (Option<Uuid>, Uuid, String) = sqlx::query_as(
        "SELECT agent_id, temporary_agent_id, dispatched_model FROM runs WHERE task_id = $1",
    )
    .bind(task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(assignment.0, None);
    assert_eq!(assignment.1.to_string(), temp_id);
    assert_eq!(
        second.implementation.as_ref().unwrap().agent_id.as_deref(),
        Some(temp_id)
    );
    assert_eq!(assignment.2, "deepseek/deepseek-flash");
    assert_eq!(second.model.as_deref(), Some(assignment.2.as_str()));
    assert!(!second.agent_prompt.text.contains("PERMANENT_DESK_ONLY"));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn api_competing_agents_keep_model_identity_and_instructions_on_same_agent() {
    let Some(db) = migrated_test_db_or_skip("at_s03_api_competing_agents").await else {
        return;
    };
    let now = dt("2026-12-22T11:00:00.000Z");
    let app = TestApp::new(&db, now);
    let (owner, session, project) =
        create_project_fixture(&app, "at-s03-competing@example.test", "at-s03-competing").await;
    let team_id = default_team_id(&app, &session, project).await;
    let roles_path = format!("/api/v1/projects/{project}/roles");
    let agents_path = format!("/api/v1/projects/{project}/agents");

    let programmer_role = get_item(
        &app,
        session.read_headers(),
        &roles_path,
        "key",
        "programmer",
    )
    .await;
    let programmer_role_id = programmer_role["id"].as_str().unwrap();
    let milo = get_item(&app, session.read_headers(), &agents_path, "name", "Milo").await;
    let milo_id = milo["id"].as_str().unwrap().to_owned();
    let vera = get_item(&app, session.read_headers(), &agents_path, "name", "Vera").await;
    let vera_id = vera["id"].as_str().unwrap().to_owned();

    // Shared role fallback and first competing agent instructions.
    let response = send_json(
        &app,
        Method::PATCH,
        &format!("{roles_path}/{programmer_role_id}"),
        session.mutation_headers(),
        Some(&json!({
            "model": "acme/shared-programmer-role",
            "variant": "fast",
            "prompt": "SHARED_PROGRAMMER_ROLE_MARKER: shared implementation instructions.",
            "expected_revision": 1
        })),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let response = send_json(
        &app,
        Method::PATCH,
        &format!("{agents_path}/{milo_id}"),
        session.mutation_headers(),
        Some(&json!({
            "config": {"instructions": "FIRST_COMPETING_AGENT_MARKER: first desk instructions."},
            "expected_revision": 1
        })),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);

    // Second programmer agent has an explicit model override and lower selection priority by desk.
    let second_agent = send_json(
        &app,
        Method::POST,
        &agents_path,
        session.mutation_headers(),
        Some(&json!({
            "name": "Milo Two",
            "role_key": "programmer",
            "team_id": team_id,
            "desk_index": 5,
            "model": " acme / competing-agent #high ",
            "config": {"instructions": "SECOND_COMPETING_AGENT_MARKER: explicit model agent instructions."}
        })),
    )
    .await;
    assert_eq!(second_agent.status, StatusCode::OK, "{}", second_agent.text);
    let second_agent_id = second_agent.body["id"]
        .as_str()
        .expect("second agent id")
        .to_owned();
    assert_ne!(second_agent_id, milo_id);
    // Keep creation order independent of the database server's wall clock vs TestApp's
    // manual clock. A later explicit override must win over the older default desk.
    sqlx::query("UPDATE agent_instances SET created_at = $2 WHERE id = $1")
        .bind(Uuid::parse_str(&milo_id).unwrap())
        .bind(now - time::Duration::days(1))
        .execute(&app.pool)
        .await
        .unwrap();

    let (worker_id, worker_token) = issue_worker(&app, owner, project, "wk_at_s03_competing").await;
    let (task1, _) = queue_task(
        &app.pool,
        project,
        owner,
        now,
        "Competing agents explicit model",
    )
    .await;
    let (claimed1, payload1) = claim_payload(&app, &worker_token, worker_id).await;
    assert_eq!(claimed1.task_id.expect("task").as_uuid(), task1);
    let implementation1 = payload1.implementation.as_ref().expect("implementation");
    assert_eq!(
        implementation1.agent_id.as_deref(),
        Some(second_agent_id.as_str()),
        "agent identity must come from the same agent that supplied the explicit model"
    );
    assert_eq!(
        implementation1.model.as_deref(),
        Some("acme/competing-agent#high")
    );
    assert_eq!(
        implementation1.model_source,
        Some(RunTaskModelSource::Agent)
    );
    assert_eq!(payload1.agent_model, implementation1.model);
    let assigned: (Option<Uuid>, Option<String>) =
        sqlx::query_as("SELECT agent_id, dispatched_model FROM runs WHERE task_id = $1")
            .bind(task1)
            .fetch_one(&app.pool)
            .await
            .expect("claimed run");
    assert_eq!(
        assigned.0.map(|id| id.to_string()),
        implementation1.agent_id,
        "the allocated capacity and the model/instructions must belong to one agent"
    );
    assert_eq!(assigned.1, implementation1.model);
    assert_eq!(payload1.model, implementation1.model);
    assert!(
        payload1
            .agent_prompt
            .text
            .contains("SECOND_COMPETING_AGENT_MARKER")
    );
    assert!(
        payload1
            .agent_prompt
            .text
            .contains("SHARED_PROGRAMMER_ROLE_MARKER")
    );
    assert!(
        !payload1
            .agent_prompt
            .text
            .contains("FIRST_COMPETING_AGENT_MARKER"),
        "instructions from the competing unselected agent must not leak into the prompt"
    );
    let reviewer1 = payload1.reviewer.as_ref().expect("reviewer");
    assert_eq!(reviewer1.agent_id.as_deref(), Some(vera_id.as_str()));
    assert_eq!(
        reviewer1.model.as_deref(),
        Some("openai/gpt-6.3-astra#high")
    );
    assert_ne!(reviewer1.agent_id, implementation1.agent_id);
    assert_ne!(reviewer1.model, implementation1.model);

    // A concurrent second claim must use the available desk even though the busy agent
    // retains its explicit model. Selecting the model again by role would reuse the first.
    let (task2, _) = queue_task(
        &app.pool,
        project,
        owner,
        now,
        "Competing agents role fallback",
    )
    .await;
    let (claimed2, payload2) = claim_payload(&app, &worker_token, worker_id).await;
    assert_eq!(claimed2.task_id.expect("task").as_uuid(), task2);
    let implementation2 = payload2.implementation.as_ref().expect("implementation");
    assert_eq!(
        implementation2.agent_id.as_deref(),
        Some(milo_id.as_str()),
        "only Milo is available while the explicit override is in use"
    );
    assert_eq!(
        implementation2.model.as_deref(),
        Some("acme/shared-programmer-role#fast")
    );
    assert_eq!(implementation2.model_source, Some(RunTaskModelSource::Role));
    assert!(
        payload2
            .agent_prompt
            .text
            .contains("FIRST_COMPETING_AGENT_MARKER")
    );
    assert!(
        !payload2
            .agent_prompt
            .text
            .contains("SECOND_COMPETING_AGENT_MARKER"),
        "instructions from the unselected competing agent must stay out of the prompt"
    );
    assert_eq!(payload2.agent_model, implementation2.model);
    let allocated: (Uuid, String) =
        sqlx::query_as("SELECT agent_id, dispatched_model FROM runs WHERE task_id = $1")
            .bind(task2)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(allocated.0.to_string(), milo_id);
    assert_eq!(Some(allocated.1), implementation2.model);

    // Restore both desks and verify deterministic selection after clearing the override.
    for task in [task1, task2] {
        cancel_running_task(&app, &session, task).await;
    }
    let response = send_json(
        &app,
        Method::PATCH,
        &format!("{agents_path}/{second_agent_id}"),
        session.mutation_headers(),
        Some(&json!({"model": null, "expected_revision": 1})),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let (task3, _) = queue_task(&app.pool, project, owner, now, "Cleared override").await;
    let (claimed3, payload3) = claim_payload(&app, &worker_token, worker_id).await;
    assert_eq!(claimed3.task_id.expect("task").as_uuid(), task3);
    let implementation3 = payload3.implementation.as_ref().unwrap();
    assert_eq!(implementation3.agent_id, implementation2.agent_id);
    assert_eq!(implementation3.model, implementation2.model);
    assert!(
        payload3
            .agent_prompt
            .text
            .contains("FIRST_COMPETING_AGENT_MARKER")
    );
    assert!(
        !payload3
            .agent_prompt
            .text
            .contains("SECOND_COMPETING_AGENT_MARKER")
    );
}

#[tokio::test]
async fn api_team_scoped_roles_drive_matching_phase_model_agent_name_and_instructions() {
    let Some(db) = migrated_test_db_or_skip("at_s03_api_team_scoped_roles").await else {
        return;
    };
    let now = dt("2026-12-22T12:00:00.000Z");
    let app = TestApp::new(&db, now);
    let (owner, session, project) =
        create_project_fixture(&app, "at-s03-team-role@example.test", "at-s03-team-role").await;
    let team_id = default_team_id(&app, &session, project).await;
    let roles_path = format!("/api/v1/projects/{project}/roles");
    let agents_path = format!("/api/v1/projects/{project}/agents");

    let programmer_role = get_item(
        &app,
        session.read_headers(),
        &roles_path,
        "key",
        "programmer",
    )
    .await;
    let reviewer_role =
        get_item(&app, session.read_headers(), &roles_path, "key", "reviewer").await;
    let programmer_role_id = programmer_role["id"].as_str().unwrap();
    let reviewer_role_id = reviewer_role["id"].as_str().unwrap();
    let milo = get_item(&app, session.read_headers(), &agents_path, "name", "Milo").await;
    let milo_id = milo["id"].as_str().unwrap().to_owned();
    let vera = get_item(&app, session.read_headers(), &agents_path, "name", "Vera").await;
    let vera_id = vera["id"].as_str().unwrap().to_owned();

    for (role_id, model, prompt) in [
        (
            programmer_role_id,
            "acme/shared-programmer-model",
            "SHARED_PROGRAMMER_ROLE_MARKER: shared instructions.",
        ),
        (
            reviewer_role_id,
            "acme/shared-reviewer-model",
            "SHARED_REVIEWER_ROLE_MARKER: shared review instructions.",
        ),
    ] {
        let response = send_json(
            &app,
            Method::PATCH,
            &format!("{roles_path}/{role_id}"),
            session.mutation_headers(),
            Some(&json!({"model": model, "prompt": prompt, "expected_revision": 1})),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }
    for (agent_id, marker) in [
        (&milo_id, "MILO_TEAM_SCOPE_AGENT_MARKER"),
        (&vera_id, "VERA_TEAM_SCOPE_AGENT_MARKER"),
    ] {
        let response = send_json(
            &app,
            Method::PATCH,
            &format!("{agents_path}/{agent_id}"),
            session.mutation_headers(),
            Some(&json!({
                "config": {"instructions": format!("{marker}: configured agent instructions.")},
                "expected_revision": 1
            })),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }

    let other_team = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/teams"),
        session.mutation_headers(),
        Some(&json!({"name": "Other Team"})),
    )
    .await;
    assert_eq!(other_team.status, StatusCode::OK, "{}", other_team.text);
    let other_team_id = other_team.body["id"]
        .as_str()
        .expect("other team id")
        .to_owned();

    // Team-scoped overrides for the task's team, plus an unrelated team role that must not leak.
    for (key, name, agent_name, model, variant, prompt, team_scope) in [
        (
            "programmer",
            "Team Programmer",
            "team-programmer",
            "acme/team-programmer",
            Some("low"),
            "TEAM_PROGRAMMER_ROLE_MARKER: team implementation instructions.",
            team_id.to_string(),
        ),
        (
            "reviewer",
            "Team Reviewer",
            "team-reviewer",
            "acme/team-reviewer",
            None,
            "TEAM_REVIEWER_ROLE_MARKER: team read-only review instructions.",
            team_id.to_string(),
        ),
        (
            "programmer",
            "Other Team Programmer",
            "other-team-programmer",
            "acme/other-team-programmer",
            None,
            "OTHER_TEAM_PROGRAMMER_ROLE_MARKER: wrong team instructions.",
            other_team_id,
        ),
    ] {
        let response = send_json(
            &app,
            Method::POST,
            &roles_path,
            session.mutation_headers(),
            Some(&json!({
                "key": key,
                "name": name,
                "team_id": team_scope,
                "agent_name": agent_name,
                "model": model,
                "variant": variant,
                "prompt": prompt
            })),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }

    let (worker_id, worker_token) = issue_worker(&app, owner, project, "wk_at_s03_team_role").await;
    let (task, _) = queue_task(&app.pool, project, owner, now, "Team scoped role task").await;
    let (claimed, payload) = claim_payload(&app, &worker_token, worker_id).await;
    assert_eq!(claimed.task_id.expect("task").as_uuid(), task);
    let implementation = payload.implementation.as_ref().expect("implementation");
    assert_eq!(implementation.agent_id.as_deref(), Some(milo_id.as_str()));
    assert_eq!(
        implementation.agent_name.as_deref(),
        Some("team-programmer")
    );
    assert_eq!(
        implementation.model.as_deref(),
        Some("acme/team-programmer#low")
    );
    assert_eq!(implementation.model_source, Some(RunTaskModelSource::Role));
    assert!(
        payload
            .agent_prompt
            .text
            .contains("TEAM_PROGRAMMER_ROLE_MARKER")
    );
    assert!(
        payload
            .agent_prompt
            .text
            .contains("MILO_TEAM_SCOPE_AGENT_MARKER")
    );
    assert!(
        !payload
            .agent_prompt
            .text
            .contains("SHARED_PROGRAMMER_ROLE_MARKER")
    );
    assert!(
        !payload
            .agent_prompt
            .text
            .contains("OTHER_TEAM_PROGRAMMER_ROLE_MARKER")
    );
    assert!(!payload.agent_prompt.text.contains("REVIEWER_ROLE_MARKER"));

    let reviewer = payload.reviewer.as_ref().expect("reviewer");
    assert_eq!(reviewer.agent_id.as_deref(), Some(vera_id.as_str()));
    assert_eq!(reviewer.agent_name.as_deref(), Some("team-reviewer"));
    assert_eq!(reviewer.model.as_deref(), Some("acme/team-reviewer"));
    assert_eq!(reviewer.model_source, Some(RunTaskModelSource::Role));
    assert!(
        payload
            .reviewer_template
            .prompt
            .text
            .contains("TEAM_REVIEWER_ROLE_MARKER")
    );
    assert!(
        payload
            .reviewer_template
            .prompt
            .text
            .contains("VERA_TEAM_SCOPE_AGENT_MARKER")
    );
    assert!(
        !payload
            .reviewer_template
            .prompt
            .text
            .contains("SHARED_REVIEWER_ROLE_MARKER")
    );
    assert!(
        payload
            .reviewer_template
            .prompt
            .text
            .contains("=== VERDICT CONTRACT ===")
    );
    assert_eq!(
        payload.agent_model.as_deref(),
        Some("acme/team-programmer#low")
    );
    assert_eq!(
        payload.reviewer_model.as_deref(),
        Some("acme/team-reviewer")
    );
    assert_ne!(implementation.agent_id, reviewer.agent_id);
    assert_ne!(implementation.model, reviewer.model);
}

#[tokio::test]
async fn api_custom_role_without_model_resolves_genuine_worker_default_and_independent_reviewer() {
    let Some(db) = migrated_test_db_or_skip("at_s03_api_worker_default").await else {
        return;
    };
    let now = dt("2026-12-22T13:00:00.000Z");
    let app = TestApp::new(&db, now);
    let (owner, session, project) = create_project_fixture(
        &app,
        "at-s03-worker-default@example.test",
        "at-s03-worker-default",
    )
    .await;
    let team_id = default_team_id(&app, &session, project).await;
    let roles_path = format!("/api/v1/projects/{project}/roles");
    let agents_path = format!("/api/v1/projects/{project}/agents");
    let vera = get_item(&app, session.read_headers(), &agents_path, "name", "Vera").await;
    let vera_id = vera["id"].as_str().unwrap().to_owned();

    // A custom role outside the instance-wide default table has no model layer configured.
    let custom_role = send_json(
        &app,
        Method::POST,
        &roles_path,
        session.mutation_headers(),
        Some(&json!({
            "key": "release_captain",
            "name": "Release Captain",
            "team_id": team_id,
            "agent_name": "release-captain",
            "prompt": "CUSTOM_ROLE_RELEASE_MARKER: coordinate the release.",
            "permissions": {"edit": "allow", "shell": "allow", "subagent": "deny"}
        })),
    )
    .await;
    assert_eq!(custom_role.status, StatusCode::OK, "{}", custom_role.text);
    assert_eq!(custom_role.body["effective_model_source"], "worker_default");
    assert!(custom_role.body.get("effective_model").is_none());
    let custom_role_id = custom_role.body["id"]
        .as_str()
        .expect("custom role id")
        .to_owned();

    let custom_agent = send_json(
        &app,
        Method::POST,
        &agents_path,
        session.mutation_headers(),
        Some(&json!({
            "name": "Captain Custom",
            "role_key": "release_captain",
            "team_id": team_id,
            "config": {"instructions": "CUSTOM_AGENT_RELEASE_MARKER: stay scoped to the release."}
        })),
    )
    .await;
    assert_eq!(custom_agent.status, StatusCode::OK, "{}", custom_agent.text);
    assert_eq!(
        custom_agent.body["effective_model_source"],
        "worker_default"
    );
    assert!(custom_agent.body.get("effective_model").is_none());
    assert_eq!(
        custom_agent.body["role_id"].as_str(),
        Some(custom_role_id.as_str())
    );
    let custom_agent_id = custom_agent.body["id"]
        .as_str()
        .expect("custom agent id")
        .to_owned();

    let (worker_id, worker_token) =
        issue_worker(&app, owner, project, "wk_at_s03_worker_default").await;
    let (task, _) = queue_task_for_role(
        &app.pool,
        project,
        owner,
        now,
        "Genuine worker default task",
        "release_captain",
    )
    .await;
    let (claimed, payload) = claim_payload(&app, &worker_token, worker_id).await;
    assert_eq!(claimed.task_id.expect("task").as_uuid(), task);

    let implementation = payload.implementation.as_ref().expect("implementation");
    assert_eq!(implementation.role_key.as_deref(), Some("release_captain"));
    assert_eq!(
        implementation.agent_id.as_deref(),
        Some(custom_agent_id.as_str())
    );
    assert_eq!(
        implementation.agent_name.as_deref(),
        Some("release-captain")
    );
    assert_eq!(
        implementation.model, None,
        "no server layer may substitute a model for a custom role without a configured default"
    );
    assert_eq!(
        implementation.model_source,
        Some(RunTaskModelSource::WorkerDefault)
    );
    assert_eq!(payload.agent_model, None);
    assert!(
        payload
            .agent_prompt
            .text
            .contains("CUSTOM_ROLE_RELEASE_MARKER")
    );
    assert!(
        payload
            .agent_prompt
            .text
            .contains("CUSTOM_AGENT_RELEASE_MARKER")
    );

    let reviewer = payload.reviewer.as_ref().expect("reviewer");
    assert_eq!(reviewer.agent_id.as_deref(), Some(vera_id.as_str()));
    assert_eq!(
        reviewer.model.as_deref(),
        Some("openai/gpt-6.3-astra#high"),
        "independent reviewer keeps its own canonical global default"
    );
    assert_eq!(reviewer.model_source, Some(RunTaskModelSource::Role));
    assert_eq!(
        payload.reviewer_model.as_deref(),
        Some("openai/gpt-6.3-astra#high")
    );
    assert_ne!(implementation.agent_id, reviewer.agent_id);
    assert_ne!(implementation.model, reviewer.model);
    assert!(
        payload
            .reviewer_template
            .prompt
            .text
            .contains("=== VERDICT CONTRACT ===")
    );
}

#[tokio::test]
async fn api_failed_sessions_never_persist_malformed_or_credential_reported_models() {
    let Some(db) = migrated_test_db_or_skip("at_s03_api_failed_reported_models").await else {
        return;
    };
    let now = dt("2026-12-22T15:00:00.000Z");
    let app = TestApp::new(&db, now);
    let (owner, session, project) = create_project_fixture(
        &app,
        "at-s03-failed-models@example.test",
        "at-s03-failed-models",
    )
    .await;
    let (worker_id, worker_token) =
        issue_worker(&app, owner, project, "wk_at_s03_failed_models").await;
    let service = QueueService::new(app.pool.clone());
    let rejected_models = [
        ("missing-provider-slash", "missing-provider-slash"),
        (
            "openai/sk-1234567890abcdefghijklmnopqrstuv",
            "sk-1234567890abcdefghijklmnopqrstuv",
        ),
        (
            "https://alice:hunter2@models.example.test/openai/gpt",
            "hunter2",
        ),
    ];

    for (reported_model, forbidden) in rejected_models {
        // Failed implementation session.
        let (task, _) = queue_task(
            &app.pool,
            project,
            owner,
            now,
            "Failed implementation reported model",
        )
        .await;
        let (claimed, _) = claim_payload(&app, &worker_token, worker_id).await;
        assert_eq!(claimed.task_id.expect("task").as_uuid(), task);
        sqlx::query("UPDATE worker_commands SET status = 'running' WHERE id = $1")
            .bind(claimed.command_id.as_uuid())
            .execute(&app.pool)
            .await
            .expect("mark command running");
        let run_id = claimed.run_id.expect("run id").as_uuid();
        let result = RunTaskResult {
            orchestrator_plan: None,
            branch_name: Some(format!("atrium/task-{task}")),
            base_branch: Some("dev".to_owned()),
            base_commit: Some("base111".to_owned()),
            head_commit: None,
            commits: Vec::new(),
            changed_files: Vec::new(),
            diff_stat: None,
            diff_summary: None,
            verify: None,
            agent: Some(AgentRunStats {
                session_id: Some("ses_at_s03_failed_impl".to_owned()),
                model: Some(reported_model.to_owned()),
                duration_ms: Some(10),
                usage: TokenUsage {
                    input_tokens: 3,
                    output_tokens: 1,
                    cost_micros: 10,
                },
                stats: Metadata::new(),
            }),
            reviewer: None,
            failure: Some(RunTaskFailure {
                reason: WireFailureReason::OpencodeFailed,
                classification: ProtocolFailureClass::Task,
                message: "Implementation session failed before completion.".to_owned(),
                diagnostics: Metadata::new(),
                retryable: false,
            }),
            dirty_tree: false,
            summary: Some("Run failed.".to_owned()),
            artifacts: Vec::new(),
            audit_report: None,
        };
        let outcome = service
            .complete_command(
                &CompleteCommandRequest {
                    command_id: claimed.command_id.as_uuid(),
                    worker_id,
                    lease_id: claimed.lease_id.as_uuid(),
                    lease_token: claimed.lease_token.clone(),
                    idempotency_key: Some(claimed.idempotency_key.clone()),
                    status: CommandCompletionStatus::Failed,
                    result: Some(serde_json::to_value(&result).expect("result json")),
                    error: Some(
                        serde_json::to_value(CommandError::new(
                            "opencode_failed",
                            ProtocolFailureClass::Task,
                            false,
                            "Implementation session failed before completion.",
                        ))
                        .expect("error json"),
                    ),
                    usage: None,
                    artifacts: Vec::new(),
                    started_at: Some(now),
                    finished_at: Some(now + time::Duration::seconds(3)),
                    now: now + time::Duration::seconds(3),
                },
                app.state.worker_completion_hook(),
            )
            .await
            .expect("complete failed implementation run_task");
        assert!(
            !outcome.stored_result.to_string().contains(forbidden),
            "rejected implementation model must not appear in stored command result"
        );
        let stored: Value = sqlx::query_scalar("SELECT result FROM worker_commands WHERE id = $1")
            .bind(claimed.command_id.as_uuid())
            .fetch_one(&app.pool)
            .await
            .expect("stored command result");
        assert!(
            !stored.to_string().contains(forbidden),
            "rejected implementation model leaked into persisted command result: {stored}"
        );
        let detail = send(
            &app,
            Method::GET,
            &format!("/api/v1/runs/{run_id}"),
            session.read_headers(),
            None,
        )
        .await;
        assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
        assert!(
            detail.body["evidence"]["agent_model"].is_null(),
            "rejected implementation model must not appear in run detail: {}",
            detail.text
        );
        assert!(
            !detail.text.contains(forbidden),
            "rejected implementation model leaked into run detail: {}",
            detail.text
        );
        let events = send(
            &app,
            Method::GET,
            &format!("/api/v1/runs/{run_id}/events?limit=200"),
            session.read_headers(),
            None,
        )
        .await;
        assert_eq!(events.status, StatusCode::OK, "{}", events.text);
        assert!(
            !events.text.contains(forbidden),
            "rejected implementation model leaked into run event evidence: {}",
            events.text
        );
        let evidence_event = events.body["items"]
            .as_array()
            .expect("events")
            .iter()
            .find(|event| {
                event["type"] == "run.event"
                    && event["payload"]["event_type"] == "run.evidence_recorded"
            })
            .expect("evidence event");
        assert!(
            evidence_event["payload"]["agent"]["model"].is_null(),
            "rejected implementation model must not be persisted in evidence payload"
        );

        // Failed independent reviewer session.
        let (task, _) = queue_task(
            &app.pool,
            project,
            owner,
            now,
            "Failed reviewer reported model",
        )
        .await;
        let (claimed, _) = claim_payload(&app, &worker_token, worker_id).await;
        assert_eq!(claimed.task_id.expect("task").as_uuid(), task);
        sqlx::query("UPDATE worker_commands SET status = 'running' WHERE id = $1")
            .bind(claimed.command_id.as_uuid())
            .execute(&app.pool)
            .await
            .expect("mark command running");
        let run_id = claimed.run_id.expect("run id").as_uuid();
        let result = RunTaskResult {
            orchestrator_plan: None,
            branch_name: Some(format!("atrium/task-{task}")),
            base_branch: Some("dev".to_owned()),
            base_commit: Some("base111".to_owned()),
            head_commit: Some("head222".to_owned()),
            commits: Vec::new(),
            changed_files: vec!["src/lib.rs".to_owned()],
            diff_stat: None,
            diff_summary: None,
            verify: Some(VerifyEvidence {
                command: "echo verify-ok".to_owned(),
                exit_code: Some(0),
                timed_out: false,
                duration_ms: 4,
                output: "verify-ok".to_owned(),
                output_truncated: false,
            }),
            agent: Some(AgentRunStats {
                session_id: Some("ses_at_s03_failed_reviewer_impl".to_owned()),
                model: Some("acme/agent-implementation".to_owned()),
                duration_ms: Some(12),
                usage: TokenUsage {
                    input_tokens: 5,
                    output_tokens: 2,
                    cost_micros: 20,
                },
                stats: Metadata::new(),
            }),
            reviewer: Some(atrium_contracts::worker::ReviewerOutcome {
                verdict: None,
                findings: Vec::new(),
                feedback: None,
                summary: None,
                failure: Some(CommandError::new(
                    "reviewer_config_failed",
                    ProtocolFailureClass::Infrastructure,
                    false,
                    "Reviewer session failed before verdict.",
                )),
                session_id: Some("rev_at_s03_failed_reviewer".to_owned()),
                model: Some(reported_model.to_owned()),
            }),
            failure: Some(RunTaskFailure {
                reason: WireFailureReason::ReviewerConfigFailed,
                classification: ProtocolFailureClass::Infrastructure,
                message: "Reviewer session failed before verdict.".to_owned(),
                diagnostics: Metadata::new(),
                retryable: false,
            }),
            dirty_tree: false,
            summary: Some("Run failed in review.".to_owned()),
            artifacts: Vec::new(),
            audit_report: None,
        };
        let outcome = service
            .complete_command(
                &CompleteCommandRequest {
                    command_id: claimed.command_id.as_uuid(),
                    worker_id,
                    lease_id: claimed.lease_id.as_uuid(),
                    lease_token: claimed.lease_token.clone(),
                    idempotency_key: Some(claimed.idempotency_key.clone()),
                    status: CommandCompletionStatus::Failed,
                    result: Some(serde_json::to_value(&result).expect("result json")),
                    error: Some(
                        serde_json::to_value(CommandError::new(
                            "reviewer_config_failed",
                            ProtocolFailureClass::Infrastructure,
                            false,
                            "Reviewer session failed before verdict.",
                        ))
                        .expect("error json"),
                    ),
                    usage: None,
                    artifacts: Vec::new(),
                    started_at: Some(now),
                    finished_at: Some(now + time::Duration::seconds(3)),
                    now: now + time::Duration::seconds(3),
                },
                app.state.worker_completion_hook(),
            )
            .await
            .expect("complete failed reviewer run_task");
        assert!(
            !outcome.stored_result.to_string().contains(forbidden),
            "rejected reviewer model must not appear in stored command result"
        );
        let stored: Value = sqlx::query_scalar("SELECT result FROM worker_commands WHERE id = $1")
            .bind(claimed.command_id.as_uuid())
            .fetch_one(&app.pool)
            .await
            .expect("stored command result");
        assert!(
            !stored.to_string().contains(forbidden),
            "rejected reviewer model leaked into persisted command result: {stored}"
        );
        let detail = send(
            &app,
            Method::GET,
            &format!("/api/v1/runs/{run_id}"),
            session.read_headers(),
            None,
        )
        .await;
        assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
        assert_eq!(
            detail.body["evidence"]["agent_model"], "acme/agent-implementation",
            "valid implementation evidence stays visible"
        );
        assert!(
            detail.body["evidence"]["reviewer_model"].is_null(),
            "rejected reviewer model must not appear in run detail: {}",
            detail.text
        );
        assert!(
            !detail.text.contains(forbidden),
            "rejected reviewer model leaked into run detail: {}",
            detail.text
        );
        let events = send(
            &app,
            Method::GET,
            &format!("/api/v1/runs/{run_id}/events?limit=200"),
            session.read_headers(),
            None,
        )
        .await;
        assert_eq!(events.status, StatusCode::OK, "{}", events.text);
        assert!(
            !events.text.contains(forbidden),
            "rejected reviewer model leaked into run event evidence: {}",
            events.text
        );
        let evidence_event = events.body["items"]
            .as_array()
            .expect("events")
            .iter()
            .find(|event| {
                event["type"] == "run.event"
                    && event["payload"]["event_type"] == "run.evidence_recorded"
            })
            .expect("evidence event");
        assert!(
            evidence_event["payload"]["reviewer"]["model"].is_null(),
            "rejected reviewer model must not be persisted in evidence payload"
        );
    }
}

//! P9-09 run evidence surfacing and human-activated knowledge learning tests (real Postgres +
//! HTTP worker/run/detail and design decision paths).

#![allow(clippy::too_many_lines, clippy::similar_names)]

mod p7_03_support;
mod support;

use atrium_contracts::common::TokenUsage;
use atrium_contracts::domain::{ReviewFindingSeverity, ReviewVerdict};
use atrium_contracts::ids::WorkerId;
use atrium_contracts::worker::{
    AgentRunStats, ClaimRequest, ClaimResponse, CommandKind, CommandResultPayload,
    CommandResultRequest, CommandResultStatus, CommitSummary, OpencodeCapability, RegisterRequest,
    RegisterResponse, ReviewerOutcome, RunTaskResult, SandboxMode, ToolchainInfo,
    ToolchainPathClass, VerifyEvidence, WORKER_PROTOCOL_VERSION, WorkerCapabilities,
    WorkerCapacity,
};
use atrium_core::TaskKind;
use atrium_server::knowledge::ActiveKnowledgeProvider;
use atrium_server::queue::{CreateTaskInput, QueueActor, QueueService, QueueTaskRequest};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use serde_json::{Value, json};
use sqlx::Row;
use time::OffsetDateTime;
use uuid::Uuid;

use p7_03_support::{
    TestApp, bearer_headers, create_agent_token, dt, login, seed_account, seed_project, send,
    send_json,
};
use support::db::migrated_test_db_or_skip;

const NOW: &str = "2026-12-15T12:35:00.000Z";
const WORKER_SCOPES: &[&str] = &[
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

fn worker_headers(token: &str) -> HeaderMap {
    let mut headers = bearer_headers(token);
    headers.insert(
        HeaderName::from_static("x-atrium-protocol"),
        HeaderValue::from_static("1"),
    );
    headers
}

fn worker_capabilities() -> WorkerCapabilities {
    WorkerCapabilities {
        disk: None,
        opencode_live: None,
        hardware: None,
        command_kinds: vec![CommandKind::RunTask],
        sandboxes: vec![SandboxMode::Process],
        toolchains: vec![ToolchainInfo {
            name: "git".to_owned(),
            version: "2.43.0".to_owned(),
            path_class: ToolchainPathClass::System,
        }],
        renderers: Vec::new(),
        opencode: OpencodeCapability {
            models: None,
            version: "0.15.2".to_owned(),
        },
        git: None,
        shell: Some("sh".to_owned()),
        labels: Vec::new(),
    }
}

fn register_body(worker_key: &str) -> Value {
    serde_json::to_value(RegisterRequest {
        protocol_version: WORKER_PROTOCOL_VERSION,
        worker_id: None,
        worker_key: Some(worker_key.to_owned()),
        name: format!("p909-{worker_key}"),
        version: "0.1.0".to_owned(),
        build_commit: "abc1234".to_owned(),
        os: "linux".to_owned(),
        arch: "x86_64".to_owned(),
        capabilities: worker_capabilities(),
        capacity: WorkerCapacity {
            slots: 2,
            recommended_slots: Some(2),
            build_capacity_slots: Some(1),
            labels: vec!["worker".to_owned()],
        },
    })
    .expect("register body")
}

async fn seed_active_knowledge(
    app: &TestApp,
    session: &p7_03_support::Session,
    project: Uuid,
    title: &str,
    stable_key: &str,
) -> String {
    let proposed = send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/knowledge/proposals"),
        session.mutation_headers(),
        Some(&json!({
            "title": title,
            "body": "Keep changes scoped, verified and reviewable.",
            "scope": "project",
            "stable_key": stable_key,
        })),
    )
    .await;
    assert_eq!(proposed.status, StatusCode::OK, "{}", proposed.text);
    let document_id = proposed.body["id"].as_str().expect("doc id").to_owned();
    let approved = send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/knowledge/{document_id}/approve"),
        session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);
    document_id
}

#[tokio::test]
async fn run_prompt_evidence_and_post_run_knowledge_proposal_require_human_activation() {
    let Some(db) = migrated_test_db_or_skip("p909_run_learning").await else {
        return;
    };
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "p909-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p909-run", "P909 Run Learning", owner).await;
    let session = login(&app, "p909-owner@example.test").await;
    sqlx::query("UPDATE projects SET verify_command = 'true' WHERE id = $1")
        .bind(project)
        .execute(&app.pool)
        .await
        .expect("set verify command");

    // Active project guideline must surface as citation evidence in run detail.
    let guideline_id = seed_active_knowledge(
        &app,
        &session,
        project,
        "Project guideline",
        "p909-guideline",
    )
    .await;

    // Migration re-apply is idempotent.
    sqlx::raw_sql(include_str!(
        "../migrations/0034_run_evidence_knowledge.sql"
    ))
    .execute(&app.pool)
    .await
    .expect("reapply 0034");

    let service = QueueService::new(app.pool.clone());
    let task = service
        .create_task(&CreateTaskInput {
            project_id: project,
            parent_id: None,
            team_id: None,
            required_capabilities: Vec::new(),
            title: "Implement receipt export".to_owned(),
            description: Some("Add a deterministic receipt export path.".to_owned()),
            kind: TaskKind::Implementation,
            priority: 5,
            role_key: Some("programmer".to_owned()),
            acceptance_criteria: Some("Export verified and reviewed.".to_owned()),
            retry_guidance: None,
            actor: QueueActor::User(owner),
            now: now(),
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
            now: now(),
        })
        .await
        .expect("queue task");

    let (token, _) = create_agent_token(&app.pool, owner, &[project], WORKER_SCOPES, None).await;
    let register = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/register",
        worker_headers(&token),
        Some(&register_body("p909-run-worker")),
    )
    .await;
    assert_eq!(register.status, StatusCode::OK, "{}", register.text);
    let registered: RegisterResponse =
        serde_json::from_value(register.body).expect("register response");
    let worker = registered.worker_id.as_uuid();

    let claim_body = serde_json::to_value(ClaimRequest {
        worker_id: WorkerId::from_uuid(worker),
        available_slots: 1,
        supported_kinds: vec![CommandKind::RunTask],
        wait_ms: 0,
    })
    .expect("claim body");
    let claim = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/claim",
        worker_headers(&token),
        Some(&claim_body),
    )
    .await;
    assert_eq!(claim.status, StatusCode::OK, "{}", claim.text);
    let envelope: ClaimResponse = serde_json::from_value(claim.body).expect("claim response");
    let command = envelope.command;
    let run_id = command.run_id.expect("run id").as_uuid();
    assert_eq!(command.task_id.expect("task id").as_uuid(), task.id);

    // Prompt evidence is persisted at claim time.
    let prompt_row = sqlx::query(
        "SELECT agent_prompt_sha256, agent_prompt_excerpt, agent_prompt_citations::text AS ac, \
                reviewer_prompt_sha256, reviewer_prompt_excerpt, reviewer_prompt_citations::text \
                AS rc FROM runs WHERE id = $1",
    )
    .bind(run_id)
    .fetch_one(&app.pool)
    .await
    .expect("prompt evidence row");
    let agent_sha: String = prompt_row.try_get("agent_prompt_sha256").unwrap();
    assert!(agent_sha.starts_with("sha256:"));
    let agent_excerpt: String = prompt_row.try_get("agent_prompt_excerpt").unwrap();
    assert!(
        agent_excerpt.contains("Implement receipt export"),
        "{agent_excerpt}"
    );
    let reviewer_sha: String = prompt_row.try_get("reviewer_prompt_sha256").unwrap();
    assert!(reviewer_sha.starts_with("sha256:"));
    let agent_citations: Value =
        serde_json::from_str(&prompt_row.try_get::<String, _>("ac").unwrap()).unwrap();
    assert!(agent_citations.as_array().unwrap().iter().any(|citation| {
        citation["document_id"] == guideline_id.as_str() && citation["title"] == "Project guideline"
    }));
    let reviewer_citations: Value =
        serde_json::from_str(&prompt_row.try_get::<String, _>("rc").unwrap()).unwrap();
    assert!(
        reviewer_citations
            .as_array()
            .unwrap()
            .iter()
            .any(|citation| { citation["document_id"] == guideline_id.as_str() })
    );

    // Submit successful verified + reviewer-approved result.
    let branch = format!("atrium/task-{}", task.id);
    let run_result = RunTaskResult {
        branch_name: Some(branch.clone()),
        base_branch: Some("dev".to_owned()),
        base_commit: Some("base111".to_owned()),
        head_commit: Some("head222".to_owned()),
        commits: vec![CommitSummary {
            sha: "head222".to_owned(),
            subject: "Export receipts".to_owned(),
        }],
        changed_files: vec!["src/receipt.rs".to_owned()],
        diff_stat: Some("1 file changed".to_owned()),
        diff_summary: Some("Added deterministic receipt export.".to_owned()),
        verify: Some(VerifyEvidence {
            command: "true".to_owned(),
            exit_code: Some(0),
            timed_out: false,
            duration_ms: 12,
            output: "ok".to_owned(),
            output_truncated: false,
        }),
        agent: Some(AgentRunStats {
            session_id: Some("ses_1".to_owned()),
            model: Some("fixture/model".to_owned()),
            duration_ms: Some(100),
            usage: TokenUsage {
                input_tokens: 10,
                output_tokens: 5,
                cost_micros: 100,
            },
            stats: serde_json::Map::new(),
        }),
        reviewer: Some(ReviewerOutcome {
            model: None,
            verdict: Some(ReviewVerdict::Approve),
            findings: vec![atrium_contracts::domain::ReviewFinding {
                file: "src/receipt.rs".to_owned(),
                line: Some(1),
                severity: ReviewFindingSeverity::Minor,
                message: "Looks good.".to_owned(),
            }],
            feedback: Some("Approved; keep export deterministic.".to_owned()),
            summary: Some("Deterministic export approved.".to_owned()),
            failure: None,
            session_id: Some("rev_1".to_owned()),
        }),
        failure: None,
        dirty_tree: false,
        summary: Some("Implemented deterministic receipt export with tests.".to_owned()),
        artifacts: Vec::new(),
        audit_report: None,
        orchestrator_plan: None,
    };
    let result_request = CommandResultRequest {
        worker_id: WorkerId::from_uuid(worker),
        lease_id: command.lease_id,
        lease_token: command.lease_token.clone(),
        idempotency_key: command.idempotency_key.clone(),
        status: CommandResultStatus::Succeeded,
        started_at: command.issued_at,
        finished_at: command.expires_at,
        result: Some(CommandResultPayload::RunTask(run_result)),
        usage: Some(TokenUsage {
            input_tokens: 10,
            output_tokens: 5,
            cost_micros: 100,
        }),
        artifacts: Vec::new(),
        error: None,
    };
    let result_response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/commands/{}/result", command.command_id),
        worker_headers(&token),
        Some(&serde_json::to_value(result_request).expect("result request")),
    )
    .await;
    assert_eq!(
        result_response.status,
        StatusCode::OK,
        "{}",
        result_response.text
    );

    // Run detail exposes summary, reviewer summary, prompt metadata and citations.
    let detail = send(
        &app,
        Method::GET,
        &format!("/api/v1/runs/{run_id}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
    let assigned_agent = detail.body["run"]["agent_id"]
        .as_str()
        .expect("run assigned to a roster agent");
    let run_event_payload: Value = sqlx::query_scalar(
        "SELECT payload FROM events WHERE type = 'run.event' AND run_id = $1 \
         ORDER BY seq DESC LIMIT 1",
    )
    .bind(run_id)
    .fetch_one(&app.pool)
    .await
    .expect("run.event payload");
    assert_eq!(
        run_event_payload["agent_id"], assigned_agent,
        "every run.event payload carries the persisted assignment"
    );
    assert_eq!(
        detail.body["evidence"]["summary"],
        "Implemented deterministic receipt export with tests."
    );
    assert_eq!(
        detail.body["evidence"]["reviewer_summary"],
        "Deterministic export approved."
    );
    assert_eq!(
        detail.body["evidence"]["prompt"]["agent_prompt_sha256"],
        agent_sha
    );
    assert!(
        detail.body["evidence"]["prompt"]["agent_prompt_excerpt"]
            .as_str()
            .is_some_and(|text| text.contains("Implement receipt export"))
    );
    assert!(
        detail.body["evidence"]["prompt"]["agent_citations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|citation| citation["document_id"] == guideline_id.as_str())
    );
    assert!(
        detail.body["evidence"]["prompt"]["reviewer_citations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|citation| citation["document_id"] == guideline_id.as_str())
    );

    // A Proposed learning document was persisted with source provenance and citations, but it
    // never reaches active prompt reads before human approval.
    let proposal = sqlx::query(
        "SELECT id, status, origin, stable_key, title, body, team_id, \
                source_run_id, source_design_decision_id, citations::text AS citations \
         FROM knowledge_documents WHERE project_id = $1 AND source_run_id = $2",
    )
    .bind(project)
    .bind(run_id)
    .fetch_one(&app.pool)
    .await
    .expect("run learning proposal");
    let proposal_id = proposal.get::<Uuid, _>("id");
    let proposal_team_id: Option<Uuid> = proposal.get("team_id");
    assert!(
        proposal_team_id.is_some(),
        "task learning inherits team scope"
    );
    assert_eq!(proposal.get::<String, _>("status"), "proposed");
    assert_eq!(proposal.get::<String, _>("origin"), "proposal");
    assert_eq!(
        proposal.get::<Option<Uuid>, _>("source_design_decision_id"),
        None
    );
    let stable_key: String = proposal.get("stable_key");
    assert!(stable_key.starts_with("run-learning-"));
    let title: String = proposal.get("title");
    assert!(title.starts_with("Run learning: "), "{title}");
    let body: String = proposal.get("body");
    assert!(body.contains("Implemented deterministic receipt export"));
    assert!(body.contains("Deterministic export approved."));
    let citations: Value = serde_json::from_str(&proposal.get::<String, _>("citations")).unwrap();
    assert_eq!(citations.as_array().unwrap().len(), 2);
    assert!(
        citations
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["kind"] == "run" && c["reference"] == run_id.to_string())
    );
    assert!(
        citations
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["kind"] == "task" && c["reference"] == task.id.to_string())
    );

    let provider = ActiveKnowledgeProvider::new(app.pool.clone());
    let before = provider
        .load_prompt_entries_for_team(project, Some("programmer"), proposal_team_id)
        .await
        .expect("active slice before approval");
    assert!(!before.iter().any(|entry| entry.title == title));
    let history_rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM knowledge_document_history WHERE document_id = $1",
    )
    .bind(proposal_id)
    .fetch_one(&app.pool)
    .await
    .expect("history count");
    assert_eq!(history_rows, 1);

    // Human approval activates it; only then does the learning enter prompt reads.
    let approved = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/knowledge/{proposal_id}/approve"),
        session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);
    assert_eq!(approved.body["status"], "active");
    assert_eq!(approved.body["source_run_id"], run_id.to_string());
    let after = provider
        .load_prompt_entries_for_team(project, Some("programmer"), proposal_team_id)
        .await
        .expect("active slice after approval");
    assert!(after.iter().any(|entry| entry.title == title));
}

#[tokio::test]
async fn design_approval_proposes_project_knowledge_without_activating_it() {
    let Some(db) = migrated_test_db_or_skip("p909_design_learning").await else {
        return;
    };
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "p909-design-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p909-design", "P909 Design", owner).await;
    let session = login(&app, "p909-design-owner@example.test").await;

    let created = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/design/studies"),
        session.mutation_headers(),
        Some(&json!({
            "title": "Kitchen redesign",
            "brief": "Warm minimal kitchen with a large island and natural oak cabinets."
        })),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let study_id = created.body["id"].as_str().expect("study id").to_owned();
    // A standalone study has no implementation task until the human handoff.
    assert!(created.body["task_id"].is_null());

    let decided = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/design/studies/{study_id}/decisions"),
        session.mutation_headers(),
        Some(&json!({
            "decision": "approve_brief",
            "feedback": "Approved: keep the oak cabinets and island seating."
        })),
    )
    .await;
    assert_eq!(decided.status, StatusCode::OK, "{}", decided.text);
    let decision_id = decided.body["decision"]["id"]
        .as_str()
        .expect("decision id");
    assert_eq!(decided.body["decision"]["decision"], "approve_brief");

    let proposal = sqlx::query(
        "SELECT id, status, origin, scope, role_key, title, summary, body, citations::text AS citations \
         FROM knowledge_documents WHERE project_id = $1 AND source_design_decision_id = $2",
    )
    .bind(project)
    .bind(Uuid::parse_str(decision_id).expect("decision uuid"))
    .fetch_one(&app.pool)
    .await
    .expect("design learning proposal");
    assert_eq!(proposal.get::<String, _>("status"), "proposed");
    assert_eq!(proposal.get::<String, _>("origin"), "proposal");
    assert_eq!(proposal.get::<String, _>("scope"), "project");
    assert_eq!(proposal.get::<Option<String>, _>("role_key"), None);
    let title: String = proposal.get("title");
    assert_eq!(title, "Design decision: Kitchen redesign");
    let body: String = proposal.get("body");
    assert!(body.contains("Warm minimal kitchen"), "{body}");
    assert!(body.contains("Approved: keep the oak cabinets"), "{body}");
    let citations: Value = serde_json::from_str(&proposal.get::<String, _>("citations")).unwrap();
    assert!(
        citations
            .as_array()
            .unwrap()
            .iter()
            .any(|c| { c["kind"] == "project" && c["reference"] == project.to_string() })
    );

    let provider = ActiveKnowledgeProvider::new(app.pool.clone());
    let before = provider
        .load_prompt_entries(project, None)
        .await
        .expect("active slice before approval");
    assert!(!before.iter().any(|entry| entry.title == title));

    // Repeating an approval decision is an idempotent/conflict path and never duplicates rows.
    let proposal_id = proposal.get::<Uuid, _>("id");
    let approved = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/knowledge/{proposal_id}/approve"),
        session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);
    let after = provider
        .load_prompt_entries(project, None)
        .await
        .expect("active slice after approval");
    assert!(after.iter().any(|entry| entry.title == title));
}

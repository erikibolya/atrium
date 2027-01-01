//! P3-02 feedback gate regression matrix and real-Postgres integration with the existing P2-06
//! run/review completion flows, worker prompt payloads, infrastructure failures, unblock and
//! reviewer-configuration-failure policy.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::unreadable_literal,
    clippy::type_complexity,
    clippy::too_many_arguments
)]

mod p2_07_support;
use p2_07_support as p207;
mod p3_07_support;
mod support;

use atrium_contracts::domain::{
    FailureReason as WireFailureReason, ProtocolFailureClass, ReviewFinding as WireFinding,
    ReviewFindingSeverity as WireSeverity, ReviewVerdict as WireVerdict,
};
use atrium_contracts::feedback::{
    FeedbackHistoryQuery, UnblockRequest, UpdateRetryGuidanceRequest,
};
use atrium_contracts::scopes::Scope;
use atrium_contracts::worker::{
    ClaimRequest, ClaimResponse, CommandError, CommandKind as WireCommandKind, CommandPayload,
    RegisterRequest, RegisterResponse, ReviewerOutcome, RunTaskFailure, RunTaskResult, SandboxMode,
    ToolchainInfo, ToolchainPathClass, VerifyEvidence, WORKER_PROTOCOL_VERSION, WorkerCapabilities,
    WorkerCapacity,
};
use atrium_core::{
    AttemptBudget, FailureReason, ReviewEvidence, ReviewFeedbackAction, ReviewFeedbackHistory,
    ReviewFeedbackInput, ReviewFeedbackLimits, ReviewFeedbackReason, ReviewFeedbackSignature,
    ReviewFinding as CoreReviewFinding, ReviewFindingSeverity, ReviewVerdict, TaskKind, TaskStatus,
};
use atrium_server::feedback::{
    FeedbackError, FeedbackGateApplyContext, FeedbackGateEvaluationInput, FeedbackGateService,
    FeedbackService, FeedbackSignatureInput, ReviewerConfigFailurePolicy, evaluate_feedback_gate,
    load_next_prompt_context,
};
use atrium_server::queue::{
    CancelCommandRequest, ClaimContext, ClaimedCommand, CommandCompletionHook,
    CommandCompletionStatus, CommandKind, CompleteCommandRequest, CompletionOutcome,
    CreateTaskInput, QueueActor, QueueService, QueueTaskRequest, ReviewDecisionSource,
    ReviewDecisionVerdict, TaskTransitionInput, transition_task_in_tx,
};
use atrium_server::tokens::{NewAgentToken, TokenKind, TokenRepository, generate_token};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use serde_json::json;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use p2_07_support::{TestApp, bearer_headers, seed_account, seed_project, send_json};
use support::db::migrated_test_db_or_skip;

const BASE_UNIX: i64 = 1_800_000_000;
const ALL_WORKER_SCOPES: &[&str] = &[
    "worker:register",
    "worker:heartbeat",
    "worker:claim",
    "worker:lease",
    "worker:events",
    "worker:result",
];

fn at(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(BASE_UNIX + seconds).expect("fixed timestamp")
}

async fn seed_worker(pool: &PgPool, key: &str) -> Uuid {
    p2_07_support::seed_worker_at(pool, key, at(0)).await
}

fn new_id() -> Uuid {
    Uuid::now_v7()
}

async fn configure_project(pool: &PgPool, project: Uuid, verify_command: &str) {
    sqlx::query("UPDATE projects SET verify_command = $1 WHERE id = $2")
        .bind(verify_command)
        .bind(project)
        .execute(pool)
        .await
        .expect("configure project");
}

fn approve_result(branch: &str, verify_command: &str) -> RunTaskResult {
    RunTaskResult {
        branch_name: Some(branch.to_owned()),
        base_branch: Some("dev".to_owned()),
        base_commit: Some("base111".to_owned()),
        head_commit: Some("head222".to_owned()),
        commits: Vec::new(),
        changed_files: vec!["src/lib.rs".to_owned()],
        diff_stat: Some("1 file changed".to_owned()),
        diff_summary: None,
        verify: Some(VerifyEvidence {
            command: verify_command.to_owned(),
            exit_code: Some(0),
            timed_out: false,
            duration_ms: 10,
            output: "tests passed".to_owned(),
            output_truncated: false,
        }),
        agent: None,
        reviewer: Some(ReviewerOutcome {
            verdict: Some(WireVerdict::Approve),
            findings: Vec::new(),
            feedback: Some("Approved".to_owned()),
            summary: Some("Approved".to_owned()),
            failure: None,
            session_id: Some("rev_p302".to_owned()),
            model: None,
        }),
        failure: None,
        dirty_tree: false,
        summary: Some("Completed task".to_owned()),
        artifacts: Vec::new(),
        audit_report: None,
        orchestrator_plan: None,
    }
}

fn reviewer_reject_result(
    branch: &str,
    verify_command: &str,
    findings: Vec<WireFinding>,
    feedback: &str,
) -> RunTaskResult {
    let mut result = approve_result(branch, verify_command);
    result.reviewer = Some(ReviewerOutcome {
        verdict: Some(WireVerdict::Reject),
        findings,
        feedback: Some(feedback.to_owned()),
        summary: Some("Changes requested".to_owned()),
        failure: None,
        session_id: Some("rev_p302".to_owned()),
        model: None,
    });
    result
}

fn verification_unavailable_result(
    branch: &str,
    verify_command: &str,
    exit_code: i32,
    output: &str,
) -> RunTaskResult {
    let mut result = approve_result(branch, verify_command);
    result.reviewer = None;
    result.verify = Some(VerifyEvidence {
        command: verify_command.to_owned(),
        exit_code: Some(exit_code),
        timed_out: false,
        duration_ms: 10,
        output: output.to_owned(),
        output_truncated: false,
    });
    result.failure = Some(RunTaskFailure {
        reason: WireFailureReason::VerificationUnavailable,
        classification: ProtocolFailureClass::Infrastructure,
        message: "Project verification service is unavailable.".to_owned(),
        diagnostics: serde_json::Map::new(),
        retryable: true,
    });
    result
}

fn reviewer_failure_result(branch: &str, verify_command: &str, message: &str) -> RunTaskResult {
    let mut result = approve_result(branch, verify_command);
    result.reviewer = Some(ReviewerOutcome {
        verdict: None,
        findings: Vec::new(),
        feedback: None,
        summary: None,
        failure: Some(CommandError {
            code: "reviewer_config_failed".to_owned(),
            classification: ProtocolFailureClass::Task,
            retryable: false,
            message: message.to_owned(),
            details: serde_json::Map::new(),
        }),
        session_id: None,
        model: None,
    });
    result
}

async fn create_queued_task(
    service: &QueueService,
    project: Uuid,
    owner: Uuid,
    kind: TaskKind,
    title: &str,
    now: OffsetDateTime,
) -> (Uuid, Uuid) {
    let task = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: None,
            title: title.to_owned(),
            description: Some("P3-02 test task".to_owned()),
            kind,
            priority: 0,
            role_key: Some("programmer".to_owned()),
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

async fn set_task_limits(pool: &PgPool, task_id: Uuid, max_attempts: i32, max_infra: i32) {
    sqlx::query("UPDATE tasks SET max_attempts = $1, max_infra_attempts = $2 WHERE id = $3")
        .bind(max_attempts)
        .bind(max_infra)
        .bind(task_id)
        .execute(pool)
        .await
        .expect("update task limits");
}

async fn claim_next(
    service: &QueueService,
    worker: Uuid,
    project: Uuid,
    now: OffsetDateTime,
) -> ClaimedCommand {
    service
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask, CommandKind::MergeRun],
            available_slots: 1,
            now,
        })
        .await
        .expect("claim")
        .expect("claimed command")
}

async fn complete_run_task(
    service: &QueueService,
    hook: &dyn CommandCompletionHook,
    claimed: &ClaimedCommand,
    status: CommandCompletionStatus,
    result: Option<RunTaskResult>,
    error: Option<CommandError>,
    now: OffsetDateTime,
) -> Result<CompletionOutcome, atrium_server::queue::QueueError> {
    let result_value = result.map(|value| serde_json::to_value(value).expect("result json"));
    let error_value = error.map(|value| serde_json::to_value(value).expect("error json"));
    service
        .complete_command(
            &CompleteCommandRequest {
                command_id: claimed.command.id,
                worker_id: claimed.command.worker_id.expect("worker id"),
                lease_id: claimed.lease_id,
                lease_token: claimed.lease_token.clone(),
                idempotency_key: Some(claimed.command.idempotency_key.clone()),
                status,
                result: result_value,
                error: error_value,
                usage: None,
                artifacts: Vec::new(),
                started_at: claimed.command.started_at.or(Some(now)),
                finished_at: Some(now),
                now,
            },
            hook,
        )
        .await
}

async fn concurrent_blocked_task(
    pool: &PgPool,
    project: Uuid,
    owner: Uuid,
    title: &str,
    now: OffsetDateTime,
) -> Uuid {
    let service = QueueService::new(pool.clone());
    let task = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: None,
            title: title.to_owned(),
            description: None,
            kind: TaskKind::Implementation,
            priority: 0,
            role_key: None,
            acceptance_criteria: None,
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
        .expect("queue");
    let mut tx = pool.begin().await.expect("tx");
    transition_task_in_tx(
        &mut tx,
        &TaskTransitionInput {
            task_id: task.id,
            expected_status: Some(TaskStatus::Ready),
            expected_revision: Some(queued.task.revision),
            to: TaskStatus::Blocked,
            reason: Some("manual_block".to_owned()),
            attempt_budget: None,
            actor: QueueActor::User(owner),
            now,
        },
    )
    .await
    .expect("block");
    tx.commit().await.expect("commit");
    service
        .cancel_command(&CancelCommandRequest {
            command_id: queued.command.id,
            reason: Some("test setup".to_owned()),
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("cancel queued command");
    task.id
}

async fn queued_command_count(pool: &PgPool, task_id: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(task_id)
    .fetch_one(pool)
    .await
    .expect("command count")
}

async fn mark_command_completed(pool: &PgPool, claimed: &ClaimedCommand, now: OffsetDateTime) {
    sqlx::query(
        "UPDATE worker_commands SET status = 'completed', finished_at = $1, updated_at = $1 \
         WHERE id = $2",
    )
    .bind(now)
    .bind(claimed.command.id)
    .execute(pool)
    .await
    .expect("mark command completed");
}

async fn seed_agent_token(pool: &PgPool, created_by: Uuid, project: Uuid) -> String {
    let generated = generate_token(TokenKind::Agent).expect("agent token");
    let record = NewAgentToken {
        id: new_id(),
        name: "P3-02 Worker Token".to_owned(),
        token_hash: generated.token_hash.clone(),
        token_prefix: generated.token_prefix.clone(),
        scopes: ALL_WORKER_SCOPES
            .iter()
            .map(|scope| Scope::parse(scope).expect("scope"))
            .collect(),
        expires_at: None,
        project_ids: vec![project],
        team_ids: Vec::new(),
        created_by,
        created_at: OffsetDateTime::now_utc(),
    };
    TokenRepository::new(pool.clone())
        .create_agent_token(&record)
        .await
        .expect("create agent token");
    generated.token
}

fn worker_auth_headers(token: &str) -> HeaderMap {
    let mut headers = bearer_headers(token);
    headers.insert(
        header::USER_AGENT,
        HeaderValue::from_static("AtriumP302Test/1.0"),
    );
    headers.insert(
        HeaderName::from_static("x-atrium-protocol"),
        HeaderValue::from_static("1"),
    );
    headers
}

async fn claim_run_task_via_http(
    app: &TestApp,
    project: Uuid,
    owner: Uuid,
) -> atrium_contracts::worker::CommandEnvelope {
    let token = seed_agent_token(&app.pool, owner, project).await;
    let register = RegisterRequest {
        protocol_version: WORKER_PROTOCOL_VERSION,
        worker_id: None,
        worker_key: Some(format!("p302-worker-{}", new_id().simple())),
        name: "P3-02 Worker".to_owned(),
        version: "0.1.0".to_owned(),
        build_commit: "p302abc".to_owned(),
        os: "linux".to_owned(),
        arch: "x86_64".to_owned(),
        capabilities: WorkerCapabilities {
            disk: None,
            opencode_live: None,
            hardware: None,
            labels: Vec::new(),
            command_kinds: vec![WireCommandKind::RunTask, WireCommandKind::MergeRun],
            sandboxes: vec![SandboxMode::Process],
            toolchains: vec![ToolchainInfo {
                name: "git".to_owned(),
                version: "2.43.0".to_owned(),
                path_class: ToolchainPathClass::System,
            }],
            renderers: Vec::new(),
            opencode: atrium_contracts::worker::OpencodeCapability {
                version: "0.15.2".to_owned(),
                models: None,
            },
            git: None,
            shell: None,
        },
        capacity: WorkerCapacity {
            slots: 1,
            recommended_slots: None,
            build_capacity_slots: None,
            labels: vec!["wsl".to_owned()],
        },
    };
    let body = serde_json::to_value(register).expect("register body");
    let response = send_json(
        app,
        Method::POST,
        "/api/v1/worker/register",
        worker_auth_headers(&token),
        Some(&body),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let parsed: RegisterResponse =
        serde_json::from_value(response.body).expect("register response");
    let claim = ClaimRequest {
        worker_id: parsed.worker_id,
        available_slots: 1,
        supported_kinds: vec![WireCommandKind::RunTask, WireCommandKind::MergeRun],
        wait_ms: 0,
    };
    let body = serde_json::to_value(claim).expect("claim body");
    let response = send_json(
        app,
        Method::POST,
        "/api/v1/worker/commands/claim",
        worker_auth_headers(&token),
        Some(&body),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let parsed: ClaimResponse = serde_json::from_value(response.body).expect("claim response");
    parsed.command
}

async fn assert_no_secret_anywhere(pool: &PgPool, secret: &str) {
    let events: Vec<String> = sqlx::query_scalar("SELECT payload::text FROM events")
        .fetch_all(pool)
        .await
        .expect("events");
    for row in events {
        assert!(!row.contains(secret), "event leaked secret: {row}");
    }
    let audits: Vec<String> = sqlx::query_scalar("SELECT metadata::text FROM audit_events")
        .fetch_all(pool)
        .await
        .expect("audit");
    for row in audits {
        assert!(!row.contains(secret), "audit leaked secret: {row}");
    }
    let decisions: Vec<String> = sqlx::query_scalar(
        "SELECT COALESCE(feedback, '') || findings::text || policy_snapshot::text \
         FROM review_decisions",
    )
    .fetch_all(pool)
    .await
    .expect("decisions");
    for row in decisions {
        assert!(!row.contains(secret), "decision leaked secret: {row}");
    }
    let commands: Vec<String> = sqlx::query_scalar(
        "SELECT payload::text || COALESCE(result::text, '') FROM worker_commands",
    )
    .fetch_all(pool)
    .await
    .expect("commands");
    for row in commands {
        assert!(!row.contains(secret), "command leaked secret: {row}");
    }
    let tasks: Vec<String> = sqlx::query_scalar(
        "SELECT title || ' ' || description || ' ' || COALESCE(retry_guidance, '') || ' ' || \
         COALESCE(acceptance_criteria, '') || ' ' || COALESCE(needs_attention_reason, '') \
         FROM tasks",
    )
    .fetch_all(pool)
    .await
    .expect("tasks");
    for row in tasks {
        assert!(!row.contains(secret), "task leaked secret: {row}");
    }
}

#[test]
fn feedback_gate_pure_matrix_covers_progress_block_infra_and_config_policy() {
    let evidence = ReviewEvidence {
        verdict: Some(ReviewVerdict::Reject),
        error_code: None,
        summary: Some("Changes requested".to_owned()),
        findings: vec![CoreReviewFinding::new(
            "src/footer.rs",
            Some(10),
            ReviewFindingSeverity::Major,
            "Button overlaps footer",
        )],
        error: None,
        feedback: Some("Fix footer overlap".to_owned()),
    };
    let signature = ReviewFeedbackSignature::compute(&evidence).expect("signature");
    let formatting_only = ReviewEvidence {
        summary: Some("Changes   requested".to_owned()),
        findings: vec![CoreReviewFinding::new(
            " src/footer.rs ",
            Some(10),
            ReviewFindingSeverity::Major,
            "Button   overlaps footer",
        )],
        feedback: Some("Fix  footer\t\toverlap".to_owned()),
        ..evidence.clone()
    };
    assert_eq!(
        ReviewFeedbackSignature::compute(&formatting_only).as_deref(),
        Some(signature.as_str())
    );
    let history = ReviewFeedbackHistory::new(vec![signature.clone()]);
    assert_eq!(history.same_signature_repeat(&signature), 2);

    let budget = AttemptBudget {
        agent_attempts: 1,
        max_attempts: 3,
        infrastructure_attempts: 0,
        max_infrastructure_attempts: 5,
    };
    let input = FeedbackGateEvaluationInput {
        review: ReviewFeedbackInput {
            signature: Some(signature.clone()),
            same_signature_repeat: 1,
            distinct_signatures: 1,
            independent_blockers: 0,
            ..ReviewFeedbackInput::default()
        },
        limits: ReviewFeedbackLimits::DEFAULT,
        budget,
        failure_reason: FailureReason::ReviewRejected,
        feedback: Some("Fix footer overlap".to_owned()),
        auto_split_reviewer_config_failure: false,
    };
    let retry = evaluate_feedback_gate(&input);
    assert_eq!(
        retry.failure_class,
        atrium_core::FailureClass::ReviewRejection
    );
    assert_eq!(retry.action, ReviewFeedbackAction::Retry);
    assert_eq!(retry.reason, Some(ReviewFeedbackReason::NewFeedback));
    assert_eq!(retry.next_status, TaskStatus::Ready);
    assert!(retry.agent_attempt_consumed);
    assert!(!retry.infrastructure_retry);

    let same = evaluate_feedback_gate(&FeedbackGateEvaluationInput {
        review: ReviewFeedbackInput {
            same_signature_repeat: 2,
            ..input.review.clone()
        },
        ..input.clone()
    });
    assert_eq!(same.action, ReviewFeedbackAction::Split);
    assert_eq!(same.reason, Some(ReviewFeedbackReason::SameSignature));
    assert_eq!(same.next_status, TaskStatus::Blocked);
    assert_eq!(
        same.needs_attention_reason.as_deref(),
        Some("same_signature")
    );
    assert_eq!(
        same.block_reason,
        Some(atrium_core::BlockReason::ReviewStalled)
    );

    let blockers = evaluate_feedback_gate(&FeedbackGateEvaluationInput {
        review: ReviewFeedbackInput {
            independent_blockers: 2,
            ..input.review.clone()
        },
        ..input.clone()
    });
    assert_eq!(
        blockers.reason,
        Some(ReviewFeedbackReason::MultipleBlockers)
    );
    assert_eq!(blockers.next_status, TaskStatus::Blocked);

    let distinct = evaluate_feedback_gate(&FeedbackGateEvaluationInput {
        review: ReviewFeedbackInput {
            distinct_signatures: 13,
            ..input.review.clone()
        },
        ..input.clone()
    });
    assert_eq!(
        distinct.reason,
        Some(ReviewFeedbackReason::DistinctSignatureLimit)
    );

    let exhausted_budget = AttemptBudget {
        agent_attempts: 3,
        max_attempts: 3,
        ..budget
    };
    let auto_extended = evaluate_feedback_gate(&FeedbackGateEvaluationInput {
        budget: exhausted_budget,
        ..input.clone()
    });
    assert_eq!(auto_extended.action, ReviewFeedbackAction::Retry);
    assert_eq!(
        auto_extended.reason,
        Some(ReviewFeedbackReason::NewFeedback)
    );
    assert_eq!(auto_extended.next_status, TaskStatus::Ready);
    assert_eq!(auto_extended.budget.agent_attempts, 3);
    assert_eq!(auto_extended.budget.max_attempts, 5);

    let capped_budget = AttemptBudget {
        agent_attempts: 24,
        max_attempts: 24,
        ..budget
    };
    let agent_budget = evaluate_feedback_gate(&FeedbackGateEvaluationInput {
        budget: capped_budget,
        ..input.clone()
    });
    assert_eq!(agent_budget.action, ReviewFeedbackAction::Block);
    assert_eq!(agent_budget.reason, Some(ReviewFeedbackReason::AgentBudget));
    assert_eq!(agent_budget.next_status, TaskStatus::Blocked);
    assert_eq!(
        agent_budget.needs_attention_reason.as_deref(),
        Some("agent_budget")
    );

    let repeated_exhausted = evaluate_feedback_gate(&FeedbackGateEvaluationInput {
        budget: exhausted_budget,
        review: ReviewFeedbackInput {
            same_signature_repeat: 2,
            ..input.review.clone()
        },
        ..input.clone()
    });
    assert_eq!(repeated_exhausted.action, ReviewFeedbackAction::Split);
    assert_eq!(
        repeated_exhausted.reason,
        Some(ReviewFeedbackReason::SameSignature)
    );
    assert_eq!(repeated_exhausted.budget.max_attempts, 3);

    let budget_exhausted = evaluate_feedback_gate(&FeedbackGateEvaluationInput {
        review: ReviewFeedbackInput {
            budget_exhausted: true,
            ..input.review.clone()
        },
        ..input.clone()
    });
    assert_eq!(
        budget_exhausted.reason,
        Some(ReviewFeedbackReason::BudgetExhausted)
    );
    assert_eq!(budget_exhausted.next_status, TaskStatus::Blocked);

    // Task-attributable failures use the same review policy.
    let task_retry = evaluate_feedback_gate(&FeedbackGateEvaluationInput {
        failure_reason: FailureReason::VerifyFailed,
        feedback: Some("assertion failed".to_owned()),
        ..input.clone()
    });
    assert_eq!(
        task_retry.failure_class,
        atrium_core::FailureClass::TaskAttributable
    );
    assert_eq!(task_retry.action, ReviewFeedbackAction::Retry);
    assert_eq!(task_retry.next_status, TaskStatus::Ready);
    let task_budget_blocked = evaluate_feedback_gate(&FeedbackGateEvaluationInput {
        failure_reason: FailureReason::VerifyFailed,
        feedback: Some("assertion failed".to_owned()),
        budget: exhausted_budget,
        ..input.clone()
    });
    assert_eq!(task_budget_blocked.action, ReviewFeedbackAction::Block);
    assert_eq!(
        task_budget_blocked.reason,
        Some(ReviewFeedbackReason::AgentBudget)
    );
    assert_eq!(task_budget_blocked.budget.max_attempts, 3);
    let task_same = evaluate_feedback_gate(&FeedbackGateEvaluationInput {
        failure_reason: FailureReason::VerifyFailed,
        feedback: Some("assertion failed".to_owned()),
        review: ReviewFeedbackInput {
            same_signature_repeat: 2,
            ..input.review.clone()
        },
        ..input.clone()
    });
    assert_eq!(task_same.action, ReviewFeedbackAction::Split);
    assert_eq!(task_same.next_status, TaskStatus::Blocked);

    // Infrastructure failure refunds the claimed attempt, spends infra budget, never blocks on
    // review streak and never reports an agent attempt consumed.
    let infra = evaluate_feedback_gate(&FeedbackGateEvaluationInput {
        failure_reason: FailureReason::Timeout,
        feedback: Some("timed out".to_owned()),
        ..input.clone()
    });
    assert_eq!(
        infra.failure_class,
        atrium_core::FailureClass::Infrastructure
    );
    assert_eq!(infra.action, ReviewFeedbackAction::Retry);
    assert_eq!(infra.next_status, TaskStatus::Ready);
    assert!(!infra.agent_attempt_consumed);
    assert!(infra.infrastructure_retry);
    assert_eq!(infra.budget.agent_attempts, 0);
    assert_eq!(infra.budget.infrastructure_attempts, 1);
    let lock_infra = evaluate_feedback_gate(&FeedbackGateEvaluationInput {
        failure_reason: FailureReason::VerifyFailed,
        feedback: Some("build error MSB3026 locked DLL".to_owned()),
        ..input.clone()
    });
    assert_eq!(
        lock_infra.failure_class,
        atrium_core::FailureClass::Infrastructure
    );
    assert!(!lock_infra.agent_attempt_consumed);
    assert_eq!(lock_infra.budget.agent_attempts, 0);
    assert_eq!(lock_infra.budget.infrastructure_attempts, 1);
    let infra_exhausted = evaluate_feedback_gate(&FeedbackGateEvaluationInput {
        failure_reason: FailureReason::Timeout,
        budget: AttemptBudget {
            agent_attempts: 1,
            max_attempts: 3,
            infrastructure_attempts: 4,
            max_infrastructure_attempts: 5,
        },
        ..input.clone()
    });
    assert_eq!(infra_exhausted.action, ReviewFeedbackAction::Block);
    assert_eq!(infra_exhausted.next_status, TaskStatus::Blocked);
    assert_eq!(
        infra_exhausted.needs_attention_reason.as_deref(),
        Some("infrastructure_exhausted")
    );
    assert_eq!(infra_exhausted.budget.agent_attempts, 0);
    assert_eq!(infra_exhausted.budget.infrastructure_attempts, 5);

    // Configuration failures block by default; only explicit opt-in splits reviewer config.
    let config_block = evaluate_feedback_gate(&FeedbackGateEvaluationInput {
        failure_reason: FailureReason::ReviewerConfigFailed,
        feedback: None,
        ..input.clone()
    });
    assert_eq!(
        config_block.failure_class,
        atrium_core::FailureClass::Configuration
    );
    assert_eq!(config_block.action, ReviewFeedbackAction::Block);
    assert_eq!(config_block.next_status, TaskStatus::Blocked);
    assert_eq!(
        config_block.needs_attention_reason.as_deref(),
        Some("reviewer_config_failed")
    );
    assert!(!config_block.agent_attempt_consumed);
    assert!(!config_block.configuration_split_requested);
    assert_eq!(config_block.budget.agent_attempts, 0);
    let config_opt_in = evaluate_feedback_gate(&FeedbackGateEvaluationInput {
        failure_reason: FailureReason::ReviewerConfigFailed,
        auto_split_reviewer_config_failure: true,
        ..input.clone()
    });
    assert_eq!(config_opt_in.action, ReviewFeedbackAction::Split);
    assert!(config_opt_in.configuration_split_requested);
    assert_eq!(config_opt_in.next_status, TaskStatus::Blocked);
    let non_reviewer_config = evaluate_feedback_gate(&FeedbackGateEvaluationInput {
        failure_reason: FailureReason::ConfigurationFailed,
        auto_split_reviewer_config_failure: true,
        ..input.clone()
    });
    assert_eq!(non_reviewer_config.action, ReviewFeedbackAction::Block);
    assert!(!non_reviewer_config.configuration_split_requested);
    let budget_config = evaluate_feedback_gate(&FeedbackGateEvaluationInput {
        failure_reason: FailureReason::BudgetExhausted,
        auto_split_reviewer_config_failure: true,
        ..input
    });
    assert_eq!(budget_config.action, ReviewFeedbackAction::Block);
    assert_eq!(
        budget_config.reason,
        Some(ReviewFeedbackReason::BudgetExhausted)
    );
    assert_eq!(
        budget_config.needs_attention_reason.as_deref(),
        Some("budget_exhausted")
    );

    // Limits disable/enable the core rules without any server re-implementation.
    let strict = ReviewFeedbackLimits {
        same_signature_limit: -1,
        max_distinct_attempts: 0,
        multiple_blocker_limit: 0,
    };
    let guard_disabled = evaluate_feedback_gate(&FeedbackGateEvaluationInput {
        limits: strict,
        review: ReviewFeedbackInput {
            same_signature_repeat: 9,
            distinct_signatures: 9,
            independent_blockers: 9,
            ..ReviewFeedbackInput::default()
        },
        failure_reason: FailureReason::ReviewRejected,
        ..base_input_for_limit_test()
    });
    assert_eq!(guard_disabled.action, ReviewFeedbackAction::Retry);
}

fn base_input_for_limit_test() -> FeedbackGateEvaluationInput {
    FeedbackGateEvaluationInput {
        review: ReviewFeedbackInput::default(),
        limits: ReviewFeedbackLimits::DEFAULT,
        budget: AttemptBudget {
            agent_attempts: 1,
            max_attempts: 3,
            infrastructure_attempts: 0,
            max_infrastructure_attempts: 5,
        },
        failure_reason: FailureReason::ReviewRejected,
        feedback: None,
        auto_split_reviewer_config_failure: false,
    }
}

#[tokio::test]
async fn recovery_after_an_unconfirmed_merge_requires_human_branch_evidence() {
    check_merge_reconciliation(MergeStop::Archived).await;
}

#[tokio::test]
async fn recovery_after_exhausting_merge_leases_still_requires_branch_evidence() {
    check_merge_reconciliation(MergeStop::Expired).await;
}

#[tokio::test]
async fn recovery_after_a_final_merge_timeout_requires_branch_evidence_only_for_that_run() {
    check_merge_reconciliation(MergeStop::TimedOut).await;
}

enum MergeStop {
    Archived,
    Expired,
    TimedOut,
}

async fn check_merge_reconciliation(stop: MergeStop) {
    let archive = matches!(stop, MergeStop::Archived);
    let Some(db) = migrated_test_db_or_skip("recovery_merge_check").await else {
        return;
    };
    let clock = std::sync::Arc::new(atrium_server::auth::ManualClock::new(at(0)));
    let app = TestApp::with_clock(&db, 4096, clock.clone());
    let pool = &app.pool;
    let email = "merge-recovery@example.test";
    let owner = seed_account(pool, email, "owner").await;
    let project = seed_project(pool, "reconcile", owner).await;
    sqlx::query(
        "UPDATE projects SET verify_command='verify.sh',review_policy='full_autonomy' WHERE id=$1",
    )
    .bind(project)
    .execute(pool)
    .await
    .unwrap();
    let worker = seed_worker(pool, "recovery-worker").await;
    let service = QueueService::new(pool.clone());
    let (id, _) = create_queued_task(
        &service,
        project,
        owner,
        TaskKind::Implementation,
        "Check branch",
        at(0),
    )
    .await;
    if !archive {
        set_task_limits(pool, id, 3, 1).await;
    }
    let claim = claim_next(&service, worker, project, at(1)).await;
    complete_run_task(
        &service,
        &atrium_server::runs::RunsCompletionHook::new(),
        &claim,
        CommandCompletionStatus::Succeeded,
        Some(approve_result(&format!("atrium/task-{id}"), "verify.sh")),
        None,
        at(2),
    )
    .await
    .unwrap();
    let lease = claim_next(&service, worker, project, at(3)).await;
    assert_eq!(lease.command.kind, CommandKind::MergeRun);
    if archive {
        sqlx::query("UPDATE projects SET status='archived',archived_at=$2 WHERE id=$1")
            .bind(project)
            .bind(at(4))
            .execute(pool)
            .await
            .unwrap();
    }
    if matches!(stop, MergeStop::TimedOut) {
        complete_run_task(
            &service,
            &atrium_server::runs::RunsCompletionHook::new(),
            &lease,
            CommandCompletionStatus::Failed,
            None,
            Some(CommandError {
                code: "timeout".into(),
                classification: ProtocolFailureClass::Infrastructure,
                retryable: true,
                message: "No confirmation before the merge deadline".into(),
                details: serde_json::Map::new(),
            }),
            at(4),
        )
        .await
        .unwrap();
    } else {
        service
            .recover_expired(lease.lease_expires_at)
            .await
            .unwrap();
    }
    if archive {
        sqlx::query("UPDATE projects SET status='active',archived_at=NULL WHERE id=$1")
            .bind(project)
            .execute(pool)
            .await
            .unwrap();
    }
    clock.set(lease.lease_expires_at + time::Duration::seconds(1));
    let blocked = service.get_task(id).await.unwrap().unwrap();
    assert_eq!(
        blocked.needs_attention_reason.as_deref(),
        Some(if archive {
            "merge_reconciliation_required"
        } else {
            "infrastructure_exhausted"
        })
    );
    let session = p2_07_support::login(&app, email).await;
    let detail = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/runs/{}", lease.command.run_id.unwrap()),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
    assert_eq!(detail.body["evidence"]["verify"]["output"], "tests passed");
    assert_eq!(
        detail.body["evidence"]["failure"]["merge_reconciliation_required"],
        true
    );
    let pat = p2_07_support::create_pat(
        pool,
        owner,
        &[project],
        &["task:review", "run:read", "project:read"],
        false,
        "merge-review",
    )
    .await;
    let mcp = p3_07_support::call_tool(
        &app,
        &pat,
        1,
        "atrium_run_evidence_get",
        json!({"run_id":lease.command.run_id}),
    )
    .await;
    let evidence_view = p3_07_support::assert_tool_ok(&mcp);
    assert_eq!(
        evidence_view["failure"]["merge_reconciliation_required"],
        true
    );
    assert_eq!(evidence_view["verify"]["output"], "tests passed");
    let evidence = "Checked dev: the approved head is absent. Re-run verification.";
    let guided =
        json!({"expected_revision":blocked.revision,"reason":format!("Guidance: {evidence}")});
    for (action, headers, body) in [
        (
            "queue",
            session.mutation_headers(),
            json!({"expected_revision":blocked.revision}),
        ),
        (
            "unblock",
            session.mutation_headers(),
            json!({"expected_revision":blocked.revision,"reason":"retry"}),
        ),
        ("unblock", bearer_headers(&pat), guided.clone()),
        (
            "unblock",
            session.mutation_headers(),
            json!({"reason":"Guidance: missing revision"}),
        ),
    ] {
        let denied = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/tasks/{id}/{action}"),
            headers,
            Some(&body),
        )
        .await;
        assert_eq!(
            denied.status,
            StatusCode::CONFLICT,
            "{action}: {}",
            denied.text
        );
        assert_eq!(service.get_task(id).await.unwrap().unwrap(), blocked);
        assert_eq!(queued_command_count(pool, id).await, 0);
    }
    let history = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{id}/feedback"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(history.body["unblock_guidance"], "evidence");
    let allowed = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{id}/unblock"),
        session.mutation_headers(),
        Some(&guided),
    )
    .await;
    assert_eq!(allowed.status, StatusCode::OK, "{}", allowed.text);
    let ready = service.get_task(id).await.unwrap().unwrap();
    assert_eq!(ready.retry_guidance.as_deref(), Some(evidence));
    assert_eq!(ready.status, TaskStatus::Ready);
    assert_eq!(ready.attempts_used, blocked.attempts_used);
    assert_eq!(ready.infra_attempts, blocked.infra_attempts);
    let commands: Vec<String> =
        sqlx::query_scalar("SELECT kind FROM worker_commands WHERE task_id=$1 AND status='queued'")
            .bind(id)
            .fetch_all(pool)
            .await
            .unwrap();
    assert_eq!(commands, ["run_task"]);
    if matches!(stop, MergeStop::TimedOut) {
        // A later builder outage has no merge command of its own. The old
        // review must never require the operator to reconcile Git twice.
        let next = claim_next(
            &service,
            worker,
            project,
            lease.lease_expires_at + time::Duration::seconds(2),
        )
        .await;
        assert_eq!(next.command.kind, CommandKind::RunTask);
        service
            .recover_expired(next.lease_expires_at)
            .await
            .unwrap();
        clock.set(next.lease_expires_at + time::Duration::seconds(1));
        let outage = service.get_task(id).await.unwrap().unwrap();
        assert_eq!(
            outage.needs_attention_reason.as_deref(),
            Some("infrastructure_exhausted")
        );
        let detail = send_json(
            &app,
            Method::GET,
            &format!("/api/v1/runs/{}", next.command.run_id.unwrap()),
            session.read_headers(),
            None,
        )
        .await;
        assert_eq!(detail.status, StatusCode::OK);
        assert_eq!(
            detail.body["evidence"]["failure"]["merge_reconciliation_required"],
            false
        );
        let feedback = send_json(
            &app,
            Method::GET,
            &format!("/api/v1/tasks/{id}/feedback"),
            session.read_headers(),
            None,
        )
        .await;
        assert_eq!(feedback.status, StatusCode::OK);
        assert!(feedback.body["unblock_guidance"].is_null());
        let restarted = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/tasks/{id}/queue"),
            session.mutation_headers(),
            Some(&json!({"expected_revision":outage.revision})),
        )
        .await;
        assert_eq!(restarted.status, StatusCode::OK, "{}", restarted.text);
        assert_eq!(queued_command_count(pool, id).await, 1);
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn recovery_external_rejections_require_guided_session_before_approval() {
    let Some(db) = migrated_test_db_or_skip("recovery_external").await else {
        return;
    };
    // Both the HTTP unblock and the queue must use the same time base for the new reservation.
    let clock = std::sync::Arc::new(atrium_server::auth::ManualClock::new(at(0)));
    let app = TestApp::with_clock(&db, 4096, clock.clone());
    let pool = &app.pool;
    let email = "recovery@example.test";
    let owner = seed_account(pool, email, "owner").await;
    let project = seed_project(pool, "external", owner).await;
    configure_project(pool, project, "verify.sh").await;
    let worker = seed_worker(pool, "external-worker").await;
    let session = p2_07_support::login(&app, email).await;
    let pat =
        p2_07_support::create_pat(pool, owner, &[project], &["task:review"], false, "helper").await;
    let service = QueueService::new(pool.clone());
    let hook = atrium_server::runs::RunsCompletionHook::new();
    let (id, _) = create_queued_task(
        &service,
        project,
        owner,
        TaskKind::Implementation,
        "Historical evidence",
        at(0),
    )
    .await;
    set_task_limits(pool, id, 3, 5).await;
    let branch = format!("atrium/task-{id}");
    for (index, message) in [
        "Deployment-owner evidence is required for this historical digest.",
        "[requires_human_evidence] Supply the signed build record.",
    ]
    .iter()
    .enumerate()
    {
        let t = 10 * i64::try_from(index).unwrap();
        let claim = claim_next(&service, worker, project, at(t + 1)).await;
        let findings = vec![WireFinding {
            file: "docs/history.md".into(),
            line: None,
            severity: WireSeverity::Blocker,
            message: (*message).into(),
        }];
        complete_run_task(
            &service,
            &hook,
            &claim,
            CommandCompletionStatus::Succeeded,
            Some(reviewer_reject_result(
                &branch,
                "verify.sh",
                findings,
                "Update the provenance note.",
            )),
            None,
            at(t + 2),
        )
        .await
        .unwrap();
        let blocked = service.get_task(id).await.unwrap().unwrap();
        assert_eq!(
            blocked.needs_attention_reason.as_deref(),
            Some("external_dependency")
        );
        assert_eq!(blocked.status, TaskStatus::Blocked);
        assert_eq!(blocked.attempts_used, u32::try_from(index).unwrap() + 1);
        assert_eq!(blocked.max_attempts, 3);
        let snapshot: serde_json::Value = sqlx::query_scalar(
            "SELECT policy_snapshot FROM review_decisions \
             WHERE run_id=$1 AND verdict='reject' AND source='reviewer_agent'",
        )
        .bind(claim.run.unwrap().id)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(snapshot["reason"], "external_dependency");
        assert_eq!(snapshot["action"], "block");
        assert_eq!(snapshot["requires_human_evidence"], true);
        assert_eq!(snapshot["limits"]["max_distinct_attempts"], 12);
        assert_eq!(snapshot["auto_extended_attempts"], 0);
        let history = send_json(
            &app,
            Method::GET,
            &format!("/api/v1/tasks/{id}/feedback"),
            session.read_headers(),
            None,
        )
        .await;
        assert_eq!(history.status, StatusCode::OK, "{}", history.text);
        assert_eq!(history.body["unblock_guidance"], "evidence");
        assert_eq!(history.body["task_revision"], blocked.revision);
        let url = format!("/api/v1/tasks/{id}/unblock");
        clock.set(at(t + 3));
        let guided = json!({
            "expected_revision":blocked.revision,
            "reason":"Guidance: Owner supplied record in docs/build.txt"
        });
        for (headers, body) in [
            (bearer_headers(&pat), guided.clone()),
            (
                session.mutation_headers(),
                json!({"reason":"Guidance: Missing revision"}),
            ),
            (
                session.mutation_headers(),
                json!({"expected_revision":blocked.revision,"reason":"Guidance:   "}),
            ),
            (
                session.mutation_headers(),
                json!({"reset_signature_streak":true,"grant_extra_attempts":10,"reason":"Automatic retry","expected_revision":blocked.revision}),
            ),
        ] {
            let denied = send_json(&app, Method::POST, &url, headers, Some(&body)).await;
            assert_eq!(denied.status, StatusCode::CONFLICT, "{}", denied.text);
        }
        let queue = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/tasks/{id}/queue"),
            session.mutation_headers(),
            Some(&json!({})),
        )
        .await;
        assert_eq!(queue.status, StatusCode::CONFLICT, "{}", queue.text);
        assert_eq!(service.get_task(id).await.unwrap().unwrap(), blocked);
        assert_eq!(queued_command_count(pool, id).await, 0);
        assert!(
            service
                .claim_next(&ClaimContext {
                    worker_id: worker,
                    allowed_project_ids: vec![project],
                    supported_kinds: vec![CommandKind::RunTask],
                    available_slots: 1,
                    now: at(t + 3)
                })
                .await
                .unwrap()
                .is_none()
        );
        let allowed = send_json(
            &app,
            Method::POST,
            &url,
            session.mutation_headers(),
            Some(&guided),
        )
        .await;
        assert_eq!(allowed.status, StatusCode::OK, "{}", allowed.text);
        let ready = service.get_task(id).await.unwrap().unwrap();
        assert_eq!(ready.status, TaskStatus::Ready);
        assert_eq!(
            ready.retry_guidance.as_deref(),
            Some("Owner supplied record in docs/build.txt")
        );
        let prompt = load_next_prompt_context(pool, id, None)
            .await
            .unwrap()
            .unwrap();
        assert!(
            prompt
                .rendered_prompt
                .text
                .contains("Owner supplied record in docs/build.txt")
        );
        assert_eq!(queued_command_count(pool, id).await, 1);
    }
    let claim = claim_next(&service, worker, project, at(21)).await;
    complete_run_task(
        &service,
        &hook,
        &claim,
        CommandCompletionStatus::Succeeded,
        Some(approve_result(&branch, "verify.sh")),
        None,
        at(22),
    )
    .await
    .unwrap();
    assert_eq!(
        service.get_task(id).await.unwrap().unwrap().status,
        TaskStatus::Review
    );
    let run = claim.run.unwrap().id;
    clock.set(at(23));
    let approved = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/runs/{run}/review"),
        session.mutation_headers(),
        Some(&json!({"decision":"approve"})),
    )
    .await;
    assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);
    let approvals: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM review_decisions WHERE run_id=$1 AND verdict='approve' AND source='human'",
    ).bind(run).fetch_one(pool).await.unwrap();
    assert_eq!(approvals, 1);
    db.cleanup().await.unwrap();
}

#[test]
fn recovery_planner_does_not_extend_external_rejections() {
    let mut input = base_input_for_limit_test();
    input.budget.max_attempts = 1;
    input.feedback = Some("Deployment-owner evidence is required. Add a test too.".into());
    let result = evaluate_feedback_gate(&input);
    assert_eq!(
        result.needs_attention_reason.as_deref(),
        Some("external_dependency")
    );
    assert_eq!(result.budget, input.budget);
    assert_eq!(result.action, ReviewFeedbackAction::Block);
    input.feedback = Some("Update the installation test".into());
    input.review.requires_human_evidence = true;
    assert_eq!(
        evaluate_feedback_gate(&input).block_reason,
        Some(atrium_core::BlockReason::ExternalDependency)
    );
    input.failure_reason = FailureReason::VerifyFailed;
    assert_eq!(
        evaluate_feedback_gate(&input).reason,
        Some(ReviewFeedbackReason::AgentBudget)
    );
}

#[tokio::test]
async fn recovery_last_attempt_external_block_preserves_grant_requirement() {
    let Some(db) = migrated_test_db_or_skip("recovery_last_attempt").await else {
        return;
    };
    let app = TestApp::with_clock(
        &db,
        4096,
        std::sync::Arc::new(atrium_server::auth::ManualClock::new(at(3))),
    );
    let pool = &app.pool;
    let pg: String = sqlx::query_scalar("SHOW server_version")
        .fetch_one(pool)
        .await
        .unwrap();
    eprintln!("Review recovery integration: PostgreSQL {pg}");
    let email = "last-attempt@example.test";
    let owner = seed_account(pool, email, "owner").await;
    let project = seed_project(pool, "last-attempt", owner).await;
    configure_project(pool, project, "verify.sh").await;
    let worker = seed_worker(pool, "last-worker").await;
    let service = QueueService::new(pool.clone());
    let hook = atrium_server::runs::RunsCompletionHook::new();
    let (id, _) = create_queued_task(
        &service,
        project,
        owner,
        TaskKind::Implementation,
        "One attempt",
        at(0),
    )
    .await;
    set_task_limits(pool, id, 1, 5).await;
    let claim = claim_next(&service, worker, project, at(1)).await;
    let rejection = reviewer_reject_result(
        &format!("atrium/task-{id}"),
        "verify.sh",
        vec![],
        "Requires deployment-owner evidence for the historical image digest.",
    );
    complete_run_task(
        &service,
        &hook,
        &claim,
        CommandCompletionStatus::Succeeded,
        Some(rejection),
        None,
        at(2),
    )
    .await
    .unwrap();
    let task = service.get_task(id).await.unwrap().unwrap();
    assert_eq!(
        task.needs_attention_reason.as_deref(),
        Some("external_dependency")
    );
    assert_eq!((task.attempts_used, task.max_attempts), (1, 1));
    let session = p2_07_support::login(&app, email).await;
    let url = format!("/api/v1/tasks/{id}/unblock");
    let mut body = json!({"expected_revision":task.revision,"reason":"Guidance: See signed digest in release record."});
    let missing = send_json(
        &app,
        Method::POST,
        &url,
        session.mutation_headers(),
        Some(&body),
    )
    .await;
    missing.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(service.get_task(id).await.unwrap().unwrap(), task);
    assert_eq!(queued_command_count(pool, id).await, 0);
    body["grant_extra_attempts"] = 1.into();
    let released = send_json(
        &app,
        Method::POST,
        &url,
        session.mutation_headers(),
        Some(&body),
    )
    .await;
    assert_eq!(released.status, StatusCode::OK, "{}", released.text);
    let ready = service.get_task(id).await.unwrap().unwrap();
    assert_eq!((ready.attempts_used, ready.max_attempts), (1, 2));
    assert_eq!(ready.status, TaskStatus::Ready);
    assert_eq!(queued_command_count(pool, id).await, 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn recovery_budget_only_grants_stop_after_two_even_without_resets() {
    let Some(db) = migrated_test_db_or_skip("recovery_budget").await else {
        return;
    };
    let pool = db.pool();
    let owner = seed_account(pool, "budget@example.test", "owner").await;
    let project = seed_project(pool, "budget-only", owner).await;
    configure_project(pool, project, "verify.sh").await;
    let worker = seed_worker(pool, "budget-worker").await;
    let service = QueueService::new(pool.clone());
    let hook =
        atrium_server::runs::RunsCompletionHook::new().with_review_limits(ReviewFeedbackLimits {
            max_distinct_attempts: 0,
            ..ReviewFeedbackLimits::DEFAULT
        });
    let (id, _) = create_queued_task(
        &service,
        project,
        owner,
        TaskKind::Implementation,
        "Budget only",
        at(0),
    )
    .await;
    set_task_limits(pool, id, 24, 5).await;
    let branch = format!("atrium/task-{id}");
    for n in 1..=26 {
        let claim = claim_next(&service, worker, project, at(10 * n)).await;
        complete_run_task(
            &service,
            &hook,
            &claim,
            CommandCompletionStatus::Succeeded,
            Some(reviewer_reject_result(
                &branch,
                "verify.sh",
                vec![],
                &format!("Add test {n}"),
            )),
            None,
            at(10 * n + 1),
        )
        .await
        .unwrap();
        let task = service.get_task(id).await.unwrap().unwrap();
        if n < 24 {
            assert_eq!(task.status, TaskStatus::Ready);
            continue;
        }
        assert_eq!(task.status, TaskStatus::Blocked);
        assert_eq!(queued_command_count(pool, id).await, 0);
        let request = UnblockRequest {
            grant_extra_attempts: 1,
            ..Default::default()
        };
        let feedback = FeedbackService::new(pool.clone());
        if n < 26 {
            assert_eq!(task.needs_attention_reason.as_deref(), Some("agent_budget"));
            let key = format!("grant-{n}");
            for replay in [false, true] {
                let result = feedback
                    .unblock_task(
                        id,
                        &request,
                        QueueActor::User(owner),
                        None,
                        Some(&key),
                        at(10 * n + 2),
                    )
                    .await
                    .unwrap();
                assert_eq!(result.replayed, replay);
            }
        } else {
            assert_eq!(
                task.needs_attention_reason.as_deref(),
                Some("scope_budget_escalation")
            );
            assert!(matches!(
                feedback
                    .unblock_task(id, &request, QueueActor::System, None, None, at(10 * n + 2))
                    .await,
                Err(FeedbackError::Conflict(_))
            ));
            assert_eq!(service.get_task(id).await.unwrap().unwrap(), task);
        }
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn recovery_distinct_across_resets_escalates_and_offers_explicit_split() {
    let Some(db) = migrated_test_db_or_skip("recovery_distinct").await else {
        return;
    };
    let app = TestApp::with_clock(
        &db,
        4096,
        std::sync::Arc::new(atrium_server::auth::ManualClock::new(at(42))),
    );
    let pool = &app.pool;
    let email = "scope@example.test";
    let owner = seed_account(pool, email, "owner").await;
    let project = seed_project(pool, "scope", owner).await;
    configure_project(pool, project, "verify.sh").await;
    let worker = seed_worker(pool, "scope-worker").await;
    let session = p2_07_support::login(&app, email).await;
    let service = QueueService::new(pool.clone());
    let hook =
        atrium_server::runs::RunsCompletionHook::new().with_review_limits(ReviewFeedbackLimits {
            max_distinct_attempts: 1,
            ..ReviewFeedbackLimits::DEFAULT
        });
    let (id, _) = create_queued_task(
        &service,
        project,
        owner,
        TaskKind::Implementation,
        "Large task",
        at(0),
    )
    .await;
    set_task_limits(pool, id, 2, 5).await;
    let branch = format!("atrium/task-{id}");
    for n in 1..=4 {
        let claim = claim_next(&service, worker, project, at(10 * n)).await;
        let findings = vec![WireFinding {
            file: "lib.rs".into(),
            line: Some(1),
            severity: WireSeverity::Major,
            message: format!("Fix remaining issue {n}"),
        }];
        complete_run_task(
            &service,
            &hook,
            &claim,
            CommandCompletionStatus::Succeeded,
            Some(reviewer_reject_result(
                &branch,
                "verify.sh",
                findings,
                "Fix issue",
            )),
            None,
            at(10 * n + 1),
        )
        .await
        .unwrap();
        let task = service.get_task(id).await.unwrap().unwrap();
        let snapshot: serde_json::Value = sqlx::query_scalar(
            "SELECT policy_snapshot FROM review_decisions WHERE run_id=$1 AND verdict='reject'",
        )
        .bind(claim.run.unwrap().id)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(snapshot["distinct_signatures"], n);
        assert_eq!(snapshot["same_signature_repeat"], 1);
        if n == 1 {
            assert_eq!(task.status, TaskStatus::Ready);
            continue;
        }
        assert_eq!(task.status, TaskStatus::Blocked);
        assert_eq!(queued_command_count(pool, id).await, 0);
        if n < 4 {
            assert_eq!(
                task.needs_attention_reason.as_deref(),
                Some("distinct_signature_limit")
            );
            FeedbackService::new(pool.clone())
                .unblock_task(
                    id,
                    &UnblockRequest {
                        reset_signature_streak: true,
                        grant_extra_attempts: 1,
                        ..Default::default()
                    },
                    QueueActor::User(owner),
                    None,
                    None,
                    at(10 * n + 2),
                )
                .await
                .unwrap();
            let context = load_next_prompt_context(pool, id, None)
                .await
                .unwrap()
                .unwrap();
            assert!(
                context
                    .previous_feedback
                    .unwrap()
                    .contains(&format!("issue {n}"))
            );
        } else {
            assert_eq!(
                task.needs_attention_reason.as_deref(),
                Some("scope_budget_escalation")
            );
            assert_eq!(snapshot["action"], "split");
            assert_eq!(snapshot["prior_recovery_unblocks"], 2);
            assert_eq!(task.max_attempts, 4);
            let history = send_json(
                &app,
                Method::GET,
                &format!("/api/v1/tasks/{id}/feedback"),
                session.read_headers(),
                None,
            )
            .await;
            assert_eq!(history.status, StatusCode::OK, "{}", history.text);
            assert_eq!(history.body["unblock_guidance"], "revised_scope");
            assert_eq!(history.body["task_revision"], task.revision);
            let denied = send_json(
                &app,
                Method::POST,
                &format!("/api/v1/tasks/{id}/unblock"),
                session.mutation_headers(),
                Some(&json!({"reset_signature_streak":true,"grant_extra_attempts":10})),
            )
            .await;
            assert_eq!(denied.status, StatusCode::CONFLICT, "{}", denied.text);
            assert!(denied.text.contains("split"));
            assert_eq!(service.get_task(id).await.unwrap().unwrap(), task);
            let resets: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM review_decisions WHERE task_id=$1 \
                 AND policy_snapshot->>'action'='human_unblock'",
            )
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap();
            assert_eq!(resets, 2);
            let findings: serde_json::Value = sqlx::query_scalar(
                "SELECT findings FROM review_decisions WHERE task_id=$1 \
                 AND verdict='reject' ORDER BY created_at DESC LIMIT 1",
            )
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap();
            let split = send_json(
                &app,
                Method::POST,
                &format!("/api/v1/tasks/{id}/split"),
                session.mutation_headers(),
                Some(&json!({"findings":findings, "expected_revision":task.revision})),
            )
            .await;
            assert_eq!(split.status, StatusCode::OK, "{}", split.text);
            assert!(split.body["parent"]["revision"].as_u64().unwrap() > task.revision);
            let stale = send_json(
                &app,
                Method::POST,
                &format!("/api/v1/tasks/{id}/split"),
                session.mutation_headers(),
                Some(&json!({"findings":findings, "expected_revision":task.revision})),
            )
            .await;
            assert_eq!(stale.status, StatusCode::CONFLICT, "{}", stale.text);
            let children: Vec<(String, String)> =
                sqlx::query_as("SELECT status,title FROM tasks WHERE parent_id=$1")
                    .bind(id)
                    .fetch_all(pool)
                    .await
                    .unwrap();
            assert_eq!(children.len(), 1);
            assert_eq!(children[0].0, "backlog");
            assert!(children[0].1.contains("issue 4"));
            assert_eq!(queued_command_count(pool, id).await, 0);
            let child: Uuid = sqlx::query_scalar("SELECT id FROM tasks WHERE parent_id=$1")
                .bind(id)
                .fetch_one(pool)
                .await
                .unwrap();
            let cancelled = send_json(
                &app,
                Method::POST,
                &format!("/api/v1/tasks/{child}/cancel"),
                session.mutation_headers(),
                Some(&json!({})),
            )
            .await;
            assert_eq!(cancelled.status, StatusCode::OK, "{}", cancelled.text);
            let parent = service.get_task(id).await.unwrap().unwrap();
            assert_eq!(parent.status, TaskStatus::Blocked);
            let guided = send_json(
                &app,
                Method::POST,
                &format!("/api/v1/tasks/{id}/unblock"),
                session.mutation_headers(),
                Some(&json!({
                    "expected_revision":parent.revision,
                    "grant_extra_attempts":1,
                    "reason":"Guidance: Implement only remaining issue 4."
                })),
            )
            .await;
            assert_eq!(guided.status, StatusCode::OK, "{}", guided.text);
            assert_eq!(
                service.get_task(id).await.unwrap().unwrap().status,
                TaskStatus::Ready
            );
        }
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn progressing_rejection_returns_ready_and_carries_feedback_into_next_prompt_payload() {
    let Some(db) = migrated_test_db_or_skip("p302_progressing_rejection_prompt_payload").await
    else {
        return;
    };
    let app = TestApp::with_clock(
        &db,
        4096,
        std::sync::Arc::new(atrium_server::auth::ManualClock::new(at(4))),
    );
    let pool = app.pool.clone();
    let owner = seed_account(&pool, "p302-flow-owner@example.test", "owner").await;
    let project = seed_project(&pool, "p302-flow", owner).await;
    configure_project(&pool, project, "verify.sh").await;
    let worker = seed_worker(&pool, "p302-flow-worker").await;
    let service = QueueService::new(pool.clone());
    let hook = atrium_server::runs::RunsCompletionHook::new();
    let (task_id, _) = create_queued_task(
        &service,
        project,
        owner,
        TaskKind::Implementation,
        "Feedback flow",
        at(0),
    )
    .await;
    let first = claim_next(&service, worker, project, at(1)).await;
    let branch = format!("atrium/task-{task_id}");
    let review_secret = "TEST_p302_review_secret";
    let finding_secret = "atr_pat_TEST_p302_finding_secret_0123456789abcdefghij";
    let feedback_text = format!("Move the button password={review_secret}");
    let findings = vec![WireFinding {
        file: "src/footer.rs".to_owned(),
        line: Some(10),
        severity: WireSeverity::Major,
        message: format!("Button overlaps footer {finding_secret}"),
    }];
    complete_run_task(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(reviewer_reject_result(
            &branch,
            "verify.sh",
            findings,
            &feedback_text,
        )),
        None,
        at(2),
    )
    .await
    .expect("rejection result");

    let task_row = sqlx::query(
        "SELECT status, attempts_used, last_feedback_signature, same_signature_streak, \
         needs_attention_reason FROM tasks WHERE id = $1",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .expect("task");
    assert_eq!(task_row.get::<String, _>("status"), "ready");
    assert_eq!(task_row.get::<i32, _>("attempts_used"), 1);
    assert_eq!(task_row.get::<i32, _>("same_signature_streak"), 1);
    let signature = task_row
        .get::<Option<String>, _>("last_feedback_signature")
        .expect("signature");
    assert_eq!(signature.len(), 64);
    assert_eq!(
        task_row
            .get::<Option<String>, _>("needs_attention_reason")
            .as_deref(),
        None
    );
    assert_eq!(queued_command_count(&pool, task_id).await, 1);
    let run_row =
        sqlx::query("SELECT status, failure_class, failure_reason FROM runs WHERE id = $1")
            .bind(first.run.as_ref().expect("run").id)
            .fetch_one(&pool)
            .await
            .expect("run");
    assert_eq!(run_row.get::<String, _>("status"), "failed");
    assert_eq!(
        run_row
            .get::<Option<String>, _>("failure_reason")
            .as_deref(),
        Some("review_rejected")
    );

    let feedback_service = FeedbackService::new(pool.clone());
    let history = feedback_service
        .feedback_history(task_id, &FeedbackHistoryQuery::default())
        .await
        .expect("feedback history");
    assert_eq!(
        history.task_status,
        atrium_contracts::domain::TaskStatus::Ready
    );
    assert_eq!(history.attempts_used, 1);
    assert_eq!(history.same_signature_streak, 1);
    assert_eq!(
        history.last_feedback_signature.as_deref(),
        Some(signature.as_str())
    );
    assert_eq!(history.decisions.items.len(), 1);
    let decision = &history.decisions.items[0];
    assert_eq!(
        decision.source,
        atrium_contracts::reviews::ReviewDecisionSource::ReviewerAgent
    );
    assert_eq!(
        decision.verdict,
        atrium_contracts::reviews::ReviewDecisionVerdict::Reject
    );
    assert_eq!(
        decision.feedback_signature.as_deref(),
        Some(signature.as_str())
    );
    let decision_feedback = decision.feedback.as_deref().expect("feedback");
    assert!(decision_feedback.contains("[REDACTED]"));
    assert!(!decision_feedback.contains(review_secret));
    assert_eq!(decision.findings.len(), 1);
    assert!(decision.findings[0].message.contains("[REDACTED]"));
    assert!(!decision.findings[0].message.contains(finding_secret));
    let history_json = serde_json::to_string(&history).expect("history json");
    assert!(!history_json.contains(review_secret));
    assert!(!history_json.contains(finding_secret));

    let guidance = format!("Focus on responsive CSS password={review_secret} and {finding_secret}");
    let update = UpdateRetryGuidanceRequest {
        retry_guidance: Some(Some(guidance)),
        expected_revision: Some(history.task_revision),
    };
    let updated = feedback_service
        .update_retry_guidance(task_id, &update, QueueActor::User(owner), None, at(3))
        .await
        .expect("update retry guidance");
    assert!(updated.guidance_present);
    let stored_guidance = updated
        .task
        .retry_guidance
        .as_deref()
        .expect("stored guidance");
    assert!(stored_guidance.contains("[REDACTED]"));
    assert!(!stored_guidance.contains(review_secret));
    assert!(!stored_guidance.contains(finding_secret));
    let audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'task.feedback_updated' \
         AND target_id = $1",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .expect("feedback audit");
    assert_eq!(audit_count, 1);
    let event_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'task.feedback_updated' AND task_id = $1",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .expect("feedback event");
    assert_eq!(event_count, 1);

    let history = feedback_service
        .feedback_history(task_id, &FeedbackHistoryQuery::default())
        .await
        .expect("history after guidance");
    let guidance_view = history.retry_guidance.as_deref().expect("guidance view");
    assert!(guidance_view.contains("[REDACTED]"));
    assert!(!guidance_view.contains(review_secret));
    assert!(!guidance_view.contains(finding_secret));

    let prompt_context = load_next_prompt_context(&pool, task_id, None)
        .await
        .expect("prompt context query")
        .expect("task exists");
    assert_eq!(
        prompt_context.failure_reason,
        Some(FailureReason::ReviewRejected)
    );
    assert_eq!(
        prompt_context.feedback_signature.as_deref(),
        Some(signature.as_str())
    );
    assert_eq!(prompt_context.same_signature_streak, 1);
    let previous_feedback = prompt_context
        .previous_feedback
        .as_deref()
        .expect("previous feedback");
    assert!(previous_feedback.contains("[REDACTED]"));
    assert!(!previous_feedback.contains(review_secret));
    assert!(!previous_feedback.contains(finding_secret));
    assert!(
        prompt_context
            .rendered_prompt
            .text
            .contains("=== RETRY GUIDANCE ===")
    );
    assert!(
        prompt_context
            .rendered_prompt
            .text
            .contains("=== PREVIOUS ATTEMPT ===")
    );
    assert!(
        prompt_context
            .rendered_prompt
            .text
            .contains("failure reason: review_rejected")
    );
    assert!(prompt_context.rendered_prompt.text.contains("[REDACTED]"));
    assert!(
        prompt_context.rendered_prompt.bytes
            <= atrium_core::prompt::PromptCaps::default().total_bytes
    );
    assert_eq!(
        prompt_context.rendered_prompt.bytes,
        prompt_context.rendered_prompt.text.len()
    );
    assert!(!prompt_context.rendered_prompt.text.contains(review_secret));
    assert!(!prompt_context.rendered_prompt.text.contains(finding_secret));

    // The real worker claim payload uses the same P2-05 renderer and carry-forward fields.
    let envelope = claim_run_task_via_http(&app, project, owner).await;
    assert_eq!(envelope.kind, WireCommandKind::RunTask);
    let CommandPayload::RunTask(payload) = envelope.payload else {
        panic!("expected run_task payload");
    };
    assert_eq!(payload.task.run_attempt, 2);
    let payload_guidance = payload
        .task
        .retry_guidance
        .as_deref()
        .expect("payload guidance");
    assert!(payload_guidance.contains("[REDACTED]"));
    assert!(!payload_guidance.contains(review_secret));
    assert!(!payload_guidance.contains(finding_secret));
    assert_eq!(
        payload.feedback.failure_reason,
        Some(atrium_contracts::domain::FailureReason::ReviewRejected)
    );
    assert_eq!(
        payload.feedback.feedback_signature.as_deref(),
        Some(signature.as_str())
    );
    assert_eq!(payload.feedback.same_signature_streak, 1);
    let payload_feedback = payload
        .feedback
        .previous_feedback
        .as_deref()
        .expect("payload previous feedback");
    assert!(payload_feedback.contains("[REDACTED]"));
    assert!(!payload_feedback.contains(review_secret));
    assert!(!payload_feedback.contains(finding_secret));
    assert!(payload.agent_prompt.text.contains("=== RETRY GUIDANCE ==="));
    assert!(
        payload
            .agent_prompt
            .text
            .contains("=== PREVIOUS ATTEMPT ===")
    );
    assert!(
        payload
            .agent_prompt
            .text
            .contains("failure reason: review_rejected")
    );
    assert!(payload.agent_prompt.text.contains("[REDACTED]"));
    assert!(!payload.agent_prompt.text.contains(review_secret));
    assert!(!payload.agent_prompt.text.contains(finding_secret));
    assert!(
        payload.agent_prompt.bytes <= atrium_core::prompt::PromptCaps::default().total_bytes as u64
    );
    assert_eq!(queued_command_count(&pool, task_id).await, 1);
    assert_no_secret_anywhere(&pool, review_secret).await;
    assert_no_secret_anywhere(&pool, finding_secret).await;
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn progressing_review_rejection_auto_extends_attempt_budget_but_repeat_still_blocks() {
    let Some(db) = migrated_test_db_or_skip("p302_auto_extend_progressing_rejection").await else {
        return;
    };
    let app = TestApp::new(&db, 4096);
    let pool = app.pool.clone();
    let owner = seed_account(&pool, "p302-extend-owner@example.test", "owner").await;
    let project = seed_project(&pool, "p302-extend", owner).await;
    configure_project(&pool, project, "verify.sh").await;
    let worker = seed_worker(&pool, "p302-extend-worker").await;
    let service = QueueService::new(pool.clone());
    let hook = atrium_server::runs::RunsCompletionHook::new();
    let (task_id, _) = create_queued_task(
        &service,
        project,
        owner,
        TaskKind::Implementation,
        "Auto extend on progressing rejection",
        at(0),
    )
    .await;
    set_task_limits(&pool, task_id, 1, 5).await;
    let branch = format!("atrium/task-{task_id}");
    let findings = vec![WireFinding {
        file: "src/lib.rs".to_owned(),
        line: Some(12),
        severity: WireSeverity::Major,
        message: "missing error handling".to_owned(),
    }];

    let first = claim_next(&service, worker, project, at(1)).await;
    complete_run_task(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(reviewer_reject_result(
            &branch,
            "verify.sh",
            findings.clone(),
            "Please add error handling",
        )),
        None,
        at(2),
    )
    .await
    .expect("first rejection");
    let extended = service
        .get_task(task_id)
        .await
        .expect("task")
        .expect("exists");
    assert_eq!(extended.status, TaskStatus::Ready);
    assert_eq!(extended.attempts_used, 1);
    assert_eq!(extended.max_attempts, 3, "granted +2 attempts");
    assert_eq!(extended.same_signature_streak, 1);
    assert_eq!(extended.needs_attention_reason, None);
    assert_eq!(extended.branch_name.as_deref(), Some(branch.as_str()));
    assert_eq!(queued_command_count(&pool, task_id).await, 1);
    let event_text: String = sqlx::query_scalar(
        "SELECT payload::text FROM events WHERE task_id = $1 AND type = 'run.event' \
         ORDER BY seq DESC LIMIT 1",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .expect("policy event");
    let event: serde_json::Value = serde_json::from_str(&event_text).expect("event json");
    assert_eq!(event["action"], "retry");
    assert_eq!(event["reason"], "new_feedback");
    assert_eq!(event["auto_extended_attempts"], 2);
    assert_eq!(event["max_attempts_after"], 3);
    let audit_text: String = sqlx::query_scalar(
        "SELECT metadata::text FROM audit_events WHERE action = 'review.policy_decided' \
         AND metadata->>'task_id' = $1 ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(task_id.to_string())
    .fetch_one(&pool)
    .await
    .expect("policy audit");
    let audit: serde_json::Value = serde_json::from_str(&audit_text).expect("audit json");
    assert_eq!(audit["auto_extended_attempts"], 2);
    assert_eq!(audit["max_attempts_after"], 3);

    // Repeating the same signature does not extend again and blocks as stalled.
    let second = claim_next(&service, worker, project, at(3)).await;
    complete_run_task(
        &service,
        &hook,
        &second,
        CommandCompletionStatus::Succeeded,
        Some(reviewer_reject_result(
            &branch,
            "verify.sh",
            findings,
            "Please add error handling",
        )),
        None,
        at(4),
    )
    .await
    .expect("second rejection");
    let blocked = service
        .get_task(task_id)
        .await
        .expect("task")
        .expect("exists");
    assert_eq!(blocked.status, TaskStatus::Blocked);
    assert_eq!(blocked.attempts_used, 2);
    assert_eq!(blocked.max_attempts, 3);
    assert_eq!(blocked.same_signature_streak, 2);
    assert_eq!(
        blocked.needs_attention_reason.as_deref(),
        Some("same_signature")
    );
    assert_eq!(queued_command_count(&pool, task_id).await, 0);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn repeated_signature_blocks_and_unblock_resets_streak_and_grants_attempts() {
    let Some(db) = migrated_test_db_or_skip("p302_repeated_signature_unblock_reset_grant").await
    else {
        return;
    };
    let app = TestApp::new(&db, 4096);
    let pool = app.pool.clone();
    let owner = seed_account(&pool, "p302-unblock-owner@example.test", "owner").await;
    let project = seed_project(&pool, "p302-unblock", owner).await;
    configure_project(&pool, project, "verify.sh").await;
    let worker = seed_worker(&pool, "p302-unblock-worker").await;
    let service = QueueService::new(pool.clone());
    let hook = atrium_server::runs::RunsCompletionHook::new();
    let (task_id, _) = create_queued_task(
        &service,
        project,
        owner,
        TaskKind::Implementation,
        "Repeated signature",
        at(0),
    )
    .await;
    set_task_limits(&pool, task_id, 2, 5).await;
    let branch = format!("atrium/task-{task_id}");
    let findings = vec![WireFinding {
        file: "src/lib.rs".to_owned(),
        line: Some(12),
        severity: WireSeverity::Major,
        message: "missing error handling".to_owned(),
    }];
    let first = claim_next(&service, worker, project, at(1)).await;
    complete_run_task(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(reviewer_reject_result(
            &branch,
            "verify.sh",
            findings.clone(),
            "Please add error handling",
        )),
        None,
        at(2),
    )
    .await
    .expect("first rejection");
    let after_first = service
        .get_task(task_id)
        .await
        .expect("task")
        .expect("exists");
    assert_eq!(after_first.status, TaskStatus::Ready);
    assert_eq!(after_first.attempts_used, 1);
    let signature1 = after_first
        .last_feedback_signature
        .clone()
        .expect("signature1");

    let second = claim_next(&service, worker, project, at(3)).await;
    complete_run_task(
        &service,
        &hook,
        &second,
        CommandCompletionStatus::Succeeded,
        Some(reviewer_reject_result(
            &branch,
            "verify.sh",
            findings,
            "Please add error handling",
        )),
        None,
        at(4),
    )
    .await
    .expect("second rejection");
    let blocked = service
        .get_task(task_id)
        .await
        .expect("task")
        .expect("exists");
    assert_eq!(blocked.status, TaskStatus::Blocked);
    assert_eq!(blocked.attempts_used, 2);
    assert_eq!(blocked.max_attempts, 2);
    assert_eq!(blocked.same_signature_streak, 2);
    assert_eq!(
        blocked.needs_attention_reason.as_deref(),
        Some("same_signature")
    );
    assert_eq!(queued_command_count(&pool, task_id).await, 0);
    let history = FeedbackService::new(pool.clone())
        .feedback_history(task_id, &FeedbackHistoryQuery::default())
        .await
        .expect("history");
    assert_eq!(history.decisions.items.len(), 2);
    assert_eq!(
        history.decisions.items[0].feedback_signature.as_deref(),
        Some(signature1.as_str())
    );
    assert_eq!(
        history.task_status,
        atrium_contracts::domain::TaskStatus::Blocked
    );

    // Unblock without explicit extra attempts is rejected and changes nothing.
    let feedback_service = FeedbackService::new(pool.clone());
    let rejected = feedback_service
        .unblock_task(
            task_id,
            &UnblockRequest::default(),
            QueueActor::User(owner),
            Some(blocked.revision),
            None,
            at(5),
        )
        .await
        .expect_err("grant required");
    match rejected {
        FeedbackError::Validation(issues) => {
            assert!(
                issues
                    .iter()
                    .any(|issue| issue.path == "/grant_extra_attempts")
            );
        }
        other => panic!("unexpected error: {other:?}"),
    }
    let still_blocked = service.get_task(task_id).await.unwrap().unwrap();
    assert_eq!(still_blocked.status, TaskStatus::Blocked);
    assert_eq!(still_blocked.revision, blocked.revision);
    assert_eq!(queued_command_count(&pool, task_id).await, 0);
    let unblocked_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE task_id = $1 AND type = 'task.unblocked'",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .expect("events");
    assert_eq!(unblocked_events, 0);

    // Explicit reset + grant: max_attempts 2 -> 4, streak/signature reset, one next command.
    let unblock_request = UnblockRequest {
        reset_signature_streak: true,
        grant_extra_attempts: 2,
        reason: Some("Human reviewed the same-signature block".to_owned()),
        expected_revision: None,
    };
    let unblocked = support::db::with_project_reader(
        &pool,
        project,
        task_id,
        Box::pin(feedback_service.unblock_task(
            task_id,
            &unblock_request,
            QueueActor::User(owner),
            Some(blocked.revision),
            None,
            at(6),
        )),
    )
    .await
    .expect("unblock");
    assert!(!unblocked.replayed);
    assert!(unblocked.reset_signature_streak);
    assert_eq!(unblocked.granted_extra_attempts, 2);
    assert_eq!(unblocked.task.status, TaskStatus::Ready);
    assert_eq!(unblocked.task.attempts_used, 2);
    assert_eq!(unblocked.task.max_attempts, 4);
    assert_eq!(unblocked.task.same_signature_streak, 0);
    assert_eq!(unblocked.task.last_feedback_signature, None);
    assert_eq!(unblocked.task.needs_attention_reason, None);
    assert!(unblocked.next_command_id.is_some());
    let active = queued_command_count(&pool, task_id).await;
    assert_eq!(active, 1);
    let human_decision: (String, String, Option<String>) = sqlx::query_as(
        "SELECT source, verdict, feedback_signature FROM review_decisions \
         WHERE task_id = $1 ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .expect("human reset decision");
    assert_eq!(human_decision.0, "human");
    assert_eq!(human_decision.1, "request_changes");
    assert_eq!(human_decision.2, None);
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE target_id = $1 AND action IN \
         ('task.unblocked', 'task.attempts_granted')",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .expect("audit");
    assert_eq!(audits, 2);
    let unblocked_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE task_id = $1 AND type = 'task.unblocked'",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .expect("events");
    assert_eq!(unblocked_events, 1);

    // Third attempt: reset chain means the same rejection returns Ready once more.
    let third = claim_next(&service, worker, project, at(7)).await;
    complete_run_task(
        &service,
        &hook,
        &third,
        CommandCompletionStatus::Succeeded,
        Some(reviewer_reject_result(
            &branch,
            "verify.sh",
            vec![WireFinding {
                file: "src/lib.rs".to_owned(),
                line: Some(12),
                severity: WireSeverity::Major,
                message: "missing error handling".to_owned(),
            }],
            "Please add error handling",
        )),
        None,
        at(8),
    )
    .await
    .expect("third rejection");
    let after_third = service.get_task(task_id).await.unwrap().unwrap();
    assert_eq!(after_third.status, TaskStatus::Ready);
    assert_eq!(after_third.attempts_used, 3);
    assert_eq!(after_third.max_attempts, 4);
    assert_eq!(after_third.same_signature_streak, 1);
    assert_eq!(
        after_third.last_feedback_signature.as_deref(),
        Some(signature1.as_str())
    );
    assert_eq!(queued_command_count(&pool, task_id).await, 1);

    // Fourth attempt repeats the signature: blocked again for attention.
    let fourth = claim_next(&service, worker, project, at(9)).await;
    complete_run_task(
        &service,
        &hook,
        &fourth,
        CommandCompletionStatus::Succeeded,
        Some(reviewer_reject_result(
            &branch,
            "verify.sh",
            vec![WireFinding {
                file: "src/lib.rs".to_owned(),
                line: Some(12),
                severity: WireSeverity::Major,
                message: "missing error handling".to_owned(),
            }],
            "Please add error handling",
        )),
        None,
        at(10),
    )
    .await
    .expect("fourth rejection");
    let blocked_again = service.get_task(task_id).await.unwrap().unwrap();
    assert_eq!(blocked_again.status, TaskStatus::Blocked);
    assert_eq!(blocked_again.attempts_used, 4);
    assert_eq!(blocked_again.max_attempts, 4);
    assert_eq!(blocked_again.same_signature_streak, 2);
    assert_eq!(
        blocked_again.needs_attention_reason.as_deref(),
        Some("same_signature")
    );
    assert_eq!(queued_command_count(&pool, task_id).await, 0);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn concurrent_unblock_conflicts_and_same_key_replays_once() {
    let Some(db) = migrated_test_db_or_skip("p302_concurrent_unblock_idempotency").await else {
        return;
    };
    let app = TestApp::new(&db, 4096);
    let pool = app.pool.clone();
    let owner = seed_account(&pool, "p302-concurrent-owner@example.test", "owner").await;
    let project = seed_project(&pool, "p302-concurrent", owner).await;

    let first_task = concurrent_blocked_task(&pool, project, owner, "Concurrent A", at(0)).await;
    let service_a = FeedbackService::new(pool.clone());
    let service_b = FeedbackService::new(pool.clone());
    let request = UnblockRequest::default();
    let (left, right) = tokio::join!(
        service_a.unblock_task(
            first_task,
            &request,
            QueueActor::User(owner),
            None,
            None,
            at(1),
        ),
        service_b.unblock_task(
            first_task,
            &request,
            QueueActor::User(owner),
            None,
            None,
            at(1),
        )
    );
    let successes = usize::from(left.is_ok()) + usize::from(right.is_ok());
    let conflicts = usize::from(matches!(left, Err(FeedbackError::Conflict(_))))
        + usize::from(matches!(right, Err(FeedbackError::Conflict(_))));
    assert_eq!(successes, 1, "exactly one concurrent unblock commits");
    assert_eq!(conflicts, 1, "the other concurrent unblock conflicts");
    let task = QueueService::new(pool.clone())
        .get_task(first_task)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(task.status, TaskStatus::Ready);
    assert_eq!(queued_command_count(&pool, first_task).await, 1);
    let unblocked_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE task_id = $1 AND type = 'task.unblocked'",
    )
    .bind(first_task)
    .fetch_one(&pool)
    .await
    .expect("events");
    assert_eq!(unblocked_events, 1);

    let second_task = concurrent_blocked_task(&pool, project, owner, "Concurrent B", at(2)).await;
    let service_a = FeedbackService::new(pool.clone());
    let service_b = FeedbackService::new(pool.clone());
    let key = "p302-unblock-same-key";
    let (left, right) = tokio::join!(
        service_a.unblock_task(
            second_task,
            &request,
            QueueActor::User(owner),
            None,
            Some(key),
            at(3),
        ),
        service_b.unblock_task(
            second_task,
            &request,
            QueueActor::User(owner),
            None,
            Some(key),
            at(3),
        )
    );
    let left = left.expect("left ok");
    let right = right.expect("right ok");
    let replays = usize::from(left.replayed) + usize::from(right.replayed);
    assert_eq!(replays, 1, "one call creates and one replays");
    assert_eq!(left.next_command_id, right.next_command_id);
    assert_eq!(left.task.status, TaskStatus::Ready);
    assert_eq!(right.task.status, TaskStatus::Ready);
    assert_eq!(queued_command_count(&pool, second_task).await, 1);
    let unblocked_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE task_id = $1 AND type = 'task.unblocked'",
    )
    .bind(second_task)
    .fetch_one(&pool)
    .await
    .expect("events");
    assert_eq!(unblocked_events, 1);
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE target_id = $1 AND action = 'task.unblocked'",
    )
    .bind(second_task)
    .fetch_one(&pool)
    .await
    .expect("audit");
    assert_eq!(audits, 1);

    // Same key with a different body conflicts.
    let different = UnblockRequest {
        reset_signature_streak: true,
        ..UnblockRequest::default()
    };
    let conflict = service_a
        .unblock_task(
            second_task,
            &different,
            QueueActor::User(owner),
            None,
            Some(key),
            at(4),
        )
        .await
        .expect_err("different body");
    assert!(matches!(conflict, FeedbackError::IdempotencyConflict(_)));
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn infrastructure_failures_keep_ready_without_consuming_attempts() {
    let Some(db) = migrated_test_db_or_skip("p302_infra_failures_keep_ready").await else {
        return;
    };
    let app = TestApp::new(&db, 4096);
    let pool = app.pool.clone();
    let owner = seed_account(&pool, "p302-infra-owner@example.test", "owner").await;
    let project = seed_project(&pool, "p302-infra", owner).await;
    configure_project(&pool, project, "verify.sh").await;
    let worker = seed_worker(&pool, "p302-infra-worker").await;
    let service = QueueService::new(pool.clone());
    let hook = atrium_server::runs::RunsCompletionHook::new();
    let (task_id, _) = create_queued_task(
        &service,
        project,
        owner,
        TaskKind::Implementation,
        "Infra retry",
        at(0),
    )
    .await;
    set_task_limits(&pool, task_id, 2, 5).await;
    let secret = "TEST_p302_infra_secret";
    for (index, claim_at) in [(0_i64, 1_i64), (1, 3)] {
        let claimed = claim_next(&service, worker, project, at(claim_at)).await;
        let error = CommandError {
            code: "opencode_offline".to_owned(),
            classification: ProtocolFailureClass::Infrastructure,
            retryable: true,
            message: format!("OpenCode offline password={secret}"),
            details: serde_json::Map::new(),
        };
        complete_run_task(
            &service,
            &hook,
            &claimed,
            CommandCompletionStatus::Failed,
            None,
            Some(error),
            at(claim_at + 1),
        )
        .await
        .expect("infra failure");
        let task = service.get_task(task_id).await.unwrap().unwrap();
        assert_eq!(task.status, TaskStatus::Ready, "iteration {index}");
        assert_eq!(task.attempts_used, 0, "attempt refunded iteration {index}");
        assert_eq!(task.infra_attempts, u32::try_from(index + 1).unwrap());
        assert_eq!(task.same_signature_streak, 0);
        assert_eq!(task.last_feedback_signature, None);
        assert_eq!(task.needs_attention_reason, None);
        let decisions: i64 =
            sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE task_id = $1")
                .bind(task_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(decisions, 0, "infra bypasses review decisions");
        assert_eq!(queued_command_count(&pool, task_id).await, 1);
        let run =
            sqlx::query("SELECT status, failure_class, failure_reason FROM runs WHERE id = $1")
                .bind(claimed.run.as_ref().unwrap().id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(run.get::<String, _>("status"), "failed");
        assert_eq!(
            run.get::<Option<String>, _>("failure_class").as_deref(),
            Some("infrastructure")
        );
        assert_eq!(
            run.get::<Option<String>, _>("failure_reason").as_deref(),
            Some("opencode_offline")
        );
    }
    let history = FeedbackService::new(pool.clone())
        .feedback_history(task_id, &FeedbackHistoryQuery::default())
        .await
        .expect("history");
    assert_eq!(history.attempts_used, 0);
    assert_eq!(history.max_attempts, 2);
    assert_eq!(history.infrastructure_attempts, 2);
    assert_eq!(history.decisions.items.len(), 0);
    assert_no_secret_anywhere(&pool, secret).await;
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn verification_unavailable_refunds_attempt_and_requeues_with_backoff() {
    let Some(db) = migrated_test_db_or_skip("p302_verification_unavailable_backoff").await else {
        return;
    };
    let app = TestApp::new(&db, 4096);
    let pool = app.pool.clone();
    let owner = seed_account(&pool, "p302-verify-unavailable-owner@example.test", "owner").await;
    let project = seed_project(&pool, "p302-verify-unavailable", owner).await;
    configure_project(&pool, project, "verify.sh").await;
    let worker = seed_worker(&pool, "p302-verify-unavailable-worker").await;
    let service = QueueService::new(pool.clone());
    let hook = atrium_server::runs::RunsCompletionHook::new();
    let (task_id, _) = create_queued_task(
        &service,
        project,
        owner,
        TaskKind::Implementation,
        "Verification unavailable",
        at(0),
    )
    .await;
    set_task_limits(&pool, task_id, 1, 4).await;
    let claimed = claim_next(&service, worker, project, at(1)).await;
    let run_id = claimed.run.as_ref().expect("run").id;
    let branch = format!("atrium/task-{task_id}");
    let output = "ATRIUM_VERIFY_UNAVAILABLE: verifier socket missing";
    complete_run_task(
        &service,
        &hook,
        &claimed,
        CommandCompletionStatus::Failed,
        Some(verification_unavailable_result(
            &branch,
            "verify.sh",
            75,
            output,
        )),
        Some(CommandError {
            code: "verification_unavailable".to_owned(),
            classification: ProtocolFailureClass::Infrastructure,
            retryable: true,
            message: "Project verification service is unavailable.".to_owned(),
            details: serde_json::Map::new(),
        }),
        at(2),
    )
    .await
    .expect("verification unavailable failure");

    let task = service.get_task(task_id).await.unwrap().unwrap();
    assert_eq!(task.status, TaskStatus::Ready);
    assert_eq!(task.attempts_used, 0, "last agent attempt must be refunded");
    assert_eq!(task.infra_attempts, 1);
    assert_eq!(task.same_signature_streak, 0);
    assert_eq!(task.needs_attention_reason, None);
    let decisions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE task_id = $1")
            .bind(task_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(decisions, 0);
    let loop_state: String = sqlx::query_scalar(
        "SELECT COALESCE((SELECT state FROM project_loops WHERE project_id = $1), 'active')",
    )
    .bind(project)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(loop_state, "active");

    let run = sqlx::query(
        "SELECT status, failure_class, failure_reason, verify_output FROM runs WHERE id = $1",
    )
    .bind(run_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(run.get::<String, _>("status"), "failed");
    assert_eq!(
        run.get::<Option<String>, _>("failure_class").as_deref(),
        Some("infrastructure")
    );
    assert_eq!(
        run.get::<Option<String>, _>("failure_reason").as_deref(),
        Some("verification_unavailable")
    );
    assert!(
        run.get::<Option<String>, _>("verify_output")
            .as_deref()
            .is_some_and(|text| text.contains(output))
    );

    let event: serde_json::Value = sqlx::query_scalar(
        "SELECT payload FROM events WHERE run_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'run.infrastructure_failure' LIMIT 1",
    )
    .bind(run_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(event["failure_reason"], "verification_unavailable");
    assert_eq!(event["failure_class"], "infrastructure");
    assert_eq!(event["outcome"], "auto_takeover");
    assert_eq!(event["retry_delay_ms"], 15_000);
    assert_eq!(event["attempts_used"], 0);
    assert_eq!(event["infra_attempts"], 1);
    let next_command_id =
        Uuid::parse_str(event["next_command_id"].as_str().expect("next command id"))
            .expect("command uuid");
    let queued: (Uuid, Option<OffsetDateTime>) = sqlx::query_as(
        "SELECT id, available_at FROM worker_commands \
         WHERE task_id = $1 AND status = 'queued'",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(queued.0, next_command_id);
    assert_eq!(queued.1, Some(at(17)));

    let context_at = |now| ClaimContext {
        worker_id: worker,
        allowed_project_ids: vec![project],
        supported_kinds: vec![CommandKind::RunTask],
        available_slots: 1,
        now,
    };
    assert!(
        service
            .claim_next(&context_at(at(2)))
            .await
            .expect("claim during backoff")
            .is_none(),
        "backoff must not be claimable immediately"
    );
    assert!(
        service
            .claim_next(&context_at(at(16)))
            .await
            .expect("claim before backoff")
            .is_none()
    );
    let claimed_retry = service
        .claim_next(&context_at(at(17)))
        .await
        .expect("claim after backoff")
        .expect("retry becomes claimable");
    assert_eq!(claimed_retry.command.id, next_command_id);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn feedback_gate_wrapper_delegates_to_existing_gate_and_failure_helpers() {
    let Some(db) = migrated_test_db_or_skip("p302_feedback_gate_wrapper").await else {
        return;
    };
    let app = TestApp::new(&db, 4096);
    let pool = app.pool.clone();
    let owner = seed_account(&pool, "p302-wrapper-owner@example.test", "owner").await;
    let project = seed_project(&pool, "p302-wrapper", owner).await;
    configure_project(&pool, project, "verify.sh").await;
    let infra_project = seed_project(&pool, "p302-wrapper-infra", owner).await;
    configure_project(&pool, infra_project, "verify.sh").await;
    let config_project = seed_project(&pool, "p302-wrapper-config", owner).await;
    configure_project(&pool, config_project, "verify.sh").await;
    let worker = seed_worker(&pool, "p302-wrapper-worker").await;
    let worker_infra = seed_worker(&pool, "p302-wrapper-worker-infra").await;
    let worker_config = seed_worker(&pool, "p302-wrapper-worker-config").await;
    let service = QueueService::new(pool.clone());
    let gate_service = FeedbackGateService::new(pool.clone());
    let secret = "TEST_p302_wrapper_secret";
    let token_secret = "atr_pat_TEST_p302_wrapper_token_0123456789abcdefghij";

    let (task_id, _) = create_queued_task(
        &service,
        project,
        owner,
        TaskKind::Implementation,
        "Wrapper rejection",
        at(0),
    )
    .await;
    let claimed = claim_next(&service, worker, project, at(1)).await;
    mark_command_completed(&pool, &claimed, at(1)).await;
    let run_id = claimed.run.as_ref().expect("run").id;
    let outcome = support::db::with_project_reader(
        &pool,
        project,
        task_id,
        Box::pin(gate_service.apply(FeedbackGateApplyContext {
            task_id,
            run_id,
            source: ReviewDecisionSource::ReviewerAgent,
            actor_account_id: None,
            decision_verdict: ReviewDecisionVerdict::Reject,
            feedback: Some(format!("Fix wrapper password={secret}")),
            findings: vec![CoreReviewFinding::new(
                "src/lib.rs",
                Some(3),
                ReviewFindingSeverity::Major,
                format!("Missing test {token_secret}"),
            )],
            signature: FeedbackSignatureInput {
                verdict: ReviewVerdict::Reject,
                error_code: None,
                summary: Some("Changes requested".to_owned()),
                error: None,
                feedback: Some(format!("Fix wrapper password={secret}")),
            },
            failure_reason: FailureReason::ReviewRejected,
            failure_feedback: Some(format!("Fix wrapper password={secret}")),
            policy_snapshot: json!({ "source": "p302_test" }),
            limits: ReviewFeedbackLimits::DEFAULT,
            actor: QueueActor::Worker(worker),
            now: at(2),
        })),
    )
    .await
    .expect("apply wrapper rejection");
    assert_eq!(outcome.action, ReviewFeedbackAction::Retry);
    assert_eq!(outcome.reason, Some(ReviewFeedbackReason::NewFeedback));
    assert_eq!(outcome.next_status, TaskStatus::Ready);
    assert!(outcome.agent_attempt_consumed);
    assert!(!outcome.infrastructure_retry);
    assert_eq!(outcome.task.status, TaskStatus::Ready);
    assert_eq!(outcome.task.attempts_used, 1);
    assert_eq!(outcome.run.status, atrium_core::RunStatus::Failed);
    assert!(outcome.decision.is_some());
    assert!(outcome.resolution.is_some());
    assert_eq!(outcome.signature.as_deref().map(str::len), Some(64));
    assert!(outcome.next_command_id.is_some());
    assert_eq!(queued_command_count(&pool, task_id).await, 1);
    let decisions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE task_id = $1")
            .bind(task_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(decisions, 1);
    let policy_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE task_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'review.feedback_policy'",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(policy_events, 1);
    let prompt = load_next_prompt_context(&pool, task_id, None)
        .await
        .expect("prompt")
        .expect("task");
    assert!(prompt.rendered_prompt.text.contains("[REDACTED]"));
    assert!(!prompt.rendered_prompt.text.contains(secret));
    assert!(!prompt.rendered_prompt.text.contains(token_secret));
    assert_no_secret_anywhere(&pool, secret).await;
    assert_no_secret_anywhere(&pool, token_secret).await;

    // Infrastructure through the wrapper: refund, infra budget, no decision, ready.
    let (infra_task, _) = create_queued_task(
        &service,
        infra_project,
        owner,
        TaskKind::Implementation,
        "Wrapper infra",
        at(3),
    )
    .await;
    let infra_claim = claim_next(&service, worker_infra, infra_project, at(4)).await;
    mark_command_completed(&pool, &infra_claim, at(4)).await;
    let infra_outcome = gate_service
        .apply(FeedbackGateApplyContext {
            task_id: infra_task,
            run_id: infra_claim.run.as_ref().expect("run").id,
            source: ReviewDecisionSource::System,
            actor_account_id: None,
            decision_verdict: ReviewDecisionVerdict::Reject,
            feedback: Some("timeout".to_owned()),
            findings: Vec::new(),
            signature: FeedbackSignatureInput {
                verdict: ReviewVerdict::Reject,
                error_code: None,
                summary: None,
                error: Some("timeout".to_owned()),
                feedback: Some("timeout".to_owned()),
            },
            failure_reason: FailureReason::Timeout,
            failure_feedback: Some("timeout".to_owned()),
            policy_snapshot: json!({}),
            limits: ReviewFeedbackLimits::DEFAULT,
            actor: QueueActor::Worker(worker_infra),
            now: at(5),
        })
        .await
        .expect("apply wrapper infra");
    assert_eq!(
        infra_outcome.failure_class,
        atrium_core::FailureClass::Infrastructure
    );
    assert_eq!(infra_outcome.action, ReviewFeedbackAction::Retry);
    assert_eq!(infra_outcome.next_status, TaskStatus::Ready);
    assert!(!infra_outcome.agent_attempt_consumed);
    assert!(infra_outcome.infrastructure_retry);
    assert_eq!(infra_outcome.attempts_used, 0);
    assert_eq!(infra_outcome.infrastructure_attempts, 1);
    assert!(infra_outcome.decision.is_none());
    assert!(infra_outcome.resolution.is_none());
    assert!(infra_outcome.next_command_id.is_some());
    assert_eq!(queued_command_count(&pool, infra_task).await, 1);
    let infra_decisions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE task_id = $1")
            .bind(infra_task)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(infra_decisions, 0);

    // Configuration failure through the wrapper blocks without consuming the claimed attempt.
    let (config_task, _) = create_queued_task(
        &service,
        config_project,
        owner,
        TaskKind::Implementation,
        "Wrapper config",
        at(6),
    )
    .await;
    // Keep an earlier task-attributable failure so a double refund is visible.
    sqlx::query("UPDATE tasks SET attempts_used=1 WHERE id=$1")
        .bind(config_task)
        .execute(&pool)
        .await
        .unwrap();
    let config_claim = claim_next(&service, worker_config, config_project, at(7)).await;
    mark_command_completed(&pool, &config_claim, at(7)).await;
    let config_outcome = gate_service
        .apply(FeedbackGateApplyContext {
            task_id: config_task,
            run_id: config_claim.run.as_ref().expect("run").id,
            source: ReviewDecisionSource::System,
            actor_account_id: None,
            decision_verdict: ReviewDecisionVerdict::Reject,
            feedback: None,
            findings: Vec::new(),
            signature: FeedbackSignatureInput {
                verdict: ReviewVerdict::Reject,
                error_code: Some("reviewer_config_failed".to_owned()),
                summary: None,
                error: Some("bad reviewer config".to_owned()),
                feedback: None,
            },
            failure_reason: FailureReason::ReviewerConfigFailed,
            failure_feedback: Some("bad reviewer config".to_owned()),
            policy_snapshot: json!({}),
            limits: ReviewFeedbackLimits::DEFAULT,
            actor: QueueActor::Worker(worker_config),
            now: at(8),
        })
        .await
        .expect("apply wrapper config");
    assert_eq!(
        config_outcome.failure_class,
        atrium_core::FailureClass::Configuration
    );
    assert_eq!(config_outcome.action, ReviewFeedbackAction::Block);
    assert_eq!(config_outcome.next_status, TaskStatus::Blocked);
    assert!(!config_outcome.agent_attempt_consumed);
    assert_eq!(config_outcome.attempts_used, 1);
    let after: (i32, i32) =
        sqlx::query_as("SELECT attempts_used, infra_attempts FROM tasks WHERE id=$1")
            .bind(config_task)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(after, (1, 0));
    assert_eq!(
        config_outcome.needs_attention_reason.as_deref(),
        Some("reviewer_config_failed")
    );
    assert!(config_outcome.next_command_id.is_none());
    assert_eq!(queued_command_count(&pool, config_task).await, 0);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn reviewer_config_failure_blocks_by_default_and_opt_in_split_redacts_and_queues_child() {
    let Some(db) = migrated_test_db_or_skip("p302_reviewer_config_failure_policy").await else {
        return;
    };
    let app = TestApp::new(&db, 4096);
    let pool = app.pool.clone();
    let owner = seed_account(&pool, "p302-config-owner@example.test", "owner").await;
    let project = seed_project(&pool, "p302-config", owner).await;
    configure_project(&pool, project, "verify.sh").await;
    let worker = seed_worker(&pool, "p302-config-worker").await;
    let service = QueueService::new(pool.clone());
    let hook = atrium_server::runs::RunsCompletionHook::new();
    let (task_id, _) = create_queued_task(
        &service,
        project,
        owner,
        TaskKind::Implementation,
        "Reviewer config policy",
        at(0),
    )
    .await;
    let claimed = claim_next(&service, worker, project, at(1)).await;
    let branch = format!("atrium/task-{task_id}");
    let secret = "TEST_p302_config_secret";
    complete_run_task(
        &service,
        &hook,
        &claimed,
        CommandCompletionStatus::Succeeded,
        Some(reviewer_failure_result(
            &branch,
            "verify.sh",
            &format!("Reviewer config invalid password={secret}"),
        )),
        None,
        at(2),
    )
    .await
    .expect("reviewer config block");
    let blocked = service.get_task(task_id).await.unwrap().unwrap();
    assert_eq!(blocked.status, TaskStatus::Blocked);
    assert_eq!(blocked.attempts_used, 0);
    assert_eq!(
        blocked.needs_attention_reason.as_deref(),
        Some("reviewer_config_failed")
    );
    assert_eq!(queued_command_count(&pool, task_id).await, 0);

    let feedback_service = FeedbackService::new(pool.clone());
    let default_outcome = feedback_service
        .handle_reviewer_config_failure(
            task_id,
            Some(&format!("Reviewer config invalid password={secret}")),
            QueueActor::User(owner),
            at(3),
        )
        .await
        .expect("default policy");
    assert_eq!(default_outcome.policy, ReviewerConfigFailurePolicy::Block);
    assert!(default_outcome.split.is_none());
    let children: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks WHERE parent_id = $1")
        .bind(task_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(children, 0, "default blocks without auto-splitting");

    sqlx::query("UPDATE projects SET settings = $1 WHERE id = $2")
        .bind(serde_json::json!({ "reviewer_config_failure_policy": "split" }))
        .bind(project)
        .execute(&pool)
        .await
        .expect("opt in setting");
    let split_outcome = feedback_service
        .handle_reviewer_config_failure(
            task_id,
            Some(&format!("Reviewer config invalid password={secret}")),
            QueueActor::User(owner),
            at(4),
        )
        .await
        .expect("split policy");
    assert_eq!(
        split_outcome.policy,
        ReviewerConfigFailurePolicy::SplitRemediation
    );
    let split = split_outcome.split.expect("split outcome");
    assert_eq!(split.children.len(), 1);
    let child = &split.children[0].1;
    assert_eq!(child.status, TaskStatus::Backlog);
    assert_eq!(child.parent_id, Some(task_id));
    let child_title = child.title.clone();
    let child_description = child.description.clone();
    assert!(!child_title.contains(secret), "title leaked: {child_title}");
    assert!(
        !child_description.contains(secret),
        "description leaked: {child_description}"
    );
    let parent_after = service.get_task(task_id).await.unwrap().unwrap();
    assert_eq!(parent_after.status, TaskStatus::Blocked);
    let split_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'task.split' AND task_id = $1",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(split_events, 1);
    let split_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'task.split_created' AND target_id = $1",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(split_audits, 1);
    assert_no_secret_anywhere(&pool, secret).await;

    // Split children are ordinary Backlog tasks and can be queued/claimed normally.
    let queued = service
        .queue_task(&QueueTaskRequest {
            task_id: child.id,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(owner),
            now: at(5),
        })
        .await
        .expect("queue split child");
    assert_eq!(queued.task.status, TaskStatus::Ready);
    assert_eq!(queued.command.kind, CommandKind::RunTask);
    let child_claim = claim_next(&service, worker, project, at(6)).await;
    assert_eq!(child_claim.command.task_id, Some(child.id));
    complete_run_task(
        &service,
        &hook,
        &child_claim,
        CommandCompletionStatus::Succeeded,
        Some(approve_result(
            &format!("atrium/task-{}", child.id),
            "verify.sh",
        )),
        None,
        at(7),
    )
    .await
    .expect("complete child run");
    let child_after = service.get_task(child.id).await.unwrap().unwrap();
    assert_eq!(child_after.status, TaskStatus::Review);
    db.cleanup().await.expect("cleanup");
}

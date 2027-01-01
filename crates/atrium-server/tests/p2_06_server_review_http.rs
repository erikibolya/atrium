//! P2-06 human review endpoint integration tests (real PostgreSQL + Axum router).
//!
//! Exercises the P2-06 human review service through `POST /api/v1/runs/{run_id}/review`: auth
//! matrix (viewer/tester/agent token/outsider/PAT scope/read-only/CSRF), approve policy merge
//! enqueue, `reject`/`request_changes` feedback signature gate (new signature -> `Ready` with next
//! command and carried feedback; same signature -> Blocked), DesignStudy/VisualTask auto-merge
//! restrictions, `DesignStudy` human approve without merge, `VisualTask` human approve merge, stale
//! revision conflicts and idempotency/conflict rules when not awaiting review/already merged.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::unreadable_literal
)]

mod p2_07_support;
mod support;
#[path = "p2_06_server_review_http/verify_evidence.rs"]
mod verify_evidence;

use atrium_contracts::common::TokenUsage;
use atrium_contracts::domain::ReviewVerdict as WireVerdict;
use atrium_contracts::scopes::Scope;
use atrium_contracts::worker::{
    AgentRunStats, CommitSummary, MergeRunResult, ReviewerOutcome, RunTaskResult, VerifyEvidence,
};
use atrium_core::{FailureReason, TaskKind};
use atrium_server::queue::{
    ClaimContext, ClaimedCommand, CommandCompletionStatus, CommandKind, CompleteCommandRequest,
    CreateTaskInput, QueueActor, QueueService, QueueTaskRequest,
};
use atrium_server::runs::load_task_feedback_for_run;
use atrium_server::tokens::{NewAgentToken, TokenKind, TokenRepository, generate_token};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use p2_07_support::{
    TestApp, add_membership, bearer_headers, create_pat, login, seed_account, seed_project,
    seed_worker, send_json,
};
use support::db::migrated_test_db_or_skip;

fn new_id() -> Uuid {
    Uuid::now_v7()
}

async fn configure_project(pool: &PgPool, project: Uuid, policy: &str, verify: &str) {
    sqlx::query("UPDATE projects SET review_policy = $1, verify_command = $2 WHERE id = $3")
        .bind(policy)
        .bind(verify)
        .bind(project)
        .execute(pool)
        .await
        .expect("configure project");
}

fn approve_result(branch: &str) -> RunTaskResult {
    RunTaskResult {
        branch_name: Some(branch.to_owned()),
        base_branch: Some("dev".to_owned()),
        base_commit: Some("base111".to_owned()),
        head_commit: Some("head222".to_owned()),
        commits: vec![CommitSummary {
            sha: "head222".to_owned(),
            subject: "Implement task".to_owned(),
        }],
        changed_files: vec!["src/lib.rs".to_owned()],
        diff_stat: Some("1 file changed".to_owned()),
        diff_summary: None,
        verify: Some(VerifyEvidence {
            command: "verify.sh".to_owned(),
            exit_code: Some(0),
            timed_out: false,
            duration_ms: 12,
            output: "tests passed".to_owned(),
            output_truncated: false,
        }),
        agent: Some(AgentRunStats {
            session_id: Some("ses_p206".to_owned()),
            model: Some("fixture/model".to_owned()),
            duration_ms: Some(50),
            usage: TokenUsage {
                input_tokens: 10,
                output_tokens: 5,
                cost_micros: 1000,
            },
            stats: serde_json::Map::new(),
        }),
        reviewer: Some(ReviewerOutcome {
            verdict: Some(WireVerdict::Approve),
            findings: Vec::new(),
            feedback: Some("Approved".to_owned()),
            summary: Some("Approved".to_owned()),
            failure: None,
            session_id: Some("rev_p206".to_owned()),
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

async fn queue_task(
    service: &QueueService,
    project: Uuid,
    owner: Uuid,
    kind: TaskKind,
    title: &str,
    now: OffsetDateTime,
) -> Uuid {
    let task = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: None,
            title: title.to_owned(),
            description: Some("P2-06 review HTTP test task".to_owned()),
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

async fn claim_task(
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
        .expect("claimed")
}

async fn complete_run_task(
    app: &TestApp,
    service: &QueueService,
    claimed: &ClaimedCommand,
    result: RunTaskResult,
    now: OffsetDateTime,
) {
    service
        .complete_command(
            &CompleteCommandRequest {
                command_id: claimed.command.id,
                worker_id: claimed.command.worker_id.expect("worker"),
                lease_id: claimed.lease_id,
                lease_token: claimed.lease_token.clone(),
                idempotency_key: Some(claimed.command.idempotency_key.clone()),
                status: CommandCompletionStatus::Succeeded,
                result: Some(serde_json::to_value(result).expect("result json")),
                error: None,
                usage: None,
                artifacts: Vec::new(),
                started_at: claimed.command.started_at,
                finished_at: Some(now),
                now,
            },
            app.state.worker_completion_hook(),
        )
        .await
        .expect("complete run_task");
}

async fn prepare_awaiting_review_run(
    app: &TestApp,
    project: Uuid,
    owner: Uuid,
    kind: TaskKind,
    title: &str,
) -> (Uuid, Uuid, ClaimedCommand) {
    let service = QueueService::new(app.pool.clone());
    let now = OffsetDateTime::now_utc() - Duration::hours(1);
    let task_id = queue_task(&service, project, owner, kind, title, now).await;
    let worker = seed_worker(&app.pool, &format!("p206-review-{}", new_id().simple())).await;
    let claimed = claim_task(&service, worker, project, now + Duration::seconds(1)).await;
    let run_id = claimed.run.as_ref().expect("run").id;
    complete_run_task(
        app,
        &service,
        &claimed,
        approve_result(&format!("atrium/task-{task_id}")),
        now + Duration::seconds(2),
    )
    .await;
    (task_id, run_id, claimed)
}

async fn complete_merge_success(
    app: &TestApp,
    project: Uuid,
    run_id: Uuid,
    task_branch: &str,
    merge_commit: &str,
) {
    let service = QueueService::new(app.pool.clone());
    let worker = seed_worker(&app.pool, &format!("p206-merge-{}", new_id().simple())).await;
    let base = OffsetDateTime::now_utc() - Duration::hours(1);
    let claim = claim_task(&service, worker, project, base + Duration::seconds(10)).await;
    assert_eq!(claim.command.kind, CommandKind::MergeRun);
    assert_eq!(claim.command.run_id, Some(run_id));
    let result = MergeRunResult {
        target_branch: "dev".to_owned(),
        task_branch: Some(task_branch.to_owned()),
        merge_commit: Some(merge_commit.to_owned()),
        target_head: Some("devhead999".to_owned()),
        merged: true,
        conflict: None,
        failure_reason: None,
        failure: None,
        post_merge_status: Some("merged".to_owned()),
    };
    service
        .complete_command(
            &CompleteCommandRequest {
                command_id: claim.command.id,
                worker_id: claim.command.worker_id.expect("worker"),
                lease_id: claim.lease_id,
                lease_token: claim.lease_token.clone(),
                idempotency_key: Some(claim.command.idempotency_key.clone()),
                status: CommandCompletionStatus::Succeeded,
                result: Some(serde_json::to_value(result).expect("merge result")),
                error: None,
                usage: None,
                artifacts: Vec::new(),
                started_at: claim.command.started_at,
                finished_at: Some(base + Duration::seconds(11)),
                now: base + Duration::seconds(11),
            },
            app.state.worker_completion_hook(),
        )
        .await
        .expect("complete merge");
}

async fn seed_agent_token(pool: &PgPool, created_by: Uuid, project: Uuid) -> String {
    let generated = generate_token(TokenKind::Agent).expect("agent token");
    let record = NewAgentToken {
        id: new_id(),
        name: "P2-06 Review Agent Token".to_owned(),
        token_hash: generated.token_hash.clone(),
        token_prefix: generated.token_prefix.clone(),
        scopes: vec![Scope::parse("worker:claim").expect("scope")],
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

fn review_headers(pat: &str) -> HeaderMap {
    let mut headers = bearer_headers(pat);
    headers.insert(
        header::USER_AGENT,
        HeaderValue::from_static("AtriumP206Test/1.0"),
    );
    headers
}

fn response_request_id(response: &p2_07_support::TestResponse) -> Uuid {
    response.request_id()
}

async fn assert_no_secret(pool: &PgPool, secret: &str) {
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
    let results: Vec<String> =
        sqlx::query_scalar("SELECT result::text FROM worker_commands WHERE result IS NOT NULL")
            .fetch_all(pool)
            .await
            .expect("results");
    for row in results {
        assert!(!row.contains(secret), "stored result leaked secret: {row}");
    }
    let decisions: Vec<String> = sqlx::query_scalar(
        "SELECT COALESCE(feedback, '') || COALESCE(policy_snapshot::text, '') FROM review_decisions",
    )
    .fetch_all(pool)
    .await
    .expect("decisions");
    for row in decisions {
        assert!(!row.contains(secret), "decision leaked secret: {row}");
    }
}

#[tokio::test]
async fn review_rechecks_membership_after_a_project_edit() {
    assert_action_rechecks_membership("review").await;
}

#[tokio::test]
async fn run_cancel_requires_an_active_session_at_the_audit_write() {
    delayed_stop("run_cancel").await;
}

#[tokio::test]
async fn task_cancel_requires_the_original_token_at_the_audit_write() {
    delayed_stop("task_cancel").await;
}

#[tokio::test]
async fn visual_stop_requires_current_membership_at_the_audit_write() {
    delayed_stop("stop").await;
}

async fn delayed_stop(action: &str) {
    let Some(db) = migrated_test_db_or_skip("delayed_stop").await else {
        return;
    };
    let app = TestApp::new(&db, 4096);
    let pool = &app.pool;
    let owner = seed_account(pool, "owner@example.test", "owner").await;
    let manager = seed_account(pool, "manager@example.test", "member").await;
    let project = seed_project(pool, "delayed-stop", owner).await;
    configure_project(pool, project, "human_approval", "verify.sh").await;
    add_membership(pool, project, manager, "manager", owner).await;
    let (task, run, _) = prepare_awaiting_review_run(
        &app,
        project,
        owner,
        TaskKind::Implementation,
        "Recheck stop",
    )
    .await;
    let (url, headers, change, expected) = match action {
        "task_cancel" => (
            format!("/api/v1/tasks/{task}/cancel"),
            bearer_headers(
                &create_pat(pool, manager, &[project], &["task:queue"], false, "cancel").await,
            ),
            "UPDATE personal_access_tokens SET token_hash=repeat('a',64) WHERE account_id=$1",
            StatusCode::UNAUTHORIZED,
        ),
        "run_cancel" => (
            format!("/api/v1/runs/{run}/cancel"),
            login(&app, "manager@example.test").await.mutation_headers(),
            "UPDATE sessions SET revoked_at=now() WHERE account_id=$1",
            StatusCode::UNAUTHORIZED,
        ),
        _ => (
            format!("/api/v1/tasks/{task}/stop"),
            login(&app, "manager@example.test").await.mutation_headers(),
            "DELETE FROM project_memberships WHERE account_id=$1",
            StatusCode::NOT_FOUND,
        ),
    };
    let persisted = async || {
        sqlx::query_as::<_, (i64, i64, String, String, i32, i64, i64, i64)>(
            "SELECT t.revision,r.revision,t.status,r.status,t.attempts_used,
              (SELECT count(*) FROM spend_ledger WHERE run_id=r.id),
              (SELECT count(*) FROM events WHERE task_id=t.id),
              (SELECT count(*) FROM audit_events WHERE target_id IN (t.id,r.id))
              FROM tasks t JOIN runs r ON r.task_id=t.id WHERE t.id=$1 AND r.id=$2",
        )
        .bind(task)
        .bind(run)
        .fetch_one(pool)
        .await
        .unwrap()
    };
    let before = persisted().await;
    assert_eq!(before.2, "review");
    assert_eq!(before.3, "waiting_for_approval");
    let body = json!({"reason":"Stop this run"});
    let response = support::db::during_write(
        pool,
        "audit_events",
        send_json(&app, Method::POST, &url, headers, Some(&body)),
        async {
            assert_eq!(
                sqlx::query(change)
                    .bind(manager)
                    .execute(pool)
                    .await
                    .unwrap()
                    .rows_affected(),
                1
            );
        },
    )
    .await;
    assert_eq!(response.status, expected, "{action}");
    assert_eq!(persisted().await, before);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn run_cancel_rechecks_membership_after_a_project_edit() {
    assert_action_rechecks_membership("cancel").await;
}

#[tokio::test]
async fn task_cancel_rechecks_membership_after_a_project_edit() {
    assert_action_rechecks_membership("task_cancel").await;
}

#[tokio::test]
async fn stop_rechecks_membership_after_a_project_edit() {
    assert_action_rechecks_membership("stop").await;
}

async fn assert_action_rechecks_membership(action: &str) {
    let Some(db) = migrated_test_db_or_skip("p206_review_membership").await else {
        return;
    };
    let app = TestApp::new(&db, 4096);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let member = seed_account(&app.pool, "member@example.test", "member").await;
    let project = seed_project(&app.pool, "review-revoke", owner).await;
    configure_project(&app.pool, project, "human_approval", "verify.sh").await;
    add_membership(
        &app.pool,
        project,
        member,
        if action == "review" {
            "member"
        } else {
            "manager"
        },
        owner,
    )
    .await;
    let session = login(&app, "member@example.test").await;
    let (task, run, _) = prepare_awaiting_review_run(
        &app,
        project,
        owner,
        TaskKind::Implementation,
        "Revoke review",
    )
    .await;
    let mut edit = app.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM projects WHERE id=$1 FOR NO KEY UPDATE")
        .bind(project)
        .fetch_one(edit.as_mut())
        .await
        .unwrap();
    sqlx::query("DELETE FROM project_memberships WHERE project_id=$1 AND account_id=$2")
        .bind(project)
        .bind(member)
        .execute(edit.as_mut())
        .await
        .unwrap();
    let path = match action {
        "task_cancel" => format!("/api/v1/tasks/{task}/cancel"),
        "stop" => format!("/api/v1/tasks/{task}/stop"),
        _ => format!("/api/v1/runs/{run}/{action}"),
    };
    let body = if action == "review" {
        json!({"decision":"reject","feedback":"Retry only with current permission."})
    } else {
        json!({"reason":"Stop only with current permission."})
    };
    let review = send_json(
        &app,
        Method::POST,
        &path,
        session.mutation_headers(),
        Some(&body),
    );
    tokio::pin!(review);
    tokio::select! {
        early = &mut review => panic!("{action} skipped project lock: {}",early.status),
        () = support::db::wait_for_lock_wait(&app.pool,"projects",Some(false),"membership edit") => {}
    }
    edit.commit().await.unwrap();
    let response = review.await;
    response.assert_error(StatusCode::NOT_FOUND, "not_found");
    let untouched:bool=sqlx::query_scalar(
        "SELECT t.status='review' AND r.status='waiting_for_approval'
         AND NOT EXISTS(SELECT FROM review_decisions WHERE run_id=r.id AND source='human')
         AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=t.id AND status='queued')
         AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND run_id IS NULL AND status='active')
         FROM tasks t JOIN runs r ON r.task_id=t.id WHERE t.id=$1 AND r.id=$2"
    ).bind(task).bind(run).fetch_one(&app.pool).await.unwrap();
    assert!(untouched);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn human_review_auth_reject_feedback_retry_and_same_signature_block() {
    let Some(db) = migrated_test_db_or_skip("p206_human_review_auth_reject_feedback_gate").await
    else {
        return;
    };
    let app = TestApp::new(&db, 4096);
    let owner = seed_account(&app.pool, "p206-review-owner@example.test", "owner").await;
    let member = seed_account(&app.pool, "p206-review-member@example.test", "member").await;
    let viewer = seed_account(&app.pool, "p206-review-viewer@example.test", "member").await;
    let tester = seed_account(&app.pool, "p206-review-tester@example.test", "member").await;
    let _outsider = seed_account(&app.pool, "p206-review-outsider@example.test", "member").await;
    let project = seed_project(&app.pool, "p206-review-auth", owner).await;
    configure_project(&app.pool, project, "human_approval", "verify.sh").await;
    let other_project = seed_project(&app.pool, "p206-review-other", owner).await;
    add_membership(&app.pool, project, member, "member", owner).await;
    add_membership(&app.pool, project, viewer, "viewer", owner).await;
    add_membership(&app.pool, project, tester, "tester", owner).await;
    let member_session = login(&app, "p206-review-member@example.test").await;
    let viewer_session = login(&app, "p206-review-viewer@example.test").await;
    let tester_session = login(&app, "p206-review-tester@example.test").await;
    let outsider_session = login(&app, "p206-review-outsider@example.test").await;

    let (task_id, run_id, _claimed) = prepare_awaiting_review_run(
        &app,
        project,
        owner,
        TaskKind::Implementation,
        "Human reject gate",
    )
    .await;
    let review_url = format!("/api/v1/runs/{run_id}/review");
    let reject_body = json!({
        "decision": "reject",
        "feedback": "Fix footer overlap password=TEST_p206_review_secret",
        "findings": [{
            "file": "src/footer.rs",
            "line": 10,
            "severity": "major",
            "message": "button overlaps footer"
        }]
    });

    // Agent tokens are rejected on product review routes.
    let agent_token = seed_agent_token(&app.pool, owner, project).await;
    let agent_response = send_json(
        &app,
        Method::POST,
        &review_url,
        review_headers(&agent_token),
        Some(&reject_body),
    )
    .await;
    agent_response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Viewer/tester lack Capability::TaskReview; outsider is hidden as 404.
    let viewer_response = send_json(
        &app,
        Method::POST,
        &review_url,
        viewer_session.mutation_headers(),
        Some(&reject_body),
    )
    .await;
    viewer_response.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let tester_response = send_json(
        &app,
        Method::POST,
        &review_url,
        tester_session.mutation_headers(),
        Some(&reject_body),
    )
    .await;
    tester_response.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let outsider_response = send_json(
        &app,
        Method::POST,
        &review_url,
        outsider_session.mutation_headers(),
        Some(&reject_body),
    )
    .await;
    outsider_response.assert_error(StatusCode::NOT_FOUND, "not_found");
    let no_csrf = send_json(
        &app,
        Method::POST,
        &review_url,
        member_session.read_headers(),
        Some(&reject_body),
    )
    .await;
    no_csrf.assert_error(StatusCode::FORBIDDEN, "csrf_failed");
    let missing_feedback = send_json(
        &app,
        Method::POST,
        &review_url,
        member_session.mutation_headers(),
        Some(&json!({"decision": "reject"})),
    )
    .await;
    missing_feedback.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    // PAT scope/read-only/allowlist rules.
    let pat_no_scope = create_pat(
        &app.pool,
        member,
        &[project],
        &["run:read"],
        false,
        "p206-review-no-scope",
    )
    .await;
    let no_scope_response = send_json(
        &app,
        Method::POST,
        &review_url,
        review_headers(&pat_no_scope),
        Some(&reject_body),
    )
    .await;
    no_scope_response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let pat_ro = create_pat(
        &app.pool,
        member,
        &[project],
        &["task:review"],
        true,
        "p206-review-readonly",
    )
    .await;
    let ro_response = send_json(
        &app,
        Method::POST,
        &review_url,
        review_headers(&pat_ro),
        Some(&reject_body),
    )
    .await;
    ro_response.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let pat_wrong_project = create_pat(
        &app.pool,
        member,
        &[other_project],
        &["task:review"],
        false,
        "p206-review-wrong-project",
    )
    .await;
    let wrong_project_response = send_json(
        &app,
        Method::POST,
        &review_url,
        review_headers(&pat_wrong_project),
        Some(&reject_body),
    )
    .await;
    wrong_project_response.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Stale If-Match is rejected before any decision is written.
    let stale_if_match = send_json(
        &app,
        Method::POST,
        &review_url,
        {
            let mut headers = member_session.mutation_headers();
            headers.insert(header::IF_MATCH, HeaderValue::from_static("W/\"999999\""));
            headers
        },
        Some(&reject_body),
    )
    .await;
    stale_if_match.assert_error(StatusCode::CONFLICT, "revision_conflict");

    // Member rejects with new feedback: task Ready + next run_task command; feedback carried.
    let rejected = support::db::with_project_reader(
        &app.pool,
        project,
        task_id,
        send_json(
            &app,
            Method::POST,
            &review_url,
            member_session.mutation_headers(),
            Some(&reject_body),
        ),
    )
    .await;
    assert_eq!(rejected.status, StatusCode::OK, "{}", rejected.text);
    assert_eq!(rejected.body["decision"]["source"], "human");
    assert_eq!(rejected.body["decision"]["verdict"], "reject");
    assert_eq!(
        rejected.body["decision"]["actor_account_id"],
        member.to_string()
    );
    assert_eq!(
        rejected.body["decision"]["feedback"],
        "Fix footer overlap password=[REDACTED]"
    );
    let signature = rejected.body["decision"]["feedback_signature"]
        .as_str()
        .expect("signature")
        .to_owned();
    assert_eq!(signature.len(), 64);
    assert_eq!(
        rejected.body["decision"]["findings"][0]["file"],
        "src/footer.rs"
    );
    assert_eq!(rejected.body["run_status"], "failed");
    assert_eq!(rejected.body["task_status"], "ready");
    let request_id = response_request_id(&rejected);
    let review_inner = rejected.body["decision"]["id"]
        .as_str()
        .expect("decision id");
    let task_row = sqlx::query(
        "SELECT status, attempts_used, last_feedback_signature, same_signature_streak \
         FROM tasks WHERE id = $1",
    )
    .bind(task_id)
    .fetch_one(&app.pool)
    .await
    .expect("task");
    assert_eq!(task_row.get::<String, _>("status"), "ready");
    assert_eq!(task_row.get::<i32, _>("attempts_used"), 1);
    assert_eq!(
        task_row
            .get::<Option<String>, _>("last_feedback_signature")
            .as_deref(),
        Some(signature.as_str())
    );
    assert_eq!(task_row.get::<i32, _>("same_signature_streak"), 1);
    let run_row =
        sqlx::query("SELECT status, failure_class, failure_reason FROM runs WHERE id = $1")
            .bind(run_id)
            .fetch_one(&app.pool)
            .await
            .expect("run");
    assert_eq!(run_row.get::<String, _>("status"), "failed");
    assert_eq!(
        run_row.get::<Option<String>, _>("failure_class").as_deref(),
        Some("review_rejection")
    );
    assert_eq!(
        run_row
            .get::<Option<String>, _>("failure_reason")
            .as_deref(),
        Some("review_rejected")
    );
    let human_decisions: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM review_decisions WHERE run_id = $1 AND source = 'human'",
    )
    .bind(run_id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(human_decisions, 1);
    let active_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status = 'queued'",
    )
    .bind(task_id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(active_commands, 1);
    let feedback = load_task_feedback_for_run(&app.pool, task_id, None)
        .await
        .expect("feedback query")
        .expect("task feedback");
    let previous_feedback = feedback.previous_feedback.expect("previous feedback");
    assert!(previous_feedback.contains("Fix footer overlap"));
    assert!(previous_feedback.contains("button overlaps footer"));
    assert_eq!(
        feedback.feedback_signature.as_deref(),
        Some(signature.as_str())
    );
    assert_eq!(feedback.failure_reason, Some(FailureReason::ReviewRejected));
    assert_eq!(feedback.same_signature_streak, 1);
    let audit_row = sqlx::query(
        "SELECT request_id, metadata::text AS metadata FROM audit_events \
         WHERE action = 'review.human_decision' AND target_id = $1",
    )
    .bind(Uuid::parse_str(review_inner).expect("decision uuid"))
    .fetch_one(&app.pool)
    .await
    .expect("human review audit");
    assert_eq!(
        audit_row.get::<Option<Uuid>, _>("request_id"),
        Some(request_id)
    );
    let metadata = audit_row.get::<String, _>("metadata");
    assert!(!metadata.contains("TEST_p206_review_secret"));
    assert_no_secret(&app.pool, "TEST_p206_review_secret").await;

    // Duplicate decision after the run already moved on returns conflict with no new row.
    let duplicate = send_json(
        &app,
        Method::POST,
        &review_url,
        member_session.mutation_headers(),
        Some(&reject_body),
    )
    .await;
    duplicate.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        duplicate.body["error"]["message"],
        "Run is not awaiting review."
    );
    let decisions_after_duplicate: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE task_id = $1")
            .bind(task_id)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(decisions_after_duplicate, 2);

    // Claim and complete the next run_task attempt, then repeat the same rejection signature.
    let service = QueueService::new(app.pool.clone());
    let claim_time = OffsetDateTime::now_utc() - Duration::hours(1) + Duration::seconds(3);
    let worker = seed_worker(
        &app.pool,
        &format!("p206-review-retry-{}", new_id().simple()),
    )
    .await;
    let second_claim = claim_task(&service, worker, project, claim_time).await;
    assert_eq!(second_claim.command.task_id, Some(task_id));
    let second_run_id = second_claim.run.as_ref().expect("run").id;
    complete_run_task(
        &app,
        &service,
        &second_claim,
        approve_result(&format!("atrium/task-{task_id}")),
        claim_time + Duration::seconds(1),
    )
    .await;
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT status FROM tasks WHERE id = $1")
            .bind(task_id)
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        "review"
    );
    let second_review_url = format!("/api/v1/runs/{second_run_id}/review");
    let repeated = send_json(
        &app,
        Method::POST,
        &second_review_url,
        member_session.mutation_headers(),
        Some(&reject_body),
    )
    .await;
    assert_eq!(repeated.status, StatusCode::OK, "{}", repeated.text);
    assert_eq!(repeated.body["run_status"], "failed");
    assert_eq!(repeated.body["task_status"], "blocked");
    assert_eq!(
        repeated.body["decision"]["feedback_signature"].as_str(),
        Some(signature.as_str())
    );
    let blocked = sqlx::query(
        "SELECT status, needs_attention_reason, attempts_used FROM tasks WHERE id = $1",
    )
    .bind(task_id)
    .fetch_one(&app.pool)
    .await
    .expect("blocked task");
    assert_eq!(blocked.get::<String, _>("status"), "blocked");
    assert_eq!(
        blocked
            .get::<Option<String>, _>("needs_attention_reason")
            .as_deref(),
        Some("same_signature")
    );
    assert_eq!(blocked.get::<i32, _>("attempts_used"), 2);
    let queued_after_block: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(task_id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(queued_after_block, 0);
    let human_total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM review_decisions WHERE task_id = $1 AND source = 'human'",
    )
    .bind(task_id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(human_total, 2);

    // request_changes is treated as rejection feedback with a canonical signature.
    let (change_task, change_run, _) = prepare_awaiting_review_run(
        &app,
        project,
        owner,
        TaskKind::Implementation,
        "Human request changes",
    )
    .await;
    let request_changes = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/runs/{change_run}/review"),
        member_session.mutation_headers(),
        Some(&json!({
            "decision": "request_changes",
            "feedback": "Please add regression tests",
            "findings": [{
                "file": "src/lib.rs",
                "line": 3,
                "severity": "major",
                "message": "missing tests"
            }]
        })),
    )
    .await;
    assert_eq!(
        request_changes.status,
        StatusCode::OK,
        "{}",
        request_changes.text
    );
    assert_eq!(
        request_changes.body["decision"]["verdict"],
        "request_changes"
    );
    assert_eq!(request_changes.body["decision"]["source"], "human");
    assert_eq!(
        request_changes.body["decision"]["feedback_signature"]
            .as_str()
            .map(str::len),
        Some(64)
    );
    assert_eq!(request_changes.body["run_status"], "failed");
    assert_eq!(request_changes.body["task_status"], "ready");
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT status FROM tasks WHERE id = $1")
            .bind(change_task)
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        "ready"
    );
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn stop_during_review_preserves_evidence_and_cancels_only_an_unclaimed_merge() {
    let Some(db) = migrated_test_db_or_skip("stop-review").await else {
        return;
    };
    let app = TestApp::new(&db, 4096);
    let owner = seed_account(&app.pool, "stop-review@example.test", "owner").await;
    let project = seed_project(&app.pool, "stop-review", owner).await;
    configure_project(&app.pool, project, "human_approval", "verify.sh").await;
    let session = login(&app, "stop-review@example.test").await;
    for (approve, claim_merge) in [(false, false), (true, false), (true, true)] {
        let (task, run, claimed) = prepare_awaiting_review_run(
            &app,
            project,
            owner,
            TaskKind::Implementation,
            "Stop in review",
        )
        .await;
        if approve {
            let result = send_json(
                &app,
                Method::POST,
                &format!("/api/v1/runs/{run}/review"),
                session.mutation_headers(),
                Some(&json!({"decision":"approve"})),
            )
            .await;
            assert_eq!(result.status, StatusCode::OK, "{}", result.text);
        }
        let claimed_merge = if claim_merge {
            let merge = claim_task(
                &QueueService::new(app.pool.clone()),
                claimed.command.worker_id.unwrap(),
                project,
                OffsetDateTime::now_utc(),
            )
            .await;
            assert_eq!(merge.command.kind, CommandKind::MergeRun);
            Some((merge.command.id, merge.lease_expires_at))
        } else {
            None
        };
        let original: (Option<String>, i64, i64, Option<i64>) = sqlx::query_as(
            "SELECT r.head_commit,(SELECT count(*) FROM review_decisions WHERE run_id=$1),
                    (SELECT count(*) FROM spend_ledger WHERE run_id=$1),
                    (SELECT sum(cost_micros)::bigint FROM spend_ledger WHERE run_id=$1)
             FROM runs r WHERE r.id=$1",
        )
        .bind(run)
        .fetch_one(&app.pool)
        .await
        .unwrap();
        assert!(original.0.is_some());
        assert_eq!(original.1, if approve { 2 } else { 1 });
        assert_eq!((original.2, original.3), (1, Some(1000)));
        let cancelled = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/runs/{run}/cancel"),
            session.mutation_headers(),
            Some(&json!({})),
        )
        .await;
        if claim_merge {
            cancelled.assert_error(StatusCode::CONFLICT, "conflict");
            let cancel_task = send_json(
                &app,
                Method::POST,
                &format!("/api/v1/tasks/{task}/cancel"),
                session.mutation_headers(),
                Some(&json!({})),
            )
            .await;
            cancel_task.assert_error(StatusCode::CONFLICT, "conflict");
            assert_eq!(
                cancel_task.body["error"]["details"]["reason_code"],
                "merge_started"
            );
        } else {
            assert_eq!(cancelled.status, StatusCode::OK, "{}", cancelled.text);
        }
        let row: (String, Option<String>, i32, String, Option<String>) = sqlx::query_as(
            "SELECT t.status,t.needs_attention_reason,t.attempts_used,r.status,
                (SELECT status FROM worker_commands WHERE run_id=r.id AND kind='merge_run')
             FROM tasks t JOIN runs r ON r.task_id=t.id WHERE r.id=$1 AND t.id=$2",
        )
        .bind(run)
        .bind(task)
        .fetch_one(&app.pool)
        .await
        .unwrap();
        if let Some((merge_id, expiry)) = claimed_merge {
            assert_eq!(
                row,
                (
                    "review".into(),
                    None,
                    1,
                    "running".into(),
                    Some("running".into())
                )
            );
            // The 409 can arrive while SQLx is still rolling back the cancellation.
            // Synchronize on the same row and exercise SKIP LOCKED before releasing it.
            let queue = QueueService::new(app.pool.clone());
            let expired = expiry + Duration::seconds(1);
            let mut lock = app.pool.begin().await.unwrap();
            let locked: Uuid = sqlx::query_scalar(
                "SELECT id FROM worker_commands WHERE id=$1 AND status='running' FOR UPDATE",
            )
            .bind(merge_id)
            .fetch_one(lock.as_mut())
            .await
            .unwrap();
            assert_eq!(locked, merge_id);
            let skipped = queue.recover_expired(expired).await.unwrap();
            assert_eq!(skipped.recovered_commands, []);
            lock.rollback().await.unwrap();

            // After losing the lease the worktree may already contain the merge.
            // A queued retry must reconcile it before an operator can assume it stopped.
            let report = queue.recover_expired(expired).await.unwrap();
            let [recovered] = report.recovered_commands.as_slice() else {
                panic!("expected exactly one recovered merge: {report:?}");
            };
            assert_eq!(recovered.command_id, merge_id);
            assert_eq!(recovered.run_id, Some(run));
            let retry = recovered
                .new_command_id
                .expect("lost merge needs reconciliation");
            let response = send_json(
                &app,
                Method::POST,
                &format!("/api/v1/runs/{run}/cancel"),
                session.mutation_headers(),
                Some(&json!({})),
            )
            .await;
            response.assert_error(StatusCode::CONFLICT, "conflict");
            assert_eq!(
                response.body["error"]["details"]["reason_code"],
                "merge_started"
            );
            let cancel_task = send_json(
                &app,
                Method::POST,
                &format!("/api/v1/tasks/{task}/cancel"),
                session.mutation_headers(),
                Some(&json!({})),
            )
            .await;
            cancel_task.assert_error(StatusCode::CONFLICT, "conflict");
            let cancel_command = QueueService::new(app.pool.clone())
                .cancel_command(&atrium_server::queue::CancelCommandRequest {
                    command_id: retry,
                    reason: None,
                    actor: QueueActor::User(owner),
                    now: expiry + Duration::seconds(2),
                })
                .await;
            assert!(matches!(
                cancel_command,
                Err(atrium_server::queue::QueueError::MergeStarted)
            ));
            let retry_status: String =
                sqlx::query_scalar("SELECT status FROM worker_commands WHERE id=$1")
                    .bind(retry)
                    .fetch_one(&app.pool)
                    .await
                    .unwrap();
            assert_eq!(retry_status, "queued");
        } else {
            assert_eq!(
                row,
                (
                    "blocked".into(),
                    Some("run_stopped".into()),
                    0,
                    "cancelled".into(),
                    approve.then(|| "cancelled".into())
                )
            );
        }
        let saved: (Option<String>, i64, i64, Option<i64>) = sqlx::query_as(
            "SELECT r.head_commit,(SELECT count(*) FROM review_decisions WHERE run_id=$1),
                    (SELECT count(*) FROM spend_ledger WHERE run_id=$1),
                    (SELECT sum(cost_micros)::bigint FROM spend_ledger WHERE run_id=$1)
             FROM runs r WHERE r.id=$1",
        )
        .bind(run)
        .fetch_one(&app.pool)
        .await
        .unwrap();
        assert_eq!(saved, original);
    }
}

#[tokio::test]
async fn human_review_approve_enqueues_merge_and_conflict_rules() {
    let Some(db) = migrated_test_db_or_skip("p206_human_review_approve_merge_conflicts").await
    else {
        return;
    };
    let app = TestApp::new(&db, 4096);
    let owner = seed_account(&app.pool, "p206-approve-owner@example.test", "owner").await;
    let member = seed_account(&app.pool, "p206-approve-member@example.test", "member").await;
    let project = seed_project(&app.pool, "p206-approve", owner).await;
    configure_project(&app.pool, project, "human_approval", "verify.sh").await;
    add_membership(&app.pool, project, member, "member", owner).await;
    let member_session = login(&app, "p206-approve-member@example.test").await;

    let (task_id, run_id, _claimed) = prepare_awaiting_review_run(
        &app,
        project,
        owner,
        TaskKind::Implementation,
        "Human approve merge",
    )
    .await;
    let review_url = format!("/api/v1/runs/{run_id}/review");
    let approve_body = json!({"decision": "approve", "feedback": "LGTM"});

    // PAT with task:review works for human approval and is recorded with the actor account.
    let pat_review = create_pat(
        &app.pool,
        member,
        &[project],
        &["task:review"],
        false,
        "p206-approve-pat",
    )
    .await;
    let approved = send_json(
        &app,
        Method::POST,
        &review_url,
        review_headers(&pat_review),
        Some(&approve_body),
    )
    .await;
    assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);
    assert_eq!(approved.body["decision"]["source"], "human");
    assert_eq!(approved.body["decision"]["verdict"], "approve");
    assert_eq!(approved.body["run_status"], "running");
    assert_eq!(approved.body["task_status"], "review");
    assert!(approved.header("etag").is_some());
    let decision_id = approved.body["decision"]["id"]
        .as_str()
        .expect("decision id");
    let merge_commands: Vec<(Uuid, String, Value)> = sqlx::query_as(
        "SELECT id, status, payload FROM worker_commands WHERE run_id = $1 AND kind = 'merge_run'",
    )
    .bind(run_id)
    .fetch_all(&app.pool)
    .await
    .expect("merge command");
    assert_eq!(merge_commands.len(), 1);
    assert_eq!(merge_commands[0].1, "queued");
    assert_eq!(merge_commands[0].2["target_branch"], "dev");
    let payload_text = merge_commands[0].2.to_string();
    assert!(!payload_text.contains("main"));
    assert!(!payload_text.contains("force"));
    let merge_audit: Option<Uuid> = sqlx::query_scalar(
        "SELECT request_id FROM audit_events WHERE action = 'review.human_decision' AND target_id = $1",
    )
    .bind(Uuid::parse_str(decision_id).expect("decision uuid"))
    .fetch_optional(&app.pool)
    .await
    .expect("audit query");
    assert!(merge_audit.is_some());

    // Second decision while merge is pending is rejected.
    let duplicate = send_json(
        &app,
        Method::POST,
        &review_url,
        member_session.mutation_headers(),
        Some(&approve_body),
    )
    .await;
    duplicate.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        duplicate.body["error"]["message"],
        "Run is not awaiting review."
    );

    // Complete the merge, then any further decision is rejected as already completed.
    complete_merge_success(
        &app,
        project,
        run_id,
        &format!("atrium/task-{task_id}"),
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    )
    .await;
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT status FROM tasks WHERE id = $1")
            .bind(task_id)
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        "blocked"
    );
    let final_run = sqlx::query("SELECT status, merge_commit FROM runs WHERE id = $1")
        .bind(run_id)
        .fetch_one(&app.pool)
        .await
        .expect("final run");
    assert_eq!(final_run.get::<String, _>("status"), "succeeded");
    assert_eq!(
        final_run
            .get::<Option<String>, _>("merge_commit")
            .as_deref(),
        Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
    );
    let after_merge = send_json(
        &app,
        Method::POST,
        &review_url,
        member_session.mutation_headers(),
        Some(&approve_body),
    )
    .await;
    after_merge.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        after_merge.body["error"]["message"],
        "Run is already completed."
    );
    let decision_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE run_id = $1")
            .bind(run_id)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(decision_count, 2);
    let merge_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE run_id = $1 AND kind = 'merge_run'",
    )
    .bind(run_id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(merge_count, 1);

    // Decision on a run that has not finished run_task yet returns conflict and writes nothing.
    let service = QueueService::new(app.pool.clone());
    let now = OffsetDateTime::now_utc() - Duration::hours(1);
    let running_task = queue_task(
        &service,
        project,
        owner,
        TaskKind::Implementation,
        "Still running",
        now,
    )
    .await;
    let worker = seed_worker(&app.pool, &format!("p206-running-{}", new_id().simple())).await;
    let running_claim = claim_task(&service, worker, project, now + Duration::seconds(1)).await;
    let running_run = running_claim.run.as_ref().expect("run").id;
    let not_awaiting = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/runs/{running_run}/review"),
        member_session.mutation_headers(),
        Some(&approve_body),
    )
    .await;
    not_awaiting.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        not_awaiting.body["error"]["message"],
        "Run is not awaiting review."
    );
    let decisions_for_running: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE task_id = $1")
            .bind(running_task)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(decisions_for_running, 0);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn design_study_and_visual_task_never_automerge_human_policy_behaviour() {
    let Some(db) = migrated_test_db_or_skip("p206_design_visual_human_policy").await else {
        return;
    };
    let app = TestApp::new(&db, 4096);
    let owner = seed_account(&app.pool, "p206-design-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p206-design", owner).await;
    configure_project(&app.pool, project, "full_autonomy", "verify.sh").await;
    let owner_session = login(&app, "p206-design-owner@example.test").await;

    // DesignStudy under full autonomy + verify + reviewer approve still waits for a human and
    // human approval completes review -> done without any merge command.
    let (design_task, design_run, _) =
        prepare_awaiting_review_run(&app, project, owner, TaskKind::DesignStudy, "Design study")
            .await;
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT status FROM tasks WHERE id = $1")
            .bind(design_task)
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        "review"
    );
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT status FROM runs WHERE id = $1")
            .bind(design_run)
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        "waiting_for_approval"
    );
    let design_merges_before: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'merge_run'",
    )
    .bind(design_task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(design_merges_before, 0, "design never automerges");
    let design_approved = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/runs/{design_run}/review"),
        owner_session.mutation_headers(),
        Some(&json!({"decision": "approve", "feedback": "Design selected"})),
    )
    .await;
    assert_eq!(
        design_approved.status,
        StatusCode::OK,
        "{}",
        design_approved.text
    );
    assert_eq!(design_approved.body["decision"]["source"], "human");
    assert_eq!(design_approved.body["decision"]["verdict"], "approve");
    assert_eq!(design_approved.body["run_status"], "succeeded");
    assert_eq!(design_approved.body["task_status"], "done");
    let design_run_row = sqlx::query("SELECT status, merge_commit FROM runs WHERE id = $1")
        .bind(design_run)
        .fetch_one(&app.pool)
        .await
        .expect("design run");
    assert_eq!(design_run_row.get::<String, _>("status"), "succeeded");
    assert!(
        design_run_row
            .get::<Option<String>, _>("merge_commit")
            .is_none()
    );
    let design_merges_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'merge_run'",
    )
    .bind(design_task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(design_merges_after, 0, "design human approve never merges");
    let design_event: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE run_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'review.human_approved' LIMIT 1",
    )
    .bind(design_run)
    .fetch_optional(&app.pool)
    .await
    .expect("design event");
    let design_event = design_event.expect("design human approved event");
    assert_eq!(design_event["merge_required"], false);
    let duplicate_design = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/runs/{design_run}/review"),
        owner_session.mutation_headers(),
        Some(&json!({"decision": "approve"})),
    )
    .await;
    duplicate_design.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        duplicate_design.body["error"]["message"],
        "Run is already completed."
    );

    // Even an internal enqueue or a command left by an older server must
    // respect the policy on this reviewed design. A visual task below may
    // still merge its implementation after explicit human approval.
    let service = QueueService::new(app.pool.clone());
    let now = OffsetDateTime::now_utc();
    let result = service
        .enqueue_merge_run(&atrium_server::queue::EnqueueMergeRunRequest {
            run_id: design_run,
            idempotency_key: None,
            payload: json!({}),
            priority: None,
            actor: QueueActor::System,
            now,
        })
        .await;
    assert!(matches!(
        result,
        Err(atrium_server::queue::QueueError::Conflict(_))
    ));
    sqlx::query(
        "INSERT INTO worker_commands(id,project_id,task_id,run_id,kind,status,idempotency_key,payload)
         VALUES ($1,$2,$3,$4,'merge_run','queued','legacy-design-merge','{}')",
    ).bind(new_id()).bind(project).bind(design_task).bind(design_run)
        .execute(&app.pool).await.unwrap();
    let worker_id = seed_worker(&app.pool, "design-merge").await;
    let claimed = service
        .claim_next(&ClaimContext {
            worker_id,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::MergeRun],
            available_slots: 1,
            now,
        })
        .await
        .unwrap();
    assert!(claimed.is_none());
    let safe: bool = sqlx::query_scalar(
        "SELECT c.status='cancelled' AND c.claimed_at IS NULL AND r.merge_commit IS NULL
            AND r.status='succeeded' AND t.status='done'
         FROM worker_commands c JOIN runs r ON r.id=c.run_id JOIN tasks t ON t.id=r.task_id
         WHERE c.run_id=$1 AND c.kind='merge_run'",
    )
    .bind(design_run)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(safe);

    // VisualTask under full autonomy + verify + reviewer approve also waits for a human; an
    // explicit human approval may then enqueue merge_run.
    let (visual_task, visual_run, _) =
        prepare_awaiting_review_run(&app, project, owner, TaskKind::VisualTask, "Visual task")
            .await;
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT status FROM tasks WHERE id = $1")
            .bind(visual_task)
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        "review"
    );
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT status FROM runs WHERE id = $1")
            .bind(visual_run)
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        "waiting_for_approval"
    );
    let visual_merges_before: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'merge_run'",
    )
    .bind(visual_task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(visual_merges_before, 0, "visual task never automerges");
    let visual_approved = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/runs/{visual_run}/review"),
        owner_session.mutation_headers(),
        Some(&json!({"decision": "approve", "feedback": "Visual approved"})),
    )
    .await;
    assert_eq!(
        visual_approved.status,
        StatusCode::OK,
        "{}",
        visual_approved.text
    );
    assert_eq!(visual_approved.body["run_status"], "running");
    assert_eq!(visual_approved.body["task_status"], "review");
    let visual_merges_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'merge_run'",
    )
    .bind(visual_task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        visual_merges_after, 1,
        "human-approved visual task may merge"
    );
    complete_merge_success(
        &app,
        project,
        visual_run,
        &format!("atrium/task-{visual_task}"),
        "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
    )
    .await;
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT status FROM tasks WHERE id = $1")
            .bind(visual_task)
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        "done"
    );
    let visual_final_run = sqlx::query("SELECT status, merge_commit FROM runs WHERE id = $1")
        .bind(visual_run)
        .fetch_one(&app.pool)
        .await
        .expect("visual run");
    assert_eq!(visual_final_run.get::<String, _>("status"), "succeeded");
    assert_eq!(
        visual_final_run
            .get::<Option<String>, _>("merge_commit")
            .as_deref(),
        Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
    );
    db.cleanup().await.expect("cleanup");
}

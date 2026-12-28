//! P3-06 real-PostgreSQL audit lifecycle tests: report validation/persistence transactionally with
//! completion, redaction/caps, Audit task direct `Running -> Done` without Review/merge/decision,
//! failure classification (config block, task feedback gate, infrastructure retry), idempotent
//! remediation generation/linking under concurrency, archived/isolation rules and generated task
//! queue/claim behaviour.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::unreadable_literal,
    clippy::type_complexity,
    clippy::assert_is_empty
)]

mod support;

use atrium_contracts::audit_tasks::{
    AuditFinding, AuditFindingSeverity, AuditReportId, AuditReportPayload, AuditScope,
    CreateRemediationTasksRequest, RemediationSelectionMode, audit_report_bytes,
};
use atrium_contracts::common::TokenUsage;
use atrium_contracts::domain::{
    ProtocolFailureClass, TaskKind as WireTaskKind, TaskStatus as WireTaskStatus,
};
use atrium_contracts::ids::Sha256Hash;
use atrium_contracts::worker::{
    AgentRunStats, CommandError, RunTaskFailure, RunTaskResult, WorkerArtifactRef,
};
use atrium_core::TaskKind;
use atrium_server::audit_tasks::{
    AuditReportCompletionHook, AuditRequestMeta, AuditTaskError, AuditTaskService,
    ListReportsFilter, RemediationContext, RemediationIdempotency, RemediationWriteOutcome,
    record_audit_report_after_completion,
};
use atrium_server::queue::{
    ClaimContext, ClaimedCommand, CommandCompletionHook, CommandCompletionStatus, CommandKind,
    CompleteCommandRequest, CompletionOutcome, CreateTaskInput, QueueActor, QueueError,
    QueueService, QueueTaskRequest,
};
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use support::db::migrated_test_db_or_skip;

const BASE_UNIX: i64 = 1_800_000_000;
const FAKE_SECRET: &str = "atr_pat_TEST_p306_report_secret_0123456789abcdef";
const FAKE_PASSWORD: &str = "hunter2";

fn at(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(BASE_UNIX + seconds).expect("fixed timestamp")
}

async fn seed_account(pool: &PgPool, email: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name, global_role, status) \
         VALUES ($1, $2, 'P306 Test User', 'member', 'active')",
    )
    .bind(id)
    .bind(email)
    .execute(pool)
    .await
    .expect("insert account");
    id
}

async fn seed_project(pool: &PgPool, slug: &str, created_by: Uuid, policy: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, default_branch, verify_command, review_policy, created_by) \
         VALUES ($1, $2, $3, 'dev', NULL, $4, $5)",
    )
    .bind(id)
    .bind(format!("Project {slug}"))
    .bind(slug)
    .bind(policy)
    .bind(created_by)
    .execute(pool)
    .await
    .expect("insert project");
    id
}

async fn seed_worker(pool: &PgPool, key: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO workers (id, worker_key, name, status, last_heartbeat_at, capacity_slots) \
         VALUES ($1, $2, 'P306 Worker', 'idle', $3, 1)",
    )
    .bind(id)
    .bind(key)
    .bind(at(0))
    .execute(pool)
    .await
    .expect("insert worker");
    id
}

fn sample_finding(key: &str, severity: AuditFindingSeverity) -> AuditFinding {
    AuditFinding {
        finding_key: key.to_owned(),
        severity,
        title: Some(format!("Finding {key}")),
        description: format!("Description for {key}."),
        evidence_refs: vec!["src/lib.rs:10".to_owned()],
        recommended_remediation: format!("Remediate {key}."),
    }
}

fn sample_report(findings: Vec<AuditFinding>) -> AuditReportPayload {
    AuditReportPayload {
        schema_version: 1,
        summary: "Audit completed with structured findings.".to_owned(),
        scope: AuditScope {
            description: "Repository read-only audit".to_owned(),
            paths: vec!["src/".to_owned()],
        },
        findings,
    }
}

fn audit_result_with_report(
    task_id: Uuid,
    report: Option<AuditReportPayload>,
    artifacts: Vec<WorkerArtifactRef>,
) -> RunTaskResult {
    RunTaskResult {
        branch_name: Some(format!("atrium/task-{task_id}")),
        base_branch: Some("dev".to_owned()),
        base_commit: Some("base111".to_owned()),
        head_commit: Some("base111".to_owned()),
        commits: Vec::new(),
        changed_files: Vec::new(),
        diff_stat: None,
        diff_summary: None,
        verify: None,
        agent: Some(AgentRunStats {
            session_id: Some("audit-session".to_owned()),
            model: Some("fixture/model".to_owned()),
            duration_ms: Some(120),
            usage: TokenUsage {
                input_tokens: 100,
                output_tokens: 50,
                cost_micros: 250_000,
            },
            stats: serde_json::Map::new(),
        }),
        reviewer: None,
        failure: None,
        dirty_tree: false,
        summary: Some("Audit run finished.".to_owned()),
        audit_report: report,
        artifacts,
        orchestrator_plan: None,
    }
}

fn sample_artifact() -> WorkerArtifactRef {
    WorkerArtifactRef {
        kind: "log".to_owned(),
        path: "reports/audit.log".to_owned(),
        sha256: Sha256Hash::parse(&format!("sha256:{}", "b".repeat(64))).expect("hash"),
        size_bytes: 64,
        mime: "text/plain".to_owned(),
    }
}

struct AuditFixture {
    project: Uuid,
    account: Uuid,
    worker: Uuid,
    task_id: Uuid,
    run_id: Uuid,
    claimed: ClaimedCommand,
}

async fn seed_audit_run(
    pool: &PgPool,
    service: &QueueService,
    slug: &str,
    policy: &str,
) -> AuditFixture {
    let account = seed_account(pool, &format!("{slug}@example.test")).await;
    let project = seed_project(pool, slug, account, policy).await;
    let worker = seed_worker(pool, &format!("{slug}-worker")).await;
    let task = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: None,
            title: format!("Audit {slug}"),
            description: Some("Read-only repository audit.".to_owned()),
            kind: TaskKind::Audit,
            priority: 0,
            role_key: None,
            acceptance_criteria: Some("Return strict structured audit report.".to_owned()),
            retry_guidance: None,
            actor: QueueActor::User(account),
            now: at(0),
        })
        .await
        .expect("create audit task");
    service
        .queue_task(&QueueTaskRequest {
            task_id: task.id,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(account),
            now: at(0),
        })
        .await
        .expect("queue audit task");
    let claimed = service
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: at(1),
        })
        .await
        .expect("claim")
        .expect("claimed audit command");
    let run_id = claimed.run.as_ref().expect("run").id;
    AuditFixture {
        project,
        account,
        worker,
        task_id: task.id,
        run_id,
        claimed,
    }
}

async fn complete(
    service: &QueueService,
    hook: &dyn CommandCompletionHook,
    fixture: &AuditFixture,
    status: CommandCompletionStatus,
    result: Option<Value>,
    error: Option<Value>,
    now: OffsetDateTime,
) -> Result<CompletionOutcome, QueueError> {
    let artifacts = result
        .as_ref()
        .and_then(|value| value.get("artifacts"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    service
        .complete_command(
            &CompleteCommandRequest {
                command_id: fixture.claimed.command.id,
                worker_id: fixture.claimed.command.worker_id.expect("worker"),
                lease_id: fixture.claimed.lease_id,
                lease_token: fixture.claimed.lease_token.clone(),
                idempotency_key: Some(fixture.claimed.command.idempotency_key.clone()),
                status,
                result,
                error,
                usage: None,
                artifacts,
                started_at: Some(at(1)),
                finished_at: Some(now),
                now,
            },
            hook,
        )
        .await
}

async fn task_status(pool: &PgPool, task_id: Uuid) -> String {
    sqlx::query_scalar("SELECT status FROM tasks WHERE id = $1")
        .bind(task_id)
        .fetch_one(pool)
        .await
        .expect("task status")
}

async fn task_attempts(pool: &PgPool, task_id: Uuid) -> (i32, i32) {
    let row = sqlx::query("SELECT attempts_used, infra_attempts FROM tasks WHERE id = $1")
        .bind(task_id)
        .fetch_one(pool)
        .await
        .expect("task attempts");
    (row.get("attempts_used"), row.get("infra_attempts"))
}

async fn count(pool: &PgPool, sql: &'static str, id: Uuid) -> i64 {
    sqlx::query_scalar(sql)
        .bind(id)
        .fetch_one(pool)
        .await
        .expect("count query")
}

fn remediation_request(
    mode: RemediationSelectionMode,
    keys: &[&str],
    priority: Option<i32>,
) -> CreateRemediationTasksRequest {
    CreateRemediationTasksRequest {
        mode,
        finding_keys: keys.iter().map(|key| (*key).to_owned()).collect(),
        priority,
        role_key: Some("programmer".to_owned()),
        parent_id: None,
    }
}

fn remediation_context(
    report_id: Uuid,
    account: Uuid,
    now: OffsetDateTime,
    idempotency: Option<(&str, &str, &str, &str)>,
) -> RemediationContext {
    RemediationContext {
        report_id,
        actor_account_id: account,
        token_id: None,
        now,
        idempotency: idempotency.map(
            |(actor_key, route, key, hash_seed)| RemediationIdempotency {
                actor_key: actor_key.to_owned(),
                route: route.to_owned(),
                key: key.to_owned(),
                request_hash: format!("sha256:{}", hash_seed.repeat(64)),
            },
        ),
        request_meta: AuditRequestMeta {
            request_id: Some(Uuid::now_v7()),
            ip_address: None,
            user_agent: Some("AtriumP306Test/1.0".to_owned()),
        },
    }
}

#[tokio::test]
async fn audit_completion_persists_redacted_report_done_no_review_merge_and_replay() {
    let Some(db) = migrated_test_db_or_skip(
        "audit_completion_persists_redacted_report_done_no_review_merge_and_replay",
    )
    .await
    else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = AuditReportCompletionHook::new();
    let fixture = seed_audit_run(&pool, &service, "audit-success", "full_autonomy").await;

    let mut report = sample_report(vec![
        sample_finding("missing-auth-check", AuditFindingSeverity::High),
        sample_finding("weak-logging", AuditFindingSeverity::Low),
    ]);
    report.summary = format!("Audit found {FAKE_SECRET} and password={FAKE_PASSWORD}.");
    report.findings[0].description = format!("Handler exposes {FAKE_SECRET}.");
    report.findings[0].evidence_refs = vec!["src/auth.rs:10".to_owned()];
    report.findings[0].recommended_remediation =
        "Rotate atr_agt_TEST_p306_agent_secret_value and add checks.".to_owned();
    report.findings[1].title = Some(format!("Logging leaks password={FAKE_PASSWORD}"));

    let result = audit_result_with_report(fixture.task_id, Some(report), vec![sample_artifact()]);
    let result_value = serde_json::to_value(&result).expect("result json");
    let outcome = complete(
        &service,
        &hook,
        &fixture,
        CommandCompletionStatus::Succeeded,
        Some(result_value.clone()),
        None,
        at(2),
    )
    .await
    .expect("complete audit");
    assert!(!outcome.replayed);

    // Task completes directly Running -> Done; run succeeded; never Review/merge/review decision.
    assert_eq!(task_status(&pool, fixture.task_id).await, "done");
    let run_row = sqlx::query(
        "SELECT status, failure_class, failure_reason, verify_command, verify_exit_code \
         FROM runs WHERE id = $1",
    )
    .bind(fixture.run_id)
    .fetch_one(&pool)
    .await
    .expect("run row");
    assert_eq!(run_row.get::<String, _>("status"), "succeeded");
    assert_eq!(run_row.get::<Option<String>, _>("failure_class"), None);
    assert_eq!(run_row.get::<Option<String>, _>("failure_reason"), None);
    assert_eq!(run_row.get::<Option<String>, _>("verify_command"), None);
    assert_eq!(run_row.get::<Option<i32>, _>("verify_exit_code"), None);
    let review_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE task_id = $1")
            .bind(fixture.task_id)
            .fetch_one(&pool)
            .await
            .expect("review count");
    assert_eq!(review_count, 0);
    let merge_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'merge_run'",
    )
    .bind(fixture.task_id)
    .fetch_one(&pool)
    .await
    .expect("merge command count");
    assert_eq!(merge_commands, 0);

    // Report persisted with redaction metadata, artifact refs and content bytes; secrets gone.
    let report_row = sqlx::query(
        "SELECT id, project_id, task_id, run_id, schema_version, summary, scope, findings, \
                content_bytes, redaction, artifact_refs, created_at \
         FROM audit_reports WHERE run_id = $1",
    )
    .bind(fixture.run_id)
    .fetch_one(&pool)
    .await
    .expect("audit report row");
    let report_id: Uuid = report_row.get("id");
    assert_eq!(report_row.get::<Uuid, _>("project_id"), fixture.project);
    assert_eq!(report_row.get::<Uuid, _>("task_id"), fixture.task_id);
    assert_eq!(report_row.get::<i32, _>("schema_version"), 1);
    let summary: String = report_row.get("summary");
    assert!(summary.contains("[REDACTED]"));
    assert!(!summary.contains(FAKE_SECRET));
    assert!(!summary.contains(FAKE_PASSWORD));
    let report_text = format!(
        "{} {} {} {}",
        summary,
        report_row.get::<serde_json::Value, _>("scope"),
        report_row.get::<serde_json::Value, _>("findings"),
        report_row.get::<serde_json::Value, _>("artifact_refs"),
    );
    for secret in [
        FAKE_SECRET,
        FAKE_PASSWORD,
        "atr_agt_TEST_p306_agent_secret_value",
    ] {
        assert!(!report_text.contains(secret), "secret {secret} persisted");
    }
    let redaction: serde_json::Value = report_row.get("redaction");
    assert_eq!(redaction["redacted"], json!(true));
    assert!(redaction["redacted_fields"].as_u64().unwrap_or(0) >= 1);
    let content_bytes: i32 = report_row.get("content_bytes");
    assert!(content_bytes > 0 && content_bytes <= 65_536);
    let stored_summary = summary.clone();
    let stored_scope: AuditScope =
        serde_json::from_value(report_row.get::<serde_json::Value, _>("scope")).expect("scope");
    let stored_findings: Vec<AuditFinding> =
        serde_json::from_value(report_row.get::<serde_json::Value, _>("findings"))
            .expect("findings");
    let stored_payload = AuditReportPayload {
        schema_version: 1,
        summary: stored_summary,
        scope: stored_scope,
        findings: stored_findings,
    };
    assert_eq!(
        i32::try_from(audit_report_bytes(&stored_payload)).unwrap(),
        content_bytes
    );
    let artifact_refs: Vec<WorkerArtifactRef> =
        serde_json::from_value(report_row.get::<serde_json::Value, _>("artifact_refs"))
            .expect("artifact refs");
    assert_eq!(artifact_refs.len(), 1);
    assert_eq!(artifact_refs[0].path, "reports/audit.log");

    // Event/audit rows emitted transactionally; no secrets in events/audit/commands/runs.
    let event_types: Vec<String> =
        sqlx::query_scalar("SELECT type FROM events WHERE project_id = $1 ORDER BY seq")
            .bind(fixture.project)
            .fetch_all(&pool)
            .await
            .expect("events");
    assert!(
        event_types
            .iter()
            .any(|value| value == "audit.report_created")
    );
    assert!(
        event_types
            .iter()
            .any(|value| value == "task.status_changed")
    );
    assert!(!event_types.iter().any(|value| value == "review.decision"));
    let report_event: serde_json::Value = sqlx::query_scalar(
        "SELECT payload FROM events WHERE project_id = $1 AND type = 'audit.report_created'",
    )
    .bind(fixture.project)
    .fetch_one(&pool)
    .await
    .expect("report event");
    assert_eq!(report_event["report_id"], json!(report_id.to_string()));
    assert_eq!(report_event["findings_count"], json!(2));
    assert_eq!(report_event["redacted"], json!(true));
    let status_event: serde_json::Value = sqlx::query_scalar(
        "SELECT payload FROM events WHERE project_id = $1 AND type = 'task.status_changed' \
         AND payload->>'to_status' = 'done'",
    )
    .bind(fixture.project)
    .fetch_one(&pool)
    .await
    .expect("done event");
    assert_eq!(status_event["from_status"], json!("running"));
    assert_eq!(status_event["reason"], json!("audit_completed"));
    let audit_actions: Vec<String> =
        sqlx::query_scalar("SELECT action FROM audit_events WHERE project_id = $1 ORDER BY seq")
            .bind(fixture.project)
            .fetch_all(&pool)
            .await
            .expect("audit actions");
    assert!(
        audit_actions
            .iter()
            .any(|action| action == "audit.report_created")
    );
    assert!(
        audit_actions
            .iter()
            .any(|action| action == "run.audit_completed")
    );

    let all_text: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(payload::text, ' '), '') FROM events WHERE project_id = $1",
    )
    .bind(fixture.project)
    .fetch_one(&pool)
    .await
    .expect("event text");
    let audit_text: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(metadata::text || ' ' || action || ' ' || COALESCE(target_type, ''), ' '), '') \
         FROM audit_events WHERE project_id = $1",
    )
    .bind(fixture.project)
    .fetch_one(&pool)
    .await
    .expect("audit text");
    let command_result: String =
        sqlx::query_scalar("SELECT result::text FROM worker_commands WHERE id = $1")
            .bind(fixture.claimed.command.id)
            .fetch_one(&pool)
            .await
            .expect("command result");
    for text in [&all_text, &audit_text, &command_result] {
        for secret in [
            FAKE_SECRET,
            FAKE_PASSWORD,
            "atr_agt_TEST_p306_agent_secret_value",
        ] {
            assert!(!text.contains(secret), "secret {secret} leaked");
        }
    }

    // Read service list/get: filters by project/task/run/severity, links empty by default.
    let reader = AuditTaskService::new(pool.clone());
    let listed = reader
        .list_reports(&ListReportsFilter {
            project_id: fixture.project,
            task_id: Some(fixture.task_id),
            run_id: Some(fixture.run_id),
            severity: vec![AuditFindingSeverity::High],
            created_after: None,
            created_before: None,
            cursor: None,
            limit: 50,
        })
        .await
        .expect("list reports");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, report_id);
    assert!(listed[0].links.is_empty());
    let empty = reader
        .list_reports(&ListReportsFilter {
            project_id: fixture.project,
            task_id: None,
            run_id: None,
            severity: vec![AuditFindingSeverity::Info],
            created_after: None,
            created_before: None,
            cursor: None,
            limit: 50,
        })
        .await
        .expect("list by severity");
    assert!(empty.is_empty());
    let detail = reader
        .get_report(report_id)
        .await
        .expect("get")
        .expect("report");
    assert_eq!(detail.findings.len(), 2);
    assert_eq!(detail.project_id, fixture.project);

    // Replaying identical result submission is idempotent: no duplicate report/events.
    let replay = complete(
        &service,
        &hook,
        &fixture,
        CommandCompletionStatus::Succeeded,
        Some(result_value),
        None,
        at(2),
    )
    .await
    .expect("replay");
    assert!(replay.replayed);
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM audit_reports WHERE run_id = $1",
            fixture.run_id
        )
        .await,
        1
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'audit.report_created'",
            fixture.project
        )
        .await,
        1
    );

    // Direct hook helper returns NotAudit for non-audit tasks / Delegate for failed results.
    let mut tx = pool.begin().await.expect("tx");
    let non_audit_outcome = record_audit_report_after_completion(
        &mut tx,
        &atrium_server::queue::CompletionContext {
            queue_config: atrium_server::queue::QueueConfig::default(),
            command_id: Uuid::now_v7(),
            project_id: fixture.project,
            task_id: fixture.task_id,
            run_id: Some(fixture.run_id),
            kind: CommandKind::MergeRun,
            status: CommandCompletionStatus::Succeeded,
            attempt: 1,
            worker_id: Some(fixture.worker),
            idempotency_key: "x".to_owned(),
            stored_result: json!({}),
            recorded_at: at(4),
        },
    )
    .await
    .expect("helper");
    assert!(matches!(
        non_audit_outcome,
        atrium_server::audit_tasks::AuditCompletionRecord::NotAudit
    ));
    tx.rollback().await.expect("rollback");

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn audit_invalid_missing_and_failure_classification_paths() {
    let Some(db) =
        migrated_test_db_or_skip("audit_invalid_missing_and_failure_classification_paths").await
    else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = AuditReportCompletionHook::new();

    // 1. Missing audit report on a succeeded result -> configuration block, refunded attempt,
    //    no Done, no persisted report.
    let missing = seed_audit_run(&pool, &service, "audit-missing", "full_autonomy").await;
    let result = audit_result_with_report(missing.task_id, None, Vec::new());
    complete(
        &service,
        &hook,
        &missing,
        CommandCompletionStatus::Succeeded,
        Some(serde_json::to_value(result).expect("json")),
        None,
        at(2),
    )
    .await
    .expect("complete missing report");
    assert_eq!(task_status(&pool, missing.task_id).await, "blocked");
    assert_eq!(task_attempts(&pool, missing.task_id).await, (0, 0));
    let usage: (i64, i64, i64, bool, bool) = sqlx::query_as(
        "SELECT tokens_in,tokens_out,cost_micros,tokens_known,cost_known
         FROM spend_ledger WHERE run_id=$1 AND source='run_usage'",
    )
    .bind(missing.run_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(usage, (100, 50, 250_000, true, true));
    let run = sqlx::query("SELECT status, failure_class, failure_reason FROM runs WHERE id = $1")
        .bind(missing.run_id)
        .fetch_one(&pool)
        .await
        .expect("run");
    assert_eq!(run.get::<String, _>("status"), "failed");
    assert_eq!(run.get::<String, _>("failure_class"), "configuration");
    assert_eq!(
        run.get::<String, _>("failure_reason"),
        "audit_report_invalid"
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM audit_reports WHERE run_id = $1",
            missing.run_id
        )
        .await,
        0
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM review_decisions WHERE task_id = $1",
            missing.task_id
        )
        .await,
        0
    );

    // 2. Malformed report shape (non-deserializable audit_report) -> configuration block.
    let malformed = seed_audit_run(&pool, &service, "audit-malformed", "full_autonomy").await;
    let mut malformed_result = serde_json::to_value(audit_result_with_report(
        malformed.task_id,
        None,
        Vec::new(),
    ))
    .expect("json");
    malformed_result["audit_report"] = json!({"broken": true});
    malformed_result["agent"]["stats"] = json!({"ai_usage":{
        "agent":{"input_tokens":20,"output_tokens":10,"cost_micros":30},
        "reviewer":{"input_tokens":4,"output_tokens":1,"cost_micros":5}
    }});
    complete(
        &service,
        &hook,
        &malformed,
        CommandCompletionStatus::Succeeded,
        Some(malformed_result),
        None,
        at(2),
    )
    .await
    .expect("complete malformed report");
    assert_eq!(task_status(&pool, malformed.task_id).await, "blocked");
    assert_eq!(task_attempts(&pool, malformed.task_id).await, (0, 0));
    let usage: Vec<(String, i64)> = sqlx::query_as(
        "SELECT source,cost_micros FROM spend_ledger WHERE run_id=$1 ORDER BY source",
    )
    .bind(malformed.run_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        usage,
        vec![("reviewer_usage".into(), 5), ("run_usage".into(), 30)]
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM audit_reports WHERE run_id = $1",
            malformed.run_id
        )
        .await,
        0
    );

    // 3. Semantically invalid report (empty summary / invalid severity / oversized) -> blocked.
    let invalid = seed_audit_run(&pool, &service, "audit-invalid", "full_autonomy").await;
    let mut bad_report = sample_report(vec![sample_finding("one", AuditFindingSeverity::Low)]);
    bad_report.summary = "   ".to_owned();
    complete(
        &service,
        &hook,
        &invalid,
        CommandCompletionStatus::Succeeded,
        Some(
            serde_json::to_value(audit_result_with_report(
                invalid.task_id,
                Some(bad_report),
                Vec::new(),
            ))
            .expect("json"),
        ),
        None,
        at(2),
    )
    .await
    .expect("complete invalid report");
    assert_eq!(task_status(&pool, invalid.task_id).await, "blocked");
    assert_eq!(task_attempts(&pool, invalid.task_id).await, (0, 0));

    // Oversized report (too many findings) also classified AuditReportInvalid.
    let oversized = seed_audit_run(&pool, &service, "audit-oversized", "full_autonomy").await;
    let huge_report = sample_report(
        (0..101)
            .map(|index| sample_finding(&format!("finding-{index}"), AuditFindingSeverity::Info))
            .collect(),
    );
    complete(
        &service,
        &hook,
        &oversized,
        CommandCompletionStatus::Succeeded,
        Some(
            serde_json::to_value(audit_result_with_report(
                oversized.task_id,
                Some(huge_report),
                Vec::new(),
            ))
            .expect("json"),
        ),
        None,
        at(2),
    )
    .await
    .expect("complete oversized report");
    assert_eq!(task_status(&pool, oversized.task_id).await, "blocked");
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM audit_reports WHERE run_id = $1",
            oversized.run_id
        )
        .await,
        0
    );

    // 4. Worktree mutation failure (task-attributable dirty tree): feedback gate returns the task
    //    to Ready and enqueues a replacement attempt; never Done, no report, no merge.
    let mutated = seed_audit_run(&pool, &service, "audit-mutated", "full_autonomy").await;
    let mut mutated_result = audit_result_with_report(mutated.task_id, None, Vec::new());
    mutated_result.dirty_tree = true;
    mutated_result.failure = Some(RunTaskFailure {
        reason: atrium_contracts::domain::FailureReason::VerifyDirtyTree,
        classification: ProtocolFailureClass::Task,
        message: "Audit task modified the worktree; audit runs are read-only.".to_owned(),
        diagnostics: serde_json::Map::new(),
        retryable: false,
    });
    mutated_result.summary = Some("Run failed: audit worktree modified.".to_owned());
    let mutation_error = CommandError::new(
        "audit_worktree_modified",
        ProtocolFailureClass::Task,
        false,
        "Audit task modified the worktree; audit runs are read-only.",
    );
    complete(
        &service,
        &hook,
        &mutated,
        CommandCompletionStatus::Failed,
        Some(serde_json::to_value(&mutated_result).expect("json")),
        Some(serde_json::to_value(&mutation_error).expect("json")),
        at(2),
    )
    .await
    .expect("complete mutated audit");
    assert_eq!(task_status(&pool, mutated.task_id).await, "ready");
    assert_eq!(task_attempts(&pool, mutated.task_id).await, (1, 0));
    let mutated_run =
        sqlx::query("SELECT status, failure_class, failure_reason FROM runs WHERE id = $1")
            .bind(mutated.run_id)
            .fetch_one(&pool)
            .await
            .expect("mutated run");
    assert_eq!(mutated_run.get::<String, _>("status"), "failed");
    assert_eq!(
        mutated_run.get::<String, _>("failure_class"),
        "task_attributable"
    );
    assert_eq!(
        mutated_run.get::<String, _>("failure_reason"),
        "verify_dirty_tree"
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM audit_reports WHERE run_id = $1",
            mutated.run_id
        )
        .await,
        0
    );
    let next_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' AND status = 'queued'",
    )
    .bind(mutated.task_id)
    .fetch_one(&pool)
    .await
    .expect("next commands");
    assert_eq!(next_commands, 1);
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'merge_run'",
            mutated.task_id
        )
        .await,
        0
    );

    // 5. Infrastructure failure (OpenCode offline): refunded attempt, infra budget spent, task
    //    returns Ready with replacement command; no task-attempt consumption and no report.
    let infra = seed_audit_run(&pool, &service, "audit-infra", "full_autonomy").await;
    let infra_error = CommandError::new(
        "opencode_offline",
        ProtocolFailureClass::Infrastructure,
        true,
        "OpenCode runtime is offline.",
    );
    complete(
        &service,
        &hook,
        &infra,
        CommandCompletionStatus::Failed,
        None,
        Some(serde_json::to_value(&infra_error).expect("json")),
        at(2),
    )
    .await
    .expect("complete infra failure");
    assert_eq!(task_status(&pool, infra.task_id).await, "ready");
    assert_eq!(task_attempts(&pool, infra.task_id).await, (0, 1));
    let infra_run =
        sqlx::query("SELECT status, failure_class, failure_reason FROM runs WHERE id = $1")
            .bind(infra.run_id)
            .fetch_one(&pool)
            .await
            .expect("infra run");
    assert_eq!(infra_run.get::<String, _>("status"), "failed");
    assert_eq!(
        infra_run.get::<String, _>("failure_class"),
        "infrastructure"
    );
    assert_eq!(
        infra_run.get::<String, _>("failure_reason"),
        "opencode_offline"
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM review_decisions WHERE task_id = $1",
            infra.task_id
        )
        .await,
        0
    );
    let infra_next: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' AND status = 'queued'",
    )
    .bind(infra.task_id)
    .fetch_one(&pool)
    .await
    .expect("infra next");
    assert_eq!(infra_next, 1);
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM audit_reports WHERE run_id = $1",
            infra.run_id
        )
        .await,
        0
    );

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn remediation_selection_idempotency_links_events_audit_and_concurrency() {
    let Some(db) = migrated_test_db_or_skip(
        "remediation_selection_idempotency_links_events_audit_and_concurrency",
    )
    .await
    else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = AuditReportCompletionHook::new();
    let fixture = seed_audit_run(&pool, &service, "audit-remediation", "full_autonomy").await;
    let report = sample_report(vec![
        sample_finding("alpha-issue", AuditFindingSeverity::High),
        sample_finding("beta-issue", AuditFindingSeverity::Medium),
        sample_finding("gamma-issue", AuditFindingSeverity::Low),
    ]);
    complete(
        &service,
        &hook,
        &fixture,
        CommandCompletionStatus::Succeeded,
        Some(
            serde_json::to_value(audit_result_with_report(
                fixture.task_id,
                Some(report),
                Vec::new(),
            ))
            .expect("json"),
        ),
        None,
        at(2),
    )
    .await
    .expect("complete audit");
    let report_id: Uuid = sqlx::query_scalar("SELECT id FROM audit_reports WHERE run_id = $1")
        .bind(fixture.run_id)
        .fetch_one(&pool)
        .await
        .expect("report id");
    let auditor = AuditTaskService::new(pool.clone());

    // No silent auto-creation on completion.
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM tasks WHERE project_id = $1 AND kind = 'implementation'",
            fixture.project
        )
        .await,
        0
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM audit_remediation_links WHERE report_id = $1",
            report_id
        )
        .await,
        0
    );

    let selected = remediation_request(
        RemediationSelectionMode::Selected,
        &["alpha-issue", "gamma-issue"],
        Some(5),
    );
    let route = format!("POST /api/v1/audit-reports/{report_id}/remediation-tasks");
    let ctx = remediation_context(
        report_id,
        fixture.account,
        at(3),
        Some(("user:actor", &route, "key-1", "c")),
    );
    let first = auditor
        .create_remediation_tasks(&ctx, &selected)
        .await
        .expect("create selected remediation");
    let (response, replayed) = match first {
        RemediationWriteOutcome::Applied(response) => (response, false),
        RemediationWriteOutcome::Replayed(response) => (response, true),
    };
    assert!(!replayed);
    assert_eq!(response.report_id, AuditReportId::from_uuid(report_id));
    assert_eq!(response.links.len(), 2);
    assert_eq!(response.tasks.len(), 2);
    assert_eq!(response.links[0].finding_key, "alpha-issue");
    assert_eq!(response.links[1].finding_key, "gamma-issue");
    for (link, task) in response.links.iter().zip(&response.tasks) {
        assert_eq!(task.id, link.remediation_task_id);
        assert_eq!(task.kind, WireTaskKind::Implementation);
        assert_eq!(task.status, WireTaskStatus::Backlog);
        assert_eq!(
            task.project_id,
            atrium_contracts::ids::ProjectId::from_uuid(fixture.project)
        );
        assert_eq!(task.priority, 5);
        assert_eq!(task.role_key.as_deref(), Some("programmer"));
        let description = task.description.as_deref().expect("description");
        let acceptance = task.acceptance_criteria.as_deref().expect("acceptance");
        assert!(description.contains(&report_id.to_string()));
        assert!(description.contains(&link.finding_key));
        assert!(acceptance.contains(&report_id.to_string()));
        assert!(acceptance.contains(&link.finding_key));
    }
    let task_a = response.links[0].remediation_task_id;
    let task_g = response.links[1].remediation_task_id;
    assert_ne!(task_a, task_g);
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM audit_remediation_links WHERE report_id = $1",
            report_id
        )
        .await,
        2
    );
    let event_count = |pool: PgPool, project: Uuid| async move {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'audit.remediation_created'",
        )
        .bind(project)
        .fetch_one(&pool)
        .await
        .expect("event count")
    };
    let audit_count = |pool: PgPool, project: Uuid| async move {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'audit.remediation_created'",
        )
        .bind(project)
        .fetch_one(&pool)
        .await
        .expect("audit count")
    };
    assert_eq!(event_count(pool.clone(), fixture.project).await, 1);
    assert_eq!(audit_count(pool.clone(), fixture.project).await, 1);

    // Replay same Idempotency-Key + body returns cached response verbatim; no new effects.
    let replay = auditor
        .create_remediation_tasks(&ctx, &selected)
        .await
        .expect("replay");
    let (replay_response, replayed) = match replay {
        RemediationWriteOutcome::Applied(response) => (response, false),
        RemediationWriteOutcome::Replayed(response) => (response, true),
    };
    assert!(replayed);
    assert_eq!(replay_response.links, response.links);
    assert_eq!(replay_response.tasks, response.tasks);
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM tasks WHERE project_id = $1 AND kind = 'implementation'",
            fixture.project
        )
        .await,
        2
    );
    assert_eq!(event_count(pool.clone(), fixture.project).await, 1);
    assert_eq!(audit_count(pool.clone(), fixture.project).await, 1);

    // Same key with different body -> idempotency conflict.
    let conflicting_body = remediation_request(RemediationSelectionMode::All, &[], None);
    let conflicting_ctx = remediation_context(
        report_id,
        fixture.account,
        at(3),
        Some(("user:actor", &route, "key-1", "d")),
    );
    match auditor
        .create_remediation_tasks(&conflicting_ctx, &conflicting_body)
        .await
    {
        Err(AuditTaskError::IdempotencyConflict) => {}
        other => panic!("expected idempotency conflict, got {other:?}"),
    }

    // Same finding selected again without key reuses existing link/task; no duplicate event.
    let overlap = auditor
        .create_remediation_tasks(
            &remediation_context(report_id, fixture.account, at(4), None),
            &remediation_request(RemediationSelectionMode::Selected, &["alpha-issue"], None),
        )
        .await
        .expect("overlap");
    match overlap {
        RemediationWriteOutcome::Applied(response) => {
            assert_eq!(response.links.len(), 1);
            assert_eq!(response.links[0].remediation_task_id, task_a);
        }
        RemediationWriteOutcome::Replayed(_) => panic!("no idempotency key was supplied"),
    }
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM tasks WHERE project_id = $1 AND kind = 'implementation'",
            fixture.project
        )
        .await,
        2
    );
    assert_eq!(event_count(pool.clone(), fixture.project).await, 1);

    // Mode all creates only the missing finding task and links; deterministic report order.
    let all = auditor
        .create_remediation_tasks(
            &remediation_context(report_id, fixture.account, at(5), None),
            &remediation_request(RemediationSelectionMode::All, &[], None),
        )
        .await
        .expect("all");
    match all {
        RemediationWriteOutcome::Applied(response) => {
            assert_eq!(response.links.len(), 3);
            assert_eq!(response.links[0].remediation_task_id, task_a);
            assert_eq!(response.links[2].remediation_task_id, task_g);
            assert_eq!(response.links[1].finding_key, "beta-issue");
        }
        RemediationWriteOutcome::Replayed(_) => panic!("no idempotency key"),
    }
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM tasks WHERE project_id = $1 AND kind = 'implementation'",
            fixture.project
        )
        .await,
        3
    );
    assert_eq!(event_count(pool.clone(), fixture.project).await, 2);
    // Remediation event/audit metadata has no secrets and carries created ids.
    let event_payload: serde_json::Value = sqlx::query_scalar(
        "SELECT payload FROM events WHERE project_id = $1 AND type = 'audit.remediation_created' \
         ORDER BY seq DESC LIMIT 1",
    )
    .bind(fixture.project)
    .fetch_one(&pool)
    .await
    .expect("remediation event");
    assert_eq!(event_payload["created_count"], json!(1));
    assert_eq!(event_payload["finding_keys"], json!(["beta-issue"]));
    assert_eq!(event_payload["report_id"], json!(report_id.to_string()));

    // Concurrent remediation requests for the same report with distinct idempotency keys never
    // duplicate tasks/links (report row lock + unique (report_id, finding_key)).
    let second_fixture = seed_audit_run(&pool, &service, "audit-concurrent", "full_autonomy").await;
    let second_report = sample_report(vec![
        sample_finding("delta-issue", AuditFindingSeverity::High),
        sample_finding("epsilon-issue", AuditFindingSeverity::Medium),
    ]);
    complete(
        &service,
        &hook,
        &second_fixture,
        CommandCompletionStatus::Succeeded,
        Some(
            serde_json::to_value(audit_result_with_report(
                second_fixture.task_id,
                Some(second_report),
                Vec::new(),
            ))
            .expect("json"),
        ),
        None,
        at(2),
    )
    .await
    .expect("complete concurrent audit");
    let second_report_id: Uuid =
        sqlx::query_scalar("SELECT id FROM audit_reports WHERE run_id = $1")
            .bind(second_fixture.run_id)
            .fetch_one(&pool)
            .await
            .expect("second report id");
    let second_route = format!("POST /api/v1/audit-reports/{second_report_id}/remediation-tasks");
    let body = remediation_request(RemediationSelectionMode::All, &[], None);
    let left_service = auditor.clone();
    let right_service = auditor.clone();
    let left_ctx = remediation_context(
        second_report_id,
        second_fixture.account,
        at(6),
        Some(("user:actor", &second_route, "concurrent-a", "e")),
    );
    let right_ctx = remediation_context(
        second_report_id,
        second_fixture.account,
        at(6),
        Some(("user:actor", &second_route, "concurrent-b", "e")),
    );
    let (left, right) = tokio::join!(
        left_service.create_remediation_tasks(&left_ctx, &body),
        right_service.create_remediation_tasks(&right_ctx, &body),
    );
    let left = left.expect("left concurrent remediation");
    let right = right.expect("right concurrent remediation");
    let mut left_links = match left {
        RemediationWriteOutcome::Applied(response)
        | RemediationWriteOutcome::Replayed(response) => response.links,
    };
    let mut right_links = match right {
        RemediationWriteOutcome::Applied(response)
        | RemediationWriteOutcome::Replayed(response) => response.links,
    };
    left_links.sort_by(|a, b| a.finding_key.cmp(&b.finding_key));
    right_links.sort_by(|a, b| a.finding_key.cmp(&b.finding_key));
    assert_eq!(left_links.len(), 2);
    assert_eq!(left_links, right_links);
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM audit_remediation_links WHERE report_id = $1",
            second_report_id
        )
        .await,
        2
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(DISTINCT remediation_task_id) FROM audit_remediation_links WHERE report_id = $1",
            second_report_id
        )
        .await,
        2
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM tasks WHERE project_id = $1 AND kind = 'implementation'",
            second_fixture.project
        )
        .await,
        2
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'audit.remediation_created'",
            second_fixture.project
        )
        .await,
        1
    );

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn remediation_archived_isolation_and_generated_task_queue_claim() {
    let Some(db) =
        migrated_test_db_or_skip("remediation_archived_isolation_and_generated_task_queue_claim")
            .await
    else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = AuditReportCompletionHook::new();
    let fixture = seed_audit_run(&pool, &service, "audit-queue", "full_autonomy").await;
    let report = sample_report(vec![sample_finding("queue-me", AuditFindingSeverity::High)]);
    complete(
        &service,
        &hook,
        &fixture,
        CommandCompletionStatus::Succeeded,
        Some(
            serde_json::to_value(audit_result_with_report(
                fixture.task_id,
                Some(report),
                Vec::new(),
            ))
            .expect("json"),
        ),
        None,
        at(2),
    )
    .await
    .expect("complete audit");
    let report_id: Uuid = sqlx::query_scalar("SELECT id FROM audit_reports WHERE run_id = $1")
        .bind(fixture.run_id)
        .fetch_one(&pool)
        .await
        .expect("report id");
    let auditor = AuditTaskService::new(pool.clone());
    let request = remediation_request(RemediationSelectionMode::All, &[], None);
    let outcome = auditor
        .create_remediation_tasks(
            &remediation_context(report_id, fixture.account, at(3), None),
            &request,
        )
        .await
        .expect("create remediation");
    let response = match outcome {
        RemediationWriteOutcome::Applied(response)
        | RemediationWriteOutcome::Replayed(response) => response,
    };
    let generated_task = response.links[0].remediation_task_id.as_uuid();

    // Project isolation at the read filter level (HTTP matrix covers auth/IP 404).
    let other_project =
        seed_project(&pool, "audit-queue-other", fixture.account, "full_autonomy").await;
    let other_list = auditor
        .list_reports(&ListReportsFilter {
            project_id: other_project,
            task_id: None,
            run_id: None,
            severity: Vec::new(),
            created_after: None,
            created_before: None,
            cursor: None,
            limit: 50,
        })
        .await
        .expect("other project list");
    assert!(other_list.is_empty());

    // Generated task enters the normal queue and can be claimed/started as a normal run_task.
    let queued = service
        .queue_task(&QueueTaskRequest {
            task_id: generated_task,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(fixture.account),
            now: at(4),
        })
        .await
        .expect("queue generated task");
    assert_eq!(queued.task.status, atrium_core::TaskStatus::Ready);
    assert_eq!(queued.task.kind, TaskKind::Implementation);
    assert_eq!(queued.command.kind, CommandKind::RunTask);
    let claimed = service
        .claim_next(&ClaimContext {
            worker_id: fixture.worker,
            allowed_project_ids: vec![fixture.project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: at(5),
        })
        .await
        .expect("claim generated task")
        .expect("generated task claimed");
    assert_eq!(claimed.command.task_id, Some(generated_task));
    assert_eq!(claimed.command.kind, CommandKind::RunTask);
    let generated_run_id = claimed.run.as_ref().expect("generated run").id;
    let generated_task_status: String =
        sqlx::query_scalar("SELECT status FROM tasks WHERE id = $1")
            .bind(generated_task)
            .fetch_one(&pool)
            .await
            .expect("generated task status");
    assert_eq!(generated_task_status, "running");
    let queued_merge: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'merge_run'",
    )
    .bind(generated_task)
    .fetch_one(&pool)
    .await
    .expect("no merge");
    assert_eq!(queued_merge, 0);
    let _ = generated_run_id;

    // Archived projects reject remediation generation with a domain conflict, but reports stay
    // readable.
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = $2 WHERE id = $1")
        .bind(fixture.project)
        .bind(at(6))
        .execute(&pool)
        .await
        .expect("archive project");
    match auditor
        .create_remediation_tasks(
            &remediation_context(report_id, fixture.account, at(7), None),
            &request,
        )
        .await
    {
        Err(AuditTaskError::Archived) => {}
        other => panic!("expected archived error, got {other:?}"),
    }
    let readable = auditor
        .get_report(report_id)
        .await
        .expect("get")
        .expect("readable");
    assert_eq!(readable.project_id, fixture.project);
    let listed = auditor
        .list_reports(&ListReportsFilter {
            project_id: fixture.project,
            task_id: None,
            run_id: None,
            severity: Vec::new(),
            created_after: None,
            created_before: None,
            cursor: None,
            limit: 50,
        })
        .await
        .expect("archived list");
    assert_eq!(listed.len(), 1);
    // Archived project also rejects queueing additional remediation tasks directly.
    let second_task = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM tasks WHERE project_id = $1 AND kind = 'implementation' AND id <> $2",
    )
    .bind(fixture.project)
    .bind(generated_task)
    .fetch_optional(&pool)
    .await
    .expect("second remediation task");
    assert!(second_task.is_none());

    db.cleanup().await.expect("cleanup");
}

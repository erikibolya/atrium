//! P3-06 worker audit executor integration tests: real git temp repos + deterministic fake
//! `OpenCode` runtime covering structured report parsing/redaction/caps, read-only guarantees
//! (no commits/verify/review/merge/branch left behind), mutation rejection, malformed/empty report
//! classification, infrastructure failure classification and prompt contract rendering.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::field_reassign_with_default,
    clippy::assert_is_empty
)]

#[path = "p2_06_worker_support/mod.rs"]
mod support;

use std::sync::Arc;
use std::time::Duration;

use atrium_contracts::audit_tasks::MAX_AUDIT_REPORT_INPUT_BYTES;
use atrium_contracts::domain::{
    FailureReason as WireFailureReason, ProtocolFailureClass, TaskKind,
};
use atrium_contracts::worker::{
    CommandPayload, CommandResultPayload, CommandResultStatus, RunTaskResult, WorkerRunEvent,
    WorkerRunEventType,
};
use atrium_worker::exec::CommandRunner;
use atrium_worker::executor::AtriumExecutor;
use atrium_worker::opencode::{
    FakeRuntime, FakeScript, OpenCodeError, OpenCodeResult, OpenCodeRuntime,
};
use atrium_worker::runtime::{Cancellation, CommandExecutionResult};
use atrium_worker::worktree::task_branch_name;
use serde_json::{Value, json};

use support::*;

const FAKE_PAT_SECRET: &str = "atr_pat_TEST_p306_worker_secret_0123456789abcdef";
const FAKE_AGT_SECRET: &str = "atr_agt_TEST_p306_agent_secret_0123456789abcdef";
const FAKE_PASSWORD: &str = "hunter2-secret";

fn audit_payload() -> atrium_contracts::worker::RunTaskPayload {
    run_task_payload_with(
        None,
        TaskKind::Audit,
        "Audit repository",
        &reviewer_template_text(),
    )
}

fn expect_run_result(execution: &CommandExecutionResult) -> &RunTaskResult {
    assert!(
        execution.result.is_some(),
        "expected result payload; error={:?}",
        execution.error
    );
    if let Some(result) = execution.result.as_ref() {
        let issues = result.validation_issues();
        assert!(issues.is_empty(), "result failed validation: {issues:?}");
    }
    match execution.result.as_ref() {
        Some(CommandResultPayload::RunTask(result)) => result,
        other => panic!("expected run_task result, got {other:?}"),
    }
}

fn phases(events: &[WorkerRunEvent]) -> Vec<String> {
    events
        .iter()
        .filter(|event| event.event_type == WorkerRunEventType::RunPhaseChanged)
        .filter_map(|event| event.payload.get("phase").and_then(Value::as_str))
        .map(ToOwned::to_owned)
        .collect()
}

fn has_signal(events: &[WorkerRunEvent], signal: &str) -> bool {
    events.iter().any(|event| {
        event.event_type == WorkerRunEventType::RunLog
            && event.payload.get("signal").and_then(Value::as_str) == Some(signal)
    })
}

#[allow(clippy::needless_pass_by_value)]
fn strict_report_json(summary: &str, findings: Value) -> String {
    json!({
        "schema_version": 1,
        "summary": summary,
        "scope": {
            "description": "Repository read-only audit",
            "paths": ["src/", "crates/"]
        },
        "findings": findings
    })
    .to_string()
}

fn sample_findings() -> Value {
    json!([
        {
            "finding_key": "missing-auth-check",
            "severity": "high",
            "title": "Missing authorization check",
            "description": "Handler skips project membership checks.",
            "evidence_refs": ["src/auth.rs:10", "artifact:sha256:abc"],
            "recommended_remediation": "Verify project membership before reading."
        }
    ])
}

async fn run_audit(
    _env: &TestEnv,
    runtime: Arc<dyn OpenCodeRuntime>,
    services: &Arc<atrium_worker::runtime::WorkerServices>,
) -> (CommandExecutionResult, Vec<WorkerRunEvent>) {
    let payload = audit_payload();
    let (context, mut receiver) = context_for(
        services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await
}

#[tokio::test]
async fn audit_run_returns_redacted_structured_report_and_leaves_repo_unchanged() {
    let env = TestEnv::new("p306-audit-success");
    let repo = env.init_repo(PROJECT_ID);
    let base = env.head_of(&repo, "dev");
    let base_before = env.fixture_git_ok(&repo, &["status", "--porcelain"]);
    let task_branch = task_branch_name(TASK_ID).expect("task branch");

    let raw_summary = format!("Audit found {FAKE_PAT_SECRET} and password={FAKE_PASSWORD}.");
    let mut findings = sample_findings();
    findings[0]["description"] = json!(format!("Leaks {FAKE_AGT_SECRET} in logs."));
    findings[0]["recommended_remediation"] = json!("Rotate the leaked credential.");
    findings[0]["evidence_refs"] = json!(["src/auth.rs:10", "docs/audit.md"]);
    let report_json = strict_report_json(&raw_summary, findings);
    let mut script = FakeScript::success(report_json).with_usage(120, 45, 12_500);
    script.model = Some("anthropic/claude-audit".to_owned());
    script.duration_ms = Some(250);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![script]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(audit_payload()),
        Cancellation::new(),
    );
    let (execution, events) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;

    assert_eq!(execution.status, CommandResultStatus::Succeeded);
    assert!(execution.error.is_none());
    assert_eq!(
        execution
            .usage
            .map(|u| (u.input_tokens, u.output_tokens, u.cost_micros)),
        Some((120, 45, 12_500))
    );
    let result = expect_run_result(&execution);
    assert_eq!(result.base_commit.as_deref(), Some(base.as_str()));
    assert_eq!(result.head_commit.as_deref(), Some(base.as_str()));
    assert_eq!(
        result.branch_name.as_deref(),
        Some(format!("atrium/task-{TASK_ID}").as_str())
    );
    assert!(result.commits.is_empty());
    assert!(result.changed_files.is_empty());
    assert!(result.verify.is_none());
    assert!(result.reviewer.is_none());
    assert!(result.failure.is_none());
    assert!(!result.dirty_tree);
    assert!(result.artifacts.is_empty());
    let agent = result.agent.as_ref().expect("agent stats");
    assert_eq!(agent.session_id.as_deref(), Some("fake-ses-1"));
    assert_eq!(agent.model.as_deref(), Some("anthropic/claude-audit"));
    assert_eq!(agent.duration_ms, Some(250));

    // Structured report returned, validated, redacted and bounded.
    let report = result.audit_report.as_ref().expect("audit report");
    assert_eq!(report.schema_version, 1);
    assert_eq!(report.findings.len(), 1);
    assert_eq!(report.findings[0].finding_key, "missing-auth-check");
    assert_eq!(
        report.findings[0].severity,
        atrium_contracts::audit_tasks::AuditFindingSeverity::High
    );
    assert_eq!(report.scope.paths, vec!["src/", "crates/"]);
    let serialized_result = execution_json(&execution);
    for secret in [
        FAKE_PAT_SECRET,
        FAKE_AGT_SECRET,
        FAKE_PASSWORD,
        LEASE_TOKEN,
        WORKER_TOKEN,
    ] {
        assert!(
            !serialized_result.contains(secret),
            "secret leaked: {secret}"
        );
    }
    assert!(serialized_result.contains("[REDACTED]"));
    assert!(
        result
            .summary
            .as_deref()
            .is_some_and(|summary| summary.contains("[REDACTED]"))
    );
    for event in &events {
        let text = serde_json::to_string(event).expect("event json");
        for secret in [FAKE_PAT_SECRET, FAKE_AGT_SECRET, FAKE_PASSWORD, LEASE_TOKEN] {
            assert!(!text.contains(secret), "secret leaked in event: {secret}");
        }
    }

    // Exactly one agent session with the server prompt + deterministic audit contract.
    let recorded = fake.recorded();
    assert_eq!(recorded.sessions.len(), 1);
    assert_eq!(recorded.sessions[0].title, format!("run:{RUN_ID}:agent"));
    assert_eq!(recorded.prompts.len(), 1);
    let prompt = &recorded.prompts[0];
    assert!(prompt.contains("Work on the task inside the prepared worktree."));
    assert!(prompt.contains("=== AUDIT REPORT CONTRACT ==="));
    assert!(prompt.contains("\"schema_version\":1"));
    assert!(prompt.contains("read-only audit"));
    assert!(prompt.contains("Do not edit or create repository files"));
    assert!(recorded.aborts.is_empty());
    assert!(recorded.stopped);

    // No commit/verify/reviewer phases, only audit path.
    let phase_list = phases(&events);
    for expected in ["worktree_prepare", "agent", "cleanup", "completed"] {
        assert!(
            phase_list.iter().any(|phase| phase == expected),
            "missing phase {expected}: {phase_list:?}"
        );
    }
    for forbidden in ["commit", "verify", "reviewer", "merge"] {
        assert!(
            !phase_list.iter().any(|phase| phase == forbidden),
            "audit ran forbidden phase {forbidden}"
        );
    }
    assert!(!has_signal(&events, "commit"));
    assert!(!has_signal(&events, "verify.finished"));

    // Worktree cleaned, no task branch created/left, base repo/dev untouched.
    assert!(!env.worktree_path().exists());
    assert!(!env.branch_exists(&repo, &task_branch));
    assert_eq!(env.head_of(&repo, "dev"), base);
    assert_eq!(
        env.fixture_git_ok(&repo, &["status", "--porcelain"]),
        base_before
    );
    assert!(!env.worktree_list(&repo).contains("task-"));
}

#[tokio::test]
async fn audit_worktree_mutation_is_rejected_task_attributably() {
    let env = TestEnv::new("p306-audit-modified");
    let repo = env.init_repo(PROJECT_ID);
    let base = env.head_of(&repo, "dev");
    let task_branch = task_branch_name(TASK_ID).expect("task branch");
    let script = FakeScript::success(strict_report_json("Clean summary", json!([])))
        .with_file_edit("src/lib.rs", "modified\n");
    let fake = Arc::new(FakeRuntime::with_scripts(vec![script]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();
    let (execution, events) = run_audit(&env, runtime, &services).await;

    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("error");
    assert_eq!(error.code, "audit_worktree_modified");
    assert_eq!(error.classification, ProtocolFailureClass::Task);
    assert!(!error.retryable);
    let result = expect_run_result(&execution);
    assert!(result.audit_report.is_none());
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::VerifyDirtyTree);
    assert_eq!(failure.classification, ProtocolFailureClass::Task);
    assert!(result.dirty_tree);
    assert!(has_signal(&events, "failure"));
    // Dirty worktree preserved untouched; base branch unchanged; no commit.
    assert!(env.worktree_path().exists());
    assert!(env.worktree_path().join("src/lib.rs").exists());
    assert_eq!(env.head_of(&repo, "dev"), base);
    assert!(!env.branch_exists(&repo, &task_branch) || env.head_of(&repo, &task_branch) == base);
}

#[tokio::test]
async fn audit_malformed_empty_invalid_and_oversized_reports_fail_without_fake_success() {
    let long_summary = "x".repeat(MAX_AUDIT_REPORT_INPUT_BYTES + 1_024);
    let cases: Vec<(&str, FakeScript)> = vec![
        ("empty", FakeScript::success("")),
        ("whitespace", FakeScript::success("   \n ")),
        (
            "not-json",
            FakeScript::success("Audit report: no issues found."),
        ),
        (
            "markdown-fenced",
            FakeScript::success(format!(
                "```json\n{}\n```",
                strict_report_json("Clean summary", json!([]))
            )),
        ),
        (
            "unknown-field",
            FakeScript::success(
                json!({
                    "schema_version": 1,
                    "summary": "Clean summary",
                    "scope": {"description": "desc", "paths": []},
                    "findings": [],
                    "extra": true
                })
                .to_string(),
            ),
        ),
        (
            "bad-severity",
            FakeScript::success(
                json!({
                    "schema_version": 1,
                    "summary": "Bad severity",
                    "scope": {"description": "desc", "paths": []},
                    "findings": [{
                        "finding_key": "key",
                        "severity": "blocker",
                        "description": "desc",
                        "evidence_refs": [],
                        "recommended_remediation": "fix"
                    }]
                })
                .to_string(),
            ),
        ),
        (
            "empty-summary",
            FakeScript::success(strict_report_json("   ", json!([]))),
        ),
        (
            "duplicate-keys",
            FakeScript::success(strict_report_json(
                "Dup",
                json!([
                    {"finding_key":"dup-key","severity":"low","description":"a","evidence_refs":[],"recommended_remediation":"fix"},
                    {"finding_key":"dup-key","severity":"high","description":"b","evidence_refs":[],"recommended_remediation":"fix"}
                ]),
            )),
        ),
        (
            "absolute-path",
            FakeScript::success(strict_report_json(
                "Path",
                json!([{
                    "finding_key":"abs-path",
                    "severity":"high",
                    "description":"desc",
                    "evidence_refs":["/etc/passwd"],
                    "recommended_remediation":"fix"
                }]),
            )),
        ),
        (
            "oversized",
            FakeScript::success(format!(
                "{{\"schema_version\":1,\"summary\":\"{long_summary}\"}}"
            )),
        ),
    ];
    for (index, (label, script)) in cases.into_iter().enumerate() {
        let env = TestEnv::new(&format!("p306-bad{index}"));
        let repo = env.init_repo(PROJECT_ID);
        let base = env.head_of(&repo, "dev");
        let task_branch = task_branch_name(TASK_ID).expect("task branch");
        let fake = Arc::new(FakeRuntime::with_scripts(vec![script]));
        let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
        let services = env.services();
        let (execution, events) = run_audit(&env, runtime, &services).await;
        assert_eq!(
            execution.status,
            CommandResultStatus::Failed,
            "case {label} unexpectedly succeeded"
        );
        let error = execution.error.as_ref().expect("error");
        assert_eq!(error.code, "audit_report_invalid", "case {label}");
        // Configuration failures map to `infrastructure` on the two-value worker wire
        // classification; the typed reason carries the core configuration class for the server.
        assert_eq!(
            error.classification,
            ProtocolFailureClass::Infrastructure,
            "case {label}"
        );
        assert!(!error.retryable, "case {label}");
        let serialized = execution_json(&execution);
        assert!(
            !serialized.contains(&long_summary),
            "case {label} echoed raw output"
        );
        let result = expect_run_result(&execution);
        assert!(result.audit_report.is_none(), "case {label}");
        let failure = result.failure.as_ref().expect("failure");
        assert_eq!(
            failure.reason,
            WireFailureReason::AuditReportInvalid,
            "case {label}"
        );
        assert_eq!(
            failure.classification,
            ProtocolFailureClass::Infrastructure,
            "case {label}"
        );
        assert!(
            result
                .summary
                .as_deref()
                .is_some_and(|s| s.contains("failed")),
            "case {label}"
        );
        assert!(has_signal(&events, "failure"), "case {label}");
        assert!(
            phases(&events).iter().any(|phase| phase == "failed"),
            "case {label}"
        );
        assert!(
            !phases(&events).iter().any(|phase| phase == "commit"),
            "case {label}"
        );
        // Clean worktree was cleaned; no audit branch left; dev head unchanged.
        assert!(!env.worktree_path().exists(), "case {label}");
        assert!(!env.branch_exists(&repo, &task_branch), "case {label}");
        assert_eq!(env.head_of(&repo, "dev"), base, "case {label}");
    }
}

#[tokio::test]
async fn audit_opencode_offline_and_timeout_are_infrastructure_failures() {
    // Offline runtime factory failure.
    let env = TestEnv::new("p306-audit-offline");
    let repo = env.init_repo(PROJECT_ID);
    let base = env.head_of(&repo, "dev");
    let task_branch = task_branch_name(TASK_ID).expect("task branch");
    let executor = AtriumExecutor::new(Arc::new(
        |_config: &atrium_worker::opencode::OpenCodeConfig,
         _runner: &CommandRunner|
         -> OpenCodeResult<Arc<dyn OpenCodeRuntime>> {
            Err(OpenCodeError::offline(
                "connect",
                format!("OpenCode unavailable token={FAKE_PAT_SECRET} password={FAKE_PASSWORD}"),
            ))
        },
    ));
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(audit_payload()),
        Cancellation::new(),
    );
    let (execution, events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("error");
    assert_eq!(error.code, "opencode_offline");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert!(error.retryable);
    let serialized = execution_json(&execution);
    assert!(!serialized.contains(FAKE_PAT_SECRET));
    assert!(!serialized.contains(FAKE_PASSWORD));
    let result = expect_run_result(&execution);
    assert!(result.audit_report.is_none());
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::OpencodeOffline);
    assert_eq!(failure.classification, ProtocolFailureClass::Infrastructure);
    assert!(result.verify.is_none());
    assert!(!env.worktree_path().exists());
    assert!(!env.branch_exists(&repo, &task_branch));
    assert_eq!(env.head_of(&repo, "dev"), base);
    assert!(has_signal(&events, "failure"));

    // Timeout during the agent stream.
    let env2 = TestEnv::new("p306-audit-timeout");
    let repo2 = env2.init_repo(PROJECT_ID);
    let base2 = env2.head_of(&repo2, "dev");
    let mut timed_out = FakeScript::default();
    timed_out.stream_error = Some(OpenCodeError::timeout(
        "event stream",
        Duration::from_secs(1),
    ));
    let fake = Arc::new(FakeRuntime::with_scripts(vec![timed_out]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services2 = env2.services();
    let (execution2, _events2) = run_audit(&env2, runtime, &services2).await;
    assert_eq!(execution2.status, CommandResultStatus::Failed);
    let error2 = execution2.error.as_ref().expect("error");
    assert_eq!(error2.code, "opencode_timeout");
    assert_eq!(error2.classification, ProtocolFailureClass::Infrastructure);
    assert!(error2.retryable);
    let result2 = expect_run_result(&execution2);
    assert!(result2.audit_report.is_none());
    assert_eq!(
        result2.failure.as_ref().map(|failure| failure.reason),
        Some(WireFailureReason::Timeout)
    );
    assert!(!env2.worktree_path().exists());
    assert_eq!(env2.head_of(&repo2, "dev"), base2);
}

#[tokio::test]
async fn audit_failed_session_never_returns_clean_report() {
    // No report is produced from a failed session (guard against accidental "clean audit"
    // fallbacks).
    let env = TestEnv::new("p306-audit-failed-session");
    let repo = env.init_repo(PROJECT_ID);
    let base = env.head_of(&repo, "dev");
    let script = FakeScript::failed("agent_failed", "agent crashed before report");
    let fake = Arc::new(FakeRuntime::with_scripts(vec![script]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();
    let (execution, _events) = run_audit(&env, runtime, &services).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let result = expect_run_result(&execution);
    assert!(result.audit_report.is_none());
    assert!(result.failure.is_some());
    assert_eq!(env.head_of(&repo, "dev"), base);
    assert!(!env.worktree_path().exists());
}

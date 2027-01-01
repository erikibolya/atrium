//! P2-06 worker `run_task` executor integration tests: real git temp repositories, deterministic
//! fake `OpenCode` runtime and a local fake HTTP+SSE `OpenCode` server (no external network).

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::field_reassign_with_default,
    clippy::assert_is_empty
)]

#[path = "p2_06_worker_support/mod.rs"]
mod support;

use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use atrium_contracts::domain::{
    FailureReason as WireFailureReason, ProtocolFailureClass, ReviewFindingSeverity, ReviewVerdict,
    TaskKind,
};
use atrium_contracts::worker::{
    CommandPayload, CommandResultPayload, CommandResultStatus, RunTaskResult, WorkerRunEvent,
    WorkerRunEventType,
};
use atrium_core::redaction::REDACTED;
use atrium_core::{FailureClass, FailureReason, RunFailureClassifier};
use atrium_worker::exec::{CancelToken, CommandRunner};
use atrium_worker::executor::AtriumExecutor;
use atrium_worker::opencode::{
    BoxFuture, CreateSessionRequest, EventCallback, FakeOpenCodeServer, FakeRuntime, FakeScript,
    FakeServerConfig, OpenCodeClient, OpenCodeConfig, OpenCodeError, OpenCodeResult,
    OpenCodeRuntime, RuntimeHealth, RuntimeScope, SessionInfo, SessionStats, StreamOptions,
    StreamOutcome, TranscriptSummary,
};
use atrium_worker::runtime::{
    Cancellation, CommandCancelReason, CommandExecutionResult, CommandHandler,
};
use atrium_worker::worktree::{PrepareRequest, task_branch_name};
use serde_json::{Value, json};

use support::*;

type PayloadMutation = Box<dyn Fn(&mut atrium_contracts::worker::RunTaskPayload)>;

fn expect_run_result(execution: &CommandExecutionResult) -> &RunTaskResult {
    assert!(
        execution.result.is_some(),
        "expected a result payload; error={:?}",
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

fn event_payloads(events: &[WorkerRunEvent]) -> Vec<Value> {
    events.iter().map(|event| event.payload.clone()).collect()
}

fn has_signal(events: &[WorkerRunEvent], signal: &str) -> bool {
    events.iter().any(|event| {
        event.event_type == WorkerRunEventType::RunLog
            && event.payload.get("signal").and_then(Value::as_str) == Some(signal)
    })
}

fn phases(events: &[WorkerRunEvent]) -> Vec<String> {
    events
        .iter()
        .filter(|event| event.event_type == WorkerRunEventType::RunPhaseChanged)
        .filter_map(|event| event.payload.get("phase").and_then(Value::as_str))
        .map(ToOwned::to_owned)
        .collect()
}

fn assert_sequence_monotonic(events: &[WorkerRunEvent]) {
    let mut previous = 0u64;
    for event in events {
        assert!(event.worker_seq > previous, "worker_seq must increase");
        assert!(event.payload.is_object());
        previous = event.worker_seq;
    }
}

#[tokio::test]
async fn prepared_review_includes_check_results_and_code_after_oversized_unchanged_context() {
    let env = TestEnv::new("prepared-review-evidence");
    let repo = env.init_repo(PROJECT_ID);
    let context_row = format!(
        "| Unrelated test inventory | {} |\n",
        "řádek ".repeat(9_000)
    );
    env.commit_file(&repo, "docs/TESTING.md", &context_row, "existing inventory");
    let base = env.head_of(&repo, "dev");
    let branch = task_branch_name(TASK_ID).unwrap();
    env.fixture_git_ok(&repo, &["checkout", "-b", &branch]);
    env.commit_file(
        &repo,
        "docs/TESTING.md",
        &format!("| Theme picker | See test results |\n{context_row}"),
        "link checks",
    );
    env.commit_file(
        &repo,
        "docs/tasks/theme.md",
        "Settings: exit 1 before, exit 0 after. 435 passed.\n",
        "record before and after results",
    );
    let sha = env.commit_file(
        &repo,
        "src/menu.ts",
        "export const layer = 'modal';\n",
        "fix menu",
    );
    env.fixture_git_ok(&repo, &["checkout", "dev"]);
    let mut payload = run_task_payload(Some(&verify_ok_command()));
    payload.verify_existing_sha = Some(sha.clone());
    payload.limits = atrium_contracts::worker::RunTaskLimits::default();
    payload.reviewer_model = Some("openai/reviewer".into());
    let (context, mut receiver) = context_for(
        &env.services(),
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let mut review = FakeScript::success(approve_json());
    review.model = Some("openai/reviewer".into());
    let fake = Arc::new(FakeRuntime::new(review));
    let executor = AtriumExecutor::with_runtime(fake.clone());
    let (execution, _) = run_context(executor, context, &mut receiver).await;
    assert_eq!(
        execution.status,
        CommandResultStatus::Succeeded,
        "{:?}",
        execution.error
    );
    let recorded = fake.recorded();
    assert_eq!(recorded.prompts.len(), 1);
    let prompt = &recorded.prompts[0];
    assert!(prompt.contains("verify-ok"));
    assert!(prompt.contains(&sha));
    assert!(prompt.contains(&base));
    assert!(prompt.contains("+Settings: exit 1 before, exit 0 after. 435 passed."));
    assert!(prompt.contains("+export const layer = 'modal';"));
    assert!(!prompt.contains("Unrelated test inventory"));
    assert!(prompt.contains("=== VERDICT CONTRACT ==="));
    assert_eq!(env.head_of(&repo, "dev"), base);
    assert_eq!(env.head_of(&repo, &branch), sha);
}

#[tokio::test]
async fn disk_guard_controls_the_real_verify_environment_and_defers_when_full() {
    for (limit, blocked) in [("20", false), ("0", false), ("20", true)] {
        let env = TestEnv::new("disk");
        let _repo = env.init_repo(PROJECT_ID);
        let wrapper = env.toolchain_dir.join(if cfg!(windows) {
            "sccache.exe"
        } else {
            "sccache"
        });
        fs::copy(&env.git_exe, &wrapper).unwrap();
        let mut settings = vec![
            ("ATRIUM_WORKER_SCCACHE_GIB", limit),
            ("ATRIUM_WORKER_SCCACHE_PORT", "28917"),
        ];
        let missing = env.root.join("missing.json");
        if blocked {
            settings.push(("ATRIUM_WORKER_HOST_SPACE_FILE", missing.to_str().unwrap()));
        }
        let services = env.services_with_extra_env(&settings);
        let command = if cfg!(windows) {
            "echo cache=%SCCACHE_CACHE_SIZE%;incremental=%CARGO_INCREMENTAL%;wrapper=%RUSTC_WRAPPER%;dir=%SCCACHE_DIR%"
        } else {
            "echo \"cache=$SCCACHE_CACHE_SIZE;incremental=$CARGO_INCREMENTAL;wrapper=$RUSTC_WRAPPER;dir=$SCCACHE_DIR\""
        };
        let (context, mut receiver) = context_for(
            &services,
            CommandPayload::RunTask(run_task_payload(Some(command))),
            Cancellation::new(),
        );
        let fake = Arc::new(FakeRuntime::with_scripts(vec![
            FakeScript::success("Implemented")
                .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n"),
            FakeScript::success(approve_json()),
        ]));
        let (execution, _) =
            run_context(AtriumExecutor::with_runtime(fake), context, &mut receiver).await;
        let result = expect_run_result(&execution);
        if blocked {
            let error = execution.error.as_ref().unwrap();
            assert_eq!(error.code, "artifact_io_failed");
            assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
            assert!(result.verify.is_none());
            continue;
        }
        assert_eq!(execution.status, CommandResultStatus::Succeeded);
        let output = &result.verify.as_ref().unwrap().output;
        assert!(output.contains("incremental=0"), "{output}");
        assert_eq!(output.contains("cache=20G"), limit == "20", "{output}");
        assert_eq!(output.contains("atrium-sccache"), limit == "20", "{output}");
        assert_eq!(
            output.contains("sccache;") || output.contains("sccache.exe;"),
            limit == "20",
            "{output}"
        );
        assert_eq!(env.tmp_root.join("atrium-sccache").is_dir(), limit == "20");
    }
}

#[tokio::test]
async fn full_run_task_success_commits_verifies_reviews_and_cleans_worktree() {
    let env = TestEnv::new("success");
    let repo = env.init_repo(PROJECT_ID);
    let initial = env.head_of(&repo, "dev");
    let before_git = host_git_config_snapshot();

    let mut agent_script = FakeScript::success(
        "Implemented the feature.\nTargeted checks: cargo test at_s02_ai_budget -> PASS.",
    )
    .with_usage(120, 45, 12_500)
    .with_text_event("working on src/lib.rs")
    .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    agent_script.model = Some("openai/gpt-6.3-astra#high".to_owned());
    agent_script.duration_ms = Some(450);
    let mut reviewer_script = FakeScript::success(approve_json()).with_usage(30, 9, 750);
    reviewer_script.model = Some("openai/gpt-6.3-astra#max".to_owned());
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let executor = AtriumExecutor::with_runtime(runtime);

    let services = env.services();
    let mut payload = run_task_payload(Some(&verify_ok_command()));
    // Joint checks and approved guidance can exceed the old 16 KiB prompt budget.
    // Both the end of the guidance and the verdict contract must survive evidence insertion.
    let guidance = format!(
        "{}\n[K21] Verify the persisted ledger total on the combined build.",
        "Original invoice and tax context. ".repeat(600)
    );
    payload.reviewer_template.prompt =
        prompt_payload(&format!("{guidance}\n{}", reviewer_template_text()));
    payload.agent_model = Some("openai/gpt-6.3-astra#high".to_owned());
    payload.reviewer_model = Some("openai/gpt-6.3-astra#max".to_owned());
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload.clone()),
        Cancellation::new(),
    );
    let (execution, events) = run_context(executor, context, &mut receiver).await;

    assert_eq!(execution.status, CommandResultStatus::Succeeded);
    assert!(execution.error.is_none());
    assert_eq!(
        execution
            .usage
            .map(|u| (u.input_tokens, u.output_tokens, u.cost_micros)),
        Some((150, 54, 13_250))
    );
    let result = expect_run_result(&execution);
    let task_branch = task_branch_name(TASK_ID).expect("task branch");
    assert_eq!(result.branch_name.as_deref(), Some(task_branch.as_str()));
    assert_eq!(result.base_branch.as_deref(), Some("dev"));
    assert_eq!(result.base_commit.as_deref(), Some(initial.as_str()));
    let head = result.head_commit.clone().expect("head commit");
    assert_ne!(head, initial);
    assert_eq!(result.commits.len(), 1);
    assert!(result.commits[0].subject.starts_with("atrium: task"));
    assert_eq!(result.changed_files, vec!["src/lib.rs".to_owned()]);
    assert!(
        result
            .diff_stat
            .as_deref()
            .is_some_and(|stat| stat.contains("src/lib.rs"))
    );
    assert!(
        result.diff_summary.as_deref().is_some_and(
            |summary| summary.contains("1 commit(s)") && summary.contains("src/lib.rs")
        )
    );
    let verify = result.verify.as_ref().expect("verify evidence");
    assert_eq!(verify.command, "echo verify-ok");
    assert_eq!(verify.exit_code, Some(0));
    assert!(!verify.timed_out);
    assert!(verify.output.contains("verify-ok"));
    assert!(!verify.output_truncated);
    let agent = result.agent.as_ref().expect("agent stats");
    assert_eq!(agent.session_id.as_deref(), Some("fake-ses-1"));
    assert_eq!(agent.model.as_deref(), Some("openai/gpt-6.3-astra#high"));
    assert_eq!(agent.duration_ms, Some(450));
    assert_eq!(
        (
            agent.usage.input_tokens,
            agent.usage.output_tokens,
            agent.usage.cost_micros
        ),
        (120, 45, 12_500)
    );
    let reviewer = result.reviewer.as_ref().expect("reviewer outcome");
    assert_eq!(reviewer.verdict, Some(ReviewVerdict::Approve));
    assert_eq!(reviewer.findings.len(), 1);
    assert_eq!(reviewer.findings[0].severity, ReviewFindingSeverity::Minor);
    assert_eq!(
        reviewer.feedback.as_deref(),
        Some("Approved with a minor note.")
    );
    assert_eq!(reviewer.session_id.as_deref(), Some("fake-ses-2"));
    assert!(reviewer.failure.is_none());
    assert!(result.failure.is_none());
    assert!(!result.dirty_tree);
    assert!(
        result
            .summary
            .as_deref()
            .is_some_and(|s| s.contains("succeeded"))
    );

    // Worktree cleaned; task branch kept for merge_run; dev untouched.
    assert!(!env.worktree_path().exists());
    assert!(env.branch_exists(&repo, &task_branch));
    assert_eq!(env.head_of(&repo, &task_branch), head);
    assert_eq!(env.head_of(&repo, "dev"), initial);

    // Two sessions with the server-rendered agent prompt and reviewer template + evidence.
    let recorded = fake.recorded();
    assert_eq!(recorded.sessions.len(), 2);
    assert_eq!(recorded.sessions[0].title, format!("run:{RUN_ID}:agent"));
    assert_eq!(
        recorded.sessions[0].model.as_deref(),
        Some("openai/gpt-6.3-astra#high")
    );
    assert_eq!(recorded.sessions[1].title, format!("run:{RUN_ID}:reviewer"));
    assert_eq!(
        recorded.sessions[1].model.as_deref(),
        Some("openai/gpt-6.3-astra#max")
    );
    assert_eq!(recorded.prompts.len(), 2);
    assert_eq!(recorded.prompts[0], payload.agent_prompt.text);
    let reviewer_prompt = &recorded.prompts[1];
    assert!(reviewer_prompt.contains(&guidance));
    assert!(reviewer_prompt.contains("Return exactly one JSON object."));
    assert!(reviewer_prompt.contains("read-only reviewer"));
    assert!(reviewer_prompt.contains("=== EVIDENCE ==="));
    assert!(reviewer_prompt.contains("verify-ok"));
    assert!(reviewer_prompt.contains("src/lib.rs"));
    assert!(reviewer_prompt.contains("Agent final summary and reported checks"));
    assert!(reviewer_prompt.contains("Targeted checks: cargo test at_s02_ai_budget -> PASS."));
    assert!(reviewer_prompt.contains("Bounded unified diff (base..head)"));
    assert!(reviewer_prompt.contains("+pub fn answer() -> u32 { 42 }"));
    assert!(
        reviewer_prompt.find("=== EVIDENCE ===") < reviewer_prompt.find("=== VERDICT CONTRACT ==="),
        "evidence must be inserted before the verdict contract"
    );
    assert!(recorded.aborts.is_empty());
    assert!(recorded.stopped);
    let scope = recorded.started_scope.expect("runtime scope");
    assert_eq!(
        scope.working_directory.as_deref(),
        Some(env.worktree_path().as_path())
    );
    assert!(
        scope
            .run_root
            .as_deref()
            .is_some_and(|path| path.starts_with(&env.tmp_root))
    );

    // Streamed events: lifecycle, phases, agent log, commit/diff/verify/reviewer/cleanup signals.
    assert_sequence_monotonic(&events);
    assert!(
        events
            .iter()
            .any(|event| event.event_type == WorkerRunEventType::RunStarted)
    );
    let phase_list = phases(&events);
    for expected in [
        "worktree_prepare",
        "agent",
        "commit",
        "verify",
        "reviewer",
        "cleanup",
        "completed",
    ] {
        assert!(
            phase_list.iter().any(|phase| phase == expected),
            "missing phase {expected}"
        );
    }
    for signal in [
        "worktree.prepared",
        "commit",
        "diff",
        "verify.started",
        "verify.finished",
        "reviewer.started",
        "reviewer.finished",
        "cleanup",
        "run.finished",
    ] {
        assert!(has_signal(&events, signal), "missing event signal {signal}");
    }
    assert!(has_signal(&events, "agent.text"));
    let events_json = serde_json::to_string(&event_payloads(&events)).expect("events json");
    assert!(!events_json.contains(LEASE_TOKEN));
    assert!(!events_json.contains(WORKER_TOKEN));

    assert_eq!(before_git, host_git_config_snapshot());
}

#[tokio::test]
async fn build_capacity_limits_concurrent_verify_stages_and_releases_the_slot() {
    let env = TestEnv::new("build-capacity");
    let _repo = env.init_repo(PROJECT_ID);
    // Let the test release verification explicitly. A fixed sleep can finish
    // before the test thread runs, or Git can consume the whole observation window.
    let command = if cfg!(windows) {
        "for /L %i in (1,1,60) do @if not exist ..\\.verify-release ping -n 2 127.0.0.1 >NUL"
    } else {
        "until test -f ../.verify-release; do sleep 0.05; done"
    };
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        FakeScript::success("Implemented the feature.")
            .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n"),
        FakeScript::success(approve_json()),
    ]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services_with_build_capacity(1);
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(command))),
        Cancellation::new(),
    );
    let limiter = services.build_limiter();
    assert_eq!(limiter.available_slots(), 1);
    let run =
        tokio::spawn(async move { AtriumExecutor::with_runtime(runtime).handle(context).await });
    tokio::time::timeout(Duration::from_secs(60), async {
        while let Some(event) = receiver.recv().await {
            if event.payload["signal"] == "verify.started" {
                return;
            }
        }
        panic!("executor stopped before verification");
    })
    .await
    .expect("verify stage should acquire the single build slot");
    assert!(
        limiter.try_acquire().is_none(),
        "second heavy stage must wait while verify holds the build slot"
    );
    fs::write(
        env.worktree_path()
            .parent()
            .unwrap()
            .join(".verify-release"),
        "",
    )
    .unwrap();
    let execution = tokio::time::timeout(Duration::from_secs(60), run)
        .await
        .expect("run should finish")
        .expect("join");
    assert_eq!(
        execution.status,
        CommandResultStatus::Succeeded,
        "{:?}",
        execution.error
    );
    let mut events = Vec::new();
    while let Ok(event) = receiver.try_recv() {
        events.push(event);
    }
    assert!(has_signal(&events, "verify.finished"));
    assert_eq!(
        limiter.available_slots(),
        1,
        "verify must release the build slot when it finishes"
    );
}

#[tokio::test]
async fn build_slot_wait_is_cancellable() {
    let env = TestEnv::new("build-cancel");
    let _repo = env.init_repo(PROJECT_ID);
    let services = env.services_with_build_capacity(1);
    let held = services
        .build_limiter()
        .try_acquire()
        .expect("hold the only build slot");
    let cancellation = Cancellation::new();
    let (context, _receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        cancellation.clone(),
    );
    let waiting = tokio::spawn(async move { context.acquire_build_slot().await.is_some() });
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(!waiting.is_finished(), "the second stage must wait");
    cancellation.cancel(CommandCancelReason::ServerRequested);
    let acquired = tokio::time::timeout(Duration::from_secs(2), waiting)
        .await
        .expect("cancelled wait should finish promptly")
        .expect("join");
    assert!(!acquired, "cancelled wait must not acquire a slot");
    drop(held);
    assert_eq!(services.build_limiter().available_slots(), 1);
}

#[tokio::test]
async fn verify_failure_is_task_attributable_and_skips_reviewer() {
    let env = TestEnv::new("verify-fail");
    let _repo = env.init_repo(PROJECT_ID);
    let agent_script = FakeScript::success("Implemented the feature.")
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let reviewer_script = FakeScript::success(approve_json());
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_fail_command()))),
        Cancellation::new(),
    );
    let (execution, events) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;

    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("error");
    assert_eq!(error.code, "verify_failed");
    assert_eq!(error.classification, ProtocolFailureClass::Task);
    assert!(!error.retryable);
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("run failure");
    assert_eq!(failure.reason, WireFailureReason::VerifyFailed);
    assert_eq!(failure.classification, ProtocolFailureClass::Task);
    let verify = result.verify.as_ref().expect("verify evidence");
    assert_eq!(verify.exit_code, Some(1));
    assert!(!verify.timed_out);
    assert!(verify.output.contains("verify-bad"));
    assert!(result.reviewer.is_none());
    assert!(result.agent.is_some());
    let recorded = fake.recorded();
    assert_eq!(
        recorded.sessions.len(),
        1,
        "reviewer must be skipped on verify failure"
    );
    assert!(has_signal(&events, "verify.finished"));
    assert!(!has_signal(&events, "reviewer.started"));
    assert!(
        !env.worktree_path().exists(),
        "clean worktree cleaned after verify failure"
    );
}

#[tokio::test]
async fn verify_failure_preserves_stderr_diagnostic() {
    let env = TestEnv::new("verify-stderr");
    let _repo = env.init_repo(PROJECT_ID);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        FakeScript::success("Implemented the feature.")
            .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n"),
        FakeScript::success(approve_json()),
    ]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();
    let command = if cfg!(windows) {
        "echo verify-stderr-traceback 1>&2 & exit /b 1"
    } else {
        "echo verify-stderr-traceback >&2; exit 1"
    };
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(command))),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    assert_eq!(
        execution.error.as_ref().expect("error").code,
        "verify_failed"
    );
    let result = expect_run_result(&execution);
    let verify = result.verify.as_ref().expect("verify evidence");
    assert!(
        verify.output.contains("verify-stderr-traceback"),
        "stderr diagnostic must not be dropped: {:?}",
        verify.output
    );
    assert!(!verify.output_truncated);
    assert!(result.reviewer.is_none());
}

#[tokio::test]
async fn verify_unavailable_exit_75_and_marker_are_infrastructure() {
    let cases = [
        (
            "verify-exit-75",
            if cfg!(windows) {
                "exit /b 75".to_owned()
            } else {
                "exit 75".to_owned()
            },
        ),
        (
            "verify-marker",
            if cfg!(windows) {
                "echo ATRIUM_VERIFY_UNAVAILABLE: verifier socket missing & exit /b 1".to_owned()
            } else {
                "echo 'ATRIUM_VERIFY_UNAVAILABLE: verifier socket missing'; exit 1".to_owned()
            },
        ),
    ];
    for (name, command) in cases {
        let env = TestEnv::new(name);
        let _repo = env.init_repo(PROJECT_ID);
        let fake = Arc::new(FakeRuntime::with_scripts(vec![
            FakeScript::success("Implemented the feature.")
                .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n"),
            FakeScript::success(approve_json()),
        ]));
        let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
        let services = env.services();
        let (context, mut receiver) = context_for(
            &services,
            CommandPayload::RunTask(run_task_payload(Some(&command))),
            Cancellation::new(),
        );
        let (execution, events) = run_context(
            AtriumExecutor::with_runtime(runtime),
            context,
            &mut receiver,
        )
        .await;
        assert_eq!(execution.status, CommandResultStatus::Failed, "{name}");
        let error = execution.error.as_ref().expect("error");
        assert_eq!(error.code, "verification_unavailable", "{name}");
        assert_eq!(
            error.classification,
            ProtocolFailureClass::Infrastructure,
            "{name}"
        );
        assert!(error.retryable, "{name}");
        let result = expect_run_result(&execution);
        let failure = result.failure.as_ref().expect("failure");
        assert_eq!(
            failure.reason,
            WireFailureReason::VerificationUnavailable,
            "{name}"
        );
        assert_eq!(
            failure.classification,
            ProtocolFailureClass::Infrastructure,
            "{name}"
        );
        let verify = result.verify.as_ref().expect("verify");
        assert_ne!(verify.exit_code, Some(0), "{name}");
        assert!(result.reviewer.is_none(), "{name}");
        assert_eq!(fake.recorded().sessions.len(), 1, "{name}");
        assert!(!has_signal(&events, "reviewer.started"), "{name}");
    }
}

#[tokio::test]
async fn verify_failure_with_msb_lock_marker_is_proposed_infrastructure() {
    let env = TestEnv::new("verify-lock-marker");
    let _repo = env.init_repo(PROJECT_ID);
    let command = if cfg!(windows) {
        "echo error MSB3026: could not copy file & exit /b 1"
    } else {
        "echo error MSB3026: could not copy file; exit 1"
    };
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        FakeScript::success("agent finished"),
        FakeScript::success(approve_json()),
    ]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(command))),
        Cancellation::new(),
    );
    let (execution, events) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("error");
    assert_eq!(error.code, "verify_failed");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::VerifyFailed);
    assert_eq!(failure.classification, ProtocolFailureClass::Infrastructure);
    let verify = result.verify.as_ref().expect("verify");
    assert!(verify.output.contains("MSB3026"));
    let core_reason: FailureReason = failure.reason.into();
    assert_eq!(
        RunFailureClassifier::classify(core_reason, Some(&verify.output)),
        FailureClass::Infrastructure
    );
    assert_eq!(fake.recorded().sessions.len(), 1);
    assert!(!has_signal(&events, "reviewer.started"));
}

#[tokio::test]
async fn verify_missing_executable_is_configuration_not_task_attributable() {
    let env = TestEnv::new("verify-missing-exe");
    let _repo = env.init_repo(PROJECT_ID);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        FakeScript::success("agent finished")
            .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n"),
        FakeScript::success(approve_json()),
    ]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();
    let command = if cfg!(windows) {
        "echo cargo: command not found & exit /b 1"
    } else {
        "echo 'sh: 1: cargo: not found'; exit 127"
    };
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(command))),
        Cancellation::new(),
    );
    let (execution, events) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("error");
    assert_eq!(error.code, "verify_command_unavailable");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert!(!error.retryable);
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::ConfigurationFailed);
    assert_eq!(failure.classification, ProtocolFailureClass::Infrastructure);
    assert!(result.verify.is_some());
    assert!(result.reviewer.is_none());
    assert_eq!(fake.recorded().sessions.len(), 1);
    assert!(!has_signal(&events, "reviewer.started"));
    assert!(has_signal(&events, "verify.finished"));
}

#[tokio::test]
async fn missing_verify_command_is_configuration_failure_without_running_agent() {
    let env = TestEnv::new("missing-verify");
    let repo = env.init_repo(PROJECT_ID);
    let fake = Arc::new(FakeRuntime::new(
        FakeScript::success("should not run").with_file_edit("src/lib.rs", "nope\n"),
    ));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(None)),
        Cancellation::new(),
    );
    let (execution, events) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;

    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("error");
    assert_eq!(error.code, "verify_command_missing");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert!(!error.retryable);
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::ConfigurationFailed);
    assert_eq!(failure.classification, ProtocolFailureClass::Infrastructure);
    assert!(result.verify.is_none());
    assert!(result.agent.is_none());
    assert!(result.reviewer.is_none());
    // Core classification is Configuration (blocks for attention; not infra retry).
    let core_reason: FailureReason = failure.reason.into();
    assert_eq!(
        RunFailureClassifier::classify(core_reason, None),
        FailureClass::Configuration
    );
    let recorded = fake.recorded();
    assert!(recorded.sessions.is_empty());
    assert!(recorded.started_scope.is_none());
    assert!(!env.worktree_path().exists());
    let task_branch = task_branch_name(TASK_ID).expect("branch");
    assert!(!env.branch_exists(&repo, &task_branch));
    assert!(has_signal(&events, "failure"));
}

#[tokio::test]
async fn commit_failure_is_task_attributable_dirty_tree_and_preserves_worktree() {
    let env = TestEnv::new("commit-fail");
    let repo = env.init_repo(PROJECT_ID);
    fs::write(repo.join(".gitattributes"), "data.bin filter=fail\n").expect("gitattributes");
    // A failing clean filter makes `git add -A` fail when the agent modifies data.bin.
    env.fixture_git_ok(
        &repo,
        &[
            "config",
            "filter.fail.clean",
            "git rev-parse --verify refs/heads/definitely-missing",
        ],
    );
    env.fixture_git_ok(&repo, &["config", "filter.fail.required", "true"]);
    env.fixture_git_ok(&repo, &["add", ".gitattributes"]);
    env.fixture_git_ok(&repo, &["commit", "-m", "add filter attributes"]);
    let base = env.head_of(&repo, "dev");

    let agent_script =
        FakeScript::success("Changed data.bin").with_file_edit("data.bin", "agent bytes\n");
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        FakeScript::success(approve_json()),
    ]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        Cancellation::new(),
    );
    let (execution, events) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;

    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("error");
    assert_eq!(error.code, "dirty_worktree");
    assert_eq!(error.classification, ProtocolFailureClass::Task);
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::VerifyDirtyTree);
    assert_eq!(failure.classification, ProtocolFailureClass::Task);
    assert!(result.dirty_tree);
    assert!(
        result.verify.is_none(),
        "verify must not run after commit failure"
    );
    assert!(result.reviewer.is_none());
    assert_eq!(fake.recorded().sessions.len(), 1);
    let task_branch = task_branch_name(TASK_ID).expect("branch");
    assert_eq!(env.head_of(&repo, &task_branch), base);
    // Dirty worktree is preserved for the builder.
    let worktree = env.worktree_path();
    assert!(worktree.exists());
    assert!(worktree.join("data.bin").exists());
    assert_eq!(
        fs::read_to_string(worktree.join("data.bin")).expect("read dirty file"),
        "agent bytes\n"
    );
    assert!(!env.status_porcelain(&worktree).is_empty());
    assert!(has_signal(&events, "failure"));
}

#[tokio::test]
async fn verify_dirty_tree_is_task_attributable_and_preserves_worktree() {
    let env = TestEnv::new("verify-dirty");
    let repo = env.init_repo(PROJECT_ID);
    let base = env.head_of(&repo, "dev");
    let agent_script = FakeScript::success("Implemented the feature.")
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        FakeScript::success(approve_json()),
    ]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_dirty_command()))),
        Cancellation::new(),
    );
    let (execution, events) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;

    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("error");
    assert_eq!(error.code, "verify_dirty_tree");
    assert_eq!(error.classification, ProtocolFailureClass::Task);
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::VerifyDirtyTree);
    assert_eq!(failure.classification, ProtocolFailureClass::Task);
    assert!(result.dirty_tree);
    assert_eq!(result.verify.as_ref().and_then(|v| v.exit_code), Some(0));
    assert!(result.reviewer.is_none());
    assert_eq!(fake.recorded().sessions.len(), 1);
    let head = result.head_commit.clone().expect("head");
    assert_ne!(head, base);
    let task_branch = task_branch_name(TASK_ID).expect("branch");
    assert_eq!(env.head_of(&repo, &task_branch), head);
    let worktree = env.worktree_path();
    assert!(worktree.exists(), "dirty worktree must be preserved");
    assert!(worktree.join("build-artifact.txt").exists());
    assert!(!env.status_porcelain(&worktree).is_empty());
    assert!(has_signal(&events, "failure"));
}

#[tokio::test]
async fn verify_dirty_preserves_worktree_but_strips_preserved_build_target() {
    let env = TestEnv::new("verify-dirty-target");
    let _repo = env.init_repo(PROJECT_ID);
    let command = if cfg!(windows) {
        "mkdir target & echo x>target\\out.bin & echo dirty>build-artifact.txt".to_owned()
    } else {
        "mkdir -p target && echo x > target/out.bin && echo dirty > build-artifact.txt".to_owned()
    };
    let agent_script = FakeScript::success("Implemented the feature.")
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        FakeScript::success(approve_json()),
    ]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&command))),
        Cancellation::new(),
    );
    let (execution, events) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;

    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("error");
    assert_eq!(error.code, "verify_dirty_tree");
    let worktree = env.worktree_path();
    assert!(worktree.exists(), "dirty worktree must be preserved");
    assert!(
        !worktree.join("target").exists(),
        "preserved worktree target/ must be cleaned"
    );
    assert!(worktree.join("build-artifact.txt").exists());
    assert!(worktree.join("src/lib.rs").exists());
    let cleanup_event = events
        .iter()
        .find(|event| {
            event.event_type == WorkerRunEventType::RunLog
                && event.payload.get("signal").and_then(Value::as_str) == Some("cleanup")
        })
        .expect("cleanup signal");
    assert_eq!(cleanup_event.payload["build_targets_removed"], 1);
    assert!(!env.status_porcelain(&worktree).is_empty());
}

#[tokio::test]
async fn dirty_existing_worktree_is_quarantined_and_run_succeeds() {
    let env = TestEnv::new("dirty-recovery");
    let repo = env.init_repo(PROJECT_ID);
    let base = env.head_of(&repo, "dev");
    let services = env.services();
    let old_path = env
        .worktree_service()
        .prepare(&PrepareRequest::new(PROJECT_ID, TASK_ID, "old-dirty-run"))
        .expect("prepare existing worktree")
        .path;
    fs::write(old_path.join("README.md"), "local dirty edit\n").expect("dirty edit");
    fs::write(old_path.join("untracked.txt"), "preserved untracked\n").expect("untracked");
    let dirty_before = env.status_porcelain(&old_path);
    assert!(!dirty_before.is_empty());

    let agent_script = FakeScript::success("Recovered dirty worktree and implemented the task.")
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        FakeScript::success(approve_json()),
    ]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        Cancellation::new(),
    );
    let (execution, events) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;

    assert_eq!(execution.status, CommandResultStatus::Succeeded);
    let result = expect_run_result(&execution);
    let head = result.head_commit.clone().expect("head");
    assert_ne!(head, base);
    let task_branch = task_branch_name(TASK_ID).expect("branch");
    assert_eq!(env.head_of(&repo, &task_branch), head);
    assert_eq!(env.head_of(&repo, "dev"), base);
    assert_eq!(fake.recorded().sessions.len(), 2);

    // The timed-out dirty worktree is quarantined with all changes intact instead of blocking
    // the retry forever.
    let preserved = old_path
        .parent()
        .expect("task dir")
        .join("preserved-run-old-dirty-run");
    assert!(!old_path.exists());
    assert!(preserved.is_dir(), "quarantined worktree missing");
    assert_eq!(
        fs::read_to_string(preserved.join("README.md")).expect("preserved tracked edit"),
        "local dirty edit\n"
    );
    assert_eq!(
        fs::read_to_string(preserved.join("untracked.txt")).expect("preserved untracked"),
        "preserved untracked\n"
    );
    assert!(!env.worktree_path().exists());
    assert!(has_signal(&events, "run.finished"));
}

#[tokio::test]
async fn sync_conflict_is_materialized_for_agent_resolution_and_branches_stay_safe() {
    let env = TestEnv::new("sync-conflict-resolve");
    let repo = env.init_repo(PROJECT_ID);
    let services = env.services();
    let prepared = env
        .worktree_service()
        .prepare(&PrepareRequest::new(
            PROJECT_ID,
            TASK_ID,
            "old-conflict-run",
        ))
        .expect("prepare existing clean worktree");
    fs::write(prepared.path.join("README.md"), "task branch change\n").expect("task edit");
    let task_head = env
        .worktree_service()
        .commit_all(&prepared.path, "task branch change")
        .expect("commit task")
        .expect("commit created");
    let dev_head = env.commit_file(&repo, "README.md", "dev branch change\n", "dev change");
    assert!(env.status_porcelain(&prepared.path).is_empty());

    let agent_script = FakeScript::success("Resolved conflict between dev and the task branch.")
        .with_file_edit("README.md", "resolved both changes\n");
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        FakeScript::success(approve_json()),
    ]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        Cancellation::new(),
    );
    let (execution, events) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;

    assert_eq!(execution.status, CommandResultStatus::Succeeded);
    let result = expect_run_result(&execution);
    let head = result.head_commit.clone().expect("head");
    assert_ne!(head, task_head);
    let recorded = fake.recorded();
    assert_eq!(recorded.sessions.len(), 2);
    let prompt = recorded.prompts.first().expect("agent prompt");
    assert!(prompt.contains("merge conflicts"), "{prompt}");
    assert!(prompt.contains("Conflict summary"), "{prompt}");
    assert!(prompt.contains("README.md"), "{prompt}");
    let task_branch = task_branch_name(TASK_ID).expect("branch");
    assert_eq!(env.head_of(&repo, &task_branch), head);
    assert_eq!(env.head_of(&repo, "dev"), dev_head);
    let parents = env.fixture_git_ok(&repo, &["rev-list", "--parents", "-n", "1", &head]);
    assert_eq!(parents.split_whitespace().count(), 3, "{parents}");
    let resolved = env.fixture_git_ok(&repo, &["show", &format!("{head}:README.md")]);
    assert!(resolved.contains("resolved both changes"), "{resolved}");
    assert!(!prepared.path.exists());
    assert_eq!(env.status_porcelain(&repo).trim(), "");
    assert!(!env.worktree_path().exists());
    assert!(has_signal(&events, "run.finished"));
}

#[tokio::test]
async fn malformed_reviewer_can_correct_once_without_rerunning_the_builder() {
    for (name, correction, expected) in [
        ("approve", approve_json(), ReviewVerdict::Approve),
        ("reject", reject_json(), ReviewVerdict::Reject),
    ] {
        let env = TestEnv::new(&format!("reviewer-correction-{name}"));
        let _repo = env.init_repo(PROJECT_ID);
        let fake = Arc::new(FakeRuntime::with_scripts(vec![
            FakeScript::success("Implemented the feature.")
                .with_usage(10, 4, 500)
                .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n"),
            FakeScript::success("**Verdict: REJECT** password=TEST_ReviewSecret")
                .with_usage(3, 1, 80),
            FakeScript::success(correction).with_usage(7, 2, 60),
        ]));
        let services = env.services();
        let (context, mut receiver) = context_for(
            &services,
            CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
            Cancellation::new(),
        );
        let (execution, events) = run_context(
            AtriumExecutor::with_runtime(fake.clone()),
            context,
            &mut receiver,
        )
        .await;
        let result = expect_run_result(&execution);
        let reviewer = result.reviewer.as_ref().expect("review");
        assert_eq!(reviewer.verdict, Some(expected), "{:?}", result.failure);
        assert_eq!(reviewer.session_id.as_deref(), Some("fake-ses-3"));
        assert!(reviewer.failure.is_none());
        if expected == ReviewVerdict::Approve {
            assert_eq!(execution.status, CommandResultStatus::Succeeded);
        } else {
            assert_eq!(
                result.failure.as_ref().unwrap().reason,
                WireFailureReason::ReviewRejected
            );
        }
        let stats = execution.usage.expect("total");
        assert_eq!(
            (stats.input_tokens, stats.output_tokens, stats.cost_micros),
            (20, 7, 640)
        );
        assert_eq!(result.agent.as_ref().unwrap().usage.cost_micros, 500);
        let calls = fake.recorded();
        assert_eq!(calls.sessions.len(), 3);
        assert_eq!(calls.sessions[1].model, calls.sessions[2].model);
        assert_eq!(calls.sessions[1].agent, calls.sessions[2].agent);
        assert!(calls.prompts[2].contains("=== EVIDENCE ==="));
        assert!(calls.prompts[2].contains("**Verdict: REJECT**"));
        assert!(calls.prompts[2].contains("exactly one raw JSON object"));
        assert!(calls.prompts[2].contains("No Markdown fences"));
        assert!(calls.prompts[2].contains("Do not edit, create or delete files"));
        assert!(!calls.prompts[2].contains("TEST_ReviewSecret"));
        assert!(has_signal(&events, "reviewer.correction"));
        assert!(
            !serde_json::to_string(&events)
                .unwrap()
                .contains("TEST_ReviewSecret")
        );
    }
}

#[tokio::test]
async fn malformed_reviewer_that_edited_the_tree_cannot_start_a_correction() {
    let env = TestEnv::new("reviewer-first-mutates");
    let _repo = env.init_repo(PROJECT_ID);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        FakeScript::success("Implemented the feature.")
            .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n")
            .with_usage(10, 4, 500),
        FakeScript::success("**Approve**")
            .with_file_edit("src/lib.rs", "changed before correction\n")
            .with_usage(3, 1, 80),
        FakeScript::success(approve_json()),
    ]));
    let (context, mut receiver) = context_for(
        &env.services(),
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        Cancellation::new(),
    );
    let (execution, events) = run_context(
        AtriumExecutor::with_runtime(fake.clone()),
        context,
        &mut receiver,
    )
    .await;
    assert_eq!(
        execution.error.as_ref().unwrap().code,
        "reviewer_worktree_modified"
    );
    assert_eq!(fake.recorded().sessions.len(), 2);
    assert_eq!(execution.usage.unwrap().cost_micros, 580);
    assert!(!has_signal(&events, "reviewer.correction"));
    let result = expect_run_result(&execution);
    assert!(result.reviewer.as_ref().unwrap().verdict.is_none());
    assert!(result.dirty_tree);
    assert_eq!(
        fs::read_to_string(env.worktree_path().join("src/lib.rs")).unwrap(),
        "changed before correction\n"
    );
}

#[tokio::test]
async fn malformed_reviewer_correction_never_accepts_a_worktree_mutation() {
    let env = TestEnv::new("reviewer-correction-mutates");
    let _repo = env.init_repo(PROJECT_ID);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        FakeScript::success("Implemented the feature.")
            .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n"),
        FakeScript::success("```json\n{\"verdict\":\"approve\"}\n```"),
        FakeScript::success(approve_json()).with_file_edit("src/lib.rs", "changed by reviewer\n"),
    ]));
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        Cancellation::new(),
    );
    let (execution, _) = run_context(
        AtriumExecutor::with_runtime(fake.clone()),
        context,
        &mut receiver,
    )
    .await;
    assert_eq!(
        execution.error.as_ref().unwrap().code,
        "reviewer_worktree_modified"
    );
    assert_eq!(fake.recorded().sessions.len(), 3);
    let result = expect_run_result(&execution);
    assert!(result.reviewer.as_ref().unwrap().verdict.is_none());
    assert!(result.dirty_tree);
    assert_eq!(
        fs::read_to_string(env.worktree_path().join("src/lib.rs")).unwrap(),
        "changed by reviewer\n"
    );
}

#[tokio::test]
async fn positional_arrays_are_not_reviewer_verdicts_or_findings() {
    let env = TestEnv::new("reviewer-strict-objects");
    let _repo = env.init_repo(PROJECT_ID);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        FakeScript::success("Implemented the feature.")
            .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n"),
        FakeScript::success(r#"["approve",null,[],null]"#),
        FakeScript::success(r#"{"verdict":"approve","findings":[["file.rs",1,"minor","ok"]]}"#),
        FakeScript::success(approve_json()),
    ]));
    let (context, mut receiver) = context_for(
        &env.services(),
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        Cancellation::new(),
    );
    let (execution, _) = run_context(
        AtriumExecutor::with_runtime(fake.clone()),
        context,
        &mut receiver,
    )
    .await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    assert_eq!(
        execution.error.as_ref().unwrap().code,
        "reviewer_output_invalid"
    );
    assert_eq!(fake.recorded().sessions.len(), 3);
    assert!(
        expect_run_result(&execution)
            .reviewer
            .as_ref()
            .unwrap()
            .verdict
            .is_none()
    );
}

#[tokio::test]
async fn reviewer_malformed_output_is_reviewer_configuration_failure() {
    let env = TestEnv::new("reviewer-malformed");
    let repo = env.init_repo(PROJECT_ID);
    let agent_script = FakeScript::success("Implemented the feature.")
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        FakeScript::success("this is not the verdict JSON").with_usage(2, 3, 50),
        FakeScript::success("**Verdict: APPROVE**").with_usage(3, 2, 10),
        FakeScript::success(approve_json()),
    ]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        Cancellation::new(),
    );
    let (execution, events) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;

    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("error");
    assert_eq!(error.code, "reviewer_output_invalid");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert!(!error.retryable);
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::ReviewerConfigFailed);
    assert_eq!(failure.classification, ProtocolFailureClass::Infrastructure);
    let reviewer = result.reviewer.as_ref().expect("reviewer outcome");
    assert!(
        reviewer.verdict.is_none(),
        "malformed output must not approve"
    );
    let reviewer_failure = reviewer.failure.as_ref().expect("reviewer failure");
    assert_eq!(reviewer_failure.code, "reviewer_output_invalid");
    assert_eq!(
        failure.diagnostics.get("reviewer_attempts"),
        Some(&json!(2))
    );
    assert_eq!(
        failure.diagnostics.get("reviewer_session_ids"),
        Some(&json!(["fake-ses-2", "fake-ses-3"]))
    );
    let total = execution.usage.expect("usage for both reviewer sessions");
    let builder = result.agent.as_ref().unwrap().usage;
    assert_eq!(total.cost_micros, builder.cost_micros + 60);
    assert_eq!(total.input_tokens, builder.input_tokens + 5);
    assert_eq!(total.output_tokens, builder.output_tokens + 5);
    assert_eq!(
        reviewer_failure.classification,
        ProtocolFailureClass::Infrastructure
    );
    assert_eq!(reviewer.session_id.as_deref(), Some("fake-ses-3"));
    assert_eq!(fake.recorded().sessions.len(), 3);
    assert!(!env.worktree_path().exists());
    assert!(env.branch_exists(&repo, &task_branch_name(TASK_ID).expect("branch")));
    assert!(has_signal(&events, "failure"));
    let core_reason: FailureReason = failure.reason.into();
    assert_eq!(
        RunFailureClassifier::classify(core_reason, None),
        FailureClass::Configuration
    );
}

#[tokio::test]
async fn reviewer_offline_spends_only_infrastructure_retries() {
    let env = TestEnv::new("reviewer-offline");
    let repo = env.init_repo(PROJECT_ID);
    let agent = FakeScript::success("Implemented the feature.")
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let mut reviewer = FakeScript::default();
    reviewer.stream_error = Some(OpenCodeError::offline(
        "event stream",
        "reviewer offline password=TEST_ReviewerOfflineSecret",
    ));
    let fake = Arc::new(FakeRuntime::with_scripts(vec![agent, reviewer]));
    let (context, mut receiver) = context_for(
        &env.services(),
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        Cancellation::new(),
    );
    let (execution, events) = run_context(
        AtriumExecutor::with_runtime(fake.clone()),
        context,
        &mut receiver,
    )
    .await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().unwrap();
    assert_eq!(error.code, "opencode_offline");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert!(error.retryable);
    assert_eq!(error.details["stage"], "reviewer");
    let serialized_error = serde_json::to_string(error).unwrap();
    assert!(!serialized_error.contains("TEST_ReviewerOfflineSecret"));
    assert!(serialized_error.contains(REDACTED));
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().unwrap();
    assert_eq!(failure.reason, WireFailureReason::OpencodeOffline);
    assert_eq!(
        RunFailureClassifier::classify(failure.reason.into(), None),
        FailureClass::Infrastructure
    );
    let reviewer = result.reviewer.as_ref().unwrap();
    assert!(reviewer.verdict.is_none());
    assert_eq!(reviewer.failure.as_ref().unwrap().code, "opencode_offline");
    let recorded = fake.recorded();
    assert_eq!(recorded.sessions.len(), 2);
    assert!(recorded.aborts.contains(&"fake-ses-2".to_owned()));
    assert!(!env.worktree_path().exists());
    assert!(env.branch_exists(&repo, &task_branch_name(TASK_ID).expect("branch")));
    assert!(has_signal(&events, "failure"));
}

#[tokio::test]
async fn reviewer_unavailable_is_reviewer_configuration_failure() {
    let env = TestEnv::new("reviewer-unavailable");
    let repo = env.init_repo(PROJECT_ID);
    let agent_script = FakeScript::success("Implemented the feature.")
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let mut reviewer_script = FakeScript::default();
    reviewer_script.stream_error = Some(OpenCodeError::model_unavailable(
        "provider/unavailable",
        "reviewer model unavailable password=TEST_ReviewerOfflineSecret",
    ));
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        Cancellation::new(),
    );
    let (execution, events) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;

    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("error");
    assert_eq!(error.code, "reviewer_config_failed");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    let serialized_error = serde_json::to_string(error).expect("error json");
    assert!(!serialized_error.contains("TEST_ReviewerOfflineSecret"));
    assert!(serialized_error.contains(REDACTED));
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::ReviewerConfigFailed);
    let reviewer = result.reviewer.as_ref().expect("reviewer outcome");
    assert!(reviewer.verdict.is_none());
    assert_eq!(
        reviewer.failure.as_ref().map(|f| f.code.as_str()),
        Some("reviewer_config_failed")
    );
    let recorded = fake.recorded();
    assert_eq!(recorded.sessions.len(), 2);
    assert!(recorded.aborts.contains(&"fake-ses-2".to_owned()));
    assert!(!env.worktree_path().exists());
    assert!(env.branch_exists(&repo, &task_branch_name(TASK_ID).expect("branch")));
    assert!(has_signal(&events, "failure"));
}

#[tokio::test]
async fn reviewer_timeout_is_infrastructure_retryable_not_configuration_failure() {
    let env = TestEnv::new("reviewer-timeout");
    let repo = env.init_repo(PROJECT_ID);
    let agent_script = FakeScript::success("Implemented the feature.")
        .with_usage(10, 4, 500)
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let mut reviewer_script = FakeScript::default().with_usage(3, 1, 80);
    reviewer_script.stream_error = Some(OpenCodeError::timeout("wait", Duration::from_mins(15)));
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        Cancellation::new(),
    );
    let (execution, events) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;

    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("error");
    assert_eq!(error.code, "reviewer_timeout");
    // The failed stream still has final stats. Preserve both phases, even on timeout.
    let usage = execution.usage.expect("builder and reviewer usage");
    assert_eq!(
        (usage.input_tokens, usage.output_tokens, usage.cost_micros),
        (13, 5, 580)
    );
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert!(error.retryable);
    let result = expect_run_result(&execution);
    let builder = result.agent.as_ref().unwrap();
    assert_eq!(
        (
            builder.usage.input_tokens,
            builder.usage.output_tokens,
            builder.usage.cost_micros
        ),
        (10, 4, 500)
    );
    assert_eq!(builder.stats["ai_usage"]["reviewer"]["cost_micros"], 80);
    assert_eq!(fake.recorded().sessions.len(), 2);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::Timeout);
    assert_eq!(failure.classification, ProtocolFailureClass::Infrastructure);
    let reviewer = result.reviewer.as_ref().expect("reviewer outcome");
    assert!(reviewer.verdict.is_none());
    assert_eq!(
        reviewer.failure.as_ref().map(|f| f.code.as_str()),
        Some("reviewer_timeout")
    );
    let core_reason: FailureReason = failure.reason.into();
    assert_eq!(
        RunFailureClassifier::classify(core_reason, None),
        FailureClass::Infrastructure
    );
    assert!(!env.worktree_path().exists());
    assert!(env.branch_exists(&repo, &task_branch_name(TASK_ID).expect("branch")));
    assert!(has_signal(&events, "failure"));
}

#[tokio::test]
async fn reviewer_mutation_is_rejected_without_approval_and_preserves_worktree() {
    let env = TestEnv::new("reviewer-mutates");
    let repo = env.init_repo(PROJECT_ID);
    let agent_script = FakeScript::success("Implemented the feature.")
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let mut reviewer_script = FakeScript::success(approve_json());
    reviewer_script
        .file_edits
        .push(atrium_worker::opencode::FakeFileEdit {
            relative_path: "src/lib.rs".to_owned(),
            content: "pub fn answer() -> u32 { 666 }\n".to_owned(),
        });
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        Cancellation::new(),
    );
    let (execution, events) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;

    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("error");
    assert_eq!(error.code, "reviewer_worktree_modified");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::ReviewerConfigFailed);
    let reviewer = result.reviewer.as_ref().expect("reviewer outcome");
    assert!(
        reviewer.verdict.is_none(),
        "mutated verdict must not be accepted"
    );
    assert_eq!(
        reviewer.failure.as_ref().map(|f| f.code.as_str()),
        Some("reviewer_worktree_modified")
    );
    assert!(result.dirty_tree);
    let head = result.head_commit.clone().expect("head commit");
    let task_branch = task_branch_name(TASK_ID).expect("branch");
    assert_eq!(env.head_of(&repo, &task_branch), head);
    let committed = env.fixture_git_ok(&repo, &["show", &format!("{task_branch}:src/lib.rs")]);
    assert_eq!(committed, "pub fn answer() -> u32 { 42 }\n");
    let worktree = env.worktree_path();
    assert!(worktree.exists(), "dirty worktree preserved");
    assert_eq!(
        fs::read_to_string(worktree.join("src/lib.rs")).expect("read mutated file"),
        "pub fn answer() -> u32 { 666 }\n"
    );
    assert!(!env.status_porcelain(&worktree).is_empty());
    assert!(has_signal(&events, "failure"));
}

#[tokio::test]
async fn failed_reviewer_session_includes_reported_usage() {
    let env = TestEnv::new("reviewer-failed-usage");
    let _repo = env.init_repo(PROJECT_ID);
    let runtime = Arc::new(FakeRuntime::with_scripts(vec![
        FakeScript::success("Implemented the feature.")
            .with_usage(10, 4, 500)
            .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n"),
        FakeScript::failed("ProviderError", "Review interrupted").with_usage(3, 1, 80),
    ]));
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        Cancellation::new(),
    );
    let (execution, _) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let result = expect_run_result(&execution);
    let reviewer = result.reviewer.as_ref().expect("reviewer outcome");
    assert!(reviewer.failure.is_some());
    let usage = execution.usage.expect("combined usage");
    assert_eq!(
        (usage.input_tokens, usage.output_tokens, usage.cost_micros),
        (13, 5, 580)
    );
}

#[tokio::test]
async fn reviewer_reject_fails_run_with_task_attributable_review_rejected() {
    let env = TestEnv::new("reviewer-reject");
    let repo = env.init_repo(PROJECT_ID);
    let agent_script = FakeScript::success("Implemented the feature.")
        .with_usage(10, 4, 500)
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        FakeScript::success(reject_json()).with_usage(u64::MAX, u64::MAX, u64::MAX),
    ]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        Cancellation::new(),
    );
    let (execution, events) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;

    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("error");
    assert_eq!(error.code, "review_rejected");
    let usage = execution.usage.expect("usage including rejected review");
    assert_eq!(
        (usage.input_tokens, usage.output_tokens, usage.cost_micros),
        (u64::MAX, u64::MAX, u64::MAX)
    );
    assert_eq!(error.classification, ProtocolFailureClass::Task);
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::ReviewRejected);
    assert_eq!(failure.classification, ProtocolFailureClass::Task);
    let reviewer = result.reviewer.as_ref().expect("reviewer outcome");
    assert_eq!(reviewer.verdict, Some(ReviewVerdict::Reject));
    assert_eq!(reviewer.findings.len(), 1);
    assert_eq!(reviewer.findings[0].severity, ReviewFindingSeverity::Major);
    assert_eq!(
        reviewer.feedback.as_deref(),
        Some("Add a regression test and resubmit.")
    );
    assert!(reviewer.failure.is_none());
    assert!(
        result
            .verify
            .as_ref()
            .is_some_and(|v| v.exit_code == Some(0))
    );
    assert!(result.agent.is_some());
    assert!(!env.worktree_path().exists());
    assert!(env.branch_exists(&repo, &task_branch_name(TASK_ID).expect("branch")));
    assert!(has_signal(&events, "failure"));
}

#[tokio::test]
async fn agent_failure_is_task_attributable_opencode_failed() {
    let env = TestEnv::new("agent-failed");
    let _repo = env.init_repo(PROJECT_ID);
    let mut failed = FakeScript::failed(
        "ProviderError",
        "The provider rejected the request password=TEST_AgentFailureSecret",
    );
    failed.input_tokens = 7;
    failed.output_tokens = 3;
    failed.cost_micros = 11;
    let fake = Arc::new(FakeRuntime::with_scripts(vec![failed]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        Cancellation::new(),
    );
    let (execution, events) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;

    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("error");
    assert_eq!(error.code, "opencode_failed");
    assert_eq!(error.classification, ProtocolFailureClass::Task);
    let serialized = serde_json::to_string(error).expect("error json");
    assert!(!serialized.contains("TEST_AgentFailureSecret"));
    assert!(serialized.contains(REDACTED));
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::OpencodeFailed);
    assert_eq!(failure.classification, ProtocolFailureClass::Task);
    assert!(result.verify.is_none());
    assert!(result.reviewer.is_none());
    let agent = result.agent.as_ref().expect("agent evidence");
    assert_eq!(agent.session_id.as_deref(), Some("fake-ses-1"));
    assert_eq!(agent.usage.input_tokens, 7);
    assert_eq!(agent.usage.output_tokens, 3);
    assert_eq!(agent.usage.cost_micros, 11);
    assert_eq!(fake.recorded().sessions.len(), 1);
    assert!(!env.worktree_path().exists());
    assert!(has_signal(&events, "failure"));
}

#[tokio::test]
async fn expired_provider_sign_in_is_configuration_without_task_attribution_or_fake_review() {
    let env = TestEnv::new("agent-provider-auth");
    let _repo = env.init_repo(PROJECT_ID);
    let failed = FakeScript::failed(
        "provider.auth",
        "This ChatGPT sign-in has expired or was revoked. Connect again.",
    );
    let fake = Arc::new(FakeRuntime::with_scripts(vec![failed]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        Cancellation::new(),
    );
    let (execution, events) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;

    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("error");
    assert_eq!(error.code, "opencode_config_invalid");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert!(!error.retryable);
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::ConfigurationFailed);
    assert_eq!(failure.classification, ProtocolFailureClass::Infrastructure);
    assert_eq!(
        failure.diagnostics.get("opencode_error_code"),
        Some(&json!("provider.auth"))
    );
    assert_eq!(
        failure.diagnostics.get("provider_auth_required"),
        Some(&json!(true))
    );
    assert!(
        failure.message.contains("This ChatGPT sign-in has expired"),
        "{}",
        failure.message
    );
    let core_reason: FailureReason = failure.reason.into();
    assert_eq!(
        RunFailureClassifier::classify(core_reason, None),
        FailureClass::Configuration
    );
    assert!(!RunFailureClassifier::is_task_attributable(
        core_reason,
        Some(&failure.message)
    ));
    assert!(
        result.verify.is_none(),
        "expired provider auth must stop before commit/verify"
    );
    assert!(result.reviewer.is_none(), "no reviewer session may run");
    let recorded = fake.recorded();
    assert_eq!(recorded.sessions.len(), 1);
    assert_eq!(recorded.prompts.len(), 1);
    assert!(has_signal(&events, "failure"));
}

#[tokio::test]
async fn provider_auth_code_without_text_is_configuration_and_generic_code_stays_task_failure() {
    // Code-only provider.auth with generic message still classifies as configuration.
    let env = TestEnv::new("agent-provider-auth-code-only");
    let _repo = env.init_repo(PROJECT_ID);
    let failed = FakeScript::failed("provider.auth", "upstream request failed");
    let fake = Arc::new(FakeRuntime::with_scripts(vec![failed]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        Cancellation::new(),
    );
    let (execution, events) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("error");
    assert_eq!(error.code, "opencode_config_invalid");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::ConfigurationFailed);
    assert_eq!(
        failure.diagnostics.get("opencode_error_code"),
        Some(&json!("provider.auth"))
    );
    assert_eq!(
        failure.diagnostics.get("provider_auth_required"),
        Some(&json!(true))
    );
    assert!(result.verify.is_none());
    assert!(result.reviewer.is_none());
    assert!(has_signal(&events, "failure"));

    // An explicit generic code wins over matching expired-sign-in text.
    let env = TestEnv::new("agent-generic-provider-code-text");
    let _repo = env.init_repo(PROJECT_ID);
    let failed = FakeScript::failed(
        "ProviderError",
        "This ChatGPT sign-in has expired or was revoked. Connect again.",
    );
    let fake = Arc::new(FakeRuntime::with_scripts(vec![failed]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("error");
    assert_eq!(error.code, "opencode_failed");
    assert_eq!(error.classification, ProtocolFailureClass::Task);
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::OpencodeFailed);
    assert_eq!(
        failure.diagnostics.get("opencode_error_code"),
        Some(&json!("ProviderError"))
    );
    assert!(failure.diagnostics.get("provider_auth_required").is_none());
    assert!(result.verify.is_none());
    assert!(result.reviewer.is_none());
}

#[tokio::test]
async fn reviewer_expired_provider_sign_in_is_reviewer_configuration_failure() {
    let env = TestEnv::new("reviewer-provider-auth");
    let repo = env.init_repo(PROJECT_ID);
    let agent_script = FakeScript::success("Implemented the feature.")
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let reviewer_script = FakeScript::failed(
        "provider.auth",
        "This ChatGPT sign-in has expired or was revoked. Connect again.",
    );
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        Cancellation::new(),
    );
    let (execution, events) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;

    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("error");
    assert_eq!(error.code, "reviewer_config_failed");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert!(!error.retryable);
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::ReviewerConfigFailed);
    assert_eq!(failure.classification, ProtocolFailureClass::Infrastructure);
    assert_eq!(
        failure.diagnostics.get("opencode_error_code"),
        Some(&json!("provider.auth"))
    );
    assert_eq!(
        failure.diagnostics.get("provider_auth_required"),
        Some(&json!(true))
    );
    assert!(
        failure.message.contains("This ChatGPT sign-in has expired"),
        "{}",
        failure.message
    );
    let reviewer = result.reviewer.as_ref().expect("reviewer outcome");
    assert!(reviewer.verdict.is_none());
    assert_eq!(
        reviewer.failure.as_ref().map(|f| f.code.as_str()),
        Some("reviewer_config_failed")
    );
    let reviewer_failure = reviewer.failure.as_ref().expect("reviewer failure");
    assert_eq!(
        reviewer_failure.details.get("opencode_error_code"),
        Some(&json!("provider.auth"))
    );
    assert!(result.verify.is_some(), "verify runs before reviewer");
    assert!(!env.worktree_path().exists());
    assert!(env.branch_exists(&repo, &task_branch_name(TASK_ID).expect("branch")));
    assert!(has_signal(&events, "failure"));
}

#[tokio::test]
async fn codeless_provider_configuration_errors_in_agent_session_are_structured_configuration() {
    let cases = [
        (
            "agent-provider-auth-no-code",
            "This ChatGPT sign-in has expired or was revoked. Connect again.",
            "provider.auth",
            true,
        ),
        (
            "agent-provider-config-no-code",
            "Provider is not configured.",
            "provider.config",
            false,
        ),
    ];
    for (label, diagnostic, configuration_code, provider_auth) in cases {
        let env = TestEnv::new(label);
        let _repo = env.init_repo(PROJECT_ID);
        let failed = FakeScript::failed_without_code(diagnostic);
        let fake = Arc::new(FakeRuntime::with_scripts(vec![failed]));
        let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
        let services = env.services();
        let (context, mut receiver) = context_for(
            &services,
            CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
            Cancellation::new(),
        );
        let (execution, events) = run_context(
            AtriumExecutor::with_runtime(runtime),
            context,
            &mut receiver,
        )
        .await;

        assert_eq!(execution.status, CommandResultStatus::Failed, "{label}");
        let error = execution.error.as_ref().expect("error");
        assert_eq!(error.code, "opencode_config_invalid", "{label}");
        assert_eq!(
            error.classification,
            ProtocolFailureClass::Infrastructure,
            "{label}"
        );
        assert!(!error.retryable, "{label}");
        let result = expect_run_result(&execution);
        let failure = result.failure.as_ref().expect("failure");
        assert_eq!(
            failure.reason,
            WireFailureReason::ConfigurationFailed,
            "{label}"
        );
        assert_eq!(
            failure.classification,
            ProtocolFailureClass::Infrastructure,
            "{label}"
        );
        // A code-less upstream failure must not fabricate an upstream error code, but it still
        // carries the normalized provider configuration marker for the server gate.
        assert!(
            failure.diagnostics.get("opencode_error_code").is_none(),
            "{label}: {:?}",
            failure.diagnostics
        );
        assert_eq!(
            failure.diagnostics.get("configuration_error_code"),
            Some(&json!(configuration_code)),
            "{label}"
        );
        assert_eq!(
            failure
                .diagnostics
                .get("provider_auth_required")
                .and_then(Value::as_bool),
            provider_auth.then_some(true),
            "{label}"
        );
        assert!(
            failure.message.contains(diagnostic),
            "{label}: {}",
            failure.message
        );
        let core_reason: FailureReason = failure.reason.into();
        assert_eq!(
            RunFailureClassifier::classify(core_reason, None),
            FailureClass::Configuration,
            "{label}"
        );
        assert!(!RunFailureClassifier::is_task_attributable(
            core_reason,
            Some(&failure.message)
        ));
        assert!(
            result.verify.is_none(),
            "{label}: no verify after agent auth error"
        );
        assert!(
            result.reviewer.is_none(),
            "{label}: no reviewer session may run"
        );
        let recorded = fake.recorded();
        assert_eq!(recorded.sessions.len(), 1, "{label}");
        assert_eq!(recorded.prompts.len(), 1, "{label}");
        assert!(has_signal(&events, "failure"), "{label}");
    }
}

#[tokio::test]
async fn codeless_provider_configuration_errors_in_reviewer_session_are_structured_configuration() {
    let cases = [
        (
            "reviewer-provider-auth-no-code",
            "This ChatGPT sign-in has expired or was revoked. Connect again.",
            "provider.auth",
            true,
        ),
        (
            "reviewer-provider-config-no-code",
            "Provider configuration is invalid.",
            "provider.config",
            false,
        ),
    ];
    for (label, diagnostic, configuration_code, provider_auth) in cases {
        let env = TestEnv::new(label);
        let repo = env.init_repo(PROJECT_ID);
        let agent_script = FakeScript::success("Implemented the feature.")
            .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
        let reviewer_script = FakeScript::failed_without_code(diagnostic);
        let fake = Arc::new(FakeRuntime::with_scripts(vec![
            agent_script,
            reviewer_script,
        ]));
        let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
        let services = env.services();
        let (context, mut receiver) = context_for(
            &services,
            CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
            Cancellation::new(),
        );
        let (execution, events) = run_context(
            AtriumExecutor::with_runtime(runtime),
            context,
            &mut receiver,
        )
        .await;

        assert_eq!(execution.status, CommandResultStatus::Failed, "{label}");
        let error = execution.error.as_ref().expect("error");
        assert_eq!(error.code, "reviewer_config_failed", "{label}");
        assert_eq!(
            error.classification,
            ProtocolFailureClass::Infrastructure,
            "{label}"
        );
        let result = expect_run_result(&execution);
        let failure = result.failure.as_ref().expect("failure");
        assert_eq!(
            failure.reason,
            WireFailureReason::ReviewerConfigFailed,
            "{label}"
        );
        assert_eq!(
            failure.classification,
            ProtocolFailureClass::Infrastructure,
            "{label}"
        );
        assert!(
            failure.diagnostics.get("opencode_error_code").is_none(),
            "{label}: {:?}",
            failure.diagnostics
        );
        assert_eq!(
            failure.diagnostics.get("configuration_error_code"),
            Some(&json!(configuration_code)),
            "{label}"
        );
        assert_eq!(
            failure
                .diagnostics
                .get("provider_auth_required")
                .and_then(Value::as_bool),
            provider_auth.then_some(true),
            "{label}"
        );
        assert!(
            failure.message.contains(diagnostic),
            "{label}: {}",
            failure.message
        );
        let reviewer = result.reviewer.as_ref().expect("reviewer outcome");
        assert!(reviewer.verdict.is_none(), "{label}");
        let reviewer_failure = reviewer.failure.as_ref().expect("reviewer failure");
        assert_eq!(reviewer_failure.code, "reviewer_config_failed", "{label}");
        assert!(
            reviewer_failure
                .details
                .get("opencode_error_code")
                .is_none(),
            "{label}: {:?}",
            reviewer_failure.details
        );
        assert_eq!(
            reviewer_failure.details.get("configuration_error_code"),
            Some(&json!(configuration_code)),
            "{label}"
        );
        assert_eq!(
            reviewer_failure
                .details
                .get("provider_auth_required")
                .and_then(Value::as_bool),
            provider_auth.then_some(true),
            "{label}"
        );
        assert!(
            result.verify.is_some(),
            "{label}: verify runs before reviewer"
        );
        assert!(!env.worktree_path().exists(), "{label}");
        assert!(
            env.branch_exists(&repo, &task_branch_name(TASK_ID).expect("branch")),
            "{label}"
        );
        assert!(has_signal(&events, "failure"), "{label}");
    }
}

#[tokio::test]
async fn agent_offline_and_timeout_are_infrastructure() {
    // Offline factory failure.
    let env = TestEnv::new("agent-offline");
    let _repo = env.init_repo(PROJECT_ID);
    let executor = AtriumExecutor::new(Arc::new(
        |_, _| -> OpenCodeResult<Arc<dyn OpenCodeRuntime>> {
            Err(OpenCodeError::offline(
                "connect",
                "OpenCode unavailable token=atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz password=TEST_OfflineSecret",
            ))
        },
    ));
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        Cancellation::new(),
    );
    let (execution, events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("error");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert_eq!(error.code, "opencode_offline");
    assert!(error.retryable);
    let serialized = serde_json::to_string(error).expect("error json");
    assert!(!serialized.contains("TEST_OfflineSecret"));
    assert!(!serialized.contains("atr_pat_TEST_"));
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::OpencodeOffline);
    assert_eq!(failure.classification, ProtocolFailureClass::Infrastructure);
    assert!(result.agent.is_none());
    assert!(result.verify.is_none());
    assert!(!env.worktree_path().exists());
    assert!(has_signal(&events, "failure"));

    // Timeout during the event stream.
    let env = TestEnv::new("agent-timeout");
    let _repo = env.init_repo(PROJECT_ID);
    let mut timed_out = FakeScript::default();
    timed_out.stream_error = Some(OpenCodeError::timeout(
        "event stream",
        Duration::from_secs(1),
    ));
    let fake = Arc::new(FakeRuntime::with_scripts(vec![timed_out]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        Cancellation::new(),
    );
    let (execution, events) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("error");
    assert_eq!(error.code, "opencode_timeout");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert!(error.retryable);
    assert!(
        error
            .message
            .contains("timed out during event stream after 1000 ms"),
        "unexpected timeout message: {}",
        error.message
    );
    assert_eq!(
        error.details.get("timeout_stage").and_then(Value::as_str),
        Some("event stream")
    );
    assert_eq!(
        error.details.get("timeout_ms").and_then(Value::as_u64),
        Some(1000)
    );
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("failure");
    assert_eq!(failure.reason, WireFailureReason::Timeout);
    assert_eq!(failure.classification, ProtocolFailureClass::Infrastructure);
    assert!(result.verify.is_none());
    assert!(result.reviewer.is_none());
    assert!(fake.recorded().aborts.contains(&"fake-ses-1".to_owned()));
    assert!(!env.worktree_path().exists());
    assert!(has_signal(&events, "failure"));
}

struct BlockingRuntime {
    inner: FakeRuntime,
    aborted: AtomicBool,
    stopped: AtomicBool,
    cancelled_seen: AtomicBool,
}

impl BlockingRuntime {
    fn new(script: FakeScript) -> Self {
        Self {
            inner: FakeRuntime::new(script),
            aborted: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
            cancelled_seen: AtomicBool::new(false),
        }
    }
}

impl OpenCodeRuntime for BlockingRuntime {
    fn start(&self, scope: RuntimeScope) -> BoxFuture<'_, OpenCodeResult<RuntimeHealth>> {
        self.inner.start(scope)
    }

    fn create_session(
        &self,
        request: CreateSessionRequest,
        cancel: CancelToken,
    ) -> BoxFuture<'_, OpenCodeResult<SessionInfo>> {
        self.inner.create_session(request, cancel)
    }

    fn prompt<'a>(
        &'a self,
        session_id: &'a str,
        prompt: &'a str,
        cancel: CancelToken,
    ) -> BoxFuture<'a, OpenCodeResult<()>> {
        self.inner.prompt(session_id, prompt, cancel)
    }

    fn stream<'a>(
        &'a self,
        _session_id: &'a str,
        _options: StreamOptions,
        cancel: CancelToken,
        _on_event: EventCallback<'a>,
    ) -> BoxFuture<'a, OpenCodeResult<StreamOutcome>> {
        Box::pin(async move {
            while !cancel.is_cancelled() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            self.cancelled_seen.store(true, Ordering::SeqCst);
            Err(OpenCodeError::cancelled("event stream"))
        })
    }

    fn abort<'a>(&'a self, session_id: &'a str) -> BoxFuture<'a, OpenCodeResult<()>> {
        self.aborted.store(true, Ordering::SeqCst);
        self.inner.abort(session_id)
    }

    fn transcript<'a>(
        &'a self,
        session_id: &'a str,
        cancel: CancelToken,
    ) -> BoxFuture<'a, OpenCodeResult<TranscriptSummary>> {
        self.inner.transcript(session_id, cancel)
    }

    fn stats<'a>(
        &'a self,
        session_id: &'a str,
        cancel: CancelToken,
    ) -> BoxFuture<'a, OpenCodeResult<SessionStats>> {
        self.inner.stats(session_id, cancel)
    }

    fn stop(&self) -> BoxFuture<'_, OpenCodeResult<()>> {
        self.stopped.store(true, Ordering::SeqCst);
        self.inner.stop()
    }
}

#[tokio::test]
async fn cancellation_aborts_runtime_promptly_and_returns_cancelled() {
    let env = TestEnv::new("cancel-agent");
    let _repo = env.init_repo(PROJECT_ID);
    let runtime_impl = Arc::new(BlockingRuntime::new(FakeScript::success("cancelled run")));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&runtime_impl) as Arc<dyn OpenCodeRuntime>;
    let executor = AtriumExecutor::with_runtime(runtime);
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        Cancellation::new(),
    );
    let cancellation = context.cancellation.clone();
    let task = tokio::spawn(async move { executor.handle(context).await });
    tokio::time::sleep(Duration::from_millis(60)).await;
    let started = Instant::now();
    cancellation.cancel(CommandCancelReason::LeaseLost);
    let execution = tokio::time::timeout(Duration::from_secs(2), task)
        .await
        .expect("handler should stop promptly")
        .expect("join handler");
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(execution.status, CommandResultStatus::Cancelled);
    // Cancellation still preserves the session's reported usage in a cancelled (not success)
    // payload so the server can account for actual consumption without treating the run as passed.
    assert!(
        execution.usage.is_some(),
        "reported fake stats usage is preserved"
    );
    if let Some(payload) = execution.result.as_ref() {
        let CommandResultPayload::RunTask(result) = payload else {
            panic!("expected run_task payload");
        };
        assert!(result.failure.is_none());
        assert!(
            result
                .agent
                .as_ref()
                .is_some_and(|agent| agent.stats.contains_key("ai_usage")),
            "cancelled usage metadata must be carried for ledger settlement"
        );
    }
    assert_eq!(
        execution.error.as_ref().map(|e| e.code.as_str()),
        Some("lease_lost")
    );
    assert!(runtime_impl.cancelled_seen.load(Ordering::SeqCst));
    assert!(runtime_impl.aborted.load(Ordering::SeqCst));
    assert!(runtime_impl.stopped.load(Ordering::SeqCst));
    let mut events = Vec::new();
    while let Ok(event) = receiver.try_recv() {
        events.push(event);
    }
    assert!(!has_signal(&events, "verify.started"));
    assert!(!has_signal(&events, "reviewer.started"));
    assert!(!has_signal(&events, "run.finished"));
}

#[tokio::test]
async fn cancellation_aborts_verify_command_promptly_and_returns_cancelled() {
    let env = TestEnv::new("cancel-verify");
    let _repo = env.init_repo(PROJECT_ID);
    let agent_script = FakeScript::success("Implemented the feature.")
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        FakeScript::success(approve_json()),
    ]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let executor = AtriumExecutor::with_runtime(runtime);
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&sleep_command()))),
        Cancellation::new(),
    );
    let cancellation = context.cancellation.clone();
    let task = tokio::spawn(async move { executor.handle(context).await });

    let mut seen_verify_started = false;
    // Worktree preparation runs Git before verify, which can take >5s under
    // parallel Windows builds. Measure cancellation only from cancel_at below.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    while !seen_verify_started {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        assert!(!remaining.is_zero(), "verify.started event not observed");
        let event = tokio::time::timeout(remaining, receiver.recv())
            .await
            .expect("event timeout")
            .expect("event channel closed");
        if event.payload.get("signal").and_then(Value::as_str) == Some("verify.started") {
            seen_verify_started = true;
        }
    }
    let cancel_at = Instant::now();
    cancellation.cancel(CommandCancelReason::LeaseLost);
    let execution = tokio::time::timeout(Duration::from_secs(7), task)
        .await
        .expect("verify command should be cancelled promptly")
        .expect("join handler");
    assert!(
        cancel_at.elapsed() < Duration::from_secs(6),
        "verify cancellation took {:?}",
        cancel_at.elapsed()
    );
    assert_eq!(execution.status, CommandResultStatus::Cancelled);
    // Agent already executed before verify was cancelled, so its usage evidence is preserved.
    let result = expect_run_result(&execution);
    assert!(result.failure.is_none());
    let agent = result.agent.as_ref().expect("agent stats preserved");
    assert!(agent.stats.get("ai_usage").is_some());
    assert!(execution.usage.is_some());
    assert_eq!(
        execution.error.as_ref().map(|e| e.code.as_str()),
        Some("lease_lost")
    );
    let mut events = Vec::new();
    while let Ok(event) = receiver.try_recv() {
        events.push(event);
    }
    assert!(!has_signal(&events, "verify.finished"));
    assert!(!has_signal(&events, "reviewer.started"));
    assert!(!has_signal(&events, "run.finished"));
    assert_eq!(fake.recorded().sessions.len(), 1);
}

#[tokio::test]
async fn secret_redaction_in_events_result_error_and_no_host_git_config_writes() {
    let env = TestEnv::new("redaction");
    let repo = env.init_repo(PROJECT_ID);
    let before_git = host_git_config_snapshot();
    let pat = "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz";
    let agent_summary =
        format!("Implemented login token={pat} password=TEST_AgentSecret lease={LEASE_TOKEN}");
    let agent_script = FakeScript::success(agent_summary)
        .with_usage(10, 5, 100)
        .with_text_event(format!(
            "thinking with Authorization: Bearer TEST_BearerSecret and {WORKER_TOKEN}"
        ))
        .with_file_edit("src/lib.rs", "pub fn login() -> bool { true }\n");
    let reviewer_summary = json!({
        "verdict": "approve",
        "summary": format!("Approved with token={pat}"),
        "findings": [{
            "file": "src/lib.rs",
            "line": 1,
            "severity": "minor",
            "message": "note password=TEST_FindingSecret"
        }],
        "feedback": "feedback token=TEST_ReviewerSecret password=TEST_ReviewSecret"
    })
    .to_string();
    let reviewer_script = FakeScript::success(reviewer_summary);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();
    let verify_secret = "echo password=TEST_VerifySecret".to_owned();
    let mut payload = run_task_payload_with(
        Some(&verify_secret),
        TaskKind::Implementation,
        "Fix password=TEST_TitleSecret issue",
        &reviewer_template_text(),
    );
    payload.feedback.previous_feedback = None;
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, events) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;
    assert_eq!(execution.status, CommandResultStatus::Succeeded);
    let secrets = [
        LEASE_TOKEN,
        WORKER_TOKEN,
        pat,
        "TEST_AgentSecret",
        "TEST_BearerSecret",
        "TEST_FindingSecret",
        "TEST_ReviewerSecret",
        "TEST_ReviewSecret",
        "TEST_VerifySecret",
        "TEST_TitleSecret",
    ];
    let execution_json = execution_json(&execution);
    let events_json = serde_json::to_string(&event_payloads(&events)).expect("events json");
    for secret in secrets {
        assert!(
            !execution_json.contains(secret),
            "secret {secret} leaked in execution result"
        );
        assert!(
            !events_json.contains(secret),
            "secret {secret} leaked in events"
        );
    }
    assert!(execution_json.contains(REDACTED));
    assert!(events_json.contains(REDACTED));

    let recorded = fake.recorded();
    let prompts_json = serde_json::to_string(&recorded.prompts).expect("prompts json");
    for secret in secrets {
        assert!(
            !prompts_json.contains(secret),
            "secret {secret} leaked in prompts"
        );
    }
    let task_branch = task_branch_name(TASK_ID).expect("branch");
    let commit_message = env.fixture_git_ok(
        &repo,
        &[
            "log",
            "-1",
            "--format=%B",
            &format!("refs/heads/{task_branch}"),
        ],
    );
    assert!(!commit_message.contains("TEST_TitleSecret"));
    assert!(commit_message.contains(REDACTED));
    assert_eq!(before_git, host_git_config_snapshot());
}

#[tokio::test]
async fn payload_branch_guards_reject_main_master_and_mismatches() {
    let env = TestEnv::new("guards");
    let repo = env.init_repo(PROJECT_ID);
    let fake = Arc::new(FakeRuntime::new(FakeScript::success("must not run")));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();

    let cases: Vec<(&str, PayloadMutation)> = vec![
        (
            "protected_branch",
            Box::new(|payload| {
                payload.project.default_branch = "main".to_owned();
                payload.worktree.base_ref = "main".to_owned();
            }),
        ),
        (
            "protected_branch",
            Box::new(|payload| {
                payload.worktree.branch = "main".to_owned();
            }),
        ),
        (
            "protected_branch",
            Box::new(|payload| {
                payload.worktree.base_ref = "master".to_owned();
            }),
        ),
        (
            "branch_mismatch",
            Box::new(|payload| {
                payload.worktree.base_ref = "release".to_owned();
            }),
        ),
        (
            "branch_mismatch",
            Box::new(|payload| {
                payload.worktree.branch = "atrium/task-other".to_owned();
            }),
        ),
        (
            "invalid_payload",
            Box::new(|payload| {
                payload.task.title = String::new();
            }),
        ),
    ];
    for (expected_code, mutate) in cases {
        let mut payload = run_task_payload(Some(&verify_ok_command()));
        mutate(&mut payload);
        let (context, mut receiver) = context_for(
            &services,
            CommandPayload::RunTask(payload),
            Cancellation::new(),
        );
        let (execution, events) = run_context(
            AtriumExecutor::with_runtime(runtime.clone()),
            context,
            &mut receiver,
        )
        .await;
        assert_eq!(execution.status, CommandResultStatus::Failed);
        let error = execution.error.as_ref().expect("error");
        assert_eq!(error.code, expected_code);
        assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
        let result = expect_run_result(&execution);
        let failure = result.failure.as_ref().expect("failure");
        assert_eq!(failure.reason, WireFailureReason::ConfigurationFailed);
        assert!(result.verify.is_none());
        assert!(has_signal(&events, "failure"));
    }
    let recorded = fake.recorded();
    assert!(recorded.sessions.is_empty());
    assert!(!env.worktree_path().exists());
    let task_branch = task_branch_name(TASK_ID).expect("branch");
    assert!(!env.branch_exists(&repo, &task_branch));
}

#[tokio::test]
async fn audit_task_is_read_only_and_skips_commit_verify_reviewer() {
    let env = TestEnv::new("audit");
    let repo = env.init_repo(PROJECT_ID);
    let base = env.head_of(&repo, "dev");
    let fake = Arc::new(FakeRuntime::with_scripts(vec![FakeScript::success(
        r#"{"schema_version":1,"summary":"Audit report: no issues found.","scope":{"description":"Full repository read-only audit","paths":["src/"]},"findings":[]}"#,
    )]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let services = env.services();
    let payload = run_task_payload_with(
        None,
        TaskKind::Audit,
        "Audit repository",
        &reviewer_template_text(),
    );
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(
        AtriumExecutor::with_runtime(runtime),
        context,
        &mut receiver,
    )
    .await;
    assert_eq!(execution.status, CommandResultStatus::Succeeded);
    let result = expect_run_result(&execution);
    assert_eq!(result.base_commit.as_deref(), Some(base.as_str()));
    assert_eq!(result.head_commit.as_deref(), Some(base.as_str()));
    assert!(result.commits.is_empty());
    assert!(result.changed_files.is_empty());
    assert!(result.verify.is_none());
    assert!(result.reviewer.is_none());
    assert!(result.failure.is_none());
    assert!(result.agent.is_some());
    assert!(
        result
            .summary
            .as_deref()
            .is_some_and(|summary| summary.contains("Audit report"))
    );
    assert_eq!(fake.recorded().sessions.len(), 1);
    assert!(!env.worktree_path().exists());

    // Audit agent modifying the worktree is rejected as read-only violation.
    let env2 = TestEnv::new("audit-modified");
    let _repo2 = env2.init_repo(PROJECT_ID);
    let fake2 = Arc::new(FakeRuntime::new(
        FakeScript::success(
            r#"{"schema_version":1,"summary":"Audit done but edited files.","scope":{"description":"Full repository read-only audit","paths":["src/"]},"findings":[]}"#,
        )
        .with_file_edit("src/lib.rs", "modified\n"),
    ));
    let runtime2: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake2) as Arc<dyn OpenCodeRuntime>;
    let services2 = env2.services();
    let payload2 = run_task_payload_with(
        None,
        TaskKind::Audit,
        "Audit repository",
        &reviewer_template_text(),
    );
    let (context2, mut receiver2) = context_for(
        &services2,
        CommandPayload::RunTask(payload2),
        Cancellation::new(),
    );
    let (execution2, _events2) = run_context(
        AtriumExecutor::with_runtime(runtime2),
        context2,
        &mut receiver2,
    )
    .await;
    assert_eq!(execution2.status, CommandResultStatus::Failed);
    let error = execution2.error.as_ref().expect("error");
    assert_eq!(error.code, "audit_worktree_modified");
    assert_eq!(error.classification, ProtocolFailureClass::Task);
    let result2 = expect_run_result(&execution2);
    assert_eq!(
        result2.failure.as_ref().map(|f| f.reason),
        Some(WireFailureReason::VerifyDirtyTree)
    );
    assert!(result2.dirty_tree);
    assert!(env2.worktree_path().exists());
    assert!(env2.worktree_path().join("src/lib.rs").exists());
}

#[tokio::test]
async fn fake_opencode_http_server_runs_agent_and_reviewer_sessions() {
    let mut server_config = FakeServerConfig::default();
    server_config.summary = approve_json();
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start fake OpenCode server");
    let base_url = server.base_url().to_owned();
    let executor = AtriumExecutor::new(Arc::new(
        move |config: &OpenCodeConfig,
              _runner: &CommandRunner|
              -> OpenCodeResult<Arc<dyn OpenCodeRuntime>> {
            let mut config = config.clone();
            config.process = None;
            config.base_url = base_url.clone();
            let client = OpenCodeClient::new(config)?;
            Ok(Arc::new(client) as Arc<dyn OpenCodeRuntime>)
        },
    ));
    let env = TestEnv::new("fake-http");
    let repo = env.init_repo(PROJECT_ID);
    let base = env.head_of(&repo, "dev");
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Succeeded);
    let result = expect_run_result(&execution);
    assert_eq!(result.base_commit.as_deref(), Some(base.as_str()));
    assert_eq!(result.head_commit.as_deref(), Some(base.as_str()));
    assert!(result.changed_files.is_empty());
    let agent = result.agent.as_ref().expect("agent stats");
    assert_eq!(agent.session_id.as_deref(), Some("ses_fake_1"));
    assert_eq!(agent.model.as_deref(), Some("anthropic/claude-test"));
    assert_eq!(agent.usage.input_tokens, 120);
    assert_eq!(agent.usage.output_tokens, 45);
    assert_eq!(agent.usage.cost_micros, 12_500);
    let reviewer = result.reviewer.as_ref().expect("reviewer outcome");
    assert_eq!(reviewer.verdict, Some(ReviewVerdict::Approve));
    assert_eq!(reviewer.session_id.as_deref(), Some("ses_fake_1"));
    let requests = server.requests();
    let prompt_requests = requests
        .iter()
        .filter(|request| request.path.ends_with("/prompt"))
        .count();
    assert_eq!(
        prompt_requests, 2,
        "agent and reviewer prompts should be sent"
    );
    let first_prompt = server
        .request_body_ending_with("/prompt")
        .expect("agent prompt body");
    assert!(first_prompt.contains("Work on the task inside the prepared worktree."));
    assert!(!env.worktree_path().exists());
}

#[tokio::test]
async fn escalated_model_override_is_used_for_agent_session_only() {
    let env = TestEnv::new("model-override");
    let _repo = env.init_repo(PROJECT_ID);
    let mut agent_script = FakeScript::success("Implemented the escalated fix.")
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    agent_script.model = Some("anthropic/claude-opus-4".to_owned());
    let mut reviewer_script = FakeScript::success(approve_json());
    reviewer_script.model = Some("anthropic/claude-haiku-4".to_owned());
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let executor = AtriumExecutor::with_runtime(runtime);
    let services = env.services();
    let mut payload = run_task_payload(Some(&verify_ok_command()));
    payload.task.model = Some("anthropic/claude-opus-4".to_owned());
    payload.implementation = Some(atrium_contracts::worker::RunTaskAgentConfig {
        role_key: Some("programmer".to_owned()),
        agent_id: None,
        agent_name: Some("programmer".to_owned()),
        model: Some("anthropic/claude-sonnet-4".to_owned()),
        model_source: Some(atrium_contracts::worker::RunTaskModelSource::Role),
    });
    payload.reviewer = Some(atrium_contracts::worker::RunTaskAgentConfig {
        role_key: Some("reviewer".to_owned()),
        agent_id: None,
        agent_name: Some("reviewer".to_owned()),
        model: Some("anthropic/claude-haiku-4".to_owned()),
        model_source: Some(atrium_contracts::worker::RunTaskModelSource::Role),
    });
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Succeeded);
    let recorded = fake.recorded();
    assert_eq!(recorded.sessions.len(), 2);
    assert_eq!(
        recorded.sessions[0].model.as_deref(),
        Some("anthropic/claude-opus-4"),
        "escalated model must override the configured implementation model"
    );
    assert_eq!(
        recorded.sessions[1].model.as_deref(),
        Some("anthropic/claude-haiku-4"),
        "reviewer must keep its independent configured model"
    );
}

#[tokio::test]
async fn escalated_model_override_does_not_fall_back_when_implementation_model_omitted() {
    let env = TestEnv::new("model-override-omitted");
    let _repo = env.init_repo(PROJECT_ID);
    let mut agent_script = FakeScript::success("Implemented the escalated fix.")
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    agent_script.model = Some("anthropic/claude-opus-4".to_owned());
    let mut reviewer_script = FakeScript::success(approve_json());
    reviewer_script.model = Some("acme/reviewer-runtime-default".to_owned());
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
    let executor = AtriumExecutor::with_runtime(runtime);
    let services = env.services();
    let mut payload = run_task_payload(Some(&verify_ok_command()));
    payload.task.model = Some("anthropic/claude-opus-4".to_owned());
    payload.implementation = Some(atrium_contracts::worker::RunTaskAgentConfig {
        role_key: Some("programmer".to_owned()),
        agent_id: None,
        agent_name: Some("programmer".to_owned()),
        model: None,
        model_source: Some(atrium_contracts::worker::RunTaskModelSource::WorkerDefault),
    });
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Succeeded);
    let recorded = fake.recorded();
    assert_eq!(recorded.sessions.len(), 2);
    assert_eq!(
        recorded.sessions[0].model.as_deref(),
        Some("anthropic/claude-opus-4"),
        "omitted implementation/role/worker-default model must not replace escalated model"
    );
    assert_eq!(recorded.sessions[1].model, None);
}

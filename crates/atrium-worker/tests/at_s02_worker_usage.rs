//! AT-S02 worker tests: actual usage metadata includes the reviewer phase, preserves explicit
//! zero pricing separately from missing usage values, and keeps accumulated agent/reviewer usage
//! when a command is cancelled after sessions already executed.

#![allow(clippy::too_many_lines)]

#[path = "p2_06_worker_support/mod.rs"]
mod support;

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use atrium_contracts::worker::{
    CommandPayload, CommandResultPayload, CommandResultStatus, RunTaskResult,
};
use atrium_worker::exec::CancelToken;
use atrium_worker::executor::AtriumExecutor;
use atrium_worker::opencode::{
    BoxFuture, CreateSessionRequest, EventCallback, EventMode, FakeOpenCodeServer, FakeRuntime,
    FakeScript, FakeServerConfig, FakeUsageEvent, FakeUsageEventFormat, OpenCodeClient,
    OpenCodeConfig, OpenCodeError, OpenCodeResult, OpenCodeRuntime, RuntimeHealth, RuntimeScope,
    SessionInfo, SessionOutcome, SessionStats, StreamOptions, StreamOutcome, TranscriptSummary,
};
use atrium_worker::runtime::{
    Cancellation, CommandCancelReason, CommandExecutionResult, PhaseAuthorizationError,
    PhaseBudgetGate,
};
use serde_json::Value;

use support::*;

fn run_result(execution: &CommandExecutionResult) -> &RunTaskResult {
    match execution.result.as_ref() {
        Some(CommandResultPayload::RunTask(result)) => result,
        other => panic!("expected run_task result, got {other:?}"),
    }
}

#[tokio::test]
async fn worker_usage_metadata_includes_reviewer_and_keeps_zero_known() {
    let env = TestEnv::new("s02-reviewer-usage");
    let repo = env.init_repo(PROJECT_ID);
    let _ = env.head_of(&repo, "dev");
    let agent_script = FakeScript::success("Implemented.")
        .with_usage(100, 20, 0)
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let reviewer_script = FakeScript::success(approve_json()).with_usage(30, 10, 0);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let executor = AtriumExecutor::with_runtime(fake);
    let services = env.services();
    let payload = run_task_payload(Some(&verify_ok_command()));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Succeeded);
    // Envelope usage aggregates agent + reviewer; explicit zero cost stays 0.
    let usage = execution.usage.expect("aggregate usage");
    assert_eq!(usage.input_tokens, 130);
    assert_eq!(usage.output_tokens, 30);
    assert_eq!(usage.cost_micros, 0);

    let result = run_result(&execution);
    let agent = result.agent.as_ref().expect("agent stats");
    assert_eq!(agent.usage.input_tokens, 100);
    assert_eq!(agent.usage.output_tokens, 20);
    let ai_usage = agent
        .stats
        .get("ai_usage")
        .and_then(Value::as_object)
        .expect("ai_usage metadata");
    let agent_phase = ai_usage.get("agent").expect("agent phase");
    assert_eq!(agent_phase["input_tokens"], 100);
    assert_eq!(agent_phase["output_tokens"], 20);
    assert_eq!(agent_phase["cost_micros"], 0);
    assert_eq!(agent_phase["cost_known"], true);
    assert_eq!(agent_phase["tokens_known"], true);
    let reviewer_phase = ai_usage.get("reviewer").expect("reviewer phase");
    assert_eq!(reviewer_phase["input_tokens"], 30);
    assert_eq!(reviewer_phase["output_tokens"], 10);
    assert_eq!(reviewer_phase["cost_micros"], 0);
    assert_eq!(reviewer_phase["cost_known"], true);
    assert_eq!(reviewer_phase["tokens_known"], true);
}

#[tokio::test]
async fn worker_usage_metadata_keeps_missing_cost_unknown_and_zero_known() {
    let env = TestEnv::new("s02-missing-cost");
    let repo = env.init_repo(PROJECT_ID);
    let _ = env.head_of(&repo, "dev");
    let agent_script = FakeScript::success("Implemented.")
        .with_usage(100, 20, 0)
        .with_unknown_cost()
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let reviewer_script = FakeScript::success(approve_json()).with_usage(30, 10, 0);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let executor = AtriumExecutor::with_runtime(fake);
    let services = env.services();
    let payload = run_task_payload(Some(&verify_ok_command()));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Succeeded);
    let result = run_result(&execution);
    let agent = result.agent.as_ref().expect("agent stats");
    let ai_usage = agent
        .stats
        .get("ai_usage")
        .and_then(Value::as_object)
        .expect("ai_usage metadata");
    let agent_phase = ai_usage.get("agent").expect("agent phase");
    assert_eq!(agent_phase["input_tokens"], 100);
    assert_eq!(agent_phase["output_tokens"], 20);
    assert!(agent_phase["cost_micros"].is_null());
    assert_eq!(agent_phase["cost_known"], false);
    assert_eq!(agent_phase["tokens_known"], true);
    let reviewer_phase = ai_usage.get("reviewer").expect("reviewer phase");
    assert_eq!(reviewer_phase["cost_micros"], 0);
    assert_eq!(reviewer_phase["cost_known"], true);
    assert_eq!(reviewer_phase["tokens_known"], true);
}

#[tokio::test]
async fn worker_usage_metadata_preserves_partial_tokens_without_fabricating_missing_values() {
    let env = TestEnv::new("s02-partial-tokens");
    let repo = env.init_repo(PROJECT_ID);
    let _ = env.head_of(&repo, "dev");
    let agent_script = FakeScript::success("Implemented.")
        .with_partial_usage(Some(100), None, Some(60))
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let reviewer_script = FakeScript::success(approve_json()).with_usage(30, 10, 30);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let executor = AtriumExecutor::with_runtime(fake);
    let services = env.services();
    let payload = run_task_payload(Some(&verify_ok_command()));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Succeeded);
    let result = run_result(&execution);
    let agent = result.agent.as_ref().expect("agent stats");
    let ai_usage = agent
        .stats
        .get("ai_usage")
        .and_then(Value::as_object)
        .expect("ai_usage metadata");
    let agent_phase = ai_usage.get("agent").expect("agent phase");
    assert_eq!(agent_phase["input_tokens"], 100);
    assert!(agent_phase["output_tokens"].is_null());
    assert_eq!(agent_phase["cost_micros"], 60);
    assert_eq!(agent_phase["cost_known"], true);
    assert_eq!(agent_phase["tokens_known"], false);
    assert_eq!(agent_phase["input_tokens_known"], true);
    assert_eq!(agent_phase["output_tokens_known"], false);
    let reviewer_phase = ai_usage.get("reviewer").expect("reviewer phase");
    assert_eq!(reviewer_phase["input_tokens"], 30);
    assert_eq!(reviewer_phase["output_tokens"], 10);
    assert_eq!(reviewer_phase["tokens_known"], true);
}

#[tokio::test]
async fn worker_usage_falls_back_to_streamed_usage_when_stats_fields_are_missing() {
    let env = TestEnv::new("s02-streamed-usage-missing-stats");
    let repo = env.init_repo(PROJECT_ID);
    let _ = env.head_of(&repo, "dev");
    // Final stats are present but contain no usage fields. Repeated identical usage events must
    // be retained once (latest snapshot, never summed), and the reviewer stats stay authoritative.
    let agent_script = FakeScript::success("Implemented.")
        .with_partial_usage(None, None, None)
        .with_usage_event(100, 20, 60)
        .with_usage_event(100, 20, 60)
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let reviewer_script = FakeScript::success(approve_json()).with_usage(30, 10, 30);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let executor = AtriumExecutor::with_runtime(fake);
    let services = env.services();
    let payload = run_task_payload(Some(&verify_ok_command()));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Succeeded);
    let usage = execution.usage.expect("aggregate usage");
    assert_eq!(usage.input_tokens, 130);
    assert_eq!(usage.output_tokens, 30);
    assert_eq!(usage.cost_micros, 90);
    let result = run_result(&execution);
    let agent = result.agent.as_ref().expect("agent stats");
    assert_eq!(agent.usage.input_tokens, 100);
    assert_eq!(agent.usage.output_tokens, 20);
    assert_eq!(agent.usage.cost_micros, 60);
    let ai_usage = agent
        .stats
        .get("ai_usage")
        .and_then(Value::as_object)
        .expect("ai_usage metadata");
    let agent_phase = ai_usage.get("agent").expect("agent phase");
    assert_eq!(agent_phase["input_tokens"], 100);
    assert_eq!(agent_phase["output_tokens"], 20);
    assert_eq!(agent_phase["cost_micros"], 60);
    assert_eq!(agent_phase["cost_known"], true);
    assert_eq!(agent_phase["tokens_known"], true);
    let reviewer_phase = ai_usage.get("reviewer").expect("reviewer phase");
    assert_eq!(reviewer_phase["input_tokens"], 30);
    assert_eq!(reviewer_phase["output_tokens"], 10);
    assert_eq!(reviewer_phase["cost_micros"], 30);
}

#[tokio::test]
async fn worker_usage_falls_back_to_streamed_usage_when_stats_call_fails() {
    let env = TestEnv::new("s02-streamed-usage-failed-stats");
    let repo = env.init_repo(PROJECT_ID);
    let _ = env.head_of(&repo, "dev");
    // Stream and transcript succeed, then the stats fetch fails. The completed run must not fail
    // or lose usage observed on the stream; reviewer stats still merge normally.
    let agent_script = FakeScript::success("Implemented.")
        .with_stats_error(OpenCodeError::protocol(
            "fake stats",
            "stats endpoint failed",
        ))
        .with_usage_event(100, 20, 60)
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let reviewer_script = FakeScript::success(approve_json()).with_usage(30, 10, 30);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let executor = AtriumExecutor::with_runtime(fake);
    let services = env.services();
    let payload = run_task_payload(Some(&verify_ok_command()));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Succeeded);
    let usage = execution.usage.expect("aggregate usage");
    assert_eq!(usage.input_tokens, 130);
    assert_eq!(usage.output_tokens, 30);
    assert_eq!(usage.cost_micros, 90);
    let result = run_result(&execution);
    let agent = result.agent.as_ref().expect("agent stats");
    let ai_usage = agent
        .stats
        .get("ai_usage")
        .and_then(Value::as_object)
        .expect("ai_usage metadata");
    let agent_phase = ai_usage.get("agent").expect("agent phase");
    assert_eq!(agent_phase["input_tokens"], 100);
    assert_eq!(agent_phase["output_tokens"], 20);
    assert_eq!(agent_phase["cost_micros"], 60);
    assert_eq!(agent_phase["cost_known"], true);
    assert_eq!(agent_phase["tokens_known"], true);
    let reviewer_phase = ai_usage.get("reviewer").expect("reviewer phase");
    assert_eq!(reviewer_phase["input_tokens"], 30);
    assert_eq!(reviewer_phase["output_tokens"], 10);
    assert_eq!(reviewer_phase["cost_micros"], 30);
}

#[tokio::test]
async fn worker_usage_prefers_complete_cumulative_snapshot_over_incomplete_step_coverage() {
    let env = TestEnv::new("s02-incomplete-step-coverage");
    let repo = env.init_repo(PROJECT_ID);
    let _ = env.head_of(&repo, "dev");
    // Only step-1 reported a per-step event while final stats fields are missing; the cumulative
    // session snapshot covers both billed steps and must be used once without double counting.
    let agent_script = FakeScript::success("Implemented.")
        .with_partial_usage(None, None, None)
        .with_step_usage_event("agent-step-1", 100, 20, 60)
        .with_usage_event(140, 30, 90)
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let reviewer_script = FakeScript::success(approve_json()).with_usage(30, 10, 0);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let executor = AtriumExecutor::with_runtime(fake);
    let services = env.services();
    let payload = run_task_payload(Some(&verify_ok_command()));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Succeeded);
    let usage = execution.usage.expect("aggregate usage");
    assert_eq!(usage.input_tokens, 170);
    assert_eq!(usage.output_tokens, 40);
    assert_eq!(usage.cost_micros, 90);
    let result = run_result(&execution);
    let agent = result.agent.as_ref().expect("agent stats");
    let ai_usage = agent
        .stats
        .get("ai_usage")
        .and_then(Value::as_object)
        .expect("ai_usage metadata");
    let agent_phase = ai_usage.get("agent").expect("agent phase");
    assert_eq!(agent_phase["input_tokens"], 140);
    assert_eq!(agent_phase["output_tokens"], 30);
    assert_eq!(agent_phase["cost_micros"], 90);
    assert_eq!(agent_phase["cost_known"], true);
    assert_eq!(agent_phase["tokens_known"], true);
    let reviewer_phase = ai_usage.get("reviewer").expect("reviewer phase");
    assert_eq!(reviewer_phase["cost_micros"], 0);
    assert_eq!(reviewer_phase["cost_known"], true);
}

#[tokio::test]
async fn worker_mixed_partial_steps_keep_agent_subtotals_with_incomplete_flags() {
    let env = TestEnv::new("s02-mixed-partial-steps");
    let repo = env.init_repo(PROJECT_ID);
    let _ = env.head_of(&repo, "dev");
    // Distinct billed steps report complementary partial counters: step-1 has input+output but no
    // cost, step-2 has input+cost but no output. Final stats fields are missing, so the known
    // subtotals must survive as 140/20/30 with input complete but output/cost incomplete; repeated
    // identical step events and a cumulative snapshot must not double count or upgrade the
    // incomplete counters. Reviewer reports explicit known zero cost.
    let agent_script = FakeScript::success("Implemented.")
        .with_partial_usage(None, None, None)
        .with_partial_step_usage_event("agent-step-1", Some(100), Some(20), None)
        .with_partial_step_usage_event("agent-step-1", Some(100), Some(20), None)
        .with_partial_step_usage_event("agent-step-2", Some(40), None, Some(30))
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let reviewer_script = FakeScript::success(approve_json()).with_usage(30, 10, 0);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let executor = AtriumExecutor::with_runtime(fake);
    let services = env.services();
    let payload = run_task_payload(Some(&verify_ok_command()));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Succeeded);
    let usage = execution.usage.expect("aggregate usage");
    assert_eq!(
        (usage.input_tokens, usage.output_tokens, usage.cost_micros),
        (170, 30, 30),
        "known agent subtotals 140/20/30 plus reviewer 30/10/0"
    );
    let result = run_result(&execution);
    let agent = result.agent.as_ref().expect("agent stats");
    assert_eq!(
        (
            agent.usage.input_tokens,
            agent.usage.output_tokens,
            agent.usage.cost_micros
        ),
        (140, 20, 30)
    );
    let ai_usage = agent
        .stats
        .get("ai_usage")
        .and_then(Value::as_object)
        .expect("ai_usage metadata");
    let agent_phase = ai_usage.get("agent").expect("agent phase");
    assert_eq!(agent_phase["input_tokens"], 140);
    assert_eq!(agent_phase["output_tokens"], 20);
    assert_eq!(agent_phase["cost_micros"], 30);
    assert_eq!(agent_phase["tokens_known"], false);
    assert_eq!(agent_phase["cost_known"], false);
    let reviewer_phase = ai_usage.get("reviewer").expect("reviewer phase");
    assert_eq!(reviewer_phase["input_tokens"], 30);
    assert_eq!(reviewer_phase["output_tokens"], 10);
    assert_eq!(reviewer_phase["cost_micros"], 0);
    assert_eq!(reviewer_phase["tokens_known"], true);
    assert_eq!(reviewer_phase["cost_known"], true);
}

/// Controlled transcript, stats and cancellation failures at review session boundaries.
struct ReviewTestRuntime {
    inner: FakeRuntime,
    lose_lease_on_stop: Option<(Cancellation, bool)>,
    hold_lock_on_stop: Option<std::path::PathBuf>,
    unconfirmed_stop: bool,
    cancel_after_first: Option<Cancellation>,
    cancel_during_correction: Option<Cancellation>,
    stop_calls: AtomicUsize,
    review_limits: std::sync::Mutex<Vec<Duration>>,
    correction_stalled: tokio::sync::Notify,
    missing_terminal: bool,
    stats_outcome: Option<SessionOutcome>,
}

impl ReviewTestRuntime {
    fn new(inner: FakeRuntime, cancel_after_first: Option<Cancellation>) -> Self {
        Self {
            inner,
            lose_lease_on_stop: None,
            hold_lock_on_stop: None,
            unconfirmed_stop: false,
            cancel_after_first,
            cancel_during_correction: None,
            stop_calls: AtomicUsize::new(0),
            review_limits: std::sync::Mutex::new(Vec::new()),
            correction_stalled: tokio::sync::Notify::new(),
            missing_terminal: false,
            stats_outcome: None,
        }
    }
}

impl OpenCodeRuntime for ReviewTestRuntime {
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
        session_id: &'a str,
        options: StreamOptions,
        cancel: CancelToken,
        on_event: EventCallback<'a>,
    ) -> BoxFuture<'a, OpenCodeResult<StreamOutcome>> {
        if self.stop_calls.load(Ordering::SeqCst) != 0 {
            self.review_limits
                .lock()
                .unwrap()
                .push(options.timeout.expect("reviewer deadline"));
        }
        self.inner.stream(session_id, options, cancel, on_event)
    }

    fn abort<'a>(&'a self, session_id: &'a str) -> BoxFuture<'a, OpenCodeResult<()>> {
        self.inner.abort(session_id)
    }

    fn transcript<'a>(
        &'a self,
        session_id: &'a str,
        cancel: CancelToken,
    ) -> BoxFuture<'a, OpenCodeResult<TranscriptSummary>> {
        if self.missing_terminal && self.stop_calls.load(Ordering::SeqCst) == 1 {
            return Box::pin(async move {
                let mut transcript = self.inner.transcript(session_id, cancel).await?;
                transcript.outcome = None;
                Ok(transcript)
            });
        }
        if self.cancel_after_first.is_none() && self.stop_calls.load(Ordering::SeqCst) == 2 {
            if let Some(cancel) = &self.cancel_during_correction {
                cancel.cancel(CommandCancelReason::ServerRequested);
            }
            // A stalled transcript must be bounded by the same deadline as the first review.
            self.correction_stalled.notify_one();
            return Box::pin(std::future::pending());
        }
        self.inner.transcript(session_id, cancel)
    }

    fn stats<'a>(
        &'a self,
        session_id: &'a str,
        cancel: CancelToken,
    ) -> BoxFuture<'a, OpenCodeResult<SessionStats>> {
        if let Some(outcome) = self.stats_outcome
            && self.stop_calls.load(Ordering::SeqCst) == 1
        {
            return Box::pin(async move {
                let mut stats = self.inner.stats(session_id, cancel).await?;
                stats.outcome = Some(outcome);
                Ok(stats)
            });
        }
        self.inner.stats(session_id, cancel)
    }

    fn stop(&self) -> BoxFuture<'_, OpenCodeResult<()>> {
        Box::pin(async move {
            let result = self.inner.stop().await;
            let call = self.stop_calls.fetch_add(1, Ordering::SeqCst) + 1;
            if let Some(path) = &self.hold_lock_on_stop {
                std::fs::File::create_new(path).unwrap();
            }
            if let Some((cancellation, stopped)) = &self.lose_lease_on_stop {
                cancellation.cancel(CommandCancelReason::LeaseLost);
                if !stopped {
                    return Err(OpenCodeError::timeout("stop", Duration::from_secs(3)));
                }
            }
            if call == 2
                && let Some(cancellation) = &self.cancel_after_first
            {
                cancellation.cancel(CommandCancelReason::ServerRequested);
            }
            result
        })
    }

    fn stop_and_confirm(&self) -> BoxFuture<'_, bool> {
        Box::pin(async move { self.stop().await.is_ok() && !self.unconfirmed_stop })
    }
}

#[tokio::test]
async fn pinned_review_returns_usage_while_git_is_waiting_for_the_repository_lock() {
    pinned_review_lock_race(false, false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pinned_review_returns_usage_when_lease_expires_during_normal_cleanup() {
    pinned_review_lock_race(true, false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pinned_review_rechecks_ownership_after_losing_lease_during_normal_cleanup() {
    pinned_review_lock_race(true, true).await;
}

async fn pinned_review_lock_race(during_cleanup: bool, move_base: bool) {
    let env = TestEnv::new("pin-usage-lock");
    let repo = env.init_repo(PROJECT_ID);
    let branch = atrium_worker::worktree::task_branch_name(TASK_ID).unwrap();
    env.fixture_git_ok(&repo, &["checkout", "-b", &branch]);
    let head = env.commit_file(&repo, "feature.txt", "ready\n", "prepared");
    env.fixture_git_ok(&repo, &["checkout", "dev"]);
    let services = env.services();
    let locks = services
        .worktree()
        .lock_paths(PROJECT_ID, TASK_ID, &branch)
        .unwrap();
    let lock = if during_cleanup {
        &locks.task_lock
    } else {
        &locks.repo_lock
    };
    let cancellation = Cancellation::new();
    let mut runtime = ReviewTestRuntime::new(
        FakeRuntime::new(FakeScript::success(approve_json()).with_usage(12, 4, 17)),
        None,
    );
    runtime.hold_lock_on_stop = Some(lock.clone());
    if !during_cleanup {
        runtime.lose_lease_on_stop = Some((cancellation.clone(), true));
    }
    let runtime = Arc::new(runtime);
    let reviewer = runtime.clone();
    let mut payload = run_task_payload(Some(&verify_ok_command()));
    payload.verify_existing_sha = Some(head.clone());
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        cancellation.clone(),
    );
    let owner = tokio::spawn(async move {
        run_context(
            AtriumExecutor::with_runtime(reviewer),
            context,
            &mut receiver,
        )
        .await
    });
    let owner_status = owner.abort_handle();
    let repo_lock = locks.repo_lock.clone();
    let task_lock = locks.task_lock.clone();
    // Observe real lock acquisition independently of Tokio's timer driver.
    // Synchronous cleanup can otherwise stall the observer itself.
    let delivered = tokio::task::spawn_blocking(move || {
        let started = std::time::Instant::now();
        if during_cleanup {
            while runtime.stop_calls.load(Ordering::SeqCst) != 1
                || !task_lock.exists()
                || !repo_lock.exists()
            {
                assert!(
                    !owner_status.is_finished() && started.elapsed() < Duration::from_secs(60),
                    "did not enter normal cleanup"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
            cancellation.cancel(CommandCancelReason::LeaseLost);
        }
        while !cancellation.is_cancelled() {
            assert!(started.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(10));
        }
        let lost = std::time::Instant::now();
        while !owner_status.is_finished() && lost.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(10));
        }
        owner_status.is_finished()
    })
    .await
    .unwrap();
    let protected = services.active_worktrees().is_active(&env.worktree_path());
    let still_checked_out = env.worktree_path().exists();
    if move_base {
        env.commit_file(&repo, "other.txt", "moved\n", "another change");
    }
    std::fs::remove_file(lock).unwrap();
    let (execution, _) = owner.await.unwrap();
    assert!(
        delivered,
        "reporting reviewer usage was blocked on Git cleanup"
    );
    assert_eq!(execution.status, CommandResultStatus::Cancelled);
    assert_eq!(execution.usage.unwrap().cost_micros, 17);
    assert!(protected && still_checked_out);
    wait_for_pin_cleanup(&env, &services).await;
    assert_eq!(env.worktree_path().exists(), move_base);
    assert_eq!(env.head_of(&repo, &branch), head);
}

async fn wait_for_pin_cleanup(env: &TestEnv, services: &atrium_worker::runtime::WorkerServices) {
    tokio::time::timeout(Duration::from_secs(15), async {
        while services.active_worktrees().is_active(&env.worktree_path()) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("cleanup did not release its checkout guard");
}

#[tokio::test]
async fn pinned_review_preserves_checkout_if_normal_stop_cannot_be_confirmed() {
    pinned_review_unconfirmed(approve_json()).await;
}

#[tokio::test]
async fn pinned_review_does_not_pay_for_correction_when_stop_is_unconfirmed() {
    pinned_review_unconfirmed("**Approve**".to_owned()).await;
}

async fn pinned_review_unconfirmed(verdict: String) {
    let env = TestEnv::new("pin-unconfirmed");
    let repo = env.init_repo(PROJECT_ID);
    let branch = atrium_worker::worktree::task_branch_name(TASK_ID).unwrap();
    env.fixture_git_ok(&repo, &["checkout", "-b", &branch]);
    let head = env.commit_file(&repo, "feature.txt", "ready\n", "prepared");
    env.fixture_git_ok(&repo, &["checkout", "dev"]);
    let mut runtime = ReviewTestRuntime::new(
        FakeRuntime::with_scripts(vec![
            FakeScript::success(verdict).with_usage(12, 4, 17),
            FakeScript::success(approve_json()).with_usage(10, 3, 5),
        ]),
        None,
    );
    runtime.unconfirmed_stop = true;
    let runtime = Arc::new(runtime);
    let mut payload = run_task_payload(Some(&verify_ok_command()));
    payload.verify_existing_sha = Some(head.clone());
    let (context, mut receiver) = context_for(
        &env.services(),
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _) = run_context(
        AtriumExecutor::with_runtime(runtime.clone()),
        context,
        &mut receiver,
    )
    .await;
    assert_eq!(runtime.inner.recorded().prompts.len(), 1);
    assert_eq!(runtime.stop_calls.load(Ordering::SeqCst), 1);
    assert_eq!(execution.usage.unwrap().cost_micros, 17);
    assert!(env.worktree_path().exists());
    assert_eq!(execution.status, CommandResultStatus::Failed);
    assert!(
        run_result(&execution)
            .reviewer
            .as_ref()
            .unwrap()
            .verdict
            .is_none()
    );
    assert_eq!(execution.error.unwrap().code, "worktree_cleanup_failed");
    assert_eq!(env.head_of(&repo, &branch), head);
}

#[tokio::test]
async fn pinned_review_can_retry_after_managed_reviewer_exits_before_health() {
    use atrium_worker::exec::{CommandRunner, ExecPolicy};
    use atrium_worker::opencode::OpenCodeProcessConfig;

    let env = TestEnv::new("pin-exit");
    let repo = env.init_repo(PROJECT_ID);
    let base = env.head_of(&repo, "dev");
    let branch = atrium_worker::worktree::task_branch_name(TASK_ID).unwrap();
    env.fixture_git_ok(&repo, &["checkout", "-b", &branch]);
    let head = env.commit_file(&repo, "feature.txt", "ready\n", "prepared");
    env.fixture_git_ok(&repo, &["checkout", "dev"]);
    let services = env.services();
    let mut payload = run_task_payload(Some(&verify_ok_command()));
    payload.verify_existing_sha = Some(head.clone());
    let policy = ExecPolicy::builder()
        .allowed_root(&env.root)
        .run_root(&env.tmp_root)
        .path_dir(&env.git_dir)
        .build()
        .unwrap();
    // The real child exits without serving health. Keep the port local and
    // reserved so a different process cannot satisfy the health request.
    let health = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = health.local_addr().unwrap();
    let config =
        OpenCodeConfig::new(format!("http://{address}")).with_process(OpenCodeProcessConfig {
            program: env
                .git_exe
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .to_owned(),
            args: vec!["--version".to_owned()],
            port: address.port(),
            startup_timeout: Duration::from_secs(8),
            ..OpenCodeProcessConfig::default()
        });
    let client =
        OpenCodeClient::with_runner(config, CommandRunner::with_direct_sandbox(policy)).unwrap();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload.clone()),
        Cancellation::new(),
    );
    let (failed, _) = run_context(
        AtriumExecutor::with_runtime(Arc::new(client)),
        context,
        &mut receiver,
    )
    .await;
    assert_eq!(failed.status, CommandResultStatus::Failed);
    let error = failed.error.unwrap();
    assert!(
        error.message.contains("exited before becoming healthy"),
        "{error:?}"
    );
    assert!(failed.usage.is_none());
    assert!(
        !env.worktree_path().exists(),
        "reaped startup stranded a checkout"
    );
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let healthy = FakeRuntime::new(FakeScript::success(approve_json()).with_usage(12, 4, 17));
    let (retried, _) = run_context(
        AtriumExecutor::with_runtime(Arc::new(healthy)),
        context,
        &mut receiver,
    )
    .await;
    assert_eq!(retried.status, CommandResultStatus::Succeeded);
    assert_eq!(retried.usage.unwrap().cost_micros, 17);
    assert!(!env.worktree_path().exists());
    assert_eq!(env.head_of(&repo, "dev"), base);
    assert_eq!(env.head_of(&repo, &branch), head);
}

#[tokio::test]
async fn pinned_review_lease_loss_preserves_usage_and_releases_only_after_confirmed_stop() {
    for stopped in [false, true] {
        let env = TestEnv::new("pin-drain");
        let repo = env.init_repo(PROJECT_ID);
        let base = env.head_of(&repo, "dev");
        let branch = atrium_worker::worktree::task_branch_name(TASK_ID).unwrap();
        env.fixture_git_ok(&repo, &["checkout", "-b", &branch]);
        let head = env.commit_file(&repo, "feature.txt", "ready\n", "prepared");
        env.fixture_git_ok(&repo, &["checkout", "dev"]);
        let cancellation = Cancellation::new();
        let mut runtime = ReviewTestRuntime::new(
            FakeRuntime::new(FakeScript::success(approve_json()).with_usage(12, 4, 17)),
            None,
        );
        runtime.lose_lease_on_stop = Some((cancellation.clone(), stopped));
        let runtime = Arc::new(runtime);
        let mut payload = run_task_payload(Some(&verify_ok_command()));
        payload.verify_existing_sha = Some(head.clone());
        let services = env.services();
        let (context, mut receiver) =
            context_for(&services, CommandPayload::RunTask(payload), cancellation);
        let (execution, _) = run_context(
            AtriumExecutor::with_runtime(runtime.clone()),
            context,
            &mut receiver,
        )
        .await;
        assert_eq!(execution.status, CommandResultStatus::Cancelled);
        assert_eq!(execution.usage.unwrap().cost_micros, 17);
        assert_eq!(runtime.inner.recorded().prompts.len(), 1);
        assert_eq!(runtime.stop_calls.load(Ordering::SeqCst), 1);
        if stopped {
            wait_for_pin_cleanup(&env, &services).await;
        }
        assert_eq!(
            env.worktree_path().exists(),
            !stopped,
            "confirmed stop: {stopped}"
        );
        assert_eq!(env.head_of(&repo, &branch), head);
        assert_eq!(env.head_of(&repo, "dev"), base);
    }
}

#[tokio::test]
async fn worker_cancellation_after_agent_and_reviewer_preserves_accumulated_usage() {
    let env = TestEnv::new("s02-cancel-reviewer-usage");
    let repo = env.init_repo(PROJECT_ID);
    let _ = env.head_of(&repo, "dev");
    let agent_script = FakeScript::success("Implemented.")
        .with_usage(100, 20, 60)
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let reviewer_script = FakeScript::success(approve_json()).with_usage(30, 10, 30);
    let cancellation = Cancellation::new();
    let runtime = Arc::new(ReviewTestRuntime::new(
        FakeRuntime::with_scripts(vec![agent_script, reviewer_script]),
        Some(cancellation.clone()),
    ));
    let executor = AtriumExecutor::with_runtime(runtime);
    let services = env.services();
    let payload = run_task_payload(Some(&verify_ok_command()));
    let (context, mut receiver) =
        context_for(&services, CommandPayload::RunTask(payload), cancellation);
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Cancelled);
    assert_eq!(
        execution.error.as_ref().map(|error| error.code.as_str()),
        Some("cancelled")
    );
    let usage = execution.usage.expect("cancelled usage evidence");
    assert_eq!(usage.input_tokens, 130);
    assert_eq!(usage.output_tokens, 30);
    assert_eq!(usage.cost_micros, 90);

    let result = run_result(&execution);
    assert!(result.failure.is_none());
    let agent = result.agent.as_ref().expect("agent stats preserved");
    let ai_usage = agent
        .stats
        .get("ai_usage")
        .and_then(Value::as_object)
        .expect("ai_usage metadata");
    assert_eq!(ai_usage["agent"]["input_tokens"], 100);
    assert_eq!(ai_usage["agent"]["output_tokens"], 20);
    assert_eq!(ai_usage["agent"]["cost_micros"], 60);
    assert_eq!(ai_usage["agent"]["cost_known"], true);
    assert_eq!(ai_usage["reviewer"]["input_tokens"], 30);
    assert_eq!(ai_usage["reviewer"]["output_tokens"], 10);
    assert_eq!(ai_usage["reviewer"]["cost_micros"], 30);
    assert_eq!(ai_usage["reviewer"]["cost_known"], true);
    assert_eq!(ai_usage["reviewer"]["tokens_known"], true);
}

#[tokio::test]
async fn worker_usage_preserves_actual_usage_when_prompt_acknowledgement_fails() {
    let env = TestEnv::new("s02-prompt-ack-failed");
    let repo = env.init_repo(PROJECT_ID);
    let _ = env.head_of(&repo, "dev");
    // The prompt HTTP call failed (for example timed out after the provider accepted it) but the
    // session already recorded actual usage. The failed run must retain that usage instead of
    // dropping it to zero/unknown.
    let agent_script = FakeScript::success("Implemented.")
        .with_usage(100, 20, 60)
        .with_prompt_error(OpenCodeError::timeout(
            "prompt",
            std::time::Duration::from_secs(5),
        ));
    let fake = Arc::new(FakeRuntime::with_scripts(vec![agent_script]));
    let executor = AtriumExecutor::with_runtime(fake);
    let services = env.services();
    let payload = run_task_payload(Some(&verify_ok_command()));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let usage = execution
        .usage
        .expect("usage preserved after prompt ack failure");
    assert_eq!(usage.input_tokens, 100);
    assert_eq!(usage.output_tokens, 20);
    assert_eq!(usage.cost_micros, 60);
    let result = run_result(&execution);
    assert!(result.reviewer.is_none(), "reviewer must not run");
    let agent = result.agent.as_ref().expect("agent stats");
    let ai_usage = agent
        .stats
        .get("ai_usage")
        .and_then(Value::as_object)
        .expect("ai_usage metadata");
    let agent_phase = ai_usage.get("agent").expect("agent phase");
    assert_eq!(agent_phase["input_tokens"], 100);
    assert_eq!(agent_phase["output_tokens"], 20);
    assert_eq!(agent_phase["cost_micros"], 60);
    assert_eq!(agent_phase["cost_known"], true);
    assert_eq!(agent_phase["tokens_known"], true);
}

#[tokio::test]
async fn worker_usage_stays_unknown_when_prompt_ack_and_stats_both_fail() {
    let env = TestEnv::new("s02-prompt-ack-failed-no-stats");
    let repo = env.init_repo(PROJECT_ID);
    let _ = env.head_of(&repo, "dev");
    // Prompt ack fails and stats are unavailable too: the failed phase still emits an explicit
    // unknown-usage entry (never a fabricated known zero and never silently omitted).
    let agent_script = FakeScript::success("Implemented.")
        .with_prompt_error(OpenCodeError::timeout(
            "prompt",
            std::time::Duration::from_secs(5),
        ))
        .with_stats_error(OpenCodeError::protocol(
            "fake stats",
            "stats endpoint failed",
        ));
    let fake = Arc::new(FakeRuntime::with_scripts(vec![agent_script]));
    let executor = AtriumExecutor::with_runtime(fake);
    let services = env.services();
    let payload = run_task_payload(Some(&verify_ok_command()));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let result = run_result(&execution);
    let agent = result.agent.as_ref().expect("agent stats");
    let ai_usage = agent
        .stats
        .get("ai_usage")
        .and_then(Value::as_object)
        .expect("ai_usage metadata");
    let agent_phase = ai_usage.get("agent").expect("agent phase");
    assert!(agent_phase["input_tokens"].is_null());
    assert!(agent_phase["output_tokens"].is_null());
    assert!(agent_phase["cost_micros"].is_null());
    assert_eq!(agent_phase["cost_known"], false);
    assert_eq!(agent_phase["tokens_known"], false);
}

fn correction_scripts() -> Vec<FakeScript> {
    vec![
        FakeScript::success("Implemented.")
            .with_usage(23, 7, 45)
            .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n"),
        FakeScript::success("**Approve**").with_usage(11, 3, 5),
        FakeScript::success(approve_json()).with_usage(10, 4, 17),
    ]
}

#[tokio::test]
async fn incomplete_or_conflicting_review_completion_cannot_approve_or_request_a_correction() {
    for (name, stats) in [
        ("no-terminal", None),
        ("failed", Some(SessionOutcome::Failed)),
        ("interrupted", Some(SessionOutcome::Interrupted)),
    ] {
        let env = TestEnv::new(&format!("review-{name}"));
        let _repo = env.init_repo(PROJECT_ID);
        let mut scripts = correction_scripts();
        scripts[1] = FakeScript::success(approve_json()).with_usage(11, 3, 5);
        let mut fake = ReviewTestRuntime::new(FakeRuntime::with_scripts(scripts), None);
        fake.missing_terminal = stats.is_none();
        fake.stats_outcome = stats;
        let runtime = Arc::new(fake);
        let (context, mut receiver) = context_for(
            &env.services(),
            CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
            Cancellation::new(),
        );
        let (execution, _) = run_context(
            AtriumExecutor::with_runtime(runtime.clone()),
            context,
            &mut receiver,
        )
        .await;
        assert_eq!(execution.status, CommandResultStatus::Failed, "{name}");
        assert_eq!(runtime.inner.recorded().sessions.len(), 2);
        assert_eq!(execution.usage.unwrap().cost_micros, 50);
        assert!(
            run_result(&execution)
                .reviewer
                .as_ref()
                .unwrap()
                .verdict
                .is_none()
        );
    }
}

#[tokio::test]
async fn stalled_correction_transcript_obeys_original_review_deadline_and_retains_usage() {
    const LIMIT: Duration = Duration::from_secs(60);
    let env = TestEnv::new("review-stalled-correction");
    let _repo = env.init_repo(PROJECT_ID);
    let runtime = Arc::new(ReviewTestRuntime::new(
        FakeRuntime::with_scripts(correction_scripts()),
        None,
    ));
    let mut payload = run_task_payload(Some(&verify_ok_command()));
    // Let real Git finish its post-review inspection even on a busy Windows
    // host. Advance only the stalled transcript's timer, never the setup.
    payload.limits.reviewer_timeout_ms = u64::try_from(LIMIT.as_millis()).unwrap();
    let (context, mut receiver) = context_for(
        &env.services(),
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let mut run = Box::pin(run_context(
        AtriumExecutor::with_runtime(runtime.clone()),
        context,
        &mut receiver,
    ));
    tokio::select! {
        () = runtime.correction_stalled.notified() => (),
        result = &mut run => panic!("expected a stalled correction, got {:?}", result.0.status),
        () = tokio::time::sleep(Duration::from_secs(90)) => panic!("review did not reach correction"),
    }
    tokio::time::pause();
    tokio::time::advance(LIMIT).await;
    tokio::time::resume();
    let (execution, _) = tokio::time::timeout(Duration::from_secs(10), run)
        .await
        .expect("stalled transcript must be interrupted");
    let limits = runtime.review_limits.lock().unwrap();
    assert_eq!(limits.len(), 2);
    assert!(limits[1] < limits[0] && limits[0] <= LIMIT, "{limits:?}");
    assert_eq!(execution.status, CommandResultStatus::Failed);
    assert_eq!(execution.error.as_ref().unwrap().code, "reviewer_timeout");
    assert_eq!(runtime.inner.recorded().aborts, ["fake-ses-3"]);
    assert_eq!(runtime.stop_calls.load(Ordering::SeqCst), 3);
    assert_eq!(execution.usage.unwrap().cost_micros, 67);
    let result = run_result(&execution);
    assert!(result.reviewer.as_ref().unwrap().verdict.is_none());
    assert_eq!(
        result.agent.as_ref().unwrap().stats["ai_usage"]["reviewer"]["input_tokens"],
        21
    );
}

#[tokio::test]
async fn cancellation_interrupts_stalled_correction_transcript_and_keeps_both_charges() {
    let env = TestEnv::new("review-cancelled-transcript");
    let _repo = env.init_repo(PROJECT_ID);
    let cancellation = Cancellation::new();
    let mut fake = ReviewTestRuntime::new(FakeRuntime::with_scripts(correction_scripts()), None);
    fake.cancel_during_correction = Some(cancellation.clone());
    let runtime = Arc::new(fake);
    let mut payload = run_task_payload(Some(&verify_ok_command()));
    payload.limits.reviewer_timeout_ms = 60_000;
    let (context, mut receiver) = context_for(
        &env.services(),
        CommandPayload::RunTask(payload),
        cancellation.clone(),
    );
    let mut run = Box::pin(run_context(
        AtriumExecutor::with_runtime(runtime.clone()),
        context,
        &mut receiver,
    ));
    tokio::select! {
        biased;
        () = cancellation.cancelled() => (),
        result = &mut run => panic!("expected a stalled correction, got {:?}", result.0.status),
    }
    let (execution, _) = tokio::time::timeout(Duration::from_secs(5), run)
        .await
        .expect("cancellation must interrupt the transcript");
    assert_eq!(execution.status, CommandResultStatus::Cancelled);
    assert_eq!(execution.usage.unwrap().cost_micros, 67);
    assert_eq!(runtime.inner.recorded().aborts, ["fake-ses-3"]);
    assert_eq!(runtime.stop_calls.load(Ordering::SeqCst), 3);
    let result = run_result(&execution);
    assert!(result.reviewer.is_none());
    assert!(result.failure.is_none());
    assert_eq!(
        result.agent.as_ref().unwrap().stats["ai_usage"]["reviewer"]["input_tokens"],
        21
    );
}

struct CancelCorrectionGate {
    calls: AtomicUsize,
    cancellation: Cancellation,
}

impl PhaseBudgetGate for CancelCorrectionGate {
    fn authorize_phase<'a>(
        &'a self,
        phase: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<(), PhaseAuthorizationError>> + Send + 'a>> {
        Box::pin(async move {
            if phase == "reviewer" && self.calls.fetch_add(1, Ordering::SeqCst) == 1 {
                self.cancellation
                    .cancel(CommandCancelReason::ServerRequested);
                return std::future::pending().await;
            }
            Ok(())
        })
    }
}

#[tokio::test]
async fn cancellation_interrupts_stalled_correction_authorization_without_another_prompt() {
    let env = TestEnv::new("review-cancelled-correction");
    let _repo = env.init_repo(PROJECT_ID);
    let runtime = Arc::new(FakeRuntime::with_scripts(correction_scripts()));
    let mut payload = run_task_payload(Some(&verify_ok_command()));
    payload.limits.reviewer_timeout_ms = 60_000;
    let cancellation = Cancellation::new();
    let (mut context, mut receiver) = context_for(
        &env.services(),
        CommandPayload::RunTask(payload),
        cancellation.clone(),
    );
    context.phase_budget_gate = Some(Arc::new(CancelCorrectionGate {
        calls: AtomicUsize::new(0),
        cancellation: cancellation.clone(),
    }));
    let mut run = Box::pin(run_context(
        AtriumExecutor::with_runtime(runtime.clone()),
        context,
        &mut receiver,
    ));
    tokio::select! {
        biased;
        () = cancellation.cancelled() => (),
        result = &mut run => panic!("expected correction authorization before {:?}", result.0.status),
    }
    let (execution, _) = tokio::time::timeout(Duration::from_secs(2), run)
        .await
        .expect("cancellation must interrupt the pending budget gate");
    assert_eq!(execution.status, CommandResultStatus::Cancelled);
    assert_eq!(runtime.recorded().prompts.len(), 2);
    assert_eq!(execution.usage.unwrap().cost_micros, 50);
    assert!(run_result(&execution).reviewer.is_none());
}

struct DenyReviewerGate {
    calls: AtomicUsize,
    allow_initial_review: bool,
    phases: std::sync::Mutex<Vec<String>>,
}

impl PhaseBudgetGate for DenyReviewerGate {
    fn authorize_phase<'a>(
        &'a self,
        phase: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<(), PhaseAuthorizationError>> + Send + 'a>> {
        Box::pin(async move {
            let previous = self.calls.fetch_add(1, Ordering::SeqCst);
            self.phases
                .lock()
                .expect("phases lock")
                .push(phase.to_owned());
            if phase == "reviewer" && (!self.allow_initial_review || previous > 1) {
                Err(PhaseAuthorizationError::BudgetExhausted)
            } else {
                Ok(())
            }
        })
    }
}

#[tokio::test]
async fn worker_does_not_launch_reviewer_when_reservation_gate_rejects() {
    let env = TestEnv::new("s02-review-gate-denied");
    let repo = env.init_repo(PROJECT_ID);
    let _ = env.head_of(&repo, "dev");
    let agent_script = FakeScript::success("Implemented.")
        .with_usage(100, 20, 60)
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    // Only the agent script exists: launching the reviewer would consume a missing script and
    // fail with reviewer_config_failed instead of the budget gate failure below.
    let fake = Arc::new(FakeRuntime::with_scripts(vec![agent_script]));
    let executor = AtriumExecutor::with_runtime(fake);
    let services = env.services();
    let payload = run_task_payload(Some(&verify_ok_command()));
    let gate = Arc::new(DenyReviewerGate {
        calls: AtomicUsize::new(0),
        allow_initial_review: false,
        phases: std::sync::Mutex::new(Vec::new()),
    });
    let (mut context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    context.phase_budget_gate = Some(gate.clone());
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    assert_eq!(
        execution.error.as_ref().map(|error| error.code.as_str()),
        Some("review_reservation_invalid")
    );
    assert_eq!(gate.calls.load(Ordering::SeqCst), 2);
    assert_eq!(
        gate.phases.lock().expect("phases").as_slice(),
        &["agent".to_owned(), "reviewer".to_owned()]
    );
    assert_eq!(
        execution.usage.expect("agent usage preserved").cost_micros,
        60
    );
    let result = run_result(&execution);
    assert!(result.reviewer.is_none(), "reviewer must not run");
    assert_eq!(
        result.failure.as_ref().unwrap().reason,
        atrium_contracts::domain::FailureReason::BudgetExhausted
    );
    assert!(!execution.error.as_ref().unwrap().retryable);
    let agent = result.agent.as_ref().expect("agent stats");
    let ai_usage = agent
        .stats
        .get("ai_usage")
        .and_then(Value::as_object)
        .expect("ai_usage metadata");
    assert!(ai_usage.contains_key("agent"));
    assert!(!ai_usage.contains_key("reviewer"));
}

#[tokio::test]
async fn reviewer_correction_rechecks_reservation_and_preserves_prior_usage() {
    let env = TestEnv::new("review-correction-gate");
    let _repo = env.init_repo(PROJECT_ID);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        FakeScript::success("Implemented.")
            .with_usage(23, 7, 45)
            .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n"),
        FakeScript::success("**Approve**").with_usage(11, 3, 5),
        FakeScript::success(approve_json()).with_usage(10, 4, 17),
    ]));
    let gate = Arc::new(DenyReviewerGate {
        calls: AtomicUsize::new(0),
        allow_initial_review: true,
        phases: std::sync::Mutex::new(Vec::new()),
    });
    let services = env.services();
    let (mut context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        Cancellation::new(),
    );
    context.phase_budget_gate = Some(gate.clone());
    let (execution, _) = run_context(
        AtriumExecutor::with_runtime(fake.clone()),
        context,
        &mut receiver,
    )
    .await;
    assert_eq!(
        execution.error.as_ref().unwrap().code,
        "review_reservation_invalid"
    );
    assert_eq!(
        gate.phases.lock().unwrap().as_slice(),
        &["agent", "reviewer", "reviewer"]
    );
    assert_eq!(fake.recorded().sessions.len(), 2);
    assert_eq!(execution.usage.unwrap().cost_micros, 50);
    let result = run_result(&execution);
    assert_eq!(
        result.failure.as_ref().unwrap().reason,
        atrium_contracts::domain::FailureReason::BudgetExhausted
    );
    assert!(
        result
            .reviewer
            .as_ref()
            .is_none_or(|review| review.verdict.is_none())
    );
    assert_eq!(
        result.agent.as_ref().unwrap().stats["ai_usage"]["reviewer"]["input_tokens"],
        11
    );
}

#[tokio::test]
async fn reviewer_correction_accumulates_partial_subtotals_without_faking_completeness() {
    let env = TestEnv::new("review-correction-partial");
    let _repo = env.init_repo(PROJECT_ID);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        FakeScript::success("Implemented.")
            .with_usage(23, 7, 45)
            .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n"),
        FakeScript::success("bad response").with_partial_usage(Some(11), None, Some(0)),
        FakeScript::success(approve_json()).with_partial_usage(Some(10), Some(4), None),
    ]));
    let services = env.services();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        Cancellation::new(),
    );
    let (execution, _) =
        run_context(AtriumExecutor::with_runtime(fake), context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Succeeded);
    let total = execution.usage.unwrap();
    assert_eq!(
        (total.input_tokens, total.output_tokens, total.cost_micros),
        (44, 11, 45)
    );
    let phase = &run_result(&execution).agent.as_ref().unwrap().stats["ai_usage"]["reviewer"];
    assert_eq!(phase["input_tokens"], 21);
    assert_eq!(phase["output_tokens"], 4);
    assert_eq!(phase["cost_micros"], 0);
    assert_eq!(phase["tokens_known"], false);
    assert_eq!(phase["input_tokens_known"], true);
    assert_eq!(phase["output_tokens_known"], false);
    assert_eq!(phase["cost_known"], false);
}

fn executor_against_http_server_with_cap(base_url: String, max_events: usize) -> AtriumExecutor {
    AtriumExecutor::new(Arc::new(
        move |config: &OpenCodeConfig,
              _runner: &atrium_worker::exec::CommandRunner|
              -> OpenCodeResult<Arc<dyn OpenCodeRuntime>> {
            let mut config = config.clone();
            config.process = None;
            config.base_url.clone_from(&base_url);
            config.max_events = max_events;
            let client = OpenCodeClient::new(config)?;
            Ok(Arc::new(client) as Arc<dyn OpenCodeRuntime>)
        },
    ))
}

fn executor_against_http_server(base_url: String) -> AtriumExecutor {
    executor_against_http_server_with_cap(base_url, 1)
}

fn executor_against_http_servers(agent_url: String, reviewer_url: String) -> AtriumExecutor {
    let calls = Arc::new(AtomicUsize::new(0));
    AtriumExecutor::new(Arc::new(
        move |config: &OpenCodeConfig,
              _runner: &atrium_worker::exec::CommandRunner|
              -> OpenCodeResult<Arc<dyn OpenCodeRuntime>> {
            let mut config = config.clone();
            config.process = None;
            config.base_url = if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                agent_url.clone()
            } else {
                reviewer_url.clone()
            };
            let client = OpenCodeClient::new(config)?;
            Ok(Arc::new(client) as Arc<dyn OpenCodeRuntime>)
        },
    ))
}

fn executor_against_poll_http_servers(agent_url: String, reviewer_url: String) -> AtriumExecutor {
    let calls = Arc::new(AtomicUsize::new(0));
    AtriumExecutor::new(Arc::new(
        move |config: &OpenCodeConfig,
              _runner: &atrium_worker::exec::CommandRunner|
              -> OpenCodeResult<Arc<dyn OpenCodeRuntime>> {
            let mut config = config.clone();
            config.process = None;
            config.event_mode = EventMode::Poll;
            config.poll_interval = Duration::from_millis(10);
            config.base_url = if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                agent_url.clone()
            } else {
                reviewer_url.clone()
            };
            let client = OpenCodeClient::new(config)?;
            Ok(Arc::new(client) as Arc<dyn OpenCodeRuntime>)
        },
    ))
}

async fn execute_agent_against_http_servers(
    executor: AtriumExecutor,
    services: Arc<atrium_worker::runtime::WorkerServices>,
) -> (
    CommandExecutionResult,
    Vec<atrium_contracts::worker::WorkerRunEvent>,
) {
    let payload = run_task_payload(Some(&verify_ok_command()));
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    run_context(executor, context, &mut receiver).await
}

fn agent_phase_from_execution(execution: &CommandExecutionResult) -> &Value {
    let result = run_result(execution);
    let agent = result.agent.as_ref().expect("agent stats");
    agent
        .stats
        .get("ai_usage")
        .and_then(Value::as_object)
        .expect("ai_usage metadata")
        .get("agent")
        .expect("agent phase")
}

#[tokio::test]
async fn worker_raw_http_sse_unreported_completed_step_keeps_incomplete_flags_both_formats() {
    for (label, format) in [
        ("step-finish", FakeUsageEventFormat::StepFinish),
        ("session.step.ended", FakeUsageEventFormat::SessionStepEnded),
    ] {
        let env = TestEnv::new(&format!("s02-http-sse-unreported-{label}"));
        let repo = env.init_repo(PROJECT_ID);
        let _ = env.head_of(&repo, "dev");
        let agent_server = FakeOpenCodeServer::start(FakeServerConfig {
            summary: "Implemented.".to_owned(),
            stats_error_status: Some(500),
            usage_events: vec![
                FakeUsageEvent::step("agent-step-1", 140, 20, 30).with_format(format),
                FakeUsageEvent::partial_step("agent-step-2", None, None, None).with_format(format),
            ],
            ..FakeServerConfig::default()
        })
        .await
        .expect("start raw agent HTTP+SSE server");
        let reviewer_server = FakeOpenCodeServer::start(FakeServerConfig {
            summary: approve_json(),
            input_tokens: 30,
            output_tokens: 10,
            cost_micros: 0.0,
            ..FakeServerConfig::default()
        })
        .await
        .expect("start raw reviewer HTTP+SSE server");
        let executor = executor_against_http_servers(
            agent_server.base_url().to_owned(),
            reviewer_server.base_url().to_owned(),
        );
        let services = env.services();
        let payload = run_task_payload(Some(&verify_ok_command()));
        let (context, mut receiver) = context_for(
            &services,
            CommandPayload::RunTask(payload),
            Cancellation::new(),
        );
        let (execution, _events) = run_context(executor, context, &mut receiver).await;
        assert_eq!(
            execution.status,
            CommandResultStatus::Succeeded,
            "{label}: unexpected worker result: {:?}",
            execution.error
        );
        assert!(
            agent_server
                .requests()
                .iter()
                .any(|request| request.path == "/event")
        );
        let usage = execution.usage.expect("combined contract usage");
        assert_eq!(
            (usage.input_tokens, usage.output_tokens, usage.cost_micros),
            (170, 30, 30),
            "{label}: known agent subtotals 140/20/30 plus reviewer 30/10/0"
        );
        let result = run_result(&execution);
        let agent = result.agent.as_ref().expect("agent stats");
        let ai_usage = agent
            .stats
            .get("ai_usage")
            .and_then(Value::as_object)
            .expect("ai_usage metadata");
        let agent_phase = ai_usage.get("agent").expect("agent phase");
        assert_eq!(agent_phase["input_tokens"], 140, "{label}");
        assert_eq!(agent_phase["output_tokens"], 20, "{label}");
        assert_eq!(agent_phase["cost_micros"], 30, "{label}");
        assert_eq!(
            agent_phase["cost_known"], false,
            "{label}: cost_known must remain false for an unreported completed step"
        );
        assert_eq!(
            agent_phase["tokens_known"], false,
            "{label}: tokens_known must remain false for an unreported completed step"
        );
        let reviewer_phase = ai_usage.get("reviewer").expect("reviewer phase");
        assert_eq!(reviewer_phase["input_tokens"], 30, "{label}");
        assert_eq!(reviewer_phase["output_tokens"], 10, "{label}");
        assert_eq!(reviewer_phase["cost_micros"], 0, "{label}");
        assert_eq!(reviewer_phase["cost_known"], true, "{label}");
        assert_eq!(reviewer_phase["tokens_known"], true, "{label}");
    }
}

#[tokio::test]
async fn worker_raw_http_unidentified_completed_steps_sum_and_report_incomplete_flags() {
    for (label, format) in [
        ("step-finish", FakeUsageEventFormat::StepFinish),
        ("session.step.ended", FakeUsageEventFormat::SessionStepEnded),
    ] {
        let env = TestEnv::new(&format!("s02-http-unidentified-{label}"));
        let repo = env.init_repo(PROJECT_ID);
        let _ = env.head_of(&repo, "dev");
        let mut first =
            FakeUsageEvent::partial_step("ignored", Some(100), Some(20), None).with_format(format);
        first.message_id = None;
        let mut second =
            FakeUsageEvent::partial_step("ignored", Some(40), None, Some(30)).with_format(format);
        second.message_id = None;
        let agent_server = FakeOpenCodeServer::start(FakeServerConfig {
            summary: "Implemented.".to_owned(),
            stats_missing_usage_fields: true,
            usage_events: vec![first, second],
            ..FakeServerConfig::default()
        })
        .await
        .expect("start unidentified completed-step agent server");
        let reviewer_server = FakeOpenCodeServer::start(FakeServerConfig {
            summary: approve_json(),
            input_tokens: 30,
            output_tokens: 10,
            cost_micros: 0.0,
            ..FakeServerConfig::default()
        })
        .await
        .expect("start reviewer server");
        let executor = executor_against_http_servers(
            agent_server.base_url().to_owned(),
            reviewer_server.base_url().to_owned(),
        );
        let services = env.services();
        let payload = run_task_payload(Some(&verify_ok_command()));
        let (context, mut receiver) = context_for(
            &services,
            CommandPayload::RunTask(payload),
            Cancellation::new(),
        );
        let (execution, _events) = run_context(executor, context, &mut receiver).await;
        assert_eq!(
            execution.status,
            CommandResultStatus::Succeeded,
            "{label}: unexpected worker result: {:?}",
            execution.error
        );
        let usage = execution.usage.expect("combined contract usage");
        assert_eq!(
            (usage.input_tokens, usage.output_tokens, usage.cost_micros),
            (170, 30, 30),
            "{label}: unidentified agent steps 140/20/30 plus reviewer 30/10/0"
        );
        let result = run_result(&execution);
        let agent = result.agent.as_ref().expect("agent stats");
        let ai_usage = agent
            .stats
            .get("ai_usage")
            .and_then(Value::as_object)
            .expect("ai_usage metadata");
        let agent_phase = ai_usage.get("agent").expect("agent phase");
        assert_eq!(agent_phase["input_tokens"], 140, "{label}");
        assert_eq!(agent_phase["output_tokens"], 20, "{label}");
        assert_eq!(agent_phase["cost_micros"], 30, "{label}");
        assert_eq!(agent_phase["tokens_known"], false, "{label}");
        assert_eq!(agent_phase["cost_known"], false, "{label}");
        let reviewer_phase = ai_usage.get("reviewer").expect("reviewer phase");
        assert_eq!(reviewer_phase["tokens_known"], true, "{label}");
        assert_eq!(reviewer_phase["cost_known"], true, "{label}");
    }
}

#[tokio::test]
async fn worker_explicit_zero_snapshot_with_unreported_step_stays_known_zero_incomplete() {
    for (label, format) in [
        ("step-finish", FakeUsageEventFormat::StepFinish),
        ("session.step.ended", FakeUsageEventFormat::SessionStepEnded),
    ] {
        let env = TestEnv::new(&format!("s02-explicit-zero-snapshot-{label}"));
        let repo = env.init_repo(PROJECT_ID);
        let _ = env.head_of(&repo, "dev");
        // An explicit-zero cumulative snapshot is a known zero subtotal, but a subsequent
        // unreported completed step must keep every counter incomplete instead of upgrading the
        // zero snapshot to complete. No paid model calls are made.
        let agent_server = FakeOpenCodeServer::start(FakeServerConfig {
            summary: "Implemented.".to_owned(),
            stats_missing_usage_fields: true,
            usage_events: vec![
                FakeUsageEvent::session_snapshot(Some(0), Some(0), Some(0)),
                FakeUsageEvent::partial_step("agent-step-1", None, None, None).with_format(format),
            ],
            ..FakeServerConfig::default()
        })
        .await
        .expect("start explicit-zero snapshot agent server");
        let reviewer_server = FakeOpenCodeServer::start(FakeServerConfig {
            summary: approve_json(),
            input_tokens: 30,
            output_tokens: 10,
            cost_micros: 0.0,
            ..FakeServerConfig::default()
        })
        .await
        .expect("start explicit-zero snapshot reviewer server");
        let executor = executor_against_http_servers(
            agent_server.base_url().to_owned(),
            reviewer_server.base_url().to_owned(),
        );
        let services = env.services();
        let payload = run_task_payload(Some(&verify_ok_command()));
        let (context, mut receiver) = context_for(
            &services,
            CommandPayload::RunTask(payload),
            Cancellation::new(),
        );
        let (execution, _events) = run_context(executor, context, &mut receiver).await;
        assert_eq!(
            execution.status,
            CommandResultStatus::Succeeded,
            "{label}: unexpected worker result: {:?}",
            execution.error
        );
        let usage = execution.usage.expect("combined contract usage");
        assert_eq!(
            (usage.input_tokens, usage.output_tokens, usage.cost_micros),
            (30, 10, 0),
            "{label}: known zero agent subtotal plus reviewer 30/10/0"
        );
        let result = run_result(&execution);
        let agent = result.agent.as_ref().expect("agent stats");
        let ai_usage = agent
            .stats
            .get("ai_usage")
            .and_then(Value::as_object)
            .expect("ai_usage metadata");
        let agent_phase = ai_usage.get("agent").expect("agent phase");
        assert_eq!(agent_phase["input_tokens"], 0, "{label}");
        assert_eq!(agent_phase["output_tokens"], 0, "{label}");
        assert_eq!(agent_phase["cost_micros"], 0, "{label}");
        assert_eq!(
            agent_phase["cost_known"], false,
            "{label}: unreported step must keep cost_known false"
        );
        assert_eq!(
            agent_phase["tokens_known"], false,
            "{label}: unreported step must keep tokens_known false"
        );
        let reviewer_phase = ai_usage.get("reviewer").expect("reviewer phase");
        assert_eq!(reviewer_phase["cost_known"], true, "{label}");
        assert_eq!(reviewer_phase["tokens_known"], true, "{label}");
    }
}

#[tokio::test]
async fn worker_usage_after_max_events_survives_timeout_and_cancel_without_stats() {
    // Timeout after usage events arrived beyond the callback cap while final stats fail.
    let env = TestEnv::new("s02-sse-cap-timeout");
    let repo = env.init_repo(PROJECT_ID);
    let _ = env.head_of(&repo, "dev");
    let server_config = FakeServerConfig {
        stats_error_status: Some(500),
        hold_after_usage: true,
        slow_hold: Duration::from_secs(5),
        usage_events: vec![
            FakeUsageEvent::step("agent-step-1", 100, 20, 60),
            FakeUsageEvent::step("agent-step-2", 40, 10, 30),
        ],
        ..FakeServerConfig::default()
    };
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start timeout SSE server");
    let executor = executor_against_http_server(server.base_url().to_owned());
    let services = env.services();
    let mut payload = run_task_payload(Some(&verify_ok_command()));
    payload.limits.agent_timeout_ms = 800;
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let usage = execution
        .usage
        .expect("post-cap usage must survive timeout without final stats");
    assert_eq!(
        (usage.input_tokens, usage.output_tokens, usage.cost_micros),
        (140, 30, 90)
    );
    let result = run_result(&execution);
    let agent = result.agent.as_ref().expect("agent stats");
    let ai_usage = agent
        .stats
        .get("ai_usage")
        .and_then(Value::as_object)
        .expect("ai_usage metadata");
    let agent_phase = ai_usage.get("agent").expect("agent phase");
    assert_eq!(agent_phase["input_tokens"], 140);
    assert_eq!(agent_phase["output_tokens"], 30);
    assert_eq!(agent_phase["cost_micros"], 90);
    assert_eq!(agent_phase["cost_known"], true);
    assert_eq!(agent_phase["tokens_known"], true);

    // Cancellation after usage events arrived beyond the callback cap while final stats fields
    // are missing.
    let env = TestEnv::new("s02-sse-cap-cancel");
    let repo = env.init_repo(PROJECT_ID);
    let _ = env.head_of(&repo, "dev");
    let server_config = FakeServerConfig {
        stats_missing_fields: true,
        hold_after_usage: true,
        slow_hold: Duration::from_secs(5),
        usage_events: vec![
            FakeUsageEvent::step("agent-step-1", 100, 20, 60),
            FakeUsageEvent::step("agent-step-2", 40, 10, 30),
        ],
        ..FakeServerConfig::default()
    };
    let server = Arc::new(
        FakeOpenCodeServer::start(server_config)
            .await
            .expect("start cancel SSE server"),
    );
    let executor = executor_against_http_server(server.base_url().to_owned());
    let services = env.services();
    let cancellation = Cancellation::new();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        cancellation.clone(),
    );
    let task = tokio::spawn(async move { run_context(executor, context, &mut receiver).await });
    // Keep Git worktree preparation outside the SSE delivery deadline.
    assert!(
        server.wait_for_prompt(Duration::from_secs(30)).await,
        "worker must submit its prompt"
    );
    assert!(
        server.wait_for_usage_events(Duration::from_secs(2)).await,
        "fake SSE server must emit post-cap usage events"
    );
    tokio::time::sleep(Duration::from_millis(250)).await;
    cancellation.cancel(CommandCancelReason::ServerRequested);
    let (execution, _events) = task.await.expect("cancel task join");
    assert_eq!(execution.status, CommandResultStatus::Cancelled);
    let usage = execution
        .usage
        .expect("post-cap usage must survive cancellation without final stats fields");
    assert_eq!(
        (usage.input_tokens, usage.output_tokens, usage.cost_micros),
        (140, 30, 90)
    );
    let result = run_result(&execution);
    let agent = result.agent.as_ref().expect("agent stats");
    let ai_usage = agent
        .stats
        .get("ai_usage")
        .and_then(Value::as_object)
        .expect("ai_usage metadata");
    let agent_phase = ai_usage.get("agent").expect("agent phase");
    assert_eq!(agent_phase["input_tokens"], 140);
    assert_eq!(agent_phase["output_tokens"], 30);
    assert_eq!(agent_phase["cost_micros"], 90);
    assert_eq!(agent_phase["cost_known"], true);
    assert_eq!(agent_phase["tokens_known"], true);
}

#[tokio::test]
async fn worker_missing_cost_after_max_events_keeps_known_subtotal_on_timeout_and_cancel() {
    // Timeout after step-1 was forwarded to the callback and step-2 (missing cost) arrived past
    // the cap; final stats fail. The authoritative aggregate keeps the known cost subtotal while
    // flagging cost_complete=false instead of fabricating a complete total or discarding it.
    let env = TestEnv::new("s02-sse-cap-missing-cost-timeout");
    let repo = env.init_repo(PROJECT_ID);
    let _ = env.head_of(&repo, "dev");
    let server_config = FakeServerConfig {
        stats_error_status: Some(500),
        hold_after_usage: true,
        slow_hold: Duration::from_secs(5),
        usage_events: vec![
            FakeUsageEvent::step("agent-step-1", 100, 20, 60),
            FakeUsageEvent::partial_step("agent-step-2", Some(40), Some(10), None),
        ],
        ..FakeServerConfig::default()
    };
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start timeout missing-cost server");
    let executor = executor_against_http_server_with_cap(server.base_url().to_owned(), 4);
    let services = env.services();
    let mut payload = run_task_payload(Some(&verify_ok_command()));
    payload.limits.agent_timeout_ms = 800;
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let usage = execution
        .usage
        .expect("partial tokens must survive timeout without final stats");
    assert_eq!(
        (usage.input_tokens, usage.output_tokens, usage.cost_micros),
        (140, 30, 60),
        "known partial cost subtotal must be retained in contract usage"
    );
    let result = run_result(&execution);
    let agent = result.agent.as_ref().expect("agent stats");
    let ai_usage = agent
        .stats
        .get("ai_usage")
        .and_then(Value::as_object)
        .expect("ai_usage metadata");
    let agent_phase = ai_usage.get("agent").expect("agent phase");
    assert_eq!(agent_phase["input_tokens"], 140);
    assert_eq!(agent_phase["output_tokens"], 30);
    assert_eq!(agent_phase["cost_micros"], 60);
    assert_eq!(agent_phase["cost_known"], false);
    assert_eq!(agent_phase["tokens_known"], true);

    // Cancellation with unavailable final stats fields after the cap.
    let env = TestEnv::new("s02-sse-cap-missing-cost-cancel");
    let repo = env.init_repo(PROJECT_ID);
    let _ = env.head_of(&repo, "dev");
    let server_config = FakeServerConfig {
        stats_missing_fields: true,
        hold_after_usage: true,
        slow_hold: Duration::from_secs(5),
        usage_events: vec![
            FakeUsageEvent::step("agent-step-1", 100, 20, 60),
            FakeUsageEvent::partial_step("agent-step-2", Some(40), Some(10), None),
        ],
        ..FakeServerConfig::default()
    };
    let server = Arc::new(
        FakeOpenCodeServer::start(server_config)
            .await
            .expect("start cancel missing-cost server"),
    );
    let executor = executor_against_http_server_with_cap(server.base_url().to_owned(), 4);
    let services = env.services();
    let cancellation = Cancellation::new();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(run_task_payload(Some(&verify_ok_command()))),
        cancellation.clone(),
    );
    let task = tokio::spawn(async move { run_context(executor, context, &mut receiver).await });
    // Keep Git worktree preparation outside the SSE delivery deadline.
    assert!(
        server.wait_for_prompt(Duration::from_secs(30)).await,
        "worker must submit its prompt"
    );
    assert!(
        server.wait_for_usage_events(Duration::from_secs(2)).await,
        "fake SSE server must emit post-cap usage events"
    );
    tokio::time::sleep(Duration::from_millis(250)).await;
    cancellation.cancel(CommandCancelReason::ServerRequested);
    let (execution, _events) = task.await.expect("cancel task join");
    assert_eq!(execution.status, CommandResultStatus::Cancelled);
    let usage = execution
        .usage
        .expect("partial tokens must survive cancellation without final stats fields");
    assert_eq!(
        (usage.input_tokens, usage.output_tokens, usage.cost_micros),
        (140, 30, 60)
    );
    let result = run_result(&execution);
    let agent = result.agent.as_ref().expect("agent stats");
    let ai_usage = agent
        .stats
        .get("ai_usage")
        .and_then(Value::as_object)
        .expect("ai_usage metadata");
    let agent_phase = ai_usage.get("agent").expect("agent phase");
    assert_eq!(agent_phase["input_tokens"], 140);
    assert_eq!(agent_phase["output_tokens"], 30);
    assert_eq!(agent_phase["cost_micros"], 60);
    assert_eq!(agent_phase["cost_known"], false);
    assert_eq!(agent_phase["tokens_known"], true);
}

#[tokio::test]
async fn worker_polled_usage_and_completeness_flags_survive_unavailable_final_stats() {
    struct PollCase {
        label: &'static str,
        agent_config: FakeServerConfig,
        expected_agent_input: u64,
        expected_agent_output: u64,
        expected_agent_cost: Option<u64>,
        expected_cost_known: bool,
        expected_tokens_known: bool,
    }
    let cases = vec![
        PollCase {
            label: "idle-poll-complete-final-stats-fail",
            agent_config: FakeServerConfig {
                summary: "Implemented.".to_owned(),
                input_tokens: 140,
                output_tokens: 20,
                cost_micros: 30.0,
                stats_error_status: Some(500),
                stats_error_from_call: Some(1),
                ..FakeServerConfig::default()
            },
            expected_agent_input: 140,
            expected_agent_output: 20,
            expected_agent_cost: Some(30),
            expected_cost_known: true,
            expected_tokens_known: true,
        },
        PollCase {
            label: "idle-poll-partial-cost-final-stats-fail",
            agent_config: FakeServerConfig {
                summary: "Implemented.".to_owned(),
                input_tokens: 140,
                output_tokens: 20,
                stats_missing_cost: true,
                stats_error_status: Some(500),
                stats_error_from_call: Some(1),
                ..FakeServerConfig::default()
            },
            expected_agent_input: 140,
            expected_agent_output: 20,
            expected_agent_cost: None,
            expected_cost_known: false,
            expected_tokens_known: true,
        },
        PollCase {
            label: "busy-poll-partial-final-stats-missing-usage",
            agent_config: FakeServerConfig {
                summary: "Implemented.".to_owned(),
                poll_busy_polls: 1,
                poll_input_tokens: Some(140),
                poll_output_tokens: Some(20),
                poll_cost_micros: None,
                stats_missing_usage_fields: true,
                ..FakeServerConfig::default()
            },
            expected_agent_input: 140,
            expected_agent_output: 20,
            expected_agent_cost: None,
            expected_cost_known: false,
            expected_tokens_known: true,
        },
    ];
    for case in cases {
        let env = TestEnv::new(&format!("s02-poll-{}", case.label));
        let repo = env.init_repo(PROJECT_ID);
        let _ = env.head_of(&repo, "dev");
        let agent_server = FakeOpenCodeServer::start(case.agent_config)
            .await
            .expect("start poll agent server");
        let reviewer_server = FakeOpenCodeServer::start(FakeServerConfig {
            summary: approve_json(),
            input_tokens: 30,
            output_tokens: 10,
            cost_micros: 0.0,
            ..FakeServerConfig::default()
        })
        .await
        .expect("start poll reviewer server");
        let executor = executor_against_poll_http_servers(
            agent_server.base_url().to_owned(),
            reviewer_server.base_url().to_owned(),
        );
        let (execution, _events) =
            execute_agent_against_http_servers(executor, env.services()).await;
        assert_eq!(
            execution.status,
            CommandResultStatus::Succeeded,
            "{}: unexpected worker result: {:?}",
            case.label,
            execution.error
        );
        let agent_phase = agent_phase_from_execution(&execution);
        assert_eq!(
            agent_phase["input_tokens"], case.expected_agent_input,
            "{}",
            case.label
        );
        assert_eq!(
            agent_phase["output_tokens"], case.expected_agent_output,
            "{}",
            case.label
        );
        match case.expected_agent_cost {
            Some(expected_cost) => {
                assert_eq!(agent_phase["cost_micros"], expected_cost, "{}", case.label);
            }
            None => assert!(
                agent_phase["cost_micros"].is_null(),
                "{}: missing polled cost must stay unknown/null",
                case.label
            ),
        }
        assert_eq!(
            agent_phase["cost_known"], case.expected_cost_known,
            "{}",
            case.label
        );
        assert_eq!(
            agent_phase["tokens_known"], case.expected_tokens_known,
            "{}",
            case.label
        );
        let expected_poll_requests = agent_server
            .requests()
            .iter()
            .filter(|request| request.method == "GET" && request.path.matches('/').count() == 3)
            .count();
        assert!(
            expected_poll_requests >= 2,
            "{}: poll mode must observe the session status/usage endpoint before final stats",
            case.label
        );
        assert!(
            !agent_server
                .requests()
                .iter()
                .any(|request| request.path == "/event"),
            "{}: poll mode must not consume the SSE endpoint",
            case.label
        );
    }

    // Busy poll usage observed before a subsequent poll failure must still be retained through
    // the runtime's stream-usage handoff even though the run fails without final stats.
    let env = TestEnv::new("s02-poll-busy-usage-error");
    let repo = env.init_repo(PROJECT_ID);
    let _ = env.head_of(&repo, "dev");
    let agent_server = FakeOpenCodeServer::start(FakeServerConfig {
        summary: "Implemented.".to_owned(),
        poll_busy_polls: 10,
        poll_input_tokens: Some(100),
        poll_output_tokens: Some(20),
        poll_cost_micros: None,
        stats_error_status: Some(500),
        stats_error_from_call: Some(0),
        ..FakeServerConfig::default()
    })
    .await
    .expect("start failing poll agent server");
    let reviewer_server = FakeOpenCodeServer::start(FakeServerConfig {
        summary: approve_json(),
        input_tokens: 30,
        output_tokens: 10,
        cost_micros: 0.0,
        ..FakeServerConfig::default()
    })
    .await
    .expect("start failing poll reviewer server");
    let executor = executor_against_poll_http_servers(
        agent_server.base_url().to_owned(),
        reviewer_server.base_url().to_owned(),
    );
    let (execution, _events) = execute_agent_against_http_servers(executor, env.services()).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let agent_phase = agent_phase_from_execution(&execution);
    assert_eq!(agent_phase["input_tokens"], 100);
    assert_eq!(agent_phase["output_tokens"], 20);
    assert!(agent_phase["cost_micros"].is_null());
    assert_eq!(agent_phase["cost_known"], false);
    assert_eq!(agent_phase["tokens_known"], true);
}

#[tokio::test]
async fn worker_streamed_micro_unit_cost_events_keep_amounts_and_flags_without_final_stats() {
    for (label, format, with_unreported_step, stats_error, stats_missing_usage) in [
        (
            "step-finish-incomplete",
            FakeUsageEventFormat::StepFinish,
            true,
            Some(500),
            false,
        ),
        (
            "session-step-ended-incomplete",
            FakeUsageEventFormat::SessionStepEnded,
            true,
            None,
            true,
        ),
        (
            "step-finish-complete",
            FakeUsageEventFormat::StepFinish,
            false,
            None,
            true,
        ),
    ] {
        let env = TestEnv::new(&format!("s02-http-micros-{label}"));
        let repo = env.init_repo(PROJECT_ID);
        let _ = env.head_of(&repo, "dev");
        let mut usage_events = vec![
            FakeUsageEvent::step("agent-step-1", 140, 20, 30)
                .with_format(format)
                .with_micro_unit_cost_field(),
        ];
        if with_unreported_step {
            usage_events.push(
                FakeUsageEvent::partial_step("agent-step-2", None, None, None)
                    .with_format(format)
                    .with_micro_unit_cost_field(),
            );
        }
        let agent_server = FakeOpenCodeServer::start(FakeServerConfig {
            summary: "Implemented.".to_owned(),
            stats_error_status: stats_error,
            stats_missing_usage_fields: stats_missing_usage,
            usage_events,
            ..FakeServerConfig::default()
        })
        .await
        .expect("start micros agent server");
        let reviewer_server = FakeOpenCodeServer::start(FakeServerConfig {
            summary: approve_json(),
            input_tokens: 30,
            output_tokens: 10,
            cost_micros: 0.0,
            ..FakeServerConfig::default()
        })
        .await
        .expect("start micros reviewer server");
        let executor = executor_against_http_servers(
            agent_server.base_url().to_owned(),
            reviewer_server.base_url().to_owned(),
        );
        let (execution, _events) =
            execute_agent_against_http_servers(executor, env.services()).await;
        assert_eq!(
            execution.status,
            CommandResultStatus::Succeeded,
            "{label}: unexpected worker result: {:?}",
            execution.error
        );
        let agent_phase = agent_phase_from_execution(&execution);
        assert_eq!(agent_phase["input_tokens"], 140, "{label}");
        assert_eq!(agent_phase["output_tokens"], 20, "{label}");
        assert_eq!(
            agent_phase["cost_micros"], 30,
            "{label}: explicit cost_micros streamed field must stay 30 micros"
        );
        assert_eq!(
            agent_phase["tokens_known"], !with_unreported_step,
            "{label}: completeness must reflect observed step coverage"
        );
        assert_eq!(
            agent_phase["cost_known"], !with_unreported_step,
            "{label}: completeness must reflect observed step coverage"
        );
    }
}

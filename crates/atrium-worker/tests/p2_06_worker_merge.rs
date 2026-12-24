//! P2-06 worker `merge_run` executor integration tests: real git temp repositories, fake runtime
//! placeholder (merge does not invoke `OpenCode`), no external network.

#![allow(clippy::too_many_lines, clippy::similar_names, clippy::assert_is_empty)]

#[path = "p2_06_worker_support/mod.rs"]
mod support;

use std::fs;
use std::sync::Arc;

use atrium_contracts::worker::{
    CommandPayload, CommandResultPayload, CommandResultStatus, MergeRunPayload, MergeRunResult,
};
use atrium_core::redaction::REDACTED;
use atrium_worker::executor::AtriumExecutor;
use atrium_worker::opencode::{FakeRuntime, FakeScript, OpenCodeRuntime};
use atrium_worker::runtime::{Cancellation, CommandCancelReason, CommandExecutionResult};
use atrium_worker::worktree::{
    CleanupRequest, MergeToDefaultRequest, PrepareRequest, WorktreeError, task_branch_name,
};
use serde_json::{Value, json};

use support::*;

fn merge_executor() -> AtriumExecutor {
    let runtime: Arc<dyn OpenCodeRuntime> =
        Arc::new(FakeRuntime::new(FakeScript::success("unused")));
    AtriumExecutor::with_runtime(runtime)
}

fn expect_merge_result(execution: &CommandExecutionResult) -> &MergeRunResult {
    assert!(
        execution.result.is_some(),
        "expected merge result payload; error={:?}",
        execution.error
    );
    if let Some(result) = execution.result.as_ref() {
        let issues = result.validation_issues();
        assert!(
            issues.is_empty(),
            "merge result failed validation: {issues:?}"
        );
    }
    match execution.result.as_ref() {
        Some(CommandResultPayload::MergeRun(result)) => result,
        other => panic!("expected merge_run result, got {other:?}"),
    }
}

struct MergeSetup {
    env: TestEnv,
    repo: std::path::PathBuf,
    base: String,
    task_head: String,
    worktree: std::path::PathBuf,
}

fn prepare_task_branch(env: TestEnv) -> MergeSetup {
    let repo = env.init_repo(PROJECT_ID);
    let base = env.head_of(&repo, "dev");
    let services = env.services();
    let prepared = env
        .worktree_service()
        .prepare(&PrepareRequest::new(PROJECT_ID, TASK_ID, RUN_ID))
        .expect("prepare task worktree");
    fs::write(
        prepared.path.join("src").join("lib.rs"),
        "pub fn merged() -> bool { true }\n",
    )
    .or_else(|_| {
        fs::create_dir_all(prepared.path.join("src"))?;
        fs::write(
            prepared.path.join("src").join("lib.rs"),
            "pub fn merged() -> bool { true }\n",
        )
    })
    .expect("write task change");
    let task_head = env
        .worktree_service()
        .commit_all(&prepared.path, "task change")
        .expect("commit task change")
        .expect("commit created");
    let _ = services;
    MergeSetup {
        env,
        repo,
        base,
        task_head,
        worktree: prepared.path,
    }
}

fn has_signal(events: &[atrium_contracts::worker::WorkerRunEvent], signal: &str) -> bool {
    events
        .iter()
        .any(|event| event.payload.get("signal").and_then(Value::as_str) == Some(signal))
}

#[tokio::test]
async fn merge_success_advances_dev_and_cleans_worktree_and_branch() {
    let setup = prepare_task_branch(TestEnv::new("merge-success"));
    let services = setup.env.services();
    let payload = merge_run_payload(Some(&setup.task_head), Some(&setup.base), "dev");
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::MergeRun(payload),
        Cancellation::new(),
    );
    let (execution, events) = run_context(merge_executor(), context, &mut receiver).await;

    assert_eq!(execution.status, CommandResultStatus::Succeeded);
    assert!(execution.error.is_none());
    let result = expect_merge_result(&execution);
    assert!(result.merged);
    assert_eq!(result.target_branch, "dev");
    assert_eq!(
        result.task_branch.as_deref(),
        Some(task_branch_name(TASK_ID).expect("branch").as_str())
    );
    let merge_commit = result.merge_commit.clone().expect("merge commit");
    assert_eq!(result.target_head.as_deref(), Some(merge_commit.as_str()));
    assert!(result.conflict.is_none());
    assert!(result.failure.is_none());
    assert_eq!(result.post_merge_status.as_deref(), Some("merged"));

    // dev advanced via a --no-ff merge commit whose parents are the previous dev head and task head.
    let new_dev = setup.env.head_of(&setup.repo, "dev");
    assert_eq!(new_dev, merge_commit);
    assert_ne!(new_dev, setup.base);
    let parents = setup
        .env
        .fixture_git_ok(&setup.repo, &["rev-list", "--parents", "-n", "1", &new_dev]);
    let parents: Vec<&str> = parents.split_whitespace().collect();
    assert_eq!(parents.len(), 3, "expected merge commit with two parents");
    assert_eq!(parents[1], setup.base);
    assert_eq!(parents[2], setup.task_head);
    // The task commit is reachable from dev.
    let contains = setup.env.fixture_git(
        &setup.repo,
        &["merge-base", "--is-ancestor", &setup.task_head, "dev"],
    );
    assert!(contains.0);
    // Clean task worktree and merged task branch are removed safely.
    assert!(!setup.worktree.exists());
    let task_branch = task_branch_name(TASK_ID).expect("branch");
    assert!(!setup.env.branch_exists(&setup.repo, &task_branch));
    // No unrelated worktree was removed; only the base repository remains on dev.
    let list = setup.env.worktree_list(&setup.repo);
    assert!(list.contains("branch refs/heads/dev"));
    assert!(!list.contains("atrium/task-"));
    assert!(has_signal(&events, "merge.started"));
    assert!(has_signal(&events, "merge.finished"));
    assert!(has_signal(&events, "cleanup"));
    assert!(has_signal(&events, "run.finished"));
}

#[tokio::test]
async fn merge_replay_after_cleanup_recognizes_the_integrated_head() {
    check_merge_replay(false).await;
}

#[tokio::test]
async fn verified_merge_replay_recognizes_the_same_merged_commit_without_reapplying_it() {
    check_merge_replay(true).await;
}

async fn check_merge_replay(require_verified_base: bool) {
    let setup = prepare_task_branch(TestEnv::new("merge-replay"));
    let services = setup.env.services();
    let mut payload = merge_run_payload(Some(&setup.task_head), Some(&setup.base), "dev");
    payload.require_verified_base = require_verified_base;
    let task_branch = task_branch_name(TASK_ID).expect("branch");
    let mut dev_head = None;
    for status in ["merged", "already_merged"] {
        let (context, mut receiver) = context_for(
            &services,
            CommandPayload::MergeRun(payload.clone()),
            Cancellation::new(),
        );
        let (execution, _) = run_context(merge_executor(), context, &mut receiver).await;
        let result = expect_merge_result(&execution);
        assert_eq!(
            execution.status,
            CommandResultStatus::Succeeded,
            "{result:?}"
        );
        assert!(result.merged);
        assert_eq!(result.post_merge_status.as_deref(), Some(status));
        assert!(!setup.env.branch_exists(&setup.repo, &task_branch));
        assert!(!setup.worktree.exists());
        let head = setup.env.head_of(&setup.repo, "dev");
        assert_eq!(result.target_head.as_ref(), Some(&head));
        assert_eq!(result.merge_commit.as_ref(), Some(&head));
        assert_eq!(&head, dev_head.get_or_insert_with(|| head.clone()));
    }
}

#[tokio::test]
async fn verified_merge_requires_a_full_distinct_base_and_refuses_new_work_on_dev() {
    let setup = prepare_task_branch(TestEnv::new("verified-merge"));
    let services = setup.env.services();
    let other = setup
        .env
        .commit_file(&setup.repo, "other.txt", "another task\n", "new base");
    for base in [
        None,
        Some("bad"),
        Some(setup.task_head.as_str()),
        Some(setup.base.as_str()),
    ] {
        let mut payload = merge_run_payload(Some(&setup.task_head), base, "dev");
        payload.require_verified_base = true;
        let (context, mut receiver) = context_for(
            &services,
            CommandPayload::MergeRun(payload),
            Cancellation::new(),
        );
        let (execution, _) = run_context(merge_executor(), context, &mut receiver).await;
        assert_eq!(execution.status, CommandResultStatus::Failed);
        assert_eq!(setup.env.head_of(&setup.repo, "dev"), other);
        assert_eq!(setup.env.head_of(&setup.worktree, "HEAD"), setup.task_head);
        assert!(setup.env.status_porcelain(&setup.repo).is_empty());
    }
}

#[tokio::test]
async fn merge_conflict_leaves_target_and_task_branch_unchanged() {
    let env = TestEnv::new("merge-conflict");
    let repo = env.init_repo(PROJECT_ID);
    let base = env.head_of(&repo, "dev");
    let prepared = env
        .worktree_service()
        .prepare(&PrepareRequest::new(PROJECT_ID, TASK_ID, RUN_ID))
        .expect("prepare task worktree");
    fs::write(prepared.path.join("README.md"), "task branch change\n").expect("task edit");
    let task_head = env
        .worktree_service()
        .commit_all(&prepared.path, "task change")
        .expect("commit task")
        .expect("commit created");
    let dev_head = env.commit_file(&repo, "README.md", "dev branch change\n", "dev change");

    let services = env.services();
    let payload = merge_run_payload(Some(&task_head), Some(&base), "dev");
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::MergeRun(payload),
        Cancellation::new(),
    );
    let (execution, events) = run_context(merge_executor(), context, &mut receiver).await;

    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("error");
    assert_eq!(error.code, "merge_conflict");
    assert_eq!(
        error.classification,
        atrium_contracts::domain::ProtocolFailureClass::Infrastructure
    );
    assert!(!error.retryable);
    let result = expect_merge_result(&execution);
    assert!(!result.merged);
    assert_eq!(result.target_branch, "dev");
    let conflict = result.conflict.as_ref().expect("conflict details");
    assert!(
        conflict
            .message
            .as_deref()
            .is_some_and(|message| message.contains("conflict"))
    );
    assert_eq!(result.failure_reason.as_deref(), Some("merge_conflict"));
    assert!(result.failure.is_some());
    assert_eq!(result.target_head.as_deref(), Some(dev_head.as_str()));
    assert!(result.merge_commit.is_none());
    assert_eq!(
        result.post_merge_status.as_deref(),
        Some("target_unchanged")
    );

    // Target branch, task branch and task worktree stay untouched; no cleanup/merge happened.
    assert_eq!(env.head_of(&repo, "dev"), dev_head);
    let task_branch = task_branch_name(TASK_ID).expect("branch");
    assert_eq!(env.head_of(&repo, &task_branch), task_head);
    assert!(prepared.path.exists());
    assert_eq!(
        fs::read_to_string(prepared.path.join("README.md")).expect("read task worktree"),
        "task branch change\n"
    );
    assert!(env.status_porcelain(&prepared.path).is_empty());
    assert!(!env.worktree_list(&repo).contains("MERGE_HEAD"));
    assert!(has_signal(&events, "failure"));
}

#[tokio::test]
async fn merge_refuses_main_and_master_targets() {
    for target in ["main", "master"] {
        let setup = prepare_task_branch(TestEnv::new("merge-protected"));
        let dev_head = setup.env.head_of(&setup.repo, "dev");
        let services = setup.env.services();
        let mut payload = merge_run_payload(Some(&setup.task_head), Some(&setup.base), target);
        payload.project.default_branch = target.to_owned();
        let (context, mut receiver) = context_for(
            &services,
            CommandPayload::MergeRun(payload),
            Cancellation::new(),
        );
        let (execution, events) = run_context(merge_executor(), context, &mut receiver).await;
        assert_eq!(execution.status, CommandResultStatus::Failed);
        let error = execution.error.as_ref().expect("error");
        assert_eq!(error.code, "protected_branch");
        assert_eq!(
            error.classification,
            atrium_contracts::domain::ProtocolFailureClass::Infrastructure
        );
        assert!(execution.result.is_none());
        assert!(has_signal(&events, "failure"));
        assert_eq!(setup.env.head_of(&setup.repo, "dev"), dev_head);
        assert!(setup.worktree.exists());
        assert!(!setup.env.branch_exists(&setup.repo, target));
    }
}

#[tokio::test]
async fn merge_target_mismatch_is_rejected_without_touching_dev() {
    let setup = prepare_task_branch(TestEnv::new("merge-target-mismatch"));
    let dev_head = setup.env.head_of(&setup.repo, "dev");
    let services = setup.env.services();
    // Payload validation accepts release==project default; the worker's configured default is dev,
    // so WorktreeService::merge_to_default rejects the target mismatch cleanly.
    let payload = merge_run_payload(Some(&setup.task_head), Some(&setup.base), "release");
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::MergeRun(payload),
        Cancellation::new(),
    );
    let (execution, events) = run_context(merge_executor(), context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("error");
    assert_eq!(error.code, "invalid_merge_target");
    let result = expect_merge_result(&execution);
    assert!(!result.merged);
    assert_eq!(
        result.failure_reason.as_deref(),
        Some("invalid_merge_target")
    );
    assert_eq!(setup.env.head_of(&setup.repo, "dev"), dev_head);
    assert!(setup.worktree.exists());
    assert!(has_signal(&events, "failure"));
}

#[tokio::test]
async fn merge_force_override_is_rejected_by_payload_and_service() {
    let setup = prepare_task_branch(TestEnv::new("merge-force"));
    let dev_head = setup.env.head_of(&setup.repo, "dev");
    // The wire payload is strict and has no force field; a forged force field fails deserialization.
    let forged = json!({
        "project": {"project_name": "Test", "default_branch": "dev"},
        "task_branch": task_branch_name(TASK_ID).expect("branch"),
        "target_branch": "dev",
        "expected_base_commit": setup.base,
        "expected_head_commit": setup.task_head,
        "run_attempt": 1,
        "force": true
    });
    assert!(serde_json::from_value::<MergeRunPayload>(forged).is_err());
    // Defense in depth: P2-03 merge_to_default rejects force=true and leaves dev unchanged.
    let request = MergeToDefaultRequest {
        force: true,
        ..MergeToDefaultRequest::new(PROJECT_ID, TASK_ID, &setup.task_head, "dev")
    };
    let error = setup
        .env
        .worktree_service()
        .merge_to_default(&request)
        .expect_err("force merge must be rejected");
    assert!(matches!(error, WorktreeError::ForceNotAllowed));
    assert_eq!(setup.env.head_of(&setup.repo, "dev"), dev_head);
    assert!(setup.worktree.exists());
}

#[tokio::test]
async fn merge_rejects_expected_head_mismatch() {
    let setup = prepare_task_branch(TestEnv::new("merge-head-mismatch"));
    let dev_head = setup.env.head_of(&setup.repo, "dev");
    let services = setup.env.services();
    // A valid but wrong expected head (the base commit instead of the task head).
    let payload = merge_run_payload(Some(&setup.base), None, "dev");
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::MergeRun(payload),
        Cancellation::new(),
    );
    let (execution, events) = run_context(merge_executor(), context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("error");
    assert_eq!(error.code, "expected_head_mismatch");
    assert_eq!(
        error.classification,
        atrium_contracts::domain::ProtocolFailureClass::Infrastructure
    );
    let result = expect_merge_result(&execution);
    assert!(!result.merged);
    assert_eq!(
        result.failure_reason.as_deref(),
        Some("expected_head_mismatch")
    );
    assert_eq!(result.target_head.as_deref(), Some(dev_head.as_str()));
    assert!(result.merge_commit.is_none());
    assert_eq!(setup.env.head_of(&setup.repo, "dev"), dev_head);
    let task_branch = task_branch_name(TASK_ID).expect("branch");
    assert_eq!(
        setup.env.head_of(&setup.repo, &task_branch),
        setup.task_head
    );
    assert!(setup.worktree.exists());
    assert!(has_signal(&events, "failure"));
}

#[tokio::test]
async fn merge_rejects_missing_and_invalid_expected_head_fields() {
    let setup = prepare_task_branch(TestEnv::new("merge-head-fields"));
    let dev_head = setup.env.head_of(&setup.repo, "dev");
    let services = setup.env.services();
    for (expected_head, expected_code) in [
        (None, "missing_expected_head"),
        (Some("not-a-sha"), "invalid_expected_head"),
    ] {
        let payload = merge_run_payload(expected_head, Some(&setup.base), "dev");
        let (context, mut receiver) = context_for(
            &services,
            CommandPayload::MergeRun(payload),
            Cancellation::new(),
        );
        let (execution, _events) = run_context(merge_executor(), context, &mut receiver).await;
        assert_eq!(execution.status, CommandResultStatus::Failed);
        assert_eq!(
            execution.error.as_ref().map(|error| error.code.as_str()),
            Some(expected_code)
        );
        assert!(execution.result.is_none());
        assert_eq!(setup.env.head_of(&setup.repo, "dev"), dev_head);
    }
    assert!(setup.worktree.exists());
}

#[tokio::test]
async fn merge_rejects_base_commit_not_ancestor_of_task_head() {
    let setup = prepare_task_branch(TestEnv::new("merge-base-mismatch"));
    let unrelated_dev_head = setup.env.commit_file(
        &setup.repo,
        "README.md",
        "unrelated dev change\n",
        "unrelated change",
    );
    let services = setup.env.services();
    let payload = merge_run_payload(Some(&setup.task_head), Some(&unrelated_dev_head), "dev");
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::MergeRun(payload),
        Cancellation::new(),
    );
    let (execution, events) = run_context(merge_executor(), context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("error");
    assert_eq!(error.code, "base_commit_mismatch");
    assert_eq!(
        error.classification,
        atrium_contracts::domain::ProtocolFailureClass::Infrastructure
    );
    let result = expect_merge_result(&execution);
    assert!(!result.merged);
    assert_eq!(
        result.failure_reason.as_deref(),
        Some("base_commit_mismatch")
    );
    assert_eq!(setup.env.head_of(&setup.repo, "dev"), unrelated_dev_head);
    let task_branch = task_branch_name(TASK_ID).expect("branch");
    assert_eq!(
        setup.env.head_of(&setup.repo, &task_branch),
        setup.task_head
    );
    assert!(setup.worktree.exists());
    assert!(has_signal(&events, "failure"));
}

#[tokio::test]
async fn merge_cancellation_before_start_does_not_merge_and_returns_cancelled() {
    let setup = prepare_task_branch(TestEnv::new("merge-cancel"));
    let dev_head = setup.env.head_of(&setup.repo, "dev");
    let services = setup.env.services();
    let payload = merge_run_payload(Some(&setup.task_head), Some(&setup.base), "dev");
    let cancellation = Cancellation::new();
    cancellation.cancel(CommandCancelReason::LeaseLost);
    let (context, mut receiver) =
        context_for(&services, CommandPayload::MergeRun(payload), cancellation);
    let (execution, events) = run_context(merge_executor(), context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Cancelled);
    assert!(execution.result.is_none());
    assert_eq!(
        execution.error.as_ref().map(|error| error.code.as_str()),
        Some("lease_lost")
    );
    assert_eq!(setup.env.head_of(&setup.repo, "dev"), dev_head);
    let task_branch = task_branch_name(TASK_ID).expect("branch");
    assert_eq!(
        setup.env.head_of(&setup.repo, &task_branch),
        setup.task_head
    );
    assert!(setup.worktree.exists());
    assert!(!has_signal(&events, "merge.started"));
    assert!(!has_signal(&events, "run.finished"));
}

#[tokio::test]
async fn already_merged_merge_is_idempotent_and_still_cleans_up() {
    let setup = prepare_task_branch(TestEnv::new("merge-already"));
    let services = setup.env.services();
    // Merge the task branch once without cleanup, then re-run the executor for the same run.
    let first = setup
        .env
        .worktree_service()
        .merge_to_default(&MergeToDefaultRequest::new(
            PROJECT_ID,
            TASK_ID,
            &setup.task_head,
            "dev",
        ))
        .expect("first merge");
    assert!(!first.already_merged);
    let dev_after_first = setup.env.head_of(&setup.repo, "dev");

    let payload = merge_run_payload(Some(&setup.task_head), Some(&setup.base), "dev");
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::MergeRun(payload),
        Cancellation::new(),
    );
    let (execution, _events) = run_context(merge_executor(), context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Succeeded);
    let result = expect_merge_result(&execution);
    assert!(result.merged);
    assert_eq!(
        result.merge_commit.as_deref(),
        Some(dev_after_first.as_str())
    );
    assert_eq!(result.post_merge_status.as_deref(), Some("already_merged"));
    assert_eq!(setup.env.head_of(&setup.repo, "dev"), dev_after_first);
    assert!(!setup.worktree.exists());
    let task_branch = task_branch_name(TASK_ID).expect("branch");
    assert!(!setup.env.branch_exists(&setup.repo, &task_branch));
}

#[tokio::test]
async fn merge_retry_after_completed_merge_cleanup_deleted_branch_is_idempotent() {
    let setup = prepare_task_branch(TestEnv::new("merge-deleted-branch-retry"));
    let services = setup.env.services();
    let payload = merge_run_payload(Some(&setup.task_head), Some(&setup.base), "dev");
    // First attempt merges, cleans up and deletes the task branch; its result is then lost.
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::MergeRun(payload.clone()),
        Cancellation::new(),
    );
    let (first_execution, _first_events) =
        run_context(merge_executor(), context, &mut receiver).await;
    assert_eq!(first_execution.status, CommandResultStatus::Succeeded);
    let first_result = expect_merge_result(&first_execution);
    assert!(first_result.merged);
    assert_eq!(first_result.post_merge_status.as_deref(), Some("merged"));
    let task_branch = task_branch_name(TASK_ID).expect("branch");
    assert!(
        !setup.env.branch_exists(&setup.repo, &task_branch),
        "cleanup after a completed merge deletes the task branch"
    );
    let dev_after_first = setup.env.head_of(&setup.repo, "dev");
    let rev_count_before_retry = setup
        .env
        .fixture_git_ok(&setup.repo, &["rev-list", "--count", "dev"]);
    let merge_count_before_retry = setup
        .env
        .fixture_git_ok(&setup.repo, &["rev-list", "--merges", "--count", "dev"]);

    // A replacement worker re-runs the same merge command after the branch is gone.
    let (retry_context, mut retry_receiver) = context_for(
        &services,
        CommandPayload::MergeRun(payload),
        Cancellation::new(),
    );
    let (retry_execution, retry_events) =
        run_context(merge_executor(), retry_context, &mut retry_receiver).await;
    assert_eq!(retry_execution.status, CommandResultStatus::Succeeded);
    let retry_result = expect_merge_result(&retry_execution);
    assert!(retry_result.merged);
    assert_eq!(
        retry_result.post_merge_status.as_deref(),
        Some("already_merged")
    );
    assert_eq!(
        retry_result.merge_commit.as_deref(),
        Some(dev_after_first.as_str())
    );
    assert_eq!(
        retry_result.target_head.as_deref(),
        Some(dev_after_first.as_str())
    );
    // Recovery must not create another Git merge commit or restore the deleted branch.
    assert_eq!(setup.env.head_of(&setup.repo, "dev"), dev_after_first);
    assert_eq!(
        setup
            .env
            .fixture_git_ok(&setup.repo, &["rev-list", "--count", "dev"]),
        rev_count_before_retry
    );
    assert_eq!(
        setup
            .env
            .fixture_git_ok(&setup.repo, &["rev-list", "--merges", "--count", "dev"]),
        merge_count_before_retry
    );
    assert!(!setup.env.branch_exists(&setup.repo, &task_branch));
    assert!(!setup.worktree.exists());
    assert!(has_signal(&retry_events, "cleanup"));
    assert!(has_signal(&retry_events, "run.finished"));
}

#[tokio::test]
async fn merge_retry_after_target_advanced_keeps_original_merge_commit_and_never_merges_twice() {
    let setup = prepare_task_branch(TestEnv::new("merge-retry-advanced-target"));
    let services = setup.env.services();
    let payload = merge_run_payload(Some(&setup.task_head), Some(&setup.base), "dev");
    // First attempt merges, cleans up and deletes the task branch; its result is then lost.
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::MergeRun(payload.clone()),
        Cancellation::new(),
    );
    let (first_execution, _first_events) =
        run_context(merge_executor(), context, &mut receiver).await;
    assert_eq!(first_execution.status, CommandResultStatus::Succeeded);
    let first_result = expect_merge_result(&first_execution);
    assert!(first_result.merged);
    assert_eq!(first_result.post_merge_status.as_deref(), Some("merged"));
    let original_merge_commit = first_result
        .merge_commit
        .clone()
        .expect("original merge commit");
    assert_eq!(
        first_result.target_head.as_deref(),
        Some(original_merge_commit.as_str())
    );
    let task_branch = task_branch_name(TASK_ID).expect("branch");
    assert!(!setup.env.branch_exists(&setup.repo, &task_branch));

    // An unrelated commit advances dev after the lost merge result.
    let newer_target_head = setup.env.commit_file(
        &setup.repo,
        "unrelated.txt",
        "later work\n",
        "unrelated dev commit",
    );
    assert_ne!(newer_target_head, original_merge_commit);
    let merge_count_before_retry = setup
        .env
        .fixture_git_ok(&setup.repo, &["rev-list", "--merges", "--count", "dev"]);

    // A replacement worker retries the merge after the lease expired.
    let (retry_context, mut retry_receiver) = context_for(
        &services,
        CommandPayload::MergeRun(payload),
        Cancellation::new(),
    );
    let (retry_execution, retry_events) =
        run_context(merge_executor(), retry_context, &mut retry_receiver).await;
    assert_eq!(retry_execution.status, CommandResultStatus::Succeeded);
    let retry_result = expect_merge_result(&retry_execution);
    assert!(retry_result.merged);
    assert_eq!(
        retry_result.post_merge_status.as_deref(),
        Some("already_merged")
    );
    assert_eq!(
        retry_result.merge_commit.as_deref(),
        Some(original_merge_commit.as_str()),
        "retry must report the original merge SHA, not the newer target head"
    );
    assert_eq!(
        retry_result.target_head.as_deref(),
        Some(newer_target_head.as_str()),
        "retry must report the unchanged newer target head"
    );
    assert_eq!(setup.env.head_of(&setup.repo, "dev"), newer_target_head);
    assert_eq!(
        setup
            .env
            .fixture_git_ok(&setup.repo, &["rev-list", "--merges", "--count", "dev"]),
        merge_count_before_retry
    );
    assert!(!setup.env.branch_exists(&setup.repo, &task_branch));
    assert!(!setup.worktree.exists());
    assert!(has_signal(&retry_events, "merge.finished"));
    assert!(has_signal(&retry_events, "cleanup"));
    assert!(has_signal(&retry_events, "run.finished"));
}

#[tokio::test]
async fn merge_fails_when_task_branch_is_missing_and_never_merged() {
    let setup = prepare_task_branch(TestEnv::new("merge-missing-unmerged"));
    let task_branch = task_branch_name(TASK_ID).expect("branch");
    let cleanup = setup
        .env
        .worktree_service()
        .cleanup(&CleanupRequest::new(PROJECT_ID, TASK_ID))
        .expect("cleanup worktree");
    assert_eq!(cleanup.removed_worktrees, vec![setup.worktree.clone()]);
    assert!(
        cleanup.branch_present,
        "unmerged branch must be preserved by safe cleanup"
    );
    setup
        .env
        .fixture_git_ok(&setup.repo, &["branch", "-D", &task_branch]);
    assert!(!setup.env.branch_exists(&setup.repo, &task_branch));
    let dev_before = setup.env.head_of(&setup.repo, "dev");
    let services = setup.env.services();
    let payload = merge_run_payload(Some(&setup.task_head), Some(&setup.base), "dev");
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::MergeRun(payload),
        Cancellation::new(),
    );
    let (execution, events) = run_context(merge_executor(), context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("missing branch error");
    assert_eq!(error.code, "task_branch_missing");
    let result = expect_merge_result(&execution);
    assert!(!result.merged);
    assert!(result.merge_commit.is_none());
    assert_eq!(
        result.failure_reason.as_deref(),
        Some("task_branch_missing")
    );
    assert_eq!(
        result.post_merge_status.as_deref(),
        Some("target_unchanged")
    );
    assert_eq!(setup.env.head_of(&setup.repo, "dev"), dev_before);
    assert!(has_signal(&events, "failure"));
}

#[tokio::test]
async fn merge_conflict_evidence_and_errors_are_redacted() {
    let env = TestEnv::new("merge-redact");
    let repo = env.init_repo(PROJECT_ID);
    let secret_file = "password=TEST_MergeSecret.txt";
    let base = env.commit_file(&repo, secret_file, "base\n", "add conflict file");
    let prepared = env
        .worktree_service()
        .prepare(&PrepareRequest::new(PROJECT_ID, TASK_ID, RUN_ID))
        .expect("prepare");
    fs::write(prepared.path.join(secret_file), "task\n").expect("task change");
    let task_head = env
        .worktree_service()
        .commit_all(&prepared.path, "task change")
        .expect("commit")
        .expect("commit created");
    let dev_head = env.commit_file(&repo, secret_file, "dev\n", "dev change");
    let services = env.services();
    let payload = merge_run_payload(Some(&task_head), Some(&base), "dev");
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::MergeRun(payload),
        Cancellation::new(),
    );
    let (execution, events) = run_context(merge_executor(), context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    assert!(execution.error.is_some());
    let json = execution_json(&execution);
    let events_json = serde_json::to_string(
        &events
            .iter()
            .map(|event| event.payload.clone())
            .collect::<Vec<_>>(),
    )
    .expect("events json");
    for output in [&json, &events_json] {
        assert!(
            !output.contains("TEST_MergeSecret"),
            "secret leaked: {output}"
        );
        assert!(!output.contains(LEASE_TOKEN));
        assert!(!output.contains(WORKER_TOKEN));
        assert!(
            output.contains(REDACTED),
            "expected redaction marker: {output}"
        );
    }
    assert_eq!(env.head_of(&repo, "dev"), dev_head);
    assert!(has_signal(&events, "failure"));
}

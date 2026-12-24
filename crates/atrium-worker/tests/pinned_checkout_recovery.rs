//! Pinned verification retries use the real executor, Git and shell with scripted review only.

#[path = "p2_06_worker_support/mod.rs"]
mod support;

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use atrium_contracts::ids::{CommandId, LeaseId, RunId};
use atrium_contracts::worker::{CommandPayload, CommandResultPayload, CommandResultStatus};
use atrium_worker::exec::{CommandSpec, RunOptions};
use atrium_worker::executor::AtriumExecutor;
use atrium_worker::opencode::{FakeRuntime, FakeScript};
use atrium_worker::runtime::{
    Cancellation, CommandCancelReason, CommandExecutionResult, CommandHandler,
    PhaseAuthorizationError, PhaseBudgetGate, WorkerServices,
};
use atrium_worker::worktree::{PrepareRequest, WorktreeError, task_branch_name};
use support::*;

const RETRY_RUN: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e05";

fn wait_for_cancellation() -> &'static str {
    if cfg!(windows) {
        // Keep individual children short-lived on the Windows direct-child test runner.
        "for /L %i in (1,1,120) do @ping -n 2 127.0.0.1 >NUL"
    } else {
        "exec sleep 120"
    }
}

fn prepared_branch(env: &TestEnv) -> (PathBuf, String, String) {
    let repo = env.init_repo(PROJECT_ID);
    let base = env.head_of(&repo, "dev");
    let branch = task_branch_name(TASK_ID).unwrap();
    env.fixture_git_ok(&repo, &["checkout", "-b", &branch]);
    let head = env.commit_file(&repo, "feature.txt", "ready\n", "prepared implementation");
    env.fixture_git_ok(&repo, &["checkout", "dev"]);
    (repo, base, head)
}

async fn retry(env: &TestEnv, sha: &str, fake: &Arc<FakeRuntime>) -> CommandExecutionResult {
    retry_on(&env.services(), sha, fake, Cancellation::new()).await
}

async fn retry_on(
    services: &Arc<WorkerServices>,
    sha: &str,
    fake: &Arc<FakeRuntime>,
    stop: Cancellation,
) -> CommandExecutionResult {
    let mut payload = run_task_payload(Some(&verify_ok_command()));
    payload.verify_existing_sha = Some(sha.to_owned());
    payload.worktree.worktree_key = format!("{PROJECT_ID}/task-{TASK_ID}/run-{RETRY_RUN}");
    let (mut context, mut rx) = context_for(services, CommandPayload::RunTask(payload), stop);
    let command = Arc::make_mut(&mut context.command);
    command.run_id = Some(RunId::parse(RETRY_RUN).unwrap());
    command.command_id = CommandId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e12").unwrap();
    command.lease_id = LeaseId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e13").unwrap();
    let (result, _) =
        run_context(AtriumExecutor::with_runtime(fake.clone()), context, &mut rx).await;
    result
}

#[tokio::test]
async fn same_worker_waits_for_the_pinned_owner_and_can_cancel_a_waiting_replacement() {
    let env = TestEnv::new("pin-overlap");
    let (repo, base, head) = prepared_branch(&env);
    let services = env.services();
    let fake = Arc::new(FakeRuntime::new(FakeScript::success(approve_json())));
    let mut payload = run_task_payload(Some(wait_for_cancellation()));
    payload.verify_existing_sha = Some(head.clone());
    let cancel = Cancellation::new();
    let (context, mut rx) =
        context_for(&services, CommandPayload::RunTask(payload), cancel.clone());
    let executor = AtriumExecutor::with_runtime(fake.clone());
    let owner = tokio::spawn(async move { executor.handle(context).await });
    tokio::time::timeout(Duration::from_secs(60), async {
        while let Some(event) = rx.recv().await {
            if event.payload["signal"] == "verify.started" {
                return;
            }
        }
        panic!("verification did not start");
    })
    .await
    .unwrap();

    let waiting = Cancellation::new();
    let mut first = Box::pin(retry_on(&services, &head, &fake, waiting.clone()));
    assert!(
        tokio::time::timeout(Duration::from_millis(250), &mut first)
            .await
            .is_err(),
        "same-worker replacement must wait while the first verifier drains"
    );
    waiting.cancel(CommandCancelReason::LeaseLost);
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(2), first)
            .await
            .unwrap()
            .status,
        CommandResultStatus::Cancelled
    );
    assert!(env.worktree_path().exists());
    assert!(!owner.is_finished());
    let mut next = Box::pin(retry_on(&services, &head, &fake, Cancellation::new()));
    assert!(
        tokio::time::timeout(Duration::from_millis(250), &mut next)
            .await
            .is_err()
    );
    cancel.cancel(CommandCancelReason::LeaseLost);
    let (owner, replacement) = tokio::join!(owner, next);
    assert_eq!(owner.unwrap().status, CommandResultStatus::Cancelled);
    assert_eq!(
        replacement.status,
        CommandResultStatus::Succeeded,
        "{:?}",
        replacement.error
    );
    assert_eq!(fake.recorded().sessions.len(), 1);
    assert_eq!(env.head_of(&repo, "dev"), base);
    assert_eq!(
        env.head_of(&repo, &task_branch_name(TASK_ID).unwrap()),
        head
    );
}

#[tokio::test]
async fn pinned_retry_refuses_a_live_owner_and_preserves_a_dirty_cancelled_checkout() {
    let env = TestEnv::new("pinned-retry");
    let (repo, base, head) = prepared_branch(&env);
    let branch = task_branch_name(TASK_ID).unwrap();
    let services = env.services();
    let fake = Arc::new(FakeRuntime::new(FakeScript::success(approve_json())));
    let mut payload = run_task_payload(Some(wait_for_cancellation()));
    payload.verify_existing_sha = Some(head.clone());
    let cancel = Cancellation::new();
    let (context, mut rx) =
        context_for(&services, CommandPayload::RunTask(payload), cancel.clone());
    let executor = AtriumExecutor::with_runtime(fake.clone());
    let owner = tokio::spawn(async move { executor.handle(context).await });
    tokio::time::timeout(Duration::from_secs(60), async {
        while let Some(event) = rx.recv().await {
            if event.payload["signal"] == "verify.started" {
                return;
            }
        }
        panic!("pinned verification did not start");
    })
    .await
    .unwrap();

    // A replacement worker may already have the new lease before the old one hears the 409.
    let path = env.worktree_path();
    let registered = env.worktree_list(&repo);
    assert!(services.active_worktrees().is_active(&path));
    let busy = retry(&env, &head, &fake).await;
    assert_eq!(busy.status, CommandResultStatus::Failed);
    assert_eq!(
        busy.error.unwrap().details["worktree_error_kind"],
        "path_occupied"
    );
    assert!(!owner.is_finished());
    assert_eq!(env.worktree_list(&repo), registered);
    assert_eq!(env.status_porcelain(&path), "");

    fs::write(path.join("in-progress"), "keep this").unwrap();
    cancel.cancel(CommandCancelReason::LeaseLost);
    let cancelled = owner.await.unwrap();
    assert_eq!(cancelled.status, CommandResultStatus::Cancelled);
    assert_eq!(cancelled.error.unwrap().code, "lease_lost");
    assert!(!services.active_worktrees().is_active(&path));
    assert_eq!(fake.recorded().sessions.len(), 0);

    let result = retry(&env, &head, &fake).await;
    assert_eq!(result.status, CommandResultStatus::Failed);
    assert_eq!(env.worktree_list(&repo), registered);
    assert_eq!(fs::read(path.join("in-progress")).unwrap(), b"keep this");
    assert_eq!(env.head_of(&repo, &branch), head);
    assert_eq!(env.head_of(&repo, "dev"), base);
    assert_eq!(fake.recorded().sessions.len(), 0);
}

#[tokio::test]
async fn executor_releases_its_clean_pin_on_lease_loss_and_allows_the_replacement_to_verify() {
    assert_clean_retry(CommandCancelReason::LeaseLost).await;
}

#[tokio::test]
async fn heartbeat_cancellation_releases_the_pin_before_renewal_reports_lease_loss() {
    assert_clean_retry(CommandCancelReason::ServerRequested).await;
}

async fn assert_clean_retry(reason: CommandCancelReason) {
    let env = TestEnv::new("pin-executor");
    let (repo, base, head) = prepared_branch(&env);
    let services = env.services();
    let fake = Arc::new(FakeRuntime::new(FakeScript::success(approve_json())));
    let mut payload = run_task_payload(Some(wait_for_cancellation()));
    payload.verify_existing_sha = Some(head.clone());
    let cancel = Cancellation::new();
    let (context, mut rx) =
        context_for(&services, CommandPayload::RunTask(payload), cancel.clone());
    let executor = AtriumExecutor::with_runtime(fake.clone());
    let owner = tokio::spawn(async move { executor.handle(context).await });
    tokio::time::timeout(Duration::from_secs(60), async {
        while let Some(event) = rx.recv().await {
            if event.payload["signal"] == "verify.started" {
                return;
            }
        }
        panic!("verification did not start");
    })
    .await
    .unwrap();
    assert!(services.active_worktrees().is_active(&env.worktree_path()));
    cancel.cancel(reason);
    assert_eq!(owner.await.unwrap().status, CommandResultStatus::Cancelled);
    assert!(
        !env.worktree_path().exists(),
        "an abandoned checkout would block the next lease"
    );
    assert_eq!(
        fake.recorded().sessions,
        [] as [atrium_worker::opencode::CreateSessionRequest; 0]
    );
    let result = retry(&env, &head, &fake).await;
    assert_eq!(
        result.status,
        CommandResultStatus::Succeeded,
        "{:?}",
        result.error
    );
    assert_eq!(fake.recorded().sessions.len(), 1);
    assert_eq!(env.head_of(&repo, "dev"), base);
    assert_eq!(
        env.head_of(&repo, &task_branch_name(TASK_ID).unwrap()),
        head
    );
}

#[tokio::test]
async fn lease_loss_at_reviewer_authorization_releases_the_pin_without_a_prompt() {
    struct LostLease(Cancellation);
    impl PhaseBudgetGate for LostLease {
        fn authorize_phase<'a>(
            &'a self,
            phase: &'a str,
        ) -> std::pin::Pin<Box<dyn Future<Output = Result<(), PhaseAuthorizationError>> + Send + 'a>>
        {
            Box::pin(async move {
                assert_eq!(phase, "reviewer");
                self.0.cancel(CommandCancelReason::LeaseLost);
                Err(PhaseAuthorizationError::Cancelled)
            })
        }
    }
    let env = TestEnv::new("pin-review");
    let (_, _, head) = prepared_branch(&env);
    let fake = Arc::new(FakeRuntime::new(FakeScript::success(approve_json())));
    let mut payload = run_task_payload(Some(&verify_ok_command()));
    payload.verify_existing_sha = Some(head.clone());
    let cancel = Cancellation::new();
    let (mut context, mut rx) = context_for(
        &env.services(),
        CommandPayload::RunTask(payload),
        cancel.clone(),
    );
    context.phase_budget_gate = Some(Arc::new(LostLease(cancel)));
    let (result, _) =
        run_context(AtriumExecutor::with_runtime(fake.clone()), context, &mut rx).await;
    assert_eq!(result.status, CommandResultStatus::Cancelled);
    assert_eq!(
        fake.recorded().sessions,
        [] as [atrium_worker::opencode::CreateSessionRequest; 0]
    );
    assert!(!env.worktree_path().exists());
    assert_eq!(
        retry(&env, &head, &fake).await.status,
        CommandResultStatus::Succeeded
    );
}

#[tokio::test]
async fn lost_lease_during_pinned_verify_allows_a_new_run_after_the_owner_stops() {
    let env = TestEnv::new("pinned-owner");
    let (repo, base, head) = prepared_branch(&env);
    let branch = task_branch_name(TASK_ID).unwrap();
    let services = env.services();
    let request = PrepareRequest::new(PROJECT_ID, TASK_ID, RUN_ID).with_dirty_recovery(true);
    let prepared = services
        .worktree()
        .prepare_existing(&request, &head)
        .unwrap();
    let path = env.worktree_path();
    let active = services.active_worktrees().register(&path);
    let cancel = Cancellation::new();
    let runner = services.runner().clone();
    let spec = CommandSpec::shell(wait_for_cancellation()).cwd(&path);
    let options = RunOptions::new().with_cancel(cancel.exec_token());
    let owner = tokio::spawn(async move { runner.run(&spec, options).await });
    tokio::task::yield_now().await;
    let fake = Arc::new(FakeRuntime::new(FakeScript::success(approve_json())));
    let busy = retry(&env, &head, &fake).await;
    assert_eq!(busy.status, CommandResultStatus::Failed);
    assert!(!owner.is_finished());
    assert_eq!(fake.recorded().sessions.len(), 0);
    cancel.cancel(CommandCancelReason::LeaseLost);
    let result = owner.await.unwrap().unwrap();
    assert!(result.cancelled);
    assert!(
        result.exit.code.is_some() || result.exit.signal.is_some(),
        "the verifier must have started before cancellation"
    );
    assert_eq!(cancel.reason(), Some(CommandCancelReason::LeaseLost));
    services
        .worktree()
        .release_lost_verification(&request, &prepared)
        .unwrap();
    drop(active);
    assert!(!path.exists());

    let result = retry(&env, &head, &fake).await;
    assert_eq!(
        result.status,
        CommandResultStatus::Succeeded,
        "{:?}",
        result.error
    );
    let Some(CommandResultPayload::RunTask(run)) = result.result else {
        panic!("missing verification evidence");
    };
    assert_eq!(run.base_commit.as_deref(), Some(base.as_str()));
    assert_eq!(run.head_commit.as_deref(), Some(head.as_str()));
    assert_eq!(run.verify.unwrap().exit_code, Some(0));
    assert_eq!(fake.recorded().sessions.len(), 1);
    assert_eq!(
        fake.recorded().sessions[0].title,
        format!("run:{RETRY_RUN}:reviewer")
    );
    assert!(!path.exists());
    assert!(!env.worktree_list(&repo).contains(&branch));
    assert_eq!(env.head_of(&repo, &branch), head);
    assert_eq!(env.head_of(&repo, "dev"), base);
}

#[tokio::test]
async fn identical_unowned_checkout_in_the_managed_layout_is_still_occupied() {
    let env = TestEnv::new("foreign-pinned-checkout");
    let (repo, base, head) = prepared_branch(&env);
    let branch = task_branch_name(TASK_ID).unwrap();
    let path = env.worktree_path();
    env.fixture_git_ok(&repo, &["worktree", "add", &cli_path(&path), &branch]);
    let registered = env.worktree_list(&repo);
    let gitfile = fs::read(path.join(".git")).unwrap();
    let fake = Arc::new(FakeRuntime::new(FakeScript::success(approve_json())));
    let result = retry(&env, &head, &fake).await;
    assert_eq!(result.status, CommandResultStatus::Failed);
    assert_eq!(
        result.error.unwrap().details["worktree_error_kind"],
        "path_occupied"
    );
    assert_eq!(fake.recorded().sessions.len(), 0);
    assert_eq!(env.worktree_list(&repo), registered);
    assert_eq!(fs::read(path.join(".git")).unwrap(), gitfile);
    assert_eq!(env.status_porcelain(&path), "");
    assert_eq!(env.head_of(&repo, &branch), head);
    assert_eq!(env.head_of(&repo, "dev"), base);

    // The branch is now free, but another registered checkout still occupies this task.
    env.fixture_git_ok(&path, &["checkout", "--detach"]);
    let detached = env.worktree_list(&repo);
    let result = retry(&env, &head, &fake).await;
    assert_eq!(result.status, CommandResultStatus::Failed);
    assert_eq!(
        result.error.unwrap().details["worktree_error_kind"],
        "path_occupied"
    );
    assert_eq!(fake.recorded().sessions.len(), 0);
    assert_eq!(env.worktree_list(&repo), detached);
}

#[test]
fn owner_preserves_dirty_interrupted_locked_and_replaced_checkouts() {
    let env = TestEnv::new("pinned-release");
    let (repo, base, head) = prepared_branch(&env);
    let branch = task_branch_name(TASK_ID).unwrap();
    let service = env.worktree_service();
    let request = PrepareRequest::new(PROJECT_ID, TASK_ID, RUN_ID).with_dirty_recovery(true);
    let prepared = service.prepare_existing(&request, &head).unwrap();
    let path = &prepared.path;
    let admin = PathBuf::from(
        env.fixture_git_ok(path, &["rev-parse", "--absolute-git-dir"])
            .trim(),
    );
    let release = || service.release_lost_verification(&request, &prepared);

    fs::write(path.join("feature.txt"), "unsaved\n").unwrap();
    assert!(matches!(
        release(),
        Err(WorktreeError::WorktreeDirty { .. })
    ));
    assert_eq!(fs::read(path.join("feature.txt")).unwrap(), b"unsaved\n");
    fs::write(path.join("feature.txt"), "ready\n").unwrap();
    fs::write(admin.join("MERGE_HEAD"), format!("{base}\n")).unwrap();
    assert!(matches!(
        release(),
        Err(WorktreeError::WorktreeDirty { .. })
    ));
    assert!(admin.join("MERGE_HEAD").is_file());
    fs::remove_file(admin.join("MERGE_HEAD")).unwrap();
    fs::write(admin.join("index.lock"), "busy").unwrap();
    assert!(release().is_err());
    assert_eq!(fs::read(admin.join("index.lock")).unwrap(), b"busy");
    fs::remove_file(admin.join("index.lock")).unwrap();
    env.fixture_git_ok(&repo, &["worktree", "lock", &cli_path(path)]);
    assert!(release().is_err());
    assert!(env.worktree_list(&repo).contains("locked"));
    env.fixture_git_ok(&repo, &["worktree", "unlock", &cli_path(path)]);

    env.fixture_git_ok(&repo, &["worktree", "remove", &cli_path(path)]);
    env.fixture_git_ok(&repo, &["worktree", "add", &cli_path(path), &branch]);
    let registered = env.worktree_list(&repo);
    assert!(
        release().is_err(),
        "stale owner must not remove a replacement"
    );
    assert_eq!(env.worktree_list(&repo), registered);
    assert_eq!(env.head_of(path, "HEAD"), head);
    assert_eq!(env.head_of(&repo, "dev"), base);
}

#[test]
fn owner_preserves_changed_refs_even_when_the_checkout_is_clean() {
    for advance_base in [true, false] {
        let env = TestEnv::new("pinned-change");
        let (repo, base, head) = prepared_branch(&env);
        let service = env.worktree_service();
        let request = PrepareRequest::new(PROJECT_ID, TASK_ID, RUN_ID);
        let prepared = service.prepare_existing(&request, &head).unwrap();
        let changed = if advance_base { &repo } else { &prepared.path };
        let updated = env.commit_file(changed, "another.txt", "change\n", "new work");
        assert!(
            service
                .release_lost_verification(&request, &prepared)
                .is_err()
        );
        let retry = PrepareRequest::new(PROJECT_ID, TASK_ID, RETRY_RUN);
        let error = service.prepare_existing(&retry, &head).unwrap_err();
        if advance_base {
            assert!(matches!(error, WorktreeError::InvalidCommit(_)));
            assert_eq!(env.head_of(&prepared.path, "HEAD"), head);
            assert_eq!(env.head_of(&repo, "dev"), updated);
        } else {
            assert!(matches!(error, WorktreeError::BranchHeadMismatch { .. }));
            assert_eq!(env.head_of(&prepared.path, "HEAD"), updated);
            assert_eq!(env.head_of(&repo, "dev"), base);
        }
    }
}

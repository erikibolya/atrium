//! Minimal real-git + fake `OpenCode` runtime harness for AT-S10.
//!
//! The AT-S10 server tests resolve models at claim time; this harness executes a claimed
//! `RunTaskPayload` through the real worker executor so tests can observe the model actually
//! dispatched to the independent reviewer session, not just the payload field.

#![allow(dead_code, clippy::too_many_lines)]

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use atrium_contracts::ids::{CommandId, LeaseId, ProjectId, RunId, TaskId, WorkerId};
use atrium_contracts::time::Timestamp;
use atrium_contracts::worker::{
    CommandEnvelope, CommandKind, CommandPayload, RunTaskPayload, WORKER_PROTOCOL_VERSION,
};
use atrium_core::redaction::RedactionConfig;
use atrium_worker::config::{
    DATA_DIR_ENV, OPENCODE_BIN_ENV, REPO_ROOT_ENV, RUNTIME_ENV, SERVER_URL_ENV, TMP_ROOT_ENV,
    TOKEN_FILE_ENV, TOOLCHAIN_PATH_ENV, WORKTREE_ROOT_ENV, WorkerConfig,
};
use atrium_worker::executor::AtriumExecutor;
use atrium_worker::opencode::{FakeRuntime, FakeScript, OpenCodeRuntime};
use atrium_worker::runtime::{
    Cancellation, CommandContext, CommandExecutionResult, CommandHandler, EventSink, WorkerServices,
};
use uuid::Uuid;

const WORKER_TOKEN: &str = "atr_agt_TEST_at_s10_review_dispatch_0123456789abcdefghij";
const WORKER_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e0d";
const LEASE_TOKEN: &str = "TEST_ATS10_lease_token_secret_7c1e";

static TEST_SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn unique_root() -> PathBuf {
    let id = TEST_SEQUENCE.fetch_add(1, Ordering::SeqCst);
    std::env::temp_dir().join(format!("at10w{:x}{:x}", std::process::id() & 0xfff, id))
}

fn cli_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn run_git(cwd: &Path, args: &[&str], home: &Path, tmp: &Path) -> String {
    let output = Command::new("git")
        .args([
            "-c",
            "core.autocrlf=false",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "user.name=Atrium Fixture",
            "-c",
            "user.email=fixture@atrium.invalid",
        ])
        .args(args)
        .current_dir(cwd)
        .env_clear()
        .env("PATH", crate::support::fixture_toolchain(None))
        .env("HOME", home)
        .env("TMPDIR", tmp)
        .env("LC_ALL", "C")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .output()
        .expect("run fixture git");
    assert!(
        output.status.success(),
        "fixture git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// Real repo/worktree/worker-service harness backed by a fake `OpenCode` runtime.
pub(crate) struct WorkerDispatchHarness {
    root: PathBuf,
    repo_root: PathBuf,
    fixture_home: PathBuf,
    fixture_tmp: PathBuf,
    services: Arc<WorkerServices>,
}

impl WorkerDispatchHarness {
    /// Creates a disposable worker environment with a real git repository for `project_id`.
    pub(crate) fn new(project_id: Uuid) -> Self {
        let root = unique_root();
        let data_dir = root.join("d");
        let repo_root = root.join("r");
        let worktree_root = root.join("w");
        let tmp_root = root.join("t");
        let toolchain_dir = root.join("b");
        let fixture_home = root.join("h");
        let fixture_tmp = root.join("p");
        for dir in [
            &data_dir,
            &repo_root,
            &worktree_root,
            &tmp_root,
            &toolchain_dir,
            &fixture_home,
            &fixture_tmp,
        ] {
            fs::create_dir_all(dir).expect("create worker test dir");
        }
        let token_file = root.join("worker.token");
        fs::write(&token_file, format!("{WORKER_TOKEN}\n")).expect("write token file");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&token_file, fs::Permissions::from_mode(0o600))
                .expect("chmod token file");
        }
        let root = fs::canonicalize(&root).expect("canonical root");
        let config = build_config(
            &data_dir,
            &repo_root,
            &worktree_root,
            &tmp_root,
            &toolchain_dir,
            &token_file,
        );
        let harness = Self {
            fixture_home: fs::canonicalize(fixture_home).expect("canonical home"),
            fixture_tmp: fs::canonicalize(fixture_tmp).expect("canonical tmp"),
            repo_root: fs::canonicalize(&repo_root).expect("canonical repo root"),
            services: Arc::new(WorkerServices::build(Arc::new(config)).expect("worker services")),
            root: root.clone(),
        };
        let repo = harness.repo_root.join(project_id.to_string());
        fs::create_dir_all(&repo).expect("create repo");
        run_git(
            &repo,
            &["init", "-b", "dev"],
            &harness.fixture_home,
            &harness.fixture_tmp,
        );
        fs::write(repo.join("README.md"), "initial\n").expect("write readme");
        run_git(
            &repo,
            &["add", "README.md"],
            &harness.fixture_home,
            &harness.fixture_tmp,
        );
        run_git(
            &repo,
            &["commit", "-m", "initial commit"],
            &harness.fixture_home,
            &harness.fixture_tmp,
        );
        harness
    }

    /// Executes `payload` through the real worker executor and returns the reviewer session model
    /// actually dispatched by the executor.
    pub(crate) async fn execute_claimed_payload(
        &self,
        project_id: Uuid,
        task_id: Uuid,
        payload: RunTaskPayload,
    ) -> DispatchOutcome {
        let expected_agent_model = payload
            .implementation
            .as_ref()
            .and_then(|config| config.model.clone())
            .or_else(|| payload.agent_model.clone());
        let expected_reviewer_model = payload
            .reviewer
            .as_ref()
            .and_then(|config| config.model.clone())
            .or_else(|| payload.reviewer_model.clone());
        let mut agent_script = FakeScript::success("Implemented the approved change.")
            .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
        if let Some(model) = expected_agent_model {
            agent_script.model = Some(model);
        }
        let mut reviewer_script = FakeScript::success(
            r#"{"verdict":"approve","summary":"Approved after independent review.","findings":[],"feedback":"Looks good."}"#,
        );
        if let Some(model) = expected_reviewer_model {
            reviewer_script.model = Some(model);
        }
        let fake = Arc::new(FakeRuntime::with_scripts(vec![
            agent_script,
            reviewer_script,
        ]));
        let runtime: Arc<dyn OpenCodeRuntime> = Arc::clone(&fake) as Arc<dyn OpenCodeRuntime>;
        let executor = AtriumExecutor::with_runtime(runtime);
        let (context, mut receiver) = context_for(&self.services, project_id, task_id, payload);
        let execution: CommandExecutionResult = executor.handle(context).await;
        while receiver.try_recv().is_ok() {}
        let recorded = fake.recorded();
        assert_eq!(
            recorded.sessions.len(),
            2,
            "expected agent and independent reviewer sessions; execution={execution:?}"
        );
        DispatchOutcome {
            execution_succeeded: execution.error.is_none(),
            execution_error: execution.error.map(|error| error.message),
            agent_session_model: recorded.sessions[0].model.clone(),
            reviewer_session_model: recorded.sessions[1].model.clone(),
            reviewer_session_title: Some(recorded.sessions[1].title.clone()),
            reviewer_prompt: recorded.prompts.get(1).cloned(),
        }
    }
}

fn build_config(
    data_dir: &Path,
    repo_root: &Path,
    worktree_root: &Path,
    tmp_root: &Path,
    toolchain_dir: &Path,
    token_file: &Path,
) -> WorkerConfig {
    let env = HashMap::from([
        (SERVER_URL_ENV.to_owned(), "http://127.0.0.1:9".to_owned()),
        (TOKEN_FILE_ENV.to_owned(), cli_path(token_file)),
        (DATA_DIR_ENV.to_owned(), cli_path(data_dir)),
        (REPO_ROOT_ENV.to_owned(), cli_path(repo_root)),
        (WORKTREE_ROOT_ENV.to_owned(), cli_path(worktree_root)),
        (TMP_ROOT_ENV.to_owned(), cli_path(tmp_root)),
        (
            TOOLCHAIN_PATH_ENV.to_owned(),
            crate::support::fixture_toolchain(Some(toolchain_dir)),
        ),
        (OPENCODE_BIN_ENV.to_owned(), "missing-opencode".to_owned()),
        (RUNTIME_ENV.to_owned(), "opencode".to_owned()),
    ]);
    WorkerConfig::from_lookup(|name| env.get(name).cloned()).expect("worker config")
}

impl Drop for WorkerDispatchHarness {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Observed models of the sessions actually dispatched by the worker executor.
#[derive(Debug)]
pub(crate) struct DispatchOutcome {
    pub(crate) execution_succeeded: bool,
    pub(crate) execution_error: Option<String>,
    pub(crate) agent_session_model: Option<String>,
    pub(crate) reviewer_session_model: Option<String>,
    pub(crate) reviewer_session_title: Option<String>,
    pub(crate) reviewer_prompt: Option<String>,
}

fn context_for(
    services: &Arc<WorkerServices>,
    project_id: Uuid,
    task_id: Uuid,
    payload: RunTaskPayload,
) -> (
    CommandContext,
    tokio::sync::mpsc::Receiver<atrium_contracts::worker::WorkerRunEvent>,
) {
    let issued_at = Timestamp::parse("2026-10-02T09:00:00.000Z").expect("timestamp");
    let expires_at =
        Timestamp::from_unix_millis(issued_at.unix_millis() + 60_000).expect("expires timestamp");
    let command = CommandEnvelope {
        protocol_version: WORKER_PROTOCOL_VERSION,
        command_id: CommandId::parse(&Uuid::now_v7().to_string()).expect("command id"),
        idempotency_key: format!("at-s10:{task_id}"),
        attempt: 1,
        kind: CommandKind::RunTask,
        lease_id: LeaseId::parse(&Uuid::now_v7().to_string()).expect("lease id"),
        lease_token: LEASE_TOKEN.to_owned(),
        project_id: ProjectId::parse(&project_id.to_string()).expect("project id"),
        task_id: Some(TaskId::parse(&task_id.to_string()).expect("task id")),
        run_id: Some(RunId::parse(&Uuid::now_v7().to_string()).expect("run id")),
        issued_at,
        expires_at,
        payload: CommandPayload::RunTask(payload),
    };
    let redaction = RedactionConfig::default()
        .with_known_secret(LEASE_TOKEN)
        .with_known_secret(WORKER_TOKEN);
    let (events, receiver) = EventSink::channel(redaction);
    let context = CommandContext {
        command: Arc::new(command),
        worker_id: WorkerId::parse(WORKER_ID).expect("worker id"),
        lease_expires_at: expires_at,
        events,
        cancellation: Cancellation::new(),
        services: Arc::clone(services),
        phase_budget_gate: None,
    };
    (context, receiver)
}

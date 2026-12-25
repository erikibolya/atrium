#![allow(dead_code, clippy::too_many_lines, clippy::similar_names)]

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use atrium_contracts::common::Metadata;
use atrium_contracts::domain::{MergePolicy, TaskKind};
use atrium_contracts::ids::{CommandId, LeaseId, ProjectId, RunId, Sha256Hash, TaskId, WorkerId};
use atrium_contracts::time::Timestamp;
use atrium_contracts::worker::{
    CommandEnvelope, CommandPayload, MergeRunPayload, ProjectRepoContext, PromptPayload,
    ReviewerTemplate, RunTaskFeedback, RunTaskLimits, RunTaskPayload, RunTaskProject, RunTaskTask,
    WORKER_PROTOCOL_VERSION, WorktreeSpec,
};
use atrium_core::prompt::SECTION_VERDICT_CONTRACT;
use atrium_core::redaction::RedactionConfig;
use atrium_worker::config::{
    BUILD_CAPACITY_ENV, DATA_DIR_ENV, OPENCODE_BIN_ENV, REPO_ROOT_ENV, RUNTIME_ENV, SERVER_URL_ENV,
    TMP_ROOT_ENV, TOKEN_FILE_ENV, TOOLCHAIN_PATH_ENV, WORKTREE_ROOT_ENV, WorkerConfig,
};
use atrium_worker::executor::AtriumExecutor;
use atrium_worker::protocol::timestamp_now;
use atrium_worker::runtime::{
    Cancellation, CommandContext, CommandExecutionResult, CommandHandler, EventSink, WorkerServices,
};
use atrium_worker::worktree::WorktreeService;
use sha2::{Digest, Sha256};
use tokio::sync::mpsc;

pub const PROJECT_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00";
pub const TASK_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03";
pub const RUN_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e04";
pub const WORKER_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e0d";
pub const COMMAND_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10";
pub const LEASE_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e11";
pub const LEASE_TOKEN: &str = "TEST_P206_lease_token_secret_9f2a";
pub const WORKER_TOKEN: &str = "atr_agt_TEST_p206_worker_token_0123456789abcdefghij";

static TEST_SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn unique_name(label: &str) -> String {
    let _ = label;
    let id = TEST_SEQUENCE.fetch_add(1, Ordering::SeqCst);
    // Keep the temp root very short so Windows Git stays below MAX_PATH for real UUID task paths.
    format!("q{:x}{:x}", std::process::id() & 0xfff, id)
}

pub fn find_git_executable() -> PathBuf {
    let mut names: Vec<&str> = vec!["git"];
    if cfg!(windows) {
        names = vec!["git.exe", "git"];
    }
    let mut fallback: Option<PathBuf> = None;
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in &names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    let canonical = fs::canonicalize(&candidate).unwrap_or(candidate);
                    let parent_name = canonical
                        .parent()
                        .and_then(Path::file_name)
                        .map(|value| value.to_string_lossy().to_ascii_lowercase());
                    if cfg!(windows) && parent_name.as_deref() == Some("cmd") {
                        fallback.get_or_insert(canonical);
                        continue;
                    }
                    return canonical;
                }
            }
        }
    }
    if let Some(candidate) = fallback {
        return candidate;
    }
    if cfg!(windows) {
        for root in [
            "C:\\Program Files\\Git\\mingw64\\bin\\git.exe",
            "C:\\Program Files\\Git\\cmd\\git.exe",
        ] {
            let candidate = PathBuf::from(root);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    panic!("git executable not found in PATH");
}

pub fn extra_tool_dirs() -> Vec<PathBuf> {
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot")
            .map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from);
        vec![root.join("System32")]
    } else {
        ["/bin", "/usr/bin"]
            .into_iter()
            .map(PathBuf::from)
            .filter(|path| path.is_dir())
            .collect()
    }
}

pub fn cli_path(path: &Path) -> String {
    #[cfg(windows)]
    {
        let raw = path.to_string_lossy();
        let cleaned = if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
            format!(r"\\{rest}")
        } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
            rest.to_owned()
        } else {
            raw.into_owned()
        };
        cleaned.replace('\\', "/")
    }
    #[cfg(not(windows))]
    {
        path.to_string_lossy().into_owned()
    }
}

pub struct TestEnv {
    pub root: PathBuf,
    pub data_dir: PathBuf,
    pub repo_root: PathBuf,
    pub worktree_root: PathBuf,
    pub tmp_root: PathBuf,
    pub toolchain_dir: PathBuf,
    pub token_file: PathBuf,
    pub fixture_home: PathBuf,
    pub fixture_tmp: PathBuf,
    pub fixture_hooks: PathBuf,
    pub git_exe: PathBuf,
    pub git_dir: PathBuf,
}

impl TestEnv {
    pub fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(unique_name(label));
        // Single-letter roots keep Windows Git worktree metadata paths below MAX_PATH with UUID ids.
        let data_dir = root.join("d");
        let repo_root = root.join("r");
        let worktree_root = root.join("w");
        let tmp_root = root.join("t");
        let toolchain_dir = root.join("b");
        let fixture_home = root.join("h");
        let fixture_tmp = root.join("p");
        let fixture_hooks = root.join("k");
        for dir in [
            &data_dir,
            &repo_root,
            &worktree_root,
            &tmp_root,
            &toolchain_dir,
            &fixture_home,
            &fixture_tmp,
            &fixture_hooks,
        ] {
            fs::create_dir_all(dir).expect("create test dir");
        }
        let token_file = root.join("worker.token");
        fs::write(&token_file, format!("{WORKER_TOKEN}\n")).expect("write token file");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&token_file, fs::Permissions::from_mode(0o600))
                .expect("chmod token file");
        }
        let git_exe = find_git_executable();
        let git_dir =
            fs::canonicalize(git_exe.parent().expect("git parent")).expect("canonical git dir");
        let root = fs::canonicalize(&root).expect("canonical root");
        let canonical = |dir: PathBuf| fs::canonicalize(dir).expect("canonical dir");
        Self {
            data_dir: canonical(data_dir),
            repo_root: canonical(repo_root),
            worktree_root: canonical(worktree_root),
            tmp_root: canonical(tmp_root),
            toolchain_dir: canonical(toolchain_dir),
            fixture_home: canonical(fixture_home),
            fixture_tmp: canonical(fixture_tmp),
            fixture_hooks: canonical(fixture_hooks),
            token_file,
            git_exe,
            git_dir,
            root,
        }
    }

    pub fn toolchain_path_string(&self) -> String {
        let mut parts = vec![cli_path(&self.toolchain_dir), cli_path(&self.git_dir)];
        for dir in extra_tool_dirs() {
            parts.push(cli_path(&dir));
        }
        parts.join(if cfg!(windows) { ";" } else { ":" })
    }

    pub fn config(&self) -> WorkerConfig {
        self.config_with_extra_env(&[])
    }

    pub fn config_with_extra_env(&self, extra: &[(&str, &str)]) -> WorkerConfig {
        let mut env = HashMap::from([
            (SERVER_URL_ENV.to_owned(), "http://127.0.0.1:9".to_owned()),
            (
                TOKEN_FILE_ENV.to_owned(),
                self.token_file.to_string_lossy().into_owned(),
            ),
            (
                DATA_DIR_ENV.to_owned(),
                self.data_dir.to_string_lossy().into_owned(),
            ),
            (
                REPO_ROOT_ENV.to_owned(),
                self.repo_root.to_string_lossy().into_owned(),
            ),
            (
                WORKTREE_ROOT_ENV.to_owned(),
                self.worktree_root.to_string_lossy().into_owned(),
            ),
            (
                TMP_ROOT_ENV.to_owned(),
                self.tmp_root.to_string_lossy().into_owned(),
            ),
            (TOOLCHAIN_PATH_ENV.to_owned(), self.toolchain_path_string()),
            (OPENCODE_BIN_ENV.to_owned(), "missing-opencode".to_owned()),
            (RUNTIME_ENV.to_owned(), "opencode".to_owned()),
        ]);
        for (key, value) in extra {
            env.insert((*key).to_owned(), (*value).to_owned());
        }
        WorkerConfig::from_lookup(|name| env.get(name).cloned()).expect("worker config")
    }

    pub fn services(&self) -> Arc<WorkerServices> {
        self.services_with_extra_env(&[])
    }

    pub fn services_with_extra_env(&self, extra: &[(&str, &str)]) -> Arc<WorkerServices> {
        Arc::new(
            WorkerServices::build(Arc::new(self.config_with_extra_env(extra)))
                .expect("worker services"),
        )
    }

    pub fn services_with_build_capacity(&self, build_capacity: u32) -> Arc<WorkerServices> {
        let value = build_capacity.to_string();
        self.services_with_extra_env(&[(BUILD_CAPACITY_ENV, value.as_str())])
    }

    pub fn worktree_service(&self) -> WorktreeService {
        self.services().worktree().clone()
    }

    pub fn repo_path(&self, project_id: &str) -> PathBuf {
        self.repo_root.join(project_id)
    }

    pub fn fixture_command(&self, cwd: &Path, args: &[&str]) -> Command {
        let mut command = Command::new(&self.git_exe);
        let hooks = format!("core.hooksPath={}", cli_path(&self.fixture_hooks));
        for (key, value) in [
            ("core.autocrlf", "false"),
            ("core.safecrlf", "false"),
            ("core.fsmonitor", "false"),
            ("core.pager", "cat"),
            ("commit.gpgsign", "false"),
            ("tag.gpgsign", "false"),
            ("gc.auto", "0"),
            ("color.ui", "false"),
            ("user.name", "Atrium Fixture"),
            ("user.email", "fixture@atrium.invalid"),
        ] {
            command.arg("-c").arg(format!("{key}={value}"));
        }
        command.arg("-c").arg(hooks);
        command.args(args);
        command.current_dir(cwd);
        command.env_clear();
        let mut path_parts = vec![cli_path(&self.git_dir)];
        for dir in extra_tool_dirs() {
            path_parts.push(cli_path(&dir));
        }
        command.env(
            "PATH",
            path_parts.join(if cfg!(windows) { ";" } else { ":" }),
        );
        command.env("HOME", &self.fixture_home);
        if cfg!(windows) {
            command.env("USERPROFILE", &self.fixture_home);
            if let Some(system_root) = std::env::var_os("SystemRoot") {
                command.env("SystemRoot", system_root);
            }
        }
        command.env("TMPDIR", &self.fixture_tmp);
        command.env("TMP", &self.fixture_tmp);
        command.env("TEMP", &self.fixture_tmp);
        command.env("LC_ALL", "C");
        command.env("GIT_CONFIG_NOSYSTEM", "1");
        command.env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        );
        command.env("GIT_TERMINAL_PROMPT", "0");
        command.stdin(Stdio::null());
        command
    }

    pub fn fixture_git(&self, cwd: &Path, args: &[&str]) -> (bool, String, String) {
        let output = self
            .fixture_command(cwd, args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .expect("run fixture git");
        (
            output.status.success(),
            String::from_utf8_lossy(&output.stdout).into_owned(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    }

    pub fn fixture_git_ok(&self, cwd: &Path, args: &[&str]) -> String {
        let (success, stdout, stderr) = self.fixture_git(cwd, args);
        assert!(
            success,
            "fixture git {:?} failed in {}: {}",
            args,
            cwd.display(),
            stderr
        );
        stdout
    }

    pub fn init_repo(&self, project_id: &str) -> PathBuf {
        let repo = self.repo_path(project_id);
        fs::create_dir_all(&repo).expect("create repo");
        self.fixture_git_ok(&repo, &["init", "-b", "dev"]);
        fs::write(repo.join("README.md"), "initial\n").expect("write readme");
        fs::write(repo.join("verify-marker.txt"), "marker\n").expect("write marker");
        self.fixture_git_ok(&repo, &["add", "README.md", "verify-marker.txt"]);
        self.fixture_git_ok(&repo, &["commit", "-m", "initial commit"]);
        repo
    }

    pub fn commit_file(&self, repo: &Path, relative: &str, content: &str, message: &str) -> String {
        let path = repo.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(&path, content).expect("write file");
        self.fixture_git_ok(repo, &["add", relative]);
        self.fixture_git_ok(repo, &["commit", "-m", message]);
        self.head_of(repo, "HEAD")
    }

    pub fn head_of(&self, repo: &Path, reference: &str) -> String {
        self.fixture_git_ok(repo, &["rev-parse", &format!("{reference}^{{commit}}")])
            .trim()
            .to_owned()
    }

    pub fn branch_exists(&self, repo: &Path, branch: &str) -> bool {
        self.fixture_git(
            repo,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("refs/heads/{branch}"),
            ],
        )
        .0
    }

    pub fn worktree_list(&self, repo: &Path) -> String {
        self.fixture_git_ok(repo, &["worktree", "list", "--porcelain"])
    }

    pub fn status_porcelain(&self, repo_or_worktree: &Path) -> String {
        self.fixture_git_ok(repo_or_worktree, &["status", "--porcelain"])
    }

    pub fn worktree_path(&self) -> PathBuf {
        self.worktree_root
            .join(PROJECT_ID)
            .join(format!("task-{TASK_ID}"))
            .join(format!("run-{RUN_ID}"))
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

pub fn host_git_config_snapshot() -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let mut homes: Vec<PathBuf> = Vec::new();
    for key in ["HOME", "USERPROFILE"] {
        if let Some(value) = std::env::var_os(key) {
            let path = PathBuf::from(value);
            if !homes.contains(&path) {
                homes.push(path);
            }
        }
    }
    let mut snapshot = Vec::new();
    for home in homes {
        for relative in [".gitconfig", ".config/git/config"] {
            let path = home.join(relative);
            let content = fs::read(&path).ok();
            snapshot.push((path, content));
        }
    }
    snapshot
}

pub fn prompt_payload(text: &str) -> PromptPayload {
    let digest = Sha256::digest(text.as_bytes());
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }
    PromptPayload {
        text: text.to_owned(),
        sha256: Sha256Hash::parse(&format!("sha256:{hex}")).expect("sha hash"),
        bytes: text.len() as u64,
    }
}

pub fn reviewer_template_text() -> String {
    format!(
        "You are the read-only reviewer for this task.\n{SECTION_VERDICT_CONTRACT}\nReturn exactly one JSON object."
    )
}

pub fn run_task_payload_with(
    verify_command: Option<&str>,
    kind: TaskKind,
    title: &str,
    reviewer_text: &str,
) -> RunTaskPayload {
    let task_branch = format!("atrium/task-{TASK_ID}");
    RunTaskPayload {
        verify_existing_sha: None,
        model: None,
        task: RunTaskTask {
            title: title.to_owned(),
            description: "Implement the task.".to_owned(),
            kind,
            priority: 1,
            role_key: Some("programmer".to_owned()),
            acceptance_criteria: Some("Verify passes and reviewer approves.".to_owned()),
            retry_guidance: None,
            model: None,
            run_attempt: 1,
            attempts_used: 1,
            max_attempts: 3,
        },
        project: RunTaskProject {
            name: "Test project".to_owned(),
            default_branch: "dev".to_owned(),
            repository_url: None,
            verify_command: verify_command.map(str::to_owned),
            review_policy: MergePolicy::FullAutonomy,
            settings: Metadata::new(),
        },
        worktree: WorktreeSpec {
            worktree_key: format!("{PROJECT_ID}/task-{TASK_ID}/run-{RUN_ID}"),
            branch: task_branch,
            base_ref: "dev".to_owned(),
        },
        agent_prompt: prompt_payload("Work on the task inside the prepared worktree."),
        agent_model: None,
        reviewer_model: None,
        reviewer_template: ReviewerTemplate {
            prompt: prompt_payload(reviewer_text),
            citations: Vec::new(),
            truncated: false,
        },
        feedback: RunTaskFeedback {
            previous_feedback: None,
            failure_reason: None,
            feedback_signature: None,
            same_signature_streak: 0,
            needs_attention_reason: None,
        },
        limits: RunTaskLimits {
            max_output_bytes: 64 * 1024,
            max_reviewer_evidence_bytes: 8 * 1024,
            ..RunTaskLimits::default()
        },
        attachments: Vec::new(),
        implementation: None,
        reviewer: None,
        review_diagnosis: None,
    }
}

pub fn run_task_payload(verify_command: Option<&str>) -> RunTaskPayload {
    run_task_payload_with(
        verify_command,
        TaskKind::Implementation,
        "Test task",
        &reviewer_template_text(),
    )
}

pub fn merge_run_payload(
    expected_head: Option<&str>,
    expected_base: Option<&str>,
    target_branch: &str,
) -> MergeRunPayload {
    MergeRunPayload {
        project: ProjectRepoContext {
            project_name: "Test project".to_owned(),
            default_branch: target_branch.to_owned(),
            repository_url: None,
        },
        task_branch: format!("atrium/task-{TASK_ID}"),
        target_branch: target_branch.to_owned(),
        expected_base_commit: expected_base.map(str::to_owned),
        require_verified_base: false,
        expected_head_commit: expected_head.map(str::to_owned),
        run_attempt: 1,
    }
}

pub fn context_for(
    services: &Arc<WorkerServices>,
    payload: CommandPayload,
    cancellation: Cancellation,
) -> (
    CommandContext,
    mpsc::Receiver<atrium_contracts::worker::WorkerRunEvent>,
) {
    let kind = payload.kind();
    let issued_at = timestamp_now();
    let expires_at = Timestamp::from_unix_millis(issued_at.unix_millis().saturating_add(60_000))
        .expect("expires timestamp");
    let task_id = TaskId::parse(TASK_ID).expect("task id");
    let run_id = RunId::parse(RUN_ID).expect("run id");
    let command = CommandEnvelope {
        protocol_version: WORKER_PROTOCOL_VERSION,
        command_id: CommandId::parse(COMMAND_ID).expect("command id"),
        idempotency_key: format!("p2_06:{kind:?}"),
        attempt: 1,
        kind,
        lease_id: LeaseId::parse(LEASE_ID).expect("lease id"),
        lease_token: LEASE_TOKEN.to_owned(),
        project_id: ProjectId::parse(PROJECT_ID).expect("project id"),
        task_id: Some(task_id),
        run_id: Some(run_id),
        issued_at,
        expires_at,
        payload,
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
        cancellation,
        services: Arc::clone(services),
        phase_budget_gate: None,
    };
    (context, receiver)
}

pub async fn run_context(
    executor: AtriumExecutor,
    context: CommandContext,
    receiver: &mut mpsc::Receiver<atrium_contracts::worker::WorkerRunEvent>,
) -> (
    CommandExecutionResult,
    Vec<atrium_contracts::worker::WorkerRunEvent>,
) {
    let result = executor.handle(context).await;
    let mut events = Vec::new();
    while let Ok(event) = receiver.try_recv() {
        events.push(event);
    }
    (result, events)
}

pub fn approve_json() -> String {
    r#"{"verdict":"approve","summary":"Changes look correct and complete.","findings":[{"file":"src/lib.rs","line":2,"severity":"minor","message":"Consider a doc comment."}],"feedback":"Approved with a minor note."}"#.to_owned()
}

pub fn reject_json() -> String {
    r#"{"verdict":"reject","summary":"The implementation is incomplete.","findings":[{"file":"src/lib.rs","line":1,"severity":"major","message":"Missing regression test for the new behavior."}],"feedback":"Add a regression test and resubmit."}"#.to_owned()
}

pub fn verify_ok_command() -> String {
    "echo verify-ok".to_owned()
}

pub fn verify_fail_command() -> String {
    if cfg!(windows) {
        "echo verify-bad & exit /b 1".to_owned()
    } else {
        "echo verify-bad; exit 1".to_owned()
    }
}

pub fn verify_dirty_command() -> String {
    if cfg!(windows) {
        "echo dirty>build-artifact.txt".to_owned()
    } else {
        "echo dirty > build-artifact.txt".to_owned()
    }
}

pub fn sleep_command() -> String {
    if cfg!(windows) {
        "ping -n 8 127.0.0.1 >NUL".to_owned()
    } else {
        "sleep 8".to_owned()
    }
}

pub fn duration_ms(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

pub fn execution_json(execution: &CommandExecutionResult) -> String {
    serde_json::to_string(&serde_json::json!({
        "status": execution.status,
        "result": execution.result,
        "error": execution.error,
        "usage": execution.usage,
        "artifacts": execution.artifacts,
    }))
    .expect("execution json")
}

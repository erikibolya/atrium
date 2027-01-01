//! AT-S02 real worker-to-server HTTP + real PostgreSQL end-to-end tests.
//!
//! These tests drive the real worker executor/HTTP client (or the full worker runtime loop)
//! against a live Atrium HTTP server backed by PostgreSQL, with deterministic fake `OpenCode`
//! runtimes only (no network model calls, no paid usage). They verify:
//!   * missing provider cost stays `cost_known = false` while explicit zero stays known zero;
//!   * cancellation preserves and delivers actual usage once;
//!   * repeated result delivery (accepted and late cancelled-command paths) is idempotent and the
//!     spend ledger/events/audits are written exactly once.

#![allow(clippy::too_many_lines, clippy::similar_names, clippy::assert_is_empty)]

mod p3_04_support;
#[path = "self_repair/model_availability.rs"]
mod self_repair_models;
#[path = "studio/worker_preview.rs"]
mod studio_worker_preview;
mod support;
#[path = "verify_existing/mod.rs"]
mod verify_existing;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use atrium_contracts::domain::{ReviewFinding, ReviewFindingSeverity};
use atrium_contracts::ids::{CommandId, WorkerId};
use atrium_contracts::worker::{
    ClaimRequest, CommandEnvelope, CommandKind, CommandResultPayload, CommandResultRequest,
    CommandResultStatus, CommitSummary, OpencodeCapability, RegisterRequest,
    WORKER_PROTOCOL_VERSION, WorkerCapabilities, WorkerCapacity,
};
use atrium_core::budget::BudgetLimit;
use atrium_core::redaction::RedactionConfig;
use atrium_server::budgets::{
    BudgetActor, BudgetLimitService, BudgetStatusService, ReplaceBudgetLimitsInput,
};
use atrium_server::queue::{CancelTaskRequest, QueueActor, QueueService};
use atrium_server::supervisor::SupervisorService;
use atrium_worker::client::{ClientError, WorkerClient};
use atrium_worker::config::{
    CAPACITY_ENV, DATA_DIR_ENV, HEARTBEAT_INTERVAL_ENV, LEASE_TTL_ENV, OPENCODE_BIN_ENV,
    POLL_INTERVAL_ENV, REPO_ROOT_ENV, RUNTIME_ENV, SERVER_URL_ENV, TMP_ROOT_ENV, TOKEN_FILE_ENV,
    TOOLCHAIN_PATH_ENV, WORKTREE_ROOT_ENV, WorkerConfig, build_commit, worker_version,
};
use atrium_worker::design_generation::DesignGenerationHandler;
use atrium_worker::exec::{CancelToken, CommandRunner};
use atrium_worker::executor::AtriumExecutor;
use atrium_worker::opencode::{
    BoxFuture, CreateSessionRequest, EventCallback, EventMode, FakeOpenCodeServer, FakeRuntime,
    FakeScript, FakeServerConfig, FakeUsageEvent, FakeUsageEventFormat, OpenCodeClient,
    OpenCodeConfig, OpenCodeError, OpenCodeEvent, OpenCodeResult, OpenCodeRuntime, RuntimeHealth,
    RuntimeScope, SessionInfo, SessionStats, StreamOptions, StreamOutcome, TranscriptSummary,
};
use atrium_worker::protocol::timestamp_now;
use atrium_worker::renderer::upload::UnconfiguredRenderArtifactUploader;
use atrium_worker::runtime::{
    Cancellation, CommandCancelReason, CommandContext, CommandExecutionResult, CommandHandler,
    EventSink, HandlerFuture, WorkerRuntime, WorkerServices,
};
use serde_json::json;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use uuid::Uuid;

use axum::http::Method;
use p3_04_support::{
    TestApp, add_membership, create_agent_token, login, seed_account, seed_project, seed_task,
    send_json,
};
use support::db::migrated_test_db_or_skip;
use support::fixture_toolchain;

const WORKER_SCOPES: &[&str] = &[
    "worker:register",
    "worker:heartbeat",
    "worker:claim",
    "worker:lease",
    "worker:events",
    "worker:result",
];

static TEST_SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn cli_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn run_fixture_git(repo: &Path, args: &[&str], home: &Path, tmp: &Path) {
    fixture_git_output(repo, args, home, tmp);
}

fn fixture_git_output(repo: &Path, args: &[&str], home: &Path, tmp: &Path) -> Vec<u8> {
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
        .current_dir(repo)
        .env_clear()
        .env("PATH", fixture_toolchain(None))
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
    output.stdout
}

struct WorkerFixture {
    root: PathBuf,
    data_dir: PathBuf,
    repo_root: PathBuf,
    worktree_root: PathBuf,
    tmp_root: PathBuf,
    toolchain_dir: PathBuf,
    token_file: PathBuf,
}

impl WorkerFixture {
    fn new(project_id: Uuid, token: &str) -> Self {
        let id = TEST_SEQUENCE.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!("atrium-s02-e2e-{}-{id}", std::process::id()));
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
            fs::create_dir_all(dir).expect("create worker dir");
        }
        fs::create_dir_all(&toolchain_dir).expect("toolchain dir");
        let token_file = root.join("worker.token");
        fs::write(&token_file, format!("{token}\n")).expect("write token file");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&token_file, fs::Permissions::from_mode(0o600))
                .expect("chmod token file");
        }
        let root = fs::canonicalize(&root).expect("canonical root");
        let fixture_home = fs::canonicalize(fixture_home).expect("canonical home");
        let fixture_tmp = fs::canonicalize(fixture_tmp).expect("canonical tmp");
        let repo_root_canonical = fs::canonicalize(&repo_root).expect("canonical repo root");
        let repo = repo_root_canonical.join(project_id.to_string());
        fs::create_dir_all(&repo).expect("create repo");
        run_fixture_git(&repo, &["init", "-b", "dev"], &fixture_home, &fixture_tmp);
        fs::write(repo.join("README.md"), "initial\n").expect("write readme");
        run_fixture_git(&repo, &["add", "README.md"], &fixture_home, &fixture_tmp);
        run_fixture_git(
            &repo,
            &["commit", "-m", "initial commit"],
            &fixture_home,
            &fixture_tmp,
        );
        Self {
            root,
            data_dir: fs::canonicalize(data_dir).expect("canonical data"),
            repo_root: repo_root_canonical,
            worktree_root: fs::canonicalize(worktree_root).expect("canonical worktree"),
            tmp_root: fs::canonicalize(tmp_root).expect("canonical tmp"),
            toolchain_dir: fs::canonicalize(toolchain_dir).expect("canonical toolchain"),
            token_file: fs::canonicalize(token_file).expect("canonical token"),
        }
    }

    fn config(&self, server_url: &str) -> WorkerConfig {
        self.config_with_lease_ttl(server_url, "1500")
    }

    fn config_with_lease_ttl(&self, server_url: &str, lease_ttl_ms: &str) -> WorkerConfig {
        let env = HashMap::from([
            (SERVER_URL_ENV.to_owned(), server_url.to_owned()),
            (TOKEN_FILE_ENV.to_owned(), cli_path(&self.token_file)),
            (DATA_DIR_ENV.to_owned(), cli_path(&self.data_dir)),
            (REPO_ROOT_ENV.to_owned(), cli_path(&self.repo_root)),
            (WORKTREE_ROOT_ENV.to_owned(), cli_path(&self.worktree_root)),
            (TMP_ROOT_ENV.to_owned(), cli_path(&self.tmp_root)),
            (
                TOOLCHAIN_PATH_ENV.to_owned(),
                fixture_toolchain(Some(&self.toolchain_dir)),
            ),
            (OPENCODE_BIN_ENV.to_owned(), "missing-opencode".to_owned()),
            (RUNTIME_ENV.to_owned(), "fake".to_owned()),
            (CAPACITY_ENV.to_owned(), "1".to_owned()),
            (POLL_INTERVAL_ENV.to_owned(), "20".to_owned()),
            (HEARTBEAT_INTERVAL_ENV.to_owned(), "25".to_owned()),
            (LEASE_TTL_ENV.to_owned(), lease_ttl_ms.to_owned()),
        ]);
        WorkerConfig::from_lookup(|name| env.get(name).cloned()).expect("worker config")
    }
}

impl Drop for WorkerFixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

struct LiveServer {
    url: String,
    handle: JoinHandle<()>,
}

impl LiveServer {
    async fn spawn(router: axum::Router) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        Self {
            url: format!("http://{addr}"),
            handle,
        }
    }
}

impl Drop for LiveServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

async fn seed_project_task_for_worker(pool: &PgPool, slug: &str) -> (Uuid, Uuid, Uuid) {
    let owner = seed_account(pool, &format!("{slug}@at-s02-e2e.test"), "member").await;
    let project = seed_project(pool, slug, owner).await;
    let task = seed_task(pool, project, &format!("Task {slug}")).await;
    sqlx::query(
        "UPDATE projects SET verify_command = 'git --version', settings = $1::jsonb WHERE id = $2",
    )
    .bind(
        json!({
            "ai_budget": {
                "agent_input_tokens": 40,
                "agent_output_tokens": 20,
                "reviewer_input_tokens": 20,
                "reviewer_output_tokens": 10,
                "pricing": {
                    "input_micros_per_million_tokens": 1_000_000,
                    "output_micros_per_million_tokens": 1_000_000
                }
            }
        })
        .to_string(),
    )
    .bind(project)
    .execute(pool)
    .await
    .expect("configure project");
    let actor = BudgetActor::system();
    BudgetLimitService::new(pool.clone())
        .replace_limits(
            project,
            &ReplaceBudgetLimitsInput {
                project_limit: BudgetLimit::new(Some(10_000), None),
                daily_limit: BudgetLimit::new(Some(10_000), None),
                task_limits: Vec::new(),
                expected_revision: None,
                if_match: None,
            },
            OffsetDateTime::now_utc(),
            None,
            &actor,
        )
        .await
        .expect("limits");
    (owner, project, task)
}

/// The test checks the actual file on dev before a separate verifier can close the task.
async fn accept_checked_merge(app: &TestApp, project: Uuid, task: Uuid, merge: &str, file: &str) {
    use sha2::{Digest, Sha256};
    let verifier = seed_account(&app.pool, "verifier@at-s02-e2e.test", "owner").await;
    let token = p3_04_support::create_pat(
        &app.pool,
        verifier,
        &[project],
        &["acceptance:verify"],
        false,
        "Functional acceptance",
    )
    .await;
    let pending = send_json(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project}/acceptance"),
        p3_04_support::bearer_headers(&token),
        None,
    )
    .await;
    assert_eq!(pending.status, 200, "{}", pending.text);
    let item = &pending.body["items"][0];
    assert_eq!(item["task_id"], json!(task));
    assert_eq!(item["status"], "blocked");
    assert_eq!(item["reason"], "goal_evidence_missing");
    assert_eq!(item["build_commit"], merge);
    assert_eq!(item["checks"][0]["key"], "original");
    let evidence = format!("sha256:{:x}", Sha256::digest(file.as_bytes()));
    let observed = OffsetDateTime::now_utc();
    let reported = send_json(
        app,
        Method::POST,
        &format!("/api/v1/tasks/{task}/acceptance"),
        p3_04_support::bearer_headers(&token),
        Some(
            &json!({"version":item["version"],"expected_revision":item["revision"],
            "build_commit":merge,"check_key":"original","result":"passed","assertions":1,
            "observed_at_ms":observed.unix_timestamp()*1000+i64::from(observed.millisecond()),
            "evidence":evidence}),
        ),
    )
    .await;
    assert_eq!(reported.status, 200, "{}", reported.text);
    assert_eq!(reported.body["status"], "done");
    let stored: (String, String) = sqlx::query_as(
        "SELECT t.status,r.observation->>'evidence' FROM tasks t
         JOIN goal_acceptance_plans a ON a.task_id=t.id AND a.accepted_at IS NOT NULL
         JOIN goal_acceptance_reports r ON r.version=a.version AND r.outcome='passed'
         WHERE t.id=$1 AND a.build_commit=$2",
    )
    .bind(task)
    .bind(merge)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(stored, ("done".into(), evidence));
}

fn approve_json() -> String {
    r#"{"verdict":"approve","summary":"Approved after independent review.","findings":[],"feedback":"Looks good."}"#.to_owned()
}

/// Instance default model resolved by the server for the seeded `programmer` role.
const S02_AGENT_MODEL: &str = "deepseek/deepseek-flash";
/// Instance default model resolved by the server for the seeded `reviewer` role.
const S02_REVIEWER_MODEL: &str = "openai/gpt-6.3-astra#high";

fn s02_agent_script(summary: impl Into<String>) -> FakeScript {
    let mut script = FakeScript::success(summary);
    script.model = Some(S02_AGENT_MODEL.to_owned());
    script
}

fn s02_reviewer_script(summary: impl Into<String>) -> FakeScript {
    let mut script = FakeScript::success(summary);
    script.model = Some(S02_REVIEWER_MODEL.to_owned());
    script
}

async fn wait_for_worker_registration(pool: &PgPool, timeout: Duration) {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        let workers: i64 = sqlx::query_scalar("SELECT count(*) FROM workers")
            .fetch_one(pool)
            .await
            .expect("worker count");
        if workers > 0 {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for worker registration"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn wait_for_ledger_rows(pool: &PgPool, project: Uuid, count: usize, timeout: Duration) {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        if ledger_rows(pool, project).await.len() == count {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for {count} ledger rows"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

async fn ledger_rows(pool: &PgPool, project: Uuid) -> Vec<(String, i64, i64, i64, bool, bool)> {
    let rows = sqlx::query(
        "SELECT source, cost_micros, tokens_in, tokens_out, cost_known, tokens_known \
         FROM spend_ledger WHERE project_id = $1 ORDER BY source",
    )
    .bind(project)
    .fetch_all(pool)
    .await
    .expect("ledger rows");
    rows.iter()
        .map(|row| {
            (
                row.get::<String, _>("source"),
                row.get::<i64, _>("cost_micros"),
                row.get::<i64, _>("tokens_in"),
                row.get::<i64, _>("tokens_out"),
                row.get::<bool, _>("cost_known"),
                row.get::<bool, _>("tokens_known"),
            )
        })
        .collect()
}

async fn count_budget_events(pool: &PgPool, project: Uuid) -> (i64, i64) {
    let events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'budget.spend_recorded'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("spend events");
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'budget.spend_recorded'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("spend audits");
    (events, audits)
}

#[allow(clippy::too_many_arguments)]
struct AgentUsageScenario<'a> {
    event_label: &'a str,
    slug: &'a str,
    event_mode: EventMode,
    agent_config: FakeServerConfig,
    expected_input: u64,
    expected_output: u64,
    expected_cost: Option<u64>,
    expected_cost_known: bool,
    expected_tokens_known: bool,
}

#[allow(clippy::too_many_arguments)]
async fn assert_agent_usage_http_sse_settles_once(
    pool: &PgPool,
    app: &TestApp,
    event_label: &str,
    slug: &str,
    stats_error_status: Option<u16>,
    stats_missing_usage_fields: bool,
    expected_agent_cost_known: bool,
    expected_agent_tokens_known: bool,
    agent_events: Vec<FakeUsageEvent>,
) {
    let agent_config = FakeServerConfig {
        summary: "Implemented the change.".to_owned(),
        reported_model_provider: "deepseek".to_owned(),
        reported_model_id: "deepseek-flash".to_owned(),
        stats_error_status,
        stats_missing_usage_fields,
        usage_events: agent_events,
        ..FakeServerConfig::default()
    };
    assert_agent_usage_http_scenario(
        pool,
        app,
        AgentUsageScenario {
            event_label,
            slug,
            event_mode: EventMode::Sse,
            agent_config,
            expected_input: 140,
            expected_output: 20,
            expected_cost: Some(30),
            expected_cost_known: expected_agent_cost_known,
            expected_tokens_known: expected_agent_tokens_known,
        },
    )
    .await;
}

async fn assert_agent_usage_http_scenario(
    pool: &PgPool,
    app: &TestApp,
    scenario: AgentUsageScenario<'_>,
) {
    // Keep the HTTP servers, worker and ledger assertions off each caller's future.
    Box::pin(run_agent_usage_http_scenario(pool, app, scenario)).await;
}

async fn run_agent_usage_http_scenario(
    pool: &PgPool,
    app: &TestApp,
    scenario: AgentUsageScenario<'_>,
) {
    let AgentUsageScenario {
        event_label,
        slug,
        event_mode,
        agent_config,
        expected_input,
        expected_output,
        expected_cost,
        expected_cost_known,
        expected_tokens_known,
    } = scenario;
    let (owner, project, task) = seed_project_task_for_worker(pool, slug).await;
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let server = LiveServer::spawn(app.router.clone()).await;
    let fixture = WorkerFixture::new(project, &token);
    let config = fixture.config(&server.url);
    let client = WorkerClient::new(&config).expect("worker client");
    let registration = client
        .register(&RegisterRequest {
            protocol_version: WORKER_PROTOCOL_VERSION,
            worker_id: None,
            worker_key: Some(format!("s02-e2e-sse-{slug}-{}", Uuid::now_v7())),
            name: format!("atrium-worker-s02-e2e-sse-{slug}"),
            version: worker_version().to_owned(),
            build_commit: build_commit(),
            os: std::env::consts::OS.to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
            capabilities: WorkerCapabilities {
                hardware: None,
                labels: Vec::new(),
                disk: None,
                opencode_live: None,
                command_kinds: CommandKind::P2_KINDS.to_vec(),
                sandboxes: Vec::new(),
                toolchains: Vec::new(),
                renderers: Vec::new(),
                opencode: OpencodeCapability {
                    models: None,
                    version: "test".to_owned(),
                },
                git: None,
                shell: None,
            },
            capacity: WorkerCapacity {
                build_capacity_slots: None,
                recommended_slots: None,
                slots: 1,
                labels: vec!["worker".to_owned()],
            },
        })
        .await
        .expect("register worker");
    SupervisorService::new(pool.clone())
        .tick(OffsetDateTime::now_utc())
        .await
        .expect("supervisor tick");
    let claimed = client
        .claim(&ClaimRequest {
            worker_id: registration.worker_id,
            available_slots: 1,
            supported_kinds: CommandKind::P2_KINDS.to_vec(),
            wait_ms: 0,
        })
        .await
        .expect("claim request")
        .expect("claimed command");
    let envelope = claimed.command;

    // The agent serves only local fake HTTP responses (no paid model calls): either streamed
    // completed-step observations or polled session snapshots carry the reported usage while final
    // stats are failed or omit usage fields. Known consumption subtotals and completeness flags
    // must survive exactly once; the reviewer reports explicit known usage.
    let agent_server = Arc::new(
        FakeOpenCodeServer::start(agent_config)
            .await
            .expect("start raw agent HTTP+SSE fake server"),
    );
    let reviewer_server = Arc::new(
        FakeOpenCodeServer::start(FakeServerConfig {
            summary: approve_json(),
            reported_model_provider: "openai".to_owned(),
            reported_model_id: "gpt-6.3-astra".to_owned(),
            input_tokens: 30,
            output_tokens: 10,
            cost_micros: 0.0,
            ..FakeServerConfig::default()
        })
        .await
        .expect("start raw reviewer HTTP+SSE fake server"),
    );
    let agent_url = agent_server.base_url().to_owned();
    let reviewer_url = reviewer_server.base_url().to_owned();
    let runtime_calls = Arc::new(AtomicUsize::new(0));
    let executor = AtriumExecutor::new(Arc::new(
        move |base: &OpenCodeConfig,
              _runner: &CommandRunner|
              -> OpenCodeResult<Arc<dyn OpenCodeRuntime>> {
            let mut config = base.clone();
            config.process = None;
            if event_mode == EventMode::Poll {
                config.event_mode = EventMode::Poll;
                config.poll_interval = Duration::from_millis(10);
            }
            let call = runtime_calls.fetch_add(1, Ordering::SeqCst);
            config.base_url = if call == 0 {
                agent_url.clone()
            } else {
                reviewer_url.clone()
            };
            let client = OpenCodeClient::new(config)?;
            Ok(Arc::new(client) as Arc<dyn OpenCodeRuntime>)
        },
    ));
    let services =
        Arc::new(WorkerServices::build(Arc::new(config.clone())).expect("worker services"));
    let (events, _receiver) = EventSink::channel(
        RedactionConfig::default()
            .with_known_secret(envelope.lease_token.clone())
            .with_known_secret(token.clone()),
    );
    let context = CommandContext {
        command: Arc::new(envelope.clone()),
        worker_id: registration.worker_id,
        lease_expires_at: envelope.expires_at,
        events,
        cancellation: Cancellation::new(),
        services,
        phase_budget_gate: None,
    };
    let execution = executor.handle(context).await;
    assert_eq!(
        execution.status,
        CommandResultStatus::Succeeded,
        "{event_label}: unexpected worker result: {:?}",
        execution.error
    );
    let agent_requests = agent_server.requests();
    if event_mode == EventMode::Poll {
        let session_polls = agent_requests
            .iter()
            .filter(|request| request.method == "GET" && request.path.matches('/').count() == 3)
            .count();
        assert!(
            session_polls >= 2,
            "{event_label}: poll mode must observe session status/usage before final stats"
        );
        assert!(
            !agent_requests
                .iter()
                .any(|request| request.path == "/event"),
            "{event_label}: poll mode must not consume the SSE endpoint"
        );
    } else {
        assert!(
            agent_requests
                .iter()
                .any(|request| request.path == "/event" && request.method == "GET"),
            "{event_label}: agent phase must consume raw HTTP/SSE event mapping"
        );
    }
    assert!(
        agent_requests
            .iter()
            .any(|request| request.path.ends_with("/prompt") && request.method == "POST"),
        "{event_label}: agent prompt must be sent to the local fake server, never a paid provider"
    );
    let usage = execution.usage.expect("combined contract usage");
    let expected_contract_cost = expected_cost.unwrap_or(0);
    assert_eq!(
        (usage.input_tokens, usage.output_tokens, usage.cost_micros),
        (
            expected_input.saturating_add(30),
            expected_output.saturating_add(10),
            expected_contract_cost
        ),
        "{event_label}: reported agent usage plus reviewer (30/10/0) must survive once"
    );
    let stored_result = execution.result.clone().expect("run result");
    let value = serde_json::to_value(&stored_result).expect("result json");
    let agent_phase = &value["agent"]["stats"]["ai_usage"]["agent"];
    assert_eq!(agent_phase["input_tokens"], expected_input, "{event_label}");
    assert_eq!(
        agent_phase["output_tokens"], expected_output,
        "{event_label}"
    );
    match expected_cost {
        Some(expected_cost) => {
            assert_eq!(agent_phase["cost_micros"], expected_cost, "{event_label}");
        }
        None => assert!(
            agent_phase["cost_micros"].is_null(),
            "{event_label}: missing cost must persist as unknown/null"
        ),
    }
    assert_eq!(
        agent_phase["cost_known"], expected_cost_known,
        "{event_label}: unexpected agent cost_known flag"
    );
    assert_eq!(
        agent_phase["tokens_known"], expected_tokens_known,
        "{event_label}: unexpected agent tokens_known flag"
    );
    let reviewer_phase = &value["agent"]["stats"]["ai_usage"]["reviewer"];
    assert_eq!(reviewer_phase["input_tokens"], 30, "{event_label}");
    assert_eq!(reviewer_phase["output_tokens"], 10, "{event_label}");
    assert_eq!(reviewer_phase["cost_micros"], 0, "{event_label}");
    assert_eq!(reviewer_phase["cost_known"], true, "{event_label}");
    assert_eq!(reviewer_phase["tokens_known"], true, "{event_label}");

    let started = timestamp_now();
    let request = CommandResultRequest {
        worker_id: registration.worker_id,
        lease_id: envelope.lease_id,
        lease_token: envelope.lease_token.clone(),
        idempotency_key: envelope.idempotency_key.clone(),
        status: execution.status,
        started_at: started,
        finished_at: started,
        result: execution.result.clone(),
        usage: execution.usage,
        artifacts: execution.artifacts.clone(),
        error: execution.error.clone(),
    };
    let response = client
        .submit_result(envelope.command_id, &request)
        .await
        .expect("unreported completed-step result accepted");
    assert_eq!(response.status, CommandResultStatus::Succeeded);
    let expected_rows = vec![
        ("reviewer_usage".to_owned(), 0, 30, 10, true, true),
        (
            "run_usage".to_owned(),
            i64::try_from(expected_contract_cost).expect("cost fits i64"),
            i64::try_from(expected_input).expect("input fits i64"),
            i64::try_from(expected_output).expect("output fits i64"),
            expected_cost_known,
            expected_tokens_known,
        ),
    ];
    assert_eq!(
        ledger_rows(pool, project).await,
        expected_rows,
        "{event_label}: reported amounts and completeness flags must persist in PostgreSQL exactly once"
    );
    assert_eq!(count_budget_events(pool, project).await, (2, 2));
    let reservation: (String, String) = sqlx::query_as(
        "SELECT status, COALESCE(released_reason, '') FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("reservation");
    assert_eq!(reservation.0, "consumed");
    assert_eq!(reservation.1, "completed");

    // Replay the exact same HTTP result twice; amounts, completeness flags, ledger rows,
    // events and audits must remain identical with no duplicate spend.
    for replay_index in 0..2 {
        let replay = client
            .submit_result(envelope.command_id, &request)
            .await
            .expect("duplicate unreported completed-step result replay");
        assert_eq!(replay.status, CommandResultStatus::Succeeded);
        assert_eq!(
            ledger_rows(pool, project).await,
            expected_rows,
            "{event_label}: replay {replay_index} must not duplicate or alter spend"
        );
        assert_eq!(
            count_budget_events(pool, project).await,
            (2, 2),
            "{event_label}"
        );
    }
    let commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE id = $1 AND status = 'completed'",
    )
    .bind(envelope.command_id.as_uuid())
    .fetch_one(pool)
    .await
    .expect("completed command");
    assert_eq!(commands, 1, "{event_label}");
}

/// Test runtime wrapper mirroring the real `OpenCodeClient` event cap: callbacks stop at
/// `max_events`, while the returned `StreamOutcome.usage` still aggregates every scripted usage
/// event (including events that arrived after the cap) for missing/failed final stats fallback.
struct CappedEventRuntime {
    inner: FakeRuntime,
    max_events: u64,
}

impl CappedEventRuntime {
    fn new(inner: FakeRuntime, max_events: u64) -> Self {
        Self { inner, max_events }
    }

    fn recorded(&self) -> atrium_worker::opencode::FakeRecorded {
        self.inner.recorded()
    }
}

impl OpenCodeRuntime for CappedEventRuntime {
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
        Box::pin(async move {
            let mut emitted = 0u64;
            let mut capped = |event: &OpenCodeEvent| {
                if emitted < self.max_events {
                    emitted = emitted.saturating_add(1);
                    on_event(event);
                }
            };
            let mut outcome = self
                .inner
                .stream(session_id, options, cancel, &mut capped)
                .await?;
            outcome.events_emitted = emitted;
            outcome.events_truncated = outcome.events_seen > emitted;
            Ok(outcome)
        })
    }

    fn abort<'a>(&'a self, session_id: &'a str) -> BoxFuture<'a, OpenCodeResult<()>> {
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
        self.inner.stop()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Repair {
    Approved,
    Repeated,
    VerboseRepeat,
    LongEvidence,
    NewFinding,
    InvalidDiagnosis,
    FailedDiagnosis,
    OtherModel,
    External,
    Limit,
    ContendedLimit,
}

#[tokio::test]
async fn self_repair_reuses_feedback_verifies_twice_and_merges_only_the_approved_commit() {
    Box::pin(exercise_self_repair(Repair::Approved)).await;
}

#[tokio::test]
async fn self_repair_repeated_rejection_stops_without_a_third_attempt_or_merge() {
    Box::pin(exercise_self_repair(Repair::Repeated)).await;
}

#[tokio::test]
async fn self_repair_repeated_review_survives_oversized_minor_comments() {
    Box::pin(exercise_self_repair(Repair::VerboseRepeat)).await;
}

#[tokio::test]
async fn self_repair_respects_an_owner_request_after_the_finding_text_limit() {
    Box::pin(exercise_self_repair(Repair::LongEvidence)).await;
}

#[tokio::test]
async fn self_repair_orchestrator_routes_a_new_case_to_the_builder_and_review_stays_independent() {
    Box::pin(exercise_self_repair(Repair::NewFinding)).await;
}

#[tokio::test]
async fn self_repair_invalid_diagnosis_cannot_approve_or_erase_a_rejection() {
    Box::pin(exercise_self_repair(Repair::InvalidDiagnosis)).await;
}

#[tokio::test]
async fn self_repair_failed_diagnosis_keeps_the_review_and_usage() {
    Box::pin(exercise_self_repair(Repair::FailedDiagnosis)).await;
}

#[tokio::test]
async fn self_repair_never_substitutes_a_different_orchestrator_model() {
    Box::pin(exercise_self_repair(Repair::OtherModel)).await;
}

#[tokio::test]
async fn self_repair_missing_evidence_stops_the_selected_loop() {
    Box::pin(exercise_self_repair(Repair::External)).await;
}

#[tokio::test]
async fn self_repair_progress_never_extends_a_selected_task_limit() {
    Box::pin(exercise_self_repair(Repair::Limit)).await;
}

#[tokio::test]
async fn self_repair_rechecks_the_same_lease_before_diagnosis_under_contention() {
    Box::pin(exercise_self_repair(Repair::ContendedLimit)).await;
}

#[derive(Default)]
struct DiagnosisGate {
    reviews: AtomicUsize,
    responses: Mutex<Vec<(u16, [u8; 32])>>,
}

impl DiagnosisGate {
    async fn forward(
        &self,
        request: axum::extract::Request,
        next: axum::middleware::Next,
        pool: &PgPool,
    ) -> axum::response::Response {
        use sha2::{Digest, Sha256};

        if request.uri().query() != Some("phase=reviewer") {
            return next.run(request).await;
        }
        // The first two independent reviews must complete normally. Contend
        // only with the extra preflight for the read-only diagnosis.
        if self.reviews.load(Ordering::SeqCst) < 2 {
            let response = next.run(request).await;
            if response.status().is_success() {
                self.reviews.fetch_add(1, Ordering::SeqCst);
            }
            return response;
        }
        let (parts, body) = request.into_parts();
        let bytes = axum::body::to_bytes(body, 8192).await.unwrap();
        let hash = Sha256::new()
            .chain_update(parts.uri.to_string())
            .chain_update(&bytes)
            .finalize();
        let request = axum::extract::Request::from_parts(parts, bytes.into());
        let attempt = self.responses.lock().unwrap().len();
        let response = if attempt < 2 {
            let mut lock = pool.begin().await.unwrap();
            let sql = if attempt == 0 {
                "SELECT id FROM agent_tokens WHERE worker_id IS NOT NULL FOR KEY SHARE"
            } else {
                "SELECT project_id FROM agent_token_projects FOR UPDATE"
            };
            sqlx::query(sql).fetch_one(lock.as_mut()).await.unwrap();
            let deadlines = "SELECT c.lease_expires_at::text, b.id, b.expires_at::text
                FROM worker_commands c JOIN budget_reservations b ON b.run_id=c.run_id
                WHERE c.status IN ('claimed','running') AND b.status='active' ORDER BY b.id";
            let before: Vec<(String, Uuid, Option<String>)> = sqlx::query_as(deadlines)
                .fetch_all(lock.as_mut())
                .await
                .unwrap();
            let response = next.run(request).await;
            let after: Vec<(String, Uuid, Option<String>)> = sqlx::query_as(deadlines)
                .fetch_all(lock.as_mut())
                .await
                .unwrap();
            lock.commit().await.unwrap();
            assert!(!before.is_empty());
            assert_eq!(before, after, "a busy grant must roll back both extensions");
            response
        } else {
            next.run(request).await
        };
        self.responses
            .lock()
            .unwrap()
            .push((response.status().as_u16(), hash.into()));
        response
    }

    fn assert_authorized(&self) {
        let replies = self.responses.lock().unwrap();
        let statuses: Vec<_> = replies.iter().map(|(status, _)| *status).collect();
        assert!(
            matches!(statuses.as_slice(), [409, 409, 200] | [409, 409, 409, 200]),
            "phase replies: {statuses:?}"
        );
        assert!(replies.iter().all(|(_, hash)| *hash == replies[0].1));
    }
}

async fn scoped_repair(app: &TestApp, slug: &str) -> (Uuid, Uuid, Uuid, Uuid) {
    let pool = &app.pool;
    let (owner, project, task) = seed_project_task_for_worker(pool, slug).await;
    let other = seed_task(pool, project, "Must remain ready").await;
    add_membership(pool, project, owner, "manager", owner).await;
    let operator = login(app, &format!("{slug}@at-s02-e2e.test")).await;
    let base = format!("/api/v1/projects/{project}/loop");
    let pause = send_json(
        app,
        Method::POST,
        &format!("{base}/pause"),
        operator.mutation_headers(),
        Some(&json!({"expected_revision":1})),
    )
    .await;
    assert_eq!(pause.status, axum::http::StatusCode::OK, "{}", pause.text);
    let start = send_json(
        app,
        Method::POST,
        &format!("{base}/resume"),
        operator.mutation_headers(),
        Some(&json!({
            "expected_revision":2, "only_task_id":task,
            "deadline_at":p3_04_support::wire_timestamp_from_now(1800),
        })),
    )
    .await;
    assert_eq!(start.status, axum::http::StatusCode::OK, "{}", start.text);
    sqlx::query(
        "UPDATE projects SET review_policy = 'full_autonomy', \
                 verify_command = 'git grep --untracked -q answer -- src/lib.rs' WHERE id = $1",
    )
    .bind(project)
    .execute(pool)
    .await
    .unwrap();
    (owner, project, task, other)
}

async fn exercise_self_repair(case: Repair) {
    type RunOutcome = (String, Option<String>, Option<i32>, Option<String>);
    let third = case == Repair::NewFinding;
    let diagnosed = !matches!(case, Repair::Approved | Repair::OtherModel);
    let stalled = case != Repair::Approved && !third;
    let db = support::db::TestDatabase::create_migrated()
        .await
        .expect("PostgreSQL");
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, task, other) = scoped_repair(&app, "self-repair").await;
    if case == Repair::OtherModel {
        let changed =
            sqlx::query("UPDATE roles SET model=$2 WHERE project_id=$1 AND key='orchestrator'")
                .bind(project)
                .bind(S02_AGENT_MODEL)
                .execute(pool)
                .await
                .unwrap();
        assert!(changed.rows_affected() > 0);
    }
    let limited = matches!(case, Repair::Limit | Repair::ContendedLimit);
    if limited || matches!(case, Repair::VerboseRepeat | Repair::LongEvidence) {
        sqlx::query("UPDATE tasks SET max_attempts=2 WHERE id=$1")
            .bind(task)
            .execute(pool)
            .await
            .unwrap();
    }
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let gate = Arc::new(DiagnosisGate::default());
    let mut router = app.router.clone();
    if case == Repair::ContendedLimit {
        let probe = gate.clone();
        let pool = pool.clone();
        router = router.layer(axum::middleware::from_fn(move |request, next| {
            let probe = probe.clone();
            let pool = pool.clone();
            async move { probe.forward(request, next, &pool).await }
        }));
    }
    let server = LiveServer::spawn(router).await;
    let fixture = WorkerFixture::new(project, &token);
    let repo = fixture.repo_root.join(project.to_string());
    let feedback = "Replace the placeholder.";
    let finding = "For an empty input, return 42 instead of 0; add assert_eq!(answer(), 42).";
    let mut rejection = json!({
        "verdict": "reject", "summary": feedback, "feedback": feedback,
        "findings": [
            {"file":"src/lib.rs", "line":1, "severity":"minor", "message":"boundary case. ".repeat(160).trim()},
            {"file":"src/lib.rs", "line":1, "severity":"major", "message":finding}
        ]
    });
    if case == Repair::VerboseRepeat {
        rejection["findings"][1]["message"] =
            json!(format!("{finding} {}", "more. ".repeat(480).trim()));
    }
    let second_finding = "The exported answer is missing the documented type annotation.";
    let mut second = rejection.clone();
    if case == Repair::VerboseRepeat {
        let findings = second["findings"].as_array_mut().unwrap();
        findings.extend((0..100).map(|i| {
            json!({
                "file":"src/lib.rs", "line":i+2, "severity":"minor", "message":"x".repeat(3000)
            })
        }));
        assert!(second.to_string().len() > 262_144);
    }
    if case == Repair::LongEvidence {
        second["findings"][1]["message"] = json!(format!(
            "{finding} {}. Requires deployment-owner evidence.",
            "x".repeat(4100)
        ));
    }
    if limited || matches!(case, Repair::NewFinding | Repair::External) {
        second["findings"][1]["message"] = json!(second_finding);
    }
    let advice = "Check the public signature with let _: u32 = answer();";
    let diagnosis = match case {
        Repair::InvalidDiagnosis => approve_json(),
        Repair::External => json!({"action":"external_dependency","guidance":"Owner must supply the actual signed report."}).to_string(),
        _ => json!({"action":"repair","guidance":advice}).to_string(),
    };
    let final_code = if stalled {
        "pub fn answer() -> u32 { 0 } // still a placeholder\n"
    } else {
        "pub fn answer() -> u32 { 42 }\n"
    };
    let mut scripts = vec![
        s02_agent_script("Initial implementation.")
            .with_usage(23, 7, 45)
            .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 0 }\n"),
        s02_reviewer_script(rejection.to_string()).with_usage(11, 3, 5),
        s02_agent_script("Fixed based on feedback.")
            .with_usage(27, 8, 39)
            .with_file_edit(
                "src/lib.rs",
                if third {
                    "pub fn answer() -> i32 { 42 }\n"
                } else {
                    final_code
                },
            ),
        s02_reviewer_script(if case == Repair::Approved {
            approve_json()
        } else {
            second.to_string()
        })
        .with_usage(10, 4, 17),
    ];
    if case == Repair::FailedDiagnosis {
        let mut failed = FakeScript::failed("provider_failed", "Unavailable after partial output.");
        failed.model = Some(S02_REVIEWER_MODEL.to_owned());
        scripts.push(failed.with_usage(7, 3, 11));
    } else if diagnosed {
        scripts.push(s02_reviewer_script(diagnosis).with_usage(7, 3, 11));
    }
    if third {
        scripts.push(
            s02_agent_script("Updated return type.")
                .with_usage(13, 3, 13)
                .with_file_edit("src/lib.rs", final_code),
        );
        scripts.push(s02_reviewer_script(approve_json()).with_usage(6, 2, 7));
    }
    let fake = Arc::new(FakeRuntime::with_scripts(scripts).with_version("2.5.1"));
    let executor = Arc::new(AtriumExecutor::with_runtime(fake.clone()));
    let runtime = WorkerRuntime::new(
        fixture.config_with_lease_ttl(&server.url, "60000"),
        executor,
    )
    .expect("worker runtime");
    let shutdown = Cancellation::new();
    let worker_stop = shutdown.clone();
    let worker = tokio::spawn(async move { runtime.run_with_shutdown(worker_stop).await });
    wait_for_worker_registration(pool, Duration::from_secs(15)).await;
    SupervisorService::new(pool.clone())
        .tick(OffsetDateTime::now_utc())
        .await
        .unwrap();
    let state = tokio::time::timeout(Duration::from_secs(120), async {
        loop {
            let status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id=$1")
                .bind(task)
                .fetch_one(pool)
                .await
                .unwrap();
            if matches!(status.as_str(), "done" | "blocked" | "cancelled") {
                return status;
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    })
    .await;
    shutdown.cancel(CommandCancelReason::Shutdown);
    tokio::time::timeout(Duration::from_secs(10), worker)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let outcomes: Vec<RunOutcome> = sqlx::query_as(
        "SELECT status, failure_reason, verify_exit_code, merge_commit FROM runs \
         WHERE task_id=$1 ORDER BY attempt_number,created_at",
    )
    .bind(task)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(state.as_deref().ok(), Some("blocked"), "runs: {outcomes:?}");
    SupervisorService::new(pool.clone())
        .tick(OffsetDateTime::now_utc())
        .await
        .unwrap();
    let restricted: (String, Uuid, String, i32, i64) = sqlx::query_as(
        "SELECT l.state, l.only_task_id, t.status, t.attempts_used, \
         (SELECT count(*) FROM worker_commands WHERE task_id=t.id) \
         FROM project_loops l JOIN tasks t ON t.project_id=l.project_id WHERE t.id=$1",
    )
    .bind(other)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        restricted,
        ("paused".to_owned(), task, "ready".to_owned(), 0, 0)
    );
    assert_eq!(outcomes.len(), if third { 3 } else { 2 });
    assert_eq!(
        outcomes[0],
        (
            "failed".to_owned(),
            Some("review_rejected".to_owned()),
            Some(0),
            None
        )
    );
    assert_eq!(outcomes[1].2, Some(0));
    let commands: Vec<(String, String)> = sqlx::query_as(
        "SELECT kind,status FROM worker_commands WHERE task_id=$1 ORDER BY created_at,id",
    )
    .bind(task)
    .fetch_all(pool)
    .await
    .unwrap();
    if stalled {
        assert_eq!(outcomes[1], outcomes[0]);
        assert_eq!(
            commands,
            vec![("run_task".to_owned(), "failed".to_owned()); 2]
        );
        let saved:(String,i32,i32,i64,i64) = sqlx::query_as(
            "SELECT needs_attention_reason,same_signature_streak,attempts_used,
              (SELECT count(*) FROM review_decisions WHERE task_id=$1 AND verdict='reject'),
              (SELECT count(DISTINCT feedback_signature) FROM review_decisions WHERE task_id=$1 AND verdict='reject')
             FROM tasks WHERE id=$1"
        ).bind(task).fetch_one(pool).await.unwrap();
        let expected = match case {
            Repair::External | Repair::LongEvidence => ("external_dependency".into(), 1, 2, 2, 2),
            Repair::Limit | Repair::ContendedLimit => ("agent_budget".into(), 1, 2, 2, 2),
            _ => ("same_signature".into(), 2, 2, 2, 1),
        };
        assert_eq!(saved, expected);
        if limited {
            let max: i32 = sqlx::query_scalar("SELECT max_attempts FROM tasks WHERE id=$1")
                .bind(task)
                .fetch_one(pool)
                .await
                .unwrap();
            assert_eq!(max, 2);
        }
    } else {
        assert_eq!(outcomes.last().unwrap().0, "succeeded");
        let mut expected = vec![("run_task".to_owned(), "failed".to_owned()); outcomes.len() - 1];
        expected.push(("run_task".to_owned(), "completed".to_owned()));
        expected.push(("merge_run".to_owned(), "completed".to_owned()));
        assert_eq!(commands, expected);
    }
    let recorded = fake.recorded();
    let mut expected_models = [Some(S02_AGENT_MODEL), Some(S02_REVIEWER_MODEL)].repeat(2);
    let offers: Vec<i32> = sqlx::query_scalar(
        "SELECT r.attempt_number FROM audit_events a JOIN runs r ON r.id=a.target_id
         WHERE a.action='run.review_diagnosis_offered' AND a.project_id=$1 AND r.task_id=$2
         ORDER BY r.attempt_number",
    )
    .bind(project)
    .bind(task)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(
        offers,
        match case {
            Repair::OtherModel => vec![],
            Repair::NewFinding => vec![2, 3],
            _ => vec![2],
        }
    );
    if diagnosed {
        expected_models.push(Some(S02_REVIEWER_MODEL));
        let saved: (String, serde_json::Value, Option<String>, String) = sqlx::query_as(
            "SELECT source,findings,policy_snapshot #>> '{review_diagnosis,action}',
                    policy_snapshot->>'reviewer_session_id'
             FROM review_decisions WHERE task_id=$1 AND verdict='reject' ORDER BY created_at,id OFFSET 1 LIMIT 1"
        ).bind(task).fetch_one(pool).await.unwrap();
        assert_eq!(saved.0, "reviewer_agent");
        match case {
            Repair::VerboseRepeat => {
                let receipt: serde_json::Value = sqlx::query_scalar(
                    "SELECT result #> '{result,reviewer,findings}' FROM worker_commands
                     WHERE task_id=$1 AND kind='run_task' ORDER BY created_at DESC,id DESC LIMIT 1",
                )
                .bind(task)
                .fetch_one(pool)
                .await
                .unwrap();
                assert_eq!(receipt.as_array().unwrap().len(), 102);
                assert_eq!(receipt[1], rejection["findings"][1]);
                assert_eq!(saved.1.as_array().unwrap().len(), 102);
                assert_eq!(saved.1[1]["severity"], "major");
                assert!(saved.1[1]["message"].as_str().unwrap().starts_with(finding));
            }
            Repair::LongEvidence => {
                let message = saved.1[1]["message"].as_str().unwrap();
                assert!(message.starts_with("[requires_human_evidence] "));
                assert!(message.contains(finding));
                assert!(message.chars().count() <= 4_000);
            }
            _ => assert_eq!(saved.1, second["findings"]),
        }
        if case == Repair::ContendedLimit {
            gate.assert_authorized();
        }
        assert_eq!(
            saved.2.as_deref(),
            match case {
                Repair::InvalidDiagnosis | Repair::FailedDiagnosis => None,
                Repair::External => Some("external_dependency"),
                _ => Some("repair"),
            }
        );
        assert_eq!(saved.3, "fake-ses-4");
        assert_eq!(recorded.sessions[4].agent.as_deref(), Some("orchestrator"));
        assert!(recorded.sessions[4].title.ends_with(":review_diagnosis"));
        assert!(recorded.prompts[4].contains("read-only orchestrator"));
        assert!(recorded.prompts[4].contains(finding));
    }
    if third {
        expected_models.extend([Some(S02_AGENT_MODEL), Some(S02_REVIEWER_MODEL)]);
        assert!(recorded.prompts[4].contains(second_finding));
        assert!(recorded.prompts[5].contains(second_finding));
        assert!(recorded.prompts[5].contains(advice));
        assert!(!recorded.prompts[6].contains(advice));
    }
    assert_eq!(recorded.sessions.len(), expected_models.len());
    assert!(recorded.prompts[1].contains("minimal suggested code change"));
    assert!(
        recorded.prompts[2].contains(feedback),
        "next builder must receive the rejection"
    );
    let decision: (String, serde_json::Value) = sqlx::query_as(
        "SELECT source, findings FROM review_decisions WHERE task_id=$1 AND verdict='reject' \
         ORDER BY created_at,id LIMIT 1",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(decision.1, rejection["findings"]);
    assert_eq!(decision.0, "reviewer_agent");
    assert!(
        recorded.prompts[2].contains(&format!("[major] src/lib.rs:1: {finding}")),
        "the retry must include the concrete regression case, location and suggested fix"
    );
    let models: Vec<_> = recorded
        .sessions
        .iter()
        .map(|session| session.model.as_deref())
        .collect();
    assert_eq!(models, expected_models);
    let spend: (i64, i64) = sqlx::query_as(
        "SELECT count(*),sum(cost_micros)::bigint FROM spend_ledger WHERE task_id=$1",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        spend,
        if third {
            (6, 137)
        } else if diagnosed {
            (4, 117)
        } else {
            (4, 106)
        },
        "diagnosis must be included exactly once in the reviewer phase"
    );
    let retained: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM budget_reservations WHERE task_id=$1 AND status='active'",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(retained, 0);
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .args(args)
            .current_dir(&repo)
            .env_clear()
            .env("PATH", fixture_toolchain(None))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output()
            .unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    };
    if stalled {
        assert_eq!(git(&["rev-list", "--count", "dev"]).trim(), "1");
    } else {
        let merge = outcomes
            .last()
            .unwrap()
            .3
            .as_ref()
            .expect("persisted merge SHA");
        let approval: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT FROM runs r JOIN review_decisions d ON d.run_id=r.id
             WHERE r.task_id=$1 AND r.merge_commit=$2 AND d.source='reviewer_agent'
             AND d.verdict='approve' AND d.policy_snapshot->'independent_review'='true'::jsonb
             AND d.policy_snapshot->>'approved_head'=r.head_commit
             AND d.policy_snapshot->>'approved_base'=r.base_commit)",
        )
        .bind(task)
        .bind(merge)
        .fetch_one(pool)
        .await
        .unwrap();
        assert!(
            approval,
            "the approved Git parents and distinct sessions must be recorded"
        );
        assert_eq!(git(&["rev-parse", "dev"]).trim(), merge);
        let actual = git(&["show", "dev:src/lib.rs"]);
        assert_eq!(actual, final_code);
        accept_checked_merge(&app, project, task, merge, &actual).await;
    }
    assert_eq!(
        git(&["remote"]),
        "",
        "isolated git fixture must never publish"
    );
    drop(server);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn corrected_review_persists_one_approval_and_both_review_sessions_usage() {
    check_reviewer_correction("review-corrected", Correction::Approved).await;
}

#[tokio::test]
async fn exhausted_review_correction_refunds_the_attempt_without_stopping_the_loop() {
    check_reviewer_correction("review-exhausted", Correction::Malformed).await;
}

#[tokio::test]
async fn offline_review_correction_refunds_the_attempt_and_queues_a_retry() {
    check_reviewer_correction("review-offline", Correction::Offline).await;
}

enum Correction {
    Approved,
    Malformed,
    Offline,
}

// Retire the one-slot worker after a successful POST, before it can claim a retry.
fn retire_after_result(router: axum::Router, shutdown: &Cancellation) -> axum::Router {
    let retiring = shutdown.clone();
    router.layer(axum::middleware::from_fn(
        move |request: axum::extract::Request, next: axum::middleware::Next| {
            let retiring = retiring.clone();
            async move {
                let result = request.uri().path().ends_with("/result");
                let response = next.run(request).await;
                if result && response.status().is_success() {
                    retiring.cancel(CommandCancelReason::Shutdown);
                }
                response
            }
        },
    ))
}

async fn check_reviewer_correction(slug: &str, scenario: Correction) {
    let Some(db) = migrated_test_db_or_skip(slug).await else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, task) = seed_project_task_for_worker(pool, slug).await;
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let shutdown = Cancellation::new();
    let router = retire_after_result(app.router.clone(), &shutdown);
    let server = LiveServer::spawn(router).await;
    let fixture = WorkerFixture::new(project, &token);
    let mut final_response = match scenario {
        Correction::Malformed => s02_reviewer_script("**Approve**"),
        Correction::Approved | Correction::Offline => s02_reviewer_script(approve_json()),
    };
    if matches!(scenario, Correction::Offline) {
        final_response.stream_error =
            Some(OpenCodeError::offline("event stream", "review interrupted"));
    }
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        s02_agent_script("Implemented.")
            .with_usage(23, 7, 45)
            .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n"),
        s02_reviewer_script("Malformed decision, password=TEST_ReviewSecret").with_usage(11, 3, 5),
        final_response.with_usage(10, 4, 17),
    ]));
    let executor = Arc::new(AtriumExecutor::with_runtime(fake.clone()));
    let runtime = WorkerRuntime::new(fixture.config(&server.url), executor).unwrap();
    let worker_stop = shutdown.clone();
    let worker = tokio::spawn(async move { runtime.run_with_shutdown(worker_stop).await });
    wait_for_worker_registration(pool, Duration::from_secs(10)).await;
    SupervisorService::new(pool.clone())
        .tick(OffsetDateTime::now_utc())
        .await
        .unwrap();
    wait_for_ledger_rows(pool, project, 2, Duration::from_secs(30)).await;
    shutdown.cancel(CommandCancelReason::Shutdown);
    tokio::time::timeout(Duration::from_secs(8), worker)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(fake.recorded().sessions.len(), 3);
    assert_eq!(
        ledger_rows(pool, project).await,
        vec![
            ("reviewer_usage".to_owned(), 22, 21, 7, true, true),
            ("run_usage".to_owned(), 45, 23, 7, true, true),
        ]
    );
    assert_eq!(count_budget_events(pool, project).await, (2, 2));
    let rows = sqlx::query(
        "SELECT t.status AS task_status, t.attempts_used, t.infra_attempts, t.needs_attention_reason, \
                r.status AS run_status, r.failure_reason, c.result, p.state, \
                (SELECT count(*) FROM review_decisions WHERE run_id = r.id) AS decisions \
           FROM tasks t JOIN runs r ON r.task_id = t.id \
           JOIN worker_commands c ON c.run_id = r.id AND c.kind = 'run_task' \
           JOIN project_loops p ON p.project_id = t.project_id WHERE t.id = $1",
    ).bind(task).fetch_all(pool).await.unwrap();
    assert_eq!(
        rows.len(),
        1,
        "the correction must not create another attempt"
    );
    let row = &rows[0];
    let result: serde_json::Value = row.get("result");
    assert!(!result.to_string().contains("TEST_ReviewSecret"));
    assert_eq!(result["result"]["verify"]["exit_code"], 0);
    assert_eq!(result["result"]["reviewer"]["session_id"], "fake-ses-3");
    assert_eq!(row.get::<&str, _>("state"), "active");
    if matches!(scenario, Correction::Approved) {
        assert_eq!(row.get::<&str, _>("task_status"), "review");
        assert_eq!(row.get::<&str, _>("run_status"), "waiting_for_approval");
        assert_eq!(row.get::<i32, _>("attempts_used"), 1);
        assert_eq!(row.get::<i64, _>("decisions"), 1);
        assert_eq!(result["result"]["reviewer"]["verdict"], "approve");
    } else if matches!(scenario, Correction::Offline) {
        assert_eq!(row.get::<&str, _>("task_status"), "ready");
        assert_eq!(row.get::<&str, _>("run_status"), "failed");
        assert_eq!(row.get::<&str, _>("failure_reason"), "opencode_offline");
        assert_eq!(row.get::<i32, _>("attempts_used"), 0);
        assert_eq!(row.get::<i32, _>("infra_attempts"), 1);
        assert_eq!(row.get::<i64, _>("decisions"), 0);
        assert!(result["result"]["reviewer"]["verdict"].is_null());
        let retries: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
             AND status = 'queued' AND run_id IS NULL",
        )
        .bind(task)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(retries, 1);
        let boundaries: Vec<(bool, String)> = sqlx::query_as(
            "SELECT q.after_phase, q.boundary->>'status' FROM subscription_quota q \
             JOIN runs r ON r.id=q.run_id WHERE r.task_id=$1 ORDER BY q.after_phase",
        )
        .bind(task)
        .fetch_all(pool)
        .await
        .unwrap();
        assert_eq!(
            boundaries,
            [
                (false, "unsupported_provider".to_owned()),
                (true, "interrupted".to_owned()),
            ],
            "the final boundary belongs to the whole review including correction"
        );
    } else {
        assert_eq!(row.get::<&str, _>("task_status"), "blocked");
        assert_eq!(row.get::<&str, _>("run_status"), "failed");
        assert_eq!(
            row.get::<&str, _>("needs_attention_reason"),
            "reviewer_config_failed"
        );
        assert_eq!(
            row.get::<&str, _>("failure_reason"),
            "reviewer_config_failed"
        );
        assert_eq!(row.get::<i32, _>("attempts_used"), 0);
        assert_eq!(row.get::<i64, _>("decisions"), 0);
        assert_eq!(result["error"]["code"], "reviewer_output_invalid");
        assert_eq!(
            result["result"]["failure"]["diagnostics"]["reviewer_attempts"],
            json!(2)
        );
        assert_eq!(
            result["result"]["failure"]["diagnostics"]["reviewer_session_ids"],
            json!(["fake-ses-2", "fake-ses-3"])
        );
        assert_eq!(result["result"]["reviewer"]["session_id"], "fake-ses-3");
        assert!(result["result"]["reviewer"]["verdict"].is_null());
    }
    // Test the actual gate at a threshold of one; checking only the loop's current
    // state would miss a stop scheduled for the next supervisor tick.
    let mut tx = pool.begin().await.unwrap();
    let stops = atrium_server::supervisor::gates::evaluate_loop_safety_gates_in_tx(
        &mut tx,
        OffsetDateTime::now_utc(),
        1,
    )
    .await
    .unwrap();
    assert!(stops.is_empty(), "unexpected safety gate: {stops:?}");
    tx.commit().await.unwrap();
    drop(server);
    db.cleanup().await.expect("cleanup");
}

async fn first_run(pool: &PgPool, task: Uuid) -> Uuid {
    sqlx::query_scalar("SELECT id FROM runs WHERE task_id=$1 AND attempt_number=1")
        .bind(task)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn assert_usage_projection(
    app: &TestApp,
    slug: &str,
    project: Uuid,
    task: Uuid,
    run: Uuid,
    expected: serde_json::Value,
    status: serde_json::Value,
) {
    let session = p3_04_support::usage_viewer(app, project, slug).await;
    p3_04_support::assert_run_usage(app, &session, project, task, run, &expected, &status).await;
}

#[tokio::test]
async fn worker_runtime_preserves_partial_token_usage_without_fabricating_missing_side() {
    let Some(db) = migrated_test_db_or_skip(
        "worker_runtime_preserves_partial_token_usage_without_fabricating_missing_side",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, task) = seed_project_task_for_worker(pool, "s02-e2e-partial-tokens").await;
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let server = LiveServer::spawn(app.router.clone()).await;
    let fixture = WorkerFixture::new(project, &token);
    let config = fixture.config(&server.url);

    // Agent reports known input tokens + cost but missing output tokens; reviewer reports all.
    // Missing output must stay unknown (never a fabricated known zero) and no paid model runs.
    let agent_script = s02_agent_script("Implemented the change.")
        .with_partial_usage(Some(100), None, Some(5))
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let reviewer_script = s02_reviewer_script(approve_json()).with_usage(30, 10, 0);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let executor = Arc::new(AtriumExecutor::with_runtime(fake));
    let runtime = WorkerRuntime::new(config, executor).expect("worker runtime");
    let shutdown = Cancellation::new();
    let shutdown_for_run = shutdown.clone();
    let runtime_task =
        tokio::spawn(async move { runtime.run_with_shutdown(shutdown_for_run).await });

    wait_for_worker_registration(pool, Duration::from_secs(10)).await;
    let now = OffsetDateTime::now_utc();
    SupervisorService::new(pool.clone())
        .tick(now)
        .await
        .expect("supervisor tick");

    wait_for_ledger_rows(pool, project, 2, Duration::from_secs(20)).await;
    let rows = ledger_rows(pool, project).await;
    assert_eq!(
        rows,
        vec![
            ("reviewer_usage".to_owned(), 0, 30, 10, true, true),
            ("run_usage".to_owned(), 5, 100, 0, true, false),
        ],
        "known partial tokens/cost are preserved while the missing output side stays unknown"
    );
    assert_eq!(count_budget_events(pool, project).await, (2, 2));
    let status = BudgetStatusService::new(pool.clone())
        .status(project, Some(task), OffsetDateTime::now_utc())
        .await
        .expect("budget status");
    assert_eq!(status.project_spent_tokens, 140);
    assert_eq!(status.unknown_token_entries, 1);
    assert_usage_projection(
        &app,
        "partial-tokens",
        project,
        task,
        first_run(pool, task).await,
        json!({"input_tokens":130, "output_tokens":10, "cost_micros":5}),
        json!({"input_tokens":"known", "output_tokens":"partial", "cost_micros":"known"}),
    )
    .await;

    shutdown.cancel(CommandCancelReason::Shutdown);
    let outcome = tokio::time::timeout(Duration::from_secs(5), runtime_task)
        .await
        .expect("join worker runtime")
        .expect("worker task");
    assert!(outcome.is_ok(), "worker runtime error: {outcome:?}");
}

#[tokio::test]
async fn worker_runtime_posts_missing_cost_usage_once_and_preserves_zero_vs_unknown() {
    let Some(db) = migrated_test_db_or_skip(
        "worker_runtime_posts_missing_cost_usage_once_and_preserves_zero_vs_unknown",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, task) = seed_project_task_for_worker(pool, "s02-e2e-missing-cost").await;
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let server = LiveServer::spawn(app.router.clone()).await;
    let fixture = WorkerFixture::new(project, &token);
    let config = fixture.config(&server.url);

    // Agent session reports tokens but NO cost (must stay cost_known=false); reviewer reports an
    // explicit zero cost (must stay cost_known=true). No real OpenCode/network model is called.
    let agent_script = s02_agent_script("Implemented the change.")
        .with_usage(100, 20, 0)
        .with_unknown_cost()
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let reviewer_script = s02_reviewer_script(approve_json()).with_usage(30, 10, 0);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let executor = Arc::new(AtriumExecutor::with_runtime(fake));
    let runtime = WorkerRuntime::new(config, executor).expect("worker runtime");
    let shutdown = Cancellation::new();
    let shutdown_for_run = shutdown.clone();
    let runtime_task =
        tokio::spawn(async move { runtime.run_with_shutdown(shutdown_for_run).await });

    // The planner only schedules work to registered online workers; wait until the live worker
    // runtime has completed its HTTP registration before ticking the supervisor.
    wait_for_worker_registration(pool, Duration::from_secs(10)).await;
    let now = OffsetDateTime::now_utc();
    SupervisorService::new(pool.clone())
        .tick(now)
        .await
        .expect("supervisor tick");

    wait_for_ledger_rows(pool, project, 2, Duration::from_secs(20)).await;

    let rows = ledger_rows(pool, project).await;
    assert_eq!(
        rows,
        vec![
            ("reviewer_usage".to_owned(), 0, 30, 10, true, true),
            ("run_usage".to_owned(), 0, 100, 20, false, true),
        ],
        "missing cost must be unknown while explicit zero cost stays known zero"
    );
    assert_eq!(count_budget_events(pool, project).await, (2, 2));

    // Reservation was created before the model phase launched and consumed exactly once.
    let reservation: (String, String) = sqlx::query_as(
        "SELECT status, COALESCE(released_reason, '') FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("reservation");
    assert_eq!(reservation.0, "consumed");
    assert_eq!(reservation.1, "completed");

    let command_status: String =
        sqlx::query_scalar("SELECT status FROM worker_commands WHERE task_id = $1")
            .bind(task)
            .fetch_one(pool)
            .await
            .expect("command status");
    assert_eq!(command_status, "completed");
    let stored_ai_usage: serde_json::Value =
        sqlx::query_scalar("SELECT result -> 'result' -> 'agent' -> 'stats' -> 'ai_usage' FROM worker_commands WHERE task_id = $1")
            .bind(task)
            .fetch_one(pool)
            .await
            .expect("stored ai_usage");
    assert!(stored_ai_usage.get("agent").is_some());
    assert_eq!(stored_ai_usage["agent"]["cost_known"], false);
    assert_eq!(stored_ai_usage["reviewer"]["cost_known"], true);
    assert_usage_projection(
        &app,
        "missing-cost",
        project,
        task,
        first_run(pool, task).await,
        json!({"input_tokens":130, "output_tokens":30, "cost_micros":0}),
        json!({"input_tokens":"known", "output_tokens":"known", "cost_micros":"partial"}),
    )
    .await;

    let status = BudgetStatusService::new(pool.clone())
        .status(project, None, OffsetDateTime::now_utc())
        .await
        .expect("budget status");
    assert_eq!(status.unknown_cost_entries, 1);
    assert_eq!(status.reserved_micros, 0);
    assert_eq!(status.project_remaining_micros, Some(10_000));

    shutdown.cancel(CommandCancelReason::Shutdown);
    let outcome = tokio::time::timeout(Duration::from_secs(5), runtime_task)
        .await
        .expect("join worker runtime")
        .expect("worker task");
    assert!(outcome.is_ok(), "worker runtime error: {outcome:?}");
}

#[derive(Clone, Copy, Debug)]
enum ResultMetadataMutation {
    InvalidNonUsageMetadata,
    OversizedChangedFiles,
    OversizedReviewerError,
    OversizedRequiredPlan,
    DenseMetadata,
    SmallDecimals,
}

struct MutatingResultHandler {
    inner: AtriumExecutor,
    mutation: ResultMetadataMutation,
}

impl CommandHandler for MutatingResultHandler {
    fn handle(&self, context: CommandContext) -> HandlerFuture<'_> {
        let mutation = self.mutation;
        Box::pin(async move {
            if matches!(mutation, ResultMetadataMutation::SmallDecimals) {
                context
                    .events
                    .emit(
                        atrium_contracts::worker::WorkerRunEventType::RunLog,
                        json!({"samples":vec![1e-23; 2_000]}),
                    )
                    .await;
                context
                    .events
                    .emit_log("info", "pwd=\rX ".repeat(5_000))
                    .await;
            }
            let mut execution = self.inner.handle(context).await;
            if let Some(CommandResultPayload::RunTask(result)) = execution.result.as_mut() {
                match mutation {
                    ResultMetadataMutation::InvalidNonUsageMetadata => {
                        result.summary = Some("summary ".repeat(1_000));
                        result.diff_stat = Some("stat ".repeat(1_000));
                        result.diff_summary = Some("diff ".repeat(2_000));
                        if let Some(verify) = result.verify.as_mut() {
                            verify.command = format!("verify-{}", "c".repeat(4_200));
                            verify.output = "output ".repeat(4_000);
                        }
                        if let Some(agent) = result.agent.as_mut() {
                            agent.session_id = Some("s".repeat(800));
                            agent.model = Some("m".repeat(400));
                            agent.stats.insert(
                                "invalid_non_usage".to_owned(),
                                json!({
                                    "blob": "z".repeat(300_000),
                                    "input_tokens": 999_999_u64,
                                    "input_known": true
                                }),
                            );
                            if let Some(serde_json::Value::Object(ai_usage)) =
                                agent.stats.get_mut("ai_usage")
                            {
                                ai_usage.insert(
                                    "metadata".to_owned(),
                                    json!({
                                        "input_tokens": 999_999_u64,
                                        "output_tokens": 999_999_u64,
                                        "cost_micros": 999_999_u64,
                                        "cost_known": true,
                                        "tokens_known": true
                                    }),
                                );
                                ai_usage.insert("notes".to_owned(), json!("not a usage phase"));
                                if let Some(serde_json::Value::Object(agent_phase)) =
                                    ai_usage.get_mut("agent")
                                {
                                    agent_phase.insert(
                                        "invalid_metadata".to_owned(),
                                        json!({"nested": {"blob": "q".repeat(5_000)}}),
                                    );
                                }
                            }
                        }
                        if let Some(reviewer) = result.reviewer.as_mut() {
                            reviewer.feedback = Some("f".repeat(17_000));
                            reviewer.summary = Some("r".repeat(2_500));
                            reviewer.session_id = Some("v".repeat(800));
                            reviewer.model = Some("r".repeat(400));
                            reviewer.findings.push(ReviewFinding {
                                file: "f".repeat(1_200),
                                line: Some(0),
                                severity: ReviewFindingSeverity::Minor,
                                message: "m".repeat(4_500),
                            });
                        }
                    }
                    ResultMetadataMutation::OversizedChangedFiles => {
                        result.changed_files = (0..1_500)
                            .map(|index| format!("src/module-{index:04}/{}", "p".repeat(1_000)))
                            .collect();
                        result.commits = (0..1_100)
                            .map(|index| CommitSummary {
                                sha: format!("{index:040x}"),
                                subject: format!("commit {index}"),
                            })
                            .collect();
                    }
                    ResultMetadataMutation::DenseMetadata => {
                        // Compact JSON fits the transport budget, while jsonb::text
                        // inserts a space after every comma, exceeding the SQL cap.
                        result
                            .agent
                            .as_mut()
                            .unwrap()
                            .stats
                            .insert("samples".to_owned(), json!(vec![false; 40_000]));
                        result.verify.as_mut().unwrap().output = "Full verify report".into();
                    }
                    ResultMetadataMutation::SmallDecimals => {
                        // 1e-23 fits when expanded by PostgreSQL. Rounding on
                        // receipt to an adjacent float adds 16 bytes per item.
                        result
                            .agent
                            .as_mut()
                            .unwrap()
                            .stats
                            .insert("samples".to_owned(), json!(vec![1e-23; 9_000]));
                    }
                    ResultMetadataMutation::OversizedRequiredPlan => {
                        use atrium_contracts::validation::Validate;
                        let text = "ž".repeat(1_000);
                        let checks = (0..32)
                            .map(|i| {
                                json!({
                                    "key":format!("check{i}"), "source":text, "initial":text,
                                    "expected":text, "test":text, "owners":[]
                                })
                            })
                            .collect::<Vec<_>>();
                        result.orchestrator_plan = Some(serde_json::from_value(json!({
                            "schema_version":2, "disposition":"blocked", "summary":"Missing prerequisite",
                            "evidence":"No test instance.", "rules":[], "checks":checks
                        })).unwrap());
                        result.validate().unwrap();
                        assert!(serde_json::to_vec(result).unwrap().len() > 253_952);
                    }
                    ResultMetadataMutation::OversizedReviewerError => {
                        use atrium_contracts::domain::{FailureReason, ProtocolFailureClass};
                        use atrium_contracts::worker::{CommandError, RunTaskFailure};
                        let verify = result.verify.as_mut().unwrap();
                        assert_eq!(verify.exit_code, Some(0));
                        verify.output = format!("first {} last", "猫".repeat(8_500));
                        let mut error = CommandError::new(
                            "reviewer_config_failed",
                            ProtocolFailureClass::Infrastructure,
                            false,
                            "Reviewer unavailable.",
                        );
                        error.details.insert("stage".into(), json!("reviewer"));
                        error
                            .details
                            .insert("configuration_error_code".into(), json!("provider.auth"));
                        error.details.insert("reviewer_attempts".into(), json!(1));
                        result.failure = Some(RunTaskFailure {
                            reason: FailureReason::ReviewerConfigFailed,
                            classification: error.classification,
                            message: error.message.clone(),
                            retryable: false,
                            diagnostics: error.details.clone(),
                        });
                        let reviewer = result.reviewer.as_mut().unwrap();
                        reviewer.verdict = None;
                        reviewer.feedback = None;
                        reviewer.summary = None;
                        reviewer.failure = Some(error.clone());
                        error
                            .details
                            .insert("context".into(), json!("x".repeat(300_000)));
                        execution.status = CommandResultStatus::Failed;
                        execution.error = Some(error);
                    }
                }
            }
            execution
        })
    }
}

type CapturedResultBodies = Arc<Mutex<Vec<(String, Vec<u8>)>>>;

#[derive(Clone, Default)]
struct ResultBodyCapture {
    bodies: CapturedResultBodies,
}

async fn capture_result_bodies(
    axum::extract::State(capture): axum::extract::State<ResultBodyCapture>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    if request.method() == axum::http::Method::POST && request.uri().path().ends_with("/result") {
        let (parts, body) = request.into_parts();
        let path = parts.uri.path().to_owned();
        let bytes = axum::body::to_bytes(body, 4 * 1024 * 1024)
            .await
            .expect("read result request body");
        if let Ok(mut bodies) = capture.bodies.lock() {
            bodies.push((path, bytes.to_vec()));
        }
        let request = axum::extract::Request::from_parts(parts, axum::body::Body::from(bytes));
        return next.run(request).await;
    }
    next.run(request).await
}

async fn wait_for_captured_result(
    capture: &ResultBodyCapture,
    timeout: Duration,
) -> (String, Vec<u8>) {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        if let Some(body) = capture
            .bodies
            .lock()
            .ok()
            .and_then(|bodies| bodies.first().cloned())
        {
            return body;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for captured result submission"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn assert_mutation_result_settles_exact_usage(
    db: &support::db::TestDatabase,
    mutation: ResultMetadataMutation,
    slug: &str,
) {
    let app = TestApp::new(db);
    let pool = db.pool();
    let (owner, project, task) = seed_project_task_for_worker(pool, slug).await;
    if matches!(mutation, ResultMetadataMutation::OversizedReviewerError) {
        add_membership(pool, project, owner, "viewer", owner).await;
    }
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let capture = ResultBodyCapture::default();
    let router = app
        .router
        .clone()
        .layer(axum::middleware::from_fn_with_state(
            capture.clone(),
            capture_result_bodies,
        ));
    let shutdown = Cancellation::new();
    let server = LiveServer::spawn(retire_after_result(router, &shutdown)).await;
    let fixture = WorkerFixture::new(project, &token);
    let config = fixture.config(&server.url);

    let agent_script = s02_agent_script("Implemented the change.")
        .with_partial_usage(Some(140), Some(20), None)
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let reviewer_script = s02_reviewer_script(approve_json()).with_usage(30, 10, 0);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let executor = AtriumExecutor::with_runtime(fake);
    let handler = Arc::new(MutatingResultHandler {
        inner: executor,
        mutation,
    });
    let runtime = WorkerRuntime::new(config.clone(), handler).expect("worker runtime");
    let shutdown_for_run = shutdown.clone();
    let runtime_task =
        tokio::spawn(async move { runtime.run_with_shutdown(shutdown_for_run).await });

    wait_for_worker_registration(pool, Duration::from_secs(10)).await;
    SupervisorService::new(pool.clone())
        .tick(OffsetDateTime::now_utc())
        .await
        .expect("supervisor tick");
    let (path, body) = wait_for_captured_result(&capture, Duration::from_secs(30)).await;
    assert!(body.len() <= 262_144, "{mutation:?}: {} bytes", body.len());
    if matches!(
        mutation,
        ResultMetadataMutation::DenseMetadata | ResultMetadataMutation::SmallDecimals
    ) {
        let captured: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let bytes: i32 = sqlx::query_scalar("SELECT octet_length($1::jsonb::text)")
            .bind(captured)
            .fetch_one(pool)
            .await
            .unwrap();
        assert!(
            bytes <= 262_144,
            "unbounded PostgreSQL representation: {bytes} bytes"
        );
    }
    wait_for_ledger_rows(pool, project, 2, Duration::from_secs(30)).await;
    let (command_uuid, run_id, stored_result, stored_size): (Uuid, Uuid, serde_json::Value, i32) =
        sqlx::query_as(
            "SELECT id, run_id, result, octet_length(result::text) FROM worker_commands
             WHERE task_id = $1 AND kind = 'run_task' AND run_id IS NOT NULL",
        )
        .bind(task)
        .fetch_one(pool)
        .await
        .expect("original command receipt");
    assert!(stored_size <= 262_144);
    let expected_rows = vec![
        ("reviewer_usage".to_owned(), 0, 30, 10, true, true),
        ("run_usage".to_owned(), 0, 140, 20, false, true),
    ];
    assert_eq!(
        ledger_rows(pool, project).await,
        expected_rows,
        "{mutation:?}: exact known subtotals and completeness flags persist once"
    );
    assert_eq!(count_budget_events(pool, project).await, (2, 2));
    let reservation: (String, String) = sqlx::query_as(
        "SELECT status, COALESCE(released_reason, '') FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND run_id = $3",
    )
    .bind(project)
    .bind(task)
    .bind(run_id)
    .fetch_one(pool)
    .await
    .expect("reservation");
    assert_eq!(reservation, ("consumed".to_owned(), "completed".to_owned()));

    let captured: CommandResultRequest =
        serde_json::from_slice(&body).expect("captured result request");
    let reviewer_error = matches!(mutation, ResultMetadataMutation::OversizedReviewerError);
    let output_limit = matches!(mutation, ResultMetadataMutation::OversizedRequiredPlan);
    let expected_status = if reviewer_error || output_limit {
        CommandResultStatus::Failed
    } else {
        CommandResultStatus::Succeeded
    };
    assert_eq!(captured.status, expected_status, "{mutation:?}");
    assert_eq!(captured.usage.expect("usage").input_tokens, 170);
    let captured_value = serde_json::to_value(&captured).expect("captured request json");
    assert!(
        captured_value["result"]["agent"]["stats"]["ai_usage"]
            .get("metadata")
            .is_none(),
        "{mutation:?}: invalid non-usage ai_usage metadata must be stripped"
    );
    assert_eq!(
        captured_value["result"]["agent"]["stats"]["ai_usage"]["agent"]["input_tokens"],
        140
    );
    assert_eq!(
        captured_value["result"]["agent"]["stats"]["ai_usage"]["agent"]["cost_micros"],
        serde_json::Value::Null
    );
    assert_eq!(
        captured_value["result"]["agent"]["stats"]["ai_usage"]["agent"]["cost_known"],
        false
    );
    assert_eq!(
        captured_value["result"]["agent"]["stats"]["ai_usage"]["agent"]["tokens_known"],
        true
    );
    let stored_bytes = serde_json::to_vec(&stored_result).expect("serialize stored result");
    if matches!(mutation, ResultMetadataMutation::SmallDecimals) {
        let samples = stored_result["result"]["agent"]["stats"]["samples"]
            .as_array()
            .unwrap();
        assert_eq!(samples.len(), 9_000);
        assert!(samples.iter().all(|sample| sample.as_f64() == Some(1e-23)));
        let payloads: Vec<serde_json::Value> = sqlx::query_scalar(
            "SELECT payload FROM events WHERE command_id=$1 AND worker_seq IN (1,2) ORDER BY worker_seq",
        ).bind(command_uuid).fetch_all(pool).await.unwrap();
        assert_eq!(payloads.len(), 2);
        assert_eq!(payloads[0]["samples"].as_array().unwrap().len(), 2_000);
        assert_eq!(payloads[0]["samples"][1_999].as_f64(), Some(1e-23));
        assert_eq!(payloads[1]["type"], "payload_truncated");
        assert_eq!(payloads[1]["truncated"], true);
    }
    if output_limit {
        assert_eq!(stored_result["error"]["code"], "output_limit");
        let payload = &stored_result["result"];
        assert!(payload.get("orchestrator_plan").is_none());
        assert!(payload.get("reviewer").is_none());
        assert_eq!(
            payload["agent"]["stats"]["ai_usage"]["reviewer"]["input_tokens"],
            30
        );
    }
    if matches!(mutation, ResultMetadataMutation::DenseMetadata) {
        assert_eq!(
            stored_result["result"]["verify"]["output"],
            "Full verify report"
        );
        assert!(
            !stored_result["result"]["verify"]["output_truncated"]
                .as_bool()
                .unwrap()
        );
        assert!(
            stored_result["result"]["agent"]["stats"]
                .get("samples")
                .is_none()
        );
    }
    if reviewer_error {
        for details in [
            &stored_result["error"]["details"],
            &stored_result["result"]["failure"]["diagnostics"],
            &stored_result["result"]["reviewer"]["failure"]["details"],
        ] {
            assert_eq!(details["configuration_error_code"], "provider.auth");
            assert_eq!(details["stage"], "reviewer");
            assert_eq!(details["reviewer_attempts"], 1);
        }
        let (run, output, attempts, attention): (Uuid, String, i32, String) = sqlx::query_as(
            "SELECT r.id, r.verify_output, t.attempts_used, t.needs_attention_reason
             FROM tasks t JOIN runs r ON r.task_id=t.id WHERE t.id=$1 AND t.status='blocked'
             AND r.failure_reason='reviewer_config_failed'",
        )
        .bind(task)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(attention, "provider_auth_required");
        assert_eq!(attempts, 0);
        assert_eq!(output, format!("first {} last", "猫".repeat(8_500)));
        let session = login(&app, &format!("{slug}@at-s02-e2e.test")).await;
        let read = send_json(
            &app,
            Method::GET,
            &format!("/api/v1/runs/{run}/evidence"),
            session.read_headers(),
            None,
        )
        .await;
        assert_eq!(read.status, axum::http::StatusCode::OK);
        assert_eq!(read.body["verify"]["output"], output);
        assert_eq!(read.body["verify"]["output_truncated"], false);
        assert_eq!(read.body["verify"]["passed"], true);
        assert_eq!(read.body["failure"]["provider_auth_required"], true);
    }
    assert!(
        stored_bytes.len() <= 262_144,
        "{mutation:?}: stored result must fit server result cap ({} bytes)",
        stored_bytes.len()
    );
    let stored_changed_files = stored_result["result"]["changed_files"]
        .as_array()
        .expect("stored changed_files");
    assert!(
        stored_changed_files.len() <= 1_000,
        "{mutation:?}: changed_files must be bounded"
    );
    if matches!(mutation, ResultMetadataMutation::OversizedChangedFiles) {
        assert!(
            stored_changed_files.len() >= 200,
            "{mutation:?}: size fitting should retain changed-file evidence"
        );
        assert!(stored_changed_files.iter().all(|file| {
            file.as_str()
                .is_some_and(|text| text.chars().count() <= 1_024)
        }));
    }

    let command_id_text = command_uuid.to_string();
    assert_eq!(
        path,
        format!("/api/v1/worker/commands/{command_id_text}/result")
    );
    let command_id = CommandId::from_uuid(command_uuid);
    let client = WorkerClient::new(&config).expect("worker client");
    for replay_index in 0..2 {
        let replay = client
            .submit_result(command_id, &captured)
            .await
            .expect("sanitized result replay accepted");
        assert_eq!(replay.status, expected_status);
        assert_eq!(
            ledger_rows(pool, project).await,
            expected_rows,
            "{mutation:?}: replay {replay_index} must not duplicate or alter spend"
        );
        assert_eq!(
            count_budget_events(pool, project).await,
            (2, 2),
            "{mutation:?}: replay must not append extra budget events/audits"
        );
        let reservation_after_replay: (String, String) = sqlx::query_as(
            "SELECT status, COALESCE(released_reason, '') FROM budget_reservations \
             WHERE project_id = $1 AND task_id = $2 AND run_id = $3",
        )
        .bind(project)
        .bind(task)
        .bind(run_id)
        .fetch_one(pool)
        .await
        .expect("reservation after replay");
        assert_eq!(
            reservation_after_replay,
            ("consumed".to_owned(), "completed".to_owned())
        );
    }
    let completed_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND status = $2",
    )
    .bind(task)
    .bind(if reviewer_error || output_limit {
        "failed"
    } else {
        "completed"
    })
    .fetch_one(pool)
    .await
    .expect("completed command count");
    assert_eq!(completed_commands, 1);
    if output_limit {
        let row = sqlx::query(
            "SELECT t.status, t.attempts_used, t.infra_attempts, r.status AS run_status,
                    r.failure_class, r.failure_reason,
                    (SELECT count(*) FROM review_decisions WHERE run_id = r.id) AS decisions,
                    (SELECT count(*) FROM worker_commands WHERE task_id = t.id
                     AND kind = 'run_task' AND status = 'queued' AND run_id IS NULL) AS queued,
                    (SELECT count(*) FROM budget_reservations WHERE task_id = t.id
                     AND status = 'active' AND run_id IS NULL) AS reserved
             FROM tasks t JOIN runs r ON r.task_id = t.id WHERE t.id = $1 AND r.id = $2",
        )
        .bind(task)
        .bind(run_id)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(row.get::<&str, _>("status"), "ready");
        assert_eq!(row.get::<&str, _>("run_status"), "failed");
        assert_eq!(row.get::<&str, _>("failure_class"), "infrastructure");
        assert_eq!(row.get::<&str, _>("failure_reason"), "infrastructure");
        assert_eq!(row.get::<i32, _>("attempts_used"), 0);
        assert_eq!(row.get::<i32, _>("infra_attempts"), 1);
        assert_eq!(row.get::<i64, _>("decisions"), 0);
        assert_eq!(row.get::<i64, _>("queued"), 1);
        assert_eq!(row.get::<i64, _>("reserved"), 1);
    }

    shutdown.cancel(CommandCancelReason::Shutdown);
    let outcome = tokio::time::timeout(Duration::from_secs(10), runtime_task)
        .await
        .expect("join worker runtime")
        .expect("worker task");
    assert!(outcome.is_ok(), "worker runtime error: {outcome:?}");
}

#[tokio::test]
async fn worker_runtime_oversized_required_plan_refunds_attempt_and_settles_once() {
    let db = support::db::TestDatabase::create_migrated()
        .await
        .expect("PostgreSQL");
    assert_mutation_result_settles_exact_usage(
        &db,
        ResultMetadataMutation::OversizedRequiredPlan,
        "s02-e2e-oversized-plan",
    )
    .await;
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn worker_runtime_decimal_metadata_survives_http_and_postgres_without_growth() {
    let db = support::db::TestDatabase::create_migrated()
        .await
        .expect("PostgreSQL");
    assert_mutation_result_settles_exact_usage(
        &db,
        ResultMetadataMutation::SmallDecimals,
        "s02-e2e-decimal-metadata",
    )
    .await;
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn worker_runtime_dense_json_fits_postgres_and_settles_once() {
    let db = support::db::TestDatabase::create_migrated()
        .await
        .expect("PostgreSQL");
    assert_mutation_result_settles_exact_usage(
        &db,
        ResultMetadataMutation::DenseMetadata,
        "s02-e2e-dense-metadata",
    )
    .await;
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn worker_runtime_oversized_reviewer_error_preserves_verify_and_settles_once() {
    let db = support::db::TestDatabase::create_migrated()
        .await
        .expect("PostgreSQL");
    assert_mutation_result_settles_exact_usage(
        &db,
        ResultMetadataMutation::OversizedReviewerError,
        "s02-e2e-oversized-reviewer",
    )
    .await;
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn worker_runtime_invalid_non_usage_metadata_preserves_usage_and_settles_once() {
    let Some(db) = migrated_test_db_or_skip(
        "worker_runtime_invalid_non_usage_metadata_preserves_usage_and_settles_once",
    )
    .await
    else {
        return;
    };
    assert_mutation_result_settles_exact_usage(
        &db,
        ResultMetadataMutation::InvalidNonUsageMetadata,
        "s02-e2e-invalid-metadata",
    )
    .await;
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn worker_runtime_oversized_changed_files_preserve_usage_and_settle_once() {
    let Some(db) = migrated_test_db_or_skip(
        "worker_runtime_oversized_changed_files_preserve_usage_and_settle_once",
    )
    .await
    else {
        return;
    };
    assert_mutation_result_settles_exact_usage(
        &db,
        ResultMetadataMutation::OversizedChangedFiles,
        "s02-e2e-oversized-files",
    )
    .await;
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn worker_runtime_retains_streamed_usage_once_when_stats_missing_or_failed() {
    let Some(db) = migrated_test_db_or_skip(
        "worker_runtime_retains_streamed_usage_once_when_stats_missing_or_failed",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, task) = seed_project_task_for_worker(pool, "s02-e2e-streamed-usage").await;
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let server = LiveServer::spawn(app.router.clone()).await;
    let fixture = WorkerFixture::new(project, &token);
    let config = fixture.config(&server.url);

    // Agent stats fields are missing while the stream reports repeated identical usage (must be
    // retained once, not summed). Reviewer stats call fails outright while the stream reported an
    // explicit zero cost (must stay known zero). No real OpenCode/network model is called.
    let agent_script = s02_agent_script("Implemented the change.")
        .with_partial_usage(None, None, None)
        .with_usage_event(100, 20, 60)
        .with_usage_event(100, 20, 60)
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let reviewer_script = s02_reviewer_script(approve_json())
        .with_stats_error(atrium_worker::opencode::OpenCodeError::protocol(
            "fake stats",
            "stats endpoint failed",
        ))
        .with_usage_event(30, 10, 0);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let executor = Arc::new(AtriumExecutor::with_runtime(fake));
    let runtime = WorkerRuntime::new(config, executor).expect("worker runtime");
    let shutdown = Cancellation::new();
    let shutdown_for_run = shutdown.clone();
    let runtime_task =
        tokio::spawn(async move { runtime.run_with_shutdown(shutdown_for_run).await });

    wait_for_worker_registration(pool, Duration::from_secs(10)).await;
    let now = OffsetDateTime::now_utc();
    SupervisorService::new(pool.clone())
        .tick(now)
        .await
        .expect("supervisor tick");

    wait_for_ledger_rows(pool, project, 2, Duration::from_secs(20)).await;
    let rows = ledger_rows(pool, project).await;
    assert_eq!(
        rows,
        vec![
            ("reviewer_usage".to_owned(), 0, 30, 10, true, true),
            ("run_usage".to_owned(), 60, 100, 20, true, true),
        ],
        "streamed usage is retained once for missing and failed final stats"
    );
    assert_eq!(count_budget_events(pool, project).await, (2, 2));
    let reservation: (String, String) = sqlx::query_as(
        "SELECT status, COALESCE(released_reason, '') FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("reservation");
    assert_eq!(reservation.0, "consumed");
    assert_eq!(reservation.1, "completed");
    let stored_ai_usage: serde_json::Value =
        sqlx::query_scalar("SELECT result -> 'result' -> 'agent' -> 'stats' -> 'ai_usage' FROM worker_commands WHERE task_id = $1")
            .bind(task)
            .fetch_one(pool)
            .await
            .expect("stored ai_usage");
    assert_eq!(stored_ai_usage["agent"]["input_tokens"], 100);
    assert_eq!(stored_ai_usage["agent"]["output_tokens"], 20);
    assert_eq!(stored_ai_usage["agent"]["cost_micros"], 60);
    assert_eq!(stored_ai_usage["agent"]["cost_known"], true);
    assert_eq!(stored_ai_usage["reviewer"]["cost_micros"], 0);
    assert_eq!(stored_ai_usage["reviewer"]["cost_known"], true);

    shutdown.cancel(CommandCancelReason::Shutdown);
    let outcome = tokio::time::timeout(Duration::from_secs(5), runtime_task)
        .await
        .expect("join worker runtime")
        .expect("worker task");
    assert!(outcome.is_ok(), "worker runtime error: {outcome:?}");
}

#[tokio::test]
async fn distinct_billed_steps_with_repeated_events_missing_stats_and_replay_settle_once_over_http()
{
    let Some(db) = migrated_test_db_or_skip(
        "distinct_billed_steps_with_repeated_events_missing_stats_and_replay_settle_once_over_http",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, task) = seed_project_task_for_worker(pool, "s02-e2e-distinct-steps").await;
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let server = LiveServer::spawn(app.router.clone()).await;
    let fixture = WorkerFixture::new(project, &token);
    let config = fixture.config(&server.url);
    let client = WorkerClient::new(&config).expect("worker client");
    let registration = client
        .register(&RegisterRequest {
            protocol_version: WORKER_PROTOCOL_VERSION,
            worker_id: None,
            worker_key: Some(format!("s02-e2e-steps-{}", Uuid::now_v7())),
            name: "atrium-worker-s02-e2e-steps".to_owned(),
            version: worker_version().to_owned(),
            build_commit: build_commit(),
            os: std::env::consts::OS.to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
            capabilities: WorkerCapabilities {
                hardware: None,
                labels: Vec::new(),
                disk: None,
                opencode_live: None,
                command_kinds: CommandKind::P2_KINDS.to_vec(),
                sandboxes: Vec::new(),
                toolchains: Vec::new(),
                renderers: Vec::new(),
                opencode: OpencodeCapability {
                    models: None,
                    version: "test".to_owned(),
                },
                git: None,
                shell: None,
            },
            capacity: WorkerCapacity {
                build_capacity_slots: None,
                recommended_slots: None,
                slots: 1,
                labels: vec!["worker".to_owned()],
            },
        })
        .await
        .expect("register worker");
    SupervisorService::new(pool.clone())
        .tick(OffsetDateTime::now_utc())
        .await
        .expect("supervisor tick");
    let claimed = client
        .claim(&ClaimRequest {
            worker_id: registration.worker_id,
            available_slots: 1,
            supported_kinds: CommandKind::P2_KINDS.to_vec(),
            wait_ms: 0,
        })
        .await
        .expect("claim request")
        .expect("claimed command");
    let envelope = claimed.command;

    // Each phase has two distinct billed steps (different message ids) and repeated updates for
    // each step, plus a session-level cumulative snapshot covering the same calls (anonymous
    // update). Final stats are missing for the agent (usage fields absent) and fail for the
    // reviewer, so the worker must sum distinct steps once without double-counting repeated or
    // cumulative snapshot events, then the server must settle the combined usage exactly once
    // across replay.
    let agent_script = s02_agent_script("Implemented the change.")
        .with_partial_usage(None, None, None)
        .with_step_usage_event("agent-step-1", 100, 20, 60)
        .with_step_usage_event("agent-step-1", 100, 20, 60)
        .with_step_usage_event("agent-step-2", 40, 10, 30)
        .with_step_usage_event("agent-step-2", 40, 10, 30)
        .with_usage_event(140, 30, 90)
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let reviewer_script = s02_reviewer_script(approve_json())
        .with_stats_error(atrium_worker::opencode::OpenCodeError::protocol(
            "fake stats",
            "stats endpoint failed",
        ))
        .with_step_usage_event("review-step-1", 20, 5, 15)
        .with_step_usage_event("review-step-1", 20, 5, 15)
        .with_step_usage_event("review-step-2", 10, 5, 5)
        .with_step_usage_event("review-step-2", 10, 5, 5)
        .with_usage_event(30, 10, 20);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let executor = AtriumExecutor::with_runtime(fake);
    let services =
        Arc::new(WorkerServices::build(Arc::new(config.clone())).expect("worker services"));
    let (events, _receiver) = EventSink::channel(
        RedactionConfig::default()
            .with_known_secret(envelope.lease_token.clone())
            .with_known_secret(token.clone()),
    );
    let context = CommandContext {
        command: Arc::new(envelope.clone()),
        worker_id: registration.worker_id,
        lease_expires_at: envelope.expires_at,
        events,
        cancellation: Cancellation::new(),
        services,
        phase_budget_gate: None,
    };
    let execution = executor.handle(context).await;
    assert_eq!(execution.status, CommandResultStatus::Succeeded);
    let usage = execution.usage.expect("combined usage");
    assert_eq!(
        (usage.input_tokens, usage.output_tokens, usage.cost_micros),
        (170, 40, 110),
        "two distinct steps per phase must be summed, repeated events retained once"
    );
    let stored_result = execution.result.clone().expect("run result");
    let value = serde_json::to_value(&stored_result).expect("result json");
    assert_eq!(
        value["agent"]["stats"]["ai_usage"]["agent"]["input_tokens"],
        140
    );
    assert_eq!(
        value["agent"]["stats"]["ai_usage"]["agent"]["output_tokens"],
        30
    );
    assert_eq!(
        value["agent"]["stats"]["ai_usage"]["agent"]["cost_micros"],
        90
    );
    assert_eq!(
        value["agent"]["stats"]["ai_usage"]["reviewer"]["input_tokens"],
        30
    );
    assert_eq!(
        value["agent"]["stats"]["ai_usage"]["reviewer"]["output_tokens"],
        10
    );
    assert_eq!(
        value["agent"]["stats"]["ai_usage"]["reviewer"]["cost_micros"],
        20
    );

    let started = timestamp_now();
    let request = CommandResultRequest {
        worker_id: registration.worker_id,
        lease_id: envelope.lease_id,
        lease_token: envelope.lease_token.clone(),
        idempotency_key: envelope.idempotency_key.clone(),
        status: execution.status,
        started_at: started,
        finished_at: started,
        result: execution.result.clone(),
        usage: execution.usage,
        artifacts: execution.artifacts.clone(),
        error: execution.error.clone(),
    };
    let response = client
        .submit_result(envelope.command_id, &request)
        .await
        .expect("combined usage result accepted");
    assert_eq!(response.status, CommandResultStatus::Succeeded);
    assert_eq!(
        ledger_rows(pool, project).await,
        vec![
            ("reviewer_usage".to_owned(), 20, 30, 10, true, true),
            ("run_usage".to_owned(), 90, 140, 30, true, true),
        ],
        "combined distinct-step usage must be persisted once"
    );
    assert_eq!(count_budget_events(pool, project).await, (2, 2));
    let reservation: (String, String) = sqlx::query_as(
        "SELECT status, COALESCE(released_reason, '') FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("reservation");
    assert_eq!(reservation.0, "consumed");
    assert_eq!(reservation.1, "completed");
    let command_status: String =
        sqlx::query_scalar("SELECT status FROM worker_commands WHERE id = $1")
            .bind(envelope.command_id.as_uuid())
            .fetch_one(pool)
            .await
            .expect("command status");
    assert_eq!(command_status, "completed");
    let stored_ai_usage: serde_json::Value =
        sqlx::query_scalar("SELECT result -> 'result' -> 'agent' -> 'stats' -> 'ai_usage' FROM worker_commands WHERE id = $1")
            .bind(envelope.command_id.as_uuid())
            .fetch_one(pool)
            .await
            .expect("stored ai_usage");
    assert_eq!(stored_ai_usage["agent"]["cost_micros"], 90);
    assert_eq!(stored_ai_usage["reviewer"]["cost_micros"], 20);

    // Replayed HTTP delivery must be idempotent: same ledger total, no extra rows/events/audits.
    let replay = client
        .submit_result(envelope.command_id, &request)
        .await
        .expect("duplicate combined usage result replay");
    assert_eq!(replay.status, CommandResultStatus::Succeeded);
    assert_eq!(
        ledger_rows(pool, project).await,
        vec![
            ("reviewer_usage".to_owned(), 20, 30, 10, true, true),
            ("run_usage".to_owned(), 90, 140, 30, true, true),
        ],
        "replayed delivery must not double-count combined usage"
    );
    assert_eq!(count_budget_events(pool, project).await, (2, 2));
}

#[tokio::test]
async fn incomplete_step_snapshot_and_usage_after_max_events_settle_once_over_http() {
    let Some(db) = migrated_test_db_or_skip(
        "incomplete_step_snapshot_and_usage_after_max_events_settle_once_over_http",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, task) =
        seed_project_task_for_worker(pool, "s02-e2e-incomplete-steps-cap").await;
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let server = LiveServer::spawn(app.router.clone()).await;
    let fixture = WorkerFixture::new(project, &token);
    let config = fixture.config(&server.url);
    let client = WorkerClient::new(&config).expect("worker client");
    let registration = client
        .register(&RegisterRequest {
            protocol_version: WORKER_PROTOCOL_VERSION,
            worker_id: None,
            worker_key: Some(format!("s02-e2e-cap-{}", Uuid::now_v7())),
            name: "atrium-worker-s02-e2e-cap".to_owned(),
            version: worker_version().to_owned(),
            build_commit: build_commit(),
            os: std::env::consts::OS.to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
            capabilities: WorkerCapabilities {
                hardware: None,
                labels: Vec::new(),
                disk: None,
                opencode_live: None,
                command_kinds: CommandKind::P2_KINDS.to_vec(),
                sandboxes: Vec::new(),
                toolchains: Vec::new(),
                renderers: Vec::new(),
                opencode: OpencodeCapability {
                    models: None,
                    version: "test".to_owned(),
                },
                git: None,
                shell: None,
            },
            capacity: WorkerCapacity {
                build_capacity_slots: None,
                recommended_slots: None,
                slots: 1,
                labels: vec!["worker".to_owned()],
            },
        })
        .await
        .expect("register worker");
    SupervisorService::new(pool.clone())
        .tick(OffsetDateTime::now_utc())
        .await
        .expect("supervisor tick");
    let claimed = client
        .claim(&ClaimRequest {
            worker_id: registration.worker_id,
            available_slots: 1,
            supported_kinds: CommandKind::P2_KINDS.to_vec(),
            wait_ms: 0,
        })
        .await
        .expect("claim request")
        .expect("claimed command");
    let envelope = claimed.command;

    // Each phase emits a filler event (which consumes the max_events=1 callback budget) followed
    // by per-step usage covering only step-1 and a complete cumulative session snapshot covering
    // step-2 too. Agent final stats fields are missing and reviewer final stats fail outright.
    // The worker must retain the complete streamed usage from events after max_events, then the
    // server must settle it exactly once across replayed HTTP result delivery.
    let agent_script = s02_agent_script("Implemented the change.")
        .with_partial_usage(None, None, None)
        .with_text_event("agent progress before event cap")
        .with_step_usage_event("agent-step-1", 100, 20, 60)
        .with_usage_event(140, 30, 90)
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let reviewer_script = s02_reviewer_script(approve_json())
        .with_stats_error(OpenCodeError::protocol(
            "fake stats",
            "stats endpoint failed",
        ))
        .with_text_event("reviewer progress before event cap")
        .with_step_usage_event("reviewer-step-1", 20, 5, 15)
        .with_usage_event(30, 10, 20);
    let fake = Arc::new(CappedEventRuntime::new(
        FakeRuntime::with_scripts(vec![agent_script, reviewer_script]),
        1,
    ));
    let executor = AtriumExecutor::with_runtime(fake.clone());
    let services =
        Arc::new(WorkerServices::build(Arc::new(config.clone())).expect("worker services"));
    let (events, _receiver) = EventSink::channel(
        RedactionConfig::default()
            .with_known_secret(envelope.lease_token.clone())
            .with_known_secret(token.clone()),
    );
    let context = CommandContext {
        command: Arc::new(envelope.clone()),
        worker_id: registration.worker_id,
        lease_expires_at: envelope.expires_at,
        events,
        cancellation: Cancellation::new(),
        services,
        phase_budget_gate: None,
    };
    let execution = executor.handle(context).await;
    assert_eq!(execution.status, CommandResultStatus::Succeeded);
    let usage = execution.usage.expect("combined complete usage");
    assert_eq!(
        (usage.input_tokens, usage.output_tokens, usage.cost_micros),
        (170, 40, 110),
        "usage after max_events and complete cumulative snapshots must be retained once per phase"
    );
    let stored_result = execution.result.clone().expect("run result");
    let value = serde_json::to_value(&stored_result).expect("result json");
    assert_eq!(
        value["agent"]["stats"]["ai_usage"]["agent"]["input_tokens"],
        140
    );
    assert_eq!(
        value["agent"]["stats"]["ai_usage"]["agent"]["output_tokens"],
        30
    );
    assert_eq!(
        value["agent"]["stats"]["ai_usage"]["agent"]["cost_micros"],
        90
    );
    assert_eq!(
        value["agent"]["stats"]["ai_usage"]["reviewer"]["input_tokens"],
        30
    );
    assert_eq!(
        value["agent"]["stats"]["ai_usage"]["reviewer"]["output_tokens"],
        10
    );
    assert_eq!(
        value["agent"]["stats"]["ai_usage"]["reviewer"]["cost_micros"],
        20
    );
    assert_eq!(
        fake.recorded().prompts.len(),
        2,
        "only deterministic fake runtime sessions ran; no paid model calls"
    );

    let started = timestamp_now();
    let request = CommandResultRequest {
        worker_id: registration.worker_id,
        lease_id: envelope.lease_id,
        lease_token: envelope.lease_token.clone(),
        idempotency_key: envelope.idempotency_key.clone(),
        status: execution.status,
        started_at: started,
        finished_at: started,
        result: execution.result.clone(),
        usage: execution.usage,
        artifacts: execution.artifacts.clone(),
        error: execution.error.clone(),
    };
    let response = client
        .submit_result(envelope.command_id, &request)
        .await
        .expect("complete usage result accepted");
    assert_eq!(response.status, CommandResultStatus::Succeeded);
    assert_eq!(
        ledger_rows(pool, project).await,
        vec![
            ("reviewer_usage".to_owned(), 20, 30, 10, true, true),
            ("run_usage".to_owned(), 90, 140, 30, true, true),
        ],
        "complete consumption must be persisted once through worker-to-PostgreSQL settlement"
    );
    assert_eq!(count_budget_events(pool, project).await, (2, 2));
    let reservation: (String, String) = sqlx::query_as(
        "SELECT status, COALESCE(released_reason, '') FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("reservation");
    assert_eq!(reservation.0, "consumed");
    assert_eq!(reservation.1, "completed");
    let command_status: String =
        sqlx::query_scalar("SELECT status FROM worker_commands WHERE id = $1")
            .bind(envelope.command_id.as_uuid())
            .fetch_one(pool)
            .await
            .expect("command status");
    assert_eq!(command_status, "completed");

    // Replayed HTTP delivery must not lose or duplicate consumption.
    let replay = client
        .submit_result(envelope.command_id, &request)
        .await
        .expect("duplicate complete usage result replay");
    assert_eq!(replay.status, CommandResultStatus::Succeeded);
    assert_eq!(
        ledger_rows(pool, project).await,
        vec![
            ("reviewer_usage".to_owned(), 20, 30, 10, true, true),
            ("run_usage".to_owned(), 90, 140, 30, true, true),
        ],
        "replay must record complete consumption exactly once"
    );
    assert_eq!(count_budget_events(pool, project).await, (2, 2));
}

#[tokio::test]
async fn prompt_acknowledgement_failure_preserves_usage_once_over_http() {
    let Some(db) =
        migrated_test_db_or_skip("prompt_acknowledgement_failure_preserves_usage_once_over_http")
            .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, task) = seed_project_task_for_worker(pool, "s02-e2e-prompt-ack").await;
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let server = LiveServer::spawn(app.router.clone()).await;
    let fixture = WorkerFixture::new(project, &token);
    let config = fixture.config(&server.url);
    let client = WorkerClient::new(&config).expect("worker client");
    let registration = client
        .register(&RegisterRequest {
            protocol_version: WORKER_PROTOCOL_VERSION,
            worker_id: None,
            worker_key: Some(format!("s02-e2e-ack-{}", Uuid::now_v7())),
            name: "atrium-worker-s02-e2e-ack".to_owned(),
            version: worker_version().to_owned(),
            build_commit: build_commit(),
            os: std::env::consts::OS.to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
            capabilities: WorkerCapabilities {
                hardware: None,
                labels: Vec::new(),
                disk: None,
                opencode_live: None,
                command_kinds: CommandKind::P2_KINDS.to_vec(),
                sandboxes: Vec::new(),
                toolchains: Vec::new(),
                renderers: Vec::new(),
                opencode: OpencodeCapability {
                    models: None,
                    version: "test".to_owned(),
                },
                git: None,
                shell: None,
            },
            capacity: WorkerCapacity {
                build_capacity_slots: None,
                recommended_slots: None,
                slots: 1,
                labels: vec!["worker".to_owned()],
            },
        })
        .await
        .expect("register worker");
    SupervisorService::new(pool.clone())
        .tick(OffsetDateTime::now_utc())
        .await
        .expect("supervisor tick");
    let claimed = client
        .claim(&ClaimRequest {
            worker_id: registration.worker_id,
            available_slots: 1,
            supported_kinds: CommandKind::P2_KINDS.to_vec(),
            wait_ms: 0,
        })
        .await
        .expect("claim request")
        .expect("claimed command");
    let envelope = claimed.command;

    // The prompt acknowledgement fails (timeout) after the model session already produced
    // usage. The executor must keep that actual consumption instead of dropping it, and the
    // server must persist it exactly once even though the run failed.
    let agent_script = s02_agent_script("Implemented the change.")
        .with_usage(100, 20, 60)
        .with_prompt_error(atrium_worker::opencode::OpenCodeError::timeout(
            "prompt",
            Duration::from_secs(5),
        ));
    let fake = Arc::new(FakeRuntime::with_scripts(vec![agent_script]));
    let executor = AtriumExecutor::with_runtime(fake);
    let services =
        Arc::new(WorkerServices::build(Arc::new(config.clone())).expect("worker services"));
    let (events, _receiver) = EventSink::channel(
        RedactionConfig::default()
            .with_known_secret(envelope.lease_token.clone())
            .with_known_secret(token.clone()),
    );
    let context = CommandContext {
        command: Arc::new(envelope.clone()),
        worker_id: registration.worker_id,
        lease_expires_at: envelope.expires_at,
        events,
        cancellation: Cancellation::new(),
        services,
        phase_budget_gate: None,
    };
    let execution = executor.handle(context).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let usage = execution.usage.expect("actual usage preserved");
    assert_eq!(
        (usage.input_tokens, usage.output_tokens, usage.cost_micros),
        (100, 20, 60)
    );
    let started = timestamp_now();
    let request = CommandResultRequest {
        worker_id: registration.worker_id,
        lease_id: envelope.lease_id,
        lease_token: envelope.lease_token.clone(),
        idempotency_key: envelope.idempotency_key.clone(),
        status: execution.status,
        started_at: started,
        finished_at: started,
        result: execution.result.clone(),
        usage: execution.usage,
        artifacts: execution.artifacts.clone(),
        error: execution.error.clone(),
    };
    let response = client
        .submit_result(envelope.command_id, &request)
        .await
        .expect("failed result accepted");
    assert_eq!(response.status, CommandResultStatus::Failed);
    assert_eq!(
        ledger_rows(pool, project).await,
        vec![("run_usage".to_owned(), 60, 100, 20, true, true)],
        "actual usage must be persisted once when the prompt acknowledgement fails"
    );
    assert_eq!(count_budget_events(pool, project).await, (1, 1));

    let stored_ai_usage: serde_json::Value =
        sqlx::query_scalar("SELECT result -> 'result' -> 'agent' -> 'stats' -> 'ai_usage' FROM worker_commands WHERE task_id = $1 ORDER BY created_at ASC LIMIT 1")
            .bind(task)
            .fetch_one(pool)
            .await
            .expect("stored ai_usage");
    assert_eq!(stored_ai_usage["agent"]["input_tokens"], 100);
    assert_eq!(stored_ai_usage["agent"]["output_tokens"], 20);
    assert_eq!(stored_ai_usage["agent"]["cost_micros"], 60);
    assert_eq!(stored_ai_usage["agent"]["cost_known"], true);
    assert!(stored_ai_usage.get("reviewer").is_none());

    // Repeated identical delivery over HTTP replays idempotently; no double count.
    let replay = client
        .submit_result(envelope.command_id, &request)
        .await
        .expect("duplicate failed result replay");
    assert_eq!(replay.status, CommandResultStatus::Failed);
    assert_eq!(ledger_rows(pool, project).await.len(), 1);
    assert_eq!(count_budget_events(pool, project).await, (1, 1));
}

#[derive(Clone, Copy)]
enum CancelAt {
    AgentPromptWithoutStats,
    ReviewerStop,
    ReviewerStopPartial,
    ReviewerStopZero,
}

struct CancellingRuntime {
    inner: FakeRuntime,
    cancellation: Cancellation,
    point: CancelAt,
    stop_calls: AtomicUsize,
}

impl OpenCodeRuntime for CancellingRuntime {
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
        Box::pin(async move {
            self.inner.prompt(session_id, prompt, cancel).await?;
            if matches!(self.point, CancelAt::AgentPromptWithoutStats) {
                self.cancellation
                    .cancel(CommandCancelReason::ServerRequested);
            }
            Ok(())
        })
    }

    fn stream<'a>(
        &'a self,
        session_id: &'a str,
        options: StreamOptions,
        cancel: CancelToken,
        on_event: EventCallback<'a>,
    ) -> BoxFuture<'a, OpenCodeResult<StreamOutcome>> {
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
        Box::pin(async move {
            let result = self.inner.stop().await;
            let call = self.stop_calls.fetch_add(1, Ordering::SeqCst) + 1;
            if call == 2 && !matches!(self.point, CancelAt::AgentPromptWithoutStats) {
                self.cancellation
                    .cancel(CommandCancelReason::ServerRequested);
            }
            result
        })
    }
}

struct ClaimedWorkerExecution {
    envelope: CommandEnvelope,
    execution: CommandExecutionResult,
    worker_id: WorkerId,
    task_id: Uuid,
    queue: QueueService,
    owner: Uuid,
}

async fn claim_and_execute_cancelled(
    pool: &PgPool,
    config: &WorkerConfig,
    owner: Uuid,
    token: &str,
    point: CancelAt,
) -> ClaimedWorkerExecution {
    let client = WorkerClient::new(config).expect("worker client");
    let registration = client
        .register(&RegisterRequest {
            protocol_version: WORKER_PROTOCOL_VERSION,
            worker_id: None,
            worker_key: Some(format!("s02-e2e-{}", Uuid::now_v7())),
            name: "atrium-worker-s02-e2e".to_owned(),
            version: worker_version().to_owned(),
            build_commit: build_commit(),
            os: std::env::consts::OS.to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
            capabilities: WorkerCapabilities {
                hardware: None,
                labels: Vec::new(),
                disk: None,
                opencode_live: None,
                command_kinds: CommandKind::P2_KINDS.to_vec(),
                sandboxes: Vec::new(),
                toolchains: Vec::new(),
                renderers: Vec::new(),
                opencode: OpencodeCapability {
                    models: None,
                    version: "test".to_owned(),
                },
                git: None,
                shell: None,
            },
            capacity: WorkerCapacity {
                build_capacity_slots: None,
                recommended_slots: None,
                slots: 1,
                labels: vec!["worker".to_owned()],
            },
        })
        .await
        .expect("register worker");

    let now = OffsetDateTime::now_utc();
    SupervisorService::new(pool.clone())
        .tick(now)
        .await
        .expect("supervisor tick");
    let claimed = client
        .claim(&ClaimRequest {
            worker_id: registration.worker_id,
            available_slots: 1,
            supported_kinds: CommandKind::P2_KINDS.to_vec(),
            wait_ms: 0,
        })
        .await
        .expect("claim request")
        .expect("claimed command");
    let envelope = claimed.command;
    let task_id = envelope.task_id.expect("task id").as_uuid();

    let services =
        Arc::new(WorkerServices::build(Arc::new(config.clone())).expect("worker services"));
    let cancellation = Cancellation::new();
    let agent = s02_agent_script("Implemented the change.")
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let reviewer = s02_reviewer_script(approve_json());
    let (agent_script, reviewer_script) = match point {
        CancelAt::AgentPromptWithoutStats => (
            s02_agent_script("Interrupted.")
                .with_stats_error(OpenCodeError::protocol("stats", "Unavailable after abort.")),
            reviewer,
        ),
        CancelAt::ReviewerStop => (
            agent.with_usage(100, 20, 60),
            reviewer.with_usage(30, 10, 30),
        ),
        CancelAt::ReviewerStopPartial => (
            agent.with_partial_usage(Some(100), None, None),
            reviewer.with_partial_usage(Some(0), None, Some(0)),
        ),
        CancelAt::ReviewerStopZero => (agent.with_usage(0, 0, 0), reviewer.with_usage(0, 0, 0)),
    };
    let runtime = Arc::new(CancellingRuntime {
        inner: FakeRuntime::with_scripts(vec![agent_script, reviewer_script]),
        cancellation: cancellation.clone(),
        point,
        stop_calls: AtomicUsize::new(0),
    });
    let executor = AtriumExecutor::with_runtime(runtime);
    let (events, _receiver) = EventSink::channel(
        RedactionConfig::default()
            .with_known_secret(envelope.lease_token.clone())
            .with_known_secret(token.to_owned()),
    );
    let context = CommandContext {
        command: Arc::new(envelope.clone()),
        worker_id: registration.worker_id,
        lease_expires_at: envelope.expires_at,
        events,
        cancellation,
        services: Arc::clone(&services),
        phase_budget_gate: None,
    };
    let execution = executor.handle(context).await;
    assert_eq!(execution.status, CommandResultStatus::Cancelled);
    if matches!(point, CancelAt::ReviewerStop) {
        let usage = execution.usage.expect("cancelled usage evidence");
        assert_eq!(
            (usage.input_tokens, usage.output_tokens, usage.cost_micros),
            (130, 30, 90)
        );
    }
    assert!(
        execution.result.is_some(),
        "cancelled payload with ai_usage must be preserved"
    );

    ClaimedWorkerExecution {
        envelope,
        execution,
        worker_id: registration.worker_id,
        task_id,
        queue: QueueService::new(pool.clone()),
        owner,
    }
}

fn result_request(claimed: &ClaimedWorkerExecution) -> CommandResultRequest {
    let started = timestamp_now();
    CommandResultRequest {
        worker_id: claimed.worker_id,
        lease_id: claimed.envelope.lease_id,
        lease_token: claimed.envelope.lease_token.clone(),
        idempotency_key: claimed.envelope.idempotency_key.clone(),
        status: claimed.execution.status,
        started_at: started,
        finished_at: started,
        result: claimed.execution.result.clone(),
        usage: claimed.execution.usage,
        artifacts: claimed.execution.artifacts.clone(),
        error: claimed.execution.error.clone(),
    }
}

#[tokio::test]
async fn cancelled_agent_without_stats_records_one_unknown_phase_over_http() {
    let db = support::db::TestDatabase::create_migrated()
        .await
        .expect("PostgreSQL");
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, task) = seed_project_task_for_worker(pool, "cancel-unknown").await;
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let server = LiveServer::spawn(app.router.clone()).await;
    let fixture = WorkerFixture::new(project, &token);
    let config = fixture.config(&server.url);
    let claimed = claim_and_execute_cancelled(
        pool,
        &config,
        owner,
        &token,
        CancelAt::AgentPromptWithoutStats,
    )
    .await;
    let client = WorkerClient::new(&config).unwrap();
    let request = result_request(&claimed);
    let expected = json!({"agent":{
        "input_tokens":null, "output_tokens":null, "cost_micros":null,
        "input_tokens_known":false, "output_tokens_known":false,
        "tokens_known":false, "cost_known":false
    }});
    let result = serde_json::to_value(&request.result).unwrap();
    assert_eq!(result["agent"]["session_id"], "fake-ses-1");
    assert_eq!(result["agent"]["stats"]["ai_usage"], expected);
    for _ in 0..2 {
        let response = client
            .submit_result(claimed.envelope.command_id, &request)
            .await
            .unwrap();
        assert_eq!(response.status, CommandResultStatus::Cancelled);
        assert_eq!(
            ledger_rows(pool, project).await,
            vec![("run_usage".to_owned(), 0, 0, 0, false, false)]
        );
        assert_eq!(count_budget_events(pool, project).await, (1, 1));
    }
    let stored: serde_json::Value = sqlx::query_scalar(
        "SELECT result #> '{result,agent,stats,ai_usage}' FROM worker_commands
         WHERE id = $1 AND status = 'cancelled'",
    )
    .bind(claimed.envelope.command_id.as_uuid())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(stored, expected);
    assert_usage_projection(
        &app,
        "cancel-unknown",
        project,
        task,
        claimed.envelope.run_id.unwrap().as_uuid(),
        json!({"input_tokens":0, "output_tokens":0, "cost_micros":0}),
        json!({"input_tokens":"unknown", "output_tokens":"unknown", "cost_micros":"unknown"}),
    )
    .await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn accepted_cancelled_usage_delivery_and_replay_are_exactly_once_over_http() {
    accepted_cancellation(None).await;
}

#[tokio::test]
async fn cancelled_receipt_cannot_reject_or_block_a_task_via_a_stale_outer_error() {
    for code in ["verify_failed", "reviewer_config_failed"] {
        accepted_cancellation(Some(code)).await;
    }
}

async fn accepted_cancellation(stale_error: Option<&str>) {
    let db = support::db::TestDatabase::create_migrated()
        .await
        .expect("PostgreSQL");
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, _task) =
        seed_project_task_for_worker(pool, "s02-e2e-cancel-accepted").await;
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let server = LiveServer::spawn(app.router.clone()).await;
    let fixture = WorkerFixture::new(project, &token);
    let config = fixture.config(&server.url);
    let claimed =
        claim_and_execute_cancelled(pool, &config, owner, &token, CancelAt::ReviewerStop).await;
    let client = WorkerClient::new(&config).expect("worker client");
    let mut request = result_request(&claimed);
    if let Some(code) = stale_error {
        request.error = Some(atrium_contracts::worker::CommandError::new(
            code,
            atrium_contracts::domain::ProtocolFailureClass::Task,
            false,
            "Old assertion failed.",
        ));
    }

    // First delivery: lease is still valid, so the server stores the cancelled result and
    // records both phases' actual usage once.
    let response = client
        .submit_result(claimed.envelope.command_id, &request)
        .await
        .expect("first cancelled result accepted");
    assert_eq!(response.status, CommandResultStatus::Cancelled);
    assert_eq!(
        ledger_rows(pool, project).await,
        vec![
            ("reviewer_usage".to_owned(), 30, 30, 10, true, true),
            ("run_usage".to_owned(), 60, 100, 20, true, true),
        ]
    );
    assert_eq!(count_budget_events(pool, project).await, (2, 2));

    // Repeated identical delivery over HTTP replays idempotently; no double count.
    let replay = client
        .submit_result(claimed.envelope.command_id, &request)
        .await
        .expect("duplicate cancelled result replay");
    assert_eq!(replay.status, CommandResultStatus::Cancelled);
    assert_eq!(ledger_rows(pool, project).await.len(), 2);
    assert_eq!(count_budget_events(pool, project).await, (2, 2));

    let status: String = sqlx::query_scalar("SELECT status FROM worker_commands WHERE id = $1")
        .bind(claimed.envelope.command_id.as_uuid())
        .fetch_one(pool)
        .await
        .expect("command status");
    assert_eq!(status, "cancelled");
    let run_id = claimed.envelope.run_id.expect("run id").as_uuid();
    let state: serde_json::Value = sqlx::query_scalar(
        "SELECT jsonb_build_array(r.status,t.status,t.attempts_used,t.infra_attempts,
            (SELECT count(*) FROM review_decisions WHERE run_id=r.id),
            (SELECT count(*) FROM events WHERE run_id=r.id AND payload->>'event_type'='run.infrastructure_failure'),
            (SELECT count(*) FROM worker_commands WHERE task_id=t.id AND status='queued'))
         FROM runs r JOIN tasks t ON t.id=r.task_id WHERE r.id=$1"
    ).bind(run_id).fetch_one(pool).await.unwrap();
    assert_eq!(
        state,
        json!(["cancelled", "ready", 0, 1, 0, 1, 1]),
        "{stale_error:?}"
    );
    let reservation: (String, String) = sqlx::query_as(
        "SELECT status, COALESCE(released_reason, '') FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND run_id = $3",
    )
    .bind(project)
    .bind(claimed.task_id)
    .bind(run_id)
    .fetch_one(pool)
    .await
    .expect("run reservation");
    assert_eq!(reservation.0, "consumed");
    // Infrastructure cancellation requeued the task with a fresh reserved command before commit.
    let replacement: (String, Option<Uuid>) = sqlx::query_as(
        "SELECT status, run_id FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND status = 'active' \
         ORDER BY created_at DESC LIMIT 1",
    )
    .bind(project)
    .bind(claimed.task_id)
    .fetch_one(pool)
    .await
    .expect("replacement reservation");
    assert_eq!(replacement.0, "active");
    assert_eq!(replacement.1, None);
    drop(server);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn late_cancelled_usage_delivery_and_replay_are_exactly_once_over_http() {
    let db = support::db::TestDatabase::create_migrated()
        .await
        .expect("PostgreSQL");
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, _task) = seed_project_task_for_worker(pool, "s02-e2e-cancel-late").await;
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let server = LiveServer::spawn(app.router.clone()).await;
    let fixture = WorkerFixture::new(project, &token);
    let config = fixture.config(&server.url);
    let claimed =
        claim_and_execute_cancelled(pool, &config, owner, &token, CancelAt::ReviewerStop).await;
    let client = WorkerClient::new(&config).expect("worker client");
    let request = result_request(&claimed);

    // Server-side cancellation releases the active reservation before late accounting.
    claimed
        .queue
        .cancel_task(&CancelTaskRequest {
            task_id: claimed.task_id,
            expected_revision: None,
            reason: Some("e2e cancellation before late usage delivery".to_owned()),
            actor: QueueActor::User(claimed.owner),
            now: OffsetDateTime::now_utc(),
        })
        .await
        .expect("cancel task");
    assert!(ledger_rows(pool, project).await.is_empty());

    // Late delivery is rejected as lease_lost but settles actual usage once.
    let error = client
        .submit_result(claimed.envelope.command_id, &request)
        .await
        .expect_err("late result loses the lease");
    assert!(matches!(error, ClientError::LeaseLost { .. }), "{error:?}");
    assert_eq!(
        ledger_rows(pool, project).await,
        vec![
            ("reviewer_usage".to_owned(), 30, 30, 10, true, true),
            ("run_usage".to_owned(), 60, 100, 20, true, true),
        ]
    );
    assert_eq!(count_budget_events(pool, project).await, (2, 2));

    // Repeated late delivery over HTTP is idempotent: still lease_lost, still exactly two rows,
    // events and audits.
    let repeat = client
        .submit_result(claimed.envelope.command_id, &request)
        .await
        .expect_err("duplicate late result loses the lease");
    assert!(
        matches!(repeat, ClientError::LeaseLost { .. }),
        "{repeat:?}"
    );
    assert_eq!(ledger_rows(pool, project).await.len(), 2);
    assert_eq!(count_budget_events(pool, project).await, (2, 2));

    let reservation: (String, String) = sqlx::query_as(
        "SELECT status, COALESCE(released_reason, '') FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(project)
    .bind(claimed.task_id)
    .fetch_one(pool)
    .await
    .expect("reservation");
    assert_eq!(reservation.0, "released");
    assert_eq!(reservation.1, "cancelled");
    let unpublished: bool = sqlx::query_scalar(
        "SELECT c.result IS NULL AND c.status='cancelled' AND r.status='cancelled'
             AND r.tokens_in IS NULL AND r.tokens_out IS NULL AND r.cost_usd IS NULL
         FROM worker_commands c JOIN runs r ON r.id=c.run_id WHERE c.id=$1",
    )
    .bind(claimed.envelope.command_id.as_uuid())
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(unpublished, "late usage cannot publish any task result");
    assert_usage_projection(
        &TestApp::new(&db),
        "cancel-late",
        project,
        claimed.task_id,
        claimed.envelope.run_id.unwrap().as_uuid(),
        json!({"input_tokens":130, "output_tokens":30, "cost_micros":90}),
        json!({"input_tokens":"known", "output_tokens":"known", "cost_micros":"known"}),
    )
    .await;
    drop(server);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn late_expired_usage_keeps_zero_subtotals_and_unknowns_separate() {
    for (point, expected_rows, amounts, completeness) in [
        (
            CancelAt::AgentPromptWithoutStats,
            vec![("run_usage".to_owned(), 0, 0, 0, false, false)],
            [0, 0, 0],
            ["unknown", "unknown", "unknown"],
        ),
        (
            CancelAt::ReviewerStopPartial,
            vec![
                ("reviewer_usage".to_owned(), 0, 0, 0, true, false),
                ("run_usage".to_owned(), 0, 100, 0, false, false),
            ],
            [100, 0, 0],
            ["partial", "unknown", "partial"],
        ),
        (
            CancelAt::ReviewerStopZero,
            vec![
                ("reviewer_usage".to_owned(), 0, 0, 0, true, true),
                ("run_usage".to_owned(), 0, 0, 0, true, true),
            ],
            [0, 0, 0],
            ["known", "known", "known"],
        ),
    ] {
        let db = support::db::TestDatabase::create_migrated()
            .await
            .expect("PostgreSQL");
        let app = TestApp::new(&db);
        let pool = db.pool();
        let (owner, project, task) = seed_project_task_for_worker(pool, "late-expired").await;
        let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
        let server = LiveServer::spawn(app.router.clone()).await;
        let fixture = WorkerFixture::new(project, &token);
        let config = fixture.config(&server.url);
        let claimed = claim_and_execute_cancelled(pool, &config, owner, &token, point).await;
        let id = claimed.envelope.command_id;
        let recovered = claimed
            .queue
            .recover_expired(OffsetDateTime::now_utc() + time::Duration::minutes(3))
            .await
            .unwrap();
        assert_eq!(recovered.recovered_commands.len(), 1);
        let client = WorkerClient::new(&config).unwrap();
        let request = result_request(&claimed);
        for _ in 0..2 {
            let error = client
                .submit_result(id, &request)
                .await
                .expect_err("recovered command");
            assert!(matches!(error, ClientError::LeaseLost { .. }), "{error:?}");
            assert_eq!(ledger_rows(pool, project).await, expected_rows);
            let count = i64::try_from(expected_rows.len()).unwrap();
            assert_eq!(count_budget_events(pool, project).await, (count, count));
        }
        let run: Uuid = sqlx::query_scalar(
            "SELECT r.id FROM runs r JOIN worker_commands c ON c.run_id=r.id
             WHERE c.id=$1 AND c.status='failed' AND c.result->>'failure_reason'='lease_expired'
               AND NOT (c.result ? 'result') AND r.failure_reason='lease_expired'
               AND r.tokens_in IS NULL AND r.tokens_out IS NULL AND r.cost_usd IS NULL",
        )
        .bind(id.as_uuid())
        .fetch_one(pool)
        .await
        .unwrap();
        // An independent charge for the same attempt is outside the task receipt.
        sqlx::query(
            "INSERT INTO spend_ledger (id, project_id, task_id, run_id, attempt, source,
              idempotency_key, bucket_date, cost_micros, tokens_in, tokens_out, occurred_at)
             SELECT gen_random_uuid(), $1, task_id, id, attempt_number, 'other_phase',
                    'separate-charge', current_date, 999, 999, 999, now() FROM runs WHERE id=$2",
        )
        .bind(project)
        .bind(run)
        .execute(pool)
        .await
        .unwrap();
        assert_usage_projection(
            &app, "late-expired", project, task, run,
            json!({"input_tokens":amounts[0], "output_tokens":amounts[1], "cost_micros":amounts[2]}),
            json!({"input_tokens":completeness[0], "output_tokens":completeness[1], "cost_micros":completeness[2]}),
        ).await;
        drop(server);
        db.cleanup().await.unwrap();
    }
}

/// Fake runtime wrapper that pauses the reviewer's `stop` (after reviewer stats were collected)
/// until the test releases it, so graceful shutdown can be triggered while both agent and
/// reviewer usage are already accumulated in the executor.
struct GateReviewerStopRuntime {
    inner: FakeRuntime,
    reviewer_stop: Arc<tokio::sync::Notify>,
    release_reviewer_stop: Arc<tokio::sync::Notify>,
    stop_calls: AtomicUsize,
}

impl GateReviewerStopRuntime {
    fn new(inner: FakeRuntime) -> Self {
        Self {
            inner,
            reviewer_stop: Arc::new(tokio::sync::Notify::new()),
            release_reviewer_stop: Arc::new(tokio::sync::Notify::new()),
            stop_calls: AtomicUsize::new(0),
        }
    }
}

impl OpenCodeRuntime for GateReviewerStopRuntime {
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
        Box::pin(async move {
            let call = self.stop_calls.fetch_add(1, Ordering::SeqCst) + 1;
            if call == 2 {
                self.reviewer_stop.notify_one();
                self.release_reviewer_stop.notified().await;
            }
            self.inner.stop().await
        })
    }
}

struct ObservedCommand {
    command_id: CommandId,
    cancellation: Cancellation,
}

struct ObservingHandler {
    inner: AtriumExecutor,
    observed: Arc<Mutex<Option<ObservedCommand>>>,
}

impl CommandHandler for ObservingHandler {
    fn handle(&self, context: CommandContext) -> HandlerFuture<'_> {
        if let Ok(mut slot) = self.observed.lock() {
            *slot = Some(ObservedCommand {
                command_id: context.command.command_id,
                cancellation: context.cancellation.clone(),
            });
        }
        self.inner.handle(context)
    }
}

#[tokio::test]
async fn graceful_shutdown_preserves_agent_and_reviewer_usage_once_without_stale_success() {
    let Some(db) = migrated_test_db_or_skip(
        "graceful_shutdown_preserves_agent_and_reviewer_usage_once_without_stale_success",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, task) = seed_project_task_for_worker(pool, "s02-e2e-shutdown").await;
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let server = LiveServer::spawn(app.router.clone()).await;
    let fixture = WorkerFixture::new(project, &token);
    let config = fixture.config_with_lease_ttl(&server.url, "8000");

    let agent_script = s02_agent_script("Implemented the change.")
        .with_usage(100, 20, 60)
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let reviewer_script = s02_reviewer_script(approve_json()).with_usage(30, 10, 30);
    let fake = Arc::new(GateReviewerStopRuntime::new(FakeRuntime::with_scripts(
        vec![agent_script, reviewer_script],
    )));
    let reviewer_stop = Arc::clone(&fake.reviewer_stop);
    let release_reviewer_stop = Arc::clone(&fake.release_reviewer_stop);
    let executor = AtriumExecutor::with_runtime(fake);
    let observed = Arc::new(Mutex::new(None));
    let handler = Arc::new(ObservingHandler {
        inner: executor,
        observed: Arc::clone(&observed),
    });
    let runtime = WorkerRuntime::new(config, handler).expect("worker runtime");
    let shutdown = Cancellation::new();
    let shutdown_for_run = shutdown.clone();
    let runtime_task =
        tokio::spawn(async move { runtime.run_with_shutdown(shutdown_for_run).await });

    wait_for_worker_registration(pool, Duration::from_secs(10)).await;
    SupervisorService::new(pool.clone())
        .tick(OffsetDateTime::now_utc())
        .await
        .expect("supervisor tick");

    // Wait until both agent and reviewer sessions reported usage and the executor is about to
    // finish the reviewer phase; nothing has been persisted to the spend ledger yet.
    tokio::time::timeout(Duration::from_secs(30), reviewer_stop.notified())
        .await
        .expect("reviewer phase reached stop gate");
    assert!(ledger_rows(pool, project).await.is_empty());

    // Graceful shutdown while the reviewer stop is paused.
    shutdown.cancel(CommandCancelReason::Shutdown);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let cancelled = observed.lock().is_ok_and(|slot| {
            slot.as_ref()
                .is_some_and(|command| command.cancellation.is_cancelled())
        });
        if cancelled {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "runtime did not propagate Shutdown cancellation to the active command"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    release_reviewer_stop.notify_one();

    wait_for_ledger_rows(pool, project, 2, Duration::from_secs(20)).await;
    let outcome = tokio::time::timeout(Duration::from_secs(10), runtime_task)
        .await
        .expect("join worker runtime")
        .expect("worker task");
    assert!(outcome.is_ok(), "worker runtime error: {outcome:?}");

    // Both accumulated phases are recorded exactly once with known cost.
    assert_eq!(
        ledger_rows(pool, project).await,
        vec![
            ("reviewer_usage".to_owned(), 30, 30, 10, true, true),
            ("run_usage".to_owned(), 60, 100, 20, true, true),
        ]
    );
    assert_eq!(count_budget_events(pool, project).await, (2, 2));

    let command_id = observed
        .lock()
        .expect("observed")
        .as_ref()
        .expect("observed command")
        .command_id
        .as_uuid();
    let command_row =
        sqlx::query("SELECT status, result, run_id FROM worker_commands WHERE id = $1")
            .bind(command_id)
            .fetch_one(pool)
            .await
            .expect("original command");
    let command_status: String = command_row.get("status");
    let stored_result: serde_json::Value = command_row.get("result");
    let run_id: Option<Uuid> = command_row.get("run_id");
    let run_id = run_id.expect("run id");
    assert_eq!(
        command_status, "cancelled",
        "stale success must never be accepted"
    );
    assert_eq!(stored_result["status"], "cancelled");
    assert_eq!(
        stored_result["error"]["code"], "cancelled",
        "graceful shutdown result is a typed cancellation, not success"
    );
    assert!(
        stored_result["error"]["message"]
            .as_str()
            .is_some_and(|message| message.contains("worker shutdown")),
        "unexpected cancellation error: {stored_result}"
    );
    assert_eq!(stored_result["usage"]["input_tokens"], 130);
    assert_eq!(stored_result["usage"]["output_tokens"], 30);
    assert_eq!(stored_result["usage"]["cost_micros"], 90);
    assert_eq!(
        stored_result["result"]["agent"]["stats"]["ai_usage"]["agent"]["cost_micros"],
        60
    );
    assert_eq!(
        stored_result["result"]["agent"]["stats"]["ai_usage"]["reviewer"]["cost_micros"],
        30
    );

    // Shutdown is infrastructure-shaped: no task attempt consumed, no stale success run, task
    // requeued with a fresh active reservation while the original run reservation is consumed.
    let task_row = sqlx::query(
        "SELECT status, attempts_used, infra_attempts, needs_attention_reason \
         FROM tasks WHERE id = $1",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("task row");
    assert_eq!(task_row.get::<String, _>("status"), "ready");
    assert_eq!(task_row.get::<i32, _>("attempts_used"), 0);
    assert_eq!(task_row.get::<i32, _>("infra_attempts"), 1);
    assert_eq!(
        task_row.get::<Option<String>, _>("needs_attention_reason"),
        None
    );
    let run_status: String = sqlx::query_scalar("SELECT status FROM runs WHERE id = $1")
        .bind(run_id)
        .fetch_one(pool)
        .await
        .expect("run status");
    assert_eq!(run_status, "cancelled");
    let review_decisions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE task_id = $1")
            .bind(task)
            .fetch_one(pool)
            .await
            .expect("review decisions");
    assert_eq!(review_decisions, 0);

    let original_reservation: (String, String) = sqlx::query_as(
        "SELECT status, COALESCE(released_reason, '') FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND run_id = $3",
    )
    .bind(project)
    .bind(task)
    .bind(run_id)
    .fetch_one(pool)
    .await
    .expect("original reservation");
    assert_eq!(original_reservation.0, "consumed");
    assert_eq!(original_reservation.1, "completed");
    let replacement: (String, Option<Uuid>) = sqlx::query_as(
        "SELECT status, run_id FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND status = 'active' \
         ORDER BY created_at DESC LIMIT 1",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("replacement reservation");
    assert_eq!(replacement.0, "active");
    assert_eq!(replacement.1, None);
    let queued: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND status = 'queued' \
         AND kind = 'run_task'",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("queued replacement");
    assert_eq!(queued, 1);
}

#[derive(Clone)]
struct ResultSubmissionFault {
    attempts: Arc<AtomicUsize>,
    rate_limited: bool,
    first_received: Arc<std::sync::OnceLock<std::time::Instant>>,
    first_attempt: Arc<tokio::sync::Notify>,
    forwarded_bodies: Arc<Mutex<Vec<Vec<u8>>>>,
}

async fn fail_first_result_before_persistence(
    axum::extract::State(fault): axum::extract::State<ResultSubmissionFault>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    use axum::response::IntoResponse as _;

    if request.method() != axum::http::Method::POST || !request.uri().path().ends_with("/result") {
        return next.run(request).await;
    }
    let (parts, body) = request.into_parts();
    let bytes = axum::body::to_bytes(body, 8 * 1024 * 1024)
        .await
        .expect("read result body");
    let attempt = fault.attempts.fetch_add(1, Ordering::SeqCst);
    if attempt == 0 {
        fault.first_received.set(std::time::Instant::now()).unwrap();
        fault.first_attempt.notify_one();
        let (status, code, backoff) = if fault.rate_limited {
            (
                axum::http::StatusCode::TOO_MANY_REQUESTS,
                "rate_limited",
                10_000,
            )
        } else {
            (
                axum::http::StatusCode::SERVICE_UNAVAILABLE,
                "dependency_unavailable",
                30_000,
            )
        };
        return (
            status,
            [(axum::http::header::CONTENT_TYPE, "application/json")],
            json!({
                "error": {
                    "code": code,
                    "message": "Injected result failure before persistence.",
                    "request_id": "req-at-s02-injected-result-failure",
                    "retryable": true,
                    "details": { "retry_after_ms": backoff }
                }
            })
            .to_string(),
        )
            .into_response();
    }
    if fault.rate_limited {
        assert!(
            fault.first_received.get().unwrap().elapsed() >= Duration::from_secs(10),
            "a 429 applies to cancellation delivery too"
        );
    }
    if let Ok(mut bodies) = fault.forwarded_bodies.lock() {
        bodies.push(bytes.to_vec());
    }
    let request = axum::extract::Request::from_parts(parts, axum::body::Body::from(bytes));
    next.run(request).await
}

#[tokio::test]
async fn first_result_submission_failure_then_shutdown_during_backoff_delivers_cancelled_usage_once_over_http()
 {
    Box::pin(result_retry_during_shutdown(false)).await;
}

#[tokio::test]
async fn shutdown_during_rate_limit_waits_for_retry_after_and_preserves_cancelled_usage_once_over_http()
 {
    Box::pin(result_retry_during_shutdown(true)).await;
}

async fn result_retry_during_shutdown(rate_limited: bool) {
    let Some(db) = migrated_test_db_or_skip(
        "first_result_submission_failure_then_shutdown_during_backoff_delivers_cancelled_usage_once_over_http",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, task) =
        seed_project_task_for_worker(pool, "s02-e2e-result-retry-backoff").await;
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let fault = ResultSubmissionFault {
        attempts: Arc::new(AtomicUsize::new(0)),
        rate_limited,
        first_received: Arc::default(),
        first_attempt: Arc::new(tokio::sync::Notify::new()),
        forwarded_bodies: Arc::new(Mutex::new(Vec::new())),
    };
    let router = app
        .router
        .clone()
        .layer(axum::middleware::from_fn_with_state(
            fault.clone(),
            fail_first_result_before_persistence,
        ));
    let server = LiveServer::spawn(router).await;
    let fixture = WorkerFixture::new(project, &token);
    let config = fixture.config_with_lease_ttl(&server.url, "8000");

    let agent_script = s02_agent_script("Implemented the change.")
        .with_usage(100, 20, 60)
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let reviewer_script = s02_reviewer_script(approve_json()).with_usage(30, 10, 30);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let executor = AtriumExecutor::with_runtime(fake);
    let observed = Arc::new(Mutex::new(None));
    let handler = Arc::new(ObservingHandler {
        inner: executor,
        observed: Arc::clone(&observed),
    });
    let runtime = WorkerRuntime::new(config, handler).expect("worker runtime");
    let shutdown = Cancellation::new();
    let shutdown_for_run = shutdown.clone();
    let runtime_task =
        tokio::spawn(async move { runtime.run_with_shutdown(shutdown_for_run).await });

    wait_for_worker_registration(pool, Duration::from_secs(10)).await;
    SupervisorService::new(pool.clone())
        .tick(OffsetDateTime::now_utc())
        .await
        .expect("supervisor tick");

    // Wait deterministically until the worker's first success-bearing result submission reaches
    // the HTTP result route and is rejected before persistence.
    tokio::time::timeout(Duration::from_secs(30), fault.first_attempt.notified())
        .await
        .expect("worker did not attempt result submission");

    let before = sqlx::query(
        "SELECT status, result FROM worker_commands \
         WHERE task_id = $1 AND kind = 'run_task' ORDER BY created_at DESC LIMIT 1",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("command row before cancellation");
    let status_before: String = before.get("status");
    let result_before: Option<serde_json::Value> = before.get("result");
    assert!(
        status_before == "claimed" || status_before == "running",
        "first failed submission must not persist a terminal command state: {status_before}"
    );
    assert!(
        result_before.is_none(),
        "first failed submission must not persist a command result"
    );
    assert!(ledger_rows(pool, project).await.is_empty());
    assert_eq!(count_budget_events(pool, project).await, (0, 0));
    assert_eq!(
        fault.attempts.load(Ordering::SeqCst),
        1,
        "exactly one pre-persistence result submission must have been attempted"
    );

    // Cancel (graceful shutdown) while the worker is sleeping in retry backoff. The retry loop must
    // not drop the observed usage or deliver the original stale success; it must downgrade to one
    // typed cancelled usage result. A server rate limit still applies to that result.
    shutdown.cancel(CommandCancelReason::Shutdown);
    let timeout = Duration::from_secs(if rate_limited { 16 } else { 10 });
    let outcome = tokio::time::timeout(timeout, runtime_task)
        .await
        .expect("cancellation during retry backoff must interrupt the retry wait promptly")
        .expect("worker task");
    assert!(outcome.is_ok(), "worker runtime error: {outcome:?}");

    assert_eq!(
        fault.attempts.load(Ordering::SeqCst),
        2,
        "failed first submission plus exactly one cancelled usage delivery"
    );
    let captured = fault
        .forwarded_bodies
        .lock()
        .expect("captured result bodies")
        .clone();
    assert_eq!(captured.len(), 1, "one result submission was forwarded");
    let cancelled_request: CommandResultRequest =
        serde_json::from_slice(&captured[0]).expect("cancelled result request");
    assert_eq!(
        cancelled_request.status,
        CommandResultStatus::Cancelled,
        "stale success must never be delivered when cancellation happened during retry backoff"
    );
    assert_eq!(
        cancelled_request
            .error
            .as_ref()
            .map(|error| error.code.as_str()),
        Some("cancelled")
    );
    assert_eq!(
        cancelled_request.usage.as_ref().map(|usage| (
            usage.input_tokens,
            usage.output_tokens,
            usage.cost_micros
        )),
        Some((130, 30, 90)),
        "all observed agent and reviewer usage must be preserved"
    );
    let cancelled_value =
        serde_json::to_value(cancelled_request.result.as_ref().expect("result payload"))
            .expect("result json");
    assert_eq!(
        cancelled_value["agent"]["stats"]["ai_usage"]["agent"]["cost_micros"],
        60
    );
    assert_eq!(
        cancelled_value["agent"]["stats"]["ai_usage"]["reviewer"]["cost_micros"],
        30
    );

    let expected_ledger = vec![
        ("reviewer_usage".to_owned(), 30, 30, 10, true, true),
        ("run_usage".to_owned(), 60, 100, 20, true, true),
    ];
    assert_eq!(ledger_rows(pool, project).await, expected_ledger);
    assert_eq!(count_budget_events(pool, project).await, (2, 2));

    let command_id = observed
        .lock()
        .expect("observed")
        .as_ref()
        .expect("observed command")
        .command_id;
    let command_row =
        sqlx::query("SELECT status, result, run_id FROM worker_commands WHERE id = $1")
            .bind(command_id.as_uuid())
            .fetch_one(pool)
            .await
            .expect("command row");
    assert_eq!(command_row.get::<String, _>("status"), "cancelled");
    let stored_result: serde_json::Value = command_row.get("result");
    assert_eq!(stored_result["status"], "cancelled");
    assert_eq!(stored_result["error"]["code"], "cancelled");
    assert_eq!(stored_result["usage"]["input_tokens"], 130);
    assert_eq!(stored_result["usage"]["output_tokens"], 30);
    assert_eq!(stored_result["usage"]["cost_micros"], 90);
    let run_id: Uuid = command_row
        .get::<Option<Uuid>, _>("run_id")
        .expect("run id");
    let run_status: String = sqlx::query_scalar("SELECT status FROM runs WHERE id = $1")
        .bind(run_id)
        .fetch_one(pool)
        .await
        .expect("run status");
    assert_eq!(run_status, "cancelled");
    let review_decisions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE task_id = $1")
            .bind(task)
            .fetch_one(pool)
            .await
            .expect("review decisions");
    assert_eq!(review_decisions, 0);

    // Replay the captured cancelled submission twice over HTTP. It must stay idempotent with the
    // same cancelled outcome, preserve the exact ledger/events/audits once, and never turn into a
    // stale success.
    let client = WorkerClient::new(&fixture.config(&server.url)).expect("worker client");
    for replay_index in 0..2 {
        let replay = client
            .submit_result(command_id, &cancelled_request)
            .await
            .unwrap_or_else(|error| panic!("cancelled replay {replay_index} failed: {error:?}"));
        assert_eq!(replay.status, CommandResultStatus::Cancelled);
    }
    assert_eq!(
        fault.attempts.load(Ordering::SeqCst),
        4,
        "two idempotent replays reached the server"
    );
    assert_eq!(ledger_rows(pool, project).await, expected_ledger);
    assert_eq!(count_budget_events(pool, project).await, (2, 2));
    let replay_command = sqlx::query("SELECT status, result FROM worker_commands WHERE id = $1")
        .bind(command_id.as_uuid())
        .fetch_one(pool)
        .await
        .expect("replayed command");
    assert_eq!(replay_command.get::<String, _>("status"), "cancelled");
    let replay_result: serde_json::Value = replay_command.get("result");
    assert_eq!(replay_result["status"], "cancelled");
    assert_eq!(replay_result["error"]["code"], "cancelled");
    let reservations: Vec<(String, String)> = sqlx::query_as(
        "SELECT status, COALESCE(released_reason, '') FROM budget_reservations \
         WHERE project_id = $1 ORDER BY created_at ASC",
    )
    .bind(project)
    .fetch_all(pool)
    .await
    .expect("reservations");
    assert!(
        reservations
            .iter()
            .any(|(status, reason)| status == "consumed" && reason == "completed"),
        "original reservation must be consumed once: {reservations:?}"
    );
    let replacement: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM budget_reservations \
         WHERE project_id = $1 AND status = 'active' AND run_id IS NULL",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("replacement reservation");
    assert_eq!(replacement, 1);
    let queued_replacements: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND status = 'queued' \
         AND kind = 'run_task'",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("queued replacement");
    assert_eq!(queued_replacements, 1);
}

struct CancelAfterFailedHandler {
    inner: Arc<dyn CommandHandler>,
    observed_status: Arc<Mutex<Option<CommandResultStatus>>>,
}

impl CommandHandler for CancelAfterFailedHandler {
    fn handle(&self, context: CommandContext) -> HandlerFuture<'_> {
        Box::pin(async move {
            let cancellation = context.cancellation.clone();
            let execution = self.inner.handle(context).await;
            if let Ok(mut observed) = self.observed_status.lock() {
                *observed = Some(execution.status);
            }
            cancellation.cancel(CommandCancelReason::ServerRequested);
            execution
        })
    }
}

fn failed_design_generation_script() -> FakeScript {
    FakeScript::failed(
        "provider_failed",
        "Provider failed after partial billed output.",
    )
    .with_partial_usage(None, None, None)
    .with_partial_step_usage_event("step-1", Some(200), Some(40), Some(425))
    .with_partial_step_usage_event("step-2", Some(120), None, None)
}

fn design_failure_handler(runtime: Arc<dyn OpenCodeRuntime>) -> DesignGenerationHandler {
    let inner_runtime: Arc<dyn OpenCodeRuntime> = Arc::new(FakeRuntime::with_scripts(Vec::new()));
    let inner: Arc<dyn CommandHandler> = Arc::new(AtriumExecutor::with_runtime(inner_runtime));
    DesignGenerationHandler::with_runtime(
        inner,
        runtime,
        Arc::new(UnconfiguredRenderArtifactUploader),
    )
}

async fn seed_design_generation_for_worker(
    pool: &PgPool,
    app: &TestApp,
    slug: &str,
) -> (Uuid, Uuid, Uuid) {
    let owner = seed_account(pool, &format!("{slug}@at-s02-e2e.test"), "member").await;
    let project = seed_project(pool, slug, owner).await;
    add_membership(pool, project, owner, "manager", owner).await;
    sqlx::query("UPDATE projects SET settings = $1::jsonb WHERE id = $2")
        .bind(
            json!({
                "ai_budget": {
                    "agent_input_tokens": 40,
                    "agent_output_tokens": 20,
                    "reviewer_input_tokens": 20,
                    "reviewer_output_tokens": 10,
                    "pricing": {
                        "input_micros_per_million_tokens": 1_000_000,
                        "output_micros_per_million_tokens": 1_000_000
                    }
                }
            })
            .to_string(),
        )
        .bind(project)
        .execute(pool)
        .await
        .expect("configure design project");
    BudgetLimitService::new(pool.clone())
        .replace_limits(
            project,
            &ReplaceBudgetLimitsInput {
                project_limit: BudgetLimit::new(Some(10_000), None),
                daily_limit: BudgetLimit::new(Some(10_000), None),
                task_limits: Vec::new(),
                expected_revision: None,
                if_match: None,
            },
            OffsetDateTime::now_utc(),
            None,
            &BudgetActor::system(),
        )
        .await
        .expect("design budget limits");
    let session = login(app, &format!("{slug}@at-s02-e2e.test")).await;
    let response = send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/design/studies"),
        session.mutation_headers(),
        Some(&json!({
            "title": format!("Budgeted design generation {slug}"),
            "brief": "Create a concise checkout redesign with a clear primary action."
        })),
    )
    .await;
    assert_eq!(
        response.status,
        axum::http::StatusCode::OK,
        "create design study failed: {}",
        response.text
    );
    let study = Uuid::parse_str(response.body["id"].as_str().expect("study id"))
        .expect("design study uuid");
    let job: Uuid = sqlx::query_scalar("SELECT id FROM design_generation_jobs WHERE study_id = $1")
        .bind(study)
        .fetch_one(pool)
        .await
        .expect("design generation job id");
    (owner, project, job)
}

async fn assert_design_cancelled_usage_state(
    pool: &PgPool,
    project: Uuid,
    job: Uuid,
    command: Uuid,
) {
    let ledger: Vec<(String, i64, i64, i64, bool, bool)> = sqlx::query_as(
        "SELECT source, cost_micros, tokens_in, tokens_out, cost_known, tokens_known \
         FROM spend_ledger WHERE project_id = $1 ORDER BY source",
    )
    .bind(project)
    .fetch_all(pool)
    .await
    .expect("design ledger rows");
    assert_eq!(
        ledger,
        vec![(
            "design_generation_usage".to_owned(),
            425,
            320,
            40,
            false,
            false
        )],
        "reported partial cost/token subtotals must survive as incomplete, not become complete or zero"
    );
    assert_eq!(count_budget_events(pool, project).await, (1, 1));

    let reservation: (String, Option<String>) = sqlx::query_as(
        "SELECT status, released_reason FROM budget_reservations \
         WHERE design_generation_job_id = $1",
    )
    .bind(job)
    .fetch_one(pool)
    .await
    .expect("design reservation");
    assert_eq!(
        reservation,
        ("consumed".to_owned(), Some("completed".to_owned()))
    );

    let command_row = sqlx::query("SELECT status, result FROM worker_commands WHERE id = $1")
        .bind(command)
        .fetch_one(pool)
        .await
        .expect("worker command row");
    assert_eq!(command_row.get::<String, _>("status"), "cancelled");
    let stored_result: serde_json::Value = command_row
        .get::<Option<serde_json::Value>, _>("result")
        .expect("stored design result");
    assert_eq!(stored_result["status"], "cancelled");
    assert_eq!(stored_result["error"]["code"], "cancelled");
    let details = &stored_result["error"]["details"]["ai_usage"]["design_generation"];
    assert_eq!(details["input_tokens"], 320);
    assert_eq!(details["output_tokens"], 40);
    assert_eq!(details["cost_micros"], 425);
    assert_eq!(details["cost_known"], false);
    assert_eq!(details["tokens_known"], false);
    assert_eq!(stored_result["usage"]["input_tokens"], 320);
    assert_eq!(stored_result["usage"]["output_tokens"], 40);
    assert_eq!(stored_result["usage"]["cost_micros"], 425);

    let job_row: (String, String, String) = sqlx::query_as(
        "SELECT state, failure_class, failure_code FROM design_generation_jobs WHERE id = $1",
    )
    .bind(job)
    .fetch_one(pool)
    .await
    .expect("design generation job row");
    assert_eq!(
        job_row,
        (
            "cancelled".to_owned(),
            "infrastructure".to_owned(),
            "cancelled".to_owned()
        )
    );
}

async fn replay_design_cancelled_usage_twice(
    pool: &PgPool,
    project: Uuid,
    job: Uuid,
    command: Uuid,
    config: &WorkerConfig,
    request: &CommandResultRequest,
) {
    let client = WorkerClient::new(config).expect("worker client");
    for replay_index in 0..2 {
        let replay = client
            .submit_result(CommandId::from_uuid(command), request)
            .await
            .unwrap_or_else(|error| {
                panic!("cancelled design replay {replay_index} failed: {error:?}")
            });
        assert_eq!(replay.status, CommandResultStatus::Cancelled);
        assert_design_cancelled_usage_state(pool, project, job, command).await;
    }
}

#[tokio::test]
async fn failed_design_generation_cancelled_after_handler_return_preserves_partial_usage_once() {
    let Some(db) = migrated_test_db_or_skip(
        "failed_design_generation_cancelled_after_handler_return_preserves_partial_usage_once",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, job) =
        seed_design_generation_for_worker(pool, &app, "s02-e2e-design-cancel-after-failure").await;
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let capture = ResultBodyCapture::default();
    let router = app
        .router
        .clone()
        .layer(axum::middleware::from_fn_with_state(
            capture.clone(),
            capture_result_bodies,
        ));
    let server = LiveServer::spawn(router).await;
    let fixture = WorkerFixture::new(project, &token);
    let config = fixture.config(&server.url);
    let design_runtime: Arc<dyn OpenCodeRuntime> = Arc::new(FakeRuntime::with_scripts(vec![
        failed_design_generation_script(),
    ]));
    let observed_status = Arc::new(Mutex::new(None));
    let handler = Arc::new(CancelAfterFailedHandler {
        inner: Arc::new(design_failure_handler(design_runtime)),
        observed_status: Arc::clone(&observed_status),
    });
    let runtime = WorkerRuntime::new(config.clone(), handler)
        .expect("worker runtime")
        .with_command_kinds(vec![
            CommandKind::RunTask,
            CommandKind::MergeRun,
            CommandKind::DesignGenerate,
        ]);
    let shutdown = Cancellation::new();
    let shutdown_for_run = shutdown.clone();
    let runtime_task =
        tokio::spawn(async move { runtime.run_with_shutdown(shutdown_for_run).await });

    wait_for_worker_registration(pool, Duration::from_secs(10)).await;
    SupervisorService::new(pool.clone())
        .tick(OffsetDateTime::now_utc())
        .await
        .expect("supervisor tick");

    let (path, body) = wait_for_captured_result(&capture, Duration::from_secs(30)).await;
    wait_for_ledger_rows(pool, project, 1, Duration::from_secs(30)).await;
    assert_eq!(
        *observed_status.lock().expect("observed status"),
        Some(CommandResultStatus::Failed),
        "handler must have returned its failed design result before cancellation"
    );
    let captured: CommandResultRequest =
        serde_json::from_slice(&body).expect("captured cancelled design result");
    assert_eq!(captured.status, CommandResultStatus::Cancelled);
    assert_eq!(
        captured.error.as_ref().map(|error| error.code.as_str()),
        Some("cancelled")
    );
    let details =
        &captured.error.as_ref().expect("cancelled error").details["ai_usage"]["design_generation"];
    assert_eq!(details["input_tokens"], 320);
    assert_eq!(details["output_tokens"], 40);
    assert_eq!(details["cost_micros"], 425);
    assert_eq!(details["cost_known"], false);
    assert_eq!(details["tokens_known"], false);
    assert_eq!(
        captured.usage.as_ref().map(|usage| (
            usage.input_tokens,
            usage.output_tokens,
            usage.cost_micros
        )),
        Some((320, 40, 425))
    );

    let command_uuid: Uuid = sqlx::query_scalar(
        "SELECT id FROM worker_commands WHERE project_id = $1 AND kind = 'design.generate' \
         ORDER BY created_at DESC LIMIT 1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("design command id");
    assert_eq!(
        path,
        format!("/api/v1/worker/commands/{command_uuid}/result")
    );
    assert_design_cancelled_usage_state(pool, project, job, command_uuid).await;
    replay_design_cancelled_usage_twice(pool, project, job, command_uuid, &config, &captured).await;

    shutdown.cancel(CommandCancelReason::Shutdown);
    let outcome = tokio::time::timeout(Duration::from_secs(10), runtime_task)
        .await
        .expect("join worker runtime")
        .expect("worker task");
    assert!(outcome.is_ok(), "worker runtime error: {outcome:?}");
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn failed_design_generation_cancelled_during_result_retry_backoff_preserves_partial_usage_once()
 {
    let Some(db) = migrated_test_db_or_skip(
        "failed_design_generation_cancelled_during_result_retry_backoff_preserves_partial_usage_once",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, job) =
        seed_design_generation_for_worker(pool, &app, "s02-e2e-design-cancel-retry-backoff").await;
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let fault = ResultSubmissionFault {
        attempts: Arc::new(AtomicUsize::new(0)),
        rate_limited: false,
        first_received: Arc::default(),
        first_attempt: Arc::new(tokio::sync::Notify::new()),
        forwarded_bodies: Arc::new(Mutex::new(Vec::new())),
    };
    let router = app
        .router
        .clone()
        .layer(axum::middleware::from_fn_with_state(
            fault.clone(),
            fail_first_result_before_persistence,
        ));
    let server = LiveServer::spawn(router).await;
    let fixture = WorkerFixture::new(project, &token);
    let config = fixture.config_with_lease_ttl(&server.url, "8000");
    let design_runtime: Arc<dyn OpenCodeRuntime> = Arc::new(FakeRuntime::with_scripts(vec![
        failed_design_generation_script(),
    ]));
    let handler = Arc::new(design_failure_handler(design_runtime));
    let runtime = WorkerRuntime::new(config.clone(), handler)
        .expect("worker runtime")
        .with_command_kinds(vec![
            CommandKind::RunTask,
            CommandKind::MergeRun,
            CommandKind::DesignGenerate,
        ]);
    let shutdown = Cancellation::new();
    let shutdown_for_run = shutdown.clone();
    let runtime_task =
        tokio::spawn(async move { runtime.run_with_shutdown(shutdown_for_run).await });

    wait_for_worker_registration(pool, Duration::from_secs(10)).await;
    SupervisorService::new(pool.clone())
        .tick(OffsetDateTime::now_utc())
        .await
        .expect("supervisor tick");

    tokio::time::timeout(Duration::from_secs(30), fault.first_attempt.notified())
        .await
        .expect("worker did not attempt failed design result submission");
    let command_before = sqlx::query(
        "SELECT id, status, result FROM worker_commands \
         WHERE project_id = $1 AND kind = 'design.generate' ORDER BY created_at DESC LIMIT 1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("design command before cancellation");
    let command_uuid: Uuid = command_before.get("id");
    let status_before: String = command_before.get("status");
    let result_before: Option<serde_json::Value> = command_before.get("result");
    assert!(
        status_before == "claimed" || status_before == "running",
        "failed first design result submission must not persist a terminal state: {status_before}"
    );
    assert!(result_before.is_none());
    assert!(ledger_rows(pool, project).await.is_empty());
    assert_eq!(count_budget_events(pool, project).await, (0, 0));
    assert_eq!(fault.attempts.load(Ordering::SeqCst), 1);

    shutdown.cancel(CommandCancelReason::Shutdown);
    let outcome = tokio::time::timeout(Duration::from_secs(10), runtime_task)
        .await
        .expect("cancellation during result retry backoff must interrupt promptly")
        .expect("worker task");
    assert!(outcome.is_ok(), "worker runtime error: {outcome:?}");

    assert_eq!(
        fault.attempts.load(Ordering::SeqCst),
        2,
        "failed first submission plus exactly one cancelled usage delivery"
    );
    let captured = fault
        .forwarded_bodies
        .lock()
        .expect("captured result bodies")
        .clone();
    assert_eq!(captured.len(), 1, "one cancelled result must be forwarded");
    let cancelled_request: CommandResultRequest =
        serde_json::from_slice(&captured[0]).expect("cancelled design request");
    assert_eq!(cancelled_request.status, CommandResultStatus::Cancelled);
    assert_eq!(
        cancelled_request
            .error
            .as_ref()
            .map(|error| error.code.as_str()),
        Some("cancelled")
    );
    let details = &cancelled_request
        .error
        .as_ref()
        .expect("cancelled error")
        .details["ai_usage"]["design_generation"];
    assert_eq!(details["input_tokens"], 320);
    assert_eq!(details["output_tokens"], 40);
    assert_eq!(details["cost_micros"], 425);
    assert_eq!(details["cost_known"], false);
    assert_eq!(details["tokens_known"], false);
    assert_eq!(
        cancelled_request.usage.as_ref().map(|usage| (
            usage.input_tokens,
            usage.output_tokens,
            usage.cost_micros
        )),
        Some((320, 40, 425))
    );

    assert_design_cancelled_usage_state(pool, project, job, command_uuid).await;
    replay_design_cancelled_usage_twice(
        pool,
        project,
        job,
        command_uuid,
        &config,
        &cancelled_request,
    )
    .await;
    assert_eq!(fault.attempts.load(Ordering::SeqCst), 4);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn mixed_partial_step_usage_persists_exact_ledger_flags_across_replay_over_http() {
    let Some(db) = migrated_test_db_or_skip(
        "mixed_partial_step_usage_persists_exact_ledger_flags_across_replay_over_http",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, task) =
        seed_project_task_for_worker(pool, "s02-e2e-mixed-partial-ledger").await;
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let server = LiveServer::spawn(app.router.clone()).await;
    let fixture = WorkerFixture::new(project, &token);
    let config = fixture.config(&server.url);
    let client = WorkerClient::new(&config).expect("worker client");
    let registration = client
        .register(&RegisterRequest {
            protocol_version: WORKER_PROTOCOL_VERSION,
            worker_id: None,
            worker_key: Some(format!("s02-e2e-mixed-{}", Uuid::now_v7())),
            name: "atrium-worker-s02-e2e-mixed".to_owned(),
            version: worker_version().to_owned(),
            build_commit: build_commit(),
            os: std::env::consts::OS.to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
            capabilities: WorkerCapabilities {
                hardware: None,
                labels: Vec::new(),
                disk: None,
                opencode_live: None,
                command_kinds: CommandKind::P2_KINDS.to_vec(),
                sandboxes: Vec::new(),
                toolchains: Vec::new(),
                renderers: Vec::new(),
                opencode: OpencodeCapability {
                    models: None,
                    version: "test".to_owned(),
                },
                git: None,
                shell: None,
            },
            capacity: WorkerCapacity {
                build_capacity_slots: None,
                recommended_slots: None,
                slots: 1,
                labels: vec!["worker".to_owned()],
            },
        })
        .await
        .expect("register worker");
    SupervisorService::new(pool.clone())
        .tick(OffsetDateTime::now_utc())
        .await
        .expect("supervisor tick");
    let claimed = client
        .claim(&ClaimRequest {
            worker_id: registration.worker_id,
            available_slots: 1,
            supported_kinds: CommandKind::P2_KINDS.to_vec(),
            wait_ms: 0,
        })
        .await
        .expect("claim request")
        .expect("claimed command");
    let envelope = claimed.command;

    // Agent emits two distinct steps with mixed partial counters and missing final stats:
    // step-1 has input+output but no cost, step-2 has input+cost but no output. Known subtotals
    // are retained (input=140 complete, output=20 and cost=30 partial) while completeness flags
    // stay incomplete (tokens_known=false, cost_known=false). Reviewer reports explicit known
    // zero cost/tokens. Repeated HTTP result delivery must persist the exact same ledger amounts
    // and known flags once only.
    let agent_script = s02_agent_script("Implemented the change.")
        .with_partial_usage(None, None, None)
        .with_partial_step_usage_event("agent-step-1", Some(100), Some(20), None)
        .with_partial_step_usage_event("agent-step-2", Some(40), None, Some(30))
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let reviewer_script = s02_reviewer_script(approve_json()).with_usage(30, 10, 0);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let executor = AtriumExecutor::with_runtime(fake.clone());
    let services =
        Arc::new(WorkerServices::build(Arc::new(config.clone())).expect("worker services"));
    let (events, _receiver) = EventSink::channel(
        RedactionConfig::default()
            .with_known_secret(envelope.lease_token.clone())
            .with_known_secret(token.clone()),
    );
    let context = CommandContext {
        command: Arc::new(envelope.clone()),
        worker_id: registration.worker_id,
        lease_expires_at: envelope.expires_at,
        events,
        cancellation: Cancellation::new(),
        services,
        phase_budget_gate: None,
    };
    let execution = executor.handle(context).await;
    assert_eq!(
        execution.status,
        CommandResultStatus::Succeeded,
        "unexpected worker result: {:?}",
        execution.error
    );
    let usage = execution.usage.expect("combined contract usage");
    assert_eq!(
        (usage.input_tokens, usage.output_tokens, usage.cost_micros),
        (170, 30, 30),
        "contract aggregate sums known agent subtotals (140/20/30) with the reviewer (30/10/0)"
    );
    let stored_result = execution.result.clone().expect("run result");
    let value = serde_json::to_value(&stored_result).expect("result json");
    let agent_phase = &value["agent"]["stats"]["ai_usage"]["agent"];
    assert_eq!(agent_phase["input_tokens"], 140);
    assert_eq!(agent_phase["output_tokens"], 20);
    assert_eq!(agent_phase["cost_micros"], 30);
    assert_eq!(agent_phase["cost_known"], false);
    assert_eq!(agent_phase["tokens_known"], false);
    let reviewer_phase = &value["agent"]["stats"]["ai_usage"]["reviewer"];
    assert_eq!(reviewer_phase["input_tokens"], 30);
    assert_eq!(reviewer_phase["output_tokens"], 10);
    assert_eq!(reviewer_phase["cost_micros"], 0);
    assert_eq!(reviewer_phase["cost_known"], true);
    assert_eq!(reviewer_phase["tokens_known"], true);
    assert_eq!(
        fake.recorded().prompts.len(),
        2,
        "only deterministic fake runtime sessions ran; no paid model calls"
    );

    let started = timestamp_now();
    let request = CommandResultRequest {
        worker_id: registration.worker_id,
        lease_id: envelope.lease_id,
        lease_token: envelope.lease_token.clone(),
        idempotency_key: envelope.idempotency_key.clone(),
        status: execution.status,
        started_at: started,
        finished_at: started,
        result: execution.result.clone(),
        usage: execution.usage,
        artifacts: execution.artifacts.clone(),
        error: execution.error.clone(),
    };
    let response = client
        .submit_result(envelope.command_id, &request)
        .await
        .expect("mixed partial usage result accepted");
    assert_eq!(response.status, CommandResultStatus::Succeeded);
    let expected_rows = vec![
        ("reviewer_usage".to_owned(), 0, 30, 10, true, true),
        ("run_usage".to_owned(), 30, 140, 20, false, false),
    ];
    assert_eq!(
        ledger_rows(pool, project).await,
        expected_rows,
        "known token and cost subtotals are preserved while incomplete flags persist exactly"
    );
    assert_eq!(count_budget_events(pool, project).await, (2, 2));
    let reservation: (String, String) = sqlx::query_as(
        "SELECT status, COALESCE(released_reason, '') FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("reservation");
    assert_eq!(reservation.0, "consumed");
    assert_eq!(reservation.1, "completed");

    // Replay the exact same result twice; ledger amounts/flags, events and audits stay identical.
    for replay_index in 0..2 {
        let replay = client
            .submit_result(envelope.command_id, &request)
            .await
            .expect("duplicate mixed partial usage result replay");
        assert_eq!(replay.status, CommandResultStatus::Succeeded);
        assert_eq!(
            ledger_rows(pool, project).await,
            expected_rows,
            "replay {replay_index} must not alter exact ledger amounts or known flags"
        );
        assert_eq!(count_budget_events(pool, project).await, (2, 2));
    }
    let commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE id = $1 AND status = 'completed'",
    )
    .bind(envelope.command_id.as_uuid())
    .fetch_one(pool)
    .await
    .expect("completed command");
    assert_eq!(commands, 1);
}

#[tokio::test]
async fn stale_snapshot_does_not_mark_partial_cost_complete_in_worker_report_or_ledger() {
    let Some(db) = migrated_test_db_or_skip(
        "stale_snapshot_does_not_mark_partial_cost_complete_in_worker_report_or_ledger",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, task) = seed_project_task_for_worker(pool, "s02-e2e-stale-snapshot").await;
    let token = create_agent_token(pool, owner, &[project], WORKER_SCOPES).await;
    let server = LiveServer::spawn(app.router.clone()).await;
    let fixture = WorkerFixture::new(project, &token);
    let config = fixture.config(&server.url);
    let client = WorkerClient::new(&config).expect("worker client");
    let registration = client
        .register(&RegisterRequest {
            protocol_version: WORKER_PROTOCOL_VERSION,
            worker_id: None,
            worker_key: Some(format!("s02-e2e-stale-{}", Uuid::now_v7())),
            name: "atrium-worker-s02-e2e-stale".to_owned(),
            version: worker_version().to_owned(),
            build_commit: build_commit(),
            os: std::env::consts::OS.to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
            capabilities: WorkerCapabilities {
                hardware: None,
                labels: Vec::new(),
                disk: None,
                opencode_live: None,
                command_kinds: CommandKind::P2_KINDS.to_vec(),
                sandboxes: Vec::new(),
                toolchains: Vec::new(),
                renderers: Vec::new(),
                opencode: OpencodeCapability {
                    models: None,
                    version: "test".to_owned(),
                },
                git: None,
                shell: None,
            },
            capacity: WorkerCapacity {
                build_capacity_slots: None,
                recommended_slots: None,
                slots: 1,
                labels: vec!["worker".to_owned()],
            },
        })
        .await
        .expect("register worker");
    SupervisorService::new(pool.clone())
        .tick(OffsetDateTime::now_utc())
        .await
        .expect("supervisor tick");
    let claimed = client
        .claim(&ClaimRequest {
            worker_id: registration.worker_id,
            available_slots: 1,
            supported_kinds: CommandKind::P2_KINDS.to_vec(),
            wait_ms: 0,
        })
        .await
        .expect("claim request")
        .expect("claimed command");
    let envelope = claimed.command;

    // Agent emits step-1, then a stale session-level cumulative snapshot captured before step-2,
    // then step-2 which reports tokens but omits cost. Final stats fields are missing. The known
    // token/cost subtotals must be retained while cost completeness remains false (the stale
    // snapshot must not turn the partial cost subtotal into a complete cost total).
    let agent_script = s02_agent_script("Implemented the change.")
        .with_partial_usage(None, None, None)
        .with_partial_step_usage_event("agent-step-1", Some(100), Some(20), Some(60))
        .with_partial_usage_event(Some(100), Some(20), Some(60))
        .with_partial_step_usage_event("agent-step-2", Some(40), Some(10), None)
        .with_file_edit("src/lib.rs", "pub fn answer() -> u32 { 42 }\n");
    let reviewer_script = s02_reviewer_script(approve_json()).with_usage(30, 10, 0);
    let fake = Arc::new(FakeRuntime::with_scripts(vec![
        agent_script,
        reviewer_script,
    ]));
    let executor = AtriumExecutor::with_runtime(fake);
    let services =
        Arc::new(WorkerServices::build(Arc::new(config.clone())).expect("worker services"));
    let (events, _receiver) = EventSink::channel(
        RedactionConfig::default()
            .with_known_secret(envelope.lease_token.clone())
            .with_known_secret(token.clone()),
    );
    let context = CommandContext {
        command: Arc::new(envelope.clone()),
        worker_id: registration.worker_id,
        lease_expires_at: envelope.expires_at,
        events,
        cancellation: Cancellation::new(),
        services,
        phase_budget_gate: None,
    };
    let execution = executor.handle(context).await;
    assert_eq!(
        execution.status,
        CommandResultStatus::Succeeded,
        "unexpected worker result: {:?}",
        execution.error
    );
    let usage = execution.usage.expect("combined contract usage");
    assert_eq!(
        (usage.input_tokens, usage.output_tokens, usage.cost_micros),
        (170, 40, 60),
        "known agent subtotals (140/30/60) plus reviewer (30/10/0) must be retained"
    );
    let stored_result = execution.result.clone().expect("run result");
    let value = serde_json::to_value(&stored_result).expect("result json");
    let agent_phase = &value["agent"]["stats"]["ai_usage"]["agent"];
    assert_eq!(agent_phase["input_tokens"], 140);
    assert_eq!(agent_phase["output_tokens"], 30);
    assert_eq!(agent_phase["cost_micros"], 60);
    assert_eq!(
        agent_phase["cost_known"], false,
        "stale snapshot must not mark the partial cost subtotal complete"
    );
    assert_eq!(agent_phase["tokens_known"], true);
    let reviewer_phase = &value["agent"]["stats"]["ai_usage"]["reviewer"];
    assert_eq!(reviewer_phase["cost_known"], true);
    assert_eq!(reviewer_phase["tokens_known"], true);

    let started = timestamp_now();
    let request = CommandResultRequest {
        worker_id: registration.worker_id,
        lease_id: envelope.lease_id,
        lease_token: envelope.lease_token.clone(),
        idempotency_key: envelope.idempotency_key.clone(),
        status: execution.status,
        started_at: started,
        finished_at: started,
        result: execution.result.clone(),
        usage: execution.usage,
        artifacts: execution.artifacts.clone(),
        error: execution.error.clone(),
    };
    let response = client
        .submit_result(envelope.command_id, &request)
        .await
        .expect("stale-snapshot result accepted");
    assert_eq!(response.status, CommandResultStatus::Succeeded);
    let expected_rows = vec![
        ("reviewer_usage".to_owned(), 0, 30, 10, true, true),
        ("run_usage".to_owned(), 60, 140, 30, false, true),
    ];
    assert_eq!(
        ledger_rows(pool, project).await,
        expected_rows,
        "known subtotals and incomplete cost flag must persist to PostgreSQL exactly"
    );
    assert_eq!(count_budget_events(pool, project).await, (2, 2));
    let reservation: (String, String) = sqlx::query_as(
        "SELECT status, COALESCE(released_reason, '') FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("reservation");
    assert_eq!(reservation.0, "consumed");
    assert_eq!(reservation.1, "completed");

    // Replay the same result; ledger flags/amounts and events stay identical without duplicate spend.
    let replay = client
        .submit_result(envelope.command_id, &request)
        .await
        .expect("duplicate stale-snapshot result replay");
    assert_eq!(replay.status, CommandResultStatus::Succeeded);
    assert_eq!(ledger_rows(pool, project).await, expected_rows);
    assert_eq!(count_budget_events(pool, project).await, (2, 2));
}

#[tokio::test]
async fn unreported_completed_step_http_sse_usage_settles_exact_subtotals_once_for_both_formats() {
    let Some(db) = migrated_test_db_or_skip(
        "unreported_completed_step_http_sse_usage_settles_exact_subtotals_once_for_both_formats",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    for (format, label, stats_error_status, stats_missing_usage_fields) in [
        (
            FakeUsageEventFormat::StepFinish,
            "s02-e2e-sse-step-finish-error",
            Some(500),
            false,
        ),
        (
            FakeUsageEventFormat::StepFinish,
            "s02-e2e-sse-step-finish-missing",
            None,
            true,
        ),
        (
            FakeUsageEventFormat::SessionStepEnded,
            "s02-e2e-sse-step-ended-error",
            Some(500),
            false,
        ),
        (
            FakeUsageEventFormat::SessionStepEnded,
            "s02-e2e-sse-step-ended-missing",
            None,
            true,
        ),
    ] {
        assert_agent_usage_http_sse_settles_once(
            pool,
            &app,
            match format {
                FakeUsageEventFormat::StepFinish => "step-finish",
                FakeUsageEventFormat::SessionStepEnded => "session.step.ended",
                other => panic!("unsupported completed-step format {other:?}"),
            },
            label,
            stats_error_status,
            stats_missing_usage_fields,
            false,
            false,
            vec![
                FakeUsageEvent::step("agent-step-1", 140, 20, 30).with_format(format),
                FakeUsageEvent::partial_step("agent-step-2", None, None, None).with_format(format),
            ],
        )
        .await;
    }
}

#[tokio::test]
async fn replayed_step_finish_part_id_and_distinct_identical_part_settle_once_over_http() {
    let Some(db) = migrated_test_db_or_skip(
        "replayed_step_finish_part_id_and_distinct_identical_part_settle_once_over_http",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let part_event = |part_id: &str, input: Option<u64>, output: Option<u64>, cost: Option<u64>| {
        let mut event = FakeUsageEvent::partial_step("ignored", input, output, cost)
            .with_format(FakeUsageEventFormat::StepFinish)
            .with_part_id(part_id);
        event.message_id = None;
        event
    };
    for (label, stats_error_status, stats_missing_usage_fields) in [
        ("s02-e2e-part-replay-error", Some(500), false),
        ("s02-e2e-part-replay-missing", None, true),
    ] {
        // Two distinct `step-finish` part ids without message ids report identical counters
        // (70/10/15 each) and each part is replayed twice. Only the two distinct parts may
        // contribute (140/20/30 total), never double-counted by replay and never merged solely
        // because their counters match. A third unreported distinct part keeps every known
        // subtotal flagged incomplete.
        let events = vec![
            part_event("prt_step_shared", Some(70), Some(10), Some(15)),
            part_event("prt_step_shared", Some(70), Some(10), Some(15)),
            part_event("prt_step_distinct", Some(70), Some(10), Some(15)),
            part_event("prt_step_distinct", Some(70), Some(10), Some(15)),
            part_event("prt_step_unreported", None, None, None),
        ];
        assert_agent_usage_http_sse_settles_once(
            pool,
            &app,
            label,
            label,
            stats_error_status,
            stats_missing_usage_fields,
            false,
            false,
            events,
        )
        .await;
    }
}

#[tokio::test]
async fn replayed_and_distinct_root_event_ids_without_message_or_part_id_settle_once_over_http() {
    let Some(db) = migrated_test_db_or_skip(
        "replayed_and_distinct_root_event_ids_without_message_or_part_id_settle_once_over_http",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let root_event = |event_id: &str,
                      format: FakeUsageEventFormat,
                      input: Option<u64>,
                      output: Option<u64>,
                      cost: Option<u64>| {
        let mut event =
            FakeUsageEvent::partial_step("ignored", input, output, cost).with_event_id(event_id);
        event.message_id = None;
        event.format = format;
        event
    };
    for (label, stats_error_status, stats_missing_usage_fields, include_unreported) in [
        ("s02-e2e-root-event-error-complete", Some(500), false, false),
        ("s02-e2e-root-event-missing-complete", None, true, false),
        (
            "s02-e2e-root-event-error-incomplete",
            Some(500),
            false,
            true,
        ),
        ("s02-e2e-root-event-missing-incomplete", None, true, true),
    ] {
        // Two distinct root JSON event ids with no message or part identity report identical
        // counters (70/10/15 each) and each is replayed twice. Repeated root ids count once,
        // distinct root ids sum (140/20/30), and an optional unreported distinct root id keeps
        // all completeness flags false. Final statistics fail or omit usage fields, and duplicate
        // HTTP result delivery must persist exact PostgreSQL totals/flags without duplicate spend.
        let mut events = vec![
            root_event(
                "evt_root_shared",
                FakeUsageEventFormat::StepFinish,
                Some(70),
                Some(10),
                Some(15),
            ),
            root_event(
                "evt_root_shared",
                FakeUsageEventFormat::StepFinish,
                Some(70),
                Some(10),
                Some(15),
            ),
            root_event(
                "evt_root_distinct",
                FakeUsageEventFormat::SessionStepEnded,
                Some(70),
                Some(10),
                Some(15),
            ),
            root_event(
                "evt_root_distinct",
                FakeUsageEventFormat::SessionStepEnded,
                Some(70),
                Some(10),
                Some(15),
            ),
        ];
        if include_unreported {
            events.push(root_event(
                "evt_root_unreported",
                FakeUsageEventFormat::SessionStepEnded,
                None,
                None,
                None,
            ));
        }
        assert_agent_usage_http_sse_settles_once(
            pool,
            &app,
            label,
            label,
            stats_error_status,
            stats_missing_usage_fields,
            !include_unreported,
            !include_unreported,
            events,
        )
        .await;
    }
}

#[tokio::test]
async fn transport_ids_inherited_ids_and_nested_root_session_ids_settle_once_over_http() {
    let Some(db) = migrated_test_db_or_skip(
        "transport_ids_inherited_ids_and_nested_root_session_ids_settle_once_over_http",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let transport_event = |transport_id: &str,
                           input: Option<u64>,
                           output: Option<u64>,
                           cost: Option<u64>|
     -> FakeUsageEvent {
        let mut event = FakeUsageEvent::partial_step("ignored", input, output, cost)
            .with_format(FakeUsageEventFormat::StepFinish)
            .with_transport_id(transport_id);
        event.message_id = None;
        event
    };
    let nested_part_event = |part_id: &str,
                             message_id: &str,
                             transport_id: &str,
                             input: u64,
                             output: u64,
                             cost: u64|
     -> FakeUsageEvent {
        FakeUsageEvent::partial_step(message_id, Some(input), Some(output), Some(cost))
            .with_format(FakeUsageEventFormat::SessionStepEnded)
            .with_part_id(part_id)
            .with_transport_id(transport_id)
            .with_nested_session_ids()
    };
    let nested_message_event = |message_id: &str,
                                root_event_id: &str,
                                input: u64,
                                output: u64,
                                cost: u64|
     -> FakeUsageEvent {
        FakeUsageEvent::partial_step(message_id, Some(input), Some(output), Some(cost))
            .with_format(FakeUsageEventFormat::SessionStepEnded)
            .with_event_id(root_event_id)
            .with_nested_session_ids()
    };
    for (label, stats_error_status, stats_missing_usage_fields, include_inherited_unreported) in [
        ("s02-e2e-transport-error-complete", Some(500), false, false),
        ("s02-e2e-transport-missing-complete", None, true, false),
        ("s02-e2e-transport-error-incomplete", Some(500), false, true),
        ("s02-e2e-transport-missing-incomplete", None, true, true),
    ] {
        // Explicit SSE transport-id replay counts once; distinct transport ids with identical
        // counters sum; an event after them with no explicit id inherits the last SSE id at the
        // transport layer but is still a distinct unreported step; root-session events carrying
        // nested part/message identities dedupe by part/message id even across different
        // transport/root ids. Totals stay exactly 140/20/30 and repeated HTTP result delivery
        // persists exact ledger rows/flags once when final statistics fail or omit usage.
        let mut events = vec![
            transport_event("transport_shared", Some(40), Some(5), Some(10)),
            transport_event("transport_shared", Some(40), Some(5), Some(10)),
            transport_event("transport_distinct", Some(30), Some(5), Some(5)),
            transport_event("transport_distinct", Some(30), Some(5), Some(5)),
            nested_part_event(
                "prt_root_shared",
                "msg_root_shared",
                "transport_nested_part_a",
                30,
                5,
                5,
            ),
            nested_part_event(
                "prt_root_shared",
                "msg_root_shared",
                "transport_nested_part_b",
                30,
                5,
                5,
            ),
            nested_message_event("msg_root_only", "evt_nested_message_a", 40, 5, 10),
            nested_message_event("msg_root_only", "evt_nested_message_b", 40, 5, 10),
        ];
        if include_inherited_unreported {
            let mut inherited = FakeUsageEvent::partial_step("ignored", None, None, None)
                .with_format(FakeUsageEventFormat::StepFinish);
            inherited.message_id = None;
            events.push(inherited);
        }
        assert_agent_usage_http_sse_settles_once(
            pool,
            &app,
            label,
            label,
            stats_error_status,
            stats_missing_usage_fields,
            !include_inherited_unreported,
            !include_inherited_unreported,
            events,
        )
        .await;
    }
}

#[tokio::test]
async fn nested_root_session_part_split_counters_settle_once_over_http() {
    let Some(db) =
        migrated_test_db_or_skip("nested_root_session_part_split_counters_settle_once_over_http")
            .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    for (label, stats_error_status, stats_missing_usage_fields) in [
        ("s02-e2e-nested-split-error-complete", Some(500), false),
        ("s02-e2e-nested-split-missing-complete", None, true),
    ] {
        // Root-session envelopes carry nested part/message identities while counters are split
        // between the nested part object (input) and outer data object (output and cost). The
        // same nested part id is replayed under distinct transport ids; final statistics fail or
        // omit usage fields, so HTTP/SSE mapping plus PostgreSQL ledger rows and duplicate result
        // delivery must settle the split counters exactly once.
        let split_event = |transport_id: &str| {
            FakeUsageEvent::partial_step("msg_root_split", Some(140), Some(20), Some(30))
                .with_format(FakeUsageEventFormat::SessionStepEnded)
                .with_part_id("prt_root_split")
                .with_transport_id(transport_id)
                .with_nested_session_ids()
                .with_split_nested_session_part_and_data()
        };
        let events = vec![
            split_event("transport_root_split_a"),
            split_event("transport_root_split_b"),
        ];
        assert_agent_usage_http_sse_settles_once(
            pool,
            &app,
            label,
            label,
            stats_error_status,
            stats_missing_usage_fields,
            true,
            true,
            events,
        )
        .await;
    }
}

#[tokio::test]
async fn split_nested_top_level_final_stats_without_streamed_fallback_settle_once_over_http() {
    let Some(db) = migrated_test_db_or_skip(
        "split_nested_top_level_final_stats_without_streamed_fallback_settle_once_over_http",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let label = "s02-e2e-split-final-stats-no-fallback";
    // Final stats report input tokens in nested `usage.tokens` and output tokens plus cost at the
    // top level. No streamed usage events are available as fallback, so the worker must parse the
    // split stats shape directly and persist + replay the exact 140/20/30 (plus reviewer 30/10/0)
    // ledger rows once in PostgreSQL across duplicate HTTP result delivery.
    let agent_config = FakeServerConfig {
        summary: "Implemented the change.".to_owned(),
        reported_model_provider: "deepseek".to_owned(),
        reported_model_id: "deepseek-flash".to_owned(),
        input_tokens: 140,
        output_tokens: 20,
        cost_micros: 30.0,
        stats_error_status: None,
        stats_missing_usage_fields: false,
        stats_split_nested_and_top_level: true,
        usage_events: Vec::new(),
        ..FakeServerConfig::default()
    };
    assert_agent_usage_http_scenario(
        pool,
        &app,
        AgentUsageScenario {
            event_label: label,
            slug: label,
            event_mode: EventMode::Sse,
            agent_config,
            expected_input: 140,
            expected_output: 20,
            expected_cost: Some(30),
            expected_cost_known: true,
            expected_tokens_known: true,
        },
    )
    .await;
}

#[tokio::test]
async fn same_json_event_id_under_distinct_transport_ids_settles_once_over_http() {
    let Some(db) = migrated_test_db_or_skip(
        "same_json_event_id_under_distinct_transport_ids_settles_once_over_http",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let event = |json_event_id: &str, transport_id: &str| {
        let mut event = FakeUsageEvent::partial_step("ignored", Some(70), Some(10), Some(15))
            .with_format(FakeUsageEventFormat::StepFinish)
            .with_event_id(json_event_id)
            .with_transport_id(transport_id);
        event.message_id = None;
        event
    };
    for (label, stats_error_status, stats_missing_usage_fields) in [
        ("s02-e2e-json-id-distinct-transport-error", Some(500), false),
        ("s02-e2e-json-id-distinct-transport-missing", None, true),
    ] {
        // The same JSON event id replayed under distinct explicit SSE transport ids is one
        // billed step; distinct JSON event ids still sum even when they share a transport id.
        // Final statistics fail or omit usage fields, and PostgreSQL ledger rows plus repeated
        // HTTP result delivery prove the original usage persists exactly once.
        let events = vec![
            event("evt_json_shared", "transport_shared"),
            event("evt_json_shared", "transport_distinct"),
            event("evt_json_distinct", "transport_shared"),
            event("evt_json_distinct", "transport_distinct"),
        ];
        assert_agent_usage_http_sse_settles_once(
            pool,
            &app,
            label,
            label,
            stats_error_status,
            stats_missing_usage_fields,
            true,
            true,
            events,
        )
        .await;
    }
}

#[tokio::test]
async fn mixed_partial_step_usage_over_http_sse_settles_exact_subtotals_and_flags_once() {
    let Some(db) = migrated_test_db_or_skip(
        "mixed_partial_step_usage_over_http_sse_settles_exact_subtotals_and_flags_once",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    for (label, stats_error_status, stats_missing_usage_fields) in [
        ("s02-e2e-mixed-sse-error", Some(500), false),
        ("s02-e2e-mixed-sse-missing", None, true),
    ] {
        // Two distinct billed agent steps with complementary partial counters: step-1 reports
        // 100 input / 20 output but no cost, step-2 reports 40 input / 30 cost but no output.
        // Known subtotals must settle as 140 input / 20 output / 30 cost with both completeness
        // flags false, and replayed result delivery must never duplicate ledger spend.
        let events = vec![
            FakeUsageEvent::partial_step("agent-step-1", Some(100), Some(20), None)
                .with_format(FakeUsageEventFormat::StepFinish),
            FakeUsageEvent::partial_step("agent-step-2", Some(40), None, Some(30))
                .with_format(FakeUsageEventFormat::StepFinish),
        ];
        assert_agent_usage_http_sse_settles_once(
            pool,
            &app,
            label,
            label,
            stats_error_status,
            stats_missing_usage_fields,
            false,
            false,
            events,
        )
        .await;
    }
}

#[tokio::test]
async fn split_properties_info_http_sse_usage_settles_once_when_stats_unavailable() {
    let Some(db) = migrated_test_db_or_skip(
        "split_properties_info_http_sse_usage_settles_once_when_stats_unavailable",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    for (
        label,
        stats_error_status,
        stats_missing_usage_fields,
        include_unreported_step,
        expected_cost_known,
        expected_tokens_known,
    ) in [
        (
            "s02-e2e-split-info-error-complete",
            Some(500),
            false,
            false,
            true,
            true,
        ),
        (
            "s02-e2e-split-info-missing-complete",
            None,
            true,
            false,
            true,
            true,
        ),
        (
            "s02-e2e-split-info-error-incomplete",
            Some(500),
            false,
            true,
            false,
            false,
        ),
        (
            "s02-e2e-split-info-missing-incomplete",
            None,
            true,
            true,
            false,
            false,
        ),
    ] {
        // One billed agent step reports input tokens on the outer `properties` object and output
        // tokens plus cost on nested `info`. Final statistics fail (500) or omit usage fields, so
        // the streamed event is the only source; replayed HTTP result delivery must persist all
        // known amounts and completeness flags exactly once in PostgreSQL.
        let mut events = vec![
            FakeUsageEvent::partial_step("agent-split-step", Some(140), Some(20), Some(30))
                .with_split_properties_and_info(),
        ];
        if include_unreported_step {
            events.push(
                FakeUsageEvent::partial_step("agent-split-unreported", None, None, None)
                    .with_format(FakeUsageEventFormat::StepFinish),
            );
        }
        assert_agent_usage_http_sse_settles_once(
            pool,
            &app,
            label,
            label,
            stats_error_status,
            stats_missing_usage_fields,
            expected_cost_known,
            expected_tokens_known,
            events,
        )
        .await;
    }
}

#[tokio::test]
async fn split_step_finish_part_properties_http_sse_usage_settles_once_when_stats_unavailable() {
    let Some(db) = migrated_test_db_or_skip(
        "split_step_finish_part_properties_http_sse_usage_settles_once_when_stats_unavailable",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    for (
        label,
        stats_error_status,
        stats_missing_usage_fields,
        include_unreported_step,
        expected_cost_known,
        expected_tokens_known,
    ) in [
        (
            "s02-e2e-split-part-error-complete",
            Some(500),
            false,
            false,
            true,
            true,
        ),
        (
            "s02-e2e-split-part-missing-complete",
            None,
            true,
            false,
            true,
            true,
        ),
        (
            "s02-e2e-split-part-error-incomplete",
            Some(500),
            false,
            true,
            false,
            false,
        ),
        (
            "s02-e2e-split-part-missing-incomplete",
            None,
            true,
            true,
            false,
            false,
        ),
    ] {
        // One billed completed-step part reports input tokens inside `part.tokens` and output
        // tokens plus cost on the outer `properties` object. Final statistics fail (500) or omit
        // usage fields, so the streamed event is the only source; replayed HTTP result delivery
        // must persist all known amounts and completeness flags exactly once in PostgreSQL.
        let mut events = vec![
            FakeUsageEvent::partial_step("agent-split-part", Some(140), Some(20), Some(30))
                .with_format(FakeUsageEventFormat::StepFinish)
                .with_split_part_and_properties(),
        ];
        if include_unreported_step {
            events.push(
                FakeUsageEvent::partial_step("agent-split-part-unreported", None, None, None)
                    .with_format(FakeUsageEventFormat::StepFinish),
            );
        }
        assert_agent_usage_http_sse_settles_once(
            pool,
            &app,
            label,
            label,
            stats_error_status,
            stats_missing_usage_fields,
            expected_cost_known,
            expected_tokens_known,
            events,
        )
        .await;
    }
}

#[tokio::test]
async fn same_step_finish_part_id_with_and_without_message_id_settles_once_both_orders() {
    let Some(db) = migrated_test_db_or_skip(
        "same_step_finish_part_id_with_and_without_message_id_settles_once_both_orders",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let part_event = |part_id: &str,
                      message_id: Option<&str>,
                      input: Option<u64>,
                      output: Option<u64>,
                      cost: Option<u64>| {
        let mut event = FakeUsageEvent::partial_step("ignored", input, output, cost)
            .with_format(FakeUsageEventFormat::StepFinish)
            .with_part_id(part_id);
        event.message_id = message_id.map(str::to_owned);
        event
    };
    for message_first in [true, false] {
        for (stats_label, stats_error_status, stats_missing_usage_fields) in
            [("error", Some(500), false), ("missing", None, true)]
        {
            let label = format!(
                "s02-e2e-partmsg-{}-{stats_label}",
                if message_first {
                    "msg-first"
                } else {
                    "no-msg-first"
                }
            );
            let with_message = part_event(
                "prt_step_shared",
                Some("msg_shared"),
                Some(70),
                Some(10),
                Some(15),
            );
            let without_message = part_event("prt_step_shared", None, Some(70), Some(10), Some(15));
            let mut events = if message_first {
                vec![with_message, without_message]
            } else {
                vec![without_message, with_message]
            };
            // Distinct part ids with identical counters contribute separately, each replaying with
            // and without a message id exactly once; an unreported distinct part keeps every known
            // subtotal flagged incomplete.
            events.push(part_event(
                "prt_step_distinct",
                Some("msg_distinct"),
                Some(70),
                Some(10),
                Some(15),
            ));
            events.push(part_event(
                "prt_step_distinct",
                None,
                Some(70),
                Some(10),
                Some(15),
            ));
            events.push(part_event("prt_step_unreported", None, None, None, None));
            assert_agent_usage_http_sse_settles_once(
                pool,
                &app,
                &label,
                &label,
                stats_error_status,
                stats_missing_usage_fields,
                false,
                false,
                events,
            )
            .await;
        }
    }
}

#[tokio::test]
async fn message_only_part_only_and_linked_part_message_settle_one_step_once_both_orders() {
    let Some(db) = migrated_test_db_or_skip(
        "message_only_part_only_and_linked_part_message_settle_one_step_once_both_orders",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    for message_first in [true, false] {
        for (stats_label, stats_error_status, stats_missing_usage_fields) in
            [("error", Some(500), false), ("missing", None, true)]
        {
            let label = format!(
                "s02-e2e-msgpartlink-{}-{stats_label}",
                if message_first {
                    "msg-first"
                } else {
                    "part-first"
                }
            );
            // One billed model step is observed through three shapes: a message-only
            // observation, a part-only observation, and a linked part+message observation that
            // proves both previous aliases are the same step. The fake OpenCode SSE stream emits
            // them in both initial orders; final session statistics are missing or fail.
            let message_only = FakeUsageEvent::step("msg_shared", 140, 20, 30);
            let mut part_only = FakeUsageEvent::step("ignored", 140, 20, 30)
                .with_format(FakeUsageEventFormat::StepFinish)
                .with_part_id("prt_shared");
            part_only.message_id = None;
            let mut linked = FakeUsageEvent::step("msg_shared", 140, 20, 30)
                .with_format(FakeUsageEventFormat::StepFinish)
                .with_part_id("prt_shared");
            linked.message_id = Some("msg_shared".to_owned());
            let events = if message_first {
                vec![message_only, part_only, linked]
            } else {
                vec![part_only, message_only, linked]
            };
            assert_agent_usage_http_sse_settles_once(
                pool,
                &app,
                &label,
                &label,
                stats_error_status,
                stats_missing_usage_fields,
                true,
                true,
                events,
            )
            .await;
        }
    }
}

#[tokio::test]
async fn same_json_event_id_with_and_without_message_or_part_id_settles_single_step_both_orders() {
    let Some(db) = migrated_test_db_or_skip(
        "same_json_event_id_with_and_without_message_or_part_id_settles_single_step_both_orders",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let message_identity = |event_id: &str| {
        FakeUsageEvent::partial_step("msg_shared", Some(70), Some(10), Some(15))
            .with_format(FakeUsageEventFormat::SessionStepEnded)
            .with_event_id(event_id)
    };
    let part_identity = |event_id: &str| {
        let mut event = FakeUsageEvent::partial_step("ignored", Some(70), Some(10), Some(15))
            .with_format(FakeUsageEventFormat::StepFinish)
            .with_part_id("prt_shared")
            .with_event_id(event_id);
        event.message_id = None;
        event
    };
    let without_identity = |event_id: &str| {
        let mut event = FakeUsageEvent::partial_step("ignored", Some(70), Some(10), Some(15))
            .with_format(FakeUsageEventFormat::StepFinish)
            .with_event_id(event_id);
        event.message_id = None;
        event
    };
    let linked_identity = |event_id: &str| {
        FakeUsageEvent::partial_step("msg_linked", Some(70), Some(10), Some(15))
            .with_format(FakeUsageEventFormat::StepFinish)
            .with_part_id("prt_linked")
            .with_event_id(event_id)
    };
    for (identity_kind, event_id, with_identity) in [
        (
            "message",
            "evt_json_identity_message",
            message_identity("evt_json_identity_message"),
        ),
        (
            "part",
            "evt_json_identity_part",
            part_identity("evt_json_identity_part"),
        ),
        (
            "linked",
            "evt_json_identity_linked",
            linked_identity("evt_json_identity_linked"),
        ),
    ] {
        let without = without_identity(event_id);
        for identity_first in [true, false] {
            for (stats_label, stats_error_status, stats_missing_usage_fields) in
                [("error", Some(500), false), ("missing", None, true)]
            {
                let label = format!(
                    "s02-e2e-json-identity-{identity_kind}-{}-{stats_label}",
                    if identity_first {
                        "with-first"
                    } else {
                        "without-first"
                    }
                );
                // The same JSON event id is delivered once with a message/part identity and once
                // without any message or part identity, in both orders. Final statistics either
                // fail or omit usage fields, so the streamed event is the only source: it must
                // settle as one billed step (70/10/15 plus reviewer 30/10/0), and repeated HTTP
                // result delivery inside the scenario must stay idempotent in PostgreSQL.
                let events = if identity_first {
                    vec![with_identity.clone(), without.clone()]
                } else {
                    vec![without.clone(), with_identity.clone()]
                };
                let agent_config = FakeServerConfig {
                    summary: "Implemented the change.".to_owned(),
                    reported_model_provider: "deepseek".to_owned(),
                    reported_model_id: "deepseek-flash".to_owned(),
                    stats_error_status,
                    stats_missing_usage_fields,
                    usage_events: events,
                    ..FakeServerConfig::default()
                };
                assert_agent_usage_http_scenario(
                    pool,
                    &app,
                    AgentUsageScenario {
                        event_label: &label,
                        slug: &label,
                        event_mode: EventMode::Sse,
                        agent_config,
                        expected_input: 70,
                        expected_output: 10,
                        expected_cost: Some(15),
                        expected_cost_known: true,
                        expected_tokens_known: true,
                    },
                )
                .await;
            }
        }
    }
}

#[tokio::test]
async fn distinct_parts_sharing_message_id_with_replayed_updates_settle_once_over_http() {
    let Some(db) = migrated_test_db_or_skip(
        "distinct_parts_sharing_message_id_with_replayed_updates_settle_once_over_http",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let message_update = |input: u64, output: u64, cost: u64| {
        FakeUsageEvent::step("msg_shared", input, output, cost)
    };
    let part_update = |part_id: &str, input: u64, output: u64, cost: u64| {
        FakeUsageEvent::step("msg_shared", input, output, cost)
            .with_format(FakeUsageEventFormat::StepFinish)
            .with_part_id(part_id)
    };
    for order in ["message-first", "parts-first"] {
        for (stats_label, stats_error_status, stats_missing_usage_fields) in
            [("error", Some(500), false), ("missing", None, true)]
        {
            let label = format!("s02-e2e-shared-message-{order}-{stats_label}");
            let early_message = message_update(70, 10, 15);
            let full_message = message_update(140, 20, 30);
            let part_a = part_update("prt_shared_a", 70, 10, 15);
            let part_b = part_update("prt_shared_b", 70, 10, 15);
            // Two distinct part ids share one message id. Replayed message updates carry the
            // cumulative message total (including a stale out-of-order replay) and replayed part
            // updates repeat each distinct part. Final session stats fail or omit usage fields.
            // The message aggregate and the sum of its parts describe the same 140/20/30 billed
            // consumption and must settle exactly once without a synthetic 210/30/45 double count.
            let events = if order == "message-first" {
                vec![
                    early_message.clone(),
                    part_a.clone(),
                    full_message.clone(),
                    part_b.clone(),
                    part_a.clone(),
                    early_message,
                    full_message.clone(),
                    part_b.clone(),
                    full_message,
                ]
            } else {
                vec![
                    part_a.clone(),
                    part_b.clone(),
                    early_message.clone(),
                    full_message.clone(),
                    part_b.clone(),
                    full_message.clone(),
                    early_message,
                    part_a.clone(),
                    full_message,
                ]
            };
            assert_agent_usage_http_sse_settles_once(
                pool,
                &app,
                &label,
                &label,
                stats_error_status,
                stats_missing_usage_fields,
                true,
                true,
                events,
            )
            .await;
        }
    }
}

#[tokio::test]
async fn shared_message_cumulative_updates_with_event_id_aliases_settle_once_over_http() {
    let Some(db) = migrated_test_db_or_skip(
        "shared_message_cumulative_updates_with_event_id_aliases_settle_once_over_http",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let message_with = |event_id: &str, input: u64, output: u64, cost: u64| {
        FakeUsageEvent::partial_step("msg_shared", Some(input), Some(output), Some(cost))
            .with_format(FakeUsageEventFormat::SessionStepEnded)
            .with_event_id(event_id)
    };
    let message_without = |event_id: &str, input: u64, output: u64, cost: u64| {
        let mut event =
            FakeUsageEvent::partial_step("ignored", Some(input), Some(output), Some(cost))
                .with_format(FakeUsageEventFormat::SessionStepEnded)
                .with_event_id(event_id);
        event.message_id = None;
        event
    };
    let part_with = |part_id: &str, event_id: &str, input: u64, output: u64, cost: u64| {
        FakeUsageEvent::partial_step("msg_shared", Some(input), Some(output), Some(cost))
            .with_format(FakeUsageEventFormat::StepFinish)
            .with_part_id(part_id)
            .with_event_id(event_id)
    };
    let part_without = |event_id: &str, input: u64, output: u64, cost: u64| {
        let mut event =
            FakeUsageEvent::partial_step("ignored", Some(input), Some(output), Some(cost))
                .with_format(FakeUsageEventFormat::StepFinish)
                .with_event_id(event_id);
        event.message_id = None;
        event
    };
    let part_only = |part_id: &str, event_id: &str, input: u64, output: u64, cost: u64| {
        let mut event = part_with(part_id, event_id, input, output, cost);
        event.message_id = None;
        event
    };
    for (order_label, message_first) in [("msgfirst", true), ("partsfirst", false)] {
        for (identity_label, identity_first) in [("withfirst", true), ("withoutfirst", false)] {
            for (stats_label, stats_error_status, stats_missing_usage_fields) in
                [("error", Some(500), false), ("missing", None, true)]
            {
                let label =
                    format!("s02-e2e-shared-alias-{order_label}-{identity_label}-{stats_label}");
                let early_with = message_with("evt_early", 70, 10, 15);
                let early_without = message_without("evt_early", 70, 10, 15);
                let full_with = message_with("evt_full", 140, 20, 30);
                let full_without = message_without("evt_full", 140, 20, 30);
                let step_a_with = message_with("evt_step_a", 70, 10, 15);
                let step_a_without = message_without("evt_step_a", 70, 10, 15);
                let step_a_part_only = part_only("prt_shared_a", "evt_step_a", 70, 10, 15);
                let step_a_part_with = part_with("prt_shared_a", "evt_step_a", 70, 10, 15);
                let part_b_with = part_with("prt_shared_b", "evt_part_b", 70, 10, 15);
                let part_b_without = part_without("evt_part_b", 70, 10, 15);
                // Combine both existing scenarios: distinct step-finish parts share one message
                // id, cumulative message updates report early 70/10/15 and full 140/20/30 totals,
                // and each JSON event id is replayed once with its message/part identity and once
                // without any identity. The message-only step `evt_step_a` is replayed with its
                // part id (part-only and linked part+message) after the intervening cumulative
                // update, alongside the distinct part `prt_shared_b` sharing the same message.
                // Both message/parts and with/without-identity delivery orders must settle to
                // exactly one 140/20/30 billed consumption when final statistics fail or omit
                // usage; repeated result delivery is idempotent.
                let pairs = if message_first {
                    vec![
                        (early_with.clone(), early_without.clone()),
                        (step_a_with.clone(), step_a_without.clone()),
                        (full_with.clone(), full_without.clone()),
                        (part_b_with.clone(), part_b_without.clone()),
                        (step_a_part_only.clone(), step_a_without.clone()),
                        (step_a_part_with.clone(), step_a_without.clone()),
                        (part_b_with.clone(), part_b_without.clone()),
                        (full_with.clone(), full_without.clone()),
                        (step_a_part_with, step_a_without),
                    ]
                } else {
                    vec![
                        (part_b_with.clone(), part_b_without.clone()),
                        (step_a_with.clone(), step_a_without.clone()),
                        (full_with.clone(), full_without.clone()),
                        (step_a_part_only.clone(), step_a_without.clone()),
                        (early_with, early_without),
                        (part_b_with, part_b_without),
                        (step_a_part_with.clone(), step_a_without.clone()),
                        (step_a_part_with, step_a_without),
                        (full_with, full_without),
                    ]
                };
                let mut events = Vec::with_capacity(pairs.len() * 2);
                for (with_identity, without_identity) in pairs {
                    if identity_first {
                        events.push(with_identity);
                        events.push(without_identity);
                    } else {
                        events.push(without_identity);
                        events.push(with_identity);
                    }
                }
                assert_agent_usage_http_sse_settles_once(
                    pool,
                    &app,
                    &label,
                    &label,
                    stats_error_status,
                    stats_missing_usage_fields,
                    true,
                    true,
                    events,
                )
                .await;
            }
        }
    }
}

#[tokio::test]
async fn legacy_shared_message_cumulative_updates_with_event_id_aliases_settle_once_over_http() {
    let Some(db) = migrated_test_db_or_skip(
        "legacy_shared_message_cumulative_updates_with_event_id_aliases_settle_once_over_http",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    // Legacy `message.updated` cumulative updates for one shared message id, combined with
    // v2 completed-step event-id aliases where the same JSON event id is delivered once with a
    // message/part identity and once without any identity.
    let legacy_message = |input: u64, output: u64, cost: u64| {
        FakeUsageEvent::step("msg_shared", input, output, cost)
    };
    let message_with = |event_id: &str, input: u64, output: u64, cost: u64| {
        FakeUsageEvent::partial_step("msg_shared", Some(input), Some(output), Some(cost))
            .with_format(FakeUsageEventFormat::SessionStepEnded)
            .with_event_id(event_id)
    };
    let message_without = |event_id: &str, input: u64, output: u64, cost: u64| {
        let mut event =
            FakeUsageEvent::partial_step("ignored", Some(input), Some(output), Some(cost))
                .with_format(FakeUsageEventFormat::SessionStepEnded)
                .with_event_id(event_id);
        event.message_id = None;
        event
    };
    let part_with = |part_id: &str, event_id: &str, input: u64, output: u64, cost: u64| {
        FakeUsageEvent::partial_step("msg_shared", Some(input), Some(output), Some(cost))
            .with_format(FakeUsageEventFormat::StepFinish)
            .with_part_id(part_id)
            .with_event_id(event_id)
    };
    let part_without = |event_id: &str, input: u64, output: u64, cost: u64| {
        let mut event =
            FakeUsageEvent::partial_step("ignored", Some(input), Some(output), Some(cost))
                .with_format(FakeUsageEventFormat::StepFinish)
                .with_event_id(event_id);
        event.message_id = None;
        event
    };
    let part_only = |part_id: &str, event_id: &str, input: u64, output: u64, cost: u64| {
        let mut event = part_with(part_id, event_id, input, output, cost);
        event.message_id = None;
        event
    };
    for (order_label, message_first) in [("msgfirst", true), ("partsfirst", false)] {
        for (identity_label, identity_first) in [("withfirst", true), ("withoutfirst", false)] {
            for (stats_label, stats_error_status, stats_missing_usage_fields) in
                [("error", Some(500), false), ("missing", None, true)]
            {
                let label =
                    format!("s02-e2e-legacy-alias-{order_label}-{identity_label}-{stats_label}");
                let early = legacy_message(70, 10, 15);
                let full = legacy_message(140, 20, 30);
                let step_a_with = message_with("evt_step_a", 70, 10, 15);
                let step_a_without = message_without("evt_step_a", 70, 10, 15);
                let step_a_part_only = part_only("prt_shared_a", "evt_step_a", 70, 10, 15);
                let step_a_part_with = part_with("prt_shared_a", "evt_step_a", 70, 10, 15);
                let part_b_with = part_with("prt_shared_b", "evt_part_b", 70, 10, 15);
                let part_b_without = part_without("evt_part_b", 70, 10, 15);
                let pairs = if message_first {
                    vec![
                        (early.clone(), early.clone()),
                        (step_a_with.clone(), step_a_without.clone()),
                        (full.clone(), full.clone()),
                        (part_b_with.clone(), part_b_without.clone()),
                        (step_a_part_only.clone(), step_a_without.clone()),
                        (step_a_part_with.clone(), step_a_without.clone()),
                        (part_b_with.clone(), part_b_without.clone()),
                        (full.clone(), full.clone()),
                        (step_a_part_with, step_a_without),
                    ]
                } else {
                    vec![
                        (part_b_with.clone(), part_b_without.clone()),
                        (step_a_with.clone(), step_a_without.clone()),
                        (full.clone(), full.clone()),
                        (step_a_part_only.clone(), step_a_without.clone()),
                        (early.clone(), early.clone()),
                        (part_b_with, part_b_without),
                        (step_a_part_with.clone(), step_a_without.clone()),
                        (step_a_part_with, step_a_without),
                        (full.clone(), full),
                    ]
                };
                let mut events = Vec::with_capacity(pairs.len() * 2);
                for (with_identity, without_identity) in pairs {
                    if identity_first {
                        events.push(with_identity);
                        events.push(without_identity);
                    } else {
                        events.push(without_identity);
                        events.push(with_identity);
                    }
                }
                assert_agent_usage_http_sse_settles_once(
                    pool,
                    &app,
                    &label,
                    &label,
                    stats_error_status,
                    stats_missing_usage_fields,
                    true,
                    true,
                    events,
                )
                .await;
            }
        }
    }
}

#[tokio::test]
async fn combined_shared_message_cumulative_updates_and_event_id_aliases_settle_once_over_http() {
    let Some(db) = migrated_test_db_or_skip(
        "combined_shared_message_cumulative_updates_and_event_id_aliases_settle_once_over_http",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    // Combine the existing shared-message cumulative-update scenario (early 70/10/15 and full
    // 140/20/30 `message.updated` totals plus two distinct step-finish parts sharing one message
    // id) with the event-id alias scenario for every event, including the cumulative message
    // updates: each JSON event id is delivered once with its message/part identity and once
    // without any identity. Both message/parts and with/without-identity delivery orders must
    // settle exactly 140/20/30 once in PostgreSQL when final statistics fail or omit usage,
    // including duplicate result delivery.
    let message_with = |event_id: &str, input: u64, output: u64, cost: u64| {
        FakeUsageEvent::partial_step("msg_shared", Some(input), Some(output), Some(cost))
            .with_event_id(event_id)
    };
    let message_without = |event_id: &str, input: u64, output: u64, cost: u64| {
        FakeUsageEvent::partial_step("ignored", Some(input), Some(output), Some(cost))
            .with_event_id(event_id)
            .with_stripped_message_identity()
    };
    let part_with = |part_id: &str, event_id: &str, input: u64, output: u64, cost: u64| {
        FakeUsageEvent::partial_step("msg_shared", Some(input), Some(output), Some(cost))
            .with_format(FakeUsageEventFormat::StepFinish)
            .with_part_id(part_id)
            .with_event_id(event_id)
    };
    let part_without = |event_id: &str, input: u64, output: u64, cost: u64| {
        let mut event =
            FakeUsageEvent::partial_step("ignored", Some(input), Some(output), Some(cost))
                .with_format(FakeUsageEventFormat::StepFinish)
                .with_event_id(event_id);
        event.message_id = None;
        event
    };
    for (order_label, message_first) in [("msgfirst", true), ("partsfirst", false)] {
        for (identity_label, identity_first) in [("withfirst", true), ("withoutfirst", false)] {
            for (stats_label, stats_error_status, stats_missing_usage_fields) in
                [("error", Some(500), false), ("missing", None, true)]
            {
                let label =
                    format!("s02-e2e-all-alias-{order_label}-{identity_label}-{stats_label}");
                let early = (
                    message_with("evt_early", 70, 10, 15),
                    message_without("evt_early", 70, 10, 15),
                );
                let part_a = (
                    part_with("prt_shared_a", "evt_part_a", 70, 10, 15),
                    part_without("evt_part_a", 70, 10, 15),
                );
                let full = (
                    message_with("evt_full", 140, 20, 30),
                    message_without("evt_full", 140, 20, 30),
                );
                let part_b = (
                    part_with("prt_shared_b", "evt_part_b", 70, 10, 15),
                    part_without("evt_part_b", 70, 10, 15),
                );
                let pairs = if message_first {
                    vec![
                        early.clone(),
                        part_a.clone(),
                        full.clone(),
                        part_b.clone(),
                        early.clone(),
                        full.clone(),
                        part_a.clone(),
                        part_b.clone(),
                    ]
                } else {
                    vec![
                        part_a.clone(),
                        part_b.clone(),
                        full.clone(),
                        early.clone(),
                        part_a,
                        part_b,
                        early,
                        full,
                    ]
                };
                let mut events = Vec::with_capacity(pairs.len() * 2);
                for (with_identity, without_identity) in pairs {
                    if identity_first {
                        events.push(with_identity);
                        events.push(without_identity);
                    } else {
                        events.push(without_identity);
                        events.push(with_identity);
                    }
                }
                assert_agent_usage_http_sse_settles_once(
                    pool,
                    &app,
                    &label,
                    &label,
                    stats_error_status,
                    stats_missing_usage_fields,
                    true,
                    true,
                    events,
                )
                .await;
            }
        }
    }
}

#[tokio::test]
async fn combined_shared_message_cumulative_updates_and_event_id_alias_split_counters_settle_once_over_http()
 {
    let Some(db) = migrated_test_db_or_skip(
        "combined_shared_message_cumulative_updates_and_event_id_alias_split_counters_settle_once_over_http",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    // Combine the existing `message.updated` shared-message cumulative-update scenario (early
    // 70/10/15 and full 140/20/30 totals plus two distinct step-finish parts sharing one message
    // id) with the event-id alias scenario: the same JSON event id is delivered once with its
    // message/part identity and once without any identity in both delivery orders. One aliased
    // part splits its counters across the identity-bearing completed step (input/output) and the
    // identity-less legacy `message.updated` replay (cost), so both accounting paths must link
    // them by event id and settle exactly 140/20/30 once in PostgreSQL even when final stats fail
    // or omit usage; repeated HTTP result delivery stays idempotent.
    let legacy_message = |input: u64, output: u64, cost: u64| {
        FakeUsageEvent::step("msg_shared", input, output, cost)
    };
    let part_with = |part_id: &str,
                     event_id: &str,
                     input: Option<u64>,
                     output: Option<u64>,
                     cost: Option<u64>| {
        FakeUsageEvent::partial_step("msg_shared", input, output, cost)
            .with_format(FakeUsageEventFormat::StepFinish)
            .with_part_id(part_id)
            .with_event_id(event_id)
    };
    let part_without =
        |event_id: &str, input: Option<u64>, output: Option<u64>, cost: Option<u64>| {
            let mut event = FakeUsageEvent::partial_step("ignored", input, output, cost)
                .with_format(FakeUsageEventFormat::StepFinish)
                .with_event_id(event_id);
            event.message_id = None;
            event
        };
    let stripped_legacy_message_alias = |event_id: &str, cost: Option<u64>| {
        FakeUsageEvent::partial_step("ignored", None, None, cost)
            .with_format(FakeUsageEventFormat::MessageUpdated)
            .with_event_id(event_id)
            .with_stripped_message_identity()
    };
    for (order_label, message_first) in [("msgfirst", true), ("partsfirst", false)] {
        for (identity_label, identity_first) in [("withfirst", true), ("withoutfirst", false)] {
            for (stats_label, stats_expected_error, stats_missing_usage_fields) in
                [("error", Some(500), false), ("missing", None, true)]
            {
                let label = format!(
                    "s02-e2e-combined-msg-alias-{order_label}-{identity_label}-{stats_label}"
                );
                let early = legacy_message(70, 10, 15);
                let full = legacy_message(140, 20, 30);
                let part_a_with = part_with("prt_shared_a", "evt_step_a", Some(70), Some(10), None);
                let part_a_without = stripped_legacy_message_alias("evt_step_a", Some(15));
                let part_b_with =
                    part_with("prt_shared_b", "evt_part_b", Some(70), Some(10), Some(15));
                let part_b_without = part_without("evt_part_b", Some(70), Some(10), Some(15));
                let pairs = if message_first {
                    vec![
                        (early.clone(), early.clone()),
                        (part_a_with.clone(), part_a_without.clone()),
                        (full.clone(), full.clone()),
                        (part_b_with.clone(), part_b_without.clone()),
                        (part_a_with.clone(), part_a_without.clone()),
                        (full.clone(), full.clone()),
                    ]
                } else {
                    vec![
                        (part_b_with.clone(), part_b_without.clone()),
                        (part_a_with.clone(), part_a_without.clone()),
                        (full.clone(), full.clone()),
                        (early.clone(), early.clone()),
                        (part_b_with.clone(), part_b_without.clone()),
                        (part_a_with.clone(), part_a_without.clone()),
                    ]
                };
                let mut events = Vec::with_capacity(pairs.len() * 2);
                for (with_identity, without_identity) in pairs {
                    if identity_first {
                        events.push(with_identity);
                        events.push(without_identity);
                    } else {
                        events.push(without_identity);
                        events.push(with_identity);
                    }
                }
                assert_agent_usage_http_sse_settles_once(
                    pool,
                    &app,
                    &label,
                    &label,
                    stats_expected_error,
                    stats_missing_usage_fields,
                    true,
                    true,
                    events,
                )
                .await;
            }
        }
    }
}

#[tokio::test]
async fn complementary_and_missing_counters_across_identity_changing_replays_settle_once_over_http()
{
    let Some(db) = migrated_test_db_or_skip(
        "complementary_and_missing_counters_across_identity_changing_replays_settle_once_over_http",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let message_only =
        |event_id: &str, input: Option<u64>, output: Option<u64>, cost: Option<u64>| {
            FakeUsageEvent::partial_step("msg_shared", input, output, cost)
                .with_format(FakeUsageEventFormat::SessionStepEnded)
                .with_event_id(event_id)
        };
    let linked_with = |part_id: &str,
                       event_id: &str,
                       input: Option<u64>,
                       output: Option<u64>,
                       cost: Option<u64>| {
        FakeUsageEvent::partial_step("msg_shared", input, output, cost)
            .with_format(FakeUsageEventFormat::StepFinish)
            .with_part_id(part_id)
            .with_event_id(event_id)
    };
    let part_only = |part_id: &str,
                     event_id: &str,
                     input: Option<u64>,
                     output: Option<u64>,
                     cost: Option<u64>| {
        let mut event = FakeUsageEvent::partial_step("ignored", input, output, cost)
            .with_format(FakeUsageEventFormat::StepFinish)
            .with_part_id(part_id)
            .with_event_id(event_id);
        event.message_id = None;
        event
    };
    let without_identity =
        |event_id: &str, input: Option<u64>, output: Option<u64>, cost: Option<u64>| {
            let mut event = FakeUsageEvent::partial_step("ignored", input, output, cost)
                .with_format(FakeUsageEventFormat::SessionStepEnded)
                .with_event_id(event_id);
            event.message_id = None;
            event
        };
    let scenarios = [
        (
            "linked-comp",
            linked_with("prt_shared_a", "evt_a", Some(70), Some(10), None),
            without_identity("evt_a", None, None, Some(15)),
        ),
        (
            "msgpart-comp",
            message_only("evt_a", Some(70), Some(10), None),
            part_only("prt_shared_a", "evt_a", None, None, Some(15)),
        ),
        (
            "missing-replay",
            linked_with("prt_shared_a", "evt_a", Some(70), Some(10), Some(15)),
            without_identity("evt_a", None, None, None),
        ),
    ];
    for (scenario_label, with_identity, without) in scenarios {
        let part_b_with = linked_with("prt_shared_b", "evt_b", Some(70), Some(10), Some(15));
        let part_b_without = without_identity("evt_b", Some(70), Some(10), Some(15));
        for identity_first in [true, false] {
            for part_a_first in [true, false] {
                for (stats_label, stats_error_status, stats_missing_usage_fields) in
                    [("error", Some(500), false), ("missing", None, true)]
                {
                    let label = format!(
                        "s02-idc-{scenario_label}-{}-{}-{stats_label}",
                        if identity_first {
                            "withfirst"
                        } else {
                            "withoutfirst"
                        },
                        if part_a_first {
                            "apartsfirst"
                        } else {
                            "bpartsfirst"
                        }
                    );
                    // One event id changes identity across replays with complementary or missing
                    // counters while a distinct step-finish part shares the same message id.
                    // Final statistics fail or omit usage fields, so HTTP/SSE streamed fallback is
                    // the only source; PostgreSQL must settle exactly 140/20/30 once (plus the
                    // reviewer's 30/10/0) across both delivery orders and duplicate result
                    // delivery.
                    let mut a_events = if identity_first {
                        vec![with_identity.clone(), without.clone()]
                    } else {
                        vec![without.clone(), with_identity.clone()]
                    };
                    let mut b_events = if identity_first {
                        vec![part_b_with.clone(), part_b_without.clone()]
                    } else {
                        vec![part_b_without.clone(), part_b_with.clone()]
                    };
                    let events = if part_a_first {
                        a_events.extend(b_events);
                        a_events
                    } else {
                        b_events.extend(a_events);
                        b_events
                    };
                    assert_agent_usage_http_sse_settles_once(
                        pool,
                        &app,
                        &label,
                        &label,
                        stats_error_status,
                        stats_missing_usage_fields,
                        true,
                        true,
                        events,
                    )
                    .await;
                }
            }
        }
    }
}

struct PollCase {
    event_label: &'static str,
    slug: &'static str,
    agent_config: FakeServerConfig,
    expected_input: u64,
    expected_output: u64,
    expected_cost: Option<u64>,
    expected_cost_known: bool,
    expected_tokens_known: bool,
}

#[tokio::test]
async fn polled_usage_amounts_and_flags_persist_once_when_final_stats_unavailable() {
    let Some(db) = migrated_test_db_or_skip(
        "polled_usage_amounts_and_flags_persist_once_when_final_stats_unavailable",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let cases = vec![
        PollCase {
            event_label: "poll-idle-complete-final-error",
            slug: "s02-e2e-poll-complete",
            agent_config: FakeServerConfig {
                summary: "Implemented the change.".to_owned(),
                reported_model_provider: "deepseek".to_owned(),
                reported_model_id: "deepseek-flash".to_owned(),
                input_tokens: 140,
                output_tokens: 20,
                cost_micros: 30.0,
                stats_error_status: Some(500),
                stats_error_from_call: Some(1),
                ..FakeServerConfig::default()
            },
            expected_input: 140,
            expected_output: 20,
            expected_cost: Some(30),
            expected_cost_known: true,
            expected_tokens_known: true,
        },
        PollCase {
            event_label: "poll-idle-missing-cost-final-error",
            slug: "s02-e2e-poll-missing-cost",
            agent_config: FakeServerConfig {
                summary: "Implemented the change.".to_owned(),
                reported_model_provider: "deepseek".to_owned(),
                reported_model_id: "deepseek-flash".to_owned(),
                input_tokens: 140,
                output_tokens: 20,
                stats_missing_cost: true,
                stats_error_status: Some(500),
                stats_error_from_call: Some(1),
                ..FakeServerConfig::default()
            },
            expected_input: 140,
            expected_output: 20,
            expected_cost: None,
            expected_cost_known: false,
            expected_tokens_known: true,
        },
        PollCase {
            event_label: "poll-busy-partial-final-missing-usage",
            slug: "s02-e2e-poll-busy-partial",
            agent_config: FakeServerConfig {
                summary: "Implemented the change.".to_owned(),
                reported_model_provider: "deepseek".to_owned(),
                reported_model_id: "deepseek-flash".to_owned(),
                poll_busy_polls: 1,
                poll_input_tokens: Some(140),
                poll_output_tokens: Some(20),
                poll_cost_micros: None,
                stats_missing_usage_fields: true,
                ..FakeServerConfig::default()
            },
            expected_input: 140,
            expected_output: 20,
            expected_cost: None,
            expected_cost_known: false,
            expected_tokens_known: true,
        },
    ];
    for case in cases {
        assert_agent_usage_http_scenario(
            pool,
            &app,
            AgentUsageScenario {
                event_label: case.event_label,
                slug: case.slug,
                event_mode: EventMode::Poll,
                agent_config: case.agent_config,
                expected_input: case.expected_input,
                expected_output: case.expected_output,
                expected_cost: case.expected_cost,
                expected_cost_known: case.expected_cost_known,
                expected_tokens_known: case.expected_tokens_known,
            },
        )
        .await;
    }
}

#[tokio::test]
async fn micro_unit_streamed_event_usage_persists_amounts_and_flags_once_without_final_stats() {
    let Some(db) = migrated_test_db_or_skip(
        "micro_unit_streamed_event_usage_persists_amounts_and_flags_once_without_final_stats",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    for (label, format, with_unreported_step, stats_error, stats_missing_usage, cost_known) in [
        (
            "micros-step-finish-incomplete",
            FakeUsageEventFormat::StepFinish,
            true,
            Some(500),
            false,
            false,
        ),
        (
            "micros-step-ended-incomplete",
            FakeUsageEventFormat::SessionStepEnded,
            true,
            None,
            true,
            false,
        ),
        (
            "micros-step-finish-complete",
            FakeUsageEventFormat::StepFinish,
            false,
            None,
            true,
            true,
        ),
        (
            "micros-step-ended-complete",
            FakeUsageEventFormat::SessionStepEnded,
            false,
            Some(500),
            false,
            true,
        ),
    ] {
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
        let agent_config = FakeServerConfig {
            summary: "Implemented the change.".to_owned(),
            reported_model_provider: "deepseek".to_owned(),
            reported_model_id: "deepseek-flash".to_owned(),
            stats_error_status: stats_error,
            stats_missing_usage_fields: stats_missing_usage,
            usage_events,
            ..FakeServerConfig::default()
        };
        let slug = format!("s02-e2e-{label}");
        assert_agent_usage_http_scenario(
            pool,
            &app,
            AgentUsageScenario {
                event_label: label,
                slug: &slug,
                event_mode: EventMode::Sse,
                agent_config,
                expected_input: 140,
                expected_output: 20,
                expected_cost: Some(30),
                expected_cost_known: cost_known,
                expected_tokens_known: cost_known,
            },
        )
        .await;
    }
}

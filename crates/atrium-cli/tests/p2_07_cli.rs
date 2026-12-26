//! P2-07 CLI near-e2e test: spawns the real `atrium-cli` binary against a real server + Postgres
//! and asserts persisted server state, redacted errors and that secrets never appear in output.

#![allow(clippy::too_many_lines)]

use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Arc;
use std::time::Duration;

use atrium_server::AppState;
use atrium_server::artifacts::{ArtifactConfig, ArtifactStore};
use atrium_server::auth::{AuthConfig, PasswordHasher, SystemClock};
use atrium_server::build_router;
use atrium_server::config::{DATABASE_URL_ENV, ServerConfig};
use atrium_server::queue::{
    AppendWorkerEventsRequest, ClaimContext, CommandKind, QueueService, UpdateRunInput,
    WorkerEventInput,
};
use serde_json::{Value, json};
use sqlx::postgres::PgPoolOptions;
use sqlx::{PgPool, migrate::MigrateError};
use time::OffsetDateTime;
use url::Url;
use uuid::Uuid;

const PASSWORD: &str = "TEST_P207_Cli_Password!Value";

struct TestDatabase {
    admin_url: String,
    db_name: String,
    url: String,
    pool: PgPool,
}

impl TestDatabase {
    async fn create_migrated() -> Result<Self, String> {
        let admin_url = [
            env::var("TEST_DATABASE_URL").ok(),
            env::var("DATABASE_URL").ok(),
        ]
        .into_iter()
        .flatten()
        .map(|value| value.trim().to_owned())
        .find(|value| !value.is_empty())
        .ok_or_else(|| "SKIP: no TEST_DATABASE_URL/DATABASE_URL".to_owned())?;
        let db_name = format!("atrium_cli_test_{}", Uuid::now_v7().simple());
        let mut url = Url::parse(&admin_url).map_err(|_| "invalid database url".to_owned())?;
        url.set_path(&format!("/{db_name}"));
        let admin_pool = PgPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(Duration::from_secs(5))
            .connect(&admin_url)
            .await
            .map_err(|error| format!("connect admin failed: {error}"))?;
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "CREATE DATABASE \"{db_name}\""
        )))
        .execute(&admin_pool)
        .await
        .map_err(|error| format!("create database failed: {error}"))?;
        admin_pool.close().await;
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .acquire_timeout(Duration::from_secs(5))
            .connect(url.as_str())
            .await
            .map_err(|error| format!("connect test db failed: {error}"))?;
        atrium_server::db::migrations::run(&pool)
            .await
            .map_err(|error: MigrateError| format!("migrate failed: {error}"))?;
        Ok(Self {
            admin_url,
            db_name,
            url: url.to_string(),
            pool,
        })
    }

    async fn cleanup(self) {
        self.pool.close().await;
        if let Ok(admin_pool) = PgPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(Duration::from_secs(5))
            .connect(&self.admin_url)
            .await
        {
            let drop_sql = format!("DROP DATABASE IF EXISTS \"{}\" WITH (FORCE)", self.db_name);
            let _ = sqlx::query(sqlx::AssertSqlSafe(drop_sql))
                .execute(&admin_pool)
                .await;
            admin_pool.close().await;
        }
    }
}

struct CliResult {
    status: Option<i32>,
    stdout: String,
    stderr: String,
}

impl CliResult {
    fn success(&self) -> bool {
        self.status == Some(0)
    }

    fn json(&self) -> Value {
        serde_json::from_str(&self.stdout).unwrap_or_else(|_| {
            panic!(
                "stdout is not JSON: stdout={} stderr={}",
                self.stdout, self.stderr
            )
        })
    }
}

fn cli_binary() -> &'static str {
    env!("CARGO_BIN_EXE_atrium-cli")
}

fn run_cli(args: &[&str], envs: &[(&str, &str)], stdin: Option<&str>) -> CliResult {
    let mut command = Command::new(cli_binary());
    command
        .args(args)
        .env_remove("ATRIUM_TOKEN")
        .env_remove("ATRIUM_TOKEN_FILE")
        .env_remove("ATRIUM_SERVER_URL")
        .env_remove("ATRIUM_PASSWORD")
        .env_remove("ATRIUM_BOOTSTRAP_PASSWORD")
        .env_remove("DATABASE_URL")
        .env_remove("TEST_DATABASE_URL")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (name, value) in envs {
        command.env(name, value);
    }
    if stdin.is_some() {
        command.stdin(Stdio::piped());
    } else {
        command.stdin(Stdio::null());
    }
    let mut child = command.spawn().expect("spawn atrium-cli");
    if let Some(input) = stdin {
        use std::io::Write as _;
        child
            .stdin
            .as_mut()
            .expect("stdin")
            .write_all(input.as_bytes())
            .expect("write stdin");
    }
    let Output {
        status,
        stdout,
        stderr,
    } = child.wait_with_output().expect("wait atrium-cli");
    CliResult {
        status: status.code(),
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
    }
}

fn write_temp(prefix: &str, bytes: &[u8]) -> PathBuf {
    let path = env::temp_dir().join(format!("{prefix}-{}", Uuid::now_v7()));
    std::fs::write(&path, bytes).expect("write temp file");
    path
}

fn remove_if_exists(path: &Path) {
    let _ = std::fs::remove_file(path);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn verifier_uses_the_deployed_commit_and_demands_the_whole_local_history() {
    use axum::{
        Json, Router,
        http::HeaderMap,
        routing::{get, post},
    };
    let project = Uuid::now_v7();
    let task = Uuid::now_v7();
    let version = Uuid::now_v7();
    let deployment = Uuid::now_v7();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let service = json!({"environment":"alpha","operation":"ledger.read","import":false});
    let queue = json!({"items":[{"task_id":task,"version":version,"revision":3,"reason":"goal_external_dependency",
        "build_commit":"b".repeat(40),"required_commits":["a".repeat(40)],
        "checks":[{"key":"read","service":service,"fresh":false,"current":false,
            "deployment_id":deployment,"deployment_commit":"c".repeat(40)}]}]});
    let (sender, mut reports) = tokio::sync::mpsc::unbounded_channel::<Value>();
    let mut app = Router::new()
        .route(
            &format!("/api/v1/projects/{project}/acceptance"),
            get(move || async move { Json(queue) }),
        )
        .route(
            &format!("/api/v1/tasks/{task}/acceptance"),
            post(move |Json(report): Json<Value>| async move {
                sender.send(report).unwrap();
                Json(json!({"status":"blocked","revision":4}))
            }),
        );
    for (name, commit, history) in [
        ("old", "b", vec!["a".repeat(40)]),
        ("missing", "c", vec!["a".repeat(40)]),
        ("complete", "c", vec!["a".repeat(40), "b".repeat(40)]),
    ] {
        app=app.route(&format!("/{name}"),get(move |headers:HeaderMap| async move {
            assert!(!headers.contains_key("authorization"));
            Json(json!({"result":"passed","value":2,"deployment_id":deployment,"build_commit":commit.repeat(40),
                "data_at_ms":OffsetDateTime::now_utc().unix_timestamp_nanos()/1_000_000,"included_commits":history}))
        }));
    }
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    for (name, expected) in [
        ("old", "stale"),
        ("missing", "stale"),
        ("complete", "passed"),
    ] {
        let config=write_temp("push-verifier",json!({"project":project,"checks":[
            {"version":version,"key":"read","service":service,"target":format!("{base}/{name}"),"expected":2}
        ]}).to_string().as_bytes());
        let result = run_cli(
            &[
                "--json",
                "--server",
                &base,
                "acceptance",
                "verify",
                "--config",
                config.to_str().unwrap(),
            ],
            &[("ATRIUM_TOKEN", "fixture-only")],
            None,
        );
        remove_if_exists(&config);
        assert!(result.success(), "{}", result.stderr);
        let report = reports.try_recv().unwrap();
        assert_eq!(report["result"], expected, "{name}");
        assert_eq!(report["deployment_id"], json!(deployment));
        assert_eq!(report["build_commit"], "c".repeat(40));
        assert_eq!(
            report["included_commits"],
            json!(["a".repeat(40), "b".repeat(40)])
        );
    }
    server.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cli_prototype_seeds_and_drives_api_without_leaking_secrets() {
    let db = match TestDatabase::create_migrated().await {
        Ok(db) => db,
        Err(message) if message.starts_with("SKIP") => {
            eprintln!("{message}");
            return;
        }
        Err(message) => panic!("{message}"),
    };
    let artifact_root = env::temp_dir().join(format!("atrium-cli-artifacts-{}", Uuid::now_v7()));
    let config =
        ServerConfig::from_lookup(|name| (name == DATABASE_URL_ENV).then(|| db.url.clone()))
            .expect("config");
    let auth_config =
        AuthConfig::from_server_config(&config).with_password_hasher(PasswordHasher::testing());
    let state = AppState::with_auth(db.pool.clone(), config, auth_config, Arc::new(SystemClock))
        .with_artifact_store(ArtifactStore::new(ArtifactConfig::new(
            artifact_root.clone(),
            4096,
        )));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, build_router(state)).await;
    });
    let base_url = format!("http://{addr}");

    // Help works without touching the network or credentials.
    let help = run_cli(&["--help"], &[], None);
    assert!(help.success(), "stderr: {}", help.stderr);
    assert!(help.stdout.contains("project create"));
    assert!(help.stdout.contains("bootstrap-owner"));
    assert!(help.stdout.contains("--password-stdin"));

    // Reject secrets on the command line.
    let rejected_token = run_cli(&["--token", "SUPER_SECRET_ARGV", "health"], &[], None);
    assert_eq!(rejected_token.status, Some(2));
    assert!(!rejected_token.stderr.contains("SUPER_SECRET_ARGV"));

    // Local owner bootstrap via shared library entry.
    let bootstrap = run_cli(
        &[
            "--json",
            "bootstrap-owner",
            "--email",
            "cli-owner@example.test",
            "--name",
            "CLI Owner",
            "--password-env",
            "CLI_BOOTSTRAP_PW",
        ],
        &[
            ("DATABASE_URL", db.url.as_str()),
            ("CLI_BOOTSTRAP_PW", PASSWORD),
        ],
        None,
    );
    assert!(bootstrap.success(), "stderr: {}", bootstrap.stderr);
    let owner_view = bootstrap.json();
    let owner_id = owner_view["id"].as_str().expect("owner id").to_owned();
    assert_eq!(owner_view["email"], "cli-owner@example.test");
    assert_eq!(owner_view["global_role"], "owner");
    assert!(!bootstrap.stdout.contains(PASSWORD));
    assert!(!bootstrap.stderr.contains(PASSWORD));

    // Seed a project owned by the bootstrapped owner, then login through the server with
    // transient CSRF cookies and create a PAT written to an owner-only token file.
    let token_file = write_temp("atrium-cli-token", b"");
    let token_file_string = token_file.to_string_lossy().into_owned();
    let project_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, default_branch, created_by) \
         VALUES ($1, 'CLI Project', 'cli-project', 'dev', $2)",
    )
    .bind(project_id)
    .bind(Uuid::parse_str(&owner_id).unwrap())
    .execute(&db.pool)
    .await
    .expect("seed project");
    let project_id_string = project_id.to_string();
    let token_create = run_cli(
        &[
            "--json",
            "--server",
            &base_url,
            "token",
            "create",
            "--name",
            "cli-pat",
            "--scopes",
            "project:read,project:write,task:read,task:write,task:queue,run:read,run:cancel,artifact:read,artifact:write,events:read,task:review",
            "--projects",
            &project_id_string,
            "--login-email",
            "cli-owner@example.test",
            "--password-env",
            "CLI_LOGIN_PW",
            "--output-token-file",
            &token_file_string,
        ],
        &[("CLI_LOGIN_PW", PASSWORD)],
        None,
    );
    assert!(token_create.success(), "stderr: {}", token_create.stderr);
    let created_token_view = token_create.json();
    let pat = std::fs::read_to_string(&token_file)
        .expect("read token file")
        .trim()
        .to_owned();
    assert!(pat.starts_with("atr_pat_"), "token file holds PAT");
    assert_eq!(created_token_view["pat"]["name"], "cli-pat");
    assert!(
        !token_create.stdout.contains(&pat),
        "plaintext token must stay in token file mode"
    );
    assert!(!token_create.stdout.contains(PASSWORD));
    assert!(!token_create.stderr.contains(&pat));
    let base_args = [
        "--server",
        base_url.as_str(),
        "--token-file",
        token_file_string.as_str(),
    ];

    // Health endpoints without auth.
    let health_live = run_cli(
        &["--server", &base_url, "--json", "health", "--live"],
        &[],
        None,
    );
    assert!(health_live.success(), "stderr: {}", health_live.stderr);
    assert_eq!(health_live.json(), json!({"status": "ok"}));
    let health_ready = run_cli(&["--server", &base_url, "--json", "health"], &[], None);
    assert!(health_ready.success(), "stderr: {}", health_ready.stderr);
    assert_eq!(health_ready.json(), json!({"status": "ready"}));

    // Project list/show.
    let project_list = run_cli(
        &[
            base_args[0],
            base_args[1],
            base_args[2],
            base_args[3],
            "--json",
            "project",
            "list",
        ],
        &[],
        None,
    );
    assert!(project_list.success(), "stderr: {}", project_list.stderr);
    let list_json = project_list.json();
    assert_eq!(list_json["items"][0]["id"], project_id_string);
    assert!(!project_list.stdout.contains(&pat));
    let control = |command: &[&str]| {
        let args = [base_args.as_slice(), &["--json"], command].concat();
        let result = run_cli(&args, &[], None);
        assert!(!result.stdout.contains(&pat) && !result.stderr.contains(&pat));
        result
    };
    let check = control(&["mcp", "check", &project_id_string]);
    assert!(check.success(), "{}", check.stderr);
    assert_eq!(check.json()["project_id"], project_id_string);
    assert_eq!(check.json()["protocol"], "2025-06-18");
    let limits = control(&["budget", "show", &project_id_string]);
    assert!(limits.success(), "{}", limits.stderr);
    assert_eq!(limits.json()["project_id"], project_id_string);
    let budget_rev = limits.json()["revision"].to_string();
    let daily = [
        "budget",
        "set-daily-tokens",
        &project_id_string,
        "900000",
        "--expected-revision",
        &budget_rev,
    ];
    let saved = control(&daily);
    assert!(saved.success(), "{}", saved.stderr);
    assert_eq!(
        control(&["budget", "show", &project_id_string]).json()["daily"]["limit_tokens"],
        900_000
    );
    assert!(!control(&daily).success());
    let show = || control(&["loop", "show", &project_id_string]).json();
    let apply = |action: &str, rev: &Value| {
        control(&[
            "loop",
            action,
            &project_id_string,
            "--expected-revision",
            &rev.to_string(),
        ])
    };
    let active = apply("resume", &show()["revision"]);
    assert!(active.success(), "{}", active.stderr);
    let revision = &active.json()["revision"];
    assert!(apply("pause", revision).success());
    assert_eq!(show()["state"], "paused");
    assert!(!apply("resume", revision).success());
    assert_eq!(show()["state"], "paused");
    assert!(apply("resume", &show()["revision"]).success());
    assert_eq!(show()["state"], "active");
    let project_show = run_cli(
        &[
            base_args[0],
            base_args[1],
            base_args[2],
            base_args[3],
            "--json",
            "project",
            "show",
            &project_id_string,
        ],
        &[],
        None,
    );
    assert!(project_show.success(), "stderr: {}", project_show.stderr);
    assert_eq!(project_show.json()["slug"], "cli-project");

    // Task create/list/show/queue.
    let task_create = run_cli(
        &[
            base_args[0],
            base_args[1],
            base_args[2],
            base_args[3],
            "--json",
            "task",
            "create",
            "--project",
            &project_id_string,
            "--title",
            "CLI task",
            "--description",
            "created by CLI",
            "--priority",
            "4",
        ],
        &[],
        None,
    );
    assert!(task_create.success(), "stderr: {}", task_create.stderr);
    let task_json = task_create.json();
    let task_id = task_json["id"].as_str().expect("task id").to_owned();
    assert_eq!(task_json["status"], "backlog");
    assert_eq!(task_json["title"], "CLI task");
    let task_list = run_cli(
        &[
            base_args[0],
            base_args[1],
            base_args[2],
            base_args[3],
            "--json",
            "task",
            "list",
            "--project",
            &project_id_string,
        ],
        &[],
        None,
    );
    assert!(task_list.success(), "stderr: {}", task_list.stderr);
    assert_eq!(task_list.json()["items"][0]["id"], task_id);
    let task_show = run_cli(
        &[
            base_args[0],
            base_args[1],
            base_args[2],
            base_args[3],
            "--json",
            "task",
            "show",
            &task_id,
        ],
        &[],
        None,
    );
    assert!(task_show.success(), "stderr: {}", task_show.stderr);
    assert_eq!(task_show.json()["title"], "CLI task");
    let task_queue = run_cli(
        &[
            base_args[0],
            base_args[1],
            base_args[2],
            base_args[3],
            "--json",
            "task",
            "queue",
            &task_id,
        ],
        &[],
        None,
    );
    assert!(task_queue.success(), "stderr: {}", task_queue.stderr);
    assert_eq!(task_queue.json()["task"]["status"], "ready");
    let task_uuid = Uuid::parse_str(&task_id).unwrap();
    let stored_status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id = $1")
        .bind(task_uuid)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(stored_status, "ready");
    let command_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND status = 'queued'",
    )
    .bind(task_uuid)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(command_count, 1);

    // Claim the queued command to create a run with evidence and worker events.
    let worker_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO workers (id, worker_key, name, status, last_heartbeat_at) \
         VALUES ($1, 'cli-worker', 'CLI Test Worker', 'idle', now())",
    )
    .bind(worker_id)
    .execute(&db.pool)
    .await
    .unwrap();
    let service = QueueService::new(db.pool.clone());
    let claimed = service
        .claim_next(&ClaimContext {
            worker_id,
            allowed_project_ids: vec![project_id],
            supported_kinds: vec![CommandKind::RunTask, CommandKind::MergeRun],
            available_slots: 1,
            now: OffsetDateTime::now_utc(),
        })
        .await
        .unwrap()
        .expect("claimed");
    let run_id = claimed.run.clone().unwrap().id;
    let run_id_string = run_id.to_string();
    let running = service
        .transition_run(&atrium_server::queue::RunTransitionInput {
            run_id,
            expected_status: Some(atrium_core::RunStatus::Starting),
            expected_revision: None,
            to: atrium_core::RunStatus::Running,
            failure_reason: None,
            failure_feedback: None,
            failure_message: None,
            actor: atrium_server::queue::QueueActor::Worker(worker_id),
            now: OffsetDateTime::now_utc(),
        })
        .await
        .unwrap();
    service
        .update_run(&UpdateRunInput {
            run_id,
            expected_revision: Some(running.revision),
            branch_name: None,
            base_branch: None,
            base_commit: None,
            head_commit: None,
            merge_commit: None,
            verify_command: Some(Some("cargo test".to_owned())),
            verify_exit_code: Some(Some(0)),
            verify_output: Some(Some("ok password=CLI_RUN_SECRET".to_owned())),
            tokens_in: Some(10),
            tokens_out: Some(5),
            cost_usd: None,
            started_at: None,
            finished_at: None,
            actor: atrium_server::queue::QueueActor::Worker(worker_id),
            now: OffsetDateTime::now_utc(),
        })
        .await
        .unwrap();
    service
        .append_worker_events(&AppendWorkerEventsRequest {
            command_id: claimed.command.id,
            worker_id,
            lease_id: claimed.lease_id,
            lease_token: claimed.lease_token.clone(),
            events: vec![WorkerEventInput {
                worker_seq: 1,
                event_type: "run.log".to_owned(),
                occurred_at: OffsetDateTime::now_utc(),
                payload: json!({"line": "hello", "password": "CLI_EVENT_SECRET"}),
            }],
            now: OffsetDateTime::now_utc(),
        })
        .await
        .unwrap();

    // Run show/list/events/evidence via CLI.
    let run_show = run_cli(
        &[
            base_args[0],
            base_args[1],
            base_args[2],
            base_args[3],
            "--json",
            "run",
            "show",
            &run_id_string,
        ],
        &[],
        None,
    );
    assert!(run_show.success(), "stderr: {}", run_show.stderr);
    let run_json = run_show.json();
    assert_eq!(run_json["run"]["id"], run_id_string);
    assert_eq!(run_json["run"]["status"], "running");
    assert_eq!(run_json["run"]["verify_output"], "ok password=[REDACTED]");
    assert!(!run_show.stdout.contains("CLI_RUN_SECRET"));
    let run_evidence = run_cli(
        &[
            base_args[0],
            base_args[1],
            base_args[2],
            base_args[3],
            "--json",
            "run",
            "evidence",
            &run_id_string,
        ],
        &[],
        None,
    );
    assert!(run_evidence.success(), "stderr: {}", run_evidence.stderr);
    assert_eq!(run_evidence.json()["verify"]["passed"], true);
    let run_events = run_cli(
        &[
            base_args[0],
            base_args[1],
            base_args[2],
            base_args[3],
            "--json",
            "run",
            "events",
            &run_id_string,
        ],
        &[],
        None,
    );
    assert!(run_events.success(), "stderr: {}", run_events.stderr);
    assert!(run_events.stdout.contains("run.log"));
    assert!(!run_events.stdout.contains("CLI_EVENT_SECRET"));
    assert!(run_events.stdout.contains("[REDACTED]"));
    let run_list = run_cli(
        &[
            base_args[0],
            base_args[1],
            base_args[2],
            base_args[3],
            "--json",
            "run",
            "list",
            "--task",
            &task_id,
        ],
        &[],
        None,
    );
    assert!(run_list.success(), "stderr: {}", run_list.stderr);
    assert_eq!(run_list.json()["items"][0]["id"], run_id_string);

    // Artifact upload/download via CLI binary.
    let png = b"\x89PNG\r\n\x1a\ncli-artifact-payload".to_vec();
    let upload_path = write_temp("atrium-cli-upload", &png);
    let download_path = env::temp_dir().join(format!("atrium-cli-download-{}", Uuid::now_v7()));
    let upload_path_string = upload_path.to_string_lossy().into_owned();
    let download_path_string = download_path.to_string_lossy().into_owned();
    let upload = run_cli(
        &[
            base_args[0],
            base_args[1],
            base_args[2],
            base_args[3],
            "--json",
            "artifact",
            "upload",
            "--run",
            &run_id_string,
            "--file",
            &upload_path_string,
            "--kind",
            "screenshot",
        ],
        &[],
        None,
    );
    assert!(upload.success(), "stderr: {}", upload.stderr);
    let artifact_json = upload.json();
    let artifact_id = artifact_json["id"]
        .as_str()
        .expect("artifact id")
        .to_owned();
    assert_eq!(artifact_json["mime"], "image/png");
    assert_eq!(artifact_json["kind"], "screenshot");
    let download = run_cli(
        &[
            base_args[0],
            base_args[1],
            base_args[2],
            base_args[3],
            "--json",
            "artifact",
            "download",
            &artifact_id,
            "--output",
            &download_path_string,
        ],
        &[],
        None,
    );
    assert!(download.success(), "stderr: {}", download.stderr);
    assert_eq!(std::fs::read(&download_path).unwrap(), png);
    assert!(!upload.stdout.contains(&pat));
    assert!(!download.stdout.contains(&pat));
    let artifact_row: i64 = sqlx::query_scalar("SELECT count(*) FROM artifacts WHERE id = $1")
        .bind(Uuid::parse_str(&artifact_id).unwrap())
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(artifact_row, 1);

    // Review command reaches the P2-06 review endpoint: non-zero exit on a non-awaiting run,
    // typed redacted error, no decision written and no token echoed.
    let review = run_cli(
        &[
            base_args[0],
            base_args[1],
            base_args[2],
            base_args[3],
            "--json",
            "run",
            "review",
            &run_id_string,
            "reject",
            "--feedback",
            "needs work",
        ],
        &[],
        None,
    );
    assert_eq!(
        review.status,
        Some(4),
        "stdout={} stderr={}",
        review.stdout,
        review.stderr
    );
    assert!(
        review.stderr.contains("conflict"),
        "stderr={}",
        review.stderr
    );
    assert!(
        review.stderr.contains("Run is not awaiting review."),
        "stderr={}",
        review.stderr
    );
    assert!(!review.stdout.contains(&pat));
    assert!(!review.stderr.contains(&pat));
    let decisions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE run_id = $1")
            .bind(run_id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(decisions, 0);

    // Non-zero typed error on missing task and missing token; no token leakage.
    let missing_task = run_cli(
        &[
            base_args[0],
            base_args[1],
            base_args[2],
            base_args[3],
            "--json",
            "task",
            "show",
            "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
        ],
        &[],
        None,
    );
    assert_eq!(missing_task.status, Some(4));
    assert!(missing_task.stderr.contains("not_found"));
    assert!(!missing_task.stderr.contains(&pat));
    let missing_token = run_cli(&["--server", &base_url, "project", "list"], &[], None);
    assert_eq!(missing_token.status, Some(3));
    assert!(missing_token.stderr.contains("missing bearer token"));

    // Task cancel via CLI persists cancelled state.
    let task_cancel = run_cli(
        &[
            base_args[0],
            base_args[1],
            base_args[2],
            base_args[3],
            "--json",
            "task",
            "cancel",
            &task_id,
            "--reason",
            "cli cancel",
        ],
        &[],
        None,
    );
    assert!(task_cancel.success(), "stderr: {}", task_cancel.stderr);
    assert_eq!(task_cancel.json()["task"]["status"], "cancelled");
    let cancelled_status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id = $1")
        .bind(task_uuid)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(cancelled_status, "cancelled");
    check_acceptance_verifier(&db.pool, &base_url, project_id).await;

    server.abort();
    remove_if_exists(&token_file);
    remove_if_exists(&upload_path);
    remove_if_exists(&download_path);
    let _ = std::fs::remove_dir_all(&artifact_root);
    db.cleanup().await;
}

async fn check_acceptance_verifier(pool: &PgPool, base: &str, project: Uuid) {
    use axum::{
        Json, Router,
        http::{HeaderMap, StatusCode},
        routing::{get, post},
    };
    use std::sync::atomic::{AtomicUsize, Ordering};
    let task = Uuid::now_v7();
    let version = Uuid::now_v7();
    let env = Uuid::now_v7();
    let deploy = Uuid::now_v7();
    let commit = "b".repeat(40);
    let service = json!({"environment":"alpha","operation":"ledger.read","import":true});
    let checks = json!([
        {"key":"layout","source":"export","initial":"Saved","expected":"PDF","test":"Read it","owners":[]},
        {"key":"import","source":"import","initial":"Empty","expected":"Two","test":"Import twice","owners":[],"service":service}]);
    sqlx::query(
        "INSERT INTO tasks(id,project_id,title,status,needs_attention_reason,attempts_used)
        VALUES ($1,$2,'Test import and export','blocked','goal_external_dependency',1)",
    )
    .bind(task)
    .bind(project)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO goal_acceptance_plans(version,task_id,project_id,original,checks,children,created_at,
        build_commit,requested_at,requested_revision,required_commits)
        VALUES ($1,$2,$3,'{}',$4,'{}',now(),$5,now(),1,$6)")
        .bind(version).bind(task).bind(project).bind(checks).bind(&commit).bind(vec!["a".repeat(40)]).execute(pool).await.unwrap();
    sqlx::query(
        "INSERT INTO environments(id,project_id,name,slug,kind,provider_config)
         VALUES($1,$2,'Alpha','alpha','alpha','{\"provider\":\"fake\"}')",
    )
    .bind(env)
    .bind(project)
    .execute(pool)
    .await
    .unwrap();
    let handle = json!({"provider":"fake", "deployment_id":deploy, "environment_id":env,
                        "commit_sha":commit, "run_id":"cli-test-run", "dispatched":true});
    sqlx::query(
        "INSERT INTO environment_deployments
            (id,project_id,environment_id,source_type,commit_sha,confirmed_commit_sha,status,
             idempotency_key,provider_handle,provider_status)
         VALUES($1,$2,$3,'commit',$4,$4,'succeeded','acceptance-test',$5,'confirmed_success')",
    )
    .bind(deploy)
    .bind(project)
    .bind(env)
    .bind(&commit)
    .bind(&handle)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO environment_deployment_events
            (project_id,environment_id,deployment_id,event_type,actor_id,payload)
         VALUES($1,$2,$3,'provider_dispatched','system',
             jsonb_build_object('dispatch_identity', $4::jsonb || jsonb_build_object('version',1,'handle',$4)))",
    )
    .bind(project)
    .bind(env)
    .bind(deploy)
    .bind(handle)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("UPDATE environments SET current_deployment_id=$1 WHERE id=$2")
        .bind(deploy)
        .bind(env)
        .execute(pool)
        .await
        .unwrap();

    let file = write_temp("test-verifier", b"");
    let file_name = file.to_str().unwrap();
    let issued = run_cli(
        &[
            "--json",
            "--server",
            base,
            "token",
            "create",
            "--name",
            "test-verifier",
            "--scopes",
            "acceptance:verify",
            "--projects",
            &project.to_string(),
            "--login-email",
            "cli-owner@example.test",
            "--password-env",
            "CLI_LOGIN_PW",
            "--output-token-file",
            file_name,
        ],
        &[("CLI_LOGIN_PW", PASSWORD)],
        None,
    );
    assert!(issued.success(), "{}", issued.stderr);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let reads = Arc::new(AtomicUsize::new(0));
    let imports = Arc::new(AtomicUsize::new(0));
    let layout = reads.clone();
    let target = imports.clone();
    let writes = imports.clone();
    let source = Arc::new(AtomicUsize::new(0));
    let incorrect_imports = Arc::new(AtomicUsize::new(0));
    let incorrect_target = incorrect_imports.clone();
    let incorrect_sync = incorrect_imports.clone();
    let services=Router::new()
        .route("/layout",get(move |headers:HeaderMap| async move {
            assert!(!headers.contains_key("authorization"));
            layout.fetch_add(1,Ordering::SeqCst);
            Json(json!({"result":"passed","build_commit":"b".repeat(40),"included_commits":["a".repeat(40)],"value":"PDF"}))
        }))
        .route("/source",get(move |headers:HeaderMap| {
            let source=source.clone();
            async move {
                assert!(!headers.contains_key("authorization"));
                if source.fetch_add(1,Ordering::SeqCst)==0 {
                    return (StatusCode::SERVICE_UNAVAILABLE,Json(json!({"reason":"offline"})));
                }
                (StatusCode::OK, Json(json!({"result":"passed","data_at_ms":OffsetDateTime::now_utc().unix_timestamp_nanos()/1_000_000,
                    "records":["private-id-one","private-id-two"]})))
            }
        }))
        .route("/target",get(move || {
            let target=target.clone();
            async move {
                let values=if target.load(Ordering::SeqCst)>0 {vec!["private-id-two","private-id-one"]} else {vec![]};
                Json(json!({"result":"passed","deployment_id":deploy,"build_commit":"b".repeat(40),"included_commits":["a".repeat(40)],"records":values}))
            }
        }))
        .route("/sync",post(move |headers:HeaderMap| {
            let writes=writes.clone();
            async move {
                assert!(!headers.contains_key("authorization"));
                assert!(headers.contains_key("idempotency-key"));
                writes.fetch_add(1,Ordering::SeqCst);
                StatusCode::NO_CONTENT
            }
        }))
        .route("/seeded",get(move || async move {
            Json(json!({"result":"passed","deployment_id":deploy,"build_commit":"b".repeat(40),
                "records":["private-id-one","private-id-two"]}))
        }))
        .route("/changed",get(move || async move {
            Json(json!({"result":"passed","deployment_id":Uuid::now_v7(),"build_commit":"b".repeat(40),
                "records":[]}))
        }))
        .route("/skipped",get(move || async move {
            Json(json!({"result":"skipped","value":"PDF","build_commit":"b".repeat(40)}))
        }))
        .route("/sql-error",get(move || async move {
            (StatusCode::INTERNAL_SERVER_ERROR,"SQL syntax error: private-id")
        }))
        .route("/denied",get(|| async { StatusCode::FORBIDDEN }))
        .route("/incorrect",get(move || {
            let count=incorrect_target.clone();
            async move {
                let values=if count.load(Ordering::SeqCst)>0 {vec!["private-id-one","wrong-value"]} else {vec![]};
                Json(json!({"result":"passed","deployment_id":deploy,"build_commit":"b".repeat(40),"records":values}))
            }
        }))
        .route("/incorrect-sync",post(move || {
            let count=incorrect_sync.clone();
            async move {
                count.fetch_add(1,Ordering::SeqCst);
                StatusCode::NO_CONTENT
            }
        }))
        .route("/old-source",get(move || async move {
            Json(json!({"result":"passed","data_at_ms":1,"records":["private-id-one"]}))
        }))
        .route("/empty",get(move || async move {
            Json(json!({"result":"passed","deployment_id":deploy,"build_commit":"b".repeat(40),"records":[]}))
        }));
    let probe = tokio::spawn(async move { axum::serve(listener, services).await.unwrap() });
    let config=write_temp("test-acceptance",json!({"project":project,"checks":[
        {"version":version,"key":"layout","target":format!("http://{addr}/layout"),"expected":"PDF"},
        {"version":version,"key":"import","service":service,"target":format!("http://{addr}/target"),
         "source":format!("http://{addr}/source"),"test_import":format!("http://{addr}/sync")}
    ]}).to_string().as_bytes());
    for (status, count) in [("blocked", 0), ("done", 2), ("done", 2)] {
        let run = run_cli(
            &[
                "--json",
                "--server",
                base,
                "--token-file",
                file_name,
                "acceptance",
                "verify",
                "--config",
                config.to_str().unwrap(),
            ],
            &[],
            None,
        );
        assert!(run.success(), "{}", run.stderr);
        assert!(!run.stdout.contains("private-id") && !run.stderr.contains("private-id"));
        let actual: (String, i32, i32) =
            sqlx::query_as("SELECT status,attempts_used,infra_attempts FROM tasks WHERE id=$1")
                .bind(task)
                .fetch_one(pool)
                .await
                .unwrap();
        assert_eq!(actual, (status.to_string(), 1, 0), "{}", run.stdout);
        assert_eq!(
            reads.load(Ordering::SeqCst),
            1,
            "preserve the successful local check"
        );
        assert_eq!(imports.load(Ordering::SeqCst), count);
    }
    let reports: Vec<(String, Value)> = sqlx::query_as(
        "SELECT outcome,observation FROM goal_acceptance_reports WHERE version=$1 ORDER BY id",
    )
    .bind(version)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(
        reports.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(),
        ["passed", "offline", "passed"]
    );
    assert_eq!(reports[2].1["matched_count"], 2);
    assert!(!reports[2].1.to_string().contains("private-id"));
    // Independent versions, each with a fresh allowance. Neither preloaded data,
    // a skipped assertion nor a mismatched deployment may trigger a write.
    let mut probes = Vec::new();
    let mut cases = Vec::new();
    for (endpoint, outcome, reason) in [
        ("seeded", "failed", "goal_check_failed"),
        ("sql-error", "failed", "goal_check_failed"),
        ("changed", "stale", "goal_external_dependency"),
        ("old-source", "stale", "goal_external_dependency"),
        ("skipped", "skipped", "goal_evidence_missing"),
        ("denied", "denied", "goal_external_dependency"),
        ("incorrect", "failed", "goal_check_failed"),
        ("unproven", "stale", "goal_external_dependency"),
        ("unapproved", "", "goal_external_dependency"),
    ] {
        let task = Uuid::now_v7();
        let version = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO tasks(id,project_id,title,status,needs_attention_reason,attempts_used)
                    VALUES ($1,$2,$3,'blocked','goal_external_dependency',1)",
        )
        .bind(task)
        .bind(project)
        .bind(endpoint)
        .execute(pool)
        .await
        .unwrap();
        let check = json!({"key":"verify","source":endpoint,"initial":"Empty","expected":"Two","test":"Reload","owners":[],"service":service});
        sqlx::query("INSERT INTO goal_acceptance_plans(version,task_id,project_id,original,checks,children,created_at,
            build_commit,requested_at,requested_revision,required_commits) VALUES ($1,$2,$3,'{}',$4,'{}',now(),$5,now(),1,$6)")
            .bind(version).bind(task).bind(project).bind(json!([check])).bind(&commit)
            .bind(if endpoint=="unproven" { vec!["a".repeat(40)] } else {vec![]})
            .execute(pool).await.unwrap();
        let (target, source, sync) = match endpoint {
            "old-source" => ("empty", endpoint, "sync"),
            "incorrect" => (endpoint, "source", "incorrect-sync"),
            "unproven" | "unapproved" => ("empty", "source", "sync"),
            _ => (endpoint, "source", "sync"),
        };
        let mut allowed = service.clone();
        if endpoint == "unapproved" {
            allowed["operation"] = json!("different.read");
        }
        probes.push(json!({"version":version,"key":"verify","service":allowed,"target":format!("http://{addr}/{target}"),
            "source":format!("http://{addr}/{source}"),"test_import":format!("http://{addr}/{sync}")}));
        cases.push((version, outcome, reason));
    }
    let negative = write_temp(
        "test-negative",
        json!({"project":project,"checks":probes})
            .to_string()
            .as_bytes(),
    );
    let verify = || {
        run_cli(
            &[
                "--json",
                "--server",
                base,
                "--token-file",
                file_name,
                "acceptance",
                "verify",
                "--config",
                negative.to_str().unwrap(),
            ],
            &[],
            None,
        )
    };
    let result = verify();
    assert!(result.success(), "{}", result.stderr);
    assert_eq!(result.json(), json!({"reported":8,"accepted":0}));
    assert!(!result.stdout.contains("private-id") && !result.stderr.contains("private-id"));
    for (version, outcome, reason) in cases {
        let saved: (String, String, i32, String, Value) = sqlx::query_as(
            "SELECT t.status,t.needs_attention_reason,t.attempts_used,COALESCE(r.outcome,''),COALESCE(r.observation,'{}')
             FROM tasks t JOIN goal_acceptance_plans a ON t.id=a.task_id
             LEFT JOIN goal_acceptance_reports r ON r.version=a.version WHERE a.version=$1",
        )
        .bind(version)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(
            (
                saved.0.as_str(),
                saved.1.as_str(),
                saved.2,
                saved.3.as_str()
            ),
            ("blocked", reason, 1, outcome)
        );
        assert!(!saved.4.to_string().contains("private-id"));
    }
    assert_eq!(
        verify().json(),
        json!({"reported":4,"accepted":0}),
        "retry only stale and denied probes"
    );
    sqlx::query("UPDATE personal_access_tokens SET revoked_at=now() WHERE name='test-verifier'")
        .execute(pool)
        .await
        .unwrap();
    assert!(!verify().success());
    assert_eq!(imports.load(Ordering::SeqCst), 2);
    assert_eq!(incorrect_imports.load(Ordering::SeqCst), 1);
    remove_if_exists(&negative);
    probe.abort();
    remove_if_exists(&file);
    remove_if_exists(&config);
}

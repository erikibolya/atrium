//! AT-S16.1 protected integration branch checkout sync over real PostgreSQL 17 migrations and an
//! isolated local Gitea HTTP server (real Reqwest transport, synthetic token, no live network).

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::unreadable_literal,
    clippy::missing_panics_doc,
    clippy::needless_pass_by_value
)]

#[path = "at_s16_1_protected_integration/credentials.rs"]
mod credentials;
#[path = "p7_03_support/mod.rs"]
mod p7_03_support;
#[path = "at_s16_1_protected_integration/push.rs"]
mod push;
#[path = "support/mod.rs"]
mod support;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use atrium_contracts::updates::{CheckoutSyncStatus, protected_integration_branch_name};
use atrium_server::environments::{
    EnvironmentProviderRegistry, MapSecretResolver, ReqwestHttpTransport,
};
use atrium_server::queue::QueueActor;
use atrium_server::updates::gitea_pr::{GiteaPullRequestClient, MAX_PULL_REQUEST_PAGES};
use atrium_server::updates::sync_jobs::{
    CheckoutSyncService, EVENT_PR_CREATED, EVENT_PR_MERGE_REJECTED, EVENT_PR_MERGED,
    EVENT_SYNC_COMPLETED, EVENT_SYNC_FAILED, EVENT_SYNC_RETRY_SCHEDULED,
    EnqueueCheckoutSyncRequest,
};
use axum::body::to_bytes;
use axum::extract::{Request as AxumRequest, State};
use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use p7_03_support::{
    TestApp, add_membership, bearer_headers, create_agent_token, login, seed_account, seed_project,
    seed_worker_at, send, send_json,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::OffsetDateTime;
use tokio::task::JoinHandle;
use uuid::Uuid;

use support::db::migrated_test_db_or_skip;

const GITEA_SECRET: &str = "TEST_ATS161_GITEA_SECRET_TOKEN_DO_NOT_PERSIST";
const SECRET_REF: &str = "secret://atrium/gitea-token";
const MERGE_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const MERGE_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const REMOTE_MERGE_A: &str = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
const REMOTE_MERGE_B: &str = "ffffffffffffffffffffffffffffffffffffffff";

fn now() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_800_000_000).expect("timestamp")
}

struct MockPull {
    number: u64,
    head_ref: String,
    head_sha: String,
    head_repo: Option<String>,
    base_ref: String,
    base_repo: Option<String>,
    merged: bool,
    closed: bool,
    merge_commit_sha: Option<String>,
    url: String,
}

impl MockPull {
    fn to_json(&self) -> Value {
        let mut head = json!({ "ref": self.head_ref, "sha": self.head_sha });
        if let Some(repository) = &self.head_repo {
            head["repo"] = json!({ "full_name": repository });
        }
        let mut base = json!({
            "ref": self.base_ref,
            "sha": "9999999999999999999999999999999999999999"
        });
        if let Some(repository) = &self.base_repo {
            base["repo"] = json!({ "full_name": repository });
        }
        json!({
            "number": self.number,
            "html_url": self.url,
            "state": if self.closed || self.merged { "closed" } else { "open" },
            "merged": self.merged,
            "merged_at": if self.merged { Some("2026-01-01T00:00:00Z") } else { None },
            "merge_commit_sha": self.merge_commit_sha,
            "head": head,
            "base": base,
        })
    }
}

#[derive(Default)]
struct GiteaState {
    base_url: String,
    repository: String,
    pulls: Vec<MockPull>,
    branch_heads: BTreeMap<String, String>,
    next_number: u64,
    reject_merge: bool,
    create_calls: u32,
    merge_calls: u32,
    merge_bodies: Vec<Value>,
    merge_pull_numbers: Vec<u64>,
    requests: Vec<(String, String, Value)>,
    max_page_size: Option<usize>,
    substitute_number: Option<u64>,
    expire_at: Option<(
        Method,
        Arc<atrium_server::auth::ManualClock>,
        OffsetDateTime,
    )>,
    push: push::Fixture,
}

struct MockGitea {
    base_url: String,
    state: Arc<Mutex<GiteaState>>,
    handle: JoinHandle<()>,
}

impl Drop for MockGitea {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

impl MockGitea {
    async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock gitea");
        let addr = listener.local_addr().expect("local addr");
        let base_url = format!("http://127.0.0.1:{}", addr.port());
        let state = Arc::new(Mutex::new(GiteaState {
            base_url: base_url.clone(),
            repository: "org/repo".to_owned(),
            next_number: 1,
            ..GiteaState::default()
        }));
        let router = axum::Router::new()
            .route("/api/v1/repos/{*path}", any(gitea_handler))
            .fallback(push::endpoint)
            .with_state(state.clone());
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        Self {
            base_url,
            state,
            handle,
        }
    }

    fn set_branch_head(&self, branch: &str, commit: &str) {
        self.state
            .lock()
            .expect("lock")
            .branch_heads
            .insert(branch.to_owned(), commit.to_owned());
    }

    fn seed_existing_pull(
        &self,
        head_ref: &str,
        head_sha: &str,
        base_ref: &str,
        merged: bool,
        merge_commit_sha: Option<&str>,
    ) -> u64 {
        let repository = self.state.lock().expect("lock").repository.clone();
        self.seed_existing_pull_with_repos(
            head_ref,
            head_sha,
            Some(&repository),
            base_ref,
            Some(&repository),
            merged,
            merge_commit_sha,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn seed_existing_pull_with_repos(
        &self,
        head_ref: &str,
        head_sha: &str,
        head_repo: Option<&str>,
        base_ref: &str,
        base_repo: Option<&str>,
        merged: bool,
        merge_commit_sha: Option<&str>,
    ) -> u64 {
        let mut state = self.state.lock().expect("lock");
        let number = state.next_number;
        state.next_number += 1;
        let url = format!("{}/org/repo/pulls/{number}", state.base_url);
        state.pulls.push(MockPull {
            number,
            head_ref: head_ref.to_owned(),
            head_sha: head_sha.to_owned(),
            head_repo: head_repo.map(str::to_owned),
            base_ref: base_ref.to_owned(),
            base_repo: base_repo.map(str::to_owned),
            merged,
            closed: merged,
            merge_commit_sha: merge_commit_sha.map(str::to_owned),
            url,
        });
        number
    }

    fn mark_merged(&self, number: u64, merge_commit_sha: &str) {
        let mut state = self.state.lock().expect("lock");
        let pull = state
            .pulls
            .iter_mut()
            .find(|pull| pull.number == number)
            .expect("pull");
        pull.merged = true;
        pull.closed = true;
        pull.merge_commit_sha = Some(merge_commit_sha.to_owned());
    }

    fn pull_count(&self) -> usize {
        self.state.lock().expect("lock").pulls.len()
    }

    fn create_calls(&self) -> u32 {
        self.state.lock().expect("lock").create_calls
    }

    fn merge_calls(&self) -> u32 {
        self.state.lock().expect("lock").merge_calls
    }

    fn merge_bodies(&self) -> Vec<Value> {
        self.state.lock().expect("lock").merge_bodies.clone()
    }

    fn merge_pull_numbers(&self) -> Vec<u64> {
        self.state.lock().expect("lock").merge_pull_numbers.clone()
    }

    fn request_count(&self) -> usize {
        self.state.lock().expect("lock").requests.len()
    }

    fn set_max_page_size(&self, size: usize) {
        self.state.lock().expect("lock").max_page_size = Some(size);
    }

    fn recorded_payloads(&self) -> String {
        let state = self.state.lock().expect("lock");
        serde_json::to_string(&state.requests).unwrap_or_default()
            + &serde_json::to_string(&state.merge_bodies).unwrap_or_default()
    }
}

fn status_json(status: StatusCode, value: Value) -> Response {
    (status, axum::Json(value)).into_response()
}

async fn gitea_handler(
    State(state): State<Arc<Mutex<GiteaState>>>,
    request: AxumRequest,
) -> Response {
    let method = request.method().clone();
    let uri = request.uri().to_string();
    let path = request.uri().path().to_owned();
    let auth = request
        .headers()
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let bytes = to_bytes(request.into_body(), 1024 * 1024)
        .await
        .unwrap_or_default();
    let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    let mut state = state.lock().expect("lock");
    let observing =
        path.starts_with("/api/v1/repos/org/repo/actions/") || path.ends_with("/branches/dev");
    let expected = if observing {
        push::READ_TOKEN
    } else {
        GITEA_SECRET
    };
    if auth.as_deref() != Some(&format!("token {expected}")) {
        return status_json(StatusCode::UNAUTHORIZED, json!({"message": "unauthorized"}));
    }
    state
        .requests
        .push((method.to_string(), uri.clone(), body.clone()));
    if let Some((on, clock, time)) = &state.expire_at
        && *on == method
    {
        clock.set(*time);
        state.expire_at = None;
    }
    if observing {
        return push::gitea(&mut state, &method, &path, &uri);
    }
    let Some(rest) = path.strip_prefix("/api/v1/repos/") else {
        return status_json(StatusCode::NOT_FOUND, json!({"message": "not found"}));
    };
    let Some(pulls_at) = rest.find("/pulls") else {
        return status_json(StatusCode::NOT_FOUND, json!({"message": "not found"}));
    };
    let repository = &rest[..pulls_at];
    if repository != state.repository {
        return status_json(StatusCode::NOT_FOUND, json!({"message": "repo not found"}));
    }
    let suffix = &rest[pulls_at + "/pulls".len()..];
    match (method, suffix) {
        (Method::GET, "") => {
            let query = uri.split_once('?').map_or("", |(_, query)| query);
            let param = |key: &str| -> Option<usize> {
                query.split('&').find_map(|pair| {
                    let (name, value) = pair.split_once('=')?;
                    (name == key).then(|| value.parse::<usize>().ok()).flatten()
                })
            };
            let page = param("page").unwrap_or(1).max(1);
            let requested = param("limit").unwrap_or(50).max(1);
            let effective = state
                .max_page_size
                .map_or(requested, |cap| cap.min(requested));
            let start = (page - 1).saturating_mul(effective);
            let items: Vec<Value> = state
                .pulls
                .iter()
                .skip(start)
                .take(effective)
                .map(MockPull::to_json)
                .collect();
            status_json(StatusCode::OK, Value::Array(items))
        }
        (Method::POST, "") => {
            state.create_calls += 1;
            let head_ref = body
                .get("head")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let base_ref = body
                .get("base")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            if state.pulls.iter().any(|pull| {
                pull.head_ref == head_ref
                    && pull.base_ref == base_ref
                    && pull.head_repo.as_deref() == Some(state.repository.as_str())
            }) {
                return status_json(
                    StatusCode::CONFLICT,
                    json!({"message": "pull request already exists"}),
                );
            }
            let Some(head_sha) = state.branch_heads.get(&head_ref).cloned() else {
                return status_json(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    json!({"message": "head branch missing"}),
                );
            };
            let number = state.next_number;
            state.next_number += 1;
            let url = format!("{}/org/repo/pulls/{number}", state.base_url);
            let pull = MockPull {
                number,
                head_ref,
                head_sha,
                head_repo: Some(state.repository.clone()),
                base_ref,
                base_repo: Some(state.repository.clone()),
                merged: false,
                closed: false,
                merge_commit_sha: None,
                url,
            };
            let response = pull.to_json();
            state.pulls.push(pull);
            status_json(StatusCode::CREATED, response)
        }
        (Method::GET, suffix) if suffix.starts_with('/') && !suffix.ends_with("/merge") => {
            let number: u64 = match suffix.trim_start_matches('/').parse() {
                Ok(number) => number,
                Err(_) => {
                    return status_json(StatusCode::BAD_REQUEST, json!({"message": "bad number"}));
                }
            };
            match state.pulls.iter().find(|pull| pull.number == number) {
                Some(pull) => {
                    let mut value = pull.to_json();
                    if let Some(other) = state.substitute_number {
                        value["number"] = json!(other);
                        value["html_url"] =
                            json!(format!("{}/org/repo/pulls/{other}", state.base_url));
                    }
                    status_json(StatusCode::OK, value)
                }
                None => status_json(StatusCode::NOT_FOUND, json!({"message": "not found"})),
            }
        }
        (Method::POST, suffix) if suffix.starts_with('/') && suffix.ends_with("/merge") => {
            let number: u64 = match suffix
                .trim_start_matches('/')
                .trim_end_matches("/merge")
                .parse()
            {
                Ok(number) => number,
                Err(_) => {
                    return status_json(StatusCode::BAD_REQUEST, json!({"message": "bad number"}));
                }
            };
            state.merge_calls += 1;
            state.merge_bodies.push(body.clone());
            state.merge_pull_numbers.push(number);
            if body.get("force_merge").and_then(Value::as_bool) == Some(true) {
                return status_json(
                    StatusCode::BAD_REQUEST,
                    json!({"message": "force merge is forbidden"}),
                );
            }
            if state.reject_merge {
                return status_json(
                    StatusCode::METHOD_NOT_ALLOWED,
                    json!({"message": "required checks failed"}),
                );
            }
            let Some(pull) = state.pulls.iter_mut().find(|pull| pull.number == number) else {
                return status_json(StatusCode::NOT_FOUND, json!({"message": "not found"}));
            };
            if let Some(expected_head) = body.get("head_commit_id").and_then(Value::as_str)
                && expected_head != pull.head_sha
            {
                return status_json(
                    StatusCode::CONFLICT,
                    json!({"message": "head commit changed"}),
                );
            }
            status_json(
                StatusCode::OK,
                json!({"merged": false, "auto_merge_armed": true}),
            )
        }
        _ => status_json(
            StatusCode::NOT_FOUND,
            json!({"message": "unsupported mock gitea route"}),
        ),
    }
}

fn gitea_client() -> GiteaPullRequestClient {
    GiteaPullRequestClient::isolated(
        Arc::new(ReqwestHttpTransport::new().expect("reqwest test transport")),
        Arc::new(MapSecretResolver::new([(
            SECRET_REF.to_owned(),
            GITEA_SECRET.to_owned(),
        )])),
    )
}

async fn seed_verified_merge(
    pool: &PgPool,
    project_id: Uuid,
    title: &str,
    merge_commit: &str,
    verify_exit_code: Option<i32>,
    review_verdict: Option<&str>,
) -> (Uuid, Uuid) {
    seed_verified_merge_with_evidence(
        pool,
        project_id,
        title,
        merge_commit,
        &"0".repeat(40),
        merge_commit,
        verify_exit_code,
        review_verdict,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn seed_verified_merge_with_evidence(
    pool: &PgPool,
    project_id: Uuid,
    title: &str,
    merge_commit: &str,
    base_commit: &str,
    head_commit: &str,
    verify_exit_code: Option<i32>,
    review_verdict: Option<&str>,
) -> (Uuid, Uuid) {
    let task_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, kind, status, priority, attempts_used, \
         infra_attempts, max_attempts, max_infra_attempts) \
         VALUES ($1, $2, $3, 'implementation', 'done', 10, 1, 0, 3, 5)",
    )
    .bind(task_id)
    .bind(project_id)
    .bind(title)
    .execute(pool)
    .await
    .expect("insert task");
    let run_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status, merge_commit, base_commit, \
         head_commit, verify_command, verify_exit_code) \
         VALUES ($1, $2, 1, 'succeeded', $3, $4, $5, $6, $7)",
    )
    .bind(run_id)
    .bind(task_id)
    .bind(merge_commit)
    .bind(base_commit)
    .bind(head_commit)
    .bind(verify_exit_code.map(|_| "cargo test".to_owned()))
    .bind(verify_exit_code)
    .execute(pool)
    .await
    .expect("insert run");
    if let Some(verdict) = review_verdict {
        sqlx::query(
            "INSERT INTO review_decisions \
                (id, run_id, task_id, source, verdict, feedback, findings, policy_snapshot) \
             VALUES ($1, $2, $3, 'reviewer_agent', $4, 'verified', '[]'::jsonb, $5)",
        )
        .bind(Uuid::now_v7())
        .bind(run_id)
        .bind(task_id)
        .bind(verdict)
        .bind(json!({
            "decision": "reviewer_approve", "independent_review": true,
            "approved_base": base_commit, "approved_head": head_commit,
            "verify_exit_code": 0, "dirty_tree": false,
        }))
        .execute(pool)
        .await
        .expect("insert review");
    }
    (task_id, run_id)
}

async fn set_project_repository_url(pool: &PgPool, project_id: Uuid, base_url: &str) {
    sqlx::query("UPDATE projects SET repository_url = $2 WHERE id = $1")
        .bind(project_id)
        .bind(format!("{base_url}/org/repo.git"))
        .execute(pool)
        .await
        .expect("set repository url");
}

async fn create_binding(
    app: &TestApp,
    owner_session: &p7_03_support::Session,
    project_id: Uuid,
    base_url: &str,
) -> String {
    let response = send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/environment-secret-bindings"),
        owner_session.mutation_headers(),
        Some(&json!({
            "provider": "gitea_actions",
            "secret_ref": SECRET_REF,
            "destination": format!("{base_url}/org/repo"),
        })),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "body: {}", response.text);
    response.body["id"].as_str().expect("binding id").to_owned()
}

fn protected_settings(base_url: &str, auto_merge: bool) -> Value {
    json!({
        "checkout_sync": {
            "mode": "protected_integration",
            "integration_branch_prefix": "atrium/integration",
            "gitea": {
                "base_url": base_url,
                "repository": "org/repo",
                "secret_ref": SECRET_REF,
                "auto_merge": auto_merge,
            }
        }
    })
}

async fn patch_project_settings(
    app: &TestApp,
    session: &p7_03_support::Session,
    project_id: Uuid,
    settings: Value,
) -> p7_03_support::TestResponse {
    send_json(
        app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}"),
        session.mutation_headers(),
        Some(&json!({ "settings": settings })),
    )
    .await
}

async fn enqueue_sync(
    pool: &PgPool,
    project_id: Uuid,
    task_id: Uuid,
    run_id: Uuid,
    owner: Uuid,
    merge_commit: &str,
) -> String {
    let service = CheckoutSyncService::new(pool.clone());
    let job = service
        .enqueue(&EnqueueCheckoutSyncRequest {
            project_id,
            task_id: Some(task_id),
            run_id,
            merge_commit: merge_commit.to_owned(),
            actor: QueueActor::User(owner),
            now: now(),
        })
        .await
        .expect("enqueue sync")
        .job;
    job.job_id
}

struct WorkerHttp<'a> {
    app: &'a TestApp,
    token: String,
    worker_id: Uuid,
}

impl WorkerHttp<'_> {
    async fn claim(&self) -> Option<Value> {
        self.claim_with(true).await
    }

    async fn claim_with(&self, protected_mode: bool) -> Option<Value> {
        let mut payload = json!({ "worker_id": self.worker_id.to_string() });
        if protected_mode {
            payload["protected_integration_v1"] = json!(true);
        }
        let response = send_json(
            self.app,
            Method::POST,
            "/api/v1/worker/checkout-sync/claim",
            bearer_headers(&self.token),
            Some(&payload),
        )
        .await;
        if response.status == StatusCode::NO_CONTENT {
            return None;
        }
        assert_eq!(response.status, StatusCode::OK, "body: {}", response.text);
        Some(response.body["job"].clone())
    }

    async fn submit(
        &self,
        job_id: &str,
        dispatch: &Value,
        body: Value,
    ) -> p7_03_support::TestResponse {
        let mut payload = body;
        payload["worker_id"] = json!(self.worker_id.to_string());
        payload["lease_id"] = dispatch["lease_id"].clone();
        payload["lease_token"] = dispatch["lease_token"].clone();
        send_json(
            self.app,
            Method::POST,
            &format!("/api/v1/worker/checkout-sync/{job_id}/result"),
            bearer_headers(&self.token),
            Some(&payload),
        )
        .await
    }
}

async fn worker_http<'a>(
    app: &'a TestApp,
    pool: &PgPool,
    project_id: Uuid,
    owner: Uuid,
) -> WorkerHttp<'a> {
    let worker_id = seed_worker_at(
        pool,
        &format!("ats161-worker-{}", Uuid::now_v7()),
        app.clock.current(),
        &["run_task"],
    )
    .await;
    let (token, _) = create_agent_token(
        pool,
        owner,
        &[project_id],
        &["worker:register", "worker:update", "worker:execute"],
        Some(worker_id),
    )
    .await;
    WorkerHttp {
        app,
        token,
        worker_id,
    }
}

async fn event_count(pool: &PgPool, project_id: Uuid, event_type: &str) -> i64 {
    // Events table uses `type`; audit_events uses `action`.
    sqlx::query_scalar("SELECT count(*) FROM events WHERE project_id = $1 AND type = $2")
        .bind(project_id)
        .bind(event_type)
        .fetch_one(pool)
        .await
        .expect("event count")
}

async fn audit_count(pool: &PgPool, project_id: Uuid, action: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = $2")
        .bind(project_id)
        .bind(action)
        .fetch_one(pool)
        .await
        .expect("audit count")
}

#[cfg(unix)]
mod real_git {
    use super::*;
    use atrium_worker::config::{
        CAPACITY_ENV, DATA_DIR_ENV, HEARTBEAT_INTERVAL_ENV, LEASE_TTL_ENV, OPENCODE_BIN_ENV,
        POLL_INTERVAL_ENV, REPO_ROOT_ENV, RUNTIME_ENV, SERVER_URL_ENV, TMP_ROOT_ENV,
        TOKEN_FILE_ENV, TOOLCHAIN_PATH_ENV, WORKTREE_ROOT_ENV, WorkerConfig,
    };
    use atrium_worker::runtime::{
        Cancellation, CommandCancelReason, UnavailableExecutorHandler, WorkerRuntime,
    };
    use atrium_worker::update::sync::CheckoutSyncPolicy;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::Duration as StdDuration;

    struct E2eTempDir {
        root: PathBuf,
    }

    impl E2eTempDir {
        fn new() -> Self {
            let root =
                std::env::temp_dir().join(format!("atrium-ats161-e2e-{}", Uuid::now_v7().simple()));
            fs::create_dir_all(&root).expect("temp root");
            Self { root }
        }
    }

    impl Drop for E2eTempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn fixture_git_executable() -> PathBuf {
        let path = std::env::var_os("PATH").expect("PATH");
        std::env::split_paths(&path)
            .map(|dir| dir.join("git"))
            .find(|candidate| candidate.is_file())
            .expect("git executable")
    }

    fn fixture_git(git_exe: &Path, cwd: &Path, home: &Path, tmp: &Path, args: &[&str]) -> String {
        let git_dir = git_exe.parent().expect("git parent");
        let mut path_parts = vec![git_dir.to_path_buf()];
        for dir in ["/usr/bin", "/bin"] {
            let dir = PathBuf::from(dir);
            if dir.is_dir() {
                path_parts.push(dir);
            }
        }
        let path_value = std::env::join_paths(path_parts).expect("PATH join");
        let output = Command::new(git_exe)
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
            .env("PATH", path_value)
            .env("HOME", home)
            .env("TMPDIR", tmp)
            .env("LC_ALL", "C")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env(
                "GIT_CONFIG_GLOBAL",
                if cfg!(windows) { "NUL" } else { "/dev/null" },
            )
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .expect("run fixture git");
        assert!(
            output.status.success(),
            "fixture git {args:?} failed in {}: {}",
            cwd.display(),
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    fn fixture_git_rev_parse(
        git_exe: &Path,
        repo: &Path,
        home: &Path,
        tmp: &Path,
        rev: &str,
    ) -> String {
        fixture_git(git_exe, repo, home, tmp, &["rev-parse", rev])
            .trim()
            .to_owned()
    }

    fn git_ref_head(
        git_exe: &Path,
        bare: &Path,
        home: &Path,
        tmp: &Path,
        branch: &str,
    ) -> Option<String> {
        let output = Command::new(git_exe)
            .args(["rev-parse", "--verify", &format!("refs/heads/{branch}")])
            .current_dir(bare)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", home)
            .env("TMPDIR", tmp)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env(
                "GIT_CONFIG_GLOBAL",
                if cfg!(windows) { "NUL" } else { "/dev/null" },
            )
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .expect("git rev-parse remote");
        if !output.status.success() {
            return None;
        }
        Some(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    }

    fn fixture_commit(
        git_exe: &Path,
        repo: &Path,
        home: &Path,
        tmp: &Path,
        name: &str,
        content: &str,
        message: &str,
    ) -> String {
        fs::write(repo.join(name), content).expect("write file");
        fixture_git(git_exe, repo, home, tmp, &["add", "-A"]);
        fixture_git(
            git_exe,
            repo,
            home,
            tmp,
            &["commit", "--no-verify", "-m", message],
        );
        fixture_git_rev_parse(git_exe, repo, home, tmp, "HEAD")
    }

    async fn wait_for_sync_status(
        pool: &PgPool,
        job_id: &str,
        expected: CheckoutSyncStatus,
    ) -> atrium_contracts::updates::CheckoutSyncJobView {
        let service = CheckoutSyncService::new(pool.clone());
        let job_uuid = Uuid::parse_str(job_id).expect("job uuid");
        let mut last = None;
        for _ in 0..600 {
            let view = service
                .get_job(job_uuid)
                .await
                .expect("get job")
                .expect("job exists");
            if view.status == expected {
                return view;
            }
            last = Some(view);
            tokio::time::sleep(StdDuration::from_millis(25)).await;
        }
        panic!("job {job_id} did not reach {expected:?}; last={last:?}");
    }

    fn write_fake_ssh(git_exe: &Path, bare_repo: &Path, dir: &Path) -> PathBuf {
        use std::os::unix::fs::PermissionsExt as _;
        let shell_quote = |value: &str| format!("'{}'", value.replace('\'', "'\\''"));
        let script = format!(
            "#!/bin/sh\nGIT_EXE={}\nREPO={}\ncase \"$*\" in\n  *upload-pack*) exec \"$GIT_EXE\" upload-pack \"$REPO\" ;;\n  *receive-pack*) exec \"$GIT_EXE\" receive-pack \"$REPO\" ;;\n  *) echo \"unsupported fake ssh command\" >&2; exit 1 ;;\nesac\n",
            shell_quote(&git_exe.to_string_lossy()),
            shell_quote(&bare_repo.to_string_lossy())
        );
        let path = dir.join("fake-ssh.sh");
        fs::write(&path, script).expect("write fake ssh script");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
            .expect("chmod fake ssh script");
        path
    }

    #[tokio::test]
    async fn protected_integration_worker_runtime_end_to_end_real_git_http_pg_and_gitea() {
        let Some(db) = migrated_test_db_or_skip("ats161_worker_runtime_e2e").await else {
            return;
        };
        let gitea = MockGitea::start().await;
        let app =
            TestApp::new_with_providers_and_gitea(&db, now(), push::registry(), gitea_client());
        let pool = app.pool.clone();
        let owner = seed_account(&pool, "ats161-e2e-owner@example.test", "owner").await;
        let project = seed_project(&pool, "ats161-e2e", "AT-S16.1 Worker E2E", owner).await;

        // Real temporary Git repositories: bare origin plus the worker's project base repository.
        let temp = E2eTempDir::new();
        let git_exe = fixture_git_executable();
        let home = temp.root.join("home");
        let fixture_tmp = temp.root.join("fixture-tmp");
        let origin = temp.root.join("origin.git");
        let merger = temp.root.join("merger");
        for dir in [&home, &fixture_tmp, &origin] {
            fs::create_dir_all(dir).expect("create fixture dir");
        }
        fixture_git(
            &git_exe,
            &origin,
            &home,
            &fixture_tmp,
            &["init", "--bare", "--initial-branch=dev"],
        );
        let data_dir = temp.root.join("worker-data");
        let repo_root = temp.root.join("worker-repos");
        let worktree_root = temp.root.join("worker-worktrees");
        let tmp_root = temp.root.join("worker-tmp");
        let toolchain_dir = temp.root.join("worker-toolchain");
        for dir in [
            &data_dir,
            &repo_root,
            &worktree_root,
            &tmp_root,
            &toolchain_dir,
        ] {
            fs::create_dir_all(dir).expect("worker dir");
        }
        let worker_repo = repo_root.join(project.to_string());
        fs::create_dir_all(&worker_repo).expect("worker repo dir");
        fixture_git(
            &git_exe,
            &worker_repo,
            &home,
            &fixture_tmp,
            &["init", "--initial-branch=dev"],
        );
        let initial = fixture_commit(
            &git_exe,
            &worker_repo,
            &home,
            &fixture_tmp,
            "README.md",
            "initial\n",
            "initial commit",
        );
        // The project repository URL canonically maps to the isolated Gitea repository
        // (`org/repo` on host 127.0.0.1) while a fake local ssh transport routes the real Git
        // fetch/push to the temporary local bare repository.
        let fake_ssh = write_fake_ssh(&git_exe, &origin, &temp.root);
        fixture_git(
            &git_exe,
            &worker_repo,
            &home,
            &fixture_tmp,
            &[
                "config",
                "core.sshCommand",
                fake_ssh.to_string_lossy().as_ref(),
            ],
        );
        let repository_url = "ssh://git@127.0.0.1/org/repo.git";
        fixture_git(
            &git_exe,
            &worker_repo,
            &home,
            &fixture_tmp,
            &["remote", "add", "origin", repository_url],
        );
        fixture_git(
            &git_exe,
            &worker_repo,
            &home,
            &fixture_tmp,
            &["push", "origin", "dev:refs/heads/dev"],
        );
        sqlx::query("UPDATE projects SET repository_url = $2 WHERE id = $1")
            .bind(project)
            .bind(repository_url)
            .execute(&pool)
            .await
            .expect("set local repository url");
        let owner_session = login(&app, "ats161-e2e-owner@example.test").await;
        let _binding = create_binding(&app, &owner_session, project, &gitea.base_url).await;

        // Stale direct job recorded while the project is still in default direct mode.
        let stale_commit = fixture_commit(
            &git_exe,
            &worker_repo,
            &home,
            &fixture_tmp,
            "stale.txt",
            "stale\n",
            "stale direct commit",
        );
        let (stale_task, stale_run) = seed_verified_merge(
            &pool,
            project,
            "Stale direct E2E",
            &stale_commit,
            Some(0),
            Some("approve"),
        )
        .await;
        let stale_job =
            enqueue_sync(&pool, project, stale_task, stale_run, owner, &stale_commit).await;
        fixture_git(
            &git_exe,
            &worker_repo,
            &home,
            &fixture_tmp,
            &["reset", "--hard", &initial],
        );

        // Owner explicitly enables protected integration mode (auto-merge disabled; merge is done
        // externally in the isolated Gitea mock and verified by the worker ancestry phase).
        let configured = patch_project_settings(
            &app,
            &owner_session,
            project,
            protected_settings(&gitea.base_url, false),
        )
        .await;
        assert_eq!(
            configured.status,
            StatusCode::OK,
            "body: {}",
            configured.text
        );
        push::configure(&app, &owner_session, project, &gitea).await;

        fixture_git(
            &git_exe,
            &worker_repo,
            &home,
            &fixture_tmp,
            &["checkout", "-b", "task-e2e-approved"],
        );
        let approved_head = fixture_commit(
            &git_exe,
            &worker_repo,
            &home,
            &fixture_tmp,
            "approved.txt",
            "approved\n",
            "approved task commit",
        );
        fixture_git(
            &git_exe,
            &worker_repo,
            &home,
            &fixture_tmp,
            &["checkout", "dev"],
        );
        fixture_git(
            &git_exe,
            &worker_repo,
            &home,
            &fixture_tmp,
            &["merge", "--no-ff", "--no-edit", "task-e2e-approved"],
        );
        let approved_commit =
            fixture_git_rev_parse(&git_exe, &worker_repo, &home, &fixture_tmp, "HEAD");
        let reviewed_base = initial.clone();
        let unreviewed_commit = fixture_commit(
            &git_exe,
            &worker_repo,
            &home,
            &fixture_tmp,
            "unreviewed.txt",
            "unreviewed\n",
            "unreviewed commit",
        );
        let (task, run) = seed_verified_merge_with_evidence(
            &pool,
            project,
            "Approved E2E",
            &approved_commit,
            &reviewed_base,
            &approved_head,
            Some(0),
            Some("approve"),
        )
        .await;
        let job_id = enqueue_sync(&pool, project, task, run, owner, &approved_commit).await;
        let (bad_task, bad_run) = seed_verified_merge(
            &pool,
            project,
            "Unreviewed E2E",
            &unreviewed_commit,
            Some(0),
            None,
        )
        .await;
        let bad_job =
            enqueue_sync(&pool, project, bad_task, bad_run, owner, &unreviewed_commit).await;
        let integration_branch =
            protected_integration_branch_name(Some("atrium/integration"), &approved_commit)
                .expect("integration branch");
        gitea.set_branch_head(&integration_branch, &approved_commit);

        // Real HTTP server serving the actual Atrium router for the worker runtime.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind server");
        let addr = listener.local_addr().expect("server addr");
        let router = app.router.clone();
        let server_task = tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });

        let (worker_token, _token_id) = create_agent_token(
            &pool,
            owner,
            &[project],
            &[
                "worker:register",
                "worker:heartbeat",
                "worker:claim",
                "worker:lease",
                "worker:events",
                "worker:result",
                "worker:update",
                "worker:execute",
            ],
            None,
        )
        .await;
        let token_file = temp.root.join("worker.token");
        fs::write(&token_file, format!("{worker_token}\n")).expect("write worker token");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&token_file, fs::Permissions::from_mode(0o600))
                .expect("chmod worker token");
        }
        let git_dir = git_exe.parent().expect("git dir");
        let toolchain = format!(
            "{}:{}:/usr/bin:/bin",
            toolchain_dir.to_string_lossy(),
            git_dir.to_string_lossy()
        );
        let env = BTreeMap::from([
            (SERVER_URL_ENV.to_owned(), format!("http://{addr}")),
            (
                TOKEN_FILE_ENV.to_owned(),
                token_file.to_string_lossy().into_owned(),
            ),
            (
                DATA_DIR_ENV.to_owned(),
                data_dir.to_string_lossy().into_owned(),
            ),
            (
                REPO_ROOT_ENV.to_owned(),
                repo_root.to_string_lossy().into_owned(),
            ),
            (
                WORKTREE_ROOT_ENV.to_owned(),
                worktree_root.to_string_lossy().into_owned(),
            ),
            (
                TMP_ROOT_ENV.to_owned(),
                tmp_root.to_string_lossy().into_owned(),
            ),
            (TOOLCHAIN_PATH_ENV.to_owned(), toolchain),
            (OPENCODE_BIN_ENV.to_owned(), "missing-opencode".to_owned()),
            (RUNTIME_ENV.to_owned(), "fake".to_owned()),
            (CAPACITY_ENV.to_owned(), "1".to_owned()),
            (POLL_INTERVAL_ENV.to_owned(), "25".to_owned()),
            (HEARTBEAT_INTERVAL_ENV.to_owned(), "25".to_owned()),
            (LEASE_TTL_ENV.to_owned(), "10000".to_owned()),
        ]);
        let config =
            WorkerConfig::from_lookup(|name| env.get(name).cloned()).expect("worker config");
        let runtime = WorkerRuntime::new(config, Arc::new(UnavailableExecutorHandler))
            .expect("runtime")
            .with_checkout_sync_policy(CheckoutSyncPolicy {
                allow_local_remote: true,
                credential_helper: None,
            });
        let shutdown = Cancellation::new();
        let shutdown_for_run = shutdown.clone();
        let runtime_task =
            tokio::spawn(async move { runtime.run_with_shutdown(shutdown_for_run).await });

        // Stale direct and unreviewed protected jobs are rejected before any Git/Gitea side effect;
        // the worker runtime only receives (and pushes) the approved protected job.
        let stale_view =
            wait_for_sync_status(&pool, &stale_job, CheckoutSyncStatus::NeedsAttention).await;
        assert_eq!(
            stale_view.last_error_code.as_deref(),
            Some("sync_mode_stale")
        );
        // Push phase: worker claims -> Git push integration branch -> awaiting_merge -> PR created.
        let awaiting =
            wait_for_sync_status(&pool, &job_id, CheckoutSyncStatus::AwaitingMerge).await;
        let bad_view =
            wait_for_sync_status(&pool, &bad_job, CheckoutSyncStatus::NeedsAttention).await;
        assert_eq!(
            bad_view.last_error_code.as_deref(),
            Some("review_evidence_missing")
        );
        assert!(
            git_ref_head(
                &git_exe,
                &origin,
                &home,
                &fixture_tmp,
                &format!("atrium/integration/{stale_commit}")
            )
            .is_none()
        );
        assert!(
            git_ref_head(
                &git_exe,
                &origin,
                &home,
                &fixture_tmp,
                &format!("atrium/integration/{unreviewed_commit}")
            )
            .is_none()
        );
        assert_eq!(awaiting.pull_request_number, Some(1));
        assert_eq!(
            awaiting.local_merge_commit.as_deref(),
            Some(approved_commit.as_str())
        );
        assert_eq!(
            awaiting.reviewed_base_commit.as_deref(),
            Some(initial.as_str())
        );
        assert_eq!(
            awaiting.reviewed_head_commit.as_deref(),
            Some(approved_head.as_str())
        );
        assert_eq!(
            awaiting.remote_ref.as_deref(),
            Some(format!("refs/heads/{integration_branch}").as_str())
        );
        assert_eq!(
            git_ref_head(&git_exe, &origin, &home, &fixture_tmp, &integration_branch).as_deref(),
            Some(approved_commit.as_str()),
            "worker actually pushed the exact approved commit to the integration branch"
        );
        assert_eq!(
            git_ref_head(&git_exe, &origin, &home, &fixture_tmp, "dev").as_deref(),
            Some(initial.as_str()),
            "protected dev branch is untouched by the push phase"
        );
        assert_eq!(
            git_ref_head(&git_exe, &origin, &home, &fixture_tmp, "main"),
            None
        );
        assert_eq!(gitea.pull_count(), 1);
        assert_eq!(gitea.create_calls(), 1);

        // Remote Gitea merges the PR with a different server-side merge commit SHA into origin/dev.
        fixture_git(
            &git_exe,
            &temp.root,
            &home,
            &fixture_tmp,
            &[
                "clone",
                origin.to_string_lossy().as_ref(),
                merger.to_string_lossy().as_ref(),
            ],
        );
        fixture_git(
            &git_exe,
            &merger,
            &home,
            &fixture_tmp,
            &[
                "fetch",
                "origin",
                &format!(
                    "refs/heads/{integration_branch}:refs/remotes/origin/{integration_branch}"
                ),
            ],
        );
        fixture_git(
            &git_exe,
            &merger,
            &home,
            &fixture_tmp,
            &[
                "merge",
                "--no-ff",
                "--no-edit",
                &format!("origin/{integration_branch}"),
            ],
        );
        let remote_merge = fixture_git_rev_parse(&git_exe, &merger, &home, &fixture_tmp, "HEAD");
        assert_ne!(remote_merge, approved_commit);
        fixture_git(
            &git_exe,
            &merger,
            &home,
            &fixture_tmp,
            &["push", "origin", "dev:refs/heads/dev"],
        );
        gitea.mark_merged(1, &remote_merge);
        let reconciled = send_json(
            &app,
            Method::POST,
            "/api/v1/ops/updates/checkout-sync/reconcile",
            owner_session.mutation_headers(),
            Some(&json!({})),
        )
        .await;
        assert_eq!(
            reconciled.status,
            StatusCode::OK,
            "body: {}",
            reconciled.text
        );
        assert!(reconciled.body["merged_jobs"].as_u64().unwrap_or(0) >= 1);

        // Verify-merge phase: worker claims queued job, fetches origin/dev, proves ancestry in real
        // Git and submits the leased result; both merge SHAs are persisted in auditable linkage.
        let succeeded = wait_for_sync_status(&pool, &job_id, CheckoutSyncStatus::Succeeded).await;
        assert_eq!(succeeded.sync_phase.as_str(), "verify_merge");
        assert_eq!(
            succeeded.local_merge_commit.as_deref(),
            Some(approved_commit.as_str())
        );
        assert_eq!(
            succeeded.remote_merge_commit.as_deref(),
            Some(remote_merge.as_str())
        );
        assert_eq!(
            succeeded.remote_head.as_deref(),
            Some(remote_merge.as_str())
        );
        assert!(succeeded.merge_verified_at.is_some());
        assert_eq!(
            git_ref_head(&git_exe, &origin, &home, &fixture_tmp, "dev").as_deref(),
            Some(remote_merge.as_str())
        );
        fixture_git(
            &git_exe,
            &merger,
            &home,
            &fixture_tmp,
            &[
                "merge-base",
                "--is-ancestor",
                &approved_commit,
                &remote_merge,
            ],
        );
        assert_eq!(event_count(&pool, project, EVENT_PR_CREATED).await, 1);
        assert_eq!(event_count(&pool, project, EVENT_PR_MERGED).await, 1);
        assert_eq!(event_count(&pool, project, EVENT_SYNC_COMPLETED).await, 1);
        assert_eq!(
            gitea.create_calls(),
            1,
            "retry/restart never duplicates the PR"
        );
        let deployments: i64 = sqlx::query_scalar("SELECT count(*) FROM environment_deployments")
            .fetch_one(&pool)
            .await
            .expect("deployments");
        assert_eq!(deployments, 0, "protected sync never marks deployment");
        push::run(&gitea, &remote_merge, 801);
        let report = atrium_server::environments::reconcile_once(&app.state)
            .await
            .unwrap();
        assert_eq!(report.alpha_deployments_dispatched, 0);
        assert_eq!(report.confirmed_deployments, 1);
        let delivered = push::summary(&app, &owner_session, task).await;
        assert_eq!(delivered["deployed"], true);
        assert_eq!(delivered["deployments"][0]["commit_sha"], remote_merge);
        assert_eq!(
            push::summary(&app, &owner_session, bad_task).await["deployed"],
            false
        );

        shutdown.cancel(CommandCancelReason::Shutdown);
        let runtime_outcome = tokio::time::timeout(StdDuration::from_secs(5), runtime_task)
            .await
            .expect("runtime join timeout")
            .expect("runtime task join");
        assert!(
            runtime_outcome.is_ok(),
            "runtime outcome: {runtime_outcome:?}"
        );
        server_task.abort();
    }
}

#[tokio::test]
async fn protected_integration_config_is_owner_only_and_binding_scoped() {
    let Some(db) = migrated_test_db_or_skip("ats161_config_owner_only").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake(),
        gitea_client(),
    );
    let pool = app.pool.clone();
    let owner = seed_account(&pool, "ats161-config-owner@example.test", "owner").await;
    let manager = seed_account(&pool, "ats161-config-manager@example.test", "member").await;
    let project = seed_project(&pool, "ats161-config", "AT-S16.1 Config", owner).await;
    set_project_repository_url(&pool, project, &gitea.base_url).await;
    add_membership(&pool, project, manager, "manager", owner).await;
    let owner_session = login(&app, "ats161-config-owner@example.test").await;
    let manager_session = login(&app, "ats161-config-manager@example.test").await;

    for url in [
        "https://name:PRIVATE_SENTINEL@git.example.invalid/org/repo.git",
        "ssh://git:PRIVATE_SENTINEL@git.example.invalid:2222/org/repo.git",
        "ssh://ghp_PRIVATE_SENTINEL@git.example.invalid:2222/org/repo.git",
        "https://git.example.invalid/org/repo.git?token=PRIVATE_SENTINEL",
        "file://username:PRIVATE_SENTINEL@example.invalid/share",
    ] {
        let response = send_json(
            &app,
            Method::PATCH,
            &format!("/api/v1/projects/{project}"),
            owner_session.mutation_headers(),
            Some(&json!({"repository_url": url})),
        )
        .await;
        assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(!response.text.contains("PRIVATE_SENTINEL"));
    }
    let previous: String = sqlx::query_scalar("SELECT repository_url FROM projects WHERE id=$1")
        .bind(project)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(previous, format!("{}/org/repo.git", gitea.base_url));

    // Manager cannot configure protected integration sync even for their project.
    let denied = patch_project_settings(
        &app,
        &manager_session,
        project,
        protected_settings(&gitea.base_url, false),
    )
    .await;
    denied.assert_error(StatusCode::FORBIDDEN, "forbidden");

    // Owner cannot enable protected mode without an active owner-authorized Gitea binding.
    let missing_binding = patch_project_settings(
        &app,
        &owner_session,
        project,
        protected_settings(&gitea.base_url, false),
    )
    .await;
    missing_binding.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        missing_binding.body["error"]["details"]["issues"][0]["code"],
        "secret_binding_required"
    );

    // Raw secret references are rejected before persistence.
    let raw_secret_settings = json!({
        "checkout_sync": {
            "mode": "protected_integration",
            "gitea": {
                "base_url": gitea.base_url,
                "repository": "org/repo",
                "secret_ref": "raw-token-not-allowed",
                "auto_merge": false
            }
        }
    });
    let raw = patch_project_settings(&app, &owner_session, project, raw_secret_settings).await;
    raw.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        raw.body["error"]["details"]["issues"][0]["code"],
        "forbidden_secret"
    );

    let binding_id = create_binding(&app, &owner_session, project, &gitea.base_url).await;
    let configured = patch_project_settings(
        &app,
        &owner_session,
        project,
        protected_settings(&gitea.base_url, false),
    )
    .await;
    assert_eq!(
        configured.status,
        StatusCode::OK,
        "body: {}",
        configured.text
    );
    assert_eq!(
        configured.body["settings"]["checkout_sync"]["mode"],
        "protected_integration"
    );
    assert_eq!(
        configured.body["settings"]["checkout_sync"]["gitea"]["secret_ref"],
        SECRET_REF
    );
    assert!(!configured.text.contains(GITEA_SECRET));

    // Neither a project manager nor a delegated project token may change
    // the destination of an owner-approved publication policy.
    let (token, _) = p7_03_support::create_pat(
        &pool,
        owner,
        &[project],
        &["project:write"],
        false,
        "project writer",
    )
    .await;
    for (headers, body) in [
        (
            manager_session.mutation_headers(),
            json!({"default_branch":"another-branch"}),
        ),
        (
            manager_session.mutation_headers(),
            json!({"repository_url":"ssh://git@127.0.0.1:2222/org/repo.git"}),
        ),
        (
            bearer_headers(&token),
            json!({"settings":protected_settings(&gitea.base_url,true)}),
        ),
    ] {
        let response = send_json(
            &app,
            Method::PATCH,
            &format!("/api/v1/projects/{project}"),
            headers,
            Some(&body),
        )
        .await;
        response.assert_error(StatusCode::FORBIDDEN, "forbidden");
    }
    let persisted: (String, String, Value) =
        sqlx::query_as("SELECT default_branch,repository_url,settings FROM projects WHERE id=$1")
            .bind(project)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(persisted.0, "dev");
    assert_eq!(persisted.1, format!("{}/org/repo.git", gitea.base_url));
    assert_eq!(persisted.2["checkout_sync"]["gitea"]["auto_merge"], false);

    // Manager can still edit unrelated project fields but cannot change/remove checkout sync
    // settings.
    let manager_name = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}"),
        manager_session.mutation_headers(),
        Some(&json!({ "name": "AT-S16.1 Renamed" })),
    )
    .await;
    assert_eq!(
        manager_name.status,
        StatusCode::OK,
        "body: {}",
        manager_name.text
    );
    let manager_settings = patch_project_settings(&app, &manager_session, project, json!({})).await;
    manager_settings.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let mut unrelated = protected_settings(&gitea.base_url, false);
    unrelated["ui"] = json!({"compact":true});
    let other_patch = patch_project_settings(&app, &manager_session, project, unrelated).await;
    assert_eq!(other_patch.status, StatusCode::OK, "{}", other_patch.text);
    assert_eq!(other_patch.body["settings"]["ui"]["compact"], true);
    assert_eq!(
        other_patch.body["settings"]["checkout_sync"],
        persisted.2["checkout_sync"]
    );

    // Revoking the binding makes a subsequent protected config update fail closed.
    let revoked = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{project}/environment-secret-bindings/{binding_id}"),
        owner_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(revoked.status, StatusCode::NO_CONTENT);
    let after_revoke = patch_project_settings(
        &app,
        &owner_session,
        project,
        protected_settings(&gitea.base_url, false),
    )
    .await;
    after_revoke.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
}

#[tokio::test]
async fn protected_integration_cannot_change_publication_policy_under_a_running_lease() {
    let Some(db) = migrated_test_db_or_skip("ats161_running_lease").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake(),
        gitea_client(),
    );
    let pool = &app.pool;
    let email = "lease-owner@example.test";
    let owner = seed_account(pool, email, "owner").await;
    let project = seed_project(pool, "leased-target", "Leased target", owner).await;
    let other = seed_project(pool, "other-target", "Other target", owner).await;
    set_project_repository_url(pool, project, &gitea.base_url).await;
    let session = login(&app, email).await;
    create_binding(&app, &session, project, &gitea.base_url).await;
    let worker = worker_http(&app, pool, project, owner).await;
    let (task, run) =
        seed_verified_merge(pool, project, "Direct", MERGE_A, Some(0), Some("approve")).await;
    let job = enqueue_sync(pool, project, task, run, owner, MERGE_A).await;
    let direct = worker.claim_with(false).await.unwrap();
    let enable = protected_settings(&gitea.base_url, false);
    let archived = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/archive"),
        session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(archived.status, StatusCode::CONFLICT, "{}", archived.text);
    for body in [
        json!({"settings":enable}),
        json!({"repository_url":null}),
        json!({"default_branch":"next"}),
    ] {
        let response = send_json(
            &app,
            Method::PATCH,
            &format!("/api/v1/projects/{project}"),
            session.mutation_headers(),
            Some(&body),
        )
        .await;
        assert_eq!(response.status, StatusCode::CONFLICT, "{}", response.text);
    }
    let posted = worker
        .submit(
            &job,
            &direct,
            json!({
                "status":"succeeded","remote_head":MERGE_A, "remote_ref":"refs/heads/dev"
            }),
        )
        .await;
    assert_eq!(posted.status, StatusCode::OK, "{}", posted.text);
    let response = patch_project_settings(&app, &session, project, enable).await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let (task, run) = seed_verified_merge(
        pool,
        project,
        "Protected",
        MERGE_B,
        Some(0),
        Some("approve"),
    )
    .await;
    enqueue_sync(pool, project, task, run, owner, MERGE_B).await;
    let protected = worker.claim().await.unwrap();
    assert_eq!(protected["sync_mode"], "protected_integration");
    let remove = patch_project_settings(&app, &session, project, json!({})).await;
    assert_eq!(remove.status, StatusCode::CONFLICT, "{}", remove.text);
    for path in [
        format!("/api/v1/tasks/{task}"),
        format!("/api/v1/projects/{project}"),
    ] {
        let response = send(
            &app,
            Method::DELETE,
            &path,
            session.mutation_headers(),
            None,
        )
        .await;
        assert_eq!(
            response.status,
            StatusCode::CONFLICT,
            "{path}: {}",
            response.text
        );
    }
    let (pat, _) =
        p7_03_support::create_pat(pool, owner, &[other], &["ops:admin"], false, "other ops").await;
    let reconcile = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates/checkout-sync/reconcile",
        bearer_headers(&pat),
        Some(&json!({})),
    )
    .await;
    reconcile.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let list = send(
        &app,
        Method::GET,
        "/api/v1/ops/updates/checkout-sync",
        bearer_headers(&pat),
        None,
    )
    .await;
    assert_eq!(list.status, StatusCode::OK);
    assert_eq!(list.body["items"], json!([]));
    // A newer job in an unauthorized project must not consume the limit.
    set_project_repository_url(pool, other, &gitea.base_url).await;
    let (other_task, other_run) =
        seed_verified_merge(pool, other, "Other", MERGE_A, Some(0), Some("approve")).await;
    let other_job = enqueue_sync(pool, other, other_task, other_run, owner, MERGE_A).await;
    sqlx::query(
        "UPDATE checkout_sync_jobs SET created_at=created_at+INTERVAL '1 minute' WHERE id=$1",
    )
    .bind(Uuid::parse_str(&other_job).unwrap())
    .execute(pool)
    .await
    .unwrap();
    let (scoped, token_id) = p7_03_support::create_pat(
        pool,
        owner,
        &[project],
        &["ops:read"],
        true,
        "project operations",
    )
    .await;
    let list_scoped = || {
        send(
            &app,
            Method::GET,
            "/api/v1/ops/updates/checkout-sync?limit=1",
            bearer_headers(&scoped),
            None,
        )
    };
    let visible = list_scoped().await;
    assert_eq!(visible.status, StatusCode::OK);
    assert_eq!(visible.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(visible.body["items"][0]["project_id"], project.to_string());
    assert!(!visible.text.contains(&other_job));
    let team = Uuid::now_v7();
    sqlx::query("INSERT INTO teams (id,project_id,name,slug) VALUES($1,$2,'Isolated','isolated')")
        .bind(team)
        .bind(project)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO personal_access_token_teams(token_id,team_id) VALUES($1,$2)")
        .bind(token_id)
        .bind(team)
        .execute(pool)
        .await
        .unwrap();
    let restricted = list_scoped().await;
    // Global token policy hides project-wide Ops resources altogether.
    restricted.assert_error(StatusCode::NOT_FOUND, "not_found");
    assert!(!restricted.text.contains(&project.to_string()));
    assert!(!restricted.text.contains(&other_job));
    assert_eq!(gitea.request_count(), 0);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn protected_integration_requires_independent_review_for_this_exact_run_and_complete_evidence()
 {
    let Some(db) = migrated_test_db_or_skip("ats161_provenance").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake(),
        gitea_client(),
    );
    let pool = &app.pool;
    let email = "provenance-owner@example.test";
    let owner = seed_account(pool, email, "owner").await;
    let project = seed_project(pool, "provenance", "Approval evidence", owner).await;
    set_project_repository_url(pool, project, &gitea.base_url).await;
    let session = login(&app, email).await;
    create_binding(&app, &session, project, &gitea.base_url).await;
    let response = patch_project_settings(
        &app,
        &session,
        project,
        protected_settings(&gitea.base_url, false),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK);
    let worker = worker_http(&app, pool, project, owner).await;
    for (n, (source, patch)) in [
        ("system", json!({})),
        ("reviewer_agent", json!({"independent_review":false})),
        ("reviewer_agent", json!({"approved_head":MERGE_B})),
        ("reviewer_agent", json!({"dirty_tree":true})),
    ]
    .into_iter()
    .enumerate()
    {
        let commit = format!("{:040x}", n + 1);
        let (task, run) =
            seed_verified_merge(pool, project, "Invalid", &commit, Some(0), Some("approve")).await;
        sqlx::query("UPDATE review_decisions SET source=$2, policy_snapshot=policy_snapshot||$3 WHERE run_id=$1")
            .bind(run).bind(source).bind(patch).execute(pool).await.unwrap();
        let id = enqueue_sync(pool, project, task, run, owner, &commit).await;
        assert!(
            worker.claim().await.is_none(),
            "not independently approved: {n}"
        );
        let row: (String, i32, String) = sqlx::query_as(
            "SELECT status,attempt,last_error_code FROM checkout_sync_jobs WHERE id=$1",
        )
        .bind(Uuid::parse_str(&id).unwrap())
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(
            row,
            (
                "needs_attention".to_owned(),
                0,
                "review_evidence_missing".to_owned()
            )
        );
    }
    let (task, run) =
        seed_verified_merge(pool, project, "Complete", MERGE_A, Some(0), Some("approve")).await;
    let job = enqueue_sync(pool, project, task, run, owner, MERGE_A).await;
    let branch = protected_integration_branch_name(None, MERGE_A).unwrap();
    gitea.set_branch_head(&branch, MERGE_A);
    let dispatch = worker.claim().await.unwrap();
    let payload = json!({
        "status":"awaiting_merge", "remote_ref":format!("refs/heads/{branch}"),
        "remote_head":MERGE_A, "integration_branch":branch, "local_merge_commit":MERGE_A
    });
    for (key, value) in [
        ("integration_branch", Value::Null),
        ("local_merge_commit", Value::Null),
        ("remote_merge_commit", json!(REMOTE_MERGE_A)),
        ("ancestry_verified", json!(true)),
        ("error_code", json!("push_failed")),
        ("retryable", json!(true)),
        ("classification", json!("needs_attention")),
        ("error_message", json!("Push failed")),
        ("status", json!("skipped")),
    ] {
        let mut incomplete = payload.clone();
        incomplete[key] = value;
        worker
            .submit(&job, &dispatch, incomplete)
            .await
            .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
    assert_eq!(gitea.request_count(), 0);
    let posted = worker.submit(&job, &dispatch, payload).await;
    assert_eq!(posted.status, StatusCode::OK, "{}", posted.text);
    assert_eq!(gitea.create_calls(), 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn protected_integration_preserves_the_original_parents_and_publication_policy() {
    let Some(db) = migrated_test_db_or_skip("ats161_request_receipt").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake(),
        gitea_client(),
    );
    let pool = &app.pool;
    let email = "original-owner@example.test";
    let owner = seed_account(pool, email, "owner").await;
    let project = seed_project(pool, "original", "Original request", owner).await;
    set_project_repository_url(pool, project, &gitea.base_url).await;
    let session = login(&app, email).await;
    create_binding(&app, &session, project, &gitea.base_url).await;
    let response = patch_project_settings(
        &app,
        &session,
        project,
        protected_settings(&gitea.base_url, false),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK);
    let worker = worker_http(&app, pool, project, owner).await;
    for commit in [MERGE_A, MERGE_B] {
        let (task, run) =
            seed_verified_merge(pool, project, "Recorded", commit, Some(0), Some("approve")).await;
        let job = enqueue_sync(pool, project, task, run, owner, commit).await;
        let id = Uuid::parse_str(&job).unwrap();
        if commit == MERGE_A {
            // Every mutable copy of the head now agrees on a different commit.
            sqlx::query("UPDATE runs SET head_commit=repeat('c',40) WHERE id=$1 RETURNING id")
                .bind(run)
                .fetch_one(pool)
                .await
                .unwrap();
            sqlx::query(
                "UPDATE review_decisions SET policy_snapshot=jsonb_set(policy_snapshot,
                '{approved_head}',to_jsonb(repeat('c',40))) WHERE run_id=$1 RETURNING id",
            )
            .bind(run)
            .fetch_one(pool)
            .await
            .unwrap();
            sqlx::query("UPDATE checkout_sync_jobs SET reviewed_head_commit=repeat('c',40) WHERE id=$1 RETURNING id")
                .bind(id).fetch_one(pool).await.unwrap();
        } else {
            sqlx::query(
                "UPDATE projects SET settings=jsonb_set(settings,
                '{checkout_sync,gitea,auto_merge}', 'true') WHERE id=$1 RETURNING id",
            )
            .bind(project)
            .fetch_one(pool)
            .await
            .unwrap();
            sqlx::query("UPDATE checkout_sync_jobs SET auto_merge=true,
                sync_config=jsonb_set(sync_config, '{gitea,auto_merge}', 'true') WHERE id=$1 RETURNING id")
                .bind(id).fetch_one(pool).await.unwrap();
        }
        assert!(worker.claim().await.is_none());
        let row: (String, i32, bool, String) = sqlx::query_as(
            "SELECT status,attempt,lease_id IS NULL,last_error_code FROM checkout_sync_jobs WHERE id=$1",
        ).bind(id).fetch_one(pool).await.unwrap();
        assert_eq!(
            row,
            (
                "needs_attention".to_owned(),
                0,
                true,
                "sync_target_changed".to_owned()
            )
        );
        assert_eq!(gitea.request_count(), 0);
    }
}

#[tokio::test]
async fn protected_integration_rejects_a_different_pr_number_even_with_identical_refs_and_sha() {
    let Some(db) = migrated_test_db_or_skip("ats161_wrong_number").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake(),
        gitea_client(),
    );
    let pool = &app.pool;
    let email = "number-owner@example.test";
    let owner = seed_account(pool, email, "owner").await;
    let project = seed_project(pool, "number-check", "PR number", owner).await;
    set_project_repository_url(pool, project, &gitea.base_url).await;
    let session = login(&app, email).await;
    create_binding(&app, &session, project, &gitea.base_url).await;
    let response = patch_project_settings(
        &app,
        &session,
        project,
        protected_settings(&gitea.base_url, false),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let (task, run) =
        seed_verified_merge(pool, project, "Merge", MERGE_A, Some(0), Some("approve")).await;
    let job = enqueue_sync(pool, project, task, run, owner, MERGE_A).await;
    let branch = protected_integration_branch_name(None, MERGE_A).unwrap();
    gitea.set_branch_head(&branch, MERGE_A);
    let worker = worker_http(&app, pool, project, owner).await;
    let dispatch = worker.claim().await.unwrap();
    let posted = worker
        .submit(
            &job,
            &dispatch,
            json!({
                "status":"awaiting_merge", "remote_ref":format!("refs/heads/{branch}"),
                "remote_head":MERGE_A, "integration_branch":branch, "local_merge_commit":MERGE_A
            }),
        )
        .await;
    assert_eq!(posted.status, StatusCode::OK, "{}", posted.text);
    let number = posted.body["job"]["pull_request_number"].as_u64().unwrap();
    gitea.mark_merged(number, REMOTE_MERGE_A);
    gitea.state.lock().unwrap().substitute_number = Some(number + 1);
    let report = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates/checkout-sync/reconcile",
        session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(report.status, StatusCode::OK, "{}", report.text);
    let saved = CheckoutSyncService::new(pool.clone())
        .get_job(Uuid::parse_str(&job).unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(saved.pull_request_number, Some(number));
    assert_eq!(saved.status, CheckoutSyncStatus::NeedsAttention);
    assert!(saved.remote_merge_commit.is_none());
    assert!(saved.merge_verified_at.is_none());
    assert!(worker.claim().await.is_none());
    assert_eq!(gitea.merge_calls(), 0);
    assert_eq!(gitea.create_calls(), 1);
    assert_eq!(event_count(pool, project, EVENT_PR_MERGED).await, 0);
    assert_eq!(event_count(pool, project, EVENT_SYNC_COMPLETED).await, 0);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn protected_integration_pr_merge_verification_retry_and_audit_linkage() {
    let Some(db) = migrated_test_db_or_skip("ats161_pr_flow").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake(),
        gitea_client(),
    );
    let pool = app.pool.clone();
    let owner = seed_account(&pool, "ats161-flow-owner@example.test", "owner").await;
    let project = seed_project(&pool, "ats161-flow", "AT-S16.1 Flow", owner).await;
    set_project_repository_url(&pool, project, &gitea.base_url).await;
    let owner_session = login(&app, "ats161-flow-owner@example.test").await;
    let _binding = create_binding(&app, &owner_session, project, &gitea.base_url).await;
    let configured = patch_project_settings(
        &app,
        &owner_session,
        project,
        protected_settings(&gitea.base_url, false),
    )
    .await;
    assert_eq!(
        configured.status,
        StatusCode::OK,
        "body: {}",
        configured.text
    );

    let (task_id, run_id) =
        seed_verified_merge(&pool, project, "Merge A", MERGE_A, Some(0), Some("approve")).await;
    let job_id = enqueue_sync(&pool, project, task_id, run_id, owner, MERGE_A).await;
    let integration_branch =
        protected_integration_branch_name(Some("atrium/integration"), MERGE_A).expect("branch");
    gitea.set_branch_head(&integration_branch, MERGE_A);
    let service = CheckoutSyncService::new(pool.clone());
    let job_view = service
        .get_job(Uuid::parse_str(&job_id).expect("uuid"))
        .await
        .expect("get")
        .expect("job");
    assert_eq!(
        job_view.integration_branch.as_deref(),
        Some(integration_branch.as_str())
    );
    assert_eq!(job_view.protected_base_branch.as_deref(), Some("dev"));
    assert_eq!(job_view.sync_mode.as_str(), "protected_integration");
    assert_eq!(job_view.sync_phase.as_str(), "push");
    assert!(!job_view.auto_merge);

    let worker = worker_http(&app, &pool, project, owner).await;
    assert!(
        worker.claim_with(false).await.is_none(),
        "a legacy worker would push directly to dev"
    );
    let dispatch = worker.claim().await.expect("claim push");
    assert_eq!(dispatch["attempt"], 1);
    assert_eq!(dispatch["sync_mode"], "protected_integration");
    assert_eq!(dispatch["sync_phase"], "push");
    assert_eq!(dispatch["integration_branch"], integration_branch);
    assert_eq!(dispatch["protected_base_branch"], "dev");
    assert_eq!(dispatch["target_branch"], "dev");
    assert_eq!(dispatch["target_commit"], MERGE_A);
    assert_eq!(dispatch["reviewed_base_commit"], "0".repeat(40));
    assert_eq!(dispatch["reviewed_head_commit"], MERGE_A);

    // Premature success before PR merge is rejected (no sync/success event).
    let premature = worker
        .submit(
            &job_id,
            &dispatch,
            json!({
                "status": "succeeded",
                "remote_ref": format!("refs/heads/{integration_branch}"),
                "remote_head": MERGE_A,
                "ancestry_verified": true,
            }),
        )
        .await;
    premature.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(event_count(&pool, project, EVENT_SYNC_COMPLETED).await, 0);

    // Awaiting-merge push result creates the PR once; auto_merge disabled -> no merge call.
    let awaiting_payload = json!({
        "status": "awaiting_merge",
        "remote_ref": format!("refs/heads/{integration_branch}"),
        "remote_head": MERGE_A,
        "integration_branch": integration_branch,
        "local_merge_commit": MERGE_A,
    });
    let awaiting = worker
        .submit(&job_id, &dispatch, awaiting_payload.clone())
        .await;
    assert_eq!(awaiting.status, StatusCode::OK, "body: {}", awaiting.text);
    assert_eq!(awaiting.body["status"], "awaiting_merge");
    assert_eq!(awaiting.body["job"]["pull_request_number"], 1);
    assert_eq!(awaiting.body["job"]["local_merge_commit"], MERGE_A);
    assert_eq!(awaiting.body["job"]["auto_merge"], false);
    assert_eq!(gitea.pull_count(), 1);
    assert_eq!(gitea.create_calls(), 1);
    assert_eq!(
        gitea.merge_calls(),
        0,
        "auto_merge disabled never calls merge"
    );
    let pr_url = awaiting.body["job"]["pull_request_url"]
        .as_str()
        .expect("pr url")
        .to_owned();
    assert_eq!(pr_url, format!("{}/org/repo/pulls/1", gitea.base_url));
    assert!(!awaiting.text.contains(GITEA_SECRET));

    // Retry/replay of the same result never duplicates the PR or its events/audit.
    let replay = worker.submit(&job_id, &dispatch, awaiting_payload).await;
    assert_eq!(replay.status, StatusCode::OK, "body: {}", replay.text);
    assert_eq!(replay.body["job"]["job_id"], job_id);
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(gitea.pull_count(), 1);
    assert_eq!(gitea.create_calls(), 1);
    assert_eq!(event_count(&pool, project, EVENT_PR_CREATED).await, 1);
    assert_eq!(audit_count(&pool, project, EVENT_PR_CREATED).await, 1);

    // The PR and its verification still refer to the task. Even with no
    // running worker, deleting the task or project would orphan publication.
    seed_project(&pool, "another-active", "Another active project", owner).await;
    for (path, title) in [
        (format!("/api/v1/tasks/{task_id}"), "Merge A"),
        (format!("/api/v1/projects/{project}"), "AT-S16.1 Flow"),
    ] {
        let purge = send_json(
            &app,
            Method::POST,
            &format!("{path}/permanent-delete"),
            owner_session.mutation_headers(),
            Some(&json!({"confirmation":title})),
        )
        .await;
        purge.assert_error(StatusCode::CONFLICT, "conflict");
        assert_eq!(
            purge.body["error"]["details"]["source"], "checkout_sync",
            "{}",
            purge.text
        );
        let remove = send(
            &app,
            Method::DELETE,
            &path,
            owner_session.mutation_headers(),
            None,
        )
        .await;
        assert_eq!(
            remove.status,
            StatusCode::CONFLICT,
            "{path}: {}",
            remove.text
        );
    }

    // Re-find an existing PR (e.g. restart after PR creation before DB update) without creating
    // a duplicate: pre-seed a matching PR for a second approved commit.
    let (task_b, run_b) =
        seed_verified_merge(&pool, project, "Merge B", MERGE_B, Some(0), Some("approve")).await;
    let branch_b =
        protected_integration_branch_name(Some("atrium/integration"), MERGE_B).expect("branch b");
    gitea.set_branch_head(&branch_b, MERGE_B);
    let existing_number = gitea.seed_existing_pull(&branch_b, MERGE_B, "dev", false, None);
    let job_b = enqueue_sync(&pool, project, task_b, run_b, owner, MERGE_B).await;
    let worker_b = worker_http(&app, &pool, project, owner).await;
    let dispatch_b = worker_b.claim().await.expect("claim b");
    let awaited_b = worker_b
        .submit(
            &job_b,
            &dispatch_b,
            json!({
                "status": "awaiting_merge",
                "remote_ref": format!("refs/heads/{branch_b}"),
                "remote_head": MERGE_B,
                "integration_branch": branch_b,
                "local_merge_commit": MERGE_B,
            }),
        )
        .await;
    assert_eq!(awaited_b.status, StatusCode::OK, "body: {}", awaited_b.text);
    assert_eq!(
        awaited_b.body["job"]["pull_request_number"],
        existing_number
    );
    assert_eq!(
        gitea.create_calls(),
        1,
        "existing PR re-found, no duplicate create"
    );
    assert_eq!(gitea.pull_count(), 2);

    // Gitea externally merges PR #1 with a real remote merge SHA different from the local
    // approved SHA; reconcile verifies head/base and records both SHAs before worker ancestry.
    gitea.mark_merged(1, REMOTE_MERGE_A);
    let before = gitea.request_count();
    let mut locked = pool.begin().await.unwrap();
    sqlx::query("SELECT project_id FROM project_loops WHERE project_id=$1 FOR UPDATE")
        .bind(project)
        .fetch_one(locked.as_mut())
        .await
        .unwrap();
    let concurrent = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates/checkout-sync/reconcile",
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(concurrent.status, StatusCode::OK);
    assert_eq!(concurrent.body["polled_jobs"], 0);
    assert_eq!(gitea.request_count(), before);
    locked.rollback().await.unwrap();
    sqlx::query("UPDATE project_loops SET only_generation_job_id=$2, generation_attempts_used=0 WHERE project_id=$1")
        .bind(project).bind(Uuid::now_v7()).execute(&pool).await.unwrap();
    let preview = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates/checkout-sync/reconcile",
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(preview.status, StatusCode::OK, "{}", preview.text);
    assert_eq!(
        gitea.request_count(),
        before,
        "preview must prevent Gitea mutations and requests"
    );
    assert_eq!(preview.body["polled_jobs"], 0);
    assert_eq!(event_count(&pool, project, EVENT_PR_MERGED).await, 0);
    sqlx::query("UPDATE project_loops SET only_generation_job_id=NULL, generation_attempts_used=NULL WHERE project_id=$1")
        .bind(project).execute(&pool).await.unwrap();
    let archived = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/archive"),
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(archived.status, StatusCode::OK, "{}", archived.text);
    let paused = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates/checkout-sync/reconcile",
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(paused.status, StatusCode::OK);
    assert_eq!(paused.body["polled_jobs"], 0);
    assert_eq!(gitea.request_count(), before);
    let restored = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/restore"),
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(restored.status, StatusCode::OK, "{}", restored.text);
    let reconciled = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates/checkout-sync/reconcile",
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(
        reconciled.status,
        StatusCode::OK,
        "body: {}",
        reconciled.text
    );
    assert!(reconciled.body["merged_jobs"].as_u64().unwrap_or(0) >= 1);

    let job_a_view = service
        .get_job(Uuid::parse_str(&job_id).expect("uuid"))
        .await
        .expect("get")
        .expect("job");
    assert_eq!(job_a_view.status, CheckoutSyncStatus::Queued);
    assert_eq!(job_a_view.sync_phase.as_str(), "verify_merge");
    assert_eq!(job_a_view.local_merge_commit.as_deref(), Some(MERGE_A));
    assert_eq!(
        job_a_view.remote_merge_commit.as_deref(),
        Some(REMOTE_MERGE_A)
    );
    assert_eq!(event_count(&pool, project, EVENT_PR_MERGED).await, 1);
    assert_eq!(audit_count(&pool, project, EVENT_PR_MERGED).await, 1);
    let merged_audit: Value = sqlx::query_scalar(
        "SELECT metadata FROM audit_events WHERE project_id = $1 AND action = $2 ORDER BY id DESC LIMIT 1",
    )
    .bind(project)
    .bind(EVENT_PR_MERGED)
    .fetch_one(&pool)
    .await
    .expect("merged audit");
    assert_eq!(merged_audit["local_merge_commit"], MERGE_A);
    assert_eq!(merged_audit["remote_merge_commit"], REMOTE_MERGE_A);
    assert_eq!(merged_audit["pull_request_number"], 1);
    assert!(!merged_audit.to_string().contains(GITEA_SECRET));

    // Claim verify_merge phase; ancestry_verified=false cannot complete.
    assert!(
        worker.claim_with(false).await.is_none(),
        "legacy worker must never handle verify_merge"
    );
    let verify_dispatch = worker.claim().await.expect("claim verify");
    assert_eq!(verify_dispatch["sync_phase"], "verify_merge");
    assert_eq!(verify_dispatch["local_merge_commit"], MERGE_A);
    assert_eq!(verify_dispatch["remote_merge_commit"], REMOTE_MERGE_A);
    assert_eq!(verify_dispatch["target_branch"], "dev");
    assert_eq!(verify_dispatch["target_commit"], MERGE_A);

    let unverified = worker
        .submit(
            &job_id,
            &verify_dispatch,
            json!({
                "status": "succeeded",
                "remote_ref": "refs/heads/dev",
                "remote_head": REMOTE_MERGE_A,
                "integration_branch": integration_branch,
                "local_merge_commit": MERGE_A,
                "remote_merge_commit": REMOTE_MERGE_A,
                "ancestry_verified": false,
            }),
        )
        .await;
    unverified.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    // Malformed results leave the current lease intact and grant no proof of delivery.
    for (field, invalid) in [
        ("remote_ref", Value::Null),
        ("remote_ref", json!("refs/heads/other")),
        ("integration_branch", Value::Null),
        ("integration_branch", json!("atrium/integration/wrong")),
        ("local_merge_commit", Value::Null),
        ("remote_merge_commit", Value::Null),
        ("local_merge_commit", json!(MERGE_B)),
        ("remote_merge_commit", json!(REMOTE_MERGE_B)),
        ("error_code", json!("remote_changed")),
        ("retryable", json!(true)),
    ] {
        let mut payload = json!({
            "status":"succeeded","remote_ref":"refs/heads/dev","remote_head":REMOTE_MERGE_A,
            "integration_branch":integration_branch,"local_merge_commit":MERGE_A,
            "remote_merge_commit":REMOTE_MERGE_A, "ancestry_verified":true
        });
        payload[field] = invalid;
        worker
            .submit(&job_id, &verify_dispatch, payload)
            .await
            .assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
    assert_eq!(event_count(&pool, project, EVENT_SYNC_COMPLETED).await, 0);
    let succeeded = worker
        .submit(
            &job_id,
            &verify_dispatch,
            json!({
                "status": "succeeded",
                "remote_ref": "refs/heads/dev",
                "remote_head": REMOTE_MERGE_A,
                "integration_branch": integration_branch,
                "local_merge_commit": MERGE_A,
                "remote_merge_commit": REMOTE_MERGE_A,
                "ancestry_verified": true,
            }),
        )
        .await;
    assert_eq!(succeeded.status, StatusCode::OK, "body: {}", succeeded.text);
    assert_eq!(succeeded.body["status"], "succeeded");
    assert_eq!(succeeded.body["job"]["local_merge_commit"], MERGE_A);
    assert_eq!(succeeded.body["job"]["remote_merge_commit"], REMOTE_MERGE_A);
    assert!(succeeded.body["job"]["merge_verified_at"].is_string());
    assert!(!succeeded.text.contains(GITEA_SECRET));
    assert_eq!(event_count(&pool, project, EVENT_SYNC_COMPLETED).await, 1);
    assert_eq!(audit_count(&pool, project, EVENT_SYNC_COMPLETED).await, 1);
    let completed_audit: Value = sqlx::query_scalar(
        "SELECT metadata FROM audit_events WHERE project_id = $1 AND action = $2 ORDER BY id DESC LIMIT 1",
    )
    .bind(project)
    .bind(EVENT_SYNC_COMPLETED)
    .fetch_one(&pool)
    .await
    .expect("completed audit");
    assert_eq!(completed_audit["local_merge_commit"], MERGE_A);
    assert_eq!(completed_audit["remote_merge_commit"], REMOTE_MERGE_A);

    // Different identity cannot record success (no duplicate success event).
    let replay = worker
        .submit(
            &job_id,
            &verify_dispatch,
            json!({
                "status": "succeeded",
                "remote_ref": "refs/heads/dev",
                "remote_head": REMOTE_MERGE_A,
                "integration_branch": integration_branch,
                "local_merge_commit": MERGE_A,
                "remote_merge_commit": REMOTE_MERGE_A,
                "ancestry_verified": true,
            }),
        )
        .await;
    assert_eq!(replay.status, StatusCode::OK, "body: {}", replay.text);
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(event_count(&pool, project, EVENT_SYNC_COMPLETED).await, 1);

    // No deployment was created and no secret was persisted anywhere.
    let deployments: i64 = sqlx::query_scalar("SELECT count(*) FROM environment_deployments")
        .fetch_one(&pool)
        .await
        .expect("deployments");
    assert_eq!(deployments, 0);
    let persisted: String = sqlx::query_scalar(
        "SELECT concat_ws(' ', coalesce(result::text,''), coalesce(last_error_message,''), \
         coalesce(pull_request_url,'')) FROM checkout_sync_jobs WHERE id = $1",
    )
    .bind(Uuid::parse_str(&job_id).expect("uuid"))
    .fetch_one(&pool)
    .await
    .expect("persisted");
    assert!(!persisted.contains(GITEA_SECRET));
    let audit_text: String = sqlx::query_scalar(
        "SELECT coalesce(string_agg(metadata::text, ' '), '') FROM audit_events WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(&pool)
    .await
    .expect("audit text");
    assert!(!audit_text.contains(GITEA_SECRET));
    let event_text: String = sqlx::query_scalar(
        "SELECT coalesce(string_agg(payload::text, ' '), '') FROM events WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(&pool)
    .await
    .expect("event text");
    assert!(!event_text.contains(GITEA_SECRET));
    assert!(!gitea.recorded_payloads().contains(GITEA_SECRET));

    // Project scope: a worker token for another project cannot claim job B.
    let other_project = seed_project(&pool, "ats161-other", "AT-S16.1 Other", owner).await;
    let other_worker = worker_http(&app, &pool, other_project, owner).await;
    assert!(other_worker.claim().await.is_none());
}

#[tokio::test]
async fn offline_worker_recovery_preserves_unknown_remote_state_and_refuses_a_late_result() {
    let Some(db) = migrated_test_db_or_skip("ats161_offline").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake(),
        gitea_client(),
    );
    let pool = &app.pool;
    let account = "delivery-recovery@example.test";
    let owner = seed_account(pool, account, "owner").await;
    let project = seed_project(pool, "publication-recovery", "Recover delivery", owner).await;
    set_project_repository_url(pool, project, &gitea.base_url).await;
    let session = login(&app, account).await;
    create_binding(&app, &session, project, &gitea.base_url).await;
    let response = patch_project_settings(
        &app,
        &session,
        project,
        protected_settings(&gitea.base_url, false),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK);
    let worker = worker_http(&app, pool, project, owner).await;
    let (task, run) =
        seed_verified_merge(pool, project, "Base", MERGE_A, Some(0), Some("approve")).await;
    let job = enqueue_sync(pool, project, task, run, owner, MERGE_A).await;
    let service = CheckoutSyncService::new(pool.clone());
    let id = Uuid::parse_str(&job).unwrap();
    let mut time = now();
    for attempt in 1..=3 {
        // The third recovery reaches the exact five-minute offline threshold.
        // A returning worker has to advertise availability before a new push.
        if attempt == 3 {
            assert!(worker.claim().await.is_none());
            sqlx::query("UPDATE workers SET last_heartbeat_at=$2 WHERE id=$1 RETURNING id")
                .bind(worker.worker_id)
                .bind(time)
                .fetch_one(pool)
                .await
                .unwrap();
        }
        let claim = worker.claim().await.unwrap();
        let branch = claim["integration_branch"].as_str().unwrap();
        assert_eq!(claim["attempt"], attempt);
        assert!(claim["lease_issued_at"].is_string());
        // A successful push can precede a crash. The server hasn't received a result.
        gitea.set_branch_head(branch, MERGE_A);
        time += time::Duration::seconds(120);
        app.set_now(time);
        for _ in 0..2 {
            let report = atrium_server::updates::reconcile_protected_checkout_sync_once(&app.state)
                .await
                .unwrap();
            assert_eq!(report.polled_jobs, 0);
        }
        let persisted = service.get_job(id).await.unwrap().unwrap();
        assert_eq!(persisted.last_error_code.as_deref(), Some("lease_expired"));
        assert_eq!(
            persisted.status,
            if attempt < 3 {
                CheckoutSyncStatus::Queued
            } else {
                CheckoutSyncStatus::Failed
            }
        );
        let late = worker
            .submit(
                &job,
                &claim,
                json!({
                    "status":"awaiting_merge", "remote_ref":format!("refs/heads/{branch}"),
                    "remote_head":MERGE_A, "integration_branch":branch,"local_merge_commit":MERGE_A,
                }),
            )
            .await;
        assert_eq!(late.status, StatusCode::CONFLICT, "{}", late.text);
        // The server recorded this expiry on its own. It cannot acknowledge
        // the worker's later message as if that message caused the failure.
        let expired = worker
            .submit(
                &job,
                &claim,
                json!({
                    "status":"failed","error_code":"lease_expired","retryable":true,
                }),
            )
            .await;
        assert_eq!(expired.status, StatusCode::CONFLICT, "{}", expired.text);
        assert!(worker.claim().await.is_none());
        time += time::Duration::seconds(30);
        app.set_now(time);
    }
    assert_eq!(
        event_count(pool, project, EVENT_SYNC_RETRY_SCHEDULED).await,
        2
    );
    assert_eq!(event_count(pool, project, EVENT_SYNC_FAILED).await, 1);
    assert_eq!(event_count(pool, project, EVENT_SYNC_COMPLETED).await, 0);
    let event: Value =
        sqlx::query_scalar("SELECT payload FROM events WHERE project_id=$1 AND type=$2")
            .bind(project)
            .bind(EVENT_SYNC_FAILED)
            .fetch_one(pool)
            .await
            .unwrap();
    assert!(
        event["remote_unchanged"].is_null(),
        "lost worker cannot prove remote state"
    );
    assert_eq!(gitea.request_count(), 0);
    assert!(worker.claim().await.is_none());
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn protected_integration_waits_for_an_unpublished_base_without_spending_an_attempt() {
    let Some(db) = migrated_test_db_or_skip("ats161_wait_base").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake(),
        gitea_client(),
    );
    let pool = &app.pool;
    let account = "publication-order@example.test";
    let owner = seed_account(pool, account, "owner").await;
    let project = seed_project(pool, "publication-order", "Ordered delivery", owner).await;
    set_project_repository_url(pool, project, &gitea.base_url).await;
    let session = login(&app, account).await;
    create_binding(&app, &session, project, &gitea.base_url).await;
    let response = patch_project_settings(
        &app,
        &session,
        project,
        protected_settings(&gitea.base_url, false),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK);
    let worker = worker_http(&app, pool, project, owner).await;
    let (a, run) =
        seed_verified_merge(pool, project, "Base", MERGE_A, Some(0), Some("approve")).await;
    let job = enqueue_sync(pool, project, a, run, owner, MERGE_A).await;
    let claim = worker.claim().await.unwrap();
    let branch = claim["integration_branch"].as_str().unwrap();
    gitea.set_branch_head(branch, MERGE_A);
    let (b, next) = seed_verified_merge_with_evidence(
        pool,
        project,
        "Change on base",
        MERGE_B,
        MERGE_A,
        &"1".repeat(40),
        Some(0),
        Some("approve"),
    )
    .await;
    let dependent = enqueue_sync(pool, project, b, next, owner, MERGE_B).await;
    assert!(
        worker.claim().await.is_none(),
        "must not push a local-only parent while the first worker holds its lease"
    );
    let pushed = worker
        .submit(
            &job,
            &claim,
            json!({
                "status":"awaiting_merge", "remote_ref":format!("refs/heads/{branch}"),
                "remote_head":MERGE_A, "integration_branch":branch,"local_merge_commit":MERGE_A,
            }),
        )
        .await;
    assert_eq!(pushed.status, StatusCode::OK, "{}", pushed.text);
    assert!(
        worker.claim().await.is_none(),
        "an open PR does not put its head on dev"
    );
    gitea.mark_merged(1, REMOTE_MERGE_A);
    let report = atrium_server::updates::reconcile_protected_checkout_sync_once(&app.state)
        .await
        .unwrap();
    assert_eq!(report.merged_jobs, 1);
    let verify = worker.claim().await.unwrap();
    assert_eq!(verify["job_id"], job);
    assert_eq!(verify["sync_phase"], "verify_merge");
    assert!(
        worker.claim().await.is_none(),
        "the worker still has to verify the parent"
    );
    let result = worker
        .submit(
            &job,
            &verify,
            json!({
                "status":"succeeded","remote_ref":"refs/heads/dev","remote_head":REMOTE_MERGE_A,
                "integration_branch":branch,"local_merge_commit":MERGE_A,
                "remote_merge_commit":REMOTE_MERGE_A,"ancestry_verified":true,
            }),
        )
        .await;
    assert_eq!(result.status, StatusCode::OK, "{}", result.text);
    let available = worker.claim().await.unwrap();
    assert_eq!(available["job_id"], dependent);
    assert_eq!(available["attempt"], 1);
    assert_eq!(gitea.create_calls(), 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn protected_integration_native_auto_merge_respects_rejected_ci_and_retries() {
    let Some(db) = migrated_test_db_or_skip("ats161_auto_merge_ci").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake(),
        gitea_client(),
    );
    let pool = app.pool.clone();
    let owner = seed_account(&pool, "ats161-ci-owner@example.test", "owner").await;
    let project = seed_project(&pool, "ats161-ci", "AT-S16.1 CI", owner).await;
    set_project_repository_url(&pool, project, &gitea.base_url).await;
    let owner_session = login(&app, "ats161-ci-owner@example.test").await;
    let _binding = create_binding(&app, &owner_session, project, &gitea.base_url).await;
    let configured = patch_project_settings(
        &app,
        &owner_session,
        project,
        protected_settings(&gitea.base_url, true),
    )
    .await;
    assert_eq!(
        configured.status,
        StatusCode::OK,
        "body: {}",
        configured.text
    );

    let (task_id, run_id) =
        seed_verified_merge(&pool, project, "Merge B", MERGE_B, Some(0), Some("approve")).await;
    let job_id = enqueue_sync(&pool, project, task_id, run_id, owner, MERGE_B).await;
    let branch =
        protected_integration_branch_name(Some("atrium/integration"), MERGE_B).expect("branch");
    gitea.set_branch_head(&branch, MERGE_B);
    gitea.state.lock().expect("lock").reject_merge = true;

    let worker = worker_http(&app, &pool, project, owner).await;
    let dispatch = worker.claim().await.expect("claim");
    assert_eq!(dispatch["sync_mode"], "protected_integration");
    let awaiting = worker
        .submit(
            &job_id,
            &dispatch,
            json!({
                "status": "awaiting_merge",
                "remote_ref": format!("refs/heads/{branch}"),
                "remote_head": MERGE_B,
                "integration_branch": branch,
                "local_merge_commit": MERGE_B,
            }),
        )
        .await;
    assert_eq!(awaiting.status, StatusCode::OK, "body: {}", awaiting.text);
    assert_eq!(awaiting.body["status"], "awaiting_merge");
    assert_eq!(
        awaiting.body["job"]["last_error_code"],
        "pull_request_merge_rejected"
    );
    assert_eq!(awaiting.body["job"]["auto_merge"], true);
    assert_eq!(awaiting.body["job"]["auto_merge_armed"], false);
    assert!(awaiting.body["job"]["remote_merge_commit"].is_null());
    assert_eq!(
        event_count(&pool, project, EVENT_PR_MERGE_REJECTED).await,
        1
    );
    assert_eq!(event_count(&pool, project, EVENT_SYNC_COMPLETED).await, 0);
    assert_eq!(gitea.merge_calls(), 1);
    let mut merge_bodies = gitea.merge_bodies();
    let merge_body = merge_bodies.remove(0);
    assert_eq!(merge_body["do"], "merge");
    assert_eq!(merge_body["merge_when_checks_succeed"], true);
    assert_eq!(merge_body["head_commit_id"], MERGE_B);
    assert_eq!(merge_body["delete_branch_after_merge"], false);
    assert!(merge_body.get("force_merge").is_none());

    // Repeated reconcile while CI still rejected keeps the job un-synced and never duplicates PR.
    let still_rejected = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates/checkout-sync/reconcile",
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(
        still_rejected.status,
        StatusCode::OK,
        "body: {}",
        still_rejected.text
    );
    assert!(still_rejected.body["rejected_jobs"].as_u64().unwrap_or(0) >= 1);
    assert_eq!(gitea.merge_calls(), 2);
    assert_eq!(gitea.create_calls(), 1);
    assert_eq!(
        event_count(&pool, project, EVENT_PR_MERGE_REJECTED).await,
        1
    );
    assert_eq!(
        audit_count(&pool, project, EVENT_PR_MERGE_REJECTED).await,
        1
    );
    assert_eq!(event_count(&pool, project, EVENT_SYNC_COMPLETED).await, 0);
    let service = CheckoutSyncService::new(pool.clone());
    let still = service
        .get_job(Uuid::parse_str(&job_id).expect("uuid"))
        .await
        .expect("get")
        .expect("job");
    assert_eq!(still.status, CheckoutSyncStatus::AwaitingMerge);
    assert!(still.remote_merge_commit.is_none());

    // CI becomes green / Gitea merges PR with a different remote merge SHA; reconcile records
    // merge, re-arms native auto-merge, and lets the worker ancestry-verify exact success.
    gitea.state.lock().expect("lock").reject_merge = false;
    gitea.mark_merged(1, REMOTE_MERGE_B);
    let reconciled = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates/checkout-sync/reconcile",
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(
        reconciled.status,
        StatusCode::OK,
        "body: {}",
        reconciled.text
    );
    assert!(reconciled.body["merged_jobs"].as_u64().unwrap_or(0) >= 1);
    let verify = worker.claim().await.expect("claim verify");
    assert_eq!(verify["sync_phase"], "verify_merge");
    assert_eq!(verify["remote_merge_commit"], REMOTE_MERGE_B);
    let success = worker
        .submit(
            &job_id,
            &verify,
            json!({
                "status": "succeeded",
                "remote_ref": "refs/heads/dev",
                "remote_head": REMOTE_MERGE_B,
                "integration_branch": branch,
                "local_merge_commit": MERGE_B,
                "remote_merge_commit": REMOTE_MERGE_B,
                "ancestry_verified": true,
            }),
        )
        .await;
    assert_eq!(success.status, StatusCode::OK, "body: {}", success.text);
    assert_eq!(success.body["status"], "succeeded");
    assert_eq!(success.body["job"]["remote_merge_commit"], REMOTE_MERGE_B);
    assert_eq!(event_count(&pool, project, EVENT_SYNC_COMPLETED).await, 1);
}

#[tokio::test]
async fn protected_integration_rejects_fork_identity_stale_direct_and_reconcile_identity_mismatch()
{
    let Some(db) = migrated_test_db_or_skip("ats161_repo_identity").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake(),
        gitea_client(),
    );
    let pool = app.pool.clone();
    let owner = seed_account(&pool, "ats161-identity-owner@example.test", "owner").await;
    let project = seed_project(
        &pool,
        "ats161-identity",
        "AT-S16.1 Repository Identity",
        owner,
    )
    .await;
    set_project_repository_url(&pool, project, &gitea.base_url).await;
    let owner_session = login(&app, "ats161-identity-owner@example.test").await;

    // A direct job recorded before the owner enables protected integration mode is stale after the
    // switch and must never be dispatched, even though the project/remote is otherwise valid.
    let stale_commit = "d".repeat(40);
    let (stale_task, stale_run) = seed_verified_merge(
        &pool,
        project,
        "Stale direct",
        &stale_commit,
        Some(0),
        Some("approve"),
    )
    .await;
    let stale_job = enqueue_sync(&pool, project, stale_task, stale_run, owner, &stale_commit).await;
    let _binding = create_binding(&app, &owner_session, project, &gitea.base_url).await;
    let configured = patch_project_settings(
        &app,
        &owner_session,
        project,
        protected_settings(&gitea.base_url, true),
    )
    .await;
    assert_eq!(
        configured.status,
        StatusCode::OK,
        "body: {}",
        configured.text
    );
    let worker = worker_http(&app, &pool, project, owner).await;
    let requests_before_claim = gitea.request_count();
    assert!(
        worker.claim().await.is_none(),
        "stale direct job must not be leased after protected mode is enabled"
    );
    let stale_view = CheckoutSyncService::new(pool.clone())
        .get_job(Uuid::parse_str(&stale_job).expect("uuid"))
        .await
        .expect("get")
        .expect("job");
    assert_eq!(stale_view.status, CheckoutSyncStatus::NeedsAttention);
    assert_eq!(
        stale_view.last_error_code.as_deref(),
        Some("sync_mode_stale")
    );
    assert_eq!(gitea.request_count(), requests_before_claim);

    // A fork PR with the same branch/ref/SHA in the repository list must never be selected or
    // armed for native auto-merge; a correct PR in the authorized repository is created instead.
    let (task_a, run_a) =
        seed_verified_merge(&pool, project, "Merge A", MERGE_A, Some(0), Some("approve")).await;
    let job_a = enqueue_sync(&pool, project, task_a, run_a, owner, MERGE_A).await;
    let branch_a =
        protected_integration_branch_name(Some("atrium/integration"), MERGE_A).expect("branch a");
    gitea.set_branch_head(&branch_a, MERGE_A);
    let fork_pr = gitea.seed_existing_pull_with_repos(
        &branch_a,
        MERGE_A,
        Some("fork/repo"),
        "dev",
        Some("org/repo"),
        false,
        None,
    );
    let dispatch_a = worker.claim().await.expect("claim authorized PR job");
    let awaited_a = worker
        .submit(
            &job_a,
            &dispatch_a,
            json!({
                "status": "awaiting_merge",
                "remote_ref": format!("refs/heads/{branch_a}"),
                "remote_head": MERGE_A,
                "integration_branch": branch_a,
                "local_merge_commit": MERGE_A,
            }),
        )
        .await;
    assert_eq!(awaited_a.status, StatusCode::OK, "body: {}", awaited_a.text);
    assert_eq!(awaited_a.body["status"], "awaiting_merge");
    let created_number = awaited_a.body["job"]["pull_request_number"]
        .as_u64()
        .expect("created pr number");
    assert_ne!(created_number, fork_pr, "fork PR must not be selected");
    assert_eq!(gitea.create_calls(), 1);
    assert_eq!(gitea.pull_count(), 2);
    assert_eq!(awaited_a.body["job"]["auto_merge_armed"], true);
    assert_eq!(
        gitea.merge_pull_numbers(),
        vec![created_number],
        "only the authorized-repository PR may be armed for auto-merge"
    );
    assert_eq!(event_count(&pool, project, EVENT_PR_CREATED).await, 1);

    // A matching PR payload missing either repository identity fails closed: the job is never
    // considered synced and no PR is created or armed for it.
    let (task_b, run_b) =
        seed_verified_merge(&pool, project, "Merge B", MERGE_B, Some(0), Some("approve")).await;
    let job_b = enqueue_sync(&pool, project, task_b, run_b, owner, MERGE_B).await;
    let branch_b =
        protected_integration_branch_name(Some("atrium/integration"), MERGE_B).expect("branch b");
    gitea.set_branch_head(&branch_b, MERGE_B);
    gitea.seed_existing_pull_with_repos(
        &branch_b,
        MERGE_B,
        None,
        "dev",
        Some("org/repo"),
        false,
        None,
    );
    let worker_b = worker_http(&app, &pool, project, owner).await;
    let dispatch_b = worker_b.claim().await.expect("claim identityless job");
    let merges_before = gitea.merge_calls();
    let creates_before = gitea.create_calls();
    let identityless = worker_b
        .submit(
            &job_b,
            &dispatch_b,
            json!({
                "status": "awaiting_merge",
                "remote_ref": format!("refs/heads/{branch_b}"),
                "remote_head": MERGE_B,
                "integration_branch": branch_b,
                "local_merge_commit": MERGE_B,
            }),
        )
        .await;
    assert_eq!(
        identityless.status,
        StatusCode::OK,
        "body: {}",
        identityless.text
    );
    assert_eq!(identityless.body["status"], "needs_attention");
    assert_eq!(
        identityless.body["job"]["last_error_code"],
        "pull_request_rejected"
    );
    assert_eq!(gitea.create_calls(), creates_before);
    assert_eq!(gitea.merge_calls(), merges_before);
    assert!(identityless.body["job"]["remote_merge_commit"].is_null());
    // Remove the malformed identityless PR so subsequent jobs can list the repository cleanly.
    gitea
        .state
        .lock()
        .expect("lock")
        .pulls
        .retain(|pull| pull.head_repo.is_some());

    // Reconciliation also re-validates repository identity; tampering a stored PR to a fork
    // repository fails closed without merging or marking the job synced.
    let commit_c = "c".repeat(40);
    let (task_c, run_c) = seed_verified_merge(
        &pool,
        project,
        "Merge C",
        &commit_c,
        Some(0),
        Some("approve"),
    )
    .await;
    let job_c = enqueue_sync(&pool, project, task_c, run_c, owner, &commit_c).await;
    let branch_c =
        protected_integration_branch_name(Some("atrium/integration"), &commit_c).expect("branch c");
    gitea.set_branch_head(&branch_c, &commit_c);
    let worker_c = worker_http(&app, &pool, project, owner).await;
    let dispatch_c = worker_c
        .claim()
        .await
        .expect("claim reconcile identity job");
    let awaited_c = worker_c
        .submit(
            &job_c,
            &dispatch_c,
            json!({
                "status": "awaiting_merge",
                "remote_ref": format!("refs/heads/{branch_c}"),
                "remote_head": commit_c,
                "integration_branch": branch_c,
                "local_merge_commit": commit_c,
            }),
        )
        .await;
    assert_eq!(awaited_c.status, StatusCode::OK, "body: {}", awaited_c.text);
    let pr_c = awaited_c.body["job"]["pull_request_number"]
        .as_u64()
        .expect("pr c");
    {
        let mut state = gitea.state.lock().expect("lock");
        let pull = state
            .pulls
            .iter_mut()
            .find(|pull| pull.number == pr_c)
            .expect("pull c");
        pull.head_repo = Some("fork/repo".to_owned());
    }
    let merges_before_reconcile = gitea.merge_calls();
    let reconciled = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates/checkout-sync/reconcile",
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(
        reconciled.status,
        StatusCode::OK,
        "body: {}",
        reconciled.text
    );
    assert!(
        reconciled.body["needs_attention_jobs"]
            .as_u64()
            .unwrap_or(0)
            >= 1
    );
    assert_eq!(gitea.merge_calls(), merges_before_reconcile);
    let view_c = CheckoutSyncService::new(pool.clone())
        .get_job(Uuid::parse_str(&job_c).expect("uuid"))
        .await
        .expect("get")
        .expect("job");
    assert_eq!(view_c.status, CheckoutSyncStatus::NeedsAttention);
    assert!(view_c.remote_merge_commit.is_none());
    assert_eq!(event_count(&pool, project, EVENT_SYNC_COMPLETED).await, 0);
}

#[tokio::test]
async fn protected_integration_fails_closed_on_review_target_pr_and_binding_mismatch() {
    let Some(db) = migrated_test_db_or_skip("ats161_fail_closed").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake(),
        gitea_client(),
    );
    let pool = app.pool.clone();
    let owner = seed_account(&pool, "ats161-closed-owner@example.test", "owner").await;
    let project = seed_project(&pool, "ats161-closed", "AT-S16.1 Fail Closed", owner).await;
    set_project_repository_url(&pool, project, &gitea.base_url).await;
    let owner_session = login(&app, "ats161-closed-owner@example.test").await;
    let binding_id = create_binding(&app, &owner_session, project, &gitea.base_url).await;
    let configured = patch_project_settings(
        &app,
        &owner_session,
        project,
        protected_settings(&gitea.base_url, false),
    )
    .await;
    assert_eq!(
        configured.status,
        StatusCode::OK,
        "body: {}",
        configured.text
    );

    // 1. Missing/rejected review evidence: push result must not create a PR or succeed.
    let (bad_task, bad_run) =
        seed_verified_merge(&pool, project, "Unreviewed", MERGE_A, Some(0), None).await;
    let bad_job = enqueue_sync(&pool, project, bad_task, bad_run, owner, MERGE_A).await;
    let branch_a =
        protected_integration_branch_name(Some("atrium/integration"), MERGE_A).expect("branch");
    gitea.set_branch_head(&branch_a, MERGE_A);
    let worker = worker_http(&app, &pool, project, owner).await;
    let requests_before = gitea.request_count();
    assert!(
        worker.claim().await.is_none(),
        "unreviewed protected job must be rejected before dispatch; no worker may claim it"
    );
    let bad_view = CheckoutSyncService::new(pool.clone())
        .get_job(Uuid::parse_str(&bad_job).expect("uuid"))
        .await
        .expect("get")
        .expect("job");
    assert_eq!(bad_view.status, CheckoutSyncStatus::NeedsAttention);
    assert_eq!(
        bad_view.last_error_code.as_deref(),
        Some("review_evidence_missing")
    );
    assert_eq!(gitea.request_count(), requests_before);
    assert_eq!(gitea.create_calls(), 0);

    // 2. Valid job awaiting merge: PR head/base mismatch on reconcile fails closed.
    let (task_b, run_b) =
        seed_verified_merge(&pool, project, "Merge B", MERGE_B, Some(0), Some("approve")).await;
    let job_b = enqueue_sync(&pool, project, task_b, run_b, owner, MERGE_B).await;
    let branch_b =
        protected_integration_branch_name(Some("atrium/integration"), MERGE_B).expect("branch b");
    gitea.set_branch_head(&branch_b, MERGE_B);
    let worker_b = worker_http(&app, &pool, project, owner).await;
    let dispatch_b = worker_b.claim().await.expect("claim b");
    let awaited_b = worker_b
        .submit(
            &job_b,
            &dispatch_b,
            json!({
                "status": "awaiting_merge",
                "remote_ref": format!("refs/heads/{branch_b}"),
                "remote_head": MERGE_B,
                "integration_branch": branch_b,
                "local_merge_commit": MERGE_B,
            }),
        )
        .await;
    assert_eq!(awaited_b.status, StatusCode::OK, "body: {}", awaited_b.text);
    let pr_number = awaited_b.body["job"]["pull_request_number"]
        .as_u64()
        .expect("pr number");
    // Tamper Gitea PR base ref to a different target.
    {
        let mut state = gitea.state.lock().expect("lock");
        let pull = state
            .pulls
            .iter_mut()
            .find(|pull| pull.number == pr_number)
            .expect("pull");
        pull.base_ref = "release".to_owned();
    }
    let before_reconcile = gitea.request_count();
    let wrong_target = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates/checkout-sync/reconcile",
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(
        wrong_target.status,
        StatusCode::OK,
        "body: {}",
        wrong_target.text
    );
    assert!(
        wrong_target.body["needs_attention_jobs"]
            .as_u64()
            .unwrap_or(0)
            >= 1
    );
    assert_eq!(gitea.merge_calls(), 0);
    assert_eq!(gitea.request_count(), before_reconcile + 1); // one GET PR only
    let service = CheckoutSyncService::new(pool.clone());
    let failed_job = service
        .get_job(Uuid::parse_str(&job_b).expect("uuid"))
        .await
        .expect("get")
        .expect("job");
    assert_eq!(failed_job.status, CheckoutSyncStatus::NeedsAttention);
    assert_eq!(
        failed_job.last_error_code.as_deref(),
        Some("pull_request_target_mismatch")
    );
    assert!(failed_job.remote_merge_commit.is_none());
    assert_eq!(event_count(&pool, project, EVENT_SYNC_COMPLETED).await, 0);

    // 3. Target/config change after PR creation fails closed without touching Gitea.
    let (task_d, run_d) = seed_verified_merge(
        &pool,
        project,
        "Merge D",
        "d".repeat(40).as_str(),
        Some(0),
        Some("approve"),
    )
    .await;
    let commit_d = "d".repeat(40);
    let job_d = enqueue_sync(&pool, project, task_d, run_d, owner, &commit_d).await;
    let branch_d =
        protected_integration_branch_name(Some("atrium/integration"), &commit_d).expect("branch d");
    gitea.set_branch_head(&branch_d, &commit_d);
    let worker_d = worker_http(&app, &pool, project, owner).await;
    let dispatch_d = worker_d.claim().await.expect("claim d");
    let awaited_d = worker_d
        .submit(
            &job_d,
            &dispatch_d,
            json!({
                "status": "awaiting_merge",
                "remote_ref": format!("refs/heads/{branch_d}"),
                "remote_head": commit_d,
                "integration_branch": branch_d,
                "local_merge_commit": commit_d,
            }),
        )
        .await;
    assert_eq!(awaited_d.status, StatusCode::OK, "body: {}", awaited_d.text);
    // Owner changes the protected base branch: job snapshot target no longer matches.
    let changed_branch = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}"),
        owner_session.mutation_headers(),
        Some(&json!({ "default_branch": "release" })),
    )
    .await;
    assert_eq!(
        changed_branch.status,
        StatusCode::OK,
        "body: {}",
        changed_branch.text
    );
    let requests_before_target = gitea.request_count();
    let target_changed = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates/checkout-sync/reconcile",
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(
        target_changed.status,
        StatusCode::OK,
        "body: {}",
        target_changed.text
    );
    assert!(
        target_changed.body["needs_attention_jobs"]
            .as_u64()
            .unwrap_or(0)
            >= 1
    );
    assert_eq!(
        gitea.request_count(),
        requests_before_target,
        "target change fails before any Gitea request"
    );
    let d_view = service
        .get_job(Uuid::parse_str(&job_d).expect("uuid"))
        .await
        .expect("get")
        .expect("job");
    assert_eq!(d_view.status, CheckoutSyncStatus::NeedsAttention);
    assert_eq!(
        d_view.last_error_code.as_deref(),
        Some("sync_target_changed")
    );

    // 4. Revoked binding fails closed before any Gitea call.
    let (task_e, run_e) = seed_verified_merge(
        &pool,
        project,
        "Merge E",
        "e".repeat(40).as_str(),
        Some(0),
        Some("approve"),
    )
    .await;
    let commit_e = "e".repeat(40);
    let job_e = enqueue_sync(&pool, project, task_e, run_e, owner, &commit_e).await;
    let branch_e =
        protected_integration_branch_name(Some("atrium/integration"), &commit_e).expect("branch e");
    gitea.set_branch_head(&branch_e, &commit_e);
    let worker_e = worker_http(&app, &pool, project, owner).await;
    let dispatch_e = worker_e.claim().await.expect("claim e");
    let awaited_e = worker_e
        .submit(
            &job_e,
            &dispatch_e,
            json!({
                "status": "awaiting_merge",
                "remote_ref": format!("refs/heads/{branch_e}"),
                "remote_head": commit_e,
                "integration_branch": branch_e,
                "local_merge_commit": commit_e,
            }),
        )
        .await;
    assert_eq!(awaited_e.status, StatusCode::OK, "body: {}", awaited_e.text);
    let delete_binding = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{project}/environment-secret-bindings/{binding_id}"),
        owner_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(delete_binding.status, StatusCode::NO_CONTENT);
    let before_revoke_reconcile = gitea.request_count();
    let revoked = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates/checkout-sync/reconcile",
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(revoked.status, StatusCode::OK, "body: {}", revoked.text);
    assert_eq!(
        gitea.request_count(),
        before_revoke_reconcile,
        "revoked binding fails before Gitea request"
    );
    let e_view = service
        .get_job(Uuid::parse_str(&job_e).expect("uuid"))
        .await
        .expect("get")
        .expect("job");
    assert_eq!(e_view.status, CheckoutSyncStatus::NeedsAttention);
    assert_eq!(
        e_view.last_error_code.as_deref(),
        Some("secret_binding_denied")
    );
}

#[tokio::test]
async fn protected_integration_repository_mapping_mismatch_yields_no_lease_push_or_pr() {
    let Some(db) = migrated_test_db_or_skip("ats161_repository_mapping_mismatch").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake(),
        gitea_client(),
    );
    let pool = app.pool.clone();
    let owner = seed_account(&pool, "ats161-map-owner@example.test", "owner").await;
    let project = seed_project(&pool, "ats161-map", "AT-S16.1 Mapping", owner).await;
    set_project_repository_url(&pool, project, &gitea.base_url).await;
    let owner_session = login(&app, "ats161-map-owner@example.test").await;
    let _binding = create_binding(&app, &owner_session, project, &gitea.base_url).await;
    let configured = patch_project_settings(
        &app,
        &owner_session,
        project,
        protected_settings(&gitea.base_url, false),
    )
    .await;
    assert_eq!(
        configured.status,
        StatusCode::OK,
        "body: {}",
        configured.text
    );

    // Drift the project Git destination to org/other while the protected config still authorizes
    // org/repo. Saving such a mismatched config is rejected and any existing job fails closed.
    let mismatched_url = format!("{}/org/other.git", gitea.base_url);
    sqlx::query("UPDATE projects SET repository_url = $2 WHERE id = $1")
        .bind(project)
        .bind(&mismatched_url)
        .execute(&pool)
        .await
        .expect("set mismatched repo url");
    let rejected_patch = patch_project_settings(
        &app,
        &owner_session,
        project,
        protected_settings(&gitea.base_url, false),
    )
    .await;
    rejected_patch.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        rejected_patch.body["error"]["details"]["issues"][0]["code"],
        "repository_mapping_required"
    );

    let (task_id, run_id) = seed_verified_merge(
        &pool,
        project,
        "Mapping Mismatch",
        MERGE_A,
        Some(0),
        Some("approve"),
    )
    .await;
    let job_id = enqueue_sync(&pool, project, task_id, run_id, owner, MERGE_A).await;
    let integration_branch =
        protected_integration_branch_name(Some("atrium/integration"), MERGE_A).expect("branch");
    gitea.set_branch_head(&integration_branch, MERGE_A);
    let requests_before = gitea.request_count();
    let worker = worker_http(&app, &pool, project, owner).await;
    assert!(
        worker.claim().await.is_none(),
        "mismatched Git/Gitea repository identity must yield no lease"
    );
    let service = CheckoutSyncService::new(pool.clone());
    let job = service
        .get_job(Uuid::parse_str(&job_id).expect("uuid"))
        .await
        .expect("get")
        .expect("job");
    assert_eq!(job.status, CheckoutSyncStatus::NeedsAttention);
    assert_eq!(
        job.last_error_code.as_deref(),
        Some("repository_mapping_mismatch")
    );
    assert!(job.worker_id.is_none(), "no worker lease was granted");
    assert_eq!(gitea.request_count(), requests_before);
    assert_eq!(gitea.create_calls(), 0);
    assert_eq!(gitea.pull_count(), 0);
}

#[tokio::test]
async fn protected_integration_pagination_follows_capped_pages_and_re_finds_pr_on_page_eleven() {
    let Some(db) = migrated_test_db_or_skip("ats161_pagination_page11").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake(),
        gitea_client(),
    );
    let pool = app.pool.clone();
    let owner = seed_account(&pool, "ats161-page11-owner@example.test", "owner").await;
    let project = seed_project(&pool, "ats161-page11", "AT-S16.1 Page 11", owner).await;
    set_project_repository_url(&pool, project, &gitea.base_url).await;
    let owner_session = login(&app, "ats161-page11-owner@example.test").await;
    let _binding = create_binding(&app, &owner_session, project, &gitea.base_url).await;
    let configured = patch_project_settings(
        &app,
        &owner_session,
        project,
        protected_settings(&gitea.base_url, false),
    )
    .await;
    assert_eq!(
        configured.status,
        StatusCode::OK,
        "body: {}",
        configured.text
    );

    let (task_id, run_id) =
        seed_verified_merge(&pool, project, "Page 11", MERGE_A, Some(0), Some("approve")).await;
    let job_id = enqueue_sync(&pool, project, task_id, run_id, owner, MERGE_A).await;
    let integration_branch =
        protected_integration_branch_name(Some("atrium/integration"), MERGE_A).expect("branch");
    gitea.set_branch_head(&integration_branch, MERGE_A);
    // Server caps page size at one entry: a naive "fewer than 50 -> complete" discovery stops on
    // page 1. Put the matching PR on page 11 (beyond the old ten-page bound).
    gitea.set_max_page_size(1);
    for index in 0..10_u32 {
        gitea.seed_existing_pull(
            &format!("other/branch-{index}"),
            REMOTE_MERGE_A,
            "dev",
            false,
            None,
        );
    }
    let matching_number =
        gitea.seed_existing_pull(&integration_branch, MERGE_A, "dev", false, None);
    assert_eq!(matching_number, 11);
    assert_eq!(gitea.pull_count(), 11);

    let worker = worker_http(&app, &pool, project, owner).await;
    let dispatch = worker.claim().await.expect("claim");
    let payload = json!({
        "status": "awaiting_merge",
        "remote_ref": format!("refs/heads/{integration_branch}"),
        "remote_head": MERGE_A,
        "integration_branch": integration_branch,
        "local_merge_commit": MERGE_A,
    });
    let awaited = worker.submit(&job_id, &dispatch, payload.clone()).await;
    assert_eq!(awaited.status, StatusCode::OK, "body: {}", awaited.text);
    assert_eq!(awaited.body["status"], "awaiting_merge");
    assert_eq!(awaited.body["job"]["pull_request_number"], 11);
    assert_eq!(
        gitea.create_calls(),
        0,
        "existing PR on page 11 is re-found without duplicate creation"
    );
    assert_eq!(gitea.pull_count(), 11);
    let replay = worker.submit(&job_id, &dispatch, payload).await;
    assert_eq!(replay.status, StatusCode::OK, "body: {}", replay.text);
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(gitea.create_calls(), 0);
    assert_eq!(gitea.pull_count(), 11);
}

#[tokio::test]
async fn protected_integration_incomplete_pagination_fails_closed_before_pr_creation() {
    let Some(db) = migrated_test_db_or_skip("ats161_pagination_incomplete").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake(),
        gitea_client(),
    );
    let pool = app.pool.clone();
    let owner = seed_account(&pool, "ats161-incomplete-owner@example.test", "owner").await;
    let project = seed_project(&pool, "ats161-incomplete", "AT-S16.1 Incomplete", owner).await;
    set_project_repository_url(&pool, project, &gitea.base_url).await;
    let owner_session = login(&app, "ats161-incomplete-owner@example.test").await;
    let _binding = create_binding(&app, &owner_session, project, &gitea.base_url).await;
    let configured = patch_project_settings(
        &app,
        &owner_session,
        project,
        protected_settings(&gitea.base_url, false),
    )
    .await;
    assert_eq!(
        configured.status,
        StatusCode::OK,
        "body: {}",
        configured.text
    );

    let (task_id, run_id) = seed_verified_merge(
        &pool,
        project,
        "Incomplete",
        MERGE_A,
        Some(0),
        Some("approve"),
    )
    .await;
    let job_id = enqueue_sync(&pool, project, task_id, run_id, owner, MERGE_A).await;
    let integration_branch =
        protected_integration_branch_name(Some("atrium/integration"), MERGE_A).expect("branch");
    gitea.set_branch_head(&integration_branch, MERGE_A);
    gitea.set_max_page_size(1);
    for index in 0..MAX_PULL_REQUEST_PAGES {
        gitea.seed_existing_pull(
            &format!("other/incomplete-{index}"),
            REMOTE_MERGE_A,
            "dev",
            false,
            None,
        );
    }

    let worker = worker_http(&app, &pool, project, owner).await;
    let dispatch = worker.claim().await.expect("claim");
    let awaited = worker
        .submit(
            &job_id,
            &dispatch,
            json!({
                "status": "awaiting_merge",
                "remote_ref": format!("refs/heads/{integration_branch}"),
                "remote_head": MERGE_A,
                "integration_branch": integration_branch,
                "local_merge_commit": MERGE_A,
            }),
        )
        .await;
    assert_eq!(awaited.status, StatusCode::OK, "body: {}", awaited.text);
    assert_eq!(awaited.body["status"], "needs_attention");
    assert_eq!(
        awaited.body["job"]["last_error_code"],
        "pull_request_discovery_incomplete"
    );
    assert_eq!(
        gitea.create_calls(),
        0,
        "incomplete discovery must never attempt PR creation"
    );
    assert_eq!(gitea.pull_count(), MAX_PULL_REQUEST_PAGES as usize);
}

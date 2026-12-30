//! P3-09 checkout-sync worker wiring tests: runtime claim/execute/result loop against a fake
//! worker-protocol server and real temporary git repositories, typed failure/retry result
//! contracts, cancellation/lease handling, graceful shutdown and no-claim ineligible config.

#![allow(clippy::too_many_lines, clippy::similar_names)]

mod p3_09_support;
#[path = "p3_09_sync_worker/update_runtime.rs"]
mod update_runtime;

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use atrium_contracts::ids::{LeaseId, ProjectId, WorkerId};
use atrium_contracts::time::Timestamp;
use atrium_contracts::updates::{
    CheckoutSyncJobView, CheckoutSyncMode, CheckoutSyncPhase, CheckoutSyncResultStatus,
    CheckoutSyncStatus, SyncFailureClass, TrustedUpdateKeys, WorkerCheckoutSyncClaimResponse,
    WorkerCheckoutSyncJobDispatch, WorkerCheckoutSyncResultRequest,
    WorkerCheckoutSyncResultResponse,
};
use atrium_contracts::worker::{
    HeartbeatResponse, RegisterResponse, WORKER_PROTOCOL_VERSION, WorkerDesiredState,
};
use atrium_worker::client::WorkerClient;
use atrium_worker::config::{
    CAPACITY_ENV, DATA_DIR_ENV, HEARTBEAT_INTERVAL_ENV, LEASE_TTL_ENV, OPENCODE_BIN_ENV,
    POLL_INTERVAL_ENV, REPO_ROOT_ENV, RUNTIME_ENV, SERVER_URL_ENV, SecretToken, TMP_ROOT_ENV,
    TOKEN_FILE_ENV, TOOLCHAIN_PATH_ENV, WORKTREE_ROOT_ENV, WorkerConfig,
};
use atrium_worker::exec::CancelToken;
use atrium_worker::runtime::{
    Cancellation, CommandCancelReason, UnavailableExecutorHandler, WorkerRuntime,
};
use atrium_worker::update::bridge::WorkerUpdateBridge;
use atrium_worker::update::drain::ImmediateDrainGate;
use atrium_worker::update::install::{ExitForRestartRequester, UnavailableArtifactFetcher};
use atrium_worker::update::policy::{RestartMode, WorkerUpdateConfig};
use atrium_worker::update::sync::{CheckoutSyncPolicy, CheckoutSyncService};
use atrium_worker::update::sync_bridge::{CheckoutSyncJobOutcome, WorkerCheckoutSyncBridge};
use p3_09_support::{TestEnv, WORKER_TOKEN};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const WORKER_ID_STR: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e0d";
const PROJECT_ID_STR: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00";
const JOB_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e77";
const JOB_ID_2: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e78";
const JOB_ID_3: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e79";
const JOB_ID_4: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e7a";
const LEASE_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e88";
const LEASE_TOKEN: &str = "TEST_checkout_sync_lease_token_0001";
const REQUEST_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01";

fn worker_id() -> WorkerId {
    WorkerId::parse(WORKER_ID_STR).expect("worker id")
}

fn project_id() -> ProjectId {
    ProjectId::parse(PROJECT_ID_STR).expect("project id")
}

fn wire_after(seconds: i64) -> Timestamp {
    let now = Timestamp::now().expect("now");
    Timestamp::from_unix_millis(now.unix_millis() + seconds * 1_000).expect("timestamp")
}

fn dispatch(
    job_id: &str,
    target_commit: &str,
    origin: &std::path::Path,
) -> WorkerCheckoutSyncJobDispatch {
    WorkerCheckoutSyncJobDispatch {
        job_id: job_id.to_owned(),
        idempotency_key: format!("checkout_sync:{job_id}:{target_commit}"),
        project_id: project_id(),
        task_id: None,
        run_id: None,
        target_branch: "dev".to_owned(),
        target_commit: target_commit.to_owned(),
        repository_url: p3_09_support::cli_path(origin),
        sync_mode: CheckoutSyncMode::Direct,
        sync_phase: CheckoutSyncPhase::Push,
        integration_branch: None,
        protected_base_branch: None,
        local_merge_commit: None,
        remote_merge_commit: None,
        reviewed_base_commit: None,
        reviewed_head_commit: None,
        lease_id: LEASE_ID.to_owned(),
        lease_token: LEASE_TOKEN.to_owned(),
        lease_issued_at: None,
        lease_expires_at: wire_after(120),
        attempt: 1,
    }
}

#[derive(Clone)]
struct RecordedRequest {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: String,
}

#[derive(Clone)]
struct RecordedResult {
    job_id: String,
    request: WorkerCheckoutSyncResultRequest,
}

struct FakeState {
    requests: Mutex<Vec<RecordedRequest>>,
    jobs: Mutex<VecDeque<WorkerCheckoutSyncJobDispatch>>,
    claimed_jobs: Mutex<HashMap<String, WorkerCheckoutSyncJobDispatch>>,
    results: Mutex<Vec<RecordedResult>>,
    result_attempts: AtomicUsize,
    result_failures_remaining: AtomicUsize,
    result_retry_after_ms: AtomicUsize,
    result_conflict: Mutex<Option<(&'static str, bool)>>,
    failure_sent: tokio::sync::Notify,
    cancel_on_failure: Mutex<Option<CancelToken>>,
    checkout_claim_calls: AtomicUsize,
    checkout_claim_denied: AtomicBool,
}

impl FakeState {
    fn new() -> Self {
        Self {
            requests: Mutex::new(Vec::new()),
            jobs: Mutex::new(VecDeque::new()),
            claimed_jobs: Mutex::new(HashMap::new()),
            results: Mutex::new(Vec::new()),
            result_attempts: AtomicUsize::new(0),
            result_failures_remaining: AtomicUsize::new(1),
            result_retry_after_ms: AtomicUsize::new(10),
            result_conflict: Mutex::new(None),
            failure_sent: tokio::sync::Notify::new(),
            cancel_on_failure: Mutex::new(None),
            checkout_claim_calls: AtomicUsize::new(0),
            checkout_claim_denied: AtomicBool::new(false),
        }
    }

    fn respond(&self, method: &str, path: &str, body: &str) -> FakeReply {
        if method != "POST" {
            return FakeReply::error(404, "not_found", "Not found.");
        }
        match path {
            "/api/v1/worker/register" => {
                return FakeReply::json(
                    200,
                    &RegisterResponse {
                        worker_id: worker_id(),
                        protocol_version: WORKER_PROTOCOL_VERSION,
                        server_time: Timestamp::now().unwrap_or_else(|_| wire_after(0)),
                        heartbeat_interval_ms: 25,
                        lease_ttl_ms: 4_000,
                        claim_wait_max_ms: 0,
                        desired_state: WorkerDesiredState::Run,
                        stale_build: false,
                        capacity_override: None,
                        build_capacity_override: None,
                    },
                );
            }
            "/api/v1/worker/heartbeat" => {
                return FakeReply::json(
                    200,
                    &HeartbeatResponse {
                        server_time: Timestamp::now().unwrap_or_else(|_| wire_after(0)),
                        desired_state: WorkerDesiredState::Run,
                        lease_ttl_ms: 4_000,
                        heartbeat_interval_ms: 25,
                        claim_wait_max_ms: 0,
                        cancel_requested: Vec::new(),
                        protocol_version: WORKER_PROTOCOL_VERSION,
                        stale_build: false,
                        revoked: false,
                        capacity_override: None,
                        build_capacity_override: None,
                    },
                );
            }
            "/api/v1/worker/commands/claim" | "/api/v1/worker/update-jobs/claim" => {
                return FakeReply {
                    status: 204,
                    body: String::new(),
                };
            }
            "/api/v1/worker/checkout-sync/claim" => {
                self.checkout_claim_calls.fetch_add(1, Ordering::SeqCst);
                if self.checkout_claim_denied.load(Ordering::SeqCst) {
                    return FakeReply::error(
                        403,
                        "insufficient_scope",
                        "Token lacks the required worker scope.",
                    );
                }
                let job = self.jobs.lock().ok().and_then(|mut jobs| jobs.pop_front());
                return match job {
                    Some(job) => {
                        if let Ok(mut claimed) = self.claimed_jobs.lock() {
                            claimed.insert(job.job_id.clone(), job.clone());
                        }
                        FakeReply::json(200, &WorkerCheckoutSyncClaimResponse { job })
                    }
                    None => FakeReply {
                        status: 204,
                        body: String::new(),
                    },
                };
            }
            _ => {}
        }
        let segments: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
        if segments.len() == 6
            && segments[0] == "api"
            && segments[1] == "v1"
            && segments[2] == "worker"
            && segments[3] == "checkout-sync"
            && segments[5] == "result"
        {
            let job_id = segments[4].to_owned();
            let Ok(request) = serde_json::from_str::<WorkerCheckoutSyncResultRequest>(body) else {
                return FakeReply::error(400, "malformed_request", "Malformed request.");
            };
            self.result_attempts.fetch_add(1, Ordering::SeqCst);
            if self
                .result_failures_remaining
                .try_update(Ordering::SeqCst, Ordering::SeqCst, |value| {
                    value.checked_sub(1)
                })
                .is_ok()
            {
                if let Some(token) = self.cancel_on_failure.lock().unwrap().take() {
                    token.cancel();
                }
                if let Some((code, retryable)) = *self.result_conflict.lock().unwrap() {
                    return FakeReply::json(
                        409,
                        &json!({"error": {
                            "code":code, "message":"Checkout conflict.", "retryable":retryable,
                            "request_id":REQUEST_ID,"details":{"retry_after_ms":10}
                        }}),
                    );
                }
                return FakeReply::json(
                    503,
                    &json!({
                        "error": {
                            "code": "dependency_unavailable",
                            "message": "Try again.",
                            "request_id": REQUEST_ID,
                            "retryable": true,
                            "details": { "retry_after_ms": self.result_retry_after_ms.load(Ordering::SeqCst) }
                        }
                    }),
                );
            }
            if let Ok(mut results) = self.results.lock() {
                results.push(RecordedResult {
                    job_id: job_id.clone(),
                    request: request.clone(),
                });
            }
            let status = match request.status {
                CheckoutSyncResultStatus::Succeeded => CheckoutSyncStatus::Succeeded,
                CheckoutSyncResultStatus::AwaitingMerge => CheckoutSyncStatus::AwaitingMerge,
                CheckoutSyncResultStatus::Skipped => CheckoutSyncStatus::Skipped,
                CheckoutSyncResultStatus::Failed
                    if request.classification == Some(SyncFailureClass::NeedsAttention) =>
                {
                    CheckoutSyncStatus::NeedsAttention
                }
                CheckoutSyncResultStatus::Failed => CheckoutSyncStatus::Failed,
            };
            let job = self
                .claimed_jobs
                .lock()
                .ok()
                .and_then(|jobs| jobs.get(&job_id).cloned())
                .expect("result for a claimed job");
            let now = wire_after(0);
            let view = CheckoutSyncJobView {
                job_id: job_id.clone(),
                project_id: job.project_id,
                task_id: None,
                run_id: None,
                worker_id: Some(worker_id()),
                target_branch: job.target_branch.clone(),
                target_commit: job.target_commit.clone(),
                status,
                attempt: job.attempt,
                max_attempts: 3,
                next_attempt_at: None,
                remote_ref: request.remote_ref.clone(),
                remote_head: request.remote_head.clone(),
                sync_mode: job.sync_mode,
                sync_phase: job.sync_phase,
                integration_branch: job.integration_branch,
                protected_base_branch: job.protected_base_branch,
                local_merge_commit: request.local_merge_commit.clone(),
                remote_merge_commit: request.remote_merge_commit.clone(),
                reviewed_base_commit: job.reviewed_base_commit,
                reviewed_head_commit: job.reviewed_head_commit,
                pull_request_number: None,
                pull_request_url: None,
                merge_verified_at: None,
                auto_merge: false,
                auto_merge_armed: false,
                last_error_code: request.error_code.clone(),
                last_error_message: request.error_message.clone(),
                created_at: now,
                updated_at: now,
                finished_at: None,
            };
            return FakeReply::json(
                200,
                &WorkerCheckoutSyncResultResponse {
                    job_id,
                    status,
                    replayed: false,
                    job: view,
                },
            );
        }
        FakeReply::error(404, "not_found", "Not found.")
    }
}

#[derive(Clone)]
struct FakeReply {
    status: u16,
    body: String,
}

impl FakeReply {
    fn json<T: serde::Serialize>(status: u16, body: &T) -> Self {
        Self {
            status,
            body: serde_json::to_string(body).unwrap_or_default(),
        }
    }

    fn error(status: u16, code: &str, message: &str) -> Self {
        Self::json(
            status,
            &json!({
                "error": {
                    "code": code,
                    "message": message,
                    "request_id": REQUEST_ID,
                    "retryable": false,
                }
            }),
        )
    }
}

struct FakeWorkerServer {
    base_url: String,
    state: Arc<FakeState>,
    accept_task: tokio::task::JoinHandle<()>,
}

impl Drop for FakeWorkerServer {
    fn drop(&mut self) {
        self.accept_task.abort();
    }
}

impl FakeWorkerServer {
    async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let address = listener.local_addr().expect("addr");
        let state = Arc::new(FakeState::new());
        let accept_state = Arc::clone(&state);
        let accept_task = tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    break;
                };
                let state = Arc::clone(&accept_state);
                tokio::spawn(async move {
                    let _ = handle_connection(stream, state).await;
                });
            }
        });
        Self {
            base_url: format!("http://127.0.0.1:{}", address.port()),
            state,
            accept_task,
        }
    }

    fn enqueue_job(&self, job: WorkerCheckoutSyncJobDispatch) {
        self.state.jobs.lock().expect("jobs").push_back(job);
    }

    fn requests(&self) -> Vec<RecordedRequest> {
        self.state.requests.lock().expect("requests").clone()
    }

    fn results(&self) -> Vec<RecordedResult> {
        self.state.results.lock().expect("results").clone()
    }

    fn claim_calls(&self) -> usize {
        self.state.checkout_claim_calls.load(Ordering::SeqCst)
    }

    async fn wait_for<F>(&self, timeout: Duration, predicate: F) -> bool
    where
        F: Fn(&FakeState) -> bool,
    {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            if predicate(&self.state) {
                return true;
            }
            if tokio::time::Instant::now() >= deadline {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
}

async fn handle_connection(mut stream: TcpStream, state: Arc<FakeState>) -> std::io::Result<()> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            return Ok(());
        }
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(index) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            break index + 4;
        }
    };
    let head = String::from_utf8_lossy(&buffer[..head_end]).into_owned();
    let mut lines = head.lines();
    let request_line = lines.next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_owned();
    let path = parts.next().unwrap_or_default().to_owned();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
        }
    }
    let content_length = headers
        .get("content-length")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = buffer[head_end..].to_vec();
    while body.len() < content_length {
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    let body = String::from_utf8_lossy(&body).into_owned();
    if let Ok(mut requests) = state.requests.lock() {
        requests.push(RecordedRequest {
            method,
            path: path.clone(),
            headers,
            body: body.clone(),
        });
    }
    let reply = state.respond("POST", &path, &body);
    let reason = match reply.status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        503 => "Service Unavailable",
        _ => "Error",
    };
    let response = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        reply.status,
        reason,
        reply.body.len(),
        reply.body
    );
    stream.write_all(response.as_bytes()).await?;
    let _ = stream.flush().await;
    if reply.status == 503 {
        state.failure_sent.notify_one();
    }
    Ok(())
}

fn runtime_config(env: &TestEnv, server_url: &str) -> WorkerConfig {
    let env_map = HashMap::from([
        (SERVER_URL_ENV.to_owned(), server_url.to_owned()),
        (
            TOKEN_FILE_ENV.to_owned(),
            env.token_file.to_string_lossy().into_owned(),
        ),
        (
            DATA_DIR_ENV.to_owned(),
            env.data_dir.to_string_lossy().into_owned(),
        ),
        (
            REPO_ROOT_ENV.to_owned(),
            env.repo_root.to_string_lossy().into_owned(),
        ),
        (
            WORKTREE_ROOT_ENV.to_owned(),
            env.worktree_root.to_string_lossy().into_owned(),
        ),
        (
            TMP_ROOT_ENV.to_owned(),
            env.tmp_root.to_string_lossy().into_owned(),
        ),
        (TOOLCHAIN_PATH_ENV.to_owned(), env.toolchain_path_string()),
        (OPENCODE_BIN_ENV.to_owned(), "missing-opencode".to_owned()),
        (RUNTIME_ENV.to_owned(), "fake".to_owned()),
        (CAPACITY_ENV.to_owned(), "1".to_owned()),
        (POLL_INTERVAL_ENV.to_owned(), "15".to_owned()),
        (HEARTBEAT_INTERVAL_ENV.to_owned(), "25".to_owned()),
        (LEASE_TTL_ENV.to_owned(), "4000".to_owned()),
    ]);
    WorkerConfig::from_lookup(|name| env_map.get(name).cloned()).expect("worker config")
}

fn local_sync_policy() -> CheckoutSyncPolicy {
    CheckoutSyncPolicy {
        allow_local_remote: true,
        credential_helper: None,
    }
}

fn update_config(env: &TestEnv) -> WorkerUpdateConfig {
    WorkerUpdateConfig {
        update_root: env.data_dir.join("updates"),
        trusted_keys: TrustedUpdateKeys::default(),
        restart_mode: RestartMode::ExitForRestart,
        max_artifact_bytes: 1024 * 1024,
        allow_local_remote: true,
        credential_helper: None,
    }
}

fn bridge(env: &TestEnv, policy: CheckoutSyncPolicy) -> WorkerCheckoutSyncBridge {
    let service = CheckoutSyncService::new(&env.services(), policy).expect("sync service");
    WorkerCheckoutSyncBridge::new(service)
}

fn client(server: &FakeWorkerServer) -> WorkerClient {
    WorkerClient::from_url_and_token(&server.base_url, SecretToken::new(WORKER_TOKEN))
        .expect("client")
}

#[tokio::test]
async fn runtime_polls_checkout_sync_pushes_reviewed_commit_and_reports_success() {
    let env = TestEnv::new();
    let (origin, base, _initial) = env.init_repo_with_origin_for(PROJECT_ID_STR);
    let reviewed = env.commit_file(&base, "reviewed.txt", "reviewed change\n", "reviewed merge");
    let server = FakeWorkerServer::start().await;
    let mut job = dispatch(JOB_ID, &reviewed, &origin);
    // Both server timestamps are an hour behind this worker.
    job.lease_issued_at = Some(wire_after(-3600));
    job.lease_expires_at = wire_after(-3480);
    server.enqueue_job(job.clone());
    let config = runtime_config(&env, &server.base_url);
    let update_bridge = WorkerUpdateBridge::new(
        update_config(&env),
        Arc::new(UnavailableArtifactFetcher),
        Arc::new(ImmediateDrainGate),
        Arc::new(ExitForRestartRequester::default()),
    );
    let runtime = WorkerRuntime::new(config, Arc::new(UnavailableExecutorHandler))
        .expect("runtime")
        .with_updates(Arc::new(update_bridge))
        .with_checkout_sync_policy(local_sync_policy());
    let shutdown = Cancellation::new();
    let shutdown_for_run = shutdown.clone();
    let handle = tokio::spawn(async move { runtime.run_with_shutdown(shutdown_for_run).await });

    let got_result = server
        .wait_for(Duration::from_secs(20), |state| {
            state
                .results
                .lock()
                .is_ok_and(|results| !results.is_empty())
        })
        .await;
    assert!(
        got_result,
        "no checkout sync result; requests: {:?}",
        server
            .requests()
            .iter()
            .map(|request| request.path.as_str())
            .collect::<Vec<_>>()
    );
    shutdown.cancel(CommandCancelReason::Shutdown);
    let outcome = tokio::time::timeout(Duration::from_secs(10), handle)
        .await
        .expect("join timeout")
        .expect("runtime task");
    assert!(outcome.is_ok(), "runtime outcome: {outcome:?}");

    let results = server.results();
    assert_eq!(results.len(), 1);
    let recorded = &results[0];
    assert_eq!(recorded.job_id, JOB_ID);
    assert_eq!(recorded.request.worker_id, worker_id());
    assert_eq!(
        recorded.request.lease_id,
        LeaseId::parse(LEASE_ID).expect("lease id")
    );
    assert_eq!(recorded.request.lease_token, LEASE_TOKEN);
    assert_eq!(recorded.request.status, CheckoutSyncResultStatus::Succeeded);
    assert_eq!(
        recorded.request.remote_ref.as_deref(),
        Some("refs/heads/dev")
    );
    assert_eq!(
        recorded.request.remote_head.as_deref(),
        Some(reviewed.as_str())
    );
    assert!(!recorded.request.retryable);
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(reviewed.as_str())
    );
    assert!(
        server.state.result_attempts.load(Ordering::SeqCst) == 2,
        "expected one transient result 503 retry then success"
    );

    let requests = server.requests();
    let claim = requests
        .iter()
        .find(|request| request.path == "/api/v1/worker/checkout-sync/claim")
        .expect("checkout sync claim request");
    assert_eq!(claim.method, "POST");
    assert_eq!(
        claim.headers.get("authorization").map(String::as_str),
        Some(format!("Bearer {WORKER_TOKEN}").as_str())
    );
    assert_eq!(
        claim.headers.get("x-atrium-protocol").map(String::as_str),
        Some("1")
    );
    let claim_body: Value = serde_json::from_str(&claim.body).expect("claim json");
    assert_eq!(claim_body["worker_id"], WORKER_ID_STR);
    assert_eq!(claim_body["protected_integration_v1"], true);
    assert!(
        requests
            .iter()
            .any(|request| request.path == format!("/api/v1/worker/checkout-sync/{JOB_ID}/result"))
    );
    assert!(
        requests
            .iter()
            .any(|request| request.path == "/api/v1/worker/update-jobs/claim"),
        "update job polling must continue alongside checkout sync"
    );
    let claims = server.claim_calls();
    assert!(
        (1..100).contains(&claims),
        "unbounded claim polling: {claims}"
    );
}

#[tokio::test]
async fn bridge_reports_needs_attention_infrastructure_retry_and_skipped_results() {
    let env = TestEnv::new();
    let (origin, base, initial) = env.init_repo_with_origin_for(PROJECT_ID_STR);
    let reviewed = env.commit_file(&base, "reviewed.txt", "reviewed\n", "reviewed merge");
    let server = FakeWorkerServer::start().await;
    server
        .state
        .result_failures_remaining
        .store(0, Ordering::SeqCst);
    let bridge = bridge(&env, local_sync_policy());
    let client = client(&server);
    let now = wire_after(0);

    // Needs attention: reviewed commit absent locally.
    let missing_commit = "d".repeat(40);
    let missing_job = dispatch(JOB_ID, &missing_commit, &origin);
    server.enqueue_job(missing_job.clone());
    let outcome = bridge
        .claim_and_execute(&client, worker_id(), now, None)
        .await
        .expect("execute missing");
    assert_eq!(
        outcome,
        CheckoutSyncJobOutcome::Submitted {
            job_id: JOB_ID.to_owned(),
            result_status: CheckoutSyncResultStatus::Failed,
            job_status: CheckoutSyncStatus::NeedsAttention,
            replayed: false,
        }
    );
    let results = server.results();
    assert_eq!(results.len(), 1);
    let first = &results[0].request;
    assert_eq!(first.status, CheckoutSyncResultStatus::Failed);
    assert_eq!(first.classification, Some(SyncFailureClass::NeedsAttention));
    assert_eq!(first.error_code.as_deref(), Some("local_commit_mismatch"));
    assert!(!first.retryable);

    // Retryable infrastructure: origin remote cannot be reached.
    env.fixture_git_ok(&base, &["remote", "remove", "origin"]);
    let dead_origin = env.root.join("missing-origin.git");
    env.fixture_git_ok(
        &base,
        &[
            "remote",
            "add",
            "origin",
            &p3_09_support::cli_path(&dead_origin),
        ],
    );
    let retry_job = dispatch(JOB_ID_2, &reviewed, &dead_origin);
    server.enqueue_job(retry_job.clone());
    let outcome = bridge
        .claim_and_execute(&client, worker_id(), now, None)
        .await
        .expect("execute unreachable");
    assert!(matches!(
        outcome,
        CheckoutSyncJobOutcome::Submitted {
            result_status: CheckoutSyncResultStatus::Failed,
            ..
        }
    ));
    let results = server.results();
    assert_eq!(results.len(), 2);
    assert_eq!(results[1].job_id, JOB_ID_2);
    let second = &results[1].request;
    assert_eq!(second.status, CheckoutSyncResultStatus::Failed);
    assert_eq!(
        second.classification,
        Some(SyncFailureClass::Infrastructure)
    );
    assert_eq!(second.error_code.as_deref(), Some("remote_unreachable"));
    assert!(second.retryable);
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(initial.as_str())
    );

    // Skipped: no origin remote configured.
    env.fixture_git_ok(&base, &["remote", "remove", "origin"]);
    let skipped_job = dispatch(JOB_ID_3, &reviewed, &origin);
    server.enqueue_job(skipped_job);
    let outcome = bridge
        .claim_and_execute(&client, worker_id(), now, None)
        .await
        .expect("execute skipped");
    assert_eq!(
        outcome,
        CheckoutSyncJobOutcome::Submitted {
            job_id: JOB_ID_3.to_owned(),
            result_status: CheckoutSyncResultStatus::Skipped,
            job_status: CheckoutSyncStatus::Skipped,
            replayed: false,
        }
    );
    let results = server.results();
    assert_eq!(results.len(), 3);
    let third = &results[2].request;
    assert_eq!(third.status, CheckoutSyncResultStatus::Skipped);
    assert_eq!(third.classification, Some(SyncFailureClass::Skipped));
    assert_eq!(third.error_code.as_deref(), Some("no_remote_configured"));
    assert!(!third.retryable);
}

#[tokio::test]
async fn checkout_cannot_publish_after_its_lease_expires_waiting_for_the_repository() {
    let env = TestEnv::new();
    let (origin, base, initial) = env.init_repo_with_origin_for(PROJECT_ID_STR);
    let reviewed = env.commit_file(&base, "delayed.txt", "delayed\n", "delayed");
    let server = FakeWorkerServer::start().await;
    let bridge = bridge(&env, local_sync_policy());
    let client = client(&server);
    let lock = env
        .services()
        .worktree()
        .lock_paths(PROJECT_ID_STR, "sync", "dev")
        .unwrap()
        .repo_lock;
    std::fs::write(&lock, "busy").unwrap();
    let mut job = dispatch(JOB_ID, &reviewed, &origin);
    let now = wire_after(0);
    job.lease_issued_at = Some(wire_after(3600));
    job.lease_expires_at =
        Timestamp::from_unix_millis(job.lease_issued_at.unwrap().unix_millis() + 100).unwrap();
    server.enqueue_job(job);
    let (result, ()) = tokio::join!(
        bridge.claim_and_execute(&client, worker_id(), now, None),
        async {
            tokio::time::sleep(Duration::from_millis(200)).await;
            std::fs::remove_file(lock).unwrap();
        },
    );
    assert_eq!(
        result.unwrap(),
        CheckoutSyncJobOutcome::LeaseExpired {
            job_id: JOB_ID.to_owned()
        }
    );
    assert!(server.results().is_empty());
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(initial.as_str())
    );
}

#[tokio::test]
async fn only_a_transient_checkout_conflict_retries_the_same_report_under_the_original_lease() {
    let env = TestEnv::new();
    let (origin, base, _) = env.init_repo_with_origin_for(PROJECT_ID_STR);
    for (code, retryable, retry) in [
        ("conflict", false, false),
        ("lease_lost", true, false),
        ("idempotency_conflict", true, false),
        ("conflict", true, true),
    ] {
        let reviewed = env.commit_file(
            &base,
            "delivered.txt",
            &format!("{code} {retryable}\n"),
            code,
        );
        let server = FakeWorkerServer::start().await;
        *server.state.result_conflict.lock().unwrap() = Some((code, retryable));
        server.enqueue_job(dispatch(JOB_ID, &reviewed, &origin));
        let outcome = bridge(&env, local_sync_policy())
            .claim_and_execute(&client(&server), worker_id(), wire_after(0), None)
            .await;
        assert_eq!(server.claim_calls(), 1);
        assert_eq!(
            env.remote_head(&origin, "dev").as_deref(),
            Some(reviewed.as_str())
        );
        let requests: Vec<_> = server
            .requests()
            .into_iter()
            .filter(|request| request.path.ends_with("/result"))
            .collect();
        if retry {
            assert!(
                matches!(
                    outcome,
                    Ok(CheckoutSyncJobOutcome::Submitted {
                        job_status: CheckoutSyncStatus::Succeeded,
                        ..
                    })
                ),
                "{outcome:?}"
            );
            assert_eq!(requests.len(), 2);
            let identical = requests[0].body == requests[1].body;
            assert!(identical, "the retry changed the checkout report");
            assert_eq!(server.results().len(), 1);
        } else {
            assert!(outcome.is_err(), "{code}");
            assert_eq!(requests.len(), 1);
            assert!(server.results().is_empty());
        }
    }
}

#[tokio::test]
async fn cancellation_during_result_delivery_stops_retries_without_a_second_push() {
    let env = TestEnv::new();
    let (origin, base, _) = env.init_repo_with_origin_for(PROJECT_ID_STR);
    let reviewed = env.commit_file(&base, "delivered.txt", "ready\n", "ready");
    let server = FakeWorkerServer::start().await;
    let bridge = bridge(&env, local_sync_policy());
    let client = client(&server);
    let cancel = CancelToken::new();
    *server.state.cancel_on_failure.lock().unwrap() = Some(cancel.clone());
    server.enqueue_job(dispatch(JOB_ID, &reviewed, &origin));
    let result = bridge
        .claim_and_execute(&client, worker_id(), wire_after(0), Some(cancel))
        .await
        .unwrap();
    assert_eq!(
        result,
        CheckoutSyncJobOutcome::Cancelled {
            job_id: JOB_ID.to_owned()
        }
    );
    assert_eq!(server.state.result_attempts.load(Ordering::SeqCst), 1);
    assert!(server.results().is_empty());
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(reviewed.as_str())
    );
    // Recovery may re-deliver the job. The remote already contains its exact target.
    server.enqueue_job(dispatch(JOB_ID, &reviewed, &origin));
    let replay = bridge
        .claim_and_execute(&client, worker_id(), wire_after(0), None)
        .await
        .unwrap();
    assert!(matches!(
        replay,
        CheckoutSyncJobOutcome::Submitted {
            job_status: CheckoutSyncStatus::Succeeded,
            ..
        }
    ));
    assert_eq!(server.results().len(), 1);
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(reviewed.as_str())
    );
}

#[tokio::test]
async fn cancellation_from_exec_wakes_runtime_observers_and_stays_cancelled() {
    let runtime = Cancellation::new();
    let token = runtime.exec_token();
    let wait = async {
        tokio::join!(runtime.cancelled(), runtime.cancelled());
        runtime.cancelled().await;
    };
    let stop = async {
        tokio::task::yield_now().await;
        token.cancel();
    };
    tokio::time::timeout(Duration::from_secs(2), async { tokio::join!(wait, stop) })
        .await
        .expect("exec cancellation should wake all waiting tasks");
    assert!(runtime.is_cancelled());
}

#[tokio::test]
async fn cancellation_interrupts_a_long_retry_after_on_result_delivery() {
    let env = TestEnv::new();
    let (origin, base, _) = env.init_repo_with_origin_for(PROJECT_ID_STR);
    let reviewed = env.commit_file(&base, "delivered.txt", "ready\n", "ready");
    let server = FakeWorkerServer::start().await;
    server
        .state
        .result_retry_after_ms
        .store(30_000, Ordering::SeqCst);
    server.enqueue_job(dispatch(JOB_ID, &reviewed, &origin));
    let bridge = bridge(&env, local_sync_policy());
    let client = client(&server);
    let token = CancelToken::new();
    let cancel = token.clone();
    let delivery = tokio::spawn(async move {
        bridge
            .claim_and_execute(&client, worker_id(), wire_after(0), Some(token))
            .await
    });
    tokio::time::timeout(
        Duration::from_secs(30),
        server.state.failure_sent.notified(),
    )
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    cancel.cancel();
    let outcome = tokio::time::timeout(Duration::from_secs(2), delivery)
        .await
        .expect("shutdown must interrupt Retry-After")
        .unwrap()
        .unwrap();
    assert_eq!(
        outcome,
        CheckoutSyncJobOutcome::Cancelled {
            job_id: JOB_ID.to_owned()
        }
    );
    assert_eq!(server.state.result_attempts.load(Ordering::SeqCst), 1);
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(reviewed.as_str())
    );
}

#[tokio::test]
async fn bridge_respects_lease_expiry_and_cancellation_without_submitting_results() {
    let env = TestEnv::new();
    let (origin, base, initial) = env.init_repo_with_origin_for(PROJECT_ID_STR);
    let reviewed = env.commit_file(&base, "reviewed.txt", "reviewed\n", "reviewed merge");
    let server = FakeWorkerServer::start().await;
    let bridge = bridge(&env, local_sync_policy());
    let client = client(&server);
    let now = wire_after(0);

    // Expired lease at claim time: do not execute or submit.
    let mut expired = dispatch(JOB_ID, &reviewed, &origin);
    expired.lease_expires_at =
        Timestamp::from_unix_millis(now.unix_millis() - 1_000).expect("past timestamp");
    server.enqueue_job(expired);
    let outcome = bridge
        .claim_and_execute(&client, worker_id(), now, None)
        .await
        .expect("expired lease");
    assert_eq!(
        outcome,
        CheckoutSyncJobOutcome::LeaseExpired {
            job_id: JOB_ID.to_owned()
        }
    );
    assert!(server.results().is_empty());

    // Pre-cancelled token: claimed job is abandoned with no result submitted.
    server.enqueue_job(dispatch(JOB_ID_4, &reviewed, &origin));
    let cancel = CancelToken::new();
    cancel.cancel();
    let outcome = bridge
        .claim_and_execute(&client, worker_id(), now, Some(cancel))
        .await
        .expect("cancelled execution");
    assert_eq!(
        outcome,
        CheckoutSyncJobOutcome::Cancelled {
            job_id: JOB_ID_4.to_owned()
        }
    );
    assert!(server.results().is_empty());
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(initial.as_str())
    );
}

#[tokio::test]
async fn runtime_does_not_claim_checkout_sync_without_eligible_config() {
    // Policy omitted entirely: no checkout-sync claim requests.
    let env = TestEnv::new();
    let server = FakeWorkerServer::start().await;
    let runtime = WorkerRuntime::new(
        runtime_config(&env, &server.base_url),
        Arc::new(UnavailableExecutorHandler),
    )
    .expect("runtime");
    let shutdown = Cancellation::new();
    let shutdown_for_run = shutdown.clone();
    let handle = tokio::spawn(async move { runtime.run_with_shutdown(shutdown_for_run).await });
    tokio::time::sleep(Duration::from_millis(180)).await;
    shutdown.cancel(CommandCancelReason::Shutdown);
    let outcome = tokio::time::timeout(Duration::from_secs(5), handle)
        .await
        .expect("join")
        .expect("task");
    assert!(outcome.is_ok(), "{outcome:?}");
    assert_eq!(server.claim_calls(), 0);
    assert!(
        server
            .requests()
            .iter()
            .any(|request| request.path == "/api/v1/worker/register")
    );

    // Ineligible sync config (relative credential helper rejected by service config): disabled.
    let env2 = TestEnv::new();
    let server2 = FakeWorkerServer::start().await;
    let ineligible_policy = CheckoutSyncPolicy {
        allow_local_remote: true,
        credential_helper: Some(std::path::PathBuf::from("relative-helper")),
    };
    let runtime2 = WorkerRuntime::new(
        runtime_config(&env2, &server2.base_url),
        Arc::new(UnavailableExecutorHandler),
    )
    .expect("runtime")
    .with_checkout_sync_policy(ineligible_policy);
    let shutdown2 = Cancellation::new();
    let shutdown_for_run2 = shutdown2.clone();
    let handle2 = tokio::spawn(async move { runtime2.run_with_shutdown(shutdown_for_run2).await });
    tokio::time::sleep(Duration::from_millis(180)).await;
    shutdown2.cancel(CommandCancelReason::Shutdown);
    let outcome2 = tokio::time::timeout(Duration::from_secs(5), handle2)
        .await
        .expect("join")
        .expect("task");
    assert!(outcome2.is_ok(), "{outcome2:?}");
    assert_eq!(server2.claim_calls(), 0);
}

#[tokio::test]
async fn runtime_disables_checkout_sync_when_worker_token_lacks_scope() {
    let env = TestEnv::new();
    let server = FakeWorkerServer::start().await;
    server
        .state
        .checkout_claim_denied
        .store(true, Ordering::SeqCst);
    let runtime = WorkerRuntime::new(
        runtime_config(&env, &server.base_url),
        Arc::new(UnavailableExecutorHandler),
    )
    .expect("runtime")
    .with_checkout_sync_policy(local_sync_policy());
    let shutdown = Cancellation::new();
    let shutdown_for_run = shutdown.clone();
    let handle = tokio::spawn(async move { runtime.run_with_shutdown(shutdown_for_run).await });
    let saw_claim = server
        .wait_for(Duration::from_secs(5), |state| {
            state.checkout_claim_calls.load(Ordering::SeqCst) >= 1
        })
        .await;
    assert!(saw_claim, "worker never attempted checkout sync claim");
    tokio::time::sleep(Duration::from_millis(150)).await;
    let claim_calls = server.claim_calls();
    assert_eq!(
        claim_calls, 1,
        "scope denial must disable checkout sync polling after one attempt"
    );
    assert!(
        server
            .requests()
            .iter()
            .any(|request| request.path == "/api/v1/worker/heartbeat"),
        "worker must keep heartbeating after checkout sync is disabled"
    );
    shutdown.cancel(CommandCancelReason::Shutdown);
    let outcome = tokio::time::timeout(Duration::from_secs(5), handle)
        .await
        .expect("join")
        .expect("task");
    assert!(outcome.is_ok(), "{outcome:?}");
}

#[tokio::test]
async fn runtime_checkout_sync_poll_loop_stops_cleanly_on_shutdown() {
    let env = TestEnv::new();
    let server = FakeWorkerServer::start().await;
    let runtime = WorkerRuntime::new(
        runtime_config(&env, &server.base_url),
        Arc::new(UnavailableExecutorHandler),
    )
    .expect("runtime")
    .with_checkout_sync_policy(local_sync_policy());
    let shutdown = Cancellation::new();
    let shutdown_for_run = shutdown.clone();
    let handle = tokio::spawn(async move { runtime.run_with_shutdown(shutdown_for_run).await });
    let polled = server
        .wait_for(Duration::from_secs(5), |state| {
            state.checkout_claim_calls.load(Ordering::SeqCst) >= 2
        })
        .await;
    assert!(polled, "worker did not poll checkout sync while idle");
    shutdown.cancel(CommandCancelReason::Shutdown);
    let outcome = tokio::time::timeout(Duration::from_secs(5), handle)
        .await
        .expect("join")
        .expect("task");
    assert!(outcome.is_ok(), "{outcome:?}");
    assert!(server.results().is_empty());
    let claims = server.claim_calls();
    assert!((2..100).contains(&claims), "unbounded polling: {claims}");
}

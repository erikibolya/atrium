// Shared by the P2-02 integration target and the private runtime tests.
use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use atrium_contracts::common::TokenUsage;
use atrium_contracts::domain::{
    MergePolicy, ReviewFinding, ReviewFindingSeverity, ReviewVerdict, TaskKind,
};
use atrium_contracts::ids::{CommandId, LeaseId, ProjectId, RunId, Sha256Hash, TaskId, WorkerId};
use atrium_contracts::time::Timestamp;
use atrium_worker::config::{
    CAPACITY_ENV, DATA_DIR_ENV, HEARTBEAT_INTERVAL_ENV, LEASE_TTL_ENV, OPENCODE_BIN_ENV,
    POLL_INTERVAL_ENV, REPO_ROOT_ENV, RUNTIME_ENV, SERVER_URL_ENV, TMP_ROOT_ENV, TOKEN_FILE_ENV,
    TOOLCHAIN_PATH_ENV, WORKTREE_ROOT_ENV, WorkerConfig,
};
use atrium_worker::protocol::*;
use atrium_worker::runtime::{
    Cancellation, CommandCancelReason, CommandContext, CommandExecutionResult, CommandHandler,
    HandlerFuture, WorkerRuntime,
};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt as _, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);
const FAKE_AGENT_TOKEN: &str = "atr_agt_TEST_p202_runtime_token_0001";
const LEASE_TOKEN: &str = "TEST_lease_token_fixture";
const HASH: &str = "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const WORKER_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e0d";
const PROJECT_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00";
const TASK_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03";
const RUN_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e04";
const REQUEST_ID: &str = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01";

fn id_worker() -> WorkerId {
    WorkerId::parse(WORKER_ID).expect("worker id")
}
fn id_project() -> ProjectId {
    ProjectId::parse(PROJECT_ID).expect("project id")
}
fn id_task() -> TaskId {
    TaskId::parse(TASK_ID).expect("task id")
}
fn id_run() -> RunId {
    RunId::parse(RUN_ID).expect("run id")
}
fn id_command(n: u8) -> CommandId {
    CommandId::parse(&format!("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e{n:02x}")).expect("command id")
}
fn id_lease(n: u8) -> LeaseId {
    LeaseId::parse(&format!("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9f{n:02x}")).expect("lease id")
}

fn prompt(text: &str) -> PromptPayload {
    PromptPayload {
        text: text.to_owned(),
        sha256: Sha256Hash::parse(HASH).expect("hash"),
        bytes: text.len() as u64,
    }
}

fn sample_envelope(command_id: CommandId, lease_id: LeaseId, lease_ms: i64) -> CommandEnvelope {
    let issued_at = timestamp_now();
    let expires_at =
        Timestamp::from_unix_millis(issued_at.unix_millis() + lease_ms).expect("expires timestamp");
    CommandEnvelope {
        protocol_version: WORKER_PROTOCOL_VERSION,
        command_id,
        idempotency_key: format!("run_task:{TASK_ID}:1"),
        attempt: 1,
        kind: CommandKind::RunTask,
        lease_id,
        lease_token: LEASE_TOKEN.to_owned(),
        project_id: id_project(),
        task_id: Some(id_task()),
        run_id: Some(id_run()),
        issued_at,
        expires_at,
        payload: CommandPayload::RunTask(RunTaskPayload {
            verify_existing_sha: None,
            model: None,
            reviewer_model: None,
            task: RunTaskTask {
                title: "Test task".to_owned(),
                description: "Test description".to_owned(),
                kind: TaskKind::Implementation,
                priority: 0,
                role_key: Some("programmer".to_owned()),
                acceptance_criteria: Some("Tests pass".to_owned()),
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
                verify_command: Some("verify.sh".to_owned()),
                review_policy: MergePolicy::HumanApproval,
                settings: serde_json::Map::new(),
            },
            worktree: WorktreeSpec {
                worktree_key: format!("{PROJECT_ID}/task-{TASK_ID}/run-{RUN_ID}"),
                branch: format!("atrium/task-{TASK_ID}"),
                base_ref: "dev".to_owned(),
            },
            agent_prompt: prompt("Do the task."),
            agent_model: None,
            reviewer_template: ReviewerTemplate {
                prompt: prompt("Review the work."),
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
            limits: RunTaskLimits::default(),
            attachments: Vec::new(),
            implementation: None,
            reviewer: None,
            review_diagnosis: None,
        }),
    }
}

fn success_result() -> CommandExecutionResult {
    let mut execution =
        CommandExecutionResult::succeeded(CommandResultPayload::RunTask(RunTaskResult {
            branch_name: Some(format!("atrium/task-{TASK_ID}")),
            base_branch: Some("dev".to_owned()),
            base_commit: Some("base111".to_owned()),
            head_commit: Some("head222".to_owned()),
            commits: vec![CommitSummary {
                sha: "head222".to_owned(),
                subject: "Test commit".to_owned(),
            }],
            changed_files: vec!["src/lib.rs".to_owned()],
            diff_stat: Some("1 file changed".to_owned()),
            diff_summary: Some("Test diff".to_owned()),
            verify: Some(VerifyEvidence {
                command: "verify.sh".to_owned(),
                exit_code: Some(0),
                timed_out: false,
                duration_ms: 10,
                output: "ok".to_owned(),
                output_truncated: false,
            }),
            agent: Some(AgentRunStats {
                session_id: Some("ses_test".to_owned()),
                model: Some("test/model".to_owned()),
                duration_ms: Some(20),
                usage: TokenUsage {
                    input_tokens: 3,
                    output_tokens: 4,
                    cost_micros: 5,
                },
                stats: serde_json::Map::new(),
            }),
            reviewer: Some(ReviewerOutcome {
                verdict: Some(ReviewVerdict::Approve),
                findings: vec![ReviewFinding {
                    file: "src/lib.rs".to_owned(),
                    line: Some(1),
                    severity: ReviewFindingSeverity::Minor,
                    message: "ok".to_owned(),
                }],
                feedback: Some("Approved".to_owned()),
                summary: Some("Approved".to_owned()),
                failure: None,
                session_id: Some("rev_test".to_owned()),
                model: None,
            }),
            failure: None,
            dirty_tree: false,
            summary: Some("Test task completed".to_owned()),
            artifacts: Vec::new(),
            audit_report: None,
            orchestrator_plan: None,
        }));
    execution.usage = Some(TokenUsage {
        input_tokens: 3,
        output_tokens: 4,
        cost_micros: 5,
    });
    execution
}

struct ScriptedHandler {
    result: CommandExecutionResult,
    delay: Duration,
    wait_for_cancel_on: Option<CommandId>,
    started: Arc<AtomicBool>,
    captured: Arc<Mutex<Vec<Cancellation>>>,
}

impl ScriptedHandler {
    fn new(result: CommandExecutionResult) -> Self {
        Self {
            result,
            delay: Duration::ZERO,
            wait_for_cancel_on: None,
            started: Arc::new(AtomicBool::new(false)),
            captured: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn with_delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    fn wait_for_cancel_on(mut self, command_id: CommandId) -> Self {
        self.wait_for_cancel_on = Some(command_id);
        self
    }
}

impl CommandHandler for ScriptedHandler {
    fn handle(&self, context: CommandContext) -> HandlerFuture<'_> {
        let result = self.result.clone();
        let delay = self.delay;
        let wait = self.wait_for_cancel_on == Some(context.command.command_id);
        let started = Arc::clone(&self.started);
        let captured = Arc::clone(&self.captured);
        Box::pin(async move {
            if let Ok(mut slot) = captured.lock() {
                slot.push(context.cancellation.clone());
            }
            started.store(true, Ordering::SeqCst);
            context
                .events
                .emit(WorkerRunEventType::RunStarted, json!({"phase": "testing"}))
                .await;
            let lease_token = context.command.lease_token.clone();
            context
                .events
                .emit_log(
                    "info",
                    format!(
                        "handler log with lease {lease_token} and token atr_agt_TEST_runtime_secret"
                    ),
                )
                .await;
            context.events.emit_progress(0.5, Some("halfway")).await;
            if wait {
                context.cancellation.cancelled().await;
            } else if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
            result
        })
    }
}

#[derive(Clone)]
struct RecordedRequest {
    received_at: std::time::Instant,
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: String,
}

impl RecordedRequest {
    fn authorization(&self) -> Option<&str> {
        self.headers.get("authorization").map(String::as_str)
    }
    fn protocol(&self) -> Option<&str> {
        self.headers.get("x-atrium-protocol").map(String::as_str)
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
                    "retryable": status == 429 || status == 503,
                }
            }),
        )
    }
}

struct FakeState {
    commands: Mutex<VecDeque<CommandEnvelope>>,
    requests: Mutex<Vec<RecordedRequest>>,
    lease_lost: Mutex<HashSet<LeaseId>>,
    result_lease_lost: Mutex<HashSet<CommandId>>,
    result_failures_remaining: AtomicUsize,
    result_retry_ms: AtomicUsize,
    event_failures_remaining: AtomicUsize,
    partial_ack: AtomicBool,
    result_attempts: Mutex<Vec<(CommandId, CommandResultRequest)>>,
    results: Mutex<Vec<(CommandId, CommandResultRequest)>>,
    result_recorded_at: Mutex<HashMap<CommandId, Timestamp>>,
    event_attempts: AtomicUsize,
    event_batches: Mutex<Vec<(CommandId, WorkerEventBatchRequest)>>,
    lease_renewals: Mutex<Vec<(LeaseId, LeaseExtendRequest)>>,
    server_ahead_ms: AtomicI64,
    claim_processing_ms: AtomicU64,
    claim_delay_ms: AtomicU64,
    phase_delay_ms: AtomicU64,
    periodic_fault: Mutex<Option<(usize, FakeReply)>>,
    first_periodic_processing_ms: AtomicU64,
    periodic_delay_ms: AtomicU64,
    periodic_ready: tokio::sync::Notify,
    hold_reviewer: AtomicBool,
    reviewer_replies: Mutex<VecDeque<Option<FakeReply>>>,
    heartbeat_stale: AtomicBool,
    heartbeat_revoked: AtomicBool,
    heartbeat_cancel: Mutex<Vec<CommandId>>,
    register_override: Mutex<Option<FakeReply>>,
    heartbeat_override: Mutex<Option<FakeReply>>,
    register_capacity_override: Mutex<Option<u32>>,
    register_build_capacity_override: Mutex<Option<u32>>,
    heartbeat_capacity_override: Mutex<Option<u32>>,
    heartbeat_build_capacity_override: Mutex<Option<u32>>,
}

impl FakeState {
    fn new() -> Self {
        Self {
            commands: Mutex::new(VecDeque::new()),
            requests: Mutex::new(Vec::new()),
            lease_lost: Mutex::new(HashSet::new()),
            result_lease_lost: Mutex::new(HashSet::new()),
            result_failures_remaining: AtomicUsize::new(0),
            result_retry_ms: AtomicUsize::new(375),
            event_failures_remaining: AtomicUsize::new(0),
            partial_ack: AtomicBool::new(false),
            result_attempts: Mutex::new(Vec::new()),
            results: Mutex::new(Vec::new()),
            result_recorded_at: Mutex::new(HashMap::new()),
            event_attempts: AtomicUsize::new(0),
            event_batches: Mutex::new(Vec::new()),
            lease_renewals: Mutex::new(Vec::new()),
            server_ahead_ms: AtomicI64::new(0),
            claim_processing_ms: AtomicU64::new(0),
            claim_delay_ms: AtomicU64::new(0),
            phase_delay_ms: AtomicU64::new(0),
            periodic_fault: Mutex::new(None),
            first_periodic_processing_ms: AtomicU64::new(0),
            periodic_delay_ms: AtomicU64::new(0),
            periodic_ready: tokio::sync::Notify::new(),
            hold_reviewer: AtomicBool::new(false),
            reviewer_replies: Mutex::new(VecDeque::new()),
            heartbeat_stale: AtomicBool::new(false),
            heartbeat_revoked: AtomicBool::new(false),
            heartbeat_cancel: Mutex::new(Vec::new()),
            register_override: Mutex::new(None),
            heartbeat_override: Mutex::new(None),
            register_capacity_override: Mutex::new(None),
            register_build_capacity_override: Mutex::new(None),
            heartbeat_capacity_override: Mutex::new(None),
            heartbeat_build_capacity_override: Mutex::new(None),
        }
    }

    fn respond(&self, method: &str, path: &str, body: &str) -> FakeReply {
        if method != "POST" {
            return FakeReply::error(404, "not_found", "Not found.");
        }
        if path == "/api/v1/worker/register" {
            if let Some(reply) = self
                .register_override
                .lock()
                .ok()
                .and_then(|slot| slot.clone())
            {
                return reply;
            }
            return FakeReply::json(
                200,
                &RegisterResponse {
                    worker_id: id_worker(),
                    protocol_version: WORKER_PROTOCOL_VERSION,
                    server_time: self.server_now(),
                    heartbeat_interval_ms: 30,
                    lease_ttl_ms: 1_000,
                    claim_wait_max_ms: 0,
                    desired_state: WorkerDesiredState::Run,
                    stale_build: false,
                    capacity_override: self
                        .register_capacity_override
                        .lock()
                        .ok()
                        .and_then(|slot| *slot),
                    build_capacity_override: self
                        .register_build_capacity_override
                        .lock()
                        .ok()
                        .and_then(|slot| *slot),
                },
            );
        }
        if path == "/api/v1/worker/openai" {
            let report: Value = serde_json::from_str(body).unwrap();
            let pending = matches!(report["state"].as_str(), Some("required" | "verifying"));
            return FakeReply::json(200, &json!({"request_id":pending.then_some(REQUEST_ID)}));
        }
        if path == "/api/v1/worker/heartbeat" {
            if let Some(reply) = self
                .heartbeat_override
                .lock()
                .ok()
                .and_then(|slot| slot.clone())
            {
                return reply;
            }
            let cancel_requested = self
                .heartbeat_cancel
                .lock()
                .map_or_else(|_| Vec::new(), |items| items.clone());
            return FakeReply::json(
                200,
                &HeartbeatResponse {
                    server_time: self.server_now(),
                    desired_state: WorkerDesiredState::Run,
                    lease_ttl_ms: 1_000,
                    heartbeat_interval_ms: 30,
                    claim_wait_max_ms: 0,
                    cancel_requested,
                    protocol_version: WORKER_PROTOCOL_VERSION,
                    stale_build: self.heartbeat_stale.load(Ordering::SeqCst),
                    revoked: self.heartbeat_revoked.load(Ordering::SeqCst),
                    capacity_override: self
                        .heartbeat_capacity_override
                        .lock()
                        .ok()
                        .and_then(|slot| *slot),
                    build_capacity_override: self
                        .heartbeat_build_capacity_override
                        .lock()
                        .ok()
                        .and_then(|slot| *slot),
                },
            );
        }
        if path == "/api/v1/worker/commands/claim" || path == "/api/v1/worker/claim" {
            let command = self
                .commands
                .lock()
                .ok()
                .and_then(|mut queue| queue.pop_front());
            return match command {
                Some(mut command) => {
                    let ahead = self.server_ahead_ms.load(Ordering::SeqCst);
                    if ahead != 0 || self.claim_processing_ms.load(Ordering::SeqCst) != 0 {
                        let duration = command.expires_at.unix_millis() - command.issued_at.unix_millis();
                        let issued = self.server_now().unix_millis();
                        command.issued_at = Timestamp::from_unix_millis(issued).unwrap();
                        command.expires_at = Timestamp::from_unix_millis(issued + duration).unwrap();
                    }
                    FakeReply::json(200, &ClaimResponse { command })
                }
                None => FakeReply {
                    status: 204,
                    body: String::new(),
                },
            };
        }
        let segments: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
        // api/v1/worker/commands/{id}/events|result
        if segments.len() == 6
            && segments[0] == "api"
            && segments[1] == "v1"
            && segments[2] == "worker"
            && segments[3] == "commands"
        {
            let Ok(command_id) = CommandId::parse(segments[4]) else {
                return FakeReply::error(404, "not_found", "Not found.");
            };
            if segments[5] == "events" {
                self.event_attempts.fetch_add(1, Ordering::SeqCst);
                let Ok(request) = serde_json::from_str::<WorkerEventBatchRequest>(body) else {
                    return FakeReply::error(400, "malformed_request", "Malformed request.");
                };
                if self
                    .lease_lost
                    .lock()
                    .is_ok_and(|set| set.contains(&request.lease_id))
                {
                    return FakeReply::error(409, "lease_lost", "Lease is no longer active.");
                }
                if self
                    .event_failures_remaining
                    .try_update(Ordering::SeqCst, Ordering::SeqCst, |value| {
                        value.checked_sub(1)
                    })
                    .is_ok()
                {
                    return FakeReply::error(503, "dependency_unavailable", "Try again.");
                }
                if self.partial_ack.swap(false, Ordering::SeqCst) {
                    return FakeReply::json(200, &WorkerEventBatchResponse { accepted_up_to: 1 });
                }
                let accepted_up_to = request
                    .events
                    .iter()
                    .map(|event| event.worker_seq)
                    .max()
                    .unwrap_or(0);
                if let Ok(mut batches) = self.event_batches.lock() {
                    batches.push((command_id, request));
                }
                return FakeReply::json(200, &WorkerEventBatchResponse { accepted_up_to });
            }
            if segments[5] == "result" {
                let Ok(request) = serde_json::from_str::<CommandResultRequest>(body) else {
                    return FakeReply::error(400, "malformed_request", "Malformed request.");
                };
                if let Ok(mut attempts) = self.result_attempts.lock() {
                    attempts.push((command_id, request.clone()));
                }
                if self
                    .result_lease_lost
                    .lock()
                    .is_ok_and(|set| set.contains(&command_id))
                {
                    return FakeReply::error(409, "lease_lost", "Lease is no longer active.");
                }
                if self
                    .result_failures_remaining
                    .try_update(Ordering::SeqCst, Ordering::SeqCst, |value| {
                        value.checked_sub(1)
                    })
                    .is_ok()
                {
                    return FakeReply::json(
                        503,
                        &json!({
                            "error": {
                                "code": "dependency_unavailable",
                                "message": "Try again.",
                                "request_id": REQUEST_ID,
                                "retryable": true,
                                "details": { "retry_after_ms": self.result_retry_ms.load(Ordering::SeqCst) }
                            }
                        }),
                    );
                }
                let recorded_at = self.result_recorded_at.lock().map_or_else(
                    |_| timestamp_now(),
                    |mut map| *map.entry(command_id).or_insert_with(timestamp_now),
                );
                if let Ok(mut results) = self.results.lock() {
                    results.push((command_id, request.clone()));
                }
                return FakeReply::json(
                    200,
                    &CommandResultResponse {
                        command_id,
                        status: request.status,
                        recorded_at,
                    },
                );
            }
        }
        // api/v1/worker/leases/{lease_id}/heartbeat
        if segments.len() == 6
            && segments[0] == "api"
            && segments[1] == "v1"
            && segments[2] == "worker"
            && segments[3] == "leases"
            && segments[5] == "heartbeat"
        {
            let Ok(lease_id) = LeaseId::parse(segments[4]) else {
                return FakeReply::error(404, "not_found", "Not found.");
            };
            if self
                .lease_lost
                .lock()
                .is_ok_and(|set| set.contains(&lease_id))
            {
                return FakeReply::error(409, "lease_lost", "Lease is no longer active.");
            }
            let Ok(request) = serde_json::from_str::<LeaseExtendRequest>(body) else {
                return FakeReply::error(400, "malformed_request", "Malformed request.");
            };
            if let Ok(mut renewals) = self.lease_renewals.lock() {
                renewals.push((lease_id, request.clone()));
            }
            let expires_at = Timestamp::from_unix_millis(
                self.server_now().unix_millis()
                    + i64::try_from(request.extend_ms).unwrap_or(1_000),
            )
            .unwrap_or_else(|_| timestamp_now());
            return FakeReply::json(
                200,
                &LeaseExtendResponse {
                    lease_id,
                    expires_at,
                },
            );
        }
        FakeReply::error(404, "not_found", "Not found.")
    }

    fn server_now(&self) -> Timestamp {
        Timestamp::from_unix_millis(timestamp_now().unix_millis() + self.server_ahead_ms.load(Ordering::SeqCst)).unwrap()
    }
}

struct FakeWorkerServer {
    base_url: String,
    state: Arc<FakeState>,
    accept_task: tokio::task::JoinHandle<()>,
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
                    let _ = handle_fake_connection(stream, state).await;
                });
            }
        });
        Self {
            base_url: format!("http://127.0.0.1:{}", address.port()),
            state,
            accept_task,
        }
    }

    fn base_url(&self) -> &str {
        &self.base_url
    }

    fn push_command(&self, command: CommandEnvelope) {
        self.state
            .commands
            .lock()
            .expect("commands")
            .push_back(command);
    }

    fn set_lease_lost(&self, lease_id: LeaseId) {
        self.state
            .lease_lost
            .lock()
            .expect("lease_lost")
            .insert(lease_id);
    }

    fn set_result_lease_lost(&self, command_id: CommandId) {
        self.state
            .result_lease_lost
            .lock()
            .expect("result_lease_lost")
            .insert(command_id);
    }

    fn set_result_failures(&self, count: usize) {
        self.state
            .result_failures_remaining
            .store(count, Ordering::SeqCst);
    }

    fn set_event_failures(&self, count: usize) {
        self.state
            .event_failures_remaining
            .store(count, Ordering::SeqCst);
    }

    fn set_register_override(&self, reply: FakeReply) {
        *self
            .state
            .register_override
            .lock()
            .expect("register override") = Some(reply);
    }

    fn set_register_capacity_overrides(
        &self,
        capacity_override: Option<u32>,
        build_capacity_override: Option<u32>,
    ) {
        *self
            .state
            .register_capacity_override
            .lock()
            .expect("register capacity override") = capacity_override;
        *self
            .state
            .register_build_capacity_override
            .lock()
            .expect("register build override") = build_capacity_override;
    }

    fn set_heartbeat_capacity_overrides(
        &self,
        capacity_override: Option<u32>,
        build_capacity_override: Option<u32>,
    ) {
        *self
            .state
            .heartbeat_capacity_override
            .lock()
            .expect("heartbeat capacity override") = capacity_override;
        *self
            .state
            .heartbeat_build_capacity_override
            .lock()
            .expect("heartbeat build override") = build_capacity_override;
    }

    fn set_heartbeat_override(&self, reply: FakeReply) {
        *self
            .state
            .heartbeat_override
            .lock()
            .expect("heartbeat override") = Some(reply);
    }

    fn requests(&self) -> Vec<RecordedRequest> {
        self.state.requests.lock().expect("requests").clone()
    }

    fn results(&self) -> Vec<(CommandId, CommandResultRequest)> {
        self.state.results.lock().expect("results").clone()
    }

    fn result_attempts(&self) -> Vec<(CommandId, CommandResultRequest)> {
        self.state.result_attempts.lock().expect("attempts").clone()
    }

    fn event_batches(&self) -> Vec<(CommandId, WorkerEventBatchRequest)> {
        self.state.event_batches.lock().expect("batches").clone()
    }

    fn lease_renewals(&self) -> Vec<(LeaseId, LeaseExtendRequest)> {
        self.state.lease_renewals.lock().expect("renewals").clone()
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

impl Drop for FakeWorkerServer {
    fn drop(&mut self) {
        self.accept_task.abort();
    }
}

fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        426 => "Upgrade Required",
        429 => "Too Many Requests",
        503 => "Service Unavailable",
        _ => "Status",
    }
}

async fn handle_fake_connection(stream: TcpStream, state: Arc<FakeState>) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).await? == 0 {
        return Ok(());
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_owned();
    let raw_path = parts.next().unwrap_or("").to_owned();
    let path = raw_path
        .split_once('?')
        .map_or(raw_path.as_str(), |(path, _)| path)
        .to_owned();
    let mut headers = HashMap::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).await? == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
        }
    }
    let content_length = headers
        .get("content-length")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    let mut body_bytes = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body_bytes).await?;
    }
    let body = String::from_utf8_lossy(&body_bytes).into_owned();
    if let Ok(mut requests) = state.requests.lock() {
        requests.push(RecordedRequest {
            received_at: std::time::Instant::now(),
            method: method.clone(),
            path: raw_path.clone(),
            headers: headers.clone(),
            body: body.clone(),
        });
    }
    // Named phase requests and periodic renewal can fail independently.
    let periodic =
        raw_path.starts_with("/api/v1/worker/leases/") && raw_path.ends_with("/heartbeat");
    let reply = if raw_path.ends_with("/heartbeat?phase=reviewer") {
        if state.hold_reviewer.load(Ordering::SeqCst) {
            // Hold the response until the client drops the in-flight preflight.
            reader.read_to_end(&mut Vec::new()).await?;
            return Ok(());
        }
        state.reviewer_replies.lock().unwrap().pop_front().flatten()
    } else if periodic {
        match state.periodic_fault.lock().unwrap().as_mut() {
            Some((0, reply)) => Some(reply.clone()),
            Some((remaining, _)) => {
                *remaining -= 1;
                None
            }
            None => None,
        }
    } else {
        None
    };
    if periodic {
        let processing = state.first_periodic_processing_ms.swap(0, Ordering::SeqCst);
        state.periodic_ready.notify_one();
        if processing > 0 {
            // The phase can reach the server before this request acquires its lock.
            tokio::time::sleep(Duration::from_millis(processing)).await;
        }
    }
    if raw_path.ends_with("/claim") {
        let processing = state.claim_processing_ms.load(Ordering::SeqCst);
        if processing > 0 {
            tokio::time::sleep(Duration::from_millis(processing)).await;
        }
    }
    let reply = reply.unwrap_or_else(|| state.respond(&method, &path, &body));
    // Delay the response after the server has already chosen the expiry.
    let delay = if periodic {
        state.periodic_delay_ms.load(Ordering::SeqCst)
    } else if raw_path.ends_with("/heartbeat?phase=reviewer") {
        state.phase_delay_ms.load(Ordering::SeqCst)
    } else if raw_path.ends_with("/claim") && reply.status == 200 {
        state.claim_delay_ms.load(Ordering::SeqCst)
    } else {
        0
    };
    if delay > 0 {
        tokio::time::sleep(Duration::from_millis(delay)).await;
    }
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nConnection: close\r\nCache-Control: no-store\r\n",
        reply.status,
        reason_phrase(reply.status)
    );
    if !reply.body.is_empty() {
        head.push_str("Content-Type: application/json\r\n");
    }
    let _ = write!(head, "Content-Length: {}\r\n\r\n", reply.body.len());
    let writer = reader.get_mut();
    writer.write_all(head.as_bytes()).await?;
    if !reply.body.is_empty() {
        writer.write_all(reply.body.as_bytes()).await?;
    }
    writer.flush().await?;
    Ok(())
}

struct RuntimeFixture {
    root: PathBuf,
    token_file: PathBuf,
    data_dir: PathBuf,
    repo_root: PathBuf,
    worktree_root: PathBuf,
    tmp_root: PathBuf,
    toolchain_dir: PathBuf,
}

impl RuntimeFixture {
    fn new(label: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let root = std::env::temp_dir().join(format!(
            "atrium-p202-runtime-{label}-{}-{id}-{nanos}",
            std::process::id()
        ));
        let data_dir = root.join("data");
        let repo_root = root.join("repos");
        let worktree_root = root.join("worktrees");
        let tmp_root = root.join("tmp");
        let toolchain_dir = root.join("toolchain");
        for dir in [
            &data_dir,
            &repo_root,
            &worktree_root,
            &tmp_root,
            &toolchain_dir,
        ] {
            fs::create_dir_all(dir).expect("create dir");
        }
        let token_file = root.join("worker.token");
        fs::write(&token_file, format!("{FAKE_AGENT_TOKEN}\n")).expect("token file");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&token_file, fs::Permissions::from_mode(0o600))
                .expect("chmod token");
        }
        let root = fs::canonicalize(&root).expect("canonical root");
        Self {
            root,
            token_file,
            data_dir,
            repo_root,
            worktree_root,
            tmp_root,
            toolchain_dir,
        }
    }

    fn env(&self, server_url: &str) -> HashMap<String, String> {
        HashMap::from([
            (SERVER_URL_ENV.to_owned(), server_url.to_owned()),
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
            (
                TOOLCHAIN_PATH_ENV.to_owned(),
                self.toolchain_dir.to_string_lossy().into_owned(),
            ),
            (OPENCODE_BIN_ENV.to_owned(), "missing-opencode".to_owned()),
            (RUNTIME_ENV.to_owned(), "fake".to_owned()),
            (CAPACITY_ENV.to_owned(), "1".to_owned()),
            (POLL_INTERVAL_ENV.to_owned(), "15".to_owned()),
            (HEARTBEAT_INTERVAL_ENV.to_owned(), "25".to_owned()),
            (LEASE_TTL_ENV.to_owned(), "400".to_owned()),
        ])
    }

    fn config(&self, server_url: &str) -> WorkerConfig {
        let env = self.env(server_url);
        WorkerConfig::from_lookup(|name| env.get(name).cloned()).expect("runtime config")
    }
}

impl Drop for RuntimeFixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

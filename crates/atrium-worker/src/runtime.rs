//! Async worker runtime shell (P2-02): registration, heartbeat, claim loop, lease renewal, event
//! batching, idempotent result submission, cancellation and graceful shutdown.
//!
//! The runtime is transport/execution agnostic through the [`CommandHandler`] trait: the worker
//! binary registers the P2-06 `AtriumExecutor` (`run_task`/`merge_run`), while tests use scripted
//! handlers. [`UnavailableExecutorHandler`] remains as an explicit fallback that reports an
//! infrastructure failure instead of pretending work was done.
//!
//! # Cancellation and lease loss
//!
//! Every active command has a [`Cancellation`] token shared with its handler, lease-renewal task
//! and event batcher. Lease loss (`409 lease_lost`), a server cancellation request, heartbeat token
//! revocation/auth failure, protocol mismatch, heartbeat `revoked: true`, and graceful shutdown
//! (SIGTERM/ctrl-c) all cancel the handler. Handlers observe the token and may return a typed
//! `cancelled` result carrying accumulated AI usage evidence; for lease-loss/server-cancel
//! cancellations and graceful shutdown that usage-bearing result is submitted once through the
//! normal idempotent result route (the server settles late cancelled-command usage without double
//! counting). A handler that races cancellation and returns a success/failure payload with AI
//! usage is downgraded to a cancelled usage-bearing result (never a stale success) and delivered
//! once. Revocation/protocol cancellations still submit nothing; normal completions flush their
//! event batch and submit a retryable idempotent result.

use std::collections::HashMap;
use std::fmt;
use std::fmt::Write as _;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use atrium_contracts::common::TokenUsage;
use atrium_contracts::domain::ProtocolFailureClass;
use atrium_contracts::ids::{CommandId, LeaseId, WorkerId};
use atrium_contracts::renderer::RendererRegistration;
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::Validate;
use atrium_contracts::worker::{
    ActiveLease, ClaimRequest, CommandEnvelope, CommandError, CommandKind, CommandResultPayload,
    CommandResultRequest, CommandResultStatus, DiskPressure, GitCapability, HeartbeatRequest,
    LeaseExtendRequest, OpencodeCapability, RegisterRequest, RegisterResponse, RunTaskResult,
    SandboxMode, ToolchainInfo, ToolchainPathClass, WORKER_PROTOCOL_VERSION, WorkerCapabilities,
    WorkerDesiredState, WorkerDisk, WorkerEventBatchRequest, WorkerLoad, WorkerRunEvent,
    WorkerRunEventType, WorkerRuntimeStatus,
};
use atrium_core::redaction::RedactionConfig;
use serde_json::{Value, json};
use tokio::sync::{Mutex, mpsc};
use tokio::task::{JoinHandle, JoinSet};
use tracing::{debug, info, warn};

use crate::capacity::{BuildLimiter, BuildPermit, CapacityChange, CapacityControl};
use crate::cleanup::{
    ActiveWorktrees, BuildCleanupReport, DEFAULT_CLEANUP_MAX_ENTRIES, TargetCleanup,
    TargetCleanupStatus,
};
use crate::client::{ClientError, DEFAULT_REQUEST_TIMEOUT, WorkerClient};
use crate::config::{ConfigError, WorkerConfig, WorkerRuntimeKind, build_commit, worker_version};
use crate::exec::{CancelToken, CommandRunner, ExecPolicy};
use crate::opencode::OpenCodeConfig;
use crate::protocol::timestamp_now;
use crate::update::bridge::{UpdateJobOutcome, UpdatePhase, WorkerUpdateBridge};
use crate::update::delete_cleanup_bridge::{DeleteCleanupJobOutcome, WorkerDeleteCleanupBridge};
use crate::update::sync::{CheckoutSyncPolicy, CheckoutSyncService};
use crate::update::sync_bridge::{CheckoutSyncJobOutcome, WorkerCheckoutSyncBridge};
use crate::worktree::{WorktreeConfig, WorktreeService};

mod capture_chat;
mod live;

const EVENT_BATCH_SIZE: usize = 25;
const EVENT_FLUSH_INTERVAL: Duration = Duration::from_millis(50);
// Keep the same request through short deploys, including many quick Retry-After responses.
// A permanently broken route must not keep an otherwise renewable lease alive indefinitely.
const DELIVERY_WINDOW: Duration = Duration::from_secs(300);
const INITIAL_BACKOFF: Duration = Duration::from_millis(200);
const MAX_BACKOFF: Duration = Duration::from_secs(30);
const HANDLER_CANCEL_DRAIN_TIMEOUT: Duration = Duration::from_secs(5);
// Pinned verification may need two seconds each for abort and usage collection,
// three for the managed process, then a final ownership check and Git removal.
const PINNED_CANCEL_DRAIN_TIMEOUT: Duration = Duration::from_secs(15);
const COMMAND_DRAIN_TIMEOUT: Duration = Duration::from_secs(5);

fn millis_u64(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// Reason a command or the runtime was cancelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandCancelReason {
    /// Lease expired/was reassigned or lease renewal failed with `409 lease_lost`.
    LeaseLost,
    /// Server heartbeat requested cancellation of this command.
    ServerRequested,
    /// Worker token/worker registration was revoked or rejected.
    Revocation,
    /// Protocol version mismatch / fatal protocol error.
    ProtocolUnsupported,
    /// Graceful shutdown (SIGTERM/ctrl-c) or caller shutdown.
    Shutdown,
}

/// Cooperative cancellation token with async waiting and an exec-compatible [`CancelToken`].
#[derive(Clone)]
pub struct Cancellation {
    token: CancelToken,
    reason: Arc<StdMutex<Option<CommandCancelReason>>>,
}

impl Default for Cancellation {
    fn default() -> Self {
        Self::new()
    }
}

impl Cancellation {
    /// Creates a fresh, not-yet-cancelled token.
    #[must_use]
    pub fn new() -> Self {
        Self {
            token: CancelToken::new(),
            reason: Arc::new(StdMutex::new(None)),
        }
    }

    /// Requests cancellation; idempotent. The first reason is preserved.
    pub fn cancel(&self, reason: CommandCancelReason) {
        if let Ok(mut slot) = self.reason.lock()
            && slot.is_none()
        {
            *slot = Some(reason);
        }
        self.token.cancel();
    }

    /// Returns true once cancellation has been requested.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.token.is_cancelled()
    }

    /// Returns the first cancellation reason, when cancelled.
    #[must_use]
    pub fn reason(&self) -> Option<CommandCancelReason> {
        self.reason.lock().ok().and_then(|slot| *slot)
    }

    /// Waits until cancellation is requested.
    pub async fn cancelled(&self) {
        self.token.cancelled().await;
    }

    /// Returns an execution-runner compatible cancellation token.
    #[must_use]
    pub fn exec_token(&self) -> CancelToken {
        self.token.clone()
    }
}

type PinLocks = Mutex<HashMap<atrium_contracts::ids::TaskId, std::sync::Weak<Mutex<()>>>>;

/// Shared services context available to command handlers (worktree/runner/OpenCode config).
#[derive(Clone)]
pub struct WorkerServices {
    config: Arc<WorkerConfig>,
    runner: CommandRunner,
    worktree: WorktreeService,
    opencode_config: OpenCodeConfig,
    probes: Arc<live::Probes>,
    capacity: Arc<CapacityControl>,
    active_worktrees: Arc<ActiveWorktrees>,
    removed_bytes: Arc<AtomicU64>,
    pin_locks: Arc<PinLocks>,
}

impl fmt::Debug for WorkerServices {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("WorkerServices")
            .field("config", &self.config)
            .field("capacity", &self.capacity.snapshot())
            .finish_non_exhaustive()
    }
}

impl WorkerServices {
    /// Builds contained runner/worktree/OpenCode service configuration from worker config.
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError::Config`] when directories cannot be prepared or the execution policy
    /// is invalid (for example no existing allowlisted toolchain directory).
    pub fn build(config: Arc<WorkerConfig>) -> Result<Self, RuntimeError> {
        config
            .ensure_directories()
            .map_err(|error| RuntimeError::Config(error.to_string()))?;
        let allowed_roots = vec![
            config.repo_root().to_path_buf(),
            config.worktree_root().to_path_buf(),
            config.tmp_root().to_path_buf(),
        ];
        let mut path_dirs: Vec<_> = config
            .toolchain_path()
            .iter()
            .filter(|path| path.is_dir())
            .cloned()
            .collect();
        // An absolute OpenCode binary (for example /opt/atrium/bin/opencode) lives outside the
        // toolchain PATH; allowlist its containing directory so the runner can execute it.
        let opencode_bin = config.opencode_bin();
        if opencode_bin.is_absolute()
            && let Some(parent) = opencode_bin.parent()
            && parent.is_dir()
            && !path_dirs.iter().any(|dir| dir == parent)
        {
            path_dirs.push(parent.to_path_buf());
        }
        if path_dirs.is_empty() {
            return Err(RuntimeError::Config(
                "no ATRIUM_WORKER_TOOLCHAIN_PATH directory exists".to_owned(),
            ));
        }
        let policy = ExecPolicy::builder()
            .allowed_roots(allowed_roots)
            .path_dirs(path_dirs)
            .run_root(config.tmp_root().to_path_buf())
            .known_secret(config.token().expose_secret().to_owned())
            .build()
            .map_err(|error| {
                RuntimeError::Config(format!("invalid execution policy: {}", safe_error(&error)))
            })?;
        let runner = CommandRunner::with_direct_sandbox(policy).with_build_settings(&config);
        let worktree_config = WorktreeConfig::new(config.worktree_root(), config.repo_root());
        let worktree = WorktreeService::new(worktree_config, runner.clone()).map_err(|error| {
            RuntimeError::Config(format!(
                "invalid worktree service config: {}",
                safe_error(&error)
            ))
        })?;
        let mut opencode_config = OpenCodeConfig::new(crate::opencode::DEFAULT_BASE_URL)
            .with_accepted_versions(config.opencode_accepted_versions().iter().cloned());
        if config.openai_oauth {
            opencode_config.openai_login = Some(crate::opencode::OpenAiLogin::new(
                config.opencode_secret_env(),
            ));
        } else {
            opencode_config
                .process_secret_env
                .extend_from_slice(config.opencode_secret_env());
        }
        if let Some(model) = config.opencode_default_model() {
            opencode_config = opencode_config.with_model(model.to_owned());
        }
        if let Some(process) = opencode_config.process.as_mut() {
            process.program = config.opencode_bin().to_string_lossy().into_owned();
        }
        if let Some(owner_config_dir) = config.opencode_config_dir() {
            opencode_config = opencode_config.with_owner_config_dir(owner_config_dir);
        }
        let capacity = CapacityControl::new(
            config.recommended_capacity(),
            config.capacity(),
            config.build_capacity(),
        );
        Ok(Self {
            config,
            runner,
            worktree,
            opencode_config,
            probes: Arc::default(),
            capacity,
            active_worktrees: ActiveWorktrees::new(),
            removed_bytes: Arc::default(),
            pin_locks: Arc::default(),
        })
    }

    /// Worker configuration.
    #[must_use]
    pub fn config(&self) -> &Arc<WorkerConfig> {
        &self.config
    }

    /// Bounded command runner for git/verify/OpenCode process execution.
    #[must_use]
    pub const fn runner(&self) -> &CommandRunner {
        &self.runner
    }

    /// Git worktree service.
    #[must_use]
    pub const fn worktree(&self) -> &WorktreeService {
        &self.worktree
    }

    /// Base `OpenCode` adapter configuration (callers may clone and adjust per run).
    #[must_use]
    pub const fn opencode_config(&self) -> &OpenCodeConfig {
        &self.opencode_config
    }

    pub(crate) fn track_runtime(
        &self,
        runtime: Arc<dyn crate::opencode::OpenCodeRuntime>,
    ) -> live::Probe {
        self.probes.track(runtime, self.config.heartbeat_interval())
    }

    /// Runtime capacity controller (claim capacity + resizable build limiter).
    #[must_use]
    pub fn capacity_control(&self) -> &Arc<CapacityControl> {
        &self.capacity
    }

    /// Shared resizable limiter for concurrent heavy build/verify/render stages.
    #[must_use]
    pub fn build_limiter(&self) -> Arc<BuildLimiter> {
        self.capacity.build_limiter()
    }

    /// Registry of run worktrees active in this worker process (cleanup safety).
    #[must_use]
    pub fn active_worktrees(&self) -> &Arc<ActiveWorktrees> {
        &self.active_worktrees
    }

    /// A replacement lease can arrive on another slot before the previous owner
    /// hears its cancellation. Wait only for this worker's run of the same task.
    /// Git still enforces ownership across processes and on dirty checkouts.
    pub(crate) async fn lock_pin(
        &self,
        task: atrium_contracts::ids::TaskId,
    ) -> tokio::sync::OwnedMutexGuard<()> {
        let lock = {
            let mut pins = self.pin_locks.lock().await;
            pins.retain(|_, lock| lock.strong_count() > 0);
            let entry = pins.entry(task).or_default();
            entry.upgrade().unwrap_or_else(|| {
                let lock = Arc::new(Mutex::new(()));
                *entry = Arc::downgrade(&lock);
                lock
            })
        };
        lock.lock_owned().await
    }

    fn cleanup_target_tracked(&self, path: &std::path::Path) -> Option<bool> {
        // A broken Git checkout is not proof of an empty index.
        self.worktree
            .target_has_tracked_files(path)
            .or_else(|| (!matches!(path.join(".git").try_exists(), Ok(false))).then_some(true))
    }

    fn disk(&self) -> WorkerDisk {
        let mut disk = self.config.disk.measure(&self.config);
        disk.removed_bytes = self.removed_bytes.load(Ordering::Relaxed);
        disk.cache_gib = self.runner.cache_gib();
        disk
    }

    pub(crate) fn disk_allows_build(&self) -> bool {
        self.disk().pressure < DiskPressure::Stop
    }

    /// Runs the startup sweep for stale run `target/` dirs and orphaned executor tmp dirs.
    #[must_use]
    pub fn cleanup_stale_artifacts_on_startup(&self) -> BuildCleanupReport {
        self.sweep("startup")
    }

    /// Runs the startup/idle sweep when no commands are active (executor tmp dirs + target dirs).
    #[must_use]
    pub fn cleanup_idle_artifacts(&self) -> BuildCleanupReport {
        self.sweep("idle")
    }

    fn sweep(&self, operation: &'static str) -> BuildCleanupReport {
        if !self.config.build_cleanup_enabled() {
            return BuildCleanupReport::default();
        }
        let config = self.config.build_cleanup_config();
        let mut report = crate::cleanup::cleanup_stale_build_artifacts(
            &config,
            &self.active_worktrees,
            &|path| self.cleanup_target_tracked(path),
        );
        if self.active_worktrees.snapshot().is_empty() {
            let pressure = self.disk().pressure;
            crate::cleanup::cargo::cargo_scratch(
                &config,
                &mut report,
                matches!(pressure, DiskPressure::Clean | DiskPressure::Stop),
            );
        }
        self.removed_bytes
            .fetch_add(report.bytes_freed, Ordering::Relaxed);
        log_build_cleanup_report(operation, &report);
        report
    }

    /// Strips only `target/` from preserved/orphaned run worktrees after a command finishes.
    #[must_use]
    pub fn cleanup_preserved_targets(
        &self,
        worktrees: &[std::path::PathBuf],
    ) -> Vec<TargetCleanup> {
        if !self.config.build_cleanup_enabled() || worktrees.is_empty() {
            return Vec::new();
        }
        worktrees
            .iter()
            .map(|worktree| {
                let cleanup = crate::cleanup::cleanup_preserved_worktree_target(
                    self.config.worktree_root(),
                    worktree,
                    &self.active_worktrees,
                    &|path| self.cleanup_target_tracked(path),
                    DEFAULT_CLEANUP_MAX_ENTRIES,
                );
                log_target_cleanup("post_command", &cleanup);
                self.removed_bytes
                    .fetch_add(cleanup.bytes_freed, Ordering::Relaxed);
                cleanup
            })
            .collect()
    }
}

fn log_build_cleanup_report(operation: &'static str, report: &BuildCleanupReport) {
    if report.is_empty() {
        return;
    }
    if report.removed_entries > 0 {
        info!(
            operation,
            removed_targets = report.removed_targets.len(),
            removed_cargo_dirs = report.removed_cargo_dirs.len(),
            removed_executor_dirs = report.removed_executor_dirs.len(),
            removed_entries = report.removed_entries,
            bytes_freed = report.bytes_freed,
            skipped_active = report.skipped_active.len(),
            skipped_tracked = report.skipped_tracked.len(),
            skipped_unsafe = report.skipped_unsafe.len(),
            failed = report.failed.len(),
            truncated = report.truncated,
            "worker build cleanup completed"
        );
    }
    for (path, error) in &report.failed {
        warn!(
            operation,
            path = %path.display(),
            error = %error,
            "worker build cleanup skipped a path after an error"
        );
    }
    if report.truncated {
        warn!(
            operation,
            "worker build cleanup hit its entry budget and stopped early"
        );
    }
}

fn log_target_cleanup(operation: &'static str, cleanup: &TargetCleanup) {
    match &cleanup.status {
        TargetCleanupStatus::Removed => info!(
            operation,
            worktree = %cleanup.worktree.display(),
            removed_entries = cleanup.removed_entries,
            bytes_freed = cleanup.bytes_freed,
            "removed preserved run worktree target directory"
        ),
        TargetCleanupStatus::SkippedTracked => info!(
            operation,
            worktree = %cleanup.worktree.display(),
            "preserved target directory contains tracked files; left untouched"
        ),
        TargetCleanupStatus::SkippedActive => debug!(
            operation,
            worktree = %cleanup.worktree.display(),
            "preserved target directory belongs to an active run; left untouched"
        ),
        TargetCleanupStatus::SkippedSymlink | TargetCleanupStatus::SkippedUnsafe => warn!(
            operation,
            worktree = %cleanup.worktree.display(),
            "skipped unsafe or symlinked path during build cleanup"
        ),
        TargetCleanupStatus::Failed(error) => warn!(
            operation,
            worktree = %cleanup.worktree.display(),
            error = %error,
            "build cleanup failed for preserved worktree"
        ),
        TargetCleanupStatus::Truncated => warn!(
            operation,
            worktree = %cleanup.worktree.display(),
            "build cleanup hit its entry budget for preserved worktree"
        ),
        TargetCleanupStatus::Missing => {}
    }
}

/// Event sink handed to command handlers; assigns monotonic `worker_seq` values and redacts/bounds
/// every payload before queueing it for the idempotent batch uploader.
#[derive(Clone)]
pub struct EventSink {
    sender: mpsc::Sender<WorkerRunEvent>,
    sequence: Arc<Mutex<u64>>,
    redaction: RedactionConfig,
}

impl EventSink {
    /// Creates an in-memory sink and receiver pair for handler tests/embedding.
    ///
    /// Production runtime tasks construct an [`EventSink`] over the batched uploader channel;
    /// this exposes the same redaction/sequence behavior to direct handler tests.
    #[must_use]
    pub fn channel(redaction: RedactionConfig) -> (Self, mpsc::Receiver<WorkerRunEvent>) {
        let (sender, receiver) = mpsc::channel(256);
        (
            Self {
                sender,
                sequence: Arc::new(Mutex::new(0)),
                redaction,
            },
            receiver,
        )
    }

    /// Optional guard telemetry must not block other evidence or leave sequence gaps.
    pub(crate) fn try_modulator(&self, payload: &Value) {
        let Ok(mut sequence) = self.sequence.try_lock() else {
            return;
        };
        let Ok(slot) = self.sender.try_reserve() else {
            return;
        };
        *sequence = sequence.saturating_add(1);
        slot.send(WorkerRunEvent {
            worker_seq: *sequence,
            event_type: WorkerRunEventType::RunLog,
            occurred_at: timestamp_now(),
            payload: sanitize_event_payload(&self.redaction, payload),
        });
    }

    /// Emits one bounded/redacted run event.
    pub async fn emit(&self, event_type: WorkerRunEventType, payload: Value) {
        let payload = sanitize_event_payload(&self.redaction, &payload);
        let mut sequence = self.sequence.lock().await;
        let next = sequence.saturating_add(1);
        let event = WorkerRunEvent {
            worker_seq: next,
            event_type,
            occurred_at: timestamp_now(),
            payload,
        };
        // A cancelled send on a full channel did not enqueue anything.
        if self.sender.send(event).await.is_ok() {
            *sequence = next;
        }
    }

    /// Emits a `run.log` event with a bounded/redacted message.
    pub async fn emit_log(&self, level: &str, message: impl Into<String>) {
        let message = message.into();
        self.emit(
            WorkerRunEventType::RunLog,
            json!({ "level": level, "message": message }),
        )
        .await;
    }

    /// Emits a `run.phase_changed` event.
    pub async fn emit_phase(&self, phase: impl Into<String>) {
        self.emit(
            WorkerRunEventType::RunPhaseChanged,
            json!({ "phase": phase.into() }),
        )
        .await;
    }

    /// Emits a `run.progress` event with optional bounded message.
    pub async fn emit_progress(&self, progress: f64, message: Option<&str>) {
        let progress = if progress.is_finite() {
            progress.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let mut payload = json!({ "progress": progress });
        if let Some(message) = message
            && let Some(object) = payload.as_object_mut()
        {
            object.insert("message".to_owned(), Value::String(message.to_owned()));
        }
        self.emit(WorkerRunEventType::RunProgress, payload).await;
    }
}

/// A failed preflight never authorizes a model call. Only an explicit budget
/// decision is evidence of exhaustion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhaseAuthorizationError {
    /// The server explicitly rejected the budget reservation.
    BudgetExhausted,
    /// A transport, rate limit or server failure prevented authorization.
    Unavailable,
    /// The server rejected the request for a non-budget reason.
    Rejected,
    /// Lease loss or a fatal worker error has already cancelled the command.
    Cancelled,
}

/// Server-checked gate invoked before a model phase launches.
///
/// The production runtime renews the command lease through the server, which also verifies the
/// run-scoped budget reservation is active and unexpired; expired/released capacity fails the
/// gate so a paid model call (including the reviewer) cannot launch unreserved.
pub trait PhaseBudgetGate: Send + Sync {
    /// Authorizes one model phase (`agent` or `reviewer`).
    fn authorize_phase<'a>(
        &'a self,
        phase: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<(), PhaseAuthorizationError>> + Send + 'a>>;
}

impl PhaseBudgetGate for LeaseRenewalInputs {
    fn authorize_phase<'a>(
        &'a self,
        phase: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<(), PhaseAuthorizationError>> + Send + 'a>> {
        Box::pin(async move {
            // A long verify may have crossed several periodic renewals. Freeze
            // the current lease window once for this preflight and all retries.
            let window = self.phase_window().min(DEFAULT_REQUEST_TIMEOUT);
            let deadline = tokio::time::Instant::now() + window;
            tokio::select! {
                biased;
                () = self.cancellation.cancelled() => Err(PhaseAuthorizationError::Cancelled),
                () = self.shutdown.cancelled() => Err(PhaseAuthorizationError::Cancelled),
                () = tokio::time::sleep_until(deadline) => Err(PhaseAuthorizationError::Unavailable),
                result = self.check_phase(phase, deadline) => result,
            }
        })
    }
}

/// Context passed to a [`CommandHandler`].
#[derive(Clone)]
pub struct CommandContext {
    /// Full command envelope (contains the lease credential; never log it).
    pub command: Arc<CommandEnvelope>,
    /// Bound worker id.
    pub worker_id: WorkerId,
    /// Current lease expiry (updated best-effort by the renewal loop on the shared state).
    pub lease_expires_at: Timestamp,
    /// Event sink for streamed progress/evidence events.
    pub events: EventSink,
    /// Lease-loss/shutdown cancellation token.
    pub cancellation: Cancellation,
    /// Worktree/runner/OpenCode services context.
    pub services: Arc<WorkerServices>,
    /// Optional server-backed phase budget gate (wired by the live worker runtime).
    pub phase_budget_gate: Option<Arc<dyn PhaseBudgetGate>>,
}

impl CommandContext {
    /// Returns the execution-runner compatible cancellation token.
    #[must_use]
    pub fn exec_cancel_token(&self) -> CancelToken {
        self.cancellation.exec_token()
    }

    /// Waits for a shared heavy build/verify/render slot, respecting command cancellation.
    ///
    /// The limiter is resizable at runtime: active builds keep their permits when capacity is
    /// lowered, and waits are cancelled cleanly on lease loss/shutdown without acquiring.
    #[must_use]
    pub async fn acquire_build_slot(&self) -> Option<BuildPermit> {
        let limiter = self.services.capacity_control().build_limiter();
        if let Some(permit) = limiter.try_acquire() {
            return Some(permit);
        }
        self.events
            .emit_log("info", "Waiting for a free build/verify slot.")
            .await;
        let acquire = limiter.acquire();
        tokio::pin!(acquire);
        tokio::select! {
            biased;
            () = self.cancellation.cancelled() => None,
            permit = &mut acquire => Some(permit),
        }
    }
}

/// Outcome returned by a [`CommandHandler`] for one command.
#[derive(Debug, Clone)]
pub struct CommandExecutionResult {
    /// Terminal status.
    pub status: CommandResultStatus,
    /// Kind-specific result payload.
    pub result: Option<CommandResultPayload>,
    /// Error object for failed/cancelled outcomes.
    pub error: Option<CommandError>,
    /// Token/cost usage.
    pub usage: Option<TokenUsage>,
    /// Artifact references.
    pub artifacts: Vec<atrium_contracts::worker::WorkerArtifactRef>,
}

impl CommandExecutionResult {
    /// Successful result with a typed payload.
    #[must_use]
    pub fn succeeded(result: CommandResultPayload) -> Self {
        Self {
            status: CommandResultStatus::Succeeded,
            result: Some(result),
            error: None,
            usage: None,
            artifacts: Vec::new(),
        }
    }

    /// Failed result with a typed error.
    #[must_use]
    pub fn failed(error: CommandError) -> Self {
        Self {
            status: CommandResultStatus::Failed,
            result: None,
            error: Some(error),
            usage: None,
            artifacts: Vec::new(),
        }
    }

    /// Cancelled result.
    #[must_use]
    pub fn cancelled(error: Option<CommandError>) -> Self {
        Self {
            status: CommandResultStatus::Cancelled,
            result: None,
            error,
            usage: None,
            artifacts: Vec::new(),
        }
    }
}

/// Boxed future returned by [`CommandHandler::handle`].
pub type HandlerFuture<'a> = Pin<Box<dyn Future<Output = CommandExecutionResult> + Send + 'a>>;

/// Pluggable command executor interface (P2-06 registers the real run/merge executor).
pub trait CommandHandler: Send + Sync + 'static {
    /// Executes one claimed command and returns its terminal result.
    fn handle(&self, context: CommandContext) -> HandlerFuture<'_>;
}

/// Minimal shell handler used until P2-06 registers the real executor.
///
/// It never pretends a run succeeded; it emits start/phase events and returns an infrastructure
/// failure (`executor_not_configured`) so the server can retry on the infrastructure budget.
#[derive(Debug, Clone, Copy, Default)]
pub struct UnavailableExecutorHandler;

impl CommandHandler for UnavailableExecutorHandler {
    fn handle(&self, context: CommandContext) -> HandlerFuture<'_> {
        Box::pin(async move {
            context.events.emit_phase("executor_unavailable").await;
            CommandExecutionResult::failed(CommandError::new(
                "executor_not_configured",
                ProtocolFailureClass::Infrastructure,
                false,
                "No command executor is registered on this worker.",
            ))
        })
    }
}

/// Fatal runtime stop reasons propagated to the main loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FatalKind {
    Auth,
    ProtocolUnsupported,
    Revoked,
    UpdateRejected,
    UpdateReconciliation,
    UpdateDeliveryExhausted,
}

/// Runtime errors with fixed, secret-free messages.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RuntimeError {
    /// Configuration/token-file error.
    #[error("{0}")]
    Config(String),
    /// Worker token/auth failure stopped the worker.
    #[error("worker authentication failed: {0}")]
    Auth(String),
    /// Server rejected the worker protocol version (426).
    #[error("worker protocol version is not supported by the server: {0}")]
    ProtocolUnsupported(String),
    /// Server revoked the worker registration.
    #[error("worker registration was revoked")]
    Revoked,
    /// Transport/runtime setup failure.
    #[error("worker runtime failed: {0}")]
    Transport(String),
    /// Installation or handoff failed after the worker had accepted a job.
    #[error("update receipt rejected; inspect the job and local state before restarting")]
    UpdateRejected,
    /// A managed job failed or activation was not authorized by the control plane.
    #[error("managed update requires manual reconciliation before restart")]
    UpdateReconciliation,
    /// The service manager must wait for human reconciliation of the update.
    #[error(
        "update_delivery_exhausted: inspect the update job and local receipts before restarting"
    )]
    UpdateDeliveryExhausted,
    /// A signed update was installed and the process should exit for restart.
    #[error("worker update installed; restart required (exit code {exit_code})")]
    RestartRequired {
        /// Exit code requested by the restart handoff.
        exit_code: i32,
    },
}

impl From<ConfigError> for RuntimeError {
    fn from(value: ConfigError) -> Self {
        Self::Config(value.to_string())
    }
}

struct ActiveCommand {
    lease_id: LeaseId,
    lease_expires_at: Timestamp,
    started_at: Timestamp,
    progress: f64,
    cancellation: Cancellation,
}

#[derive(Default)]
struct SharedState {
    active: StdMutex<HashMap<CommandId, ActiveCommand>>,
    fatal: StdMutex<Option<FatalKind>>,
    claiming_allowed: AtomicBool,
    // Cover the gap between a side lane starting a claim and its lease
    // becoming visible. Git and workspace cleanup have no command slot.
    background_work: tokio::sync::RwLock<()>,
}

impl SharedState {
    fn set_claiming_allowed(&self, allowed: bool) {
        self.claiming_allowed.store(allowed, Ordering::SeqCst);
    }

    fn claiming_allowed(&self) -> bool {
        self.claiming_allowed.load(Ordering::SeqCst)
    }

    fn set_fatal(&self, kind: FatalKind) {
        if let Ok(mut slot) = self.fatal.lock()
            && slot.is_none()
        {
            *slot = Some(kind);
        }
    }

    fn fatal(&self) -> Option<FatalKind> {
        self.fatal.lock().ok().and_then(|slot| *slot)
    }

    fn active_snapshot(&self) -> Vec<(CommandId, ActiveLease)> {
        let Ok(active) = self.active.lock() else {
            return Vec::new();
        };
        active
            .iter()
            .map(|(command_id, lease)| {
                (
                    *command_id,
                    ActiveLease {
                        command_id: *command_id,
                        lease_id: lease.lease_id,
                        progress: lease.progress,
                        started_at: lease.started_at,
                    },
                )
            })
            .collect()
    }

    fn active_count(&self) -> usize {
        self.active.lock().map_or(0, |active| active.len())
    }

    fn cancel_command(&self, command_id: CommandId, reason: CommandCancelReason) -> bool {
        let cancellation = self.active.lock().ok().and_then(|active| {
            active
                .get(&command_id)
                .map(|lease| lease.cancellation.clone())
        });
        if let Some(cancellation) = cancellation {
            cancellation.cancel(reason);
            true
        } else {
            false
        }
    }

    fn cancel_all(&self, reason: CommandCancelReason) {
        let cancellations: Vec<Cancellation> = self.active.lock().map_or_else(
            |_| Vec::new(),
            |active| {
                active
                    .values()
                    .map(|lease| lease.cancellation.clone())
                    .collect()
            },
        );
        for cancellation in cancellations {
            cancellation.cancel(reason);
        }
    }

    fn update_lease_expiry(&self, command_id: CommandId, expires_at: Timestamp) {
        if let Ok(mut active) = self.active.lock()
            && let Some(lease) = active.get_mut(&command_id)
        {
            lease.lease_expires_at = expires_at;
        }
    }

    fn remove(&self, command_id: CommandId) {
        if let Ok(mut active) = self.active.lock() {
            active.remove(&command_id);
        }
    }
}

/// Worker runtime shell.
pub struct WorkerRuntime {
    config: Arc<WorkerConfig>,
    client: WorkerClient,
    services: Arc<WorkerServices>,
    handler: Arc<dyn CommandHandler>,
    capabilities: WorkerCapabilities,
    capabilities_digest: String,
    updates: Option<Arc<WorkerUpdateBridge>>,
    checkout_sync_policy: Option<CheckoutSyncPolicy>,
    delete_cleanup_polling: bool,
}

impl fmt::Debug for WorkerRuntime {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("WorkerRuntime")
            .field("config", &self.config)
            .field("client", &self.client)
            .field("capabilities", &self.capabilities)
            .finish_non_exhaustive()
    }
}

impl WorkerRuntime {
    /// Creates a runtime from validated configuration and a command handler.
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError`] when the server URL/services setup is invalid.
    pub fn new(
        config: WorkerConfig,
        handler: Arc<dyn CommandHandler>,
    ) -> Result<Self, RuntimeError> {
        let config = Arc::new(config);
        let client = WorkerClient::new(&config).map_err(|error| {
            RuntimeError::Config(format!("invalid worker server URL: {}", safe_error(&error)))
        })?;
        let services = Arc::new(WorkerServices::build(Arc::clone(&config))?);
        let capabilities = detect_capabilities(&config);
        let capabilities_digest = capabilities_digest(&capabilities);
        Ok(Self {
            config,
            client,
            services,
            handler,
            capabilities,
            capabilities_digest,
            updates: None,
            checkout_sync_policy: None,
            delete_cleanup_polling: false,
        })
    }

    /// Creates a runtime with an explicit client (tests using custom timeouts).
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError`] when services setup is invalid.
    pub fn with_client(
        config: WorkerConfig,
        client: WorkerClient,
        handler: Arc<dyn CommandHandler>,
    ) -> Result<Self, RuntimeError> {
        let config = Arc::new(config);
        let services = Arc::new(WorkerServices::build(Arc::clone(&config))?);
        let capabilities = detect_capabilities(&config);
        let capabilities_digest = capabilities_digest(&capabilities);
        Ok(Self {
            config,
            client,
            services,
            handler,
            capabilities,
            capabilities_digest,
            updates: None,
            checkout_sync_policy: None,
            delete_cleanup_polling: false,
        })
    }

    /// Enables bounded permanent-delete workspace cleanup job polling
    /// (`POST /api/v1/worker/delete-cleanup/*`) using the worker's worktree service.
    #[must_use]
    pub const fn with_delete_cleanup_polling(mut self) -> Self {
        self.delete_cleanup_polling = true;
        self
    }

    /// Enables signed update-job polling/state reporting (`POST /api/v1/worker/update-jobs/*`).
    #[must_use]
    pub fn with_updates(mut self, updates: Arc<WorkerUpdateBridge>) -> Self {
        self.updates = Some(updates);
        self
    }

    /// Enables bounded checkout-sync job polling (`POST /api/v1/worker/checkout-sync/*`) using
    /// the validated update/git git policy.
    ///
    /// When omitted, or when the sync service configuration is ineligible, the worker never
    /// calls the checkout-sync claim endpoint.
    #[must_use]
    pub fn with_checkout_sync_policy(mut self, policy: CheckoutSyncPolicy) -> Self {
        self.checkout_sync_policy = Some(policy);
        self
    }

    /// Returns the detected/advertised capabilities.
    #[must_use]
    pub const fn capabilities(&self) -> &WorkerCapabilities {
        &self.capabilities
    }

    /// Returns the capability digest reported in heartbeats.
    #[must_use]
    pub fn capabilities_digest(&self) -> &str {
        &self.capabilities_digest
    }

    /// Overrides the advertised/claimed command kinds (for example adding `design.render` when
    /// the renderer handler is wired) and recomputes the capability digest.
    #[must_use]
    pub fn with_command_kinds(mut self, kinds: Vec<CommandKind>) -> Self {
        if !kinds.is_empty() {
            self.capabilities.command_kinds = kinds;
            self.capabilities_digest = capabilities_digest(&self.capabilities);
        }
        self
    }

    /// Finalize renderer capabilities after selecting command kinds. Registration and
    /// claim share this list; static generation has no external adapter dependency.
    #[must_use]
    pub fn with_renderers(mut self, renderers: Vec<RendererRegistration>) -> Self {
        if !renderers.iter().any(|adapter| {
            adapter
                .protocol_versions
                .contains(&atrium_contracts::renderer::RENDERER_PROTOCOL_VERSION)
        }) {
            self.capabilities
                .command_kinds
                .retain(|kind| *kind != CommandKind::DesignRender);
        }
        self.capabilities.renderers = renderers;
        self.capabilities_digest = capabilities_digest(&self.capabilities);
        self
    }

    /// Sets the sandbox modes reported in worker capabilities.
    #[must_use]
    pub fn with_sandbox_modes(mut self, sandboxes: Vec<SandboxMode>) -> Self {
        if !sandboxes.is_empty() {
            self.capabilities.sandboxes = sandboxes;
            self.capabilities_digest = capabilities_digest(&self.capabilities);
        }
        self
    }

    /// Runs the worker with OS shutdown signals (SIGTERM/ctrl-c).
    ///
    /// # Errors
    ///
    /// Returns a typed [`RuntimeError`] when configuration/auth/protocol fails fatally.
    pub async fn run(self) -> Result<(), RuntimeError> {
        let shutdown = Cancellation::new();
        let listener = spawn_signal_listener(shutdown.clone());
        let result = self.run_with_shutdown(shutdown).await;
        listener.abort();
        result
    }

    /// Runs the worker until `shutdown` is cancelled by the caller (tests/embedding).
    ///
    /// # Errors
    ///
    /// Returns a typed [`RuntimeError`] when configuration/auth/protocol fails fatally.
    #[allow(clippy::too_many_lines)]
    pub async fn run_with_shutdown(self, shutdown: Cancellation) -> Result<(), RuntimeError> {
        let worker_key = self.config.load_or_create_worker_key()?;
        let _ = self.services.cleanup_stale_artifacts_on_startup();
        let state = Arc::new(SharedState::default());
        let registration = self.register_with_backoff(&worker_key, &shutdown).await?;
        let worker_id = registration.worker_id;
        let registration_change = self.services.capacity_control().apply_overrides(
            registration.capacity_override,
            registration.build_capacity_override,
        );
        log_capacity_change(worker_id, &registration_change);
        let mut capacity_receiver = self.services.capacity_control().subscribe();
        let lease_ttl_ms = registration.lease_ttl_ms.max(1);
        let heartbeat_interval = if registration.heartbeat_interval_ms > 0 {
            Duration::from_millis(registration.heartbeat_interval_ms)
        } else {
            self.config.heartbeat_interval()
        };
        let heartbeat_interval = heartbeat_interval.max(Duration::from_millis(10));
        let poll_interval = self.config.poll_interval().max(Duration::from_millis(5));
        let mut claiming_allowed = matches!(registration.desired_state, WorkerDesiredState::Run);
        let mut stale_build = registration.stale_build;
        info!(
            worker_id = %worker_id,
            worker_key = %worker_key,
            name = %self.config.worker_name(),
            lease_ttl_ms,
            stale_build,
            "worker registered"
        );
        if stale_build {
            warn!(
                worker_id = %worker_id,
                build_commit = %build_commit(),
                "worker build is stale relative to the server expected commit"
            );
        }
        state.set_claiming_allowed(
            self.updates.is_none() && claiming_allowed && self.services.disk_allows_build(),
        );

        let checkout_sync_bridge = match &self.checkout_sync_policy {
            Some(policy) => match CheckoutSyncService::new(&self.services, policy.clone()) {
                Ok(service) => Some(Arc::new(WorkerCheckoutSyncBridge::new(service))),
                Err(error) => {
                    warn!(
                        worker_id = %worker_id,
                        error = %safe_error(&error),
                        "checkout sync configuration is ineligible; disabling checkout sync polling"
                    );
                    None
                }
            },
            None => None,
        };
        let mut sync_task = checkout_sync_bridge.map(|bridge| {
            let client = self.client.clone();
            let state = Arc::clone(&state);
            let shutdown = shutdown.clone();
            tokio::spawn(async move {
                run_checkout_sync_loop(client, bridge, worker_id, state, shutdown, poll_interval)
                    .await;
            })
        });
        let login_task = self
            .services
            .opencode_config()
            .openai_login
            .clone()
            .map(|login| {
                let client = self.client.clone();
                let services = self.services.clone();
                let shutdown = shutdown.clone();
                tokio::spawn(async move {
                    login.run(&services, &client, worker_id, &shutdown).await;
                })
            });
        let chat_model = std::env::var("ATRIUM_CAPTURE_CHAT_MODEL")
            .ok()
            .filter(|model| {
                !model.trim().is_empty()
                    && matches!(
                        self.config.runtime(),
                        crate::config::WorkerRuntimeKind::Opencode
                    )
            });
        let chat_task = chat_model.map(|model| {
            let client = self.client.clone();
            let services = self.services.clone();
            let state = state.clone();
            let shutdown = shutdown.clone();
            tokio::spawn(async move {
                loop {
                    tokio::select! {
                        ()=shutdown.cancelled()=>break,
                        ()=tokio::time::sleep(poll_interval.max(Duration::from_secs(2)))=>{}
                    }
                    let _permit = state.background_work.read().await;
                    if !shutdown.is_cancelled()
                        && state.claiming_allowed()
                        && state.active_count()
                            < services.capacity_control().effective_capacity() as usize
                    {
                        capture_chat::process(
                            &client, worker_id, &services, &model, &shutdown, &state,
                        )
                        .await;
                    }
                }
            })
        });
        let mut cleanup_task = self.delete_cleanup_polling.then(|| {
            let bridge = Arc::new(WorkerDeleteCleanupBridge::new(
                self.services.worktree().clone(),
            ));
            let client = self.client.clone();
            let state = Arc::clone(&state);
            let shutdown = shutdown.clone();
            tokio::spawn(async move {
                run_delete_cleanup_loop(client, bridge, worker_id, state, shutdown, poll_interval)
                    .await;
            })
        });

        let mut heartbeat_timer = tokio::time::interval(heartbeat_interval);
        heartbeat_timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        if self.updates.is_some() {
            // Registration just refreshed the worker. An immediate concurrent
            // heartbeat locks its row, making the initial SKIP LOCKED update
            // claim look empty. Use the advertised interval during the poll.
            heartbeat_timer.reset();
        }
        let mut next_claim = tokio::time::Instant::now();
        let mut claim_backoff = INITIAL_BACKOFF;
        let mut active_tasks: JoinSet<()> = JoinSet::new();
        let mut next_update_poll = tokio::time::Instant::now();
        let updates = self
            .updates
            .as_ref()
            .map(|bridge| bridge.for_runtime(shutdown.exec_token()));
        let mut update_poll_enabled = updates.is_some();
        let mut update_phase = UpdatePhase::Claim;
        let mut restart_exit_code: Option<i32> = None;
        let mut sweeps = JoinSet::new();
        let mut last_sweep = tokio::time::Instant::now();
        let mut previous = self.services.disk().pressure;
        let mut pending_sweep = false;

        'worker: loop {
            if shutdown.is_cancelled() || state.fatal().is_some() {
                break;
            }
            let active_count = state.active_count();
            let pressure = self.services.disk().pressure;
            if previous != pressure {
                info!(?pressure, ?previous, "worker disk admission changed");
            }
            let low = matches!(pressure, DiskPressure::Clean | DiskPressure::Stop);
            if sweeps.is_empty() {
                pending_sweep |= (low
                    && (pressure != previous || last_sweep.elapsed() >= Duration::from_secs(60)))
                    || last_sweep.elapsed() >= Duration::from_secs(3600);
            }
            previous = pressure;
            if pending_sweep
                && update_phase != UpdatePhase::Terminal
                && self.config.build_cleanup_enabled()
                && sweeps.is_empty()
                && active_tasks.is_empty()
                && active_count == 0
                && let Ok(_exclusive) = state.background_work.try_write()
            {
                // No new work may race with an executor scratch sweep. Keep the
                // heartbeat and control plane responsive during large deletions.
                state.set_claiming_allowed(false);
                let services = Arc::clone(&self.services);
                sweeps.spawn_blocking(move || {
                    let _ = services.cleanup_idle_artifacts();
                });
                pending_sweep = false;
            }
            let disk_ready = pressure < DiskPressure::Stop
                && sweeps.is_empty()
                && !(pending_sweep && low && self.config.build_cleanup_enabled());
            let update_ready = update_poll_enabled
                && (disk_ready || update_phase == UpdatePhase::Terminal)
                && active_count == 0;
            if update_ready
                && tokio::time::Instant::now() >= next_update_poll
                && let Some(updates) = &updates
            {
                // Never wait on an in-flight checkout here: heartbeats must
                // continue until that lane has delivered its original result.
                let Ok(_exclusive) = state.background_work.try_write() else {
                    next_update_poll = tokio::time::Instant::now() + poll_interval;
                    continue;
                };
                state.set_claiming_allowed(false);
                // Keep one poll and the exclusive workspace permit for the
                // entire delivery. A tick must never reissue a claim, staging
                // operation or restart request. The blocking stages also see
                // the shutdown token if we leave the loop during a download.
                let poll = updates.poll(&self.client, worker_id, timestamp_now());
                tokio::pin!(poll);
                let mut overlapping_control = None;
                let result = loop {
                    tokio::select! {
                        biased;
                        () = shutdown.cancelled() => break 'worker,
                        result = &mut poll => break result,
                        _ = heartbeat_timer.tick() => {
                            let heartbeat = self.heartbeat_once(
                                worker_id, &state, &mut claiming_allowed, &mut stale_build,
                                lease_ttl_ms, &shutdown,
                            );
                            // A transport can yield after connecting but before
                            // writing its request. Keep driving both exchanges;
                            // a serial peer might need the first request before
                            // it can respond to the second. Never drop a pending
                            // revocation just because delivery completed first.
                            tokio::pin!(heartbeat);
                            let mut completed = None;
                            let action = loop {
                                tokio::select! {
                                    biased;
                                    () = shutdown.cancelled() => break 'worker,
                                    action = &mut heartbeat => break action,
                                    out = &mut poll, if completed.is_none() => completed = Some(out),
                                }
                            };
                            if matches!(action, HeartbeatAction::Stop) {
                                break 'worker;
                            }
                            if let Some(result) = completed {
                                overlapping_control = Some(action);
                                break result;
                            }
                        }
                    }
                };
                if shutdown.is_cancelled() || state.fatal().is_some() {
                    break;
                }
                // Only a heartbeat still outstanding at the terminal ACK can
                // substitute for a fresh control request. Never retry a denial
                // or let registration authorize a fast managed activation.
                let mut heartbeat_confirmed = false;
                if let Ok(receipt) = &result
                    && receipt.requires_heartbeat()
                {
                    let action = if let Some(action) = overlapping_control {
                        action
                    } else {
                        tokio::select! {
                            biased;
                            () = shutdown.cancelled() => break 'worker,
                            action = self.heartbeat_once(
                                worker_id, &state, &mut claiming_allowed, &mut stale_build,
                                lease_ttl_ms, &shutdown,
                            ) => action,
                        }
                    };
                    match action {
                        HeartbeatAction::Stop => break 'worker,
                        HeartbeatAction::Continue => heartbeat_confirmed = true,
                        HeartbeatAction::Unavailable => {}
                    }
                }
                let result = match result {
                    Ok(receipt) => receipt
                        .finish(heartbeat_confirmed)
                        .await
                        .map_err(|error| (UpdatePhase::Terminal, error)),
                    Err(error) => Err(error),
                };
                next_update_poll = tokio::time::Instant::now() + poll_interval;
                match result {
                    Ok(UpdateJobOutcome::NoJob) => update_phase = UpdatePhase::Claim,
                    Ok(UpdateJobOutcome::Executed {
                        job_id,
                        succeeded,
                        restart_exit_code: exit_code,
                    }) => {
                        if succeeded {
                            info!(worker_id = %worker_id, update_job_id = %job_id, "worker update installed; requesting restart handoff");
                            restart_exit_code = exit_code.or(Some(0));
                            break;
                        }
                        update_phase = UpdatePhase::Claim;
                        warn!(worker_id = %worker_id, update_job_id = %job_id, "worker update job failed; failure reported to server");
                    }
                    Err((UpdatePhase::Claim, error))
                        if error.is_auth_failure() && update_phase == UpdatePhase::Claim =>
                    {
                        warn!(
                            error = %safe_error(&error),
                            "update job polling is not authorized by the worker token; disabling update polling"
                        );
                        update_poll_enabled = false;
                    }
                    Err((phase, error)) => {
                        if phase == UpdatePhase::Terminal && update_phase != phase {
                            // The server might have committed the terminal POST
                            // even if its reply was lost. Reconcile control state
                            // during backoff, keeping work paused until the ACK.
                            heartbeat_timer.reset_immediately();
                        }
                        if phase != UpdatePhase::Claim {
                            update_phase = phase;
                        }
                        if error.is_auth_failure()
                            || error.is_protocol_unsupported()
                            || (phase == UpdatePhase::Terminal
                                && !error.is_retryable()
                                && error != ClientError::Decode)
                        {
                            warn!(error = %safe_error(&error), "worker update delivery rejected; stopping worker");
                            state.set_fatal(if error.is_auth_failure() {
                                FatalKind::Auth
                            } else if error.is_protocol_unsupported() {
                                FatalKind::ProtocolUnsupported
                            } else if matches!(
                                &error,
                                ClientError::Conflict { code, .. } if code == "update_reconciliation_required"
                            ) {
                                FatalKind::UpdateReconciliation
                            } else if matches!(
                                &error,
                                ClientError::Conflict { code, .. } if code == "update_delivery_exhausted"
                            ) {
                                FatalKind::UpdateDeliveryExhausted
                            } else {
                                FatalKind::UpdateRejected
                            });
                            break;
                        }
                        warn!(error = %safe_error(&error), "update job poll failed; backing off");
                        if let Some(ms) = error.retry_after_ms() {
                            next_update_poll = tokio::time::Instant::now()
                                + poll_interval.max(Duration::from_millis(ms).min(MAX_BACKOFF));
                        }
                    }
                }
            }
            // A committed terminal POST can make the server say Run while
            // this process is still waiting for its restart receipt.
            let can_work = claiming_allowed && update_phase == UpdatePhase::Claim;
            state.set_claiming_allowed(can_work && disk_ready);
            let claim_enabled = can_work
                && shutdown.reason() != Some(CommandCancelReason::Shutdown)
                && active_count < self.services.capacity_control().effective_capacity() as usize;
            if claim_enabled && !disk_ready {
                next_claim = tokio::time::Instant::now() + poll_interval;
            } else if claim_enabled && tokio::time::Instant::now() >= next_claim {
                match self
                    .claim_once(
                        worker_id,
                        active_count,
                        &mut active_tasks,
                        &state,
                        &shutdown,
                        lease_ttl_ms,
                    )
                    .await
                {
                    ClaimLoopAction::Claimed => {
                        next_claim = tokio::time::Instant::now();
                        claim_backoff = INITIAL_BACKOFF;
                        continue;
                    }
                    ClaimLoopAction::Empty => {
                        claim_backoff = INITIAL_BACKOFF;
                        next_claim = tokio::time::Instant::now() + poll_interval;
                    }
                    ClaimLoopAction::RetryAfter(delay) => {
                        next_claim = tokio::time::Instant::now() + delay;
                    }
                    ClaimLoopAction::Stop => break,
                }
            }
            let claim_enabled = can_work
                && shutdown.reason() != Some(CommandCancelReason::Shutdown)
                && state.active_count()
                    < self.services.capacity_control().effective_capacity() as usize;
            tokio::select! {
                biased;
                () = shutdown.cancelled() => break,
                result = sweeps.join_next(), if !sweeps.is_empty() => {
                    if let Some(Err(error)) = result {
                        warn!(error = %safe_error(&error), "worker disk sweep did not complete");
                    }
                    last_sweep = tokio::time::Instant::now();
                    next_claim = last_sweep;
                }
                joined = active_tasks.join_next(), if !active_tasks.is_empty() => {
                    if let Some(Err(error)) = joined {
                        warn!(error = %safe_error(&error), "worker command task joined with error");
                    }
                    next_claim = tokio::time::Instant::now();
                    pending_sweep = true;
                }
                _ = capacity_receiver.changed() => {
                    next_claim = tokio::time::Instant::now();
                }
                _ = heartbeat_timer.tick() => {
                    match self.heartbeat_once(worker_id, &state, &mut claiming_allowed, &mut stale_build, lease_ttl_ms, &shutdown).await {
                        HeartbeatAction::Continue | HeartbeatAction::Unavailable => {}
                        HeartbeatAction::Stop => break,
                    }
                }
                () = tokio::time::sleep_until(next_update_poll), if update_ready => {}
                () = tokio::time::sleep_until(next_claim), if claim_enabled => {
                    claim_backoff = claim_backoff.min(MAX_BACKOFF);
                    let _ = claim_backoff;
                }
            }
        }

        state.set_claiming_allowed(false);
        state.cancel_all(CommandCancelReason::Shutdown);
        shutdown.cancel(CommandCancelReason::Shutdown);
        while sweeps.join_next().await.is_some() {}
        if let Some(mut handle) = login_task
            && tokio::time::timeout(Duration::from_secs(5), &mut handle)
                .await
                .is_err()
        {
            handle.abort();
            let _ = handle.await;
        }
        if let Some(mut handle) = chat_task
            && tokio::time::timeout(Duration::from_secs(20), &mut handle)
                .await
                .is_err()
        {
            handle.abort();
        }
        if let Some(mut sync_handle) = sync_task.take()
            && tokio::time::timeout(Duration::from_secs(5), &mut sync_handle)
                .await
                .is_err()
        {
            warn!("checkout sync task did not stop within the shutdown grace period; aborting");
            sync_handle.abort();
            let _ = sync_handle.await;
        }
        if let Some(mut cleanup_handle) = cleanup_task.take()
            && tokio::time::timeout(Duration::from_secs(5), &mut cleanup_handle)
                .await
                .is_err()
        {
            warn!("delete cleanup task did not stop within the shutdown grace period; aborting");
            cleanup_handle.abort();
            let _ = cleanup_handle.await;
        }
        let drain_deadline = tokio::time::Instant::now() + COMMAND_DRAIN_TIMEOUT;
        loop {
            if active_tasks.is_empty() {
                break;
            }
            let now = tokio::time::Instant::now();
            if now >= drain_deadline {
                warn!(
                    remaining = active_tasks.len(),
                    "worker shutdown grace period expired; aborting command tasks"
                );
                active_tasks.abort_all();
                while active_tasks.join_next().await.is_some() {}
                break;
            }
            let remaining = drain_deadline - now;
            match tokio::time::timeout(remaining, active_tasks.join_next()).await {
                Ok(Some(Err(error))) => {
                    warn!(error = %safe_error(&error), "worker command task join error during shutdown");
                }
                Ok(Some(Ok(()))) | Err(_) => {}
                Ok(None) => break,
            }
        }

        if let Some(exit_code) = restart_exit_code {
            return Err(RuntimeError::RestartRequired { exit_code });
        }
        if let Some(kind) = state.fatal() {
            let detail = shutdown
                .reason()
                .map_or("fatal worker condition", |reason| match reason {
                    CommandCancelReason::Revocation => "server rejected or revoked the worker",
                    CommandCancelReason::ProtocolUnsupported => "protocol version mismatch",
                    CommandCancelReason::Shutdown => "shutdown",
                    CommandCancelReason::LeaseLost | CommandCancelReason::ServerRequested => {
                        "cancelled"
                    }
                })
                .to_owned();
            return match kind {
                FatalKind::Auth => Err(RuntimeError::Auth(detail)),
                FatalKind::ProtocolUnsupported => Err(RuntimeError::ProtocolUnsupported(detail)),
                FatalKind::Revoked => Err(RuntimeError::Revoked),
                FatalKind::UpdateDeliveryExhausted => Err(RuntimeError::UpdateDeliveryExhausted),
                FatalKind::UpdateRejected => Err(RuntimeError::UpdateRejected),
                FatalKind::UpdateReconciliation => Err(RuntimeError::UpdateReconciliation),
            };
        }
        if shutdown.is_cancelled() && shutdown.reason() != Some(CommandCancelReason::Shutdown) {
            match shutdown.reason() {
                Some(CommandCancelReason::Revocation) => return Err(RuntimeError::Revoked),
                Some(CommandCancelReason::ProtocolUnsupported) => {
                    return Err(RuntimeError::ProtocolUnsupported(
                        "protocol version mismatch".to_owned(),
                    ));
                }
                _ => {}
            }
        }
        info!(worker_id = %worker_id, "worker stopped");
        Ok(())
    }

    async fn register_with_backoff(
        &self,
        worker_key: &str,
        shutdown: &Cancellation,
    ) -> Result<RegisterResponse, RuntimeError> {
        let mut backoff = INITIAL_BACKOFF;
        loop {
            if shutdown.is_cancelled() {
                return Err(RuntimeError::Transport(
                    "shutdown before registration".to_owned(),
                ));
            }
            let snapshot = self.services.capacity_control().snapshot();
            let request = RegisterRequest {
                protocol_version: WORKER_PROTOCOL_VERSION,
                worker_id: None,
                worker_key: Some(worker_key.to_owned()),
                name: self.config.worker_name().to_owned(),
                version: worker_version().to_owned(),
                build_commit: build_commit(),
                os: std::env::consts::OS.to_owned(),
                arch: std::env::consts::ARCH.to_owned(),
                capabilities: self.capabilities.clone(),
                capacity: atrium_contracts::worker::WorkerCapacity {
                    slots: snapshot.capacity_sessions,
                    recommended_slots: Some(snapshot.recommended_sessions),
                    build_capacity_slots: Some(snapshot.build_capacity),
                    labels: {
                        let mut labels = vec!["worker".to_owned()];
                        labels.extend(self.config.capability_tags().iter().cloned());
                        labels
                    },
                },
            };
            if let Err(issues) = request.validate() {
                return Err(RuntimeError::Config(format!(
                    "worker registration request failed validation ({} issues)",
                    issues.len()
                )));
            }
            match self.client.register(&request).await {
                Ok(response) => {
                    if response.protocol_version != WORKER_PROTOCOL_VERSION {
                        return Err(RuntimeError::ProtocolUnsupported(
                            "server accepted an unexpected protocol version".to_owned(),
                        ));
                    }
                    return Ok(response);
                }
                Err(error) if error.is_protocol_unsupported() => {
                    return Err(RuntimeError::ProtocolUnsupported(safe_error(&error)));
                }
                Err(error) if error.is_auth_failure() => {
                    return Err(RuntimeError::Auth(safe_error(&error)));
                }
                Err(error) => {
                    warn!(
                        error = %safe_error(&error),
                        backoff_ms = millis_u64(backoff),
                        "worker registration failed; retrying"
                    );
                    let delay = error
                        .retry_after_ms()
                        .map_or(backoff, Duration::from_millis)
                        .min(MAX_BACKOFF);
                    if !sleep_or_cancel(delay, shutdown).await {
                        return Err(RuntimeError::Transport(
                            "shutdown during registration".to_owned(),
                        ));
                    }
                    backoff = backoff.saturating_mul(2).min(MAX_BACKOFF);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    async fn claim_once(
        &self,
        worker_id: WorkerId,
        active_count: usize,
        active_tasks: &mut JoinSet<()>,
        state: &Arc<SharedState>,
        shutdown: &Cancellation,
        lease_ttl_ms: u64,
    ) -> ClaimLoopAction {
        let capacity = self.services.capacity_control().effective_capacity() as usize;
        let available_slots = u32::try_from(capacity.saturating_sub(active_count))
            .unwrap_or(1)
            .max(1);
        let request = ClaimRequest {
            worker_id,
            available_slots,
            supported_kinds: self.capabilities.command_kinds.clone(),
            wait_ms: 0,
        };
        match self.client.claim(&request).await {
            Ok(Some(response)) => {
                let command = response.command;
                if let Err(issues) = command.validate() {
                    warn!(
                        command_id = %command.command_id,
                        issue_count = issues.len(),
                        "server returned an invalid command envelope; refusing to execute"
                    );
                    return ClaimLoopAction::RetryAfter(self.config.poll_interval());
                }
                let cancellation = Cancellation::new();
                let started_at = timestamp_now();
                let lease_entry = ActiveCommand {
                    lease_id: command.lease_id,
                    lease_expires_at: command.expires_at,
                    started_at,
                    progress: 0.0,
                    cancellation: cancellation.clone(),
                };
                if let Ok(mut active) = state.active.lock() {
                    active.insert(command.command_id, lease_entry);
                }
                info!(
                    worker_id = %worker_id,
                    command_id = %command.command_id,
                    kind = command.kind.as_str(),
                    attempt = command.attempt,
                    "worker claimed command"
                );
                let client = self.client.clone();
                let services = Arc::clone(&self.services);
                let handler = Arc::clone(&self.handler);
                let state_for_task = Arc::clone(state);
                let shutdown_for_task = shutdown.clone();
                let lease_duration_ms = command
                    .expires_at
                    .unix_millis()
                    .saturating_sub(command.issued_at.unix_millis())
                    .max(1);
                let lease_duration_ms = u64::try_from(lease_duration_ms)
                    .unwrap_or(lease_ttl_ms)
                    .min(lease_ttl_ms);
                active_tasks.spawn(async move {
                    run_command_task(CommandTaskInputs {
                        client,
                        command,
                        worker_id,
                        services,
                        handler,
                        state: state_for_task,
                        shutdown: shutdown_for_task,
                        cancellation,
                        lease_duration_ms,
                    })
                    .await;
                });
                ClaimLoopAction::Claimed
            }
            Ok(None) => {
                debug!(worker_id = %worker_id, "no queued command available");
                ClaimLoopAction::Empty
            }
            Err(error) if error.is_auth_failure() => {
                warn!(error = %safe_error(&error), "claim rejected by server auth");
                state.set_fatal(FatalKind::Auth);
                shutdown.cancel(CommandCancelReason::Revocation);
                ClaimLoopAction::Stop
            }
            Err(error) if error.is_protocol_unsupported() => {
                warn!(error = %safe_error(&error), "claim rejected by server protocol");
                state.set_fatal(FatalKind::ProtocolUnsupported);
                shutdown.cancel(CommandCancelReason::ProtocolUnsupported);
                ClaimLoopAction::Stop
            }
            Err(error) if error.is_retryable() => {
                let delay = error
                    .retry_after_ms()
                    .map_or_else(
                        || {
                            let current = state.active.lock().map_or(0, |active| active.len());
                            let _ = current;
                            Duration::from_millis(millis_u64(self.config.poll_interval()).max(50))
                        },
                        Duration::from_millis,
                    )
                    .min(MAX_BACKOFF);
                warn!(error = %safe_error(&error), retry_ms = millis_u64(delay), "claim poll failed; backing off");
                ClaimLoopAction::RetryAfter(delay)
            }
            Err(error) => {
                warn!(error = %safe_error(&error), "claim request failed");
                ClaimLoopAction::RetryAfter(self.config.poll_interval())
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::too_many_lines)]
    async fn heartbeat_once(
        &self,
        worker_id: WorkerId,
        state: &Arc<SharedState>,
        claiming_allowed: &mut bool,
        stale_build: &mut bool,
        lease_ttl_ms: u64,
        shutdown: &Cancellation,
    ) -> HeartbeatAction {
        let snapshot = state.active_snapshot();
        let used_slots = u32::try_from(snapshot.len()).unwrap_or(u32::MAX);
        let active_leases: Vec<ActiveLease> =
            snapshot.into_iter().map(|(_, lease)| lease).collect();
        let status = if active_leases.is_empty() {
            WorkerRuntimeStatus::Idle
        } else {
            WorkerRuntimeStatus::Busy
        };
        let snapshot = self.services.capacity_control().snapshot();
        let request = HeartbeatRequest {
            worker_id,
            status,
            active_leases,
            load: WorkerLoad {
                used_slots,
                capacity_slots: snapshot.capacity_sessions,
                recommended_capacity_slots: Some(snapshot.recommended_sessions),
                build_capacity_slots: Some(snapshot.build_capacity),
            },
            version: worker_version().to_owned(),
            build_commit: build_commit(),
            capabilities_digest: self.capabilities_digest.clone(),
            capabilities: None,
            disk: Some(self.services.disk()),
            opencode_live: self.services.probes.snapshot(),
        };
        let _ = lease_ttl_ms;
        match self.client.heartbeat(&request).await {
            Ok(response) => {
                if response.revoked {
                    warn!(worker_id = %worker_id, "worker registration was revoked by server");
                    state.set_fatal(FatalKind::Revoked);
                    shutdown.cancel(CommandCancelReason::Revocation);
                    return HeartbeatAction::Stop;
                }
                if response.stale_build && !*stale_build {
                    warn!(worker_id = %worker_id, build_commit = %build_commit(), "server reports stale worker build");
                }
                *stale_build = response.stale_build;
                let keep_claiming = matches!(response.desired_state, WorkerDesiredState::Run);
                if keep_claiming != *claiming_allowed {
                    info!(
                        worker_id = %worker_id,
                        desired_state = ?response.desired_state,
                        "worker desired state changed"
                    );
                }
                *claiming_allowed = keep_claiming;
                let change = self
                    .services
                    .capacity_control()
                    .apply_overrides(response.capacity_override, response.build_capacity_override);
                log_capacity_change(worker_id, &change);
                if change.capacity_changed
                    && change.current.capacity_sessions < change.previous.capacity_sessions
                {
                    info!(
                        worker_id = %worker_id,
                        previous_capacity = change.previous.capacity_sessions,
                        capacity = change.current.capacity_sessions,
                        active_commands = state.active_count(),
                        "worker capacity lowered; no new claims while active runs finish"
                    );
                }
                for command_id in response.cancel_requested {
                    if state.cancel_command(command_id, CommandCancelReason::ServerRequested) {
                        info!(
                            worker_id = %worker_id,
                            command_id = %command_id,
                            "server requested command cancellation"
                        );
                    }
                }
                HeartbeatAction::Continue
            }
            Err(error) if error.is_auth_failure() => {
                warn!(error = %safe_error(&error), "heartbeat rejected by server auth");
                state.set_fatal(FatalKind::Auth);
                shutdown.cancel(CommandCancelReason::Revocation);
                HeartbeatAction::Stop
            }
            Err(error) if error.is_protocol_unsupported() => {
                warn!(error = %safe_error(&error), "heartbeat rejected by server protocol");
                state.set_fatal(FatalKind::ProtocolUnsupported);
                shutdown.cancel(CommandCancelReason::ProtocolUnsupported);
                HeartbeatAction::Stop
            }
            Err(error) => {
                warn!(error = %safe_error(&error), "heartbeat failed");
                HeartbeatAction::Unavailable
            }
        }
    }
}

fn log_capacity_change(worker_id: WorkerId, change: &CapacityChange) {
    if !change.changed() {
        return;
    }
    info!(
        worker_id = %worker_id,
        previous_capacity = change.previous.capacity_sessions,
        capacity = change.current.capacity_sessions,
        recommended_capacity = change.current.recommended_sessions,
        capacity_override = ?change.current.capacity_override,
        previous_build_capacity = change.previous.build_capacity,
        build_capacity = change.current.build_capacity,
        build_capacity_override = ?change.current.build_capacity_override,
        capacity_changed = change.capacity_changed,
        build_capacity_changed = change.build_capacity_changed,
        override_changed = change.override_changed,
        "worker capacity updated from server override"
    );
    if change
        .current
        .capacity_override
        .is_some_and(|value| value >= change.current.recommended_sessions)
        && change.capacity_changed
    {
        debug!(
            worker_id = %worker_id,
            recommended_capacity = change.current.recommended_sessions,
            capacity = change.current.capacity_sessions,
            "worker capacity override was clamped to the hardware recommendation"
        );
    }
}

async fn run_checkout_sync_loop(
    client: WorkerClient,
    bridge: Arc<WorkerCheckoutSyncBridge>,
    worker_id: WorkerId,
    state: Arc<SharedState>,
    shutdown: Cancellation,
    poll_interval: Duration,
) {
    let mut next_poll = tokio::time::Instant::now();
    loop {
        if shutdown.is_cancelled() || state.fatal().is_some() {
            break;
        }
        tokio::select! {
            biased;
            () = shutdown.cancelled() => break,
            () = tokio::time::sleep_until(next_poll) => {}
        }
        if shutdown.is_cancelled() || state.fatal().is_some() {
            break;
        }
        let _permit = state.background_work.read().await;
        if !state.claiming_allowed() || state.active_count() != 0 {
            next_poll = tokio::time::Instant::now() + poll_interval;
            continue;
        }
        let cancel = shutdown.exec_token();
        let outcome = tokio::select! {
            biased;
            () = shutdown.cancelled() => break,
            outcome = bridge.claim_and_execute(
                &client,
                worker_id,
                timestamp_now(),
                Some(cancel),
            ) => outcome,
        };
        match outcome {
            Ok(CheckoutSyncJobOutcome::NoJob) => {
                next_poll = tokio::time::Instant::now() + poll_interval;
            }
            Ok(CheckoutSyncJobOutcome::Submitted {
                job_id,
                result_status,
                job_status,
                replayed,
            }) => {
                info!(
                    worker_id = %worker_id,
                    job_id = %job_id,
                    result_status = ?result_status,
                    job_status = ?job_status,
                    replayed,
                    "worker reported checkout sync result"
                );
                next_poll = tokio::time::Instant::now() + poll_interval;
            }
            Ok(CheckoutSyncJobOutcome::Cancelled { job_id }) => {
                info!(
                    worker_id = %worker_id,
                    job_id = %job_id,
                    "checkout sync interrupted; no result submitted"
                );
                next_poll = tokio::time::Instant::now() + poll_interval;
            }
            Ok(CheckoutSyncJobOutcome::LeaseExpired { job_id }) => {
                warn!(
                    worker_id = %worker_id,
                    job_id = %job_id,
                    "checkout sync lease expired before completion; no result submitted"
                );
                next_poll = tokio::time::Instant::now() + poll_interval;
            }
            Err(error) if error.is_auth_failure() => {
                warn!(
                    worker_id = %worker_id,
                    error = %safe_error(&error),
                    "checkout sync polling is not authorized by the worker token; disabling checkout sync polling"
                );
                break;
            }
            Err(error) if error.is_protocol_unsupported() => {
                warn!(
                    worker_id = %worker_id,
                    error = %safe_error(&error),
                    "checkout sync polling rejected by server protocol; disabling checkout sync polling"
                );
                break;
            }
            Err(error) => {
                warn!(
                    worker_id = %worker_id,
                    error = %safe_error(&error),
                    "checkout sync poll failed; backing off"
                );
                next_poll = tokio::time::Instant::now() + poll_interval;
            }
        }
    }
}

#[allow(clippy::too_many_lines)]
async fn run_delete_cleanup_loop(
    client: WorkerClient,
    bridge: Arc<WorkerDeleteCleanupBridge>,
    worker_id: WorkerId,
    state: Arc<SharedState>,
    shutdown: Cancellation,
    poll_interval: Duration,
) {
    let mut next_poll = tokio::time::Instant::now();
    loop {
        if shutdown.is_cancelled() || state.fatal().is_some() {
            break;
        }
        tokio::select! {
            biased;
            () = shutdown.cancelled() => break,
            () = tokio::time::sleep_until(next_poll) => {}
        }
        if shutdown.is_cancelled() || state.fatal().is_some() {
            break;
        }
        let _permit = state.background_work.read().await;
        if !state.claiming_allowed() || state.active_count() != 0 {
            next_poll = tokio::time::Instant::now() + poll_interval;
            continue;
        }
        let cancel = shutdown.exec_token();
        let outcome = tokio::select! {
            biased;
            () = shutdown.cancelled() => break,
            outcome = bridge.claim_and_execute(
                &client,
                worker_id,
                timestamp_now(),
                Some(cancel),
            ) => outcome,
        };
        match outcome {
            Ok(DeleteCleanupJobOutcome::NoJob) => {
                next_poll = tokio::time::Instant::now() + poll_interval;
            }
            Ok(DeleteCleanupJobOutcome::Submitted {
                job_id,
                result_status,
                job_status,
                replayed,
            }) => {
                info!(
                    worker_id = %worker_id,
                    job_id = %job_id,
                    result_status = ?result_status,
                    job_status = ?job_status,
                    replayed,
                    "worker reported permanent-delete cleanup result"
                );
                next_poll = tokio::time::Instant::now() + poll_interval;
            }
            Ok(DeleteCleanupJobOutcome::Cancelled { job_id }) => {
                info!(
                    worker_id = %worker_id,
                    job_id = %job_id,
                    "delete cleanup interrupted; no result submitted"
                );
                next_poll = tokio::time::Instant::now() + poll_interval;
            }
            Ok(DeleteCleanupJobOutcome::LeaseExpired { job_id }) => {
                warn!(
                    worker_id = %worker_id,
                    job_id = %job_id,
                    "delete cleanup lease expired before completion; no result submitted"
                );
                next_poll = tokio::time::Instant::now() + poll_interval;
            }
            Err(error) if error.is_auth_failure() => {
                warn!(
                    worker_id = %worker_id,
                    error = %safe_error(&error),
                    "delete cleanup polling is not authorized by the worker token; disabling delete cleanup polling"
                );
                break;
            }
            Err(error) if error.is_protocol_unsupported() => {
                warn!(
                    worker_id = %worker_id,
                    error = %safe_error(&error),
                    "delete cleanup polling rejected by server protocol; disabling delete cleanup polling"
                );
                break;
            }
            Err(error) => {
                warn!(
                    worker_id = %worker_id,
                    error = %safe_error(&error),
                    "delete cleanup poll failed; backing off"
                );
                next_poll = tokio::time::Instant::now() + poll_interval;
            }
        }
    }
}

enum ClaimLoopAction {
    Claimed,
    Empty,
    RetryAfter(Duration),
    Stop,
}

enum HeartbeatAction {
    Continue,
    Unavailable,
    Stop,
}

struct CommandTaskInputs {
    client: WorkerClient,
    command: CommandEnvelope,
    worker_id: WorkerId,
    services: Arc<WorkerServices>,
    handler: Arc<dyn CommandHandler>,
    state: Arc<SharedState>,
    shutdown: Cancellation,
    cancellation: Cancellation,
    lease_duration_ms: u64,
}

#[allow(clippy::too_many_lines)]
async fn run_command_task(inputs: CommandTaskInputs) {
    let CommandTaskInputs {
        client,
        command,
        worker_id,
        services,
        handler,
        state,
        shutdown,
        cancellation,
        lease_duration_ms,
    } = inputs;
    let command_id = command.command_id;
    let lease_id = command.lease_id;
    let lease_token = command.lease_token.clone();
    let started_at = timestamp_now();

    let (event_tx, event_rx) = mpsc::channel::<WorkerRunEvent>(256);
    let mut redaction = RedactionConfig::default();
    redaction = redaction.with_known_secret(command.lease_token.clone());
    redaction = redaction.with_known_secret(services.config.token().expose_secret().to_owned());
    let events = EventSink {
        sender: event_tx,
        sequence: Arc::new(Mutex::new(0)),
        redaction,
    };
    let mut batcher_handle = tokio::spawn(event_batcher_task(EventBatcherInputs {
        client: client.clone(),
        command_id,
        worker_id,
        lease_id,
        lease_token: lease_token.clone(),
        receiver: event_rx,
        cancellation: cancellation.clone(),
        state: Arc::clone(&state),
        shutdown: shutdown.clone(),
    }));
    let renewal = Arc::new(LeaseRenewalInputs {
        client: client.clone(),
        command_id,
        lease_id,
        request: LeaseExtendRequest {
            worker_id,
            lease_token,
            extend_ms: lease_duration_ms.clamp(50, 3_600_000),
        },
        lease_expires_at_ms: command.expires_at.unix_millis(),
        state: Arc::clone(&state),
        cancellation: cancellation.clone(),
        shutdown: shutdown.clone(),
    });
    let renewal_handle = tokio::spawn(lease_renewal_task(Arc::clone(&renewal)));

    let context = CommandContext {
        command: Arc::new(command.clone()),
        worker_id,
        lease_expires_at: command.expires_at,
        events: events.clone(),
        cancellation: cancellation.clone(),
        services: Arc::clone(&services),
        phase_budget_gate: Some(renewal),
    };
    drop(events);
    let handler_future = handler.handle(context);
    tokio::pin!(handler_future);
    let handler_result = tokio::select! {
        biased;
        result = &mut handler_future => Some(result),
        () = cancellation.cancelled() => {
            // Let a cooperative handler stop its model/verify work and return its typed
            // cancelled result with accumulated usage; bound the drain so a non-cooperative
            // handler cannot wedge the command task forever.
            let drain = match &command.payload {
                atrium_contracts::worker::CommandPayload::RunTask(task)
                    if task.verify_existing_sha.is_some() => PINNED_CANCEL_DRAIN_TIMEOUT,
                _ => HANDLER_CANCEL_DRAIN_TIMEOUT,
            };
            if let Ok(result) =
                tokio::time::timeout(drain, &mut handler_future).await
            {
                Some(result)
            } else {
                warn!(
                    command_id = %command_id,
                    "command handler did not stop after cancellation; abandoning task"
                );
                None
            }
        }
    };

    if let Some(result) = handler_result {
        let cancelled = cancellation.is_cancelled() || shutdown.is_cancelled();
        if !cancelled {
            let flush_ok = tokio::select! {
                biased;
                () = cancellation.cancelled() => false,
                () = shutdown.cancelled() => false,
                joined = &mut batcher_handle => joined.is_ok(),
            };
            if flush_ok && !cancellation.is_cancelled() && !shutdown.is_cancelled() {
                let finished_at = result_finished_at(started_at);
                let request =
                    build_result_request(&command, worker_id, started_at, finished_at, result);
                // `submit_result_with_retry` re-checks cancellation before every attempt and
                // downgrades a usage-bearing success/failure that races cancellation into a
                // cancelled result instead of ever delivering a stale success.
                submit_result_with_retry(
                    &client,
                    command_id,
                    request,
                    &cancellation,
                    &state,
                    &shutdown,
                )
                .await;
            } else if late_usage_cancel_reason(&cancellation, &shutdown).is_some()
                && result_has_ai_usage(&result)
            {
                submit_late_usage_result(
                    &client,
                    command_id,
                    &command,
                    worker_id,
                    started_at,
                    &cancellation,
                    &state,
                    &shutdown,
                    result,
                )
                .await;
            } else {
                debug!(
                    command_id = %command_id,
                    reason = ?effective_cancel_reason(&cancellation, &shutdown),
                    "command handler cancelled during flush; result not submitted"
                );
            }
        } else if late_usage_cancel_reason(&cancellation, &shutdown).is_some()
            && result_has_ai_usage(&result)
        {
            // Cancellation (lease loss, server request or graceful shutdown) must not discard
            // actual model consumption. Deliver one typed cancelled result carrying usage even if
            // the handler raced cancellation and produced a success/failure payload; the server
            // either records the terminal cancellation or settles late usage for an
            // already-cancelled/expired command.
            submit_late_usage_result(
                &client,
                command_id,
                &command,
                worker_id,
                started_at,
                &cancellation,
                &state,
                &shutdown,
                result,
            )
            .await;
        } else {
            debug!(
                command_id = %command_id,
                reason = ?effective_cancel_reason(&cancellation, &shutdown),
                "command handler cancelled; result not submitted"
            );
        }
    } else {
        debug!(
            command_id = %command_id,
            reason = ?effective_cancel_reason(&cancellation, &shutdown),
            "command handler cancelled"
        );
    }

    renewal_handle.abort();
    if !batcher_handle.is_finished() {
        batcher_handle.abort();
    }
    state.remove(command_id);
}

fn result_finished_at(started_at: Timestamp) -> Timestamp {
    let now = timestamp_now();
    if now.unix_millis() < started_at.unix_millis() {
        started_at
    } else {
        now
    }
}

fn result_has_ai_usage(result: &CommandExecutionResult) -> bool {
    if result.usage.is_some() {
        return true;
    }
    match result.result.as_ref() {
        Some(CommandResultPayload::RunTask(run)) => run.agent.is_some() || run.reviewer.is_some(),
        _ => false,
    }
}

fn request_has_ai_usage(request: &CommandResultRequest) -> bool {
    if request.usage.is_some() {
        return true;
    }
    match request.result.as_ref() {
        Some(CommandResultPayload::RunTask(run)) => run.agent.is_some() || run.reviewer.is_some(),
        _ => false,
    }
}

fn effective_cancel_reason(
    cancellation: &Cancellation,
    shutdown: &Cancellation,
) -> Option<CommandCancelReason> {
    cancellation.reason().or_else(|| shutdown.reason())
}

fn late_usage_cancel_reason(
    cancellation: &Cancellation,
    shutdown: &Cancellation,
) -> Option<CommandCancelReason> {
    effective_cancel_reason(cancellation, shutdown).filter(|reason| {
        matches!(
            reason,
            CommandCancelReason::LeaseLost
                | CommandCancelReason::ServerRequested
                | CommandCancelReason::Shutdown
        )
    })
}

fn cancelled_usage_error(reason: Option<CommandCancelReason>) -> CommandError {
    let (code, message) = match reason {
        Some(CommandCancelReason::LeaseLost) => (
            "lease_lost",
            "Command was cancelled because the lease was lost.",
        ),
        Some(CommandCancelReason::Shutdown) => {
            ("cancelled", "Command was cancelled by worker shutdown.")
        }
        _ => ("cancelled", "Command was cancelled by the server."),
    };
    CommandError::new(code, ProtocolFailureClass::Infrastructure, false, message)
}

fn cancelled_usage_error_with_details(
    reason: Option<CommandCancelReason>,
    previous: Option<CommandError>,
) -> CommandError {
    let mut error = cancelled_usage_error(reason);
    if let Some(previous) = previous {
        for (key, value) in previous.details {
            error.details.entry(key).or_insert(value);
        }
    }
    error
}

fn downgrade_to_cancelled_usage(
    mut result: CommandExecutionResult,
    reason: Option<CommandCancelReason>,
) -> CommandExecutionResult {
    if result.status != CommandResultStatus::Cancelled || result.error.is_none() {
        result.status = CommandResultStatus::Cancelled;
        result.error = Some(cancelled_usage_error_with_details(
            reason,
            result.error.take(),
        ));
    }
    result
}

fn downgrade_request_to_cancelled_usage(
    request: &mut CommandResultRequest,
    reason: Option<CommandCancelReason>,
) {
    if request.status != CommandResultStatus::Cancelled || request.error.is_none() {
        request.status = CommandResultStatus::Cancelled;
        request.error = Some(cancelled_usage_error_with_details(
            reason,
            request.error.take(),
        ));
    }
}

#[allow(clippy::too_many_arguments)]
async fn submit_late_usage_result(
    client: &WorkerClient,
    command_id: CommandId,
    command: &CommandEnvelope,
    worker_id: WorkerId,
    started_at: Timestamp,
    cancellation: &Cancellation,
    state: &Arc<SharedState>,
    shutdown: &Cancellation,
    result: CommandExecutionResult,
) {
    let reason = effective_cancel_reason(cancellation, shutdown);
    let result = downgrade_to_cancelled_usage(result, reason);
    let finished_at = result_finished_at(started_at);
    let request = build_result_request(command, worker_id, started_at, finished_at, result);
    info!(
        command_id = %command_id,
        reason = ?reason,
        "delivering late cancelled usage result"
    );
    submit_result_with_retry(client, command_id, request, cancellation, state, shutdown).await;
}

/// Maximum serialized result envelope accepted by the server queue (`MAX_RESULT_BYTES`).
const MAX_RESULT_ENVELOPE_BYTES: usize = 262_144;
/// Keep worker submissions below the server cap with headroom for server-side redaction growth.
const RESULT_ENVELOPE_TARGET_BYTES: usize = MAX_RESULT_ENVELOPE_BYTES - 8 * 1024;

fn bound_chars(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        value.to_owned()
    } else {
        value.chars().take(max_chars).collect()
    }
}

fn bound_text_in_place(value: &mut String, max_chars: usize) {
    if value.chars().count() > max_chars {
        *value = value.chars().take(max_chars).collect();
    }
}

fn bound_optional_text(value: &mut Option<String>, max_chars: usize) {
    if let Some(text) = value.as_mut() {
        bound_text_in_place(text, max_chars);
    }
}

fn sanitize_command_error(error: &mut CommandError) {
    error.code = bound_chars(error.code.trim(), 128);
    if error.code.is_empty() {
        "invalid_error".clone_into(&mut error.code);
    }
    error.message = bound_chars(error.message.trim(), 2_000);
    if error.message.is_empty() {
        "Error metadata was invalid.".clone_into(&mut error.message);
    }
}

/// Keeps only the known billed phase usage fields while preserving their exact reported values
/// (including explicit zero and completeness flags). Unknown keys inside `ai_usage` are
/// non-usage metadata and must never create extra spend rows or bloat the result payload.
fn sanitize_ai_usage_metadata(stats: &mut serde_json::Map<String, Value>) {
    let Some(raw) = stats.remove("ai_usage") else {
        return;
    };
    let Some(phases) = raw.as_object() else {
        return;
    };
    let mut sanitized = serde_json::Map::new();
    for phase in ["agent", "reviewer"] {
        let Some(Value::Object(usage)) = phases.get(phase) else {
            continue;
        };
        let mut kept = serde_json::Map::new();
        for key in [
            "input_tokens",
            "output_tokens",
            "cost_micros",
            "cost_known",
            "tokens_known",
        ] {
            if let Some(value) = usage.get(key) {
                kept.insert(key.to_owned(), value.clone());
            }
        }
        if !kept.is_empty() {
            sanitized.insert(phase.to_owned(), Value::Object(kept));
        }
    }
    if !sanitized.is_empty() {
        stats.insert("ai_usage".to_owned(), Value::Object(sanitized));
    }
}

fn sanitize_run_task_result(result: &mut RunTaskResult) {
    bound_optional_text(&mut result.base_branch, 255);
    bound_optional_text(&mut result.base_commit, 128);
    bound_optional_text(&mut result.head_commit, 128);
    bound_optional_text(&mut result.diff_stat, 4_000);
    bound_optional_text(&mut result.diff_summary, 8_000);
    bound_optional_text(&mut result.summary, 4_000);

    result.commits.truncate(1_000);
    result.commits.retain_mut(|commit| {
        commit.sha = bound_chars(commit.sha.trim(), 128);
        if commit.sha.is_empty() {
            return false;
        }
        bound_text_in_place(&mut commit.subject, 2_000);
        true
    });

    result.changed_files.truncate(1_000);
    for path in &mut result.changed_files {
        bound_text_in_place(path, 1_024);
    }

    let mut drop_verify = false;
    if let Some(verify) = result.verify.as_mut() {
        verify.command = bound_chars(verify.command.trim(), 4_000);
        drop_verify = verify.command.is_empty();
        if !drop_verify {
            bound_text_in_place(&mut verify.output, 16_384);
        }
    }
    if drop_verify {
        result.verify = None;
    }

    if let Some(agent) = result.agent.as_mut() {
        bound_optional_text(&mut agent.session_id, 512);
        bound_optional_text(&mut agent.model, 256);
        sanitize_ai_usage_metadata(&mut agent.stats);
    }

    if let Some(reviewer) = result.reviewer.as_mut() {
        bound_optional_text(&mut reviewer.feedback, 16_000);
        bound_optional_text(&mut reviewer.summary, 2_000);
        bound_optional_text(&mut reviewer.session_id, 512);
        bound_optional_text(&mut reviewer.model, 256);
        reviewer.findings.retain_mut(|finding| {
            finding.file = bound_chars(&finding.file, 1_024);
            if finding.line == Some(0) {
                finding.line = None;
            }
            finding.message = bound_chars(finding.message.trim(), 4_000);
            !finding.message.is_empty()
        });
        if reviewer.verdict.is_none() && reviewer.failure.is_none() {
            reviewer.failure = Some(CommandError::new(
                "reviewer_result_invalid",
                ProtocolFailureClass::Infrastructure,
                false,
                "Reviewer result metadata was invalid.",
            ));
        }
        if let Some(failure) = reviewer.failure.as_mut() {
            sanitize_command_error(failure);
        }
    }

    let mut drop_failure = false;
    if let Some(failure) = result.failure.as_mut() {
        failure.message = bound_chars(failure.message.trim(), 2_000);
        drop_failure = failure.message.is_empty();
    }
    if drop_failure {
        result.failure = None;
    }

    if result
        .audit_report
        .as_ref()
        .is_some_and(|report| !report.validation_issues().is_empty())
    {
        result.audit_report = None;
    }
    result
        .artifacts
        .retain(|artifact| artifact.validation_issues().is_empty());

    if result
        .validation_issues()
        .iter()
        .any(|issue| issue.path == "/branch_name")
    {
        result.branch_name = None;
    }
}

fn result_envelope_size(request: &CommandResultRequest) -> usize {
    let value = json!({
        "lease_id": request.lease_id,
        "worker_id": request.worker_id,
        "idempotency_key": request.idempotency_key,
        "status": request.status,
        "started_at_ms": request.started_at.unix_millis(),
        "finished_at_ms": request.finished_at.unix_millis(),
        "result": request.result,
        "error": request.error,
        "usage": request.usage,
        "artifacts": request.artifacts,
    });
    serde_json::to_vec(&value).map_or(usize::MAX, |bytes| bytes.len())
}

fn trim_run_task_lists_to_fit(request: &mut CommandResultRequest) {
    loop {
        if result_envelope_size(request) <= RESULT_ENVELOPE_TARGET_BYTES {
            return;
        }
        let Some(CommandResultPayload::RunTask(result)) = request.result.as_mut() else {
            return;
        };
        let changed_len = result.changed_files.len();
        let commits_len = result.commits.len();
        if changed_len == 0 && commits_len == 0 {
            return;
        }
        let changed_bytes =
            serde_json::to_vec(&result.changed_files).map_or(usize::MAX, |bytes| bytes.len());
        let commits_bytes =
            serde_json::to_vec(&result.commits).map_or(usize::MAX, |bytes| bytes.len());
        if changed_len > 200 {
            result.changed_files.truncate(200);
        } else if commits_len > 50 {
            result.commits.truncate(50);
        } else if changed_bytes >= commits_bytes && changed_len > 0 {
            result.changed_files.truncate(changed_len / 2);
        } else if commits_len > 0 {
            result.commits.truncate(commits_len / 2);
        } else {
            result.changed_files.clear();
        }
    }
}

fn retain_session_evidence(details: &mut serde_json::Map<String, Value>) {
    // The server checks all copies of the diagnostics before releasing a
    // reservation without an entry. Preserve contradictory evidence as well
    // as a negative preflight result when shortening a large Git report.
    details.retain(|key, _| {
        matches!(
            key.as_str(),
            "model_session_started"
                | "session_id"
                | "reviewer_session_id"
                | "reviewer_attempts"
                | "reviewer_session_ids"
                | "usage"
                | "ai_usage"
        )
    });
}

fn fit_result_request(mut request: CommandResultRequest) -> CommandResultRequest {
    if result_envelope_size(&request) <= RESULT_ENVELOPE_TARGET_BYTES {
        return request;
    }
    if let Some(CommandResultPayload::RunTask(result)) = request.result.as_mut() {
        // Non-usage runtime metadata is not needed for settlement/evidence; drop oversized
        // extras first while preserving the exact billed agent/reviewer usage metadata.
        if let Some(agent) = result.agent.as_mut() {
            agent.stats.retain(|key, _| key == "ai_usage");
        }
        if let Some(reviewer) = result.reviewer.as_mut() {
            bound_optional_text(&mut reviewer.feedback, 4_000);
            bound_optional_text(&mut reviewer.summary, 1_000);
            reviewer.findings.truncate(50);
            for finding in &mut reviewer.findings {
                finding.file = bound_chars(&finding.file, 512);
                finding.message = bound_chars(&finding.message, 1_000);
            }
            if let Some(failure) = reviewer.failure.as_mut() {
                retain_session_evidence(&mut failure.details);
            }
        }
        if let Some(failure) = result.failure.as_mut() {
            retain_session_evidence(&mut failure.diagnostics);
            failure.message = bound_chars(&failure.message, 1_000);
        }
        if let Some(verify) = result.verify.as_mut() {
            verify.output = bound_chars(&verify.output, 4_000);
        }
        result.diff_summary = result
            .diff_summary
            .as_deref()
            .map(|text| bound_chars(text, 4_000));
        result.diff_stat = result
            .diff_stat
            .as_deref()
            .map(|text| bound_chars(text, 2_000));
        result.summary = result
            .summary
            .as_deref()
            .map(|text| bound_chars(text, 2_000));
    }
    if result_envelope_size(&request) <= RESULT_ENVELOPE_TARGET_BYTES {
        return request;
    }
    trim_run_task_lists_to_fit(&mut request);
    if result_envelope_size(&request) <= RESULT_ENVELOPE_TARGET_BYTES {
        return request;
    }
    if let Some(CommandResultPayload::RunTask(result)) = request.result.as_mut() {
        result.audit_report = None;
        result.artifacts.clear();
        result.diff_summary = None;
        result.diff_stat = None;
        result.summary = None;
        if let Some(verify) = result.verify.as_mut() {
            verify.output.clear();
            verify.output_truncated = true;
        }
        if let Some(reviewer) = result.reviewer.as_mut() {
            reviewer.feedback = None;
            reviewer.summary = None;
            reviewer.findings.clear();
        }
    }
    trim_run_task_lists_to_fit(&mut request);
    request
}

fn usage_only_run_task_result(result: &RunTaskResult) -> Option<RunTaskResult> {
    // Preserve billed phase usage metadata inside the sanitized agent record even if the rest of
    // the handler result was unrepairable, so settlement keeps exact subtotals and flags.
    let agent = result.agent.as_ref().map(|agent| {
        let mut sanitized = agent.clone();
        bound_optional_text(&mut sanitized.session_id, 512);
        bound_optional_text(&mut sanitized.model, 256);
        sanitize_ai_usage_metadata(&mut sanitized.stats);
        sanitized
    })?;
    Some(RunTaskResult {
        branch_name: None,
        base_branch: None,
        base_commit: None,
        head_commit: None,
        commits: Vec::new(),
        changed_files: Vec::new(),
        diff_stat: None,
        diff_summary: None,
        verify: None,
        agent: Some(agent),
        reviewer: None,
        failure: None,
        dirty_tree: result.dirty_tree,
        summary: Some("Handler result metadata was sanitized.".to_owned()),
        audit_report: None,
        orchestrator_plan: None,
        artifacts: Vec::new(),
    })
}

fn build_result_request(
    command: &CommandEnvelope,
    worker_id: WorkerId,
    started_at: Timestamp,
    finished_at: Timestamp,
    result: CommandExecutionResult,
) -> CommandResultRequest {
    let mut request = CommandResultRequest {
        worker_id,
        lease_id: command.lease_id,
        lease_token: command.lease_token.clone(),
        idempotency_key: command.idempotency_key.clone(),
        status: result.status,
        started_at,
        finished_at,
        result: result.result,
        usage: result.usage,
        artifacts: result.artifacts,
        error: result.error,
    };
    if let Some(CommandResultPayload::RunTask(run_task)) = request.result.as_mut() {
        sanitize_run_task_result(run_task);
    }
    if let Some(error) = request.error.as_mut() {
        sanitize_command_error(error);
    }
    request = fit_result_request(request);
    if request.validate().is_err() {
        let usage = request.usage;
        let preserved_result = match request.result.as_ref() {
            Some(CommandResultPayload::RunTask(run_task)) => {
                usage_only_run_task_result(run_task).map(CommandResultPayload::RunTask)
            }
            _ => None,
        };
        request.status = CommandResultStatus::Failed;
        request.result = preserved_result;
        request.usage = usage;
        request.artifacts = Vec::new();
        request.error = Some(CommandError::new(
            "invalid_handler_result",
            ProtocolFailureClass::Infrastructure,
            false,
            "Command handler returned an invalid result payload.",
        ));
    }
    request
}

// Only a graceful process exit may interrupt the wait for a completion that
// cannot fit in the drain window. The next iteration sends the first cancelled
// usage report. Rate limits and retries of that report always keep their delay.
async fn wait_for_usage_retry(
    delay: Duration,
    state: &SharedState,
    shutdown: &Cancellation,
    can_downgrade: bool,
) -> bool {
    let retry_at = tokio::time::Instant::now() + delay;
    tokio::select! {
        () = tokio::time::sleep_until(retry_at) => {}
        () = shutdown.cancelled() => {
            if state.fatal().is_some() || shutdown.reason() != Some(CommandCancelReason::Shutdown) {
                return false;
            }
            if !can_downgrade || retry_at.saturating_duration_since(tokio::time::Instant::now()) < COMMAND_DRAIN_TIMEOUT {
                tokio::time::sleep_until(retry_at).await;
            }
        }
    }
    state.fatal().is_none()
}

async fn submit_result_with_retry(
    client: &WorkerClient,
    command_id: CommandId,
    mut request: CommandResultRequest,
    cancellation: &Cancellation,
    state: &Arc<SharedState>,
    shutdown: &Cancellation,
) {
    let deadline = tokio::time::Instant::now() + DELIVERY_WINDOW;
    let mut retries = 0usize;
    let mut backoff = INITIAL_BACKOFF;
    loop {
        if state.fatal().is_some() || tokio::time::Instant::now() >= deadline {
            return;
        }
        let cancel_reason = effective_cancel_reason(cancellation, shutdown);
        if let Some(reason) = cancel_reason {
            // Never deliver a stale success/failure once cancellation was observed. Only actual
            // reported AI usage survives cancellation (lease loss, server request or graceful
            // shutdown); revocation/protocol errors cannot deliver a token anyway.
            if late_usage_cancel_reason(cancellation, shutdown).is_none()
                || !request_has_ai_usage(&request)
            {
                return;
            }
            if request.status != CommandResultStatus::Cancelled {
                downgrade_request_to_cancelled_usage(&mut request, Some(reason));
            }
        }
        match client.submit_result(command_id, &request).await {
            Ok(response) => {
                info!(
                    command_id = %command_id,
                    status = ?response.status,
                    "worker submitted command result"
                );
                return;
            }
            Err(error) if error.is_lease_lost() => {
                warn!(command_id = %command_id, "result rejected: lease lost; abandoning command");
                cancellation.cancel(CommandCancelReason::LeaseLost);
                return;
            }
            Err(error) if error.is_auth_failure() => {
                warn!(
                    command_id = %command_id,
                    error = %safe_error(&error),
                    "result rejected by server auth"
                );
                state.set_fatal(FatalKind::Auth);
                shutdown.cancel(CommandCancelReason::Revocation);
                cancellation.cancel(CommandCancelReason::Revocation);
                return;
            }
            Err(error) if error.is_protocol_unsupported() => {
                warn!(
                    command_id = %command_id,
                    error = %safe_error(&error),
                    "result rejected by server protocol"
                );
                state.set_fatal(FatalKind::ProtocolUnsupported);
                shutdown.cancel(CommandCancelReason::ProtocolUnsupported);
                cancellation.cancel(CommandCancelReason::ProtocolUnsupported);
                return;
            }
            Err(error) if error.is_retryable() => {
                if tokio::time::Instant::now() >= deadline {
                    warn!(command_id = %command_id, "result delivery timed out; ending lease renewal");
                    return;
                }
                retries += 1;
                let delay = error
                    .retry_after_ms()
                    .map_or(backoff, Duration::from_millis)
                    .max(INITIAL_BACKOFF);
                if delay >= deadline.saturating_duration_since(tokio::time::Instant::now()) {
                    warn!(command_id = %command_id, "result retry would exceed the delivery window");
                    return;
                }
                warn!(
                    command_id = %command_id,
                    error = %safe_error(&error),
                    retry = retries,
                    retry_ms = millis_u64(delay),
                    "result submission failed; retrying idempotently"
                );
                if request_has_ai_usage(&request) {
                    let can_downgrade = request.status != CommandResultStatus::Cancelled
                        && !matches!(error, ClientError::RateLimited { .. });
                    if !wait_for_usage_retry(delay, state, shutdown, can_downgrade).await {
                        return;
                    }
                } else {
                    let _ = sleep_or_cancel(delay, cancellation).await;
                }
                backoff = delay.saturating_mul(2).min(MAX_BACKOFF);
            }
            Err(error) => {
                warn!(
                    command_id = %command_id,
                    error = %safe_error(&error),
                    "result submission failed permanently"
                );
                return;
            }
        }
    }
}

struct LeaseRenewalInputs {
    client: WorkerClient,
    command_id: CommandId,
    lease_id: LeaseId,
    request: LeaseExtendRequest,
    lease_expires_at_ms: i64,
    state: Arc<SharedState>,
    cancellation: Cancellation,
    shutdown: Cancellation,
}

impl LeaseRenewalInputs {
    fn phase_window(&self) -> Duration {
        let Some(expiry) = self.state.active.lock().ok().and_then(|active| {
            active
                .get(&self.command_id)
                .filter(|command| command.lease_id == self.lease_id)
                .map(|command| command.lease_expires_at)
        }) else {
            return Duration::ZERO;
        };
        let remaining = expiry
            .unix_millis()
            .saturating_sub(timestamp_now().unix_millis());
        Duration::from_millis(u64::try_from(remaining).unwrap_or_default())
    }

    async fn check_phase(
        &self,
        phase: &str,
        deadline: tokio::time::Instant,
    ) -> Result<(), PhaseAuthorizationError> {
        use PhaseAuthorizationError::{BudgetExhausted, Cancelled, Rejected, Unavailable};
        use tokio::time::Instant;

        let mut retries = 3;
        while Instant::now() < deadline && !self.phase_window().is_zero() {
            match self
                .client
                .renew_lease_for_phase(self.lease_id, &self.request, Some(phase))
                .await
            {
                Ok(reply) => {
                    if reply.lease_id != self.lease_id
                        || reply.expires_at <= timestamp_now()
                        || Instant::now() >= deadline
                        || self.phase_window().is_zero()
                    {
                        return Err(Unavailable);
                    }
                    return Ok(());
                }
                Err(error) if self.cancel_on_rejection(&error) => return Err(Cancelled),
                // Only a confirmed, rolled-back lock conflict reaches Api 409.
                // Replay the preflight, never a paid model call or an uncertain write.
                Err(ClientError::Api {
                    status: 409,
                    retry_after_ms: Some(ms),
                    ..
                }) if retries > 0 => {
                    let delay = Duration::from_millis(ms);
                    if delay >= deadline.saturating_duration_since(Instant::now()) {
                        return Err(Unavailable);
                    }
                    retries -= 1;
                    tokio::time::sleep(delay).await;
                }
                // Lease loss can also mean an expired reservation. Only an
                // explicit budget decision establishes exhaustion.
                Err(
                    ClientError::Conflict { code, .. }
                    | ClientError::Api {
                        status: 400..=499,
                        code,
                        ..
                    },
                ) if code == "budget_exhausted" => return Err(BudgetExhausted),
                Err(error) if error.is_retryable() || matches!(error, ClientError::Decode) => {
                    return Err(Unavailable);
                }
                Err(_) => return Err(Rejected),
            }
        }
        Err(Unavailable)
    }

    // Phase checks and periodic heartbeats have identical ownership and auth rules.
    fn cancel_on_rejection(&self, error: &ClientError) -> bool {
        let (reason, fatal) = match error {
            ClientError::LeaseLost { .. } => (CommandCancelReason::LeaseLost, None),
            ClientError::Auth { .. } => (CommandCancelReason::Revocation, Some(FatalKind::Auth)),
            ClientError::ProtocolUnsupported { .. } => (
                CommandCancelReason::ProtocolUnsupported,
                Some(FatalKind::ProtocolUnsupported),
            ),
            _ => return false,
        };
        warn!(command_id = %self.command_id, ?reason, "lease renewal rejected; cancelling command");
        self.cancellation.cancel(reason);
        if let Some(kind) = fatal {
            self.state.set_fatal(kind);
            self.shutdown.cancel(reason);
        }
        true
    }
}

async fn lease_renewal_task(inputs: Arc<LeaseRenewalInputs>) {
    let command_id = inputs.command_id;
    let cancellation = &inputs.cancellation;
    let mut lease_expires_at_ms = inputs.lease_expires_at_ms;
    let interval = Duration::from_millis((inputs.request.extend_ms / 2).max(25));
    let mut renew_at = tokio::time::Instant::now() + interval;
    loop {
        tokio::select! {
            biased;
            () = cancellation.cancelled() => return,
            () = tokio::time::sleep_until(renew_at) => {}
        }
        if cancellation.is_cancelled() {
            return;
        }
        match inputs
            .client
            .renew_lease(inputs.lease_id, &inputs.request)
            .await
        {
            Ok(response) => {
                lease_expires_at_ms = response.expires_at.unix_millis();
                inputs
                    .state
                    .update_lease_expiry(command_id, response.expires_at);
                debug!(command_id = %command_id, "lease renewed");
                renew_at = tokio::time::Instant::now() + interval;
            }
            Err(error) if inputs.cancel_on_rejection(&error) => return,
            Err(error) => {
                warn!(command_id = %command_id, error = %safe_error(&error), "lease renewal failed; will retry before expiry");
                let now_ms = timestamp_now().unix_millis();
                if now_ms >= lease_expires_at_ms {
                    cancellation.cancel(CommandCancelReason::LeaseLost);
                    return;
                }
                let remaining_ms = u64::try_from(lease_expires_at_ms - now_ms).unwrap_or(1);
                let delay = error
                    .retry_after_ms()
                    .map_or(Duration::from_millis(200), Duration::from_millis)
                    .min(Duration::from_millis(remaining_ms.max(1)));
                renew_at = tokio::time::Instant::now() + delay;
            }
        }
    }
}

struct EventBatcherInputs {
    client: WorkerClient,
    command_id: CommandId,
    worker_id: WorkerId,
    lease_id: LeaseId,
    lease_token: String,
    receiver: mpsc::Receiver<WorkerRunEvent>,
    cancellation: Cancellation,
    state: Arc<SharedState>,
    shutdown: Cancellation,
}

async fn event_batcher_task(inputs: EventBatcherInputs) {
    let EventBatcherInputs {
        client,
        command_id,
        worker_id,
        lease_id,
        lease_token,
        mut receiver,
        cancellation,
        state,
        shutdown,
    } = inputs;
    let mut batch: Vec<WorkerRunEvent> = Vec::with_capacity(EVENT_BATCH_SIZE);
    let mut flush_at = tokio::time::Instant::now() + EVENT_FLUSH_INTERVAL;
    loop {
        tokio::select! {
            biased;
            () = cancellation.cancelled() => return,
            maybe_event = receiver.recv() => {
                if let Some(event) = maybe_event {
                    batch.push(event);
                    if batch.len() >= EVENT_BATCH_SIZE {
                        if !flush_event_batch(
                            &client,
                            command_id,
                            worker_id,
                            lease_id,
                            &lease_token,
                            &mut batch,
                            &cancellation,
                            &state,
                            &shutdown,
                        ).await {
                            return;
                        }
                        flush_at = tokio::time::Instant::now() + EVENT_FLUSH_INTERVAL;
                    }
                } else {
                    if !batch.is_empty() {
                        let _ = flush_event_batch(
                            &client,
                            command_id,
                            worker_id,
                            lease_id,
                            &lease_token,
                            &mut batch,
                            &cancellation,
                            &state,
                            &shutdown,
                        ).await;
                    }
                    return;
                }
            },
            () = tokio::time::sleep_until(flush_at) => {
                if !batch.is_empty()
                    && !flush_event_batch(
                        &client,
                        command_id,
                        worker_id,
                        lease_id,
                        &lease_token,
                        &mut batch,
                        &cancellation,
                        &state,
                        &shutdown,
                    ).await
                {
                    return;
                }
                flush_at = tokio::time::Instant::now() + EVENT_FLUSH_INTERVAL;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn flush_event_batch(
    client: &WorkerClient,
    command_id: CommandId,
    worker_id: WorkerId,
    lease_id: LeaseId,
    lease_token: &str,
    batch: &mut Vec<WorkerRunEvent>,
    cancellation: &Cancellation,
    state: &Arc<SharedState>,
    shutdown: &Cancellation,
) -> bool {
    if batch.is_empty() {
        return true;
    }
    let events = std::mem::take(batch);
    let deadline = tokio::time::Instant::now() + DELIVERY_WINDOW;
    let request = WorkerEventBatchRequest {
        worker_id,
        lease_id,
        lease_token: lease_token.to_owned(),
        events,
    };
    let mut retries = 0usize;
    let mut backoff = INITIAL_BACKOFF;
    loop {
        if cancellation.is_cancelled() {
            return false;
        }
        match client.append_events(command_id, &request).await {
            Ok(ack) => {
                debug!(
                    command_id = %command_id,
                    accepted_up_to = ack.accepted_up_to,
                    "worker event batch acknowledged"
                );
                return true;
            }
            Err(error) if error.is_lease_lost() => {
                warn!(command_id = %command_id, "event batch rejected: lease lost");
                cancellation.cancel(CommandCancelReason::LeaseLost);
                return false;
            }
            Err(error) if error.is_auth_failure() => {
                warn!(command_id = %command_id, error = %safe_error(&error), "event batch rejected by server auth");
                state.set_fatal(FatalKind::Auth);
                shutdown.cancel(CommandCancelReason::Revocation);
                cancellation.cancel(CommandCancelReason::Revocation);
                return false;
            }
            Err(error) if error.is_protocol_unsupported() => {
                warn!(command_id = %command_id, error = %safe_error(&error), "event batch rejected by protocol");
                state.set_fatal(FatalKind::ProtocolUnsupported);
                shutdown.cancel(CommandCancelReason::ProtocolUnsupported);
                cancellation.cancel(CommandCancelReason::ProtocolUnsupported);
                return false;
            }
            Err(error) if error.is_retryable() => {
                if tokio::time::Instant::now() >= deadline {
                    warn!(command_id = %command_id, "event delivery timed out; ending lease renewal");
                    cancellation.cancel(CommandCancelReason::LeaseLost);
                    return false;
                }
                retries += 1;
                let delay = error
                    .retry_after_ms()
                    .map_or(backoff, Duration::from_millis)
                    .clamp(INITIAL_BACKOFF, MAX_BACKOFF);
                warn!(
                    command_id = %command_id,
                    error = %safe_error(&error),
                    retry = retries,
                    "event batch upload failed; retrying idempotently"
                );
                if !sleep_or_cancel(delay, cancellation).await {
                    return false;
                }
                backoff = delay.saturating_mul(2).min(MAX_BACKOFF);
            }
            Err(error) => {
                warn!(command_id = %command_id, error = %safe_error(&error), "event batch upload failed permanently; dropping batch");
                // Never send a later batch across a permanent sequence gap. The handler
                // may still submit its independent result (e.g. validation failure).
                return false;
            }
        }
    }
}

async fn sleep_or_cancel(duration: Duration, cancellation: &Cancellation) -> bool {
    tokio::select! {
        biased;
        () = cancellation.cancelled() => false,
        () = tokio::time::sleep(duration) => true,
    }
}

fn sanitize_event_payload(redaction: &RedactionConfig, payload: &Value) -> Value {
    const MAX_EVENT_PAYLOAD_BYTES: usize = 60 * 1024;
    let redacted = redaction.redact_json_value(payload);
    let object_value = if redacted.is_object() {
        redacted
    } else {
        json!({ "value": redacted })
    };
    let serialized = serde_json::to_vec(&object_value).unwrap_or_default();
    if serialized.len() <= MAX_EVENT_PAYLOAD_BYTES {
        return object_value;
    }
    let original_bytes = u64::try_from(serialized.len()).unwrap_or(u64::MAX);
    json!({
        "truncated": true,
        "original_bytes": original_bytes,
        "type": "payload_truncated",
    })
}

fn detect_capabilities(config: &WorkerConfig) -> WorkerCapabilities {
    let git_version = config.detected_git_version();
    let mut toolchains = Vec::new();
    if let Some(version) = &git_version {
        toolchains.push(ToolchainInfo {
            name: "git".to_owned(),
            version: version.clone(),
            path_class: ToolchainPathClass::System,
        });
    }
    let opencode_version = match config.runtime() {
        WorkerRuntimeKind::Opencode => config.detected_opencode_version(),
        // The deterministic fake runtime never probes or claims a real OpenCode version.
        WorkerRuntimeKind::Fake => "fake".to_owned(),
    };
    if opencode_version != "unknown" {
        toolchains.push(ToolchainInfo {
            name: "opencode".to_owned(),
            version: opencode_version.clone(),
            path_class: ToolchainPathClass::System,
        });
    }
    let hardware = config.hardware_profile();
    WorkerCapabilities {
        disk: None,
        opencode_live: None,
        hardware: Some(atrium_contracts::worker::WorkerHardwareProfile {
            logical_cores: hardware.logical_cores,
            physical_cores: hardware.physical_cores,
            total_ram_bytes: hardware.total_ram_bytes,
        }),
        command_kinds: CommandKind::P2_KINDS.to_vec(),
        sandboxes: vec![SandboxMode::Process],
        toolchains,
        renderers: Vec::new(),
        opencode: OpencodeCapability {
            version: opencode_version,
            models: if config.runtime() == WorkerRuntimeKind::Opencode {
                config.opencode_models().map(<[String]>::to_vec)
            } else {
                None
            },
        },
        git: git_version.map(|version| GitCapability {
            version: Some(version),
        }),
        shell: Some(if cfg!(windows) { "cmd" } else { "sh" }.to_owned()),
        labels: {
            let mut labels = config.capability_tags().to_vec();
            // Managed login picks a provider profile before starting OpenCode. A
            // catalogue alone does not select a model. Advertise the constraint,
            // never the user's profile, credentials or configured default.
            if config.openai_oauth
                && config.opencode_default_model().is_none()
                && !labels
                    .iter()
                    .any(|label| label == "explicit-model-required-v1")
            {
                labels.push("explicit-model-required-v1".to_owned());
            }
            for label in [
                "verify-existing-v1",
                "design-model-v1",
                "review-diagnosis-v1",
            ] {
                if !labels.iter().any(|entry| entry == label) {
                    labels.push(label.to_owned());
                }
            }
            labels
        },
    }
}

fn capabilities_digest(capabilities: &WorkerCapabilities) -> String {
    use sha2::Digest as _;
    let bytes = serde_json::to_vec(capabilities).unwrap_or_default();
    let digest = sha2::Sha256::digest(&bytes);
    let mut output = String::with_capacity(7 + 64);
    output.push_str("sha256:");
    for byte in digest {
        let _ = write!(output, "{byte:02x}");
    }
    output
}

fn safe_error(error: &impl fmt::Display) -> String {
    RedactionConfig::default()
        .with_max_chars(512)
        .redact_text(&error.to_string())
}

fn spawn_signal_listener(shutdown: Cancellation) -> JoinHandle<()> {
    tokio::spawn(async move {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal};
            if let Ok(mut terminate) = signal(SignalKind::terminate()) {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = terminate.recv() => {}
                }
                info!("worker received shutdown signal");
                shutdown.cancel(CommandCancelReason::Shutdown);
                return;
            }
        }
        let _ = tokio::signal::ctrl_c().await;
        info!("worker received shutdown signal");
        shutdown.cancel(CommandCancelReason::Shutdown);
    })
}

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
use atrium_contracts::validation::{JsonSize, Validate};
use atrium_contracts::worker::{
    ActiveLease, ClaimRequest, CommandEnvelope, CommandError, CommandKind, CommandResultPayload,
    CommandResultRequest, CommandResultStatus, DiskPressure, GitCapability, HeartbeatRequest,
    LeaseExtendRequest, LeaseExtendResponse, OpencodeCapability, RegisterRequest, RegisterResponse,
    RunTaskResult, SandboxMode, ToolchainInfo, ToolchainPathClass, WORKER_PROTOCOL_VERSION,
    WorkerCapabilities, WorkerDesiredState, WorkerDisk, WorkerEventBatchRequest, WorkerLoad,
    WorkerRunEvent, WorkerRunEventType, WorkerRuntimeStatus,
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
mod findings;
#[cfg(test)]
#[allow(dead_code)] // Shared fixture for the P2-02 transport tests.
mod lease_tests;
mod live;
mod result_metadata;

use result_metadata::{retain_failure_evidence, sanitize_ai_usage_metadata};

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
// A 429 still applies to the final usage report. Allow a pinned handler to
// drain, a rate limit to elapse and one HTTP request to finish within the
// service's 60 s stop window. Other shutdown work shares this time.
const SHUTDOWN_DRAIN_TIMEOUT: Duration = Duration::from_secs(45);
const SHORT_DRAIN_TIMEOUT: Duration = Duration::from_secs(5);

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
            let deadline = self
                .live_deadline()
                .ok_or(PhaseAuthorizationError::Cancelled)?
                .min(tokio::time::Instant::now() + DEFAULT_REQUEST_TIMEOUT);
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
    /// Effective initial expiry. Subsequent lease loss is signaled through `cancellation`.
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
    lease_deadline: tokio::time::Instant,
    started_at: Timestamp,
    progress: f64,
    cancellation: Cancellation,
}

#[derive(Default)]
struct SharedState {
    active: StdMutex<HashMap<CommandId, ActiveCommand>>,
    server_clock: StdMutex<Option<LeaseClock>>,
    fatal: StdMutex<Option<FatalKind>>,
    claiming_allowed: AtomicBool,
    // Cover the gap between a side lane starting a claim and its lease
    // becoming visible. Git and workspace cleanup have no command slot.
    background_work: tokio::sync::RwLock<()>,
}

impl SharedState {
    fn observe_server_time(&self, sent: tokio::time::Instant, server: Timestamp) {
        let received = tokio::time::Instant::now();
        let local = timestamp_now();
        let age = local.unix_millis() - server.unix_millis();
        // Synchronized clocks place the server timestamp inside the HTTP
        // exchange. With skew, use the earliest possible sampling instant.
        let synchronized =
            u64::try_from(age).is_ok_and(|ms| ms <= millis_u64(received - sent).saturating_add(1));
        if let Ok(mut clock) = self.server_clock.lock() {
            *clock = Some(if synchronized {
                LeaseClock {
                    anchor: received,
                    server_time: local,
                }
            } else {
                LeaseClock {
                    anchor: sent,
                    server_time: server,
                }
            });
        }
    }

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

    // Test the clock under the same lock as renewal. If this observes expiry,
    // acknowledge can no longer extend that lease, even before cancellation wakes
    // the other tasks. An old request must never cancel a replacement lease.
    fn live_deadline(
        &self,
        command_id: CommandId,
        lease_id: LeaseId,
        cancellation: &Cancellation,
    ) -> Option<tokio::time::Instant> {
        let deadline = self.active.lock().ok().and_then(|active| {
            let command = active.get(&command_id)?;
            (command.lease_id == lease_id
                && Arc::ptr_eq(&command.cancellation.reason, &cancellation.reason)
                && tokio::time::Instant::now() < command.lease_deadline)
                .then_some(command.lease_deadline)
        });
        if deadline.is_none() {
            cancellation.cancel(CommandCancelReason::LeaseLost);
        }
        deadline.filter(|_| !cancellation.is_cancelled())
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
        let registration = self
            .register_with_backoff(&worker_key, &shutdown, &state)
            .await?;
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
        let drain_deadline = tokio::time::Instant::now()
            + if state.fatal().is_none() {
                SHUTDOWN_DRAIN_TIMEOUT
            } else {
                SHORT_DRAIN_TIMEOUT
            };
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
        state: &SharedState,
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
            let sent = tokio::time::Instant::now();
            match self.client.register(&request).await {
                Ok(response) => {
                    if response.protocol_version != WORKER_PROTOCOL_VERSION {
                        return Err(RuntimeError::ProtocolUnsupported(
                            "server accepted an unexpected protocol version".to_owned(),
                        ));
                    }
                    state.observe_server_time(sent, response.server_time);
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
        let requested_at = tokio::time::Instant::now();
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
                // Older servers can send a much longer stored expiry. The server
                // sweeps at the earlier of that expiry and claim time + one TTL.
                let lease_duration_ms = u64::try_from(
                    command.expires_at.unix_millis() - command.issued_at.unix_millis(),
                )
                .unwrap_or_default()
                .min(lease_ttl_ms)
                .clamp(1, 3_600_000);
                let expiry_ms = command.issued_at.unix_millis()
                    + i64::try_from(lease_duration_ms).unwrap_or_default();
                let Ok(lease_expires_at) = Timestamp::from_unix_millis(expiry_ms) else {
                    return ClaimLoopAction::RetryAfter(self.config.poll_interval());
                };
                let clock = state
                    .server_clock
                    .lock()
                    .ok()
                    .and_then(|sample| *sample)
                    .filter(|sample| {
                        sample.at(command.issued_at)
                            <= tokio::time::Instant::now() + Duration::from_millis(1)
                    })
                    .unwrap_or(LeaseClock {
                        anchor: requested_at,
                        server_time: command.issued_at,
                    });
                let lease_deadline = clock.deadline(lease_expires_at, lease_duration_ms);
                if lease_deadline <= tokio::time::Instant::now() {
                    warn!(command_id = %command.command_id, "claim already expired; refusing to execute");
                    return ClaimLoopAction::RetryAfter(self.config.poll_interval());
                }
                let cancellation = Cancellation::new();
                let started_at = timestamp_now();
                let lease_entry = ActiveCommand {
                    lease_id: command.lease_id,
                    lease_deadline,
                    started_at,
                    progress: 0.0,
                    cancellation: cancellation.clone(),
                };
                // The spawned future can be aborted before its first poll.
                let slot = CommandSlot {
                    state: Arc::clone(state),
                    command_id: command.command_id,
                    cancellation,
                    completed: false,
                };
                let previous = {
                    let Ok(mut active) = state.active.lock() else {
                        return ClaimLoopAction::RetryAfter(self.config.poll_interval());
                    };
                    if active
                        .get(&command.command_id)
                        .is_some_and(|entry| entry.lease_id == command.lease_id)
                    {
                        return ClaimLoopAction::RetryAfter(self.config.poll_interval());
                    }
                    active.insert(command.command_id, lease_entry)
                };
                if let Some(previous) = previous {
                    previous.cancellation.cancel(CommandCancelReason::LeaseLost);
                }
                info!(
                    worker_id = %worker_id,
                    command_id = %command.command_id,
                    kind = command.kind.as_str(),
                    attempt = command.attempt,
                    "worker claimed command"
                );
                active_tasks.spawn(run_command_task(CommandTaskInputs {
                    client: self.client.clone(),
                    command,
                    worker_id,
                    services: Arc::clone(&self.services),
                    handler: Arc::clone(&self.handler),
                    slot,
                    shutdown: shutdown.clone(),
                    lease_duration_ms,
                    lease_expires_at,
                    clock,
                }));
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
        let sent = tokio::time::Instant::now();
        match self.client.heartbeat(&request).await {
            Ok(response) => {
                state.observe_server_time(sent, response.server_time);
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

struct CommandSlot {
    state: Arc<SharedState>,
    command_id: CommandId,
    cancellation: Cancellation,
    completed: bool,
}

impl Drop for CommandSlot {
    fn drop(&mut self) {
        // A later claim may already own this command ID. Only release our slot.
        if let Ok(mut active) = self.state.active.lock()
            && let std::collections::hash_map::Entry::Occupied(entry) =
                active.entry(self.command_id)
            && Arc::ptr_eq(&entry.get().cancellation.reason, &self.cancellation.reason)
        {
            entry.remove();
        }
        if !self.completed {
            self.cancellation.cancel(CommandCancelReason::LeaseLost);
        }
    }
}

// Dropping a bare JoinHandle detaches the task, even during unwinding.
struct CommandChild(JoinHandle<()>);

impl Drop for CommandChild {
    fn drop(&mut self) {
        self.0.abort();
    }
}

struct CommandTaskInputs {
    client: WorkerClient,
    command: CommandEnvelope,
    worker_id: WorkerId,
    services: Arc<WorkerServices>,
    handler: Arc<dyn CommandHandler>,
    slot: CommandSlot,
    shutdown: Cancellation,
    lease_duration_ms: u64,
    lease_expires_at: Timestamp,
    clock: LeaseClock,
}

#[allow(clippy::too_many_lines)]
async fn run_command_task(inputs: CommandTaskInputs) {
    let CommandTaskInputs {
        client,
        command,
        worker_id,
        services,
        handler,
        mut slot,
        shutdown,
        lease_duration_ms,
        lease_expires_at,
        clock,
    } = inputs;
    let state = Arc::clone(&slot.state);
    let cancellation = slot.cancellation.clone();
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
    let mut batcher = CommandChild(tokio::spawn(event_batcher_task(EventBatcherInputs {
        client: client.clone(),
        command_id,
        worker_id,
        lease_id,
        lease_token: lease_token.clone(),
        receiver: event_rx,
        cancellation: cancellation.clone(),
        state: Arc::clone(&state),
        shutdown: shutdown.clone(),
    })));
    let renewal = Arc::new(LeaseRenewalInputs {
        client: client.clone(),
        command_id,
        lease_id,
        clock,
        request: LeaseExtendRequest {
            worker_id,
            lease_token,
            extend_ms: lease_duration_ms,
        },
        state: Arc::clone(&state),
        cancellation: cancellation.clone(),
        shutdown: shutdown.clone(),
    });
    if renewal.live_deadline().is_none() {
        return;
    }
    let _renewal = CommandChild(tokio::spawn(lease_renewal_task(Arc::clone(&renewal))));

    let context = CommandContext {
        command: Arc::new(command.clone()),
        worker_id,
        lease_expires_at,
        events: events.clone(),
        cancellation: cancellation.clone(),
        services: Arc::clone(&services),
        phase_budget_gate: Some(renewal),
    };
    drop(events);
    let mut handler_future = handler.handle(context);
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

    // A completed custom future may still own the last event sender.
    drop(handler_future);
    if let Some(result) = handler_result {
        let cancelled = cancellation.is_cancelled() || shutdown.is_cancelled();
        if !cancelled {
            let flush_ok = tokio::select! {
                biased;
                () = cancellation.cancelled() => false,
                () = shutdown.cancelled() => false,
                joined = &mut batcher.0 => joined.is_ok(),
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

    slot.completed = true;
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

fn downgrade_to_cancelled_usage(
    status: &mut CommandResultStatus,
    result: &mut Option<CommandResultPayload>,
    previous: &mut Option<CommandError>,
    reason: Option<CommandCancelReason>,
) {
    // The handler may already have returned a task failure when ownership
    // was lost. Keep the evidence and metering but withdraw that outcome,
    // including the nested reason an older server would act on first.
    *status = CommandResultStatus::Cancelled;
    let mut error = cancelled_usage_error(reason);
    if let Some(previous) = previous.take() {
        error.details = previous.details;
    }
    if let Some(CommandResultPayload::RunTask(run)) = result
        && let Some(failure) = run.failure.take()
    {
        for (key, value) in failure.diagnostics {
            error.details.entry(key).or_insert(value);
        }
    }
    *previous = Some(error);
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
    mut result: CommandExecutionResult,
) {
    let reason = effective_cancel_reason(cancellation, shutdown);
    downgrade_to_cancelled_usage(
        &mut result.status,
        &mut result.result,
        &mut result.error,
        reason,
    );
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

pub(crate) const VERIFY_MIDDLE_MARKER: &str = "\n...[verify output middle truncated]...\n";

pub(crate) fn head_tail_chars(text: &str, max_chars: usize, marker: &str) -> String {
    let total = text.chars().count();
    let marker_chars = marker.chars().count();
    if total <= max_chars {
        return text.to_owned();
    }
    if max_chars <= marker_chars {
        return text.chars().take(max_chars).collect();
    }
    let keep = max_chars - marker_chars;
    let head_chars = keep / 3;
    let tail_chars = keep - head_chars;
    let head: String = text.chars().take(head_chars).collect();
    let tail: String = text.chars().skip(total - tail_chars).collect();
    format!("{head}{marker}{tail}")
}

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
        if !drop_verify && verify.output.chars().count() > 16_384 {
            verify.output = head_tail_chars(&verify.output, 16_384, VERIFY_MIDDLE_MARKER);
            verify.output_truncated = true;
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
        let redactor = RedactionConfig::default();
        for (field, limit) in [
            (&mut reviewer.feedback, 16_000),
            (&mut reviewer.summary, 2_000),
        ] {
            if let Some(value) = field {
                *value = atrium_core::ReviewFeedbackPolicy::bounded_evidence(
                    &redactor.redact_text(value),
                    limit,
                );
            }
        }
        bound_optional_text(&mut reviewer.session_id, 512);
        bound_optional_text(&mut reviewer.model, 256);
        reviewer.findings.retain_mut(|finding| {
            finding.file = redactor.redact_text(&finding.file);
            if finding.line == Some(0) {
                finding.line = None;
            }
            finding.message = redactor.redact_text(finding.message.trim());
            *finding = finding.bounded(1_024, 4_000);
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
    let wire = serde_json::to_vec(request).map_or(usize::MAX, |bytes| bytes.len());
    if wire > RESULT_ENVELOPE_TARGET_BYTES {
        return wire;
    }
    // The queue measures the stored receipt *after* redaction. Many short
    // assignments can grow more than the transport headroom when redacted.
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
    let stored = RedactionConfig::default().redact_json_value(&value);
    wire.max(JsonSize::measure(&stored).map_or(usize::MAX, JsonSize::required))
}

fn trim_run_task_lists(result: &mut RunTaskResult) -> bool {
    let changed = result.changed_files.len();
    let commits = result.commits.len();
    if changed > 200 {
        result.changed_files.truncate(200);
    } else if commits > 50 {
        result.commits.truncate(50);
    } else if changed == 0 && commits == 0 {
        return false;
    } else {
        let changed_bytes =
            serde_json::to_vec(&result.changed_files).map_or(usize::MAX, |v| v.len());
        let commit_bytes = serde_json::to_vec(&result.commits).map_or(usize::MAX, |v| v.len());
        if changed > 0 && changed_bytes >= commit_bytes {
            result.changed_files.truncate(changed / 2);
        } else {
            result.commits.truncate(commits / 2);
        }
    }
    true
}

fn compact_run_task(result: &mut RunTaskResult) {
    if let Some(agent) = result.agent.as_mut() {
        agent.stats.retain(|key, value| {
            key == "ai_usage"
                || (matches!(key.as_str(), "role_key" | "agent_id")
                    && value.as_str().is_some_and(|s| s.len() <= 64))
        });
    }
    if let Some(failure) = result.reviewer.as_mut().and_then(|r| r.failure.as_mut()) {
        retain_failure_evidence(&mut failure.details);
    }
    if let Some(failure) = result.failure.as_mut() {
        retain_failure_evidence(&mut failure.diagnostics);
        bound_text_in_place(&mut failure.message, 1_000);
    }
    bound_optional_text(&mut result.diff_summary, 4_000);
    bound_optional_text(&mut result.diff_stat, 2_000);
    bound_optional_text(&mut result.summary, 2_000);
}

fn fit_result_request(mut request: CommandResultRequest) -> CommandResultRequest {
    let Some(CommandResultPayload::RunTask(run)) = &mut request.result else {
        return request;
    };
    if let Some(reviewer) = &mut run.reviewer {
        findings::bound_significant(reviewer);
    }
    if result_envelope_size(&request) <= RESULT_ENVELOPE_TARGET_BYTES {
        return request;
    }
    if let Some(error) = &mut request.error {
        retain_failure_evidence(&mut error.details);
    }
    if let Some(CommandResultPayload::RunTask(result)) = request.result.as_mut() {
        compact_run_task(result);
    }
    while result_envelope_size(&request) > RESULT_ENVELOPE_TARGET_BYTES {
        let Some(CommandResultPayload::RunTask(result)) = request.result.as_mut() else {
            return request;
        };
        if request.artifacts.len().max(result.artifacts.len()) > 50 {
            request.artifacts.truncate(50);
            result.artifacts.truncate(50);
        } else if !trim_run_task_lists(result) {
            break;
        }
    }
    if result_envelope_size(&request) <= RESULT_ENVELOPE_TARGET_BYTES {
        return request;
    }
    request.artifacts.clear();
    if let Some(CommandResultPayload::RunTask(result)) = request.result.as_mut() {
        result.artifacts.clear();
        result.diff_summary = None;
        result.diff_stat = None;
        result.summary = None;
    }
    // Review feedback, summary and findings feed the rejection gate. Keep
    // all three intact whenever trimming the optional evidence suffices.
    findings::fit_comments(&mut request);
    // Only shorten verification if removing optional evidence and Git lists was insufficient.
    // Measure the serialized result after each cut: JSON escaping and UTF-8 vary in size.
    while result_envelope_size(&request) > RESULT_ENVELOPE_TARGET_BYTES {
        let Some(CommandResultPayload::RunTask(result)) = request.result.as_mut() else {
            break;
        };
        let Some(verify) = result.verify.as_mut().filter(|v| !v.output.is_empty()) else {
            // A plan or audit report must be delivered whole. A failed
            // transport with its original metering is safer than an incomplete
            // success or an over-limit receipt the server cannot settle.
            request.status = CommandResultStatus::Failed;
            request.result = usage_only_run_task_result(result).map(CommandResultPayload::RunTask);
            request.error = Some(CommandError::new(
                "output_limit",
                ProtocolFailureClass::Infrastructure,
                false,
                "Required run evidence exceeds the result size limit.",
            ));
            break;
        };
        let keep = verify.output.chars().count() / 2;
        verify.output = head_tail_chars(&verify.output, keep, VERIFY_MIDDLE_MARKER);
        verify.output_truncated = true;
    }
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

// Only a graceful process exit may interrupt a long transient backoff to
// replace an undelivered outcome with the first cancellation. Rate limits
// and retries of the cancellation itself always keep their delay.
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
            if !can_downgrade || retry_at.saturating_duration_since(tokio::time::Instant::now()) < SHORT_DRAIN_TIMEOUT {
                tokio::time::sleep_until(retry_at).await;
            }
        }
    }
    state.fatal().is_none()
}

#[allow(clippy::too_many_lines)]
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
        // A retry can wake before the lease timer on a busy executor. Downgrade
        // to the same idempotent late-usage path as an explicit lease rejection.
        let _ = state.live_deadline(command_id, request.lease_id, cancellation);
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
            downgrade_to_cancelled_usage(
                &mut request.status,
                &mut request.result,
                &mut request.error,
                Some(reason),
            );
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

// Anchor each acknowledged server expiry to the monotonic clock once. A subsequent
// wall-clock adjustment or a legacy expiry must never buy more than one extension.
fn local_lease_deadline(expiry: Timestamp, max_ms: u64) -> tokio::time::Instant {
    let remaining = expiry.unix_millis() - timestamp_now().unix_millis();
    tokio::time::Instant::now()
        + Duration::from_millis(u64::try_from(remaining).unwrap_or_default().min(max_ms))
}

// Freeze the registration/heartbeat sample for this command. Processing before
// issue costs no lease time; transport after issue counts against every expiry.
#[derive(Clone, Copy)]
struct LeaseClock {
    anchor: tokio::time::Instant,
    server_time: Timestamp,
}

impl LeaseClock {
    fn at(self, expiry: Timestamp) -> tokio::time::Instant {
        let server_ms = expiry
            .unix_millis()
            .saturating_sub(self.server_time.unix_millis());
        let elapsed = Duration::from_millis(u64::try_from(server_ms).unwrap_or_default());
        self.anchor.checked_add(elapsed).unwrap_or(self.anchor)
    }

    fn deadline(self, expiry: Timestamp, max_ms: u64) -> tokio::time::Instant {
        self.at(expiry)
            .min(tokio::time::Instant::now() + Duration::from_millis(max_ms))
    }
}

struct LeaseRenewalInputs {
    client: WorkerClient,
    command_id: CommandId,
    lease_id: LeaseId,
    clock: LeaseClock,
    request: LeaseExtendRequest,
    state: Arc<SharedState>,
    cancellation: Cancellation,
    shutdown: Cancellation,
}

impl LeaseRenewalInputs {
    fn live_deadline(&self) -> Option<tokio::time::Instant> {
        self.state
            .live_deadline(self.command_id, self.lease_id, &self.cancellation)
    }

    // Both periodic and phase-specific checks renew the same server lease.
    // A reply received after expiry must not revive the command.
    fn acknowledge(&self, reply: &LeaseExtendResponse) -> bool {
        if reply.lease_id != self.lease_id {
            return false;
        }
        let next = self
            .clock
            .deadline(reply.expires_at, self.request.extend_ms);
        let Ok(mut active) = self.state.active.lock() else {
            return false;
        };
        let Some(lease) = active.get_mut(&self.command_id) else {
            return false;
        };
        let now = tokio::time::Instant::now();
        if lease.lease_id != self.lease_id
            || !Arc::ptr_eq(&lease.cancellation.reason, &self.cancellation.reason)
            || now >= lease.lease_deadline
            || now >= next
            || self.cancellation.is_cancelled()
            || self.shutdown.is_cancelled()
        {
            return false;
        }
        // Responses from parallel renewals can arrive in either order.
        lease.lease_deadline = lease.lease_deadline.max(next);
        true
    }

    async fn check_phase(
        &self,
        phase: &str,
        deadline: tokio::time::Instant,
    ) -> Result<(), PhaseAuthorizationError> {
        use PhaseAuthorizationError::{BudgetExhausted, Cancelled, Rejected, Unavailable};
        use tokio::time::Instant;

        let mut retries = 3;
        while Instant::now() < deadline {
            self.live_deadline().ok_or(Cancelled)?;
            match self
                .client
                .renew_lease_for_phase(self.lease_id, &self.request, Some(phase))
                .await
            {
                Ok(reply) => {
                    if Instant::now() >= deadline || !self.acknowledge(&reply) {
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
    use tokio::time::{Instant, sleep_until};

    let command_id = inputs.command_id;
    let cancellation = &inputs.cancellation;
    let next_renewal = |deadline: Instant| {
        let now = Instant::now();
        now + deadline.saturating_duration_since(now) / 2
    };
    let mut renew_at = None;
    while let Some(deadline) = inputs.live_deadline() {
        let wake = renew_at.unwrap_or_else(|| next_renewal(deadline));
        tokio::select! {
            biased;
            () = cancellation.cancelled() => return,
            () = sleep_until(wake.min(deadline)) => {}
        }
        // A preflight may have renewed while we slept or while HTTP was in
        // flight. Re-read the shared deadline before declaring the lease lost.
        let renewal = inputs.client.renew_lease(inputs.lease_id, &inputs.request);
        tokio::pin!(renewal);
        let renewed = loop {
            let Some(current_deadline) = inputs.live_deadline() else {
                return;
            };
            // A phase extension can outlive the original timer. Continue
            // the same HTTP request so its acknowledgement or explicit
            // rejection cannot be discarded or replaced by another POST.
            tokio::select! {
                biased;
                () = cancellation.cancelled() => return,
                () = sleep_until(current_deadline) => {}
                result = &mut renewal => break result,
            }
        };
        match renewed {
            Ok(response) if inputs.acknowledge(&response) => {
                debug!(command_id = %command_id, "lease renewed");
                renew_at = None;
            }
            Ok(_) => {
                warn!(command_id = %command_id, "ignoring invalid or stale renewal response");
                renew_at = Some(Instant::now() + INITIAL_BACKOFF);
            }
            Err(error) if inputs.cancel_on_rejection(&error) => return,
            Err(error) => {
                warn!(command_id = %command_id, error = %safe_error(&error), "lease renewal failed; will retry before expiry");
                let delay = error
                    .retry_after_ms()
                    .map_or(INITIAL_BACKOFF, Duration::from_millis);
                renew_at = Some(Instant::now().checked_add(delay).unwrap_or(deadline));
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
        if shutdown.is_cancelled()
            || state.fatal().is_some()
            || state
                .live_deadline(command_id, lease_id, cancellation)
                .is_none()
        {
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
    let size = JsonSize::measure(&object_value);
    if size
        .as_ref()
        .is_ok_and(|s| s.required() <= MAX_EVENT_PAYLOAD_BYTES)
    {
        return object_value;
    }
    let original_bytes = size.map_or(usize::MAX, |s| s.compact);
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

#[cfg(test)]
#[allow(clippy::assert_is_empty)]
mod verify_compaction {
    use super::*;

    #[test]
    fn dense_arrays_and_decimal_expansion_cannot_block_event_delivery() {
        let redaction = RedactionConfig::default();
        for data in [
            json!({"samples":vec![false;10_000]}),
            json!({"samples":vec![1.2e-300;220]}),
            json!({"samples":vec![1.2e300;220]}),
        ] {
            let bytes = serde_json::to_vec(&data).unwrap().len();
            assert!(bytes < 60 * 1024);
            let event = sanitize_event_payload(&redaction, &data);
            assert_eq!(event["type"], "payload_truncated");
            assert_eq!(event["truncated"], true);
            assert_eq!(event["original_bytes"], bytes);
        }
        let normal = json!({"message":",:".repeat(29_000), "samples":[0,1.2,0.2]});
        assert_eq!(sanitize_event_payload(&redaction, &normal), normal);
    }

    #[allow(clippy::needless_pass_by_value)]
    fn oversized_request(details: Value) -> CommandResultRequest {
        let mut error = CommandError::new(
            "reviewer_config_failed",
            ProtocolFailureClass::Infrastructure,
            false,
            "provider.auth mentioned in free text",
        );
        error.details = details.as_object().unwrap().clone();
        let mut result: RunTaskResult = serde_json::from_value(json!({
            "changed_files": (0..851).map(|i| format!("{i}/{}", "x".repeat(312))).collect::<Vec<_>>(),
            "verify": {"command":"test", "exit_code":0, "timed_out":false, "duration_ms":42,
                "output":format!("START{}END", "ž".repeat(7992))},
            "agent":{"stats":{"role_key":"programmer","ai_usage":{"reviewer":{"cost_micros":0,"tokens_known":false}}}},
            "reviewer":{"failure":error},
            "failure":{"reason":"reviewer_config_failed", "classification":"infrastructure",
                "message":error.message, "diagnostics":details}
        })).unwrap();
        sanitize_run_task_result(&mut result);
        let request = CommandResultRequest {
            worker_id: WorkerId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e0d").unwrap(),
            lease_id: LeaseId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e11").unwrap(),
            lease_token: "test".into(),
            idempotency_key: "test".into(),
            started_at: timestamp_now(),
            finished_at: timestamp_now(),
            status: CommandResultStatus::Failed,
            result: Some(CommandResultPayload::RunTask(result)),
            error: Some(error),
            usage: None,
            artifacts: vec![],
        };
        assert!(result_envelope_size(&request) > RESULT_ENVELOPE_TARGET_BYTES);
        request
    }

    fn fitted(request: CommandResultRequest) -> RunTaskResult {
        let request = fit_result_request(request);
        request.validate().unwrap();
        assert!(result_envelope_size(&request) <= RESULT_ENVELOPE_TARGET_BYTES);
        assert!(serde_json::to_vec(&request).unwrap().len() <= RESULT_ENVELOPE_TARGET_BYTES);
        let Some(CommandResultPayload::RunTask(result)) = request.result else {
            panic!()
        };
        result
    }

    #[test]
    fn keeps_typed_configuration_and_session_evidence_in_both_failures() {
        for details in [
            json!({"configuration_error_code":"provider.auth", "stage":"reviewer",
            "reviewer_attempts":2,"reviewer_session_ids":["a","b"],"model_session_started":true,
            "session_id":"b", "usage":{"cost_micros":0}}),
            json!({"opencode_error_code":"ProviderConfigError", "phase":"implementation"}),
            json!({"provider_auth_required":true}),
        ] {
            let result = fitted(oversized_request(details.clone()));
            assert_eq!(
                result.failure.unwrap().diagnostics,
                *details.as_object().unwrap()
            );
            assert_eq!(
                result.reviewer.unwrap().failure.unwrap().details,
                *details.as_object().unwrap()
            );
            let stats = result.agent.unwrap().stats;
            assert_eq!(stats["role_key"], "programmer");
            assert_eq!(
                stats["ai_usage"]["reviewer"],
                json!({"cost_micros":0,"tokens_known":false})
            );
        }
    }

    #[test]
    fn ignores_free_text_and_malformed_diagnostics() {
        let result = fitted(oversized_request(json!({"provider_auth_required":"true",
            "stage":["reviewer"], "output_summary":"provider.auth", "opencode_error_code":"ProviderError",
            "configuration_error_code":format!("provider.auth{}", " ".repeat(500))})));
        assert!(result.failure.unwrap().diagnostics.is_empty());
        assert!(result.reviewer.unwrap().failure.unwrap().details.is_empty());
    }

    #[test]
    fn large_git_lists_leave_verify_intact_even_on_success() {
        for success in [true, false] {
            let mut request = oversized_request(json!({}));
            let Some(CommandResultPayload::RunTask(result)) = request.result.as_mut() else {
                panic!()
            };
            if success {
                request.status = CommandResultStatus::Succeeded;
                request.error = None;
                result.failure = None;
                result.reviewer = None;
            }
            let expected = result.verify.clone();
            let paths = result.changed_files.clone();
            let result = fitted(request);
            assert!(paths.starts_with(&result.changed_files));
            let verify = result.verify.unwrap();
            assert_eq!(verify.output.chars().count(), 8000);
            assert!(!verify.output_truncated);
            assert_eq!(Some(verify), expected);
        }
    }

    #[test]
    fn oversized_outer_error_keeps_usage_and_configuration_without_displacing_verification() {
        let details = json!({
            "configuration_error_code":"provider.auth", "stage":"reviewer",
            "model_session_started":false, "reviewer_attempts":1, "reviewer_session_ids":["r"],
            "ai_usage":{"agent":{"input_tokens":11,"output_tokens":0,"tokens_known":false}}
        });
        let mut request = oversized_request(details.clone());
        request
            .error
            .as_mut()
            .unwrap()
            .details
            .insert("context".into(), json!("x".repeat(300_000)));
        let request = fit_result_request(request);
        assert!(serde_json::to_vec(&request).unwrap().len() <= RESULT_ENVELOPE_TARGET_BYTES);
        assert_eq!(
            request.error.unwrap().details,
            *details.as_object().unwrap()
        );
        let Some(CommandResultPayload::RunTask(result)) = request.result else {
            panic!()
        };
        assert_eq!(
            result.failure.unwrap().diagnostics,
            *details.as_object().unwrap()
        );
        let verify = result.verify.unwrap();
        assert!(!verify.output_truncated);
        assert_eq!(verify.output.chars().count(), 8_000);
    }

    #[test]
    fn huge_session_details_keep_evidence_of_a_started_model_without_unbounded_data() {
        let request = oversized_request(json!({
            "configuration_error_code":"provider.config", "model_session_started":false,
            "reviewer_session_ids":["x".repeat(100_000)], "reviewer_attempts":1,
            "session_id":"y".repeat(100_000),
            "usage":{"input_tokens":0,"output_tokens":17,"cost_micros":null,"debug":"z".repeat(100_000)}
        }));
        let result = fitted(request);
        let diag = result.failure.unwrap().diagnostics;
        assert_eq!(diag["configuration_error_code"], "provider.config");
        assert_eq!(diag["model_session_started"], false);
        assert_eq!(diag["reviewer_attempts"], 1);
        assert!(!diag["reviewer_session_ids"].as_array().unwrap().is_empty());
        assert!(!diag["session_id"].is_null());
        assert_eq!(diag["usage"]["input_tokens"], 0);
        assert_eq!(diag["usage"]["output_tokens"], 17);
        assert!(diag["usage"]["cost_micros"].is_null());
    }

    #[test]
    fn oversized_artifact_copies_and_malformed_usage_cannot_evict_verification() {
        let mut request = oversized_request(json!({
            "model_session_started":false, "reviewer_attempts":1,
            "ai_usage":{"reviewer":{"input_tokens":null,"output_tokens":5,"cost_micros":0,
                "cost_known":false, "tokens_known":false, "debug":"a".repeat(90_000)}}
        }));
        let artifact: atrium_contracts::worker::WorkerArtifactRef = serde_json::from_value(json!({
            "kind":"log", "path":format!("log/{}", "a".repeat(450)), "size_bytes":7,
            "sha256":format!("sha256:{}", "a".repeat(64)), "mime":"text/plain"
        }))
        .unwrap();
        request.artifacts = vec![artifact; 512];
        let Some(CommandResultPayload::RunTask(result)) = request.result.as_mut() else {
            panic!()
        };
        result.artifacts.clone_from(&request.artifacts);
        result.agent.as_mut().unwrap().stats["ai_usage"]["reviewer"]["input_tokens"] =
            json!("x".repeat(300_000));
        sanitize_run_task_result(result);
        let expected = result.verify.clone();
        let result = fitted(request);
        assert_eq!(result.verify, expected);
        let stats = result.agent.unwrap().stats;
        assert!(stats["ai_usage"]["reviewer"]["input_tokens"].is_null());
        assert_eq!(stats["ai_usage"]["reviewer"]["cost_micros"], 0);
        assert_eq!(stats["ai_usage"]["reviewer"]["tokens_known"], false);
        let diag = result.failure.unwrap().diagnostics;
        assert_eq!(diag["ai_usage"]["reviewer"]["output_tokens"], 5);
        assert_eq!(diag["ai_usage"]["reviewer"]["cost_known"], false);
        assert!(diag["ai_usage"]["reviewer"].get("debug").is_none());
    }

    #[test]
    fn server_redaction_growth_is_counted_before_delivery() {
        let mut request = oversized_request(json!({}));
        let Some(CommandResultPayload::RunTask(result)) = request.result.as_mut() else {
            panic!()
        };
        result.changed_files = vec!["password=x ".repeat(80); 256];
        let expected = result.verify.clone();
        let redacted_len = |r: &CommandResultRequest| {
            let value = RedactionConfig::default().redact_json_value(&json!(r));
            serde_json::to_vec(&value).unwrap().len()
        };
        assert!(serde_json::to_vec(&request).unwrap().len() <= RESULT_ENVELOPE_TARGET_BYTES);
        assert!(redacted_len(&request) > MAX_RESULT_ENVELOPE_BYTES);
        let request = fit_result_request(request);
        assert!(redacted_len(&request) <= RESULT_ENVELOPE_TARGET_BYTES);
        let Some(CommandResultPayload::RunTask(result)) = request.result else {
            panic!()
        };
        assert_eq!(result.verify, expected);
        assert!(!result.changed_files.is_empty());
    }

    #[test]
    fn oversized_git_lists_do_not_remove_a_late_review_blocker() {
        let mut request = oversized_request(json!({}));
        let Some(CommandResultPayload::RunTask(result)) = request.result.as_mut() else {
            panic!()
        };
        let reviewer = result.reviewer.as_mut().unwrap();
        reviewer.failure = None;
        reviewer.verdict = Some(atrium_contracts::domain::ReviewVerdict::Reject);
        reviewer.session_id = Some("review".into());
        reviewer.feedback = Some(format!(
            "{} Requires deployment-owner evidence.",
            "OK. ".repeat(1_200)
        ));
        reviewer.findings = (0..60)
            .map(|i| {
                serde_json::from_value(json!({
                    "file":"code.rs", "severity":if i == 59 { "blocker" } else { "minor" },
                    "message": format!("{i} requires attention")
                }))
                .unwrap()
            })
            .collect();
        let expected = reviewer.clone();
        let result = fitted(request);
        assert_eq!(result.reviewer.unwrap(), expected);
    }

    #[test]
    fn oversized_minor_comments_do_not_change_the_same_blocker() {
        let mut request = oversized_request(json!({}));
        let Some(CommandResultPayload::RunTask(result)) = request.result.as_mut() else {
            panic!()
        };
        let reviewer = result.reviewer.as_mut().unwrap();
        reviewer.failure = None;
        reviewer.verdict = Some(atrium_contracts::domain::ReviewVerdict::Reject);
        reviewer.session_id = Some("review".into());
        reviewer.findings = vec![
            serde_json::from_value(json!({
                "file":"code.rs", "severity":"blocker", "message":"b".repeat(3000)
            }))
            .unwrap(),
        ];
        let expected = reviewer.findings[0].clone();
        reviewer.findings.extend((1..=100).map(|line| {
            serde_json::from_value::<atrium_contracts::domain::ReviewFinding>(json!({
                "file":"code.rs", "line":line, "severity":"minor", "message":"x".repeat(3000)
            }))
            .unwrap()
        }));
        let findings = fitted(request).reviewer.unwrap().findings;
        assert_eq!(findings.len(), 101);
        assert_eq!(findings[0].message.len(), expected.message.len());
        assert_eq!(findings[0], expected);
        assert!(findings[100].message.contains("[truncated]"));
    }

    fn rejection_signature(result: RunTaskResult) -> String {
        let reviewer = result.reviewer.unwrap();
        let findings = reviewer
            .findings
            .into_iter()
            .map(Into::into)
            .collect::<Vec<_>>();
        atrium_core::ReviewFeedbackSignature::compute_parts(
            reviewer.verdict.map(Into::into),
            None,
            reviewer.summary.as_deref(),
            &findings,
            None,
            reviewer.feedback.as_deref(),
        )
        .unwrap()
    }

    fn bounded_rejection(
        output: &str,
        message: &str,
        feedback: &str,
        summary: &str,
    ) -> RunTaskResult {
        let mut request = oversized_request(json!({}));
        let Some(CommandResultPayload::RunTask(result)) = request.result.as_mut() else {
            panic!()
        };
        result.changed_files.clear();
        result.verify.as_mut().unwrap().output = output.to_owned();
        let reviewer = result.reviewer.as_mut().unwrap();
        reviewer.failure = None;
        reviewer.session_id = Some("review".into());
        reviewer.verdict = Some(atrium_contracts::domain::ReviewVerdict::Reject);
        reviewer.summary = Some(summary.to_owned());
        reviewer.feedback = Some(feedback.to_owned());
        reviewer.findings = (1..=60)
            .map(|line| {
                serde_json::from_value(json!({
                    "file":"code.rs", "line":line, "severity":"major", "message":message
                }))
                .unwrap()
            })
            .collect();
        sanitize_run_task_result(result);
        fitted(request)
    }

    #[test]
    fn significant_review_identity_does_not_depend_on_verify_output() {
        let message = "b".repeat(4_000);
        let verbose = "🚦".repeat(16_384);
        let short = bounded_rejection("ok", &message, "Fix the retry.", "Review");
        let long = bounded_rejection(&verbose, &message, "Fix the retry.", "Review");
        for result in [&short, &long] {
            assert_eq!(result.reviewer.as_ref().unwrap().findings.len(), 60);
        }
        assert_eq!(long.verify.as_ref().unwrap().output, verbose);
        assert_eq!(rejection_signature(short), rejection_signature(long));
    }

    #[test]
    fn significant_review_identity_normalizes_whitespace_before_excerpting() {
        let signature = |separator| {
            let message = format!("Fix{separator}the retry. {} end", "x".repeat(4_100));
            rejection_signature(bounded_rejection("ok", &message, "Feedback", "Review"))
        };
        assert_eq!(signature(" "), signature(" \t\n  "));
    }

    #[test]
    fn significant_review_identity_keeps_the_ends_of_overlong_feedback_and_summary() {
        let signature = |feedback, summary| {
            rejection_signature(bounded_rejection(
                "ok",
                "Fix the retry.",
                &format!("{} {feedback}", "f".repeat(16_010)),
                &format!("{} {summary}", "s".repeat(2_010)),
            ))
        };
        let original = signature("one", "one");
        assert_ne!(original, signature("two", "one"));
        assert_ne!(original, signature("one", "two"));
    }

    #[test]
    fn significant_review_excerpts_retain_the_concrete_owner_request() {
        let owner = "Requires deployment-owner evidence: signed Linux manifest";
        let message = format!("{}. {owner}. {}", "x".repeat(16_111), "q".repeat(200));
        let result = bounded_rejection("ok", &message, &message, &message);
        let review = result.reviewer.unwrap();
        for text in [
            review.feedback.unwrap(),
            review.summary.unwrap(),
            review.findings[59].message.clone(),
        ] {
            assert!(atrium_core::ReviewFeedbackPolicy::requires_human_evidence(
                &text
            ));
            assert!(text.contains(owner), "the owner needs the actual request");
        }
    }

    #[test]
    fn bounded_review_strings_preserve_owner_evidence_and_distinct_locations() {
        let mut request = oversized_request(json!({}));
        let Some(CommandResultPayload::RunTask(result)) = request.result.as_mut() else {
            panic!()
        };
        let reviewer = result.reviewer.as_mut().unwrap();
        reviewer.failure = None;
        reviewer.verdict = Some(atrium_contracts::domain::ReviewVerdict::Reject);
        reviewer.session_id = Some("review".into());
        let long = format!(
            "{}. Requires deployment-owner evidence.",
            "z".repeat(16_111)
        );
        reviewer.summary = Some(long.clone());
        reviewer.feedback = Some(long.clone());
        reviewer.findings = ["a", "a", "b"]
            .map(|end| {
                serde_json::from_value(json!({
            "file":format!("{}{end}.rs", "x".repeat(1_100)), "severity":"blocker", "message":long
        })).unwrap()
            })
            .to_vec();
        sanitize_run_task_result(result);
        let reviewer = fitted(request).reviewer.unwrap();
        assert_eq!(reviewer.findings[0], reviewer.findings[1]);
        assert_ne!(reviewer.findings[1], reviewer.findings[2]);
        for text in [
            reviewer.feedback.unwrap(),
            reviewer.summary.unwrap(),
            reviewer.findings[0].message.clone(),
        ] {
            assert!(atrium_core::ReviewFeedbackPolicy::requires_human_evidence(
                &text
            ));
        }
    }

    #[test]
    fn oversized_findings_keep_separate_blockers_and_owner_evidence_even_in_the_middle() {
        use atrium_contracts::domain::{ReviewFindingSeverity, ReviewVerdict};

        let mut request = oversized_request(json!({}));
        let Some(CommandResultPayload::RunTask(result)) = request.result.as_mut() else {
            panic!()
        };
        let expected = result.verify.clone();
        let reviewer = result.reviewer.as_mut().unwrap();
        reviewer.failure = None;
        reviewer.verdict = Some(ReviewVerdict::Reject);
        reviewer.session_id = Some("review".into());
        let common = "🚦".repeat(1_700);
        reviewer.findings = (0..200)
            .map(|i| {
                serde_json::from_value(json!({
                    "file":"code.rs", "severity": if i >= 197 { "blocker" } else { "minor" },
                    "message": format!("{common}. {}. {common}", match i {
                        197 | 198 => "Requires deployment-owner evidence",
                        _ => "Another correction"
                    })
                }))
                .unwrap()
            })
            .collect();
        let result = fitted(request);
        assert_eq!(result.verify, expected);
        let findings = result.reviewer.unwrap().findings;
        assert_eq!(findings.len(), 200);
        assert_eq!(findings[197], findings[198]);
        assert_ne!(findings[198], findings[199]);
        for (i, finding) in findings.iter().enumerate() {
            assert_eq!(finding.file, "code.rs");
            assert_eq!(finding.severity == ReviewFindingSeverity::Blocker, i >= 197);
            if i < 197 {
                assert!(finding.message.contains("[truncated]"));
            } else {
                let expected = if i == 199 {
                    "Another correction"
                } else {
                    "Requires deployment-owner evidence"
                };
                assert_eq!(finding.message, format!("{common}. {expected}. {common}"));
            }
            assert_eq!(
                atrium_core::ReviewFeedbackPolicy::requires_human_evidence(&finding.message),
                matches!(i, 197 | 198)
            );
        }
    }

    #[test]
    fn oversized_findings_keep_the_rejection_and_its_structured_diagnosis() {
        let advice =
            json!({"action":"external_dependency", "guidance":"A test instance is required."});
        let mut request = oversized_request(json!({"review_diagnosis":advice}));
        let Some(CommandResultPayload::RunTask(result)) = request.result.as_mut() else {
            panic!()
        };
        result.failure.as_mut().unwrap().reason =
            atrium_contracts::domain::FailureReason::ReviewRejected;
        let reviewer = result.reviewer.as_mut().unwrap();
        reviewer.failure = None;
        reviewer.session_id = Some("review".into());
        reviewer.verdict = Some(atrium_contracts::domain::ReviewVerdict::Reject);
        reviewer.findings = vec![
            serde_json::from_value(json!({
                "severity":"major", "file":"file.rs", "message":"🚦".repeat(4_000)
            }))
            .unwrap();
            100
        ];
        reviewer.feedback = Some("The integration check never ran.".into());
        let expected = result.verify.clone();
        let result = fitted(request);
        assert_eq!(result.verify, expected);
        let reviewer = result.reviewer.unwrap();
        assert!(!reviewer.findings.is_empty());
        assert_eq!(
            reviewer.feedback.as_deref(),
            Some("The integration check never ran.")
        );
        assert_eq!(
            result.failure.unwrap().diagnostics["review_diagnosis"],
            advice
        );
    }

    #[test]
    fn phase_with_no_counters_stays_unknown_instead_of_falling_back_to_zero() {
        let mut request = oversized_request(json!({}));
        let Some(CommandResultPayload::RunTask(result)) = request.result.as_mut() else {
            panic!()
        };
        result.agent.as_mut().unwrap().stats["ai_usage"] = json!({
            "reviewer":{"unexpected_field":"ignored"}, "other":{"cost_micros": 9}
        });
        sanitize_run_task_result(result);
        let stats = fitted(request).agent.unwrap().stats;
        assert_eq!(stats["ai_usage"], json!({"reviewer":{}}));
    }

    fn with_required_plan(count: usize) -> CommandResultRequest {
        let mut request = oversized_request(json!({"configuration_error_code":"provider.auth"}));
        let Some(CommandResultPayload::RunTask(result)) = request.result.as_mut() else {
            panic!()
        };
        // All four texts are individually valid. Together these required checks
        // can fill a receipt even after removing every optional field.
        let text = "ž".repeat(1_000);
        let checks = (0..count)
            .map(|i| {
                json!({
                    "key":format!("check{i}"), "source":text, "initial":text,
                    "expected":text, "test":text, "owners":[]
                })
            })
            .collect::<Vec<_>>();
        result.orchestrator_plan = Some(
            serde_json::from_value(json!({
                "schema_version":2, "disposition":"blocked", "summary":"Missing prerequisite",
                "evidence":"No test instance.", "rules":[], "checks":checks
            }))
            .unwrap(),
        );
        request.validate().unwrap();
        request
    }

    #[test]
    fn last_resort_verify_cut_keeps_both_endpoints_inside_serialized_budget() {
        let request = with_required_plan(30);
        let result = fitted(request);
        assert_eq!(result.orchestrator_plan.unwrap().checks.len(), 30);
        let verify = result.verify.unwrap();
        assert!(verify.output_truncated);
        assert!(verify.output.starts_with("START") && verify.output.ends_with("END"));
        assert_eq!(
            result.failure.unwrap().diagnostics["configuration_error_code"],
            "provider.auth"
        );
    }

    #[test]
    fn required_plan_that_cannot_fit_never_produces_a_partial_success_or_task_failure() {
        let mut request = with_required_plan(32);
        request.status = CommandResultStatus::Succeeded;
        request.error = None;
        let Some(CommandResultPayload::RunTask(result)) = request.result.as_mut() else {
            panic!()
        };
        result.reviewer = None;
        result.failure = None;
        result.verify = None;
        let expected = result.agent.clone();
        let request = fit_result_request(request);
        request.validate().unwrap();
        assert!(result_envelope_size(&request) <= RESULT_ENVELOPE_TARGET_BYTES);
        assert_eq!(request.status, CommandResultStatus::Failed);
        let error = request.error.unwrap();
        assert_eq!(error.code, "output_limit");
        assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
        let Some(CommandResultPayload::RunTask(result)) = request.result else {
            panic!()
        };
        assert!(result.orchestrator_plan.is_none());
        assert_eq!(result.agent, expected);
    }

    #[test]
    fn sanitizing_oversize_verify_marks_and_preserves_endpoints() {
        let mut result: RunTaskResult = serde_json::from_value(json!({"verify":{
            "command":"test", "exit_code":1, "timed_out":false, "duration_ms":42,
            "output":format!("START{}END", "ž".repeat(17000))}}))
        .unwrap();
        sanitize_run_task_result(&mut result);
        let verify = result.verify.unwrap();
        assert!(verify.output_truncated);
        assert!(verify.output.chars().count() <= 16384);
        assert!(verify.output.starts_with("START") && verify.output.ends_with("END"));
    }
}

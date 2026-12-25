//! P2-06 run executor: `run_task` (agent -> commit -> verify -> reviewer) and `merge_run`
//! (policy-approved merge to the project default branch) handlers for the P2-02 worker shell.
//!
//! # Design and ownership
//!
//! [`AtriumExecutor`] implements [`CommandHandler`]. It never submits results itself: it returns a
//! typed [`CommandExecutionResult`] and emits bounded, redacted progress events through the P2-02
//! [`EventSink`]. Command payload construction (prompts, reviewer template, branch names, verify
//! command, limits) stays server-side; the worker only executes and reports facts.
//!
//! All git work goes through [`crate::worktree::WorktreeService`], all project verify commands go
//! through the P2-04 [`crate::exec::CommandRunner`], and all agent/reviewer runs go through the
//! P2-05 [`crate::opencode::OpenCodeRuntime`] trait. The runtime is created through an injectable
//! [`RuntimeProvider`]: production ([`AtriumExecutor::real`]) builds
//! [`crate::opencode::OpenCodeClient`] with the worker runner, while CI/tests inject
//! [`crate::opencode::FakeRuntime`] or a fake-server client without network access.
//!
//! # Failure classification mapping
//!
//! `ProtocolFailureClass` on the worker protocol only has `infrastructure` and `task` values, while
//! `atrium-core` additionally has `configuration` and `review_rejection` classes. The executor
//! always sets the typed `FailureReason` from `atrium-core` and derives the proposed protocol
//! classification as follows:
//!
//! - `FailureReason::ConfigurationFailed` (for example a missing project `verify_command` or
//!   invalid/protected branch payload) and `FailureReason::ReviewerConfigFailed` (malformed
//!   reviewer verdict, reviewer runtime unavailable, reviewer mutated the worktree) map to
//!   `infrastructure` on the wire because configuration failures block for attention without
//!   consuming a task attempt (matching the protocol result fixture). The typed reason carries
//!   the `configuration` class for the server's shared `RunFailureClassifier`.
//! - `FailureReason::VerifyFailed`, `VerifyDirtyTree`, `OpencodeFailed` and `ReviewRejected` map
//!   to `task`; `VerifyFailed` still uses `RunFailureClassifier::classify` with the verify output
//!   so `MSB3026`/`MSB3027` lock-marker output is proposed as `infrastructure` as required.
//! - Worktree/OpenCode offline/timeout/version/exec infrastructure failures map to
//!   `infrastructure`.
//!
//! # Task kinds
//!
//! `Implementation`, `VisualTask` and `DesignStudy` use the normal agent + commit + verify +
//! reviewer flow (policy/merge decisions stay server-side). `Audit` uses a safe read-only path:
//! the agent runs in the prepared worktree with the deterministic structured report contract, the
//! worker never commits, verifies, reviews or merges, requires the worktree/base repository to
//! remain unchanged, and returns a validated, redacted, bounded `audit_report` in the result.
//! Malformed/empty audit reports fail with `audit_report_invalid` (configuration classification,
//! never a fake success); worktree mutation fails with a task-attributable dirty-tree error.

mod audit;
mod git_facts;
mod merge_run;
mod orchestrator;
mod quota;
mod review;
mod run_task;
mod session;

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use atrium_contracts::common::Metadata;
use atrium_contracts::domain::{FailureReason as WireFailureReason, ProtocolFailureClass};
use atrium_contracts::worker::{
    CommandError, CommandPayload, CommandResultPayload, RunTaskFailure, WorkerRunEventType,
};
use atrium_core::redaction::{RedactionConfig, bound_text};
use atrium_core::{
    FailureClass, FailureReason, RunFailureClassifier, configuration_agent_error_code,
};
use serde_json::{Map, Value, json};

use crate::exec::CommandRunner;
use crate::opencode::{
    OpenCodeClient, OpenCodeConfig, OpenCodeError, OpenCodeProcessConfig, OpenCodeResult,
    OpenCodeRuntime, SecretValue,
};
use crate::proof::ProofRoundUploader;
use crate::runtime::{
    CommandCancelReason, CommandContext, CommandExecutionResult, CommandHandler, EventSink,
    HandlerFuture,
};

/// Future returned by an attachment fetcher.
pub type AttachmentFetchFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Vec<u8>, String>> + Send + 'a>>;

/// Fetches one intake attachment blob by artifact id for staging into a run worktree.
pub trait AttachmentFetcher: Send + Sync {
    /// Downloads the attachment bytes.
    fn fetch(&self, artifact_id: atrium_contracts::ids::ArtifactId) -> AttachmentFetchFuture<'_>;
}

/// Production attachment fetcher backed by the worker protocol HTTP client.
pub struct HttpAttachmentFetcher {
    client: crate::client::WorkerClient,
}

impl std::fmt::Debug for HttpAttachmentFetcher {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("HttpAttachmentFetcher")
    }
}

impl HttpAttachmentFetcher {
    /// Builds a fetcher from validated worker configuration.
    ///
    /// # Errors
    ///
    /// Returns a client error when the configured server URL/token is invalid.
    pub fn from_config(
        config: &crate::config::WorkerConfig,
    ) -> Result<Self, crate::client::ClientError> {
        Ok(Self {
            client: crate::client::WorkerClient::new(config)?,
        })
    }
}

impl AttachmentFetcher for HttpAttachmentFetcher {
    fn fetch(&self, artifact_id: atrium_contracts::ids::ArtifactId) -> AttachmentFetchFuture<'_> {
        Box::pin(async move {
            self.client
                .download_artifact(artifact_id)
                .await
                .map_err(|error| error.to_string())
        })
    }
}

/// Factory creating one `OpenCode` runtime per agent/reviewer session.
///
/// The executor builds the effective [`OpenCodeConfig`] (run-scoped timeout, known secrets,
/// worker-managed process settings) and passes the worker [`CommandRunner`] so production can
/// construct [`OpenCodeClient::with_runner`]. Tests inject a fake runtime or fake-server client.
pub type RuntimeProvider = Arc<
    dyn Fn(&OpenCodeConfig, &CommandRunner) -> OpenCodeResult<Arc<dyn OpenCodeRuntime>>
        + Send
        + Sync
        + 'static,
>;

/// Successful design generation `OpenCode` session result with retained usage stats.
pub(crate) struct DesignSessionSuccess {
    pub(crate) session_id: String,
    pub(crate) summary: String,
    pub(crate) stats: crate::opencode::SessionStats,
    pub(crate) duration_ms: u64,
}

/// Failed/cancelled/timed-out design generation session retaining any observed usage stats.
pub(crate) struct DesignSessionFailure {
    pub(crate) error: OpenCodeError,
    pub(crate) stats: Option<crate::opencode::SessionStats>,
    pub(crate) session_started: bool,
}

/// Runs one design-generation `OpenCode` session through the shared bounded prompt-session
/// accumulator so cancellation, timeout, stats failure and event-cap cases preserve actual usage.
#[allow(clippy::too_many_arguments, clippy::result_large_err)]
pub(crate) async fn run_design_generation_prompt_session(
    runtime: &Arc<dyn OpenCodeRuntime>,
    model: Option<String>,
    working_directory: std::path::PathBuf,
    run_root: std::path::PathBuf,
    title: String,
    prompt: String,
    timeout: Duration,
    cancel: crate::exec::CancelToken,
    context: &crate::runtime::CommandContext,
) -> Result<DesignSessionSuccess, DesignSessionFailure> {
    let redactor = ExecRedactor::from_context(context);
    let request = session::SessionRequest {
        working_directory,
        run_root,
        title,
        prompt,
        model,
        timeout,
        source: "design.generate",
        agent: None,
        role: None,
    };
    match session::run_prompt_session(runtime, &request, cancel, context, &redactor, None).await {
        Ok(success) => Ok(DesignSessionSuccess {
            session_id: success.session_id,
            summary: success.summary,
            stats: success.stats,
            duration_ms: success.duration_ms,
        }),
        Err(failure) => Err(DesignSessionFailure {
            error: failure.error,
            stats: failure.stats,
            session_started: failure.session_id.is_some(),
        }),
    }
}

/// P2-06 command handler executing `run_task` and `merge_run` commands.
#[derive(Clone)]
pub struct AtriumExecutor {
    provider: RuntimeProvider,
    proof_uploader: Option<Arc<dyn ProofRoundUploader>>,
    attachment_fetcher: Option<Arc<dyn AttachmentFetcher>>,
}

impl std::fmt::Debug for AtriumExecutor {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("AtriumExecutor")
    }
}

impl Default for AtriumExecutor {
    fn default() -> Self {
        Self::real()
    }
}

impl AtriumExecutor {
    /// Creates an executor with an injectable runtime provider.
    #[must_use]
    pub fn new(provider: RuntimeProvider) -> Self {
        Self {
            provider,
            proof_uploader: None,
            attachment_fetcher: None,
        }
    }

    /// Overrides the proof round uploader (tests inject a fake; production builds the HTTP wire
    /// on demand from the worker configuration).
    #[must_use]
    pub fn with_proof_uploader(mut self, uploader: Arc<dyn ProofRoundUploader>) -> Self {
        self.proof_uploader = Some(uploader);
        self
    }

    /// Overrides the intake attachment fetcher (production uses HTTP; tests inject a fake).
    #[must_use]
    pub fn with_attachment_fetcher(mut self, fetcher: Arc<dyn AttachmentFetcher>) -> Self {
        self.attachment_fetcher = Some(fetcher);
        self
    }

    /// Creates the production executor using the P2-05 HTTP+SSE `OpenCodeClient` and P2-04 runner.
    #[must_use]
    pub fn real() -> Self {
        Self::new(Arc::new(|config, runner| {
            let client = OpenCodeClient::with_runner(config.clone(), runner.clone())?;
            Ok(Arc::new(client) as Arc<dyn OpenCodeRuntime>)
        }))
    }

    /// Creates the production executor with the worker's HTTP client for attachment downloads.
    #[must_use]
    pub fn real_with_config(config: &crate::config::WorkerConfig) -> Self {
        let mut executor = Self::real();
        if let Ok(fetcher) = HttpAttachmentFetcher::from_config(config) {
            executor.attachment_fetcher = Some(Arc::new(fetcher));
        }
        executor
    }

    /// Creates an executor that returns the same runtime handle for every session (tests).
    #[must_use]
    pub fn with_runtime(runtime: Arc<dyn OpenCodeRuntime>) -> Self {
        Self::new(Arc::new(move |_, _| Ok(Arc::clone(&runtime))))
    }

    /// Creates the deterministic CI/smoke fake executor (`ATRIUM_WORKER_RUNTIME=fake`).
    ///
    /// It performs no network calls and never runs the real `OpenCode` binary. The scripted agent
    /// completes immediately and the scripted reviewer emits a structured approve verdict.
    #[must_use]
    pub fn fake() -> Self {
        let builder = crate::opencode::FakeScript::success(
            "Deterministic fake runtime: task completed without invoking OpenCode.",
        );
        let reviewer = crate::opencode::FakeScript::success(
            r#"{"verdict":"approve","summary":"Deterministic fake runtime approval.","findings":[]}"#,
        );
        let runtime = crate::opencode::FakeRuntime::with_scripts(vec![builder, reviewer]);
        Self::with_runtime(Arc::new(runtime))
    }

    async fn execute(&self, context: CommandContext) -> CommandExecutionResult {
        if context.cancellation.is_cancelled() {
            return cancelled_result(&context);
        }
        match &context.command.payload {
            CommandPayload::RunTask(payload) => {
                Box::pin(run_task::execute(
                    &self.provider,
                    self.proof_uploader.clone(),
                    self.attachment_fetcher.clone(),
                    &context,
                    payload,
                ))
                .await
            }
            CommandPayload::MergeRun(payload) => {
                merge_run::execute(&self.provider, &context, payload).await
            }
            other => {
                let redactor = ExecRedactor::from_context(&context);
                let failure = ExecFailure::new(
                    FailureReason::ConfigurationFailed,
                    "unsupported_command_kind",
                    false,
                    format!(
                        "Worker executor does not implement `{}` commands.",
                        other.kind().as_str()
                    ),
                    &redactor,
                );
                events_for(&context, &redactor)
                    .signal("error", "failure", failure.event_fields())
                    .await;
                CommandExecutionResult {
                    status: atrium_contracts::worker::CommandResultStatus::Failed,
                    result: None,
                    error: Some(failure.to_command_error()),
                    usage: None,
                    artifacts: Vec::new(),
                }
            }
        }
    }
}

impl CommandHandler for AtriumExecutor {
    fn handle(&self, context: CommandContext) -> HandlerFuture<'_> {
        Box::pin(async move { self.execute(context).await })
    }
}

/// Redaction and bounded-text helper using the worker token, lease token and configured
/// `OpenCode` secrets in addition to the shared core secret patterns.
#[derive(Clone)]
pub(super) struct ExecRedactor {
    config: RedactionConfig,
}

impl ExecRedactor {
    pub(super) fn from_context(context: &CommandContext) -> Self {
        let services = context.services.as_ref();
        let mut config = RedactionConfig::default();
        config = config.with_known_secret(context.command.lease_token.clone());
        let worker_token = services.config().token().expose_secret();
        if !worker_token.is_empty() {
            config = config.with_known_secret(worker_token.to_owned());
        }
        let opencode = services.opencode_config();
        for secret in &opencode.known_secrets {
            config = config.with_known_secret(secret.expose_secret().to_owned());
        }
        if let Some(password) = &opencode.basic_auth_password {
            config = config.with_known_secret(password.expose_secret().to_owned());
        }
        for (_, value) in &opencode.process_secret_env {
            config = config.with_known_secret(value.expose_secret().to_owned());
        }
        Self { config }
    }

    pub(super) fn config(&self) -> &RedactionConfig {
        &self.config
    }

    /// Redacts then character-bounds text to `max_chars` Unicode scalar values.
    pub(super) fn text(&self, value: &str, max_chars: usize) -> String {
        let redacted = self.config.redact_text(value);
        bound_text(&redacted, max_chars)
    }

    /// Redacts a JSON value and returns a JSON object.
    pub(super) fn json(&self, value: &Value) -> Value {
        let redacted = self.config.redact_json_value(value);
        if redacted.is_object() {
            redacted
        } else {
            json!({ "value": redacted })
        }
    }
}

/// Typed executor failure used to build both `RunTaskFailure`/`MergeRunResult` evidence and the
/// outer `CommandError`.
pub(super) struct ExecFailure {
    pub(super) reason: FailureReason,
    pub(super) classification: ProtocolFailureClass,
    pub(super) code: String,
    pub(super) retryable: bool,
    pub(super) message: String,
    pub(super) diagnostics: Metadata,
}

impl ExecFailure {
    pub(super) fn new(
        reason: FailureReason,
        code: impl Into<String>,
        retryable: bool,
        message: impl Into<String>,
        redactor: &ExecRedactor,
    ) -> Self {
        let core_class = RunFailureClassifier::classify(reason, None);
        let raw_message = message.into();
        Self {
            reason,
            classification: protocol_class(core_class),
            code: bound_code(&redactor.text(&code.into(), 128)),
            retryable,
            message: redactor.text(&raw_message, 2000),
            diagnostics: Metadata::new(),
        }
    }

    pub(super) fn with_class(mut self, class: FailureClass) -> Self {
        self.classification = protocol_class(class);
        self
    }

    pub(super) fn with_feedback(mut self, feedback: Option<&str>) -> Self {
        let class = RunFailureClassifier::classify(self.reason, feedback);
        self.classification = protocol_class(class);
        self
    }

    #[allow(clippy::needless_pass_by_value)]
    pub(super) fn with_diagnostic(
        mut self,
        key: impl Into<String>,
        value: Value,
        redactor: &ExecRedactor,
    ) -> Self {
        let value = redactor.config.redact_json_value(&value);
        self.diagnostics.insert(key.into(), value);
        self
    }

    pub(super) fn to_run_task_failure(&self) -> RunTaskFailure {
        RunTaskFailure {
            reason: WireFailureReason::from(self.reason),
            classification: self.classification,
            message: self.message.clone(),
            diagnostics: self.diagnostics.clone(),
            retryable: self.retryable,
        }
    }

    pub(super) fn to_command_error(&self) -> CommandError {
        CommandError {
            code: self.code.clone(),
            classification: self.classification,
            retryable: self.retryable,
            message: self.message.clone(),
            details: self.diagnostics.clone(),
        }
    }

    pub(super) fn event_fields(&self) -> Value {
        json!({
            "code": self.code,
            "reason": self.reason.as_str(),
            "classification": self.classification.as_str(),
            "retryable": self.retryable,
            "message": self.message,
        })
    }
}

fn bound_code(code: &str) -> String {
    if code.chars().count() <= 128 {
        code.to_owned()
    } else {
        code.chars().take(128).collect()
    }
}

/// Maps core failure classes to the two-value worker protocol classification.
pub(super) fn protocol_class(class: FailureClass) -> ProtocolFailureClass {
    match class {
        FailureClass::Infrastructure | FailureClass::Configuration => {
            ProtocolFailureClass::Infrastructure
        }
        FailureClass::TaskAttributable | FailureClass::ReviewRejection => {
            ProtocolFailureClass::Task
        }
    }
}

/// Result for a command cancelled by the runtime (lease loss, revocation, shutdown or server
/// request). The runtime shell drops/substitutes no result for cancelled commands; a direct
/// caller still receives a typed `cancelled` outcome, optionally carrying accumulated usage
/// evidence through [`cancelled_result_with_payload`] without claiming success.
pub(super) fn cancelled_result(context: &CommandContext) -> CommandExecutionResult {
    let (code, message) = match context.cancellation.reason() {
        Some(CommandCancelReason::LeaseLost) => (
            "lease_lost",
            "Command was cancelled because the lease was lost.",
        ),
        Some(CommandCancelReason::ServerRequested) => {
            ("cancelled", "Command was cancelled by the server.")
        }
        Some(CommandCancelReason::Revocation) => (
            "cancelled",
            "Command was cancelled because the worker was revoked.",
        ),
        Some(CommandCancelReason::ProtocolUnsupported) => (
            "cancelled",
            "Command was cancelled because the worker protocol is unsupported.",
        ),
        Some(CommandCancelReason::Shutdown) | None => {
            ("cancelled", "Command was cancelled by worker shutdown.")
        }
    };
    CommandExecutionResult {
        status: atrium_contracts::worker::CommandResultStatus::Cancelled,
        result: None,
        error: Some(CommandError::new(
            code,
            ProtocolFailureClass::Infrastructure,
            false,
            message,
        )),
        usage: None,
        artifacts: Vec::new(),
    }
}

/// Builds a cancelled outcome that still carries accumulated usage evidence (for example token
/// and cost metadata from completed agent/reviewer phases) so cancellation never discards actual
/// consumption. The status stays `cancelled` and the caller never treats it as a success result.
pub(super) fn cancelled_result_with_payload(
    context: &CommandContext,
    result: Option<CommandResultPayload>,
    usage: Option<atrium_contracts::common::TokenUsage>,
) -> CommandExecutionResult {
    let mut outcome = cancelled_result(context);
    outcome.result = result;
    outcome.usage = usage;
    outcome
}

pub(super) fn failure_result(
    result: CommandResultPayload,
    failure: &ExecFailure,
    usage: Option<atrium_contracts::common::TokenUsage>,
) -> CommandExecutionResult {
    CommandExecutionResult {
        status: atrium_contracts::worker::CommandResultStatus::Failed,
        result: Some(result),
        error: Some(failure.to_command_error()),
        usage,
        artifacts: Vec::new(),
    }
}

pub(super) fn succeeded_result(
    result: CommandResultPayload,
    usage: Option<atrium_contracts::common::TokenUsage>,
) -> CommandExecutionResult {
    CommandExecutionResult {
        status: atrium_contracts::worker::CommandResultStatus::Succeeded,
        result: Some(result),
        error: None,
        usage,
        artifacts: Vec::new(),
    }
}

/// Event emission helper that pre-redacts and bounds payloads before handing them to [`EventSink`].
#[derive(Clone)]
pub(super) struct ExecEvents {
    sink: EventSink,
    redactor: ExecRedactor,
}

pub(super) fn events_for(context: &CommandContext, redactor: &ExecRedactor) -> ExecEvents {
    ExecEvents {
        sink: context.events.clone(),
        redactor: redactor.clone(),
    }
}

impl ExecEvents {
    pub(super) async fn started(&self, kind: &str, fields: Value) {
        let mut payload = self.redactor.json(&fields);
        if let Some(object) = payload.as_object_mut() {
            object.insert("command_kind".to_owned(), Value::String(kind.to_owned()));
        }
        self.sink
            .emit(WorkerRunEventType::RunStarted, payload)
            .await;
    }

    pub(super) async fn phase(&self, phase: &str) {
        self.sink.emit_phase(phase).await;
    }

    pub(super) async fn progress(&self, progress: f64, message: &str) {
        let message = self.redactor.text(message, 500);
        self.sink
            .emit_progress(progress, Some(message.as_str()))
            .await;
    }

    pub(super) async fn signal(&self, level: &str, signal: &str, fields: Value) {
        let fields = self.redactor.json(&fields);
        let mut payload = Map::new();
        payload.insert("level".to_owned(), Value::String(level.to_owned()));
        payload.insert("signal".to_owned(), Value::String(signal.to_owned()));
        if let Value::Object(map) = fields {
            for (key, value) in map {
                payload.entry(key).or_insert(value);
            }
        }
        self.sink
            .emit(WorkerRunEventType::RunLog, Value::Object(payload))
            .await;
    }

    pub(super) async fn log(&self, level: &str, message: impl Into<String>) {
        let raw = message.into();
        let message = self.redactor.text(&raw, 1000);
        self.sink.emit_log(level, message).await;
    }
}

/// Builds the effective per-session `OpenCode` config from the worker services.
pub(crate) fn session_runtime_config(
    context: &CommandContext,
    timeout: Duration,
    max_diagnostic_bytes: Option<usize>,
) -> OpenCodeConfig {
    let mut config = isolated_config(context.services.as_ref(), timeout, max_diagnostic_bytes);
    config
        .known_secrets
        .push(SecretValue::new(context.command.lease_token.clone()));
    config
}

pub(crate) fn isolated_config(
    services: &crate::runtime::WorkerServices,
    timeout: Duration,
    max_diagnostic_bytes: Option<usize>,
) -> OpenCodeConfig {
    let mut config = services.opencode_config().clone();
    config.prompt_timeout = timeout;
    if let Some(limit) = max_diagnostic_bytes {
        config.max_diagnostic_bytes = limit;
    }
    if config.process.is_none() {
        let process = OpenCodeProcessConfig {
            program: services
                .config()
                .opencode_bin()
                .to_string_lossy()
                .into_owned(),
            ..OpenCodeProcessConfig::default()
        };
        config.process = Some(process);
    }
    // Give every managed OpenCode process (agent and reviewer sessions) its own ephemeral
    // loopback port. Reusing a fixed port lets a lingering or concurrent server collide with the
    // next session, which surfaced as intermittent `reviewer_config_failed` blocks.
    let allocated_port = if let Some(process) = config.process.as_mut() {
        if let Some(port) = allocate_loopback_port() {
            "127.0.0.1".clone_into(&mut process.hostname);
            process.port = port;
            Some(port)
        } else {
            None
        }
    } else {
        None
    };
    if let Some(port) = allocated_port {
        config.base_url = format!("http://127.0.0.1:{port}");
    }
    // OpenCode v2.x protects its HTTP API with Basic auth and reads the password from the
    // per-process `OPENCODE_SERVER_PASSWORD` environment variable. Generate one random password per
    // session/process and pass it only through the secret-env channel (never logged).
    if config.basic_auth_password.is_none()
        && config.basic_auth_password_env.is_none()
        && let Ok(password) = generate_process_password()
    {
        config.basic_auth_password = Some(SecretValue::new(password.clone()));
        config.process_secret_env.push((
            "OPENCODE_SERVER_PASSWORD".to_owned(),
            SecretValue::new(password),
        ));
    }
    let worker_token = services.config().token().expose_secret();
    if !worker_token.is_empty() {
        config
            .known_secrets
            .push(SecretValue::new(worker_token.to_owned()));
    }
    config
}

pub(crate) fn allocate_loopback_port() -> Option<u16> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).ok()?;
    listener.local_addr().ok().map(|address| address.port())
}

pub(crate) fn generate_process_password() -> Result<String, ()> {
    use std::fmt::Write as _;
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| ())?;
    let mut password = String::with_capacity(3 + 64);
    password.push_str("oc_");
    for byte in bytes {
        let _ = write!(password, "{byte:02x}");
    }
    Ok(password)
}

pub(super) fn create_runtime(
    provider: &RuntimeProvider,
    context: &CommandContext,
    directory: &std::path::Path,
    timeout: Duration,
    redactor: &ExecRedactor,
    stage: &str,
    max_diagnostic_bytes: Option<usize>,
) -> Result<Arc<dyn OpenCodeRuntime>, OpenCodeError> {
    let mut config = session_runtime_config(context, timeout, max_diagnostic_bytes);
    config.modulator = crate::opencode::Activation::for_command(context, stage);
    if config.modulator.is_some()
        && crate::opencode::modulator::configuration_conflict(&config, directory)
    {
        config.modulator = None;
        context.events.try_modulator(&json!({
            "level":"info",
            "signal":"agent.modulator_skipped",
            "reason":"project_configuration",
            "message":"Modulator disabled to preserve project or explicit OpenCode configuration, permissions and plugins."
        }));
    }
    provider(&config, context.services.runner()).map_err(|error| {
        let message = redactor.text(error.message(), 512);
        match error {
            OpenCodeError::Config { .. } => OpenCodeError::config(message),
            OpenCodeError::ModelUnavailable { model, .. } => {
                OpenCodeError::model_unavailable(model, message)
            }
            OpenCodeError::ModelSubstitution {
                requested, actual, ..
            } => OpenCodeError::model_substitution(requested, actual, message),
            OpenCodeError::ModelIdentitySubstitution {
                requested, actual, ..
            } => OpenCodeError::model_identity_substitution(requested, actual, message),
            OpenCodeError::ModelIdentityMissing { .. } => {
                OpenCodeError::model_identity_missing(message)
            }
            OpenCodeError::ModelIdentityInvalid { .. } => {
                OpenCodeError::model_identity_invalid(message)
            }
            OpenCodeError::Offline { operation, .. } => OpenCodeError::offline(operation, message),
            OpenCodeError::HttpStatus {
                operation, status, ..
            } => OpenCodeError::http_status(operation, status, message),
            OpenCodeError::Protocol { operation, .. } => {
                OpenCodeError::protocol(operation, message)
            }
            OpenCodeError::VersionMismatch { expected, .. } => {
                OpenCodeError::version_mismatch(expected, message)
            }
            OpenCodeError::Timeout { stage: s, .. } => {
                OpenCodeError::timeout(if s.is_empty() { stage } else { &s }, timeout)
            }
            OpenCodeError::Cancelled { stage: s } => OpenCodeError::cancelled(s),
            OpenCodeError::Interrupted { .. } => OpenCodeError::interrupted(message),
            OpenCodeError::AgentFailed { code, .. } => OpenCodeError::agent_failed(code, message),
        }
    })
}

/// Maps a typed `OpenCode` adapter error to executor failure evidence.
pub(super) fn open_code_failure(
    error: &OpenCodeError,
    redactor: &ExecRedactor,
    stage: &str,
) -> ExecFailure {
    let reason = error.failure_reason();
    let mut failure = ExecFailure::new(
        reason,
        error.code(),
        error.retryable(),
        format!("OpenCode {stage} failed: {}", error.detail()),
        redactor,
    )
    .with_class(error.failure_class());
    failure = failure.with_diagnostic("stage", json!(stage), redactor);
    if let OpenCodeError::Timeout {
        stage: timeout_stage,
        timeout_ms,
    } = error
    {
        failure = failure.with_diagnostic("timeout_stage", json!(timeout_stage), redactor);
        failure = failure.with_diagnostic("timeout_ms", json!(timeout_ms), redactor);
    }
    if let OpenCodeError::AgentFailed { code, message } = error {
        if let Some(code) = code {
            failure = failure.with_diagnostic("opencode_error_code", json!(code), redactor);
        }
        if let Some(configuration_code) = configuration_agent_error_code(code.as_deref(), message) {
            failure = failure.with_diagnostic(
                "configuration_error_code",
                json!(configuration_code),
                redactor,
            );
        }
    }
    if error.is_provider_auth_failure() {
        failure = failure.with_diagnostic("provider_auth_required", json!(true), redactor);
    }
    failure
}

/// Creates an isolated run-scoped directory under the configured worker tmp root.
pub(super) fn prepare_run_dir(
    context: &CommandContext,
    label: &str,
    redactor: &ExecRedactor,
) -> Result<std::path::PathBuf, ExecFailure> {
    let tmp_root = context.services.config().tmp_root();
    let root = tmp_root
        .canonicalize()
        .map_err(|error| io_failure("resolve worker tmp root", &error.to_string(), redactor))?;
    let run_id = context
        .command
        .run_id
        .map_or_else(|| "unknown-run".to_owned(), |id| id.to_string());
    let directory = root.join("executor").join(format!("{label}-{run_id}"));
    std::fs::create_dir_all(&directory).map_err(|error| {
        io_failure(
            "create isolated run directory",
            &error.to_string(),
            redactor,
        )
    })?;
    let canonical = directory.canonicalize().map_err(|error| {
        io_failure(
            "canonicalize isolated run directory",
            &error.to_string(),
            redactor,
        )
    })?;
    if !canonical.starts_with(&root) || !canonical.is_dir() {
        return Err(ExecFailure::new(
            FailureReason::ArtifactIoFailed,
            "run_directory_escape",
            false,
            "Isolated run directory escaped the worker tmp root.",
            redactor,
        ));
    }
    Ok(canonical)
}

pub(super) fn io_failure(operation: &str, message: &str, redactor: &ExecRedactor) -> ExecFailure {
    ExecFailure::new(
        FailureReason::ArtifactIoFailed,
        "artifact_io_failed",
        false,
        format!("{operation} failed: {message}"),
        redactor,
    )
}

pub(super) fn remove_run_dir(directory: &std::path::Path) {
    let _ = std::fs::remove_dir_all(directory);
}

#[cfg(test)]
mod tests {
    #[test]
    fn allocates_ephemeral_loopback_port() {
        let port = super::allocate_loopback_port().expect("ephemeral loopback port");
        assert!(port > 0);
        assert!(std::net::TcpListener::bind(("127.0.0.1", port)).is_ok());
    }
}

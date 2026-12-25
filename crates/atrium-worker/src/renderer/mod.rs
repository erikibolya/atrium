//! Worker renderer bridge for `design.render` commands (P4-02).
//!
//! [`RendererDispatchHandler`] wraps the P2-06 command executor: `design.render` payloads are
//! validated, translated into a renderer protocol v1 request, executed through the
//! `atrium-renderer` orchestrator inside the configured sandbox, streamed as bounded progress/log
//! events, uploaded through the lease-bound [`RenderArtifactUploader`] callback and returned as a
//! CONTRACTS §6.2 `DesignRenderResult` (`manifest`/`artifacts`/`adapter_versions`/`warnings`).
//! Other command kinds delegate to the wrapped executor (`run_task`/`merge_run`).
//!
//! Lease loss/cancellation (the runtime `Cancellation` token) sets the orchestrator cancel flag,
//! which kills the adapter process tree and suppresses further uploads; the runtime does not
//! submit a result for a cancelled command.

pub mod upload;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use atrium_contracts::common::Metadata;
use atrium_contracts::domain::ProtocolFailureClass;
use atrium_contracts::ids::RenderRequestId;
use atrium_contracts::renderer::{
    DEFAULT_RENDER_OUTPUT_DIR, RENDERER_PROTOCOL_VERSION, RenderAction, RenderArtifactKind,
    RenderLimits, RenderProject, RenderRequest, RendererAdapter, RendererError,
    RendererRegistration,
};
use atrium_contracts::validation::Validate as _;
use atrium_contracts::worker::{
    AdapterVersionInfo, CommandError, CommandPayload, CommandResultPayload, CommandResultStatus,
    DesignRenderCommandPayload, DesignRenderResult, SandboxMode, WorkerArtifactRef,
    WorkerRunEventType,
};
use atrium_core::redaction::{RedactionConfig, bound_text};
use atrium_core::renderer::{RendererErrorKind, VersionConstraint, validate_error_classification};
use atrium_renderer::registry::{
    RendererRegistry, adapter_executable_label, executable_exists, find_adapter_executable,
};

use atrium_renderer::sandbox::{probe_sandbox_capabilities, sandbox_config_from_lookup};
use atrium_renderer::{
    Orchestrator, OrchestratorConfig, OrchestratorError, RenderCancelFlag, RenderEvent,
    RenderInvocation, RenderOutcome,
};
use serde_json::json;
use tokio::sync::mpsc;

use crate::config::WorkerConfig;
use crate::protocol::timestamp_now;
use crate::runtime::{CommandContext, CommandExecutionResult, CommandHandler, HandlerFuture};

use self::upload::{
    HttpRenderArtifactUploader, RenderArtifactUploadRequest, RenderArtifactUploader,
};

/// Environment variable overriding the first-party `static-html` adapter executable path.
pub const STATIC_HTML_BIN_ENV: &str = "ATRIUM_RENDERER_STATIC_HTML_BIN";
/// Environment variable selecting an adapter semver constraint (default `any`).
pub const RENDERER_ADAPTER_VERSION_ENV: &str = "ATRIUM_RENDERER_ADAPTER_VERSION";
/// Maximum number of adapter log/progress events forwarded to the run event stream.
pub const MAX_FORWARDED_RENDER_EVENTS: usize = 200;

/// Renderer service owning the orchestrator, adapter registry and artifact uploader callback.
pub struct RendererService {
    orchestrator: Orchestrator,
    uploader: Arc<dyn RenderArtifactUploader>,
    adapter_version_constraint: String,
    sandbox_modes: Vec<SandboxMode>,
    configured_sandbox_available: bool,
}

impl std::fmt::Debug for RendererService {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RendererService")
            .field("registrations", &self.registrations())
            .field("sandbox_modes", &self.sandbox_modes())
            .finish_non_exhaustive()
    }
}

impl RendererService {
    /// Builds a service from worker configuration and process environment variables.
    ///
    /// # Errors
    ///
    /// Returns a fixed configuration error when the workspace root/sandbox/adapter configuration
    /// is invalid (never includes host paths or secrets).
    pub fn from_worker_config(
        worker: &WorkerConfig,
        uploader: Arc<dyn RenderArtifactUploader>,
    ) -> Result<Self, String> {
        Self::from_lookup(worker, uploader, |name| std::env::var(name).ok())
    }

    /// Builds a service from an explicit environment lookup (tests/embedding).
    ///
    /// # Errors
    ///
    /// Returns a fixed configuration error when the workspace root/sandbox/adapter configuration
    /// is invalid.
    pub fn from_lookup<F>(
        worker: &WorkerConfig,
        uploader: Arc<dyn RenderArtifactUploader>,
        lookup: F,
    ) -> Result<Self, String>
    where
        F: Fn(&str) -> Option<String>,
    {
        let workspace_root = worker.tmp_root().join("renderer");
        std::fs::create_dir_all(&workspace_root)
            .map_err(|_| "failed to create the renderer workspace root".to_owned())?;
        let toolchain_paths = worker.toolchain_path().to_vec();
        let git_program = resolve_git_program(&toolchain_paths);
        let sandbox = sandbox_config_from_lookup(&lookup, toolchain_paths.clone())?;
        let mut config = OrchestratorConfig::new(workspace_root, git_program);
        config.sandbox = sandbox;
        let version_constraint = lookup(RENDERER_ADAPTER_VERSION_ENV)
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "any".to_owned());
        if VersionConstraint::parse(&version_constraint).is_err() {
            return Err(format!(
                "{RENDERER_ADAPTER_VERSION_ENV} is not a valid version constraint"
            ));
        }
        let mut registry = RendererRegistry::new();
        if let Some(program) = resolve_static_html_program(&toolchain_paths, &lookup)? {
            registry = RendererRegistry::with_static_html(program)
                .map_err(|_| "static-html adapter descriptor is invalid".to_owned())?;
        }
        Self::build(registry, config, uploader, version_constraint)
    }

    /// Builds a service with an explicit registry/orchestrator configuration (tests/embedding).
    ///
    /// # Errors
    ///
    /// Returns a fixed error when the sanitizer policy or configuration is invalid.
    pub fn custom(
        registry: RendererRegistry,
        config: OrchestratorConfig,
        uploader: Arc<dyn RenderArtifactUploader>,
        adapter_version_constraint: impl Into<String>,
    ) -> Result<Self, String> {
        Self::build(
            registry,
            config,
            uploader,
            adapter_version_constraint.into(),
        )
    }

    fn build(
        registry: RendererRegistry,
        config: OrchestratorConfig,
        uploader: Arc<dyn RenderArtifactUploader>,
        adapter_version_constraint: String,
    ) -> Result<Self, String> {
        let orchestrator = Orchestrator::new(registry, config)?;
        // Use the same startup probe for both registration fields. A packaged binary
        // alone cannot run design.render if the container denies namespace creation.
        let sandbox = &orchestrator.config().sandbox;
        let available = probe_sandbox_capabilities(sandbox).available_mode_names();
        let configured_sandbox_available = available.contains(&sandbox.mode.as_str());
        let sandbox_modes = available
            .into_iter()
            .filter_map(|name| match name {
                "bubblewrap" => Some(SandboxMode::Bubblewrap),
                "docker" => Some(SandboxMode::Docker),
                "process" => Some(SandboxMode::Process),
                _ => None,
            })
            .collect();
        Ok(Self {
            orchestrator,
            uploader,
            adapter_version_constraint,
            sandbox_modes,
            configured_sandbox_available,
        })
    }

    /// Registered adapter descriptors for worker capabilities/version reporting.
    #[must_use]
    pub fn registrations(&self) -> Vec<RendererRegistration> {
        if !self.configured_sandbox_available {
            return Vec::new();
        }
        self.orchestrator.registry().registrations()
    }

    /// Honestly probed sandbox modes available on this host for worker registration.
    #[must_use]
    pub fn sandbox_modes(&self) -> Vec<SandboxMode> {
        self.sandbox_modes.clone()
    }

    /// Orchestrator configuration (for diagnostics/tests).
    #[must_use]
    pub fn orchestrator(&self) -> &Orchestrator {
        &self.orchestrator
    }
}

/// Command handler wrapping the P2-06 executor with the `design.render` worker bridge.
pub struct RendererDispatchHandler {
    inner: Arc<dyn CommandHandler>,
    service: Arc<RendererService>,
}

impl std::fmt::Debug for RendererDispatchHandler {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RendererDispatchHandler")
            .field("service", &self.service)
            .finish_non_exhaustive()
    }
}

impl RendererDispatchHandler {
    /// Creates a dispatch handler from a wrapped executor and explicit renderer service.
    #[must_use]
    pub fn new(inner: Arc<dyn CommandHandler>, service: Arc<RendererService>) -> Self {
        Self { inner, service }
    }

    /// Creates a dispatch handler using worker configuration and environment lookup.
    ///
    /// # Errors
    ///
    /// Returns a fixed configuration error message.
    pub fn from_worker_config(
        worker: &WorkerConfig,
        inner: Arc<dyn CommandHandler>,
        uploader: Arc<dyn RenderArtifactUploader>,
    ) -> Result<Self, String> {
        let service = RendererService::from_worker_config(worker, uploader)?;
        Ok(Self::new(inner, Arc::new(service)))
    }

    /// Creates a dispatch handler using an explicit environment lookup.
    ///
    /// # Errors
    ///
    /// Returns a fixed configuration error message.
    pub fn from_lookup<F>(
        worker: &WorkerConfig,
        inner: Arc<dyn CommandHandler>,
        uploader: Arc<dyn RenderArtifactUploader>,
        lookup: F,
    ) -> Result<Self, String>
    where
        F: Fn(&str) -> Option<String>,
    {
        let service = RendererService::from_lookup(worker, uploader, lookup)?;
        Ok(Self::new(inner, Arc::new(service)))
    }

    /// Creates a handler wired to the lease-bound HTTP artifact uploader from worker config.
    ///
    /// # Errors
    ///
    /// Returns a fixed configuration error message when the renderer or uploader configuration is
    /// invalid.
    pub fn real_from_env(
        worker: &WorkerConfig,
        inner: Arc<dyn CommandHandler>,
    ) -> Result<Self, String> {
        let uploader =
            HttpRenderArtifactUploader::from_config(worker).map_err(|error| error.message)?;
        Self::from_worker_config(worker, inner, Arc::new(uploader))
    }

    /// Registered adapter descriptors for worker capabilities.
    #[must_use]
    pub fn registrations(&self) -> Vec<RendererRegistration> {
        self.service.registrations()
    }

    /// Available sandbox modes for worker capabilities.
    #[must_use]
    pub fn sandbox_modes(&self) -> Vec<SandboxMode> {
        self.service.sandbox_modes()
    }

    #[allow(clippy::too_many_lines)]
    async fn handle_design_render(
        &self,
        context: CommandContext,
        payload: DesignRenderCommandPayload,
    ) -> CommandExecutionResult {
        if context.cancellation.is_cancelled() {
            return cancelled_result(self, &context, "render cancelled before start").await;
        }
        if let Err(issues) = payload.validate() {
            let mut error = CommandError::new(
                "config_invalid",
                ProtocolFailureClass::Task,
                false,
                "design.render payload failed validation.",
            );
            error
                .details
                .insert("issue_count".to_owned(), json!(issues.len()));
            emit_failure_log(&context, "config_invalid").await;
            return CommandExecutionResult::failed(error);
        }
        // design.generate has its own static verifier. Only explicit design.render
        // commands require a registered executable for the requested adapter.
        if !self
            .service
            .orchestrator
            .registry()
            .registrations()
            .iter()
            .any(|adapter| {
                adapter.name == payload.adapter
                    && adapter
                        .protocol_versions
                        .contains(&RENDERER_PROTOCOL_VERSION)
            })
        {
            emit_failure_log(&context, "renderer_stale_build").await;
            return CommandExecutionResult::failed(CommandError::new(
                "renderer_stale_build",
                ProtocolFailureClass::Infrastructure,
                true,
                format!(
                    "design.render requires {} protocol v{RENDERER_PROTOCOL_VERSION}. \
                     No compatible adapter is registered on this worker. \
                     Check the renderer executable and worker registration before retrying.",
                    adapter_wire_name(payload.adapter)
                ),
            ));
        }
        let source_commit = payload
            .source_commit
            .clone()
            .or_else(|| payload.source_ref.clone())
            .unwrap_or_default();
        let request_id = match payload.request_id {
            Some(request_id) => request_id,
            None => match generate_render_request_id() {
                Ok(request_id) => request_id,
                Err(()) => {
                    return CommandExecutionResult::failed(CommandError::new(
                        "protocol_error",
                        ProtocolFailureClass::Infrastructure,
                        false,
                        "Failed to generate a render request id.",
                    ));
                }
            },
        };
        let request = RenderRequest {
            protocol_version: RENDERER_PROTOCOL_VERSION,
            request_id,
            action: RenderAction::Render,
            adapter: payload.adapter,
            adapter_config: payload.adapter_config.clone(),
            project: RenderProject {
                project_id: context.command.project_id,
                source_dir: ".".to_owned(),
                source_commit,
            },
            output_dir: DEFAULT_RENDER_OUTPUT_DIR.to_owned(),
            variants: payload.variants.clone(),
            limits: payload.limits.clone(),
        };
        let Ok(repo_path) = context
            .services
            .worktree()
            .base_repo_path(&context.command.project_id.to_string())
        else {
            emit_failure_log(&context, "artifact_io_failed").await;
            return CommandExecutionResult::failed(CommandError::new(
                "artifact_io_failed",
                ProtocolFailureClass::Infrastructure,
                false,
                "Project source repository is unavailable for rendering.",
            ));
        };

        let Some(_build_permit) = context.acquire_build_slot().await else {
            return cancelled_result(
                self,
                &context,
                "render cancelled while waiting for build slot",
            )
            .await;
        };
        if !context.services.disk_allows_build() {
            return CommandExecutionResult::failed(CommandError::new(
                "artifact_io_failed",
                ProtocolFailureClass::Infrastructure,
                true,
                "Render deferred: disk space is low or unavailable.",
            ));
        }
        context.events.emit_phase("render").await;
        context
            .events
            .emit_log(
                "info",
                format!(
                    "render started adapter={} variants={}",
                    adapter_wire_name(payload.adapter),
                    payload.variants.len()
                ),
            )
            .await;

        let cancel_flag = RenderCancelFlag::new();
        let cancellation = context.cancellation.clone();
        let flag_for_watch = cancel_flag.clone();
        let watcher = tokio::spawn(async move {
            cancellation.cancelled().await;
            flag_for_watch.cancel();
        });

        let (event_tx, mut event_rx) = mpsc::unbounded_channel::<RenderEvent>();
        let forward_events = context.events.clone();
        let mut forwarder = tokio::spawn(async move {
            let mut forwarded = 0usize;
            let mut last_phase: Option<String> = None;
            while let Some(event) = event_rx.recv().await {
                if forwarded >= MAX_FORWARDED_RENDER_EVENTS {
                    continue;
                }
                forwarded += 1;
                match event {
                    RenderEvent::Log { level, message } => {
                        let level_name = match level {
                            atrium_contracts::renderer::LogLevel::Info => "info",
                            atrium_contracts::renderer::LogLevel::Warn => "warn",
                            atrium_contracts::renderer::LogLevel::Error => "error",
                        };
                        forward_events.emit_log(level_name, message).await;
                    }
                    RenderEvent::Progress { phase, percent } => {
                        let phase_name = phase_wire_name(phase);
                        if last_phase.as_deref() != Some(phase_name) {
                            last_phase = Some(phase_name.to_owned());
                            forward_events.emit_phase(phase_name).await;
                        }
                        let fraction = if percent.is_finite() {
                            (percent / 100.0).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        forward_events.emit_progress(fraction, None).await;
                    }
                }
            }
        });

        let mut known_secrets = vec![
            context.command.lease_token.clone(),
            context.services.config().token().expose_secret().to_owned(),
        ];
        let opencode = context.services.opencode_config();
        for secret in &opencode.known_secrets {
            known_secrets.push(secret.expose_secret().to_owned());
        }
        let invocation = RenderInvocation::new(request, repo_path)
            .with_adapter_version_constraint(self.service.adapter_version_constraint.clone())
            .with_cancel(cancel_flag)
            .with_known_secrets(known_secrets)
            .with_events(event_tx);
        let run_result = self.service.orchestrator.run(invocation).await;
        watcher.abort();
        let forward_timeout =
            tokio::time::timeout(Duration::from_millis(800), &mut forwarder).await;
        if forward_timeout.is_err() {
            forwarder.abort();
        }

        match run_result {
            Err(OrchestratorError::Cancelled) => {
                emit_failure_log(&context, "cancelled").await;
                cancelled_result(self, &context, "render cancelled").await
            }
            Err(OrchestratorError::Renderer(error)) => {
                let command_error = command_error_from_renderer(&error, &context);
                emit_failure_log(&context, &command_error.code).await;
                CommandExecutionResult::failed(command_error)
            }
            Ok(outcome) => {
                if context.cancellation.is_cancelled() {
                    return cancelled_result(self, &context, "render cancelled before upload")
                        .await;
                }
                self.finish_success(&context, &payload, outcome).await
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    async fn finish_success(
        &self,
        context: &CommandContext,
        payload: &DesignRenderCommandPayload,
        outcome: RenderOutcome,
    ) -> CommandExecutionResult {
        let mut refs: Vec<WorkerArtifactRef> = Vec::with_capacity(outcome.artifacts.len());
        for artifact in &outcome.artifacts {
            if context.cancellation.is_cancelled() {
                return cancelled_result(self, context, "render cancelled during upload").await;
            }
            let upload_path = format!("{}/{}", payload.output_prefix, artifact.artifact.path);
            if atrium_core::renderer::validate_relative_posix_path(&upload_path, false).is_err() {
                return CommandExecutionResult::failed(CommandError::new(
                    "artifact_io_failed",
                    ProtocolFailureClass::Infrastructure,
                    false,
                    "Render artifact upload path is invalid.",
                ));
            }
            let request = RenderArtifactUploadRequest {
                project_id: context.command.project_id,
                command_id: context.command.command_id,
                lease_id: context.command.lease_id,
                lease_token: context.command.lease_token.clone(),
                output_prefix: payload.output_prefix.clone(),
                artifact_path: artifact.artifact.path.clone(),
                upload_path: upload_path.clone(),
                kind: artifact.artifact.kind,
                mime: artifact.artifact.mime.clone(),
                sha256: artifact.artifact.sha256.to_string(),
                size_bytes: artifact.artifact.size_bytes,
                variant_id: artifact.artifact.variant_id.clone(),
                file_path: artifact.file_path.clone(),
            };
            let upload_future = self.service.uploader.upload_artifact(request);
            tokio::pin!(upload_future);
            let uploaded = tokio::select! {
                biased;
                () = context.cancellation.cancelled() => {
                    return cancelled_result(self, context, "render cancelled during upload").await;
                }
                result = &mut upload_future => result,
            };
            match uploaded {
                Ok(receipt) => {
                    if receipt.artifact.sha256.as_str() != artifact.artifact.sha256.as_str()
                        || receipt.artifact.size_bytes != artifact.artifact.size_bytes
                    {
                        return CommandExecutionResult::failed(CommandError::new(
                            "artifact_io_failed",
                            ProtocolFailureClass::Infrastructure,
                            false,
                            "Artifact upload receipt does not match the verified artifact.",
                        ));
                    }
                    let receipt_path = if receipt.artifact.path.is_empty() {
                        upload_path
                    } else {
                        receipt.artifact.path
                    };
                    let worker_ref = WorkerArtifactRef {
                        kind: artifact_kind_wire(artifact.artifact.kind).to_owned(),
                        path: receipt_path,
                        sha256: artifact.artifact.sha256.clone(),
                        size_bytes: artifact.artifact.size_bytes,
                        mime: artifact.artifact.mime.clone(),
                    };
                    context
                        .events
                        .emit(
                            WorkerRunEventType::RunArtifactDeclared,
                            json!({
                                "kind": worker_ref.kind,
                                "path": worker_ref.path,
                                "sha256": worker_ref.sha256.as_str(),
                                "size_bytes": worker_ref.size_bytes,
                                "mime": worker_ref.mime,
                            }),
                        )
                        .await;
                    refs.push(worker_ref);
                }
                Err(error) => {
                    let safe_message = bound_text(
                        &RedactionConfig::default().redact_text(&error.message),
                        1000,
                    );
                    let mut command_error = CommandError::new(
                        "artifact_io_failed",
                        ProtocolFailureClass::Infrastructure,
                        error.retryable,
                        if safe_message.trim().is_empty() {
                            "Failed to upload render artifact.".to_owned()
                        } else {
                            safe_message
                        },
                    );
                    command_error
                        .details
                        .insert("artifact_path".to_owned(), json!(artifact.artifact.path));
                    context
                        .events
                        .emit_log("warn", "render artifact upload failed")
                        .await;
                    return CommandExecutionResult::failed(command_error);
                }
            }
        }
        if context.cancellation.is_cancelled() {
            return cancelled_result(self, context, "render cancelled before result").await;
        }
        let warnings = outcome.warnings.clone();
        let adapter_version = AdapterVersionInfo {
            name: outcome.adapter,
            adapter_version: outcome.adapter_version.clone(),
            protocol_version: outcome.protocol_version,
        };
        context
            .events
            .emit_log(
                "info",
                format!(
                    "render completed adapter={} artifacts={}",
                    adapter_wire_name(outcome.adapter),
                    refs.len()
                ),
            )
            .await;
        let result = DesignRenderResult {
            manifest: outcome.manifest,
            artifacts: refs.clone(),
            adapter_versions: vec![adapter_version],
            warnings,
        };
        CommandExecutionResult {
            status: CommandResultStatus::Succeeded,
            result: Some(CommandResultPayload::DesignRender(result)),
            error: None,
            usage: None,
            artifacts: refs,
        }
    }
}

impl CommandHandler for RendererDispatchHandler {
    fn handle(&self, context: CommandContext) -> HandlerFuture<'_> {
        Box::pin(async move {
            match &context.command.payload {
                CommandPayload::DesignRender(payload) => {
                    let payload = payload.clone();
                    self.handle_design_render(context, payload).await
                }
                _ => self.inner.handle(context).await,
            }
        })
    }
}

async fn cancelled_result(
    _handler: &RendererDispatchHandler,
    context: &CommandContext,
    message: &str,
) -> CommandExecutionResult {
    context
        .events
        .emit_log("warn", bound_text(message, 200))
        .await;
    CommandExecutionResult::cancelled(Some(CommandError::new(
        "cancelled",
        ProtocolFailureClass::Infrastructure,
        true,
        "Render was cancelled before completion.",
    )))
}

async fn emit_failure_log(context: &CommandContext, code: &str) {
    let safe = bound_text(&RedactionConfig::default().redact_text(code), 128);
    context
        .events
        .emit_log("warn", format!("render failed: {safe}"))
        .await;
}

fn command_error_from_renderer(error: &RendererError, context: &CommandContext) -> CommandError {
    let mut code = error.code.as_str().to_owned();
    let mut classification = error.classification;
    if let Some(kind) = RendererErrorKind::parse(&code) {
        let proposed = match classification {
            ProtocolFailureClass::Infrastructure => {
                atrium_core::renderer::RendererFailureClass::Infrastructure
            }
            ProtocolFailureClass::Task => atrium_core::renderer::RendererFailureClass::Task,
        };
        if validate_error_classification(kind, proposed).is_err() {
            "protocol_error".clone_into(&mut code);
            classification = ProtocolFailureClass::Infrastructure;
        }
    }
    if !matches!(classification, ProtocolFailureClass::Task) {
        classification = ProtocolFailureClass::Infrastructure;
    }
    let redactor = RedactionConfig::default()
        .with_known_secret(context.command.lease_token.clone())
        .with_known_secret(context.services.config().token().expose_secret().to_owned());
    let message = redactor.redact_text(&error.message);
    let message = bound_text(&message, 2000);
    let mut command_error = CommandError::new(
        code,
        classification,
        error.retryable,
        if message.trim().is_empty() {
            "Renderer adapter reported an error.".to_owned()
        } else {
            message
        },
    );
    let redacted_details =
        redactor.redact_json_value(&serde_json::Value::Object(error.details.clone()));
    if let serde_json::Value::Object(map) = redacted_details {
        command_error.details = map;
    }
    command_error
}

fn adapter_wire_name(adapter: RendererAdapter) -> &'static str {
    atrium_renderer::registry::adapter_name(adapter)
}

fn phase_wire_name(phase: atrium_contracts::renderer::RenderPhase) -> &'static str {
    match phase {
        atrium_contracts::renderer::RenderPhase::Validate => "render.validate",
        atrium_contracts::renderer::RenderPhase::Build => "render.build",
        atrium_contracts::renderer::RenderPhase::Serve => "render.serve",
        atrium_contracts::renderer::RenderPhase::Render => "render.render",
        atrium_contracts::renderer::RenderPhase::Capture => "render.capture",
        atrium_contracts::renderer::RenderPhase::Normalize => "render.normalize",
    }
}

pub(super) fn artifact_kind_wire(kind: RenderArtifactKind) -> &'static str {
    match kind {
        RenderArtifactKind::Screenshot => "screenshot",
        RenderArtifactKind::PreviewHtml => "preview_html",
        RenderArtifactKind::Pdf => "pdf",
        RenderArtifactKind::Css => "css",
        RenderArtifactKind::Asset => "asset",
        RenderArtifactKind::Log => "log",
        RenderArtifactKind::Metadata => "metadata",
    }
}

fn generate_render_request_id() -> Result<RenderRequestId, ()> {
    let millis = timestamp_now().unix_millis().max(0).cast_unsigned();
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| ())?;
    let timestamp_bytes = (millis & 0x0000_FFFF_FFFF_FFFF).to_be_bytes();
    bytes[..6].copy_from_slice(&timestamp_bytes[2..8]);
    bytes[6] = (bytes[6] & 0x0F) | 0x70;
    bytes[8] = (bytes[8] & 0x3F) | 0x80;
    let text = format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5],
        bytes[6],
        bytes[7],
        bytes[8],
        bytes[9],
        bytes[10],
        bytes[11],
        bytes[12],
        bytes[13],
        bytes[14],
        bytes[15]
    );
    RenderRequestId::parse(&text).map_err(|_| ())
}

fn resolve_git_program(toolchain_paths: &[PathBuf]) -> PathBuf {
    let names: &[&str] = if cfg!(windows) {
        &["git.exe", "git"]
    } else {
        &["git"]
    };
    for dir in toolchain_paths {
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    PathBuf::from("git")
}

fn resolve_static_html_program<F>(
    toolchain_paths: &[PathBuf],
    lookup: &F,
) -> Result<Option<PathBuf>, String>
where
    F: Fn(&str) -> Option<String>,
{
    if let Some(raw) = lookup(STATIC_HTML_BIN_ENV)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
    {
        let path = PathBuf::from(raw);
        if executable_exists(&path) {
            return Ok(Some(path));
        }
        return Err(format!(
            "{STATIC_HTML_BIN_ENV} points to an unavailable executable"
        ));
    }
    let mut dirs = Vec::new();
    if let Ok(current) = std::env::current_exe()
        && let Some(parent) = current.parent()
    {
        dirs.push(parent.to_path_buf());
    }
    dirs.extend(toolchain_paths.iter().cloned());
    // The protocol uses "static-html"; the packaged binary has a prefix.
    let program =
        find_adapter_executable(&dirs, adapter_executable_label(RendererAdapter::StaticHtml));
    Ok(program)
}

/// Helper for tests and embedding: builds a render request with no adapter config.
#[must_use]
pub fn minimal_render_request(
    request_id: RenderRequestId,
    project_id: atrium_contracts::ids::ProjectId,
    adapter: RendererAdapter,
    source_commit: impl Into<String>,
    variants: Vec<atrium_contracts::renderer::RenderVariantRequest>,
) -> RenderRequest {
    RenderRequest {
        protocol_version: RENDERER_PROTOCOL_VERSION,
        request_id,
        action: RenderAction::Render,
        adapter,
        adapter_config: Metadata::new(),
        project: RenderProject {
            project_id,
            source_dir: ".".to_owned(),
            source_commit: source_commit.into(),
        },
        output_dir: DEFAULT_RENDER_OUTPUT_DIR.to_owned(),
        variants,
        limits: RenderLimits::default(),
    }
}

/// Unused helper retained for API clarity in tests (`Path` import).
#[allow(dead_code)]
fn _path_marker(_path: &Path) {}

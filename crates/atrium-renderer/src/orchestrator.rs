//! Renderer orchestrator: request validation, adapter selection, sandboxed source snapshot,
//! protocol execution, manifest/output verification, sanitization and artifact collection.

use std::path::PathBuf;
use std::time::Duration;

use atrium_contracts::renderer::{
    AdapterMessage, LogLevel, RENDERER_PROTOCOL_VERSION, RenderManifest, RenderNetworkPolicy,
    RenderPhase, RenderRequest, RendererAdapter, RendererError, RendererErrorCode,
    RendererSanitizerPolicy,
};
use atrium_contracts::validation::Validate as _;
use atrium_core::renderer::{
    AdapterSelectionError, RendererErrorKind, RendererLimitCaps, validate_render_limits,
};
use tokio::sync::mpsc;

use crate::limits::{default_limit_caps, to_core_limits};
use crate::manifest::{CollectedArtifact, verify_and_sanitize_outputs};
use crate::protocol::{AdapterStreamEvent, ProtocolError, RenderCancelFlag, run_adapter_protocol};
use crate::redact::DiagnosticsRedactor;
use crate::registry::RendererRegistry;
use crate::sandbox::{SandboxConfig, SandboxError, build_sandbox_launch};
use crate::snapshot::{SnapshotError, SnapshotOptions, prepare_source_snapshot};
use crate::workspace::RenderWorkspace;

/// Default snapshot byte cap.
const DEFAULT_SNAPSHOT_MAX_BYTES: u64 = 256 * 1024 * 1024;
/// Default snapshot file count cap.
const DEFAULT_SNAPSHOT_MAX_FILES: usize = 20_000;
/// Default snapshot timeout.
const DEFAULT_SNAPSHOT_TIMEOUT: Duration = Duration::from_secs(120);

/// Orchestrator configuration.
#[derive(Debug, Clone)]
pub struct OrchestratorConfig {
    /// Existing worker-controlled root under which fresh render workspaces are created.
    pub workspace_root: PathBuf,
    /// Git executable used for sanitized source snapshots.
    pub git_program: PathBuf,
    /// Sandbox configuration (mode, toolchains, cache mounts, network policy).
    pub sandbox: SandboxConfig,
    /// Server-side caps bounding adapter-requested limits.
    pub limit_caps: RendererLimitCaps,
    /// Sanitizer allowlist policy for HTML/CSS/SVG artifacts.
    pub sanitizer_policy: RendererSanitizerPolicy,
    /// Maximum snapshot bytes extracted from git archive.
    pub snapshot_max_bytes: u64,
    /// Maximum snapshot file count.
    pub snapshot_max_files: usize,
    /// Snapshot git command timeout.
    pub snapshot_timeout: Duration,
}

impl OrchestratorConfig {
    /// Creates a configuration with default caps/sanitizer/snapshot bounds.
    #[must_use]
    pub fn new(workspace_root: PathBuf, git_program: PathBuf) -> Self {
        Self {
            workspace_root,
            git_program,
            sandbox: SandboxConfig::default(),
            limit_caps: default_limit_caps(),
            sanitizer_policy: RendererSanitizerPolicy::default(),
            snapshot_max_bytes: DEFAULT_SNAPSHOT_MAX_BYTES,
            snapshot_max_files: DEFAULT_SNAPSHOT_MAX_FILES,
            snapshot_timeout: DEFAULT_SNAPSHOT_TIMEOUT,
        }
    }
}

/// Event forwarded from the orchestrator to the worker bridge (bounded/redacted).
#[derive(Debug, Clone, PartialEq)]
pub enum RenderEvent {
    /// Bounded, redacted adapter log line.
    Log {
        /// Severity.
        level: LogLevel,
        /// Message.
        message: String,
    },
    /// Validated adapter progress update.
    Progress {
        /// Current phase.
        phase: RenderPhase,
        /// Percent 0..=100.
        percent: f64,
    },
}

/// Inputs for one orchestrator render/validate invocation.
#[derive(Debug, Clone)]
pub struct RenderInvocation {
    /// Validated render request.
    pub request: RenderRequest,
    /// Project source repository path (local worker repo cache).
    pub repo_path: PathBuf,
    /// Adapter semver constraint string (default `"any"`).
    pub adapter_version_constraint: String,
    /// Cancellation flag (lease loss/cancel kills the process tree).
    pub cancel: RenderCancelFlag,
    /// Known secret values redacted from all logs/errors/diagnostics.
    pub known_secrets: Vec<String>,
    /// Optional event sink for bounded progress/log forwarding.
    pub events: Option<mpsc::UnboundedSender<RenderEvent>>,
}

impl RenderInvocation {
    /// Creates an invocation with default `"any"` version constraint and no event sink.
    #[must_use]
    pub fn new(request: RenderRequest, repo_path: PathBuf) -> Self {
        Self {
            request,
            repo_path,
            adapter_version_constraint: "any".to_owned(),
            cancel: RenderCancelFlag::new(),
            known_secrets: Vec::new(),
            events: None,
        }
    }

    /// Sets the adapter version constraint.
    #[must_use]
    pub fn with_adapter_version_constraint(mut self, constraint: impl Into<String>) -> Self {
        self.adapter_version_constraint = constraint.into();
        self
    }

    /// Sets the cancellation flag.
    #[must_use]
    pub fn with_cancel(mut self, cancel: RenderCancelFlag) -> Self {
        self.cancel = cancel;
        self
    }

    /// Sets known secret values to redact from diagnostics.
    #[must_use]
    pub fn with_known_secrets(mut self, secrets: Vec<String>) -> Self {
        self.known_secrets = secrets;
        self
    }

    /// Sets the event sink.
    #[must_use]
    pub fn with_events(mut self, events: mpsc::UnboundedSender<RenderEvent>) -> Self {
        self.events = Some(events);
        self
    }
}

/// Verified render outcome holding collected artifacts and the workspace backing them.
#[derive(Debug)]
pub struct RenderOutcome {
    /// Sanitized normalized manifest with updated hashes/sizes/sandbox/snapshot metadata.
    pub manifest: RenderManifest,
    /// Verified/sanitized collected artifacts (files live under the workspace).
    pub artifacts: Vec<CollectedArtifact>,
    /// Adapter name.
    pub adapter: RendererAdapter,
    /// Adapter semver reported by the manifest.
    pub adapter_version: String,
    /// Protocol version reported by the manifest.
    pub protocol_version: u32,
    /// Top-level warnings (adapter warnings + sanitizer warnings, redacted/bounded).
    pub warnings: Vec<String>,
    /// Redacted, bounded stderr diagnostics (never raw host output).
    pub stderr_redacted: String,
    /// Wall-clock duration in milliseconds.
    pub duration_ms: u64,
    /// True only when the sandbox mode is a real security boundary.
    pub security_boundary: bool,
    /// Sandbox mode used.
    pub sandbox_mode: atrium_contracts::renderer::RendererSandboxMode,
    /// Resolved full git commit for the source snapshot.
    pub resolved_commit: String,
    /// Workspace owner; dropping it cleans up snapshot/output scratch (and artifact files).
    pub workspace: RenderWorkspace,
}

/// Orchestrator error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrchestratorError {
    /// Cancellation was requested; process tree killed and no artifacts published.
    Cancelled,
    /// Typed renderer error (classification derived from code per CONTRACTS §7.2).
    Renderer(RendererError),
}

impl OrchestratorError {
    /// Returns the typed renderer error for non-cancelled failures.
    #[must_use]
    pub fn renderer_error(&self) -> Option<&RendererError> {
        match self {
            Self::Renderer(error) => Some(error),
            Self::Cancelled => None,
        }
    }
}

fn renderer_error(code: RendererErrorCode, message: &str) -> RendererError {
    RendererError::new(code, false, message)
}

fn error_with_details(
    code: RendererErrorCode,
    message: &str,
    details: serde_json::Map<String, serde_json::Value>,
) -> RendererError {
    let mut error = RendererError::new(code, false, message);
    error.details = details;
    error
}

/// Renderer orchestrator.
#[derive(Debug, Clone)]
pub struct Orchestrator {
    registry: RendererRegistry,
    config: OrchestratorConfig,
}

impl Orchestrator {
    /// Creates an orchestrator validating sanitizer policy and caps.
    ///
    /// # Errors
    ///
    /// Returns a fixed configuration message when the sanitizer policy or caps are invalid.
    pub fn new(registry: RendererRegistry, config: OrchestratorConfig) -> Result<Self, String> {
        if config.sanitizer_policy.validate().is_err() {
            return Err("renderer sanitizer policy is invalid".to_owned());
        }
        if config.snapshot_max_bytes == 0
            || config.snapshot_max_files == 0
            || config.snapshot_timeout.is_zero()
        {
            return Err("renderer snapshot bounds are invalid".to_owned());
        }
        Ok(Self { registry, config })
    }

    /// Returns the adapter registry.
    #[must_use]
    pub const fn registry(&self) -> &RendererRegistry {
        &self.registry
    }

    /// Returns the orchestrator configuration.
    #[must_use]
    pub const fn config(&self) -> &OrchestratorConfig {
        &self.config
    }

    /// Runs one `validate` or `render` request against the selected adapter.
    ///
    /// # Errors
    ///
    /// Returns [`OrchestratorError::Cancelled`] on cancellation, or a typed infrastructure/task
    /// [`RendererError`] with no secrets/host paths in its message/details.
    #[allow(clippy::too_many_lines)]
    pub async fn run(
        &self,
        invocation: RenderInvocation,
    ) -> Result<RenderOutcome, OrchestratorError> {
        let RenderInvocation {
            request,
            repo_path,
            adapter_version_constraint,
            cancel,
            known_secrets,
            events,
        } = invocation;
        if cancel.is_cancelled() {
            return Err(OrchestratorError::Cancelled);
        }
        if request.protocol_version != RENDERER_PROTOCOL_VERSION {
            let mut details = serde_json::Map::new();
            details.insert(
                "reason".to_owned(),
                serde_json::Value::String("protocol_unsupported".to_owned()),
            );
            details.insert(
                "requested".to_owned(),
                serde_json::Value::from(request.protocol_version),
            );
            details.insert(
                "supported".to_owned(),
                serde_json::json!([RENDERER_PROTOCOL_VERSION]),
            );
            return Err(OrchestratorError::Renderer(error_with_details(
                RendererErrorCode::ProtocolError,
                "Renderer protocol version is not supported.",
                details,
            )));
        }
        if let Err(issues) = request.validate() {
            let mut details = serde_json::Map::new();
            details.insert(
                "issue_count".to_owned(),
                serde_json::Value::from(issues.len()),
            );
            details.insert(
                "issues".to_owned(),
                serde_json::Value::Array(
                    issues
                        .iter()
                        .take(20)
                        .map(|issue| {
                            serde_json::Value::String(format!("{}: {}", issue.path, issue.code))
                        })
                        .collect(),
                ),
            );
            return Err(OrchestratorError::Renderer(error_with_details(
                RendererErrorCode::ConfigInvalid,
                "Render request failed validation.",
                details,
            )));
        }
        if let Err(issues) =
            validate_render_limits(&to_core_limits(&request.limits), &self.config.limit_caps)
        {
            let mut details = serde_json::Map::new();
            details.insert(
                "issues".to_owned(),
                serde_json::Value::Array(
                    issues
                        .iter()
                        .take(20)
                        .map(|issue| {
                            serde_json::Value::String(format!(
                                "{}: {}",
                                issue.path(),
                                issue.message()
                            ))
                        })
                        .collect(),
                ),
            );
            return Err(OrchestratorError::Renderer(error_with_details(
                RendererErrorCode::ConfigInvalid,
                "Render limits exceed server caps or violate sandbox minimums.",
                details,
            )));
        }
        if request.output_dir != atrium_contracts::renderer::DEFAULT_RENDER_OUTPUT_DIR {
            return Err(OrchestratorError::Renderer(renderer_error(
                RendererErrorCode::ConfigInvalid,
                "Render output_dir must be the workspace output directory.",
            )));
        }
        let descriptor = match self.registry.select(
            request.adapter,
            request.protocol_version,
            &adapter_version_constraint,
        ) {
            Ok(descriptor) => descriptor.clone(),
            Err(error) => return Err(OrchestratorError::Renderer(map_selection_error(error))),
        };
        if !descriptor.supports(request.action) {
            return Err(OrchestratorError::Renderer(renderer_error(
                RendererErrorCode::ConfigInvalid,
                "Selected adapter does not support the requested action.",
            )));
        }

        let workspace = RenderWorkspace::create(&self.config.workspace_root).map_err(|_| {
            OrchestratorError::Renderer(renderer_error(
                RendererErrorCode::ArtifactIoFailed,
                "Failed to create the render workspace.",
            ))
        })?;

        let snapshot = prepare_source_snapshot(
            &repo_path,
            &request.project.source_commit,
            workspace.source_dir(),
            workspace.root(),
            &SnapshotOptions {
                git_program: self.config.git_program.clone(),
                max_bytes: self.config.snapshot_max_bytes,
                max_files: self.config.snapshot_max_files,
                timeout: self.config.snapshot_timeout,
                host_paths: vec![
                    workspace.root().to_string_lossy().into_owned(),
                    repo_path.to_string_lossy().into_owned(),
                ],
            },
        )
        .await
        .map_err(|error| OrchestratorError::Renderer(map_snapshot_error(&error)))?;

        let launch = build_sandbox_launch(
            &self.config.sandbox,
            &workspace,
            &request,
            &descriptor.program,
            &descriptor.args,
        )
        .map_err(|error| OrchestratorError::Renderer(map_sandbox_error(&error)))?;

        let mut host_paths = vec![
            workspace.root().to_string_lossy().into_owned(),
            workspace.source_dir().to_string_lossy().into_owned(),
            workspace.output_dir().to_string_lossy().into_owned(),
            repo_path.to_string_lossy().into_owned(),
            self.config.workspace_root.to_string_lossy().into_owned(),
        ];
        for path in &self.config.sandbox.toolchain_paths {
            host_paths.push(path.to_string_lossy().into_owned());
        }
        for path in &self.config.sandbox.cache_paths {
            host_paths.push(path.to_string_lossy().into_owned());
        }
        let redactor = DiagnosticsRedactor::new(known_secrets, host_paths, 8192);

        let request_line = serde_json::to_string(&request).map_err(|_| {
            OrchestratorError::Renderer(renderer_error(
                RendererErrorCode::ProtocolError,
                "Render request could not be encoded.",
            ))
        })?;

        let (event_tx, event_rx) = mpsc::unbounded_channel::<AdapterStreamEvent>();
        let forwarder = if let Some(out_sender) = events {
            let mut rx = event_rx;
            Some(tokio::spawn(async move {
                while let Some(event) = rx.recv().await {
                    let mapped = match event {
                        AdapterStreamEvent::Log { level, message } => {
                            RenderEvent::Log { level, message }
                        }
                        AdapterStreamEvent::Progress { phase, percent } => {
                            RenderEvent::Progress { phase, percent }
                        }
                    };
                    if out_sender.send(mapped).is_err() {
                        break;
                    }
                }
            }))
        } else {
            drop(event_rx);
            None
        };
        let event_sender = forwarder.is_some().then_some(&event_tx);
        let timeout = Duration::from_millis(request.limits.wall_timeout_ms);
        let protocol_result = run_adapter_protocol(
            &launch,
            &request_line,
            timeout,
            request.limits.max_output_bytes,
            &cancel,
            &redactor,
            event_sender,
        )
        .await;
        drop(event_tx);
        if let Some(handle) = forwarder {
            let _ = tokio::time::timeout(Duration::from_millis(500), handle).await;
        }

        let run_result = match protocol_result {
            Ok(result) => result,
            Err(ProtocolError::Cancelled) => return Err(OrchestratorError::Cancelled),
            Err(ProtocolError::Renderer(error)) => {
                return Err(OrchestratorError::Renderer(redact_renderer_error(
                    error, &redactor,
                )));
            }
        };

        let stderr_redacted = redactor.redact(&run_result.stderr, Some(8192));
        match run_result.terminal {
            AdapterMessage::Error { error } => Err(OrchestratorError::Renderer(
                redact_renderer_error(error, &redactor),
            )),
            AdapterMessage::Result { manifest } => {
                let verification = verify_and_sanitize_outputs(
                    workspace.output_dir(),
                    &request,
                    &manifest,
                    &self.config.sanitizer_policy,
                    &redactor,
                )
                .map_err(|error| {
                    OrchestratorError::Renderer(redact_renderer_error(error, &redactor))
                })?;
                let mut verified_manifest = verification.manifest;
                if verified_manifest.adapter.version != descriptor.version
                    || verified_manifest.adapter.protocol_version != RENDERER_PROTOCOL_VERSION
                {
                    return Err(OrchestratorError::Renderer(renderer_error(
                        RendererErrorCode::RendererStaleBuild,
                        "Adapter manifest version does not match the registered adapter.",
                    )));
                }
                let sandbox_metadata = serde_json::json!({
                    "mode": self.config.sandbox.mode.as_str(),
                    "security_boundary": launch.security_boundary,
                    "dev_only": launch.dev_only,
                    "network": match self.config.sandbox.network {
                        RenderNetworkPolicy::Disabled => "disabled",
                        RenderNetworkPolicy::IsolatedLoopback => "isolated_loopback",
                    },
                });
                verified_manifest
                    .metadata
                    .insert("sandbox".to_owned(), sandbox_metadata);
                verified_manifest.metadata.insert(
                    "source_snapshot".to_owned(),
                    serde_json::json!({
                        "resolved_commit": snapshot.resolved_commit,
                        "file_count": snapshot.file_count,
                        "total_bytes": snapshot.total_bytes,
                    }),
                );
                let warnings = verified_manifest.warnings.clone();
                let adapter_version = verified_manifest.adapter.version.clone();
                let protocol_version = verified_manifest.adapter.protocol_version;
                Ok(RenderOutcome {
                    manifest: verified_manifest,
                    artifacts: verification.artifacts,
                    adapter: descriptor.name,
                    adapter_version,
                    protocol_version,
                    warnings,
                    stderr_redacted,
                    duration_ms: run_result.duration_ms,
                    security_boundary: launch.security_boundary,
                    sandbox_mode: self.config.sandbox.mode,
                    resolved_commit: snapshot.resolved_commit,
                    workspace,
                })
            }
            _ => Err(OrchestratorError::Renderer(renderer_error(
                RendererErrorCode::ProtocolError,
                "Adapter terminal message was invalid.",
            ))),
        }
    }
}

fn map_selection_error(error: AdapterSelectionError) -> RendererError {
    match error {
        AdapterSelectionError::UnsupportedProtocol { .. } => {
            let mut details = serde_json::Map::new();
            details.insert(
                "reason".to_owned(),
                serde_json::Value::String("protocol_unsupported".to_owned()),
            );
            error_with_details(
                RendererErrorCode::ProtocolError,
                "Renderer protocol version is not supported by the selected adapter.",
                details,
            )
        }
        other => renderer_error(
            RendererErrorCode::RendererStaleBuild,
            &safe_short_message(&other.to_string()),
        ),
    }
}

fn map_snapshot_error(error: &SnapshotError) -> RendererError {
    let code = match error.code() {
        "timeout" => RendererErrorCode::Timeout,
        "config_invalid" => RendererErrorCode::ConfigInvalid,
        "toolchain_missing" => RendererErrorCode::ToolchainMissing,
        "renderer_stale_build" => RendererErrorCode::RendererStaleBuild,
        _ => RendererErrorCode::ArtifactIoFailed,
    };
    renderer_error(code, &safe_short_message(&error.to_string()))
}

fn map_sandbox_error(error: &SandboxError) -> RendererError {
    let code = match error.kind {
        RendererErrorKind::SandboxUnavailable => RendererErrorCode::SandboxUnavailable,
        RendererErrorKind::RendererStaleBuild => RendererErrorCode::RendererStaleBuild,
        _ => RendererErrorCode::SandboxStartFailed,
    };
    renderer_error(code, &safe_short_message(&error.message))
}

fn redact_renderer_error(
    mut error: RendererError,
    redactor: &DiagnosticsRedactor,
) -> RendererError {
    let redacted_message = redactor.redact(&error.message, Some(2000));
    error.message = if redacted_message.trim().is_empty() {
        "Renderer adapter reported an error.".to_owned()
    } else {
        redacted_message
    };
    if !error.details.is_empty() {
        let value = serde_json::Value::Object(error.details.clone());
        let redacted = redactor.redact_json(&value);
        if let serde_json::Value::Object(map) = redacted {
            error.details = map;
        } else {
            error.details = serde_json::Map::new();
        }
    }
    error
}

fn safe_short_message(message: &str) -> String {
    atrium_core::redaction::bound_text(message, 500)
}

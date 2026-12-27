//! Worker protocol envelope v1: registration, heartbeat, claim, lease, command, result and
//! streamed event batch DTOs.
//!
//! Transport is HTTPS JSON under `/api/v1/worker/*` with `Authorization: Bearer atr_agt_...` and
//! `X-Atrium-Protocol: 1`. No cookies or query credentials. Command delivery is at-least-once:
//! re-delivery after a crash/expiry uses a new `lease_id` and incremented `attempt` but the same
//! `command_id` and idempotency key prefix; workers must keep side effects idempotent.
//!
//! # Lease-loss semantics
//!
//! Results, event batches and lease extensions return `409 lease_lost` (the shared
//! [`ApiErrorEnvelope`] with [`crate::ErrorCode::LeaseLost`]) when a lease token is stale, the
//! lease expired, or the command was reassigned. On `409 lease_lost`, a cancellation request or a
//! failed lease renewal the worker must stop the command: kill the process group/sandbox, abandon
//! uncommitted work and submit no result; it must not merge, push or publish artifacts under a
//! lost lease. The server reconciles the lost lease as an infrastructure failure on the separate
//! infrastructure budget without consuming a task attempt.
//!
//! Error objects carry `classification: "infrastructure" | "task"` proposed by the executor; the
//! server validates it through the shared `RunFailureClassifier` in `atrium-core` and never
//! trusts a worker to reclassify task exhaustion as infrastructure.

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::{Metadata, TokenUsage};
use crate::design::{DesignGenerationJobId, DesignGenerationVisualEvidence, DesignRoundId};
use crate::domain::{
    FailureReason, MergePolicy, ProtocolFailureClass, ReviewFinding, ReviewVerdict, TaskKind,
};
use crate::errors::{ApiErrorEnvelope, ErrorCode};
use crate::ids::{
    ArtifactId, CommandId, DesignStudyId, LeaseId, ProjectId, RenderRequestId, RunId, Sha256Hash,
    TaskId, WorkerId,
};
use crate::renderer::{
    RenderLimits, RenderManifest, RenderVariantRequest, RendererAdapter, RendererRegistration,
    renderer_registration_issues,
};
use crate::time::Timestamp;
use crate::validation::{
    Validate, ValidationIssue, is_safe_relative_posix_path, is_valid_branch_name, push_bounds,
    push_bounds_i64, push_optional_text, push_required_text,
};

/// Worker protocol major version.
pub const WORKER_PROTOCOL_VERSION: u32 = 1;
/// Response alias: worker errors use the shared REST error envelope.
pub type WorkerErrorEnvelope = ApiErrorEnvelope;
/// Default maximum worker claim long-poll wait.
pub const DEFAULT_CLAIM_WAIT_MAX_MS: u64 = 25_000;
/// Absolute input bound for a server-side worker capacity override.
pub const MAX_WORKER_CAPACITY_OVERRIDE: u32 = 64;
/// Lowest heavy build/verify/render capacity slot count.
pub const MIN_WORKER_BUILD_CAPACITY_SLOTS: u32 = 1;
/// Highest heavy build/verify/render capacity slot count.
pub const MAX_WORKER_BUILD_CAPACITY_SLOTS: u32 = 12;

/// Registered worker read model status.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum WorkerViewStatus {
    /// Worker heartbeat is recent.
    Online,
    /// Worker missed heartbeats past lease TTL.
    Offline,
    /// Worker is draining active leases.
    Draining,
    /// Worker is installing an update.
    Updating,
    /// Worker reported degraded health.
    Degraded,
    /// Worker registration/token was revoked.
    Revoked,
}

/// Worker heartbeat runtime status.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum WorkerRuntimeStatus {
    /// No active command.
    Idle,
    /// Executing at least one command.
    Busy,
    /// Draining active commands before shutdown/update.
    Draining,
    /// Installing an update.
    Updating,
    /// Degraded but heartbeating.
    Degraded,
}

/// Desired worker state sent by the server.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum WorkerDesiredState {
    /// Keep claiming and executing commands.
    Run,
    /// Stop claiming; keep heartbeating.
    Pause,
    /// Drain active commands then stop.
    Drain,
    /// Drain then install the pending update.
    Update,
}

/// Command kind names registered by `docs/CONTRACTS.md` §6.2 plus the P2 two-phase run/merge
/// command kinds carried by the durable P2-01 queue.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
pub enum CommandKind {
    /// Execute one task attempt (agent + verify + reviewer evidence).
    #[serde(rename = "run_task")]
    RunTask,
    /// Merge an approved run into the project default branch (`dev`, never `main`/force).
    #[serde(rename = "merge_run")]
    MergeRun,
    /// Run `OpenCode` in a prepared worktree (P1 legacy kind retained additively).
    #[serde(rename = "opencode")]
    Opencode,
    /// Run one bounded argv command (P1 legacy kind retained additively).
    #[serde(rename = "command")]
    Command,
    /// Run one git/worktree operation (facts only; merge decisions stay server-side).
    #[serde(rename = "git")]
    Git,
    /// Render design/preview variants through an external adapter.
    #[serde(rename = "design.render")]
    DesignRender,
    /// Generate design variant candidates with `OpenCode` and isolated artifacts.
    #[serde(rename = "design.generate")]
    DesignGenerate,
    /// Install a signed worker/renderer update after draining.
    #[serde(rename = "worker.update")]
    WorkerUpdate,
}

impl CommandKind {
    /// Every registered command kind (P2 queue kinds first, then the additive P1 kinds).
    pub const ALL: &'static [Self] = &[
        Self::RunTask,
        Self::MergeRun,
        Self::Opencode,
        Self::Command,
        Self::Git,
        Self::DesignRender,
        Self::DesignGenerate,
        Self::WorkerUpdate,
    ];

    /// Command kinds supported by the P2 two-phase run executor and queue.
    pub const P2_KINDS: &'static [Self] = &[Self::RunTask, Self::MergeRun];

    /// Returns the stable literal wire name (including dotted names).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RunTask => "run_task",
            Self::MergeRun => "merge_run",
            Self::Opencode => "opencode",
            Self::Command => "command",
            Self::Git => "git",
            Self::DesignRender => "design.render",
            Self::DesignGenerate => "design.generate",
            Self::WorkerUpdate => "worker.update",
        }
    }
}

/// Sandbox mode advertised by a worker.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SandboxMode {
    /// Linux/WSL bubblewrap sandbox (default).
    Bubblewrap,
    /// Docker container sandbox.
    Docker,
    /// Dev/Windows fallback process containment (not a security boundary).
    Process,
}

/// Toolchain location class in worker capabilities.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ToolchainPathClass {
    /// Project-local/workspace toolchain.
    ProjectLocal,
    /// System-installed toolchain.
    System,
    /// Bundled toolchain shipped with worker/adapter.
    Bundled,
    /// Unknown path class.
    Unknown,
}

/// One toolchain entry advertised in registration capabilities.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ToolchainInfo {
    /// Toolchain name (`node`, `dotnet`, `python`, ...).
    pub name: String,
    /// Detected version string.
    pub version: String,
    /// Where the toolchain resolves from.
    pub path_class: ToolchainPathClass,
}

/// `OpenCode` runtime capability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpencodeCapability {
    /// Detected `OpenCode` version.
    pub version: String,
    /// Optional list of model references the worker can run (`provider/id` or
    /// `provider/id#variant`). `None`/omitted means the worker did not report its model catalog
    /// (availability enforcement is skipped for backward compatibility); an explicit empty or
    /// partial list means only those models are offered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub models: Option<Vec<String>>,
}

/// Git capability advertised by a worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GitCapability {
    /// Detected git version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

/// Hardware profile advertised by a worker for diagnostics and per-worker UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerHardwareProfile {
    /// Logical processors visible to the worker process.
    pub logical_cores: u32,
    /// Physical cores when the platform exposes them without a heavy query.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub physical_cores: Option<u32>,
    /// Total physical memory visible to the worker process; `0` when unknown.
    pub total_ram_bytes: u64,
}

/// One active `OpenCode` session reported by the worker-local live probe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerOpenCodeLiveSession {
    /// Session id reported by the local `OpenCode` server.
    pub session_id: String,
    /// Optional session status/type label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// Optional bounded session title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// Bounded live `OpenCode` probe snapshot reported by the worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerOpenCodeLive {
    /// True when the local `OpenCode` health endpoint answered and active sessions were read.
    pub online: bool,
    /// Reported `OpenCode` version, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Fixed, redacted status message.
    pub message: String,
    /// Active sessions (at most 16).
    #[serde(default)]
    pub sessions: Vec<WorkerOpenCodeLiveSession>,
    /// Probe timestamp.
    pub probed_at: Timestamp,
}

impl Validate for WorkerOpenCodeLive {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        validate_worker_opencode_live(&mut issues, "", Some(self));
        issues
    }
}

fn validate_worker_opencode_live(
    issues: &mut Vec<ValidationIssue>,
    prefix: &str,
    live: Option<&WorkerOpenCodeLive>,
) {
    let Some(live) = live else {
        return;
    };
    if live.message.trim().is_empty() {
        issues.push(ValidationIssue::body(
            format!("{prefix}/message"),
            "required",
            "Must not be empty.",
        ));
    } else if live.message.chars().count() > 300 {
        issues.push(ValidationIssue::body(
            format!("{prefix}/message"),
            "too_long",
            "Must be at most 300 characters.",
        ));
    }
    if let Some(version) = live.version.as_deref() {
        push_optional_text(issues, &format!("{prefix}/version"), Some(version), 64);
    }
    if live.sessions.len() > 16 {
        issues.push(ValidationIssue::body(
            format!("{prefix}/sessions"),
            "too_many",
            "At most 16 active sessions may be reported.",
        ));
    }
    for (index, session) in live.sessions.iter().enumerate() {
        push_required_text(
            issues,
            &format!("{prefix}/sessions/{index}/session_id"),
            &session.session_id,
            128,
        );
        push_optional_text(
            issues,
            &format!("{prefix}/sessions/{index}/status"),
            session.status.as_deref(),
            200,
        );
        push_optional_text(
            issues,
            &format!("{prefix}/sessions/{index}/title"),
            session.title.as_deref(),
            200,
        );
    }
}

/// Most restrictive disk state across the worker filesystems and its optional host.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum DiskPressure {
    /// Above all cleanup thresholds.
    Normal,
    /// Run a sweep at the next idle opportunity.
    Clean,
    /// Defer new builds until free space recovers.
    Stop,
    /// A required disk reading is missing, invalid or stale.
    Unavailable,
}

/// Path-free disk telemetry for the current worker process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerDisk {
    /// Effective admission state.
    pub pressure: DiskPressure,
    /// Least available bytes across worker filesystems, if measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_free_bytes: Option<u64>,
    /// Fresh physical host reading, if available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_free_bytes: Option<u64>,
    /// A fresh physical host reading is mandatory.
    pub host_required: bool,
    /// Automatic artifact cleanup is enabled.
    pub cleanup_enabled: bool,
    /// Approximate logical file bytes removed since startup.
    pub removed_bytes: u64,
    /// Local compiler cache limit in GiB, zero if inactive.
    pub cache_gib: u64,
}

/// Worker capabilities block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerCapabilities {
    /// Supported command kinds.
    pub command_kinds: Vec<CommandKind>,
    /// Available sandbox modes.
    #[serde(default)]
    pub sandboxes: Vec<SandboxMode>,
    /// Detected toolchains.
    #[serde(default)]
    pub toolchains: Vec<ToolchainInfo>,
    /// Installed renderer adapters, one registration per adapter name.
    #[serde(default)]
    #[schemars(length(max = 3), extend("uniqueItems" = true))]
    pub renderers: Vec<RendererRegistration>,
    /// `OpenCode` capability.
    pub opencode: OpencodeCapability,
    /// Optional git capability.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<GitCapability>,
    /// Optional shell capability description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell: Option<String>,
    /// Explicit capability/team labels advertised by the worker (e.g. `playwright`, `team:e2e`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    /// Hardware profile detected by the worker at startup (additive, optional for legacy workers).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hardware: Option<WorkerHardwareProfile>,
    /// Latest disk guard snapshot, replaced on each heartbeat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disk: Option<WorkerDisk>,
    /// Latest worker-local `OpenCode` live probe snapshot (stored by the server on heartbeat).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opencode_live: Option<WorkerOpenCodeLive>,
}

fn validate_worker_hardware(
    issues: &mut Vec<ValidationIssue>,
    prefix: &str,
    hardware: Option<&WorkerHardwareProfile>,
) {
    let Some(hardware) = hardware else {
        return;
    };
    push_bounds(
        issues,
        &format!("{prefix}/logical_cores"),
        u64::from(hardware.logical_cores),
        1,
        4096,
    );
    if let Some(physical) = hardware.physical_cores {
        push_bounds(
            issues,
            &format!("{prefix}/physical_cores"),
            u64::from(physical),
            1,
            4096,
        );
    }
    push_bounds(
        issues,
        &format!("{prefix}/total_ram_bytes"),
        hardware.total_ram_bytes,
        0,
        1_099_511_627_776,
    );
}

/// Worker capacity announcement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerCapacity {
    /// Effective concurrent command slots reported by the worker.
    pub slots: u32,
    /// Hardware-recommended concurrent command slots (before operator overrides).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended_slots: Option<u32>,
    /// Effective concurrent heavy build/verify/render slots.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build_capacity_slots: Option<u32>,
    /// Free-form scheduling labels (`wsl`, `gpu-none`, ...).
    #[serde(default)]
    pub labels: Vec<String>,
}

impl Validate for WorkerCapacity {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_bounds(&mut issues, "/slots", u64::from(self.slots), 1, 1024);
        if let Some(recommended) = self.recommended_slots {
            push_bounds(
                &mut issues,
                "/recommended_slots",
                u64::from(recommended),
                1,
                u64::from(MAX_WORKER_CAPACITY_OVERRIDE),
            );
        }
        if let Some(build) = self.build_capacity_slots {
            push_bounds(
                &mut issues,
                "/build_capacity_slots",
                u64::from(build),
                u64::from(MIN_WORKER_BUILD_CAPACITY_SLOTS),
                u64::from(MAX_WORKER_BUILD_CAPACITY_SLOTS),
            );
        }
        let (label_issues, _) =
            crate::capabilities::normalize_requirement_tags(Vec::new(), "/labels", &self.labels);
        issues.extend(label_issues);
        issues
    }
}

/// `POST /api/v1/worker/register` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterRequest {
    /// Protocol major version (must be 1).
    pub protocol_version: u32,
    /// Existing worker id for idempotent re-registration; null on first registration.
    #[serde(default)]
    pub worker_id: Option<WorkerId>,
    /// Optional stable local worker key for idempotent re-registration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_key: Option<String>,
    /// Worker display name.
    pub name: String,
    /// Worker build version.
    pub version: String,
    /// Worker build commit.
    pub build_commit: String,
    /// Operating system label.
    pub os: String,
    /// CPU architecture label.
    pub arch: String,
    /// Capabilities block.
    pub capabilities: WorkerCapabilities,
    /// Capacity block.
    pub capacity: WorkerCapacity,
}

fn validate_model_catalog(issues: &mut Vec<ValidationIssue>, opencode: &OpencodeCapability) {
    if let Some(models) = &opencode.models {
        if models.len() > 256 {
            issues.push(ValidationIssue::body(
                "/capabilities/opencode/models",
                "too_long",
                "At most 256 models may be advertised.",
            ));
        }
        let mut seen_models = BTreeSet::new();
        for (index, model) in models.iter().enumerate() {
            if model.chars().count() > 256
                || crate::model_defaults::parse_model_reference(model).is_err()
            {
                issues.push(ValidationIssue::body(
                    format!("/capabilities/opencode/models/{index}"),
                    "invalid_format",
                    "Model references must be credential-safe provider/id values up to 256 characters with an optional #variant.",
                ));
            } else if !seen_models.insert(model.as_str()) {
                issues.push(ValidationIssue::body(
                    format!("/capabilities/opencode/models/{index}"),
                    "duplicate",
                    "Advertised model references must be unique.",
                ));
            }
        }
    }
}

impl Validate for RegisterRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.protocol_version != WORKER_PROTOCOL_VERSION {
            issues.push(ValidationIssue::body(
                "/protocol_version",
                "invalid_enum",
                "Unsupported worker protocol version.",
            ));
        }
        push_required_text(&mut issues, "/name", &self.name, 120);
        push_required_text(&mut issues, "/version", &self.version, 64);
        // Build commit may be empty or `unknown` when the build has no commit metadata; never
        // fabricate a hash. Stale-build reporting treats missing commit metadata as unknown.
        push_optional_text(&mut issues, "/build_commit", Some(&self.build_commit), 128);
        push_required_text(&mut issues, "/os", &self.os, 64);
        push_required_text(&mut issues, "/arch", &self.arch, 64);
        push_optional_text(&mut issues, "/worker_key", self.worker_key.as_deref(), 128);
        if self.capabilities.command_kinds.is_empty() {
            issues.push(ValidationIssue::body(
                "/capabilities/command_kinds",
                "required",
                "At least one command kind is required.",
            ));
        }
        let mut seen = std::collections::BTreeSet::new();
        for (index, kind) in self.capabilities.command_kinds.iter().enumerate() {
            if !seen.insert(kind.as_str()) {
                issues.push(ValidationIssue::body(
                    format!("/capabilities/command_kinds/{index}"),
                    "duplicate",
                    "Command kinds must be unique.",
                ));
            }
        }
        if self.capabilities.opencode.version.trim().is_empty() {
            issues.push(ValidationIssue::body(
                "/capabilities/opencode/version",
                "required",
                "OpenCode version is required.",
            ));
        }
        let (label_issues, _) = crate::capabilities::normalize_requirement_tags(
            Vec::new(),
            "/capabilities/labels",
            &self.capabilities.labels,
        );
        issues.extend(label_issues);
        validate_worker_hardware(
            &mut issues,
            "/capabilities/hardware",
            self.capabilities.hardware.as_ref(),
        );
        validate_worker_opencode_live(
            &mut issues,
            "/capabilities/opencode_live",
            self.capabilities.opencode_live.as_ref(),
        );
        validate_model_catalog(&mut issues, &self.capabilities.opencode);
        issues.extend(renderer_registration_issues(
            &self.capabilities.renderers,
            "/capabilities/renderers",
        ));
        for mut issue in self.capacity.validation_issues() {
            issue.path = format!("/capacity{}", issue.path);
            issues.push(issue);
        }
        issues
    }
}

/// Registration response from the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RegisterResponse {
    /// Assigned/confirmed worker id.
    pub worker_id: WorkerId,
    /// Accepted protocol version.
    pub protocol_version: u32,
    /// Server clock.
    pub server_time: Timestamp,
    /// Heartbeat interval.
    pub heartbeat_interval_ms: u64,
    /// Lease TTL.
    pub lease_ttl_ms: u64,
    /// Maximum claim long-poll wait.
    pub claim_wait_max_ms: u64,
    /// Desired worker state.
    pub desired_state: WorkerDesiredState,
    /// True when the worker binary is stale. Ops reports adapter compatibility separately.
    #[serde(default)]
    pub stale_build: bool,
    /// Desired server-side capacity override; `null` means no override (clear it).
    #[serde(default)]
    pub capacity_override: Option<u32>,
    /// Desired server-side build-capacity override; `null` means no override (clear it).
    #[serde(default)]
    pub build_capacity_override: Option<u32>,
}

/// Active lease summary in a heartbeat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ActiveLease {
    /// Command id.
    pub command_id: CommandId,
    /// Lease id.
    pub lease_id: LeaseId,
    /// Progress fraction in `[0, 1]`.
    pub progress: f64,
    /// When the command started.
    pub started_at: Timestamp,
}

impl Validate for ActiveLease {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if !self.progress.is_finite() || !(0.0..=1.0).contains(&self.progress) {
            issues.push(ValidationIssue::body(
                "/progress",
                "out_of_range",
                "Progress must be finite and between 0 and 1.",
            ));
        }
        issues
    }
}

/// Worker slot usage in a heartbeat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerLoad {
    /// Used command slots.
    pub used_slots: u32,
    /// Effective capacity slots reported by the worker.
    pub capacity_slots: u32,
    /// Hardware-recommended concurrent command slots, when reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended_capacity_slots: Option<u32>,
    /// Effective concurrent heavy build/verify/render slots, when reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build_capacity_slots: Option<u32>,
}

/// `POST /api/v1/worker/heartbeat` request body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HeartbeatRequest {
    /// Worker id.
    pub worker_id: WorkerId,
    /// Runtime status.
    pub status: WorkerRuntimeStatus,
    /// Active leases with progress.
    #[serde(default)]
    pub active_leases: Vec<ActiveLease>,
    /// Slot usage.
    pub load: WorkerLoad,
    /// Worker version.
    pub version: String,
    /// Worker build commit.
    pub build_commit: String,
    /// Digest of the advertised capabilities.
    pub capabilities_digest: String,
    /// Optional capability refresh.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<WorkerCapabilities>,
    /// Disk guard state and cumulative cleanup counters for this worker process.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disk: Option<WorkerDisk>,
    /// Latest bounded worker-local `OpenCode` live probe snapshot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opencode_live: Option<WorkerOpenCodeLive>,
}

impl Validate for HeartbeatRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/version", &self.version, 64);
        push_optional_text(&mut issues, "/build_commit", Some(&self.build_commit), 128);
        push_required_text(
            &mut issues,
            "/capabilities_digest",
            &self.capabilities_digest,
            256,
        );
        if let Some(capabilities) = &self.capabilities {
            validate_model_catalog(&mut issues, &capabilities.opencode);
            issues.extend(renderer_registration_issues(
                &capabilities.renderers,
                "/capabilities/renderers",
            ));
            if capabilities.opencode.version.trim().is_empty() {
                issues.push(ValidationIssue::body(
                    "/capabilities/opencode/version",
                    "required",
                    "OpenCode version is required.",
                ));
            }
            validate_worker_hardware(
                &mut issues,
                "/capabilities/hardware",
                capabilities.hardware.as_ref(),
            );
            validate_worker_opencode_live(
                &mut issues,
                "/capabilities/opencode_live",
                capabilities.opencode_live.as_ref(),
            );
        }
        validate_worker_opencode_live(&mut issues, "/opencode_live", self.opencode_live.as_ref());
        if self.load.capacity_slots == 0 {
            issues.push(ValidationIssue::body(
                "/load/capacity_slots",
                "out_of_range",
                "Capacity slots must be greater than 0.",
            ));
        }
        // `used_slots` may exceed `capacity_slots` after a live capacity decrease: active runs
        // finish while new claims stop, so do not reject that heartbeat.
        if let Some(recommended) = self.load.recommended_capacity_slots {
            push_bounds(
                &mut issues,
                "/load/recommended_capacity_slots",
                u64::from(recommended),
                1,
                u64::from(MAX_WORKER_CAPACITY_OVERRIDE),
            );
        }
        if let Some(build) = self.load.build_capacity_slots {
            push_bounds(
                &mut issues,
                "/load/build_capacity_slots",
                u64::from(build),
                u64::from(MIN_WORKER_BUILD_CAPACITY_SLOTS),
                u64::from(MAX_WORKER_BUILD_CAPACITY_SLOTS),
            );
        }
        for (index, lease) in self.active_leases.iter().enumerate() {
            for mut issue in lease.validation_issues() {
                issue.path = format!("/active_leases/{index}{}", issue.path);
                issues.push(issue);
            }
        }
        issues
    }
}

/// Heartbeat response from the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HeartbeatResponse {
    /// Server clock.
    pub server_time: Timestamp,
    /// Desired worker state (`run`, `pause`, `drain` or `update`).
    pub desired_state: WorkerDesiredState,
    /// Lease TTL.
    pub lease_ttl_ms: u64,
    /// Recommended heartbeat interval.
    #[serde(default)]
    pub heartbeat_interval_ms: u64,
    /// Maximum claim poll wait hint used by server implementations.
    #[serde(default)]
    pub claim_wait_max_ms: u64,
    /// Commands the worker should cancel.
    #[serde(default)]
    pub cancel_requested: Vec<CommandId>,
    /// Accepted protocol version.
    pub protocol_version: u32,
    /// True when the worker binary is stale. Ops reports adapter compatibility separately.
    #[serde(default)]
    pub stale_build: bool,
    /// True when the server has revoked the worker registration; the worker must stop.
    #[serde(default)]
    pub revoked: bool,
    /// Desired server-side capacity override; `null` means no override (clear it).
    #[serde(default)]
    pub capacity_override: Option<u32>,
    /// Desired server-side build-capacity override; `null` means no override (clear it).
    #[serde(default)]
    pub build_capacity_override: Option<u32>,
}

/// `POST /api/v1/worker/claim` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ClaimRequest {
    /// Worker id.
    pub worker_id: WorkerId,
    /// Free slots the worker can use now.
    pub available_slots: u32,
    /// Command kinds the worker supports for this claim.
    pub supported_kinds: Vec<CommandKind>,
    /// Long-poll wait budget in milliseconds.
    pub wait_ms: u64,
}

impl Validate for ClaimRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_bounds(
            &mut issues,
            "/available_slots",
            u64::from(self.available_slots),
            1,
            1024,
        );
        if self.supported_kinds.is_empty() {
            issues.push(ValidationIssue::body(
                "/supported_kinds",
                "required",
                "At least one supported command kind is required.",
            ));
        }
        if self.wait_ms > 600_000 {
            issues.push(ValidationIssue::body(
                "/wait_ms",
                "out_of_range",
                "Must be at most 600000.",
            ));
        }
        issues
    }
}

/// Claim response wrapper (`200 { "command": ... }`; 204 has no body).
#[derive(Debug, Clone, PartialEq, JsonSchema, Serialize, Deserialize)]
pub struct ClaimResponse {
    /// Claimed command envelope.
    pub command: CommandEnvelope,
}

/// Prompt payload for an `opencode` command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PromptPayload {
    /// Rendered prompt text (server-redacted and byte-capped).
    pub text: String,
    /// SHA-256 content hash of the prompt bytes.
    pub sha256: Sha256Hash,
    /// Exact byte length of `text`.
    pub bytes: u64,
}

impl Validate for PromptPayload {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.text.is_empty() {
            issues.push(ValidationIssue::body(
                "/text",
                "required",
                "Prompt text must not be empty.",
            ));
        }
        let byte_len = u64::try_from(self.text.len()).unwrap_or(u64::MAX);
        if self.bytes != byte_len {
            issues.push(ValidationIssue::body(
                "/bytes",
                "invalid_value",
                "Prompt byte count must match the UTF-8 text length.",
            ));
        }
        issues
    }
}

/// Worktree coordinates sent to the worker (worker-local paths are never sent by the server).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorktreeSpec {
    /// Logical worktree key.
    pub worktree_key: String,
    /// Task branch name.
    pub branch: String,
    /// Base ref/commit.
    pub base_ref: String,
}

impl Validate for WorktreeSpec {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/worktree_key", &self.worktree_key, 256);
        if !is_valid_branch_name(&self.branch) {
            issues.push(ValidationIssue::body(
                "/branch",
                "invalid_format",
                "Must be a valid git branch name.",
            ));
        }
        push_required_text(&mut issues, "/base_ref", &self.base_ref, 256);
        issues
    }
}

/// `OpenCode` invocation settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpencodeInvocation {
    /// `OpenCode` agent name.
    pub agent: String,
    /// Optional model name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Optional existing session id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
}

/// Budget/timeout hints for one command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommandBudget {
    /// Wall timeout in milliseconds.
    pub timeout_ms: u64,
    /// Optional maximum cost in micro-units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_cost_micros: Option<u64>,
    /// Optional maximum token count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u64>,
}

impl Validate for CommandBudget {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.timeout_ms == 0 {
            issues.push(ValidationIssue::body(
                "/timeout_ms",
                "out_of_range",
                "Must be greater than 0.",
            ));
        }
        if self.max_cost_micros == Some(0) {
            issues.push(ValidationIssue::body(
                "/max_cost_micros",
                "out_of_range",
                "Must be greater than 0 when set.",
            ));
        }
        if self.max_tokens == Some(0) {
            issues.push(ValidationIssue::body(
                "/max_tokens",
                "out_of_range",
                "Must be greater than 0 when set.",
            ));
        }
        issues
    }
}

/// Kind of evidence attached to an agent prompt.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceKind {
    /// Visual capture.
    Capture,
    /// Annotation shape/note reference.
    Annotation,
    /// Active knowledge document citation.
    Knowledge,
    /// Artifact reference.
    Artifact,
    /// Previous review feedback.
    ReviewFeedback,
}

/// Evidence reference carried into a task prompt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EvidenceRef {
    /// Evidence kind.
    pub kind: EvidenceKind,
    /// Entity/document id or key.
    pub id: String,
    /// Optional artifact id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_id: Option<ArtifactId>,
    /// Optional citation marker/label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub citation: Option<String>,
    /// Optional bounded title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// Payload for `kind = opencode`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpencodeCommandPayload {
    /// Role key for prompt/agent selection.
    pub role: String,
    /// Rendered prompt.
    pub prompt: PromptPayload,
    /// Worktree/branch coordinates.
    pub worktree: WorktreeSpec,
    /// `OpenCode` invocation settings.
    pub opencode: OpencodeInvocation,
    /// Evidence references.
    #[serde(default)]
    pub evidence_refs: Vec<EvidenceRef>,
    /// Command budget.
    pub budget: CommandBudget,
    /// Tool names the agent may use.
    #[serde(default)]
    pub allowed_tools: Vec<String>,
}

impl Validate for OpencodeCommandPayload {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/role", &self.role, 64);
        for mut issue in self.prompt.validation_issues() {
            issue.path = format!("/prompt{}", issue.path);
            issues.push(issue);
        }
        for mut issue in self.worktree.validation_issues() {
            issue.path = format!("/worktree{}", issue.path);
            issues.push(issue);
        }
        push_required_text(&mut issues, "/opencode/agent", &self.opencode.agent, 128);
        for (index, evidence) in self.evidence_refs.iter().enumerate() {
            if evidence.id.is_empty() || evidence.id.len() > 256 {
                issues.push(ValidationIssue::body(
                    format!("/evidence_refs/{index}/id"),
                    "invalid_format",
                    "Evidence id must be 1..=256 characters.",
                ));
            }
        }
        for mut issue in self.budget.validation_issues() {
            issue.path = format!("/budget{}", issue.path);
            issues.push(issue);
        }
        for (index, tool) in self.allowed_tools.iter().enumerate() {
            if tool.is_empty() || tool.len() > 128 {
                issues.push(ValidationIssue::body(
                    format!("/allowed_tools/{index}"),
                    "invalid_format",
                    "Tool names must be 1..=128 characters.",
                ));
            }
        }
        issues
    }
}

/// Payload for `kind = command`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommandCommandPayload {
    /// Explicit argv (no implicit shell).
    pub argv: Vec<String>,
    /// Working directory relative to the worktree.
    pub cwd: String,
    /// Wall timeout in milliseconds.
    pub timeout_ms: u64,
    /// Maximum captured output bytes.
    pub max_output_bytes: u64,
    /// Allowlisted non-secret environment additions.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Sandbox profile name.
    pub sandbox_profile: String,
}

impl Validate for CommandCommandPayload {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.argv.is_empty() {
            issues.push(ValidationIssue::body(
                "/argv",
                "required",
                "argv must contain at least the program name.",
            ));
        }
        for (index, arg) in self.argv.iter().enumerate() {
            if arg.is_empty() {
                issues.push(ValidationIssue::body(
                    format!("/argv/{index}"),
                    "required",
                    "Argument must not be empty.",
                ));
            }
            if arg.contains('\0') {
                issues.push(ValidationIssue::body(
                    format!("/argv/{index}"),
                    "invalid_format",
                    "Argument must not contain NUL.",
                ));
            }
        }
        if !is_safe_relative_posix_path(&self.cwd, true) {
            issues.push(ValidationIssue::body(
                "/cwd",
                "invalid_format",
                "cwd must be a relative POSIX path inside the worktree.",
            ));
        }
        if self.timeout_ms == 0 {
            issues.push(ValidationIssue::body(
                "/timeout_ms",
                "out_of_range",
                "Must be greater than 0.",
            ));
        }
        if self.max_output_bytes == 0 {
            issues.push(ValidationIssue::body(
                "/max_output_bytes",
                "out_of_range",
                "Must be greater than 0.",
            ));
        }
        for (key, value) in &self.env {
            let upper = key.to_ascii_uppercase();
            let forbidden = upper.starts_with("ATRIUM_")
                || upper == "DATABASE_URL"
                || upper.contains("SECRET")
                || upper.contains("TOKEN")
                || upper.contains("PASSWORD")
                || upper.contains("API_KEY")
                || upper.contains("PRIVATE_KEY");
            if forbidden {
                issues.push(ValidationIssue::body(
                    format!("/env/{key}"),
                    "invalid_enum",
                    "Secret-like environment variables are not allowed in command payloads.",
                ));
            }
            if key.is_empty() || key.contains('=') || value.contains('\0') {
                issues.push(ValidationIssue::body(
                    format!("/env/{key}"),
                    "invalid_format",
                    "Environment keys/values are malformed.",
                ));
            }
        }
        push_required_text(&mut issues, "/sandbox_profile", &self.sandbox_profile, 128);
        issues
    }
}

/// Git command action (facts only; server owns merge/review policy).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum GitAction {
    /// Ensure/create a worktree for the task branch.
    WorktreeEnsure,
    /// Sync default branch into a clean task branch.
    WorktreeSync,
    /// Commit builder changes with isolated identity.
    Commit,
    /// Inspect branch/head/diff facts.
    Diff,
    /// Clean up a clean run worktree.
    Cleanup,
}

/// Payload for `kind = git`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GitCommandPayload {
    /// Git action.
    pub action: GitAction,
    /// Logical repository URL/identifier.
    pub repo_url: String,
    /// Logical worktree key.
    pub worktree_key: String,
    /// Task branch.
    pub branch: String,
    /// Base ref/commit.
    pub base_ref: String,
    /// Commit message for `commit`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit_message: Option<String>,
    /// Expected head commit for conflict-safe operations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_head: Option<String>,
}

impl Validate for GitCommandPayload {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/repo_url", &self.repo_url, 2048);
        push_required_text(&mut issues, "/worktree_key", &self.worktree_key, 256);
        if !is_valid_branch_name(&self.branch) {
            issues.push(ValidationIssue::body(
                "/branch",
                "invalid_format",
                "Must be a valid git branch name.",
            ));
        }
        push_required_text(&mut issues, "/base_ref", &self.base_ref, 256);
        push_optional_text(
            &mut issues,
            "/commit_message",
            self.commit_message.as_deref(),
            4000,
        );
        push_optional_text(
            &mut issues,
            "/expected_head",
            self.expected_head.as_deref(),
            128,
        );
        issues
    }
}

/// Payload for `kind = design.render`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DesignRenderCommandPayload {
    /// Optional server render request correlation id; workers echo it in the manifest when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<RenderRequestId>,
    /// Selected adapter.
    pub adapter: RendererAdapter,
    /// Source commit to render.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_commit: Option<String>,
    /// Source ref to render.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<String>,
    /// Adapter configuration object.
    #[serde(default)]
    pub adapter_config: Metadata,
    /// Variants to render.
    pub variants: Vec<RenderVariantRequest>,
    /// Limits bounded by server caps.
    pub limits: RenderLimits,
    /// Relative output prefix under the worker output dir.
    pub output_prefix: String,
}

impl Validate for DesignRenderCommandPayload {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.source_commit.is_none() && self.source_ref.is_none() {
            issues.push(ValidationIssue::body(
                "/source_commit",
                "required",
                "Provide source_commit or source_ref.",
            ));
        }
        push_optional_text(
            &mut issues,
            "/source_commit",
            self.source_commit.as_deref(),
            128,
        );
        push_optional_text(&mut issues, "/source_ref", self.source_ref.as_deref(), 256);
        if self.variants.is_empty() {
            issues.push(ValidationIssue::body(
                "/variants",
                "required",
                "At least one variant is required.",
            ));
        }
        for (index, variant) in self.variants.iter().enumerate() {
            for mut issue in variant.validation_issues() {
                issue.path = format!("/variants/{index}{}", issue.path);
                issues.push(issue);
            }
        }
        for mut issue in self.limits.validation_issues() {
            issue.path = format!("/limits{}", issue.path);
            issues.push(issue);
        }
        if !is_safe_relative_posix_path(&self.output_prefix, false) {
            issues.push(ValidationIssue::body(
                "/output_prefix",
                "invalid_format",
                "Must be a relative POSIX path prefix.",
            ));
        }
        issues
    }
}

fn default_designer_role_key() -> String {
    "designer".to_owned()
}

/// Payload for `kind = design.generate`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DesignGenerateCommandPayload {
    /// Generation job id (also anchors isolated worker branches/commits).
    pub job_id: DesignGenerationJobId,
    /// Study id.
    pub study_id: DesignStudyId,
    /// Round id.
    pub round_id: DesignRoundId,
    /// Renderer request correlation id (manifest must echo this id).
    pub request_id: RenderRequestId,
    /// Study title.
    pub study_title: String,
    /// Canonical role key that owns design-study variant generation (`designer`).
    #[serde(default = "default_designer_role_key")]
    pub role_key: String,
    /// Designer team/project override, resolved when a generation command is dispatched.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Study brief text (untrusted data; redacted/capped server-side).
    pub brief: String,
    /// Capture/comment annotation notes (untrusted data).
    #[serde(default)]
    pub annotations: Vec<String>,
    /// Screenshot/visual evidence context references (untrusted metadata).
    #[serde(default)]
    pub visual_evidence: Vec<DesignGenerationVisualEvidence>,
    /// Candidate variants to generate (2-3 deterministic plan entries).
    pub variants: Vec<RenderVariantRequest>,
    /// Resource and output limits.
    pub limits: RenderLimits,
    /// Relative output prefix for uploaded artifacts.
    pub output_prefix: String,
    /// Source ref requested (usually project default branch).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<String>,
    /// Optional source commit requested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_commit: Option<String>,
    /// Project default branch (never `main`/`master`).
    pub default_branch: String,
    /// Project description/context when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_description: Option<String>,
    /// Project repository URL when configured (never credentials).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository_url: Option<String>,
}

/// Combined limit for screenshot summaries, pins and optional study comments.
pub const MAX_DESIGN_ANNOTATIONS: usize = 64;

impl Validate for DesignGenerateCommandPayload {
    #[allow(clippy::too_many_lines)]
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/study_title", &self.study_title, 200);
        if let Some(model) = self.model.as_deref()
            && let Err(message) = crate::model_defaults::parse_model_reference(model)
        {
            issues.push(ValidationIssue::body("/model", "invalid_format", message));
        }
        push_required_text(&mut issues, "/role_key", &self.role_key, 64);
        if !self.role_key.is_empty() && self.role_key != "designer" {
            issues.push(ValidationIssue::body(
                "/role_key",
                "invalid_enum",
                "Design-study variant generation must be routed to the designer role.",
            ));
        }
        push_required_text(&mut issues, "/brief", &self.brief, 16_000);
        if self.annotations.len() > MAX_DESIGN_ANNOTATIONS {
            issues.push(ValidationIssue::body(
                "/annotations",
                "too_many",
                format!("At most {MAX_DESIGN_ANNOTATIONS} annotations are allowed."),
            ));
        }
        for (index, note) in self.annotations.iter().enumerate() {
            push_required_text(&mut issues, &format!("/annotations/{index}"), note, 4000);
        }
        if self.visual_evidence.len() > 32 {
            issues.push(ValidationIssue::body(
                "/visual_evidence",
                "too_many",
                "At most 32 visual evidence items are allowed.",
            ));
        }
        for (index, evidence) in self.visual_evidence.iter().enumerate() {
            push_required_text(
                &mut issues,
                &format!("/visual_evidence/{index}/label"),
                &evidence.label,
                300,
            );
            push_optional_text(
                &mut issues,
                &format!("/visual_evidence/{index}/note"),
                Some(&evidence.note),
                4000,
            );
            push_optional_text(
                &mut issues,
                &format!("/visual_evidence/{index}/mime"),
                evidence.mime.as_deref(),
                128,
            );
        }
        if self.variants.len() < 2 || self.variants.len() > 3 {
            issues.push(ValidationIssue::body(
                "/variants",
                "out_of_range",
                "Provide 2 or 3 candidate variants.",
            ));
        }
        let mut seen = std::collections::BTreeSet::new();
        for (index, variant) in self.variants.iter().enumerate() {
            for mut issue in variant.validation_issues() {
                issue.path = format!("/variants/{index}{}", issue.path);
                issues.push(issue);
            }
            if !seen.insert(variant.id.as_str()) {
                issues.push(ValidationIssue::body(
                    format!("/variants/{index}/id"),
                    "duplicate",
                    "Variant ids must be unique.",
                ));
            }
        }
        for mut issue in self.limits.validation_issues() {
            issue.path = format!("/limits{}", issue.path);
            issues.push(issue);
        }
        if self.limits.wall_timeout_ms > MAX_AGENT_TIMEOUT_MS {
            issues.push(ValidationIssue::body(
                "/limits/wall_timeout_ms",
                "out_of_range",
                "Designer session exceeds the agent timeout limit.",
            ));
        }
        if !is_safe_relative_posix_path(&self.output_prefix, false) {
            issues.push(ValidationIssue::body(
                "/output_prefix",
                "invalid_format",
                "Must be a relative POSIX path prefix.",
            ));
        }
        if self.source_commit.is_none() && self.source_ref.is_none() {
            issues.push(ValidationIssue::body(
                "/source_ref",
                "required",
                "Provide source_commit or source_ref.",
            ));
        }
        push_optional_text(
            &mut issues,
            "/source_commit",
            self.source_commit.as_deref(),
            128,
        );
        push_optional_text(&mut issues, "/source_ref", self.source_ref.as_deref(), 256);
        push_required_text(&mut issues, "/default_branch", &self.default_branch, 256);
        if !is_valid_branch_name(&self.default_branch) || is_protected_branch(&self.default_branch)
        {
            issues.push(ValidationIssue::body(
                "/default_branch",
                "invalid_value",
                "Default branch must be a safe non-protected branch name.",
            ));
        }
        push_optional_text(
            &mut issues,
            "/project_description",
            self.project_description.as_deref(),
            4000,
        );
        push_optional_text(
            &mut issues,
            "/repository_url",
            self.repository_url.as_deref(),
            2048,
        );
        issues
    }
}

/// Restart policy for `worker.update`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum WorkerRestartPolicy {
    /// Drain active leases, then restart into the new version.
    DrainThenRestart,
}

/// Payload for `kind = worker.update`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerUpdateCommandPayload {
    /// Target semver.
    pub target_version: String,
    /// Expected commit SHA.
    pub expected_commit: String,
    /// Signed artifact URL.
    pub artifact_url: String,
    /// Artifact SHA-256 hash.
    pub sha256: Sha256Hash,
    /// Signature over the update manifest/artifact.
    pub signature: String,
    /// Restart policy.
    pub restart_policy: WorkerRestartPolicy,
    /// Drain timeout in milliseconds.
    pub drain_timeout_ms: u64,
}

impl Validate for WorkerUpdateCommandPayload {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/target_version", &self.target_version, 64);
        push_required_text(&mut issues, "/expected_commit", &self.expected_commit, 128);
        if !self.artifact_url.starts_with("https://") || self.artifact_url.len() > 2048 {
            issues.push(ValidationIssue::body(
                "/artifact_url",
                "invalid_format",
                "Update artifact URL must be https:// up to 2048 characters.",
            ));
        }
        push_required_text(&mut issues, "/signature", &self.signature, 8192);
        if self.drain_timeout_ms == 0 {
            issues.push(ValidationIssue::body(
                "/drain_timeout_ms",
                "out_of_range",
                "Must be greater than 0.",
            ));
        }
        issues
    }
}

/// Default agent/OpenCode wall timeout for a `run_task` command (30 minutes).
pub const DEFAULT_AGENT_TIMEOUT_MS: u64 = 1_800_000;
/// Maximum agent/OpenCode wall timeout accepted by the worker protocol (1 hour).
pub const MAX_AGENT_TIMEOUT_MS: u64 = 3_600_000;
/// Default verify command timeout for a `run_task` command (15 minutes).
pub const DEFAULT_VERIFY_TIMEOUT_MS: u64 = 900_000;
/// Default reviewer agent timeout for a `run_task` command (15 minutes).
pub const DEFAULT_REVIEWER_TIMEOUT_MS: u64 = 900_000;
/// Default bounded output cap for verify/agent evidence.
pub const DEFAULT_MAX_OUTPUT_BYTES: u64 = 1_048_576;
/// Default reviewer evidence section cap offered to the worker prompt renderer.
pub const DEFAULT_MAX_REVIEWER_EVIDENCE_BYTES: u64 = 98_304;

/// Task metadata carried inside a `run_task` command payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunTaskTask {
    /// Task title.
    pub title: String,
    /// Task description text (empty when absent).
    #[serde(default)]
    pub description: String,
    /// Task kind.
    pub kind: TaskKind,
    /// Priority (higher values are claimed first).
    pub priority: i32,
    /// Optional role key used for agent selection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_key: Option<String>,
    /// Acceptance criteria text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acceptance_criteria: Option<String>,
    /// Human retry guidance carried into this attempt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_guidance: Option<String>,
    /// Optional approved model override for this attempt (escalated stronger model).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// One-based run attempt number for this task.
    pub run_attempt: u32,
    /// Agent attempts spent so far (including this run when claimed).
    #[serde(default)]
    pub attempts_used: u32,
    /// Maximum normal agent attempts.
    #[serde(default)]
    pub max_attempts: u32,
}

impl Validate for RunTaskTask {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/title", &self.title, 200);
        push_optional_text(&mut issues, "/description", Some(&self.description), 16_000);
        push_optional_text(&mut issues, "/role_key", self.role_key.as_deref(), 64);
        push_optional_text(
            &mut issues,
            "/acceptance_criteria",
            self.acceptance_criteria.as_deref(),
            16_000,
        );
        push_optional_text(
            &mut issues,
            "/retry_guidance",
            self.retry_guidance.as_deref(),
            16_000,
        );
        push_optional_text(&mut issues, "/model", self.model.as_deref(), 256);
        push_bounds_i64(
            &mut issues,
            "/priority",
            i64::from(self.priority),
            -1_000_000,
            1_000_000,
        );
        if self.run_attempt == 0 {
            issues.push(ValidationIssue::body(
                "/run_attempt",
                "out_of_range",
                "Run attempt starts at 1.",
            ));
        }
        issues
    }
}

/// Project settings context carried inside a `run_task` command payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunTaskProject {
    /// Project display name.
    pub name: String,
    /// Project default branch (`dev` unless configured).
    pub default_branch: String,
    /// Optional repository URL/identifier (credentials redacted).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository_url: Option<String>,
    /// Optional verify command run after the agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify_command: Option<String>,
    /// Project review/merge policy.
    pub review_policy: MergePolicy,
    /// Redacted/bounded project settings object.
    #[serde(default)]
    pub settings: Metadata,
}

impl Validate for RunTaskProject {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/name", &self.name, 200);
        if !is_valid_branch_name(&self.default_branch) || is_protected_branch(&self.default_branch)
        {
            issues.push(ValidationIssue::body(
                "/default_branch",
                "invalid_format",
                "Default branch must be a valid non-protected branch name.",
            ));
        }
        push_optional_text(
            &mut issues,
            "/repository_url",
            self.repository_url.as_deref(),
            2048,
        );
        push_optional_text(
            &mut issues,
            "/verify_command",
            self.verify_command.as_deref(),
            1024,
        );
        issues
    }
}

/// Knowledge citation marker returned by the server-side prompt renderer.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PromptCitationScope {
    /// Role-scoped active knowledge.
    Role,
    /// Project-scoped active knowledge.
    Project,
}

/// One knowledge citation included in a server-rendered reviewer template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeCitation {
    /// Stable marker such as `[K1]`.
    pub marker: String,
    /// Source document id.
    pub document_id: String,
    /// Knowledge scope.
    pub scope: PromptCitationScope,
    /// Redacted, bounded document title.
    pub title: String,
}

/// Server-rendered reviewer prompt template and active-knowledge citations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewerTemplate {
    /// Rendered reviewer prompt template (redacted and byte-capped).
    pub prompt: PromptPayload,
    /// Active knowledge citations embedded in the template.
    #[serde(default)]
    pub citations: Vec<KnowledgeCitation>,
    /// True when the server renderer truncated the template to its caps.
    #[serde(default)]
    pub truncated: bool,
}

impl Validate for ReviewerTemplate {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        for mut issue in self.prompt.validation_issues() {
            issue.path = format!("/prompt{}", issue.path);
            issues.push(issue);
        }
        for (index, citation) in self.citations.iter().enumerate() {
            push_required_text(
                &mut issues,
                &format!("/citations/{index}/marker"),
                &citation.marker,
                32,
            );
            push_required_text(
                &mut issues,
                &format!("/citations/{index}/document_id"),
                &citation.document_id,
                256,
            );
            push_optional_text(
                &mut issues,
                &format!("/citations/{index}/title"),
                Some(&citation.title),
                256,
            );
        }
        issues
    }
}

/// Feedback/failure context carried into a `run_task` command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunTaskFeedback {
    /// Latest previous verify/reviewer feedback text (redacted/bounded).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_feedback: Option<String>,
    /// Optional typed failure reason from the previous attempt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_reason: Option<FailureReason>,
    /// Latest canonical review feedback signature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback_signature: Option<String>,
    /// Consecutive repeats of the current feedback signature.
    #[serde(default)]
    pub same_signature_streak: u32,
    /// Why the task needs human attention, when blocked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs_attention_reason: Option<String>,
}

impl Validate for RunTaskFeedback {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_optional_text(
            &mut issues,
            "/previous_feedback",
            self.previous_feedback.as_deref(),
            16_000,
        );
        push_optional_text(
            &mut issues,
            "/feedback_signature",
            self.feedback_signature.as_deref(),
            256,
        );
        push_optional_text(
            &mut issues,
            "/needs_attention_reason",
            self.needs_attention_reason.as_deref(),
            1_000,
        );
        issues
    }
}

/// Max caps/timeouts for one `run_task` execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunTaskLimits {
    /// Agent/OpenCode wall timeout in milliseconds.
    pub agent_timeout_ms: u64,
    /// Verify command wall timeout in milliseconds.
    pub verify_timeout_ms: u64,
    /// Reviewer agent wall timeout in milliseconds.
    pub reviewer_timeout_ms: u64,
    /// Maximum captured verify/output bytes.
    pub max_output_bytes: u64,
    /// Maximum reviewer evidence section bytes inserted into the reviewer template.
    pub max_reviewer_evidence_bytes: u64,
}

impl Default for RunTaskLimits {
    fn default() -> Self {
        Self {
            agent_timeout_ms: DEFAULT_AGENT_TIMEOUT_MS,
            verify_timeout_ms: DEFAULT_VERIFY_TIMEOUT_MS,
            reviewer_timeout_ms: DEFAULT_REVIEWER_TIMEOUT_MS,
            max_output_bytes: DEFAULT_MAX_OUTPUT_BYTES,
            max_reviewer_evidence_bytes: DEFAULT_MAX_REVIEWER_EVIDENCE_BYTES,
        }
    }
}

impl Validate for RunTaskLimits {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_bounds(
            &mut issues,
            "/agent_timeout_ms",
            self.agent_timeout_ms,
            1,
            MAX_AGENT_TIMEOUT_MS,
        );
        push_bounds(
            &mut issues,
            "/verify_timeout_ms",
            self.verify_timeout_ms,
            1,
            3_600_000,
        );
        push_bounds(
            &mut issues,
            "/reviewer_timeout_ms",
            self.reviewer_timeout_ms,
            1,
            3_600_000,
        );
        push_bounds(
            &mut issues,
            "/max_output_bytes",
            self.max_output_bytes,
            1,
            64 * 1024 * 1024,
        );
        push_bounds(
            &mut issues,
            "/max_reviewer_evidence_bytes",
            self.max_reviewer_evidence_bytes,
            1,
            1024 * 1024,
        );
        issues
    }
}

/// One task attachment artifact staged into the run worktree by the worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunTaskAttachment {
    /// Artifact id downloaded through the worker artifact endpoint.
    pub artifact_id: crate::ids::ArtifactId,
    /// Safe display filename.
    pub filename: String,
    /// Lowercase IANA MIME type.
    pub mime: String,
    /// Content byte size.
    pub size_bytes: u64,
    /// Content hash in `sha256:<64 lowercase hex>` form.
    pub sha256: crate::ids::Sha256Hash,
    /// Relative POSIX path inside the prepared worktree.
    pub relative_path: String,
}

impl Validate for RunTaskAttachment {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/filename", &self.filename, 255);
        push_required_text(&mut issues, "/relative_path", &self.relative_path, 512);
        if self.relative_path.starts_with('/')
            || self.relative_path.split('/').any(|segment| {
                segment.is_empty() || segment == "." || segment == ".." || segment.contains('\\')
            })
        {
            issues.push(ValidationIssue::body(
                "/relative_path",
                "invalid_format",
                "Attachment path must be a safe relative POSIX path.",
            ));
        }
        issues
    }
}

/// Where an effective implementation/reviewer model was resolved from.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RunTaskModelSource {
    /// One approved implementation retry, independent of the desk's normal model.
    Escalation,
    /// Per-agent model override (`agent_instances.model`).
    Agent,
    /// Role-level model (`roles.model`).
    Role,
    /// Worker default model (`ATRIUM_WORKER_OPENCODE_MODEL`/`OpenCode` default).
    WorkerDefault,
}

impl RunTaskModelSource {
    /// Stable lowercase wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Escalation => "escalation",
            Self::Agent => "agent",
            Self::Role => "role",
            Self::WorkerDefault => "worker_default",
        }
    }
}

/// Resolved agent/role selection for one `run_task` phase.
///
/// The server resolves the active project agent and role configuration for implementation and
/// the independent reviewer separately. `model = None` means the worker default model must be
/// used; `model_source` records which configuration level selected a configured model. The
/// worker must never silently switch provider/model when a selected model is unavailable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunTaskAgentConfig {
    /// Task/role key used to resolve this selection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_key: Option<String>,
    /// Selected project agent instance id, when one was matched.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    /// `OpenCode` agent name selected from role configuration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_name: Option<String>,
    /// Effective configured model reference (`provider/id#variant`) or `None` for worker default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Configuration level that supplied `model` (or `worker_default` when absent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_source: Option<RunTaskModelSource>,
}

impl Validate for RunTaskAgentConfig {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_optional_text(&mut issues, "/role_key", self.role_key.as_deref(), 64);
        push_optional_text(&mut issues, "/agent_id", self.agent_id.as_deref(), 64);
        push_optional_text(&mut issues, "/agent_name", self.agent_name.as_deref(), 120);
        push_optional_text(&mut issues, "/model", self.model.as_deref(), 200);
        issues
    }
}

/// Read-only diagnosis of a second review rejection. Neither outcome grants approval.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosisAction {
    /// A concrete correction for the builder, subject to normal retry gates.
    Repair,
    /// The missing evidence must come from outside the worktree.
    ExternalDependency,
}

/// Bounded, untrusted advice carried in the review rejection diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewDiagnosis {
    /// Recommended next step.
    pub action: DiagnosisAction,
    /// Reproduction and correction, or the exact missing evidence.
    pub guidance: String,
}

impl ReviewDiagnosis {
    /// Never accept positional arrays, unknown actions, empty or oversized advice.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        if !raw.trim_start().starts_with('{') {
            return None;
        }
        let advice: Self = serde_json::from_str(raw).ok()?;
        (!advice.guidance.trim().is_empty() && advice.guidance.len() <= 2_000).then_some(advice)
    }
}

/// Payload for `kind = run_task`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunTaskPayload {
    /// Verify this exact local task head without launching a builder. Older workers
    /// reject this field via `deny_unknown_fields` instead of executing a normal run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify_existing_sha: Option<String>,
    /// Assigned agent override or builder role model (`provider/model#variant`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Task fields and attempt metadata.
    pub task: RunTaskTask,
    /// Project settings/default branch/verify/review policy.
    pub project: RunTaskProject,
    /// Task branch/base/worktree naming context.
    pub worktree: WorktreeSpec,
    /// Server-rendered agent prompt (redacted, byte-capped).
    pub agent_prompt: PromptPayload,
    /// Effective full model reference for the task role (explicit role override or instance default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_model: Option<String>,
    /// Effective full model reference for the reviewer role (explicit role override or instance default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer_model: Option<String>,
    /// Server-rendered reviewer template/knowledge context.
    pub reviewer_template: ReviewerTemplate,
    /// Feedback/failure context for this attempt.
    pub feedback: RunTaskFeedback,
    /// Caps and wall timeouts for agent/verify/reviewer phases.
    pub limits: RunTaskLimits,
    /// Intake attachments to stage into the worktree before the agent runs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<RunTaskAttachment>,
    /// Resolved implementation agent/role instructions/model selection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub implementation: Option<RunTaskAgentConfig>,
    /// Resolved independent reviewer agent/role instructions/model selection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer: Option<RunTaskAgentConfig>,
    /// Optional read-only orchestrator for a consecutive rejection, under the reviewer budget.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_diagnosis: Option<RunTaskAgentConfig>,
}

impl Validate for RunTaskPayload {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self
            .verify_existing_sha
            .as_deref()
            .is_some_and(|sha| !is_full_commit_sha(sha))
        {
            issues.push(ValidationIssue::body(
                "/verify_existing_sha",
                "invalid_format",
                "Expected a full lowercase Git commit SHA.",
            ));
        }
        push_optional_text(&mut issues, "/model", self.model.as_deref(), 256);
        for mut issue in self.task.validation_issues() {
            issue.path = format!("/task{}", issue.path);
            issues.push(issue);
        }
        for mut issue in self.project.validation_issues() {
            issue.path = format!("/project{}", issue.path);
            issues.push(issue);
        }
        for mut issue in self.worktree.validation_issues() {
            issue.path = format!("/worktree{}", issue.path);
            issues.push(issue);
        }
        for mut issue in self.agent_prompt.validation_issues() {
            issue.path = format!("/agent_prompt{}", issue.path);
            issues.push(issue);
        }
        push_optional_text(
            &mut issues,
            "/agent_model",
            self.agent_model.as_deref(),
            512,
        );
        if let Some(model) = self.agent_model.as_deref()
            && model.chars().count() <= 512
            && let Err(message) = crate::model_defaults::parse_model_reference(model)
        {
            issues.push(ValidationIssue::body(
                "/agent_model",
                "invalid_format",
                message,
            ));
        }
        push_optional_text(
            &mut issues,
            "/reviewer_model",
            self.reviewer_model.as_deref(),
            512,
        );
        if let Some(model) = self.reviewer_model.as_deref()
            && model.chars().count() <= 512
            && let Err(message) = crate::model_defaults::parse_model_reference(model)
        {
            issues.push(ValidationIssue::body(
                "/reviewer_model",
                "invalid_format",
                message,
            ));
        }
        for mut issue in self.reviewer_template.validation_issues() {
            issue.path = format!("/reviewer_template{}", issue.path);
            issues.push(issue);
        }
        for mut issue in self.feedback.validation_issues() {
            issue.path = format!("/feedback{}", issue.path);
            issues.push(issue);
        }
        for mut issue in self.limits.validation_issues() {
            issue.path = format!("/limits{}", issue.path);
            issues.push(issue);
        }
        for (index, attachment) in self.attachments.iter().enumerate() {
            for mut issue in attachment.validation_issues() {
                issue.path = format!("/attachments/{index}{}", issue.path);
                issues.push(issue);
            }
        }
        self.validate_phase_configs(&mut issues);
        issues
    }
}

impl RunTaskPayload {
    fn validate_phase_configs(&self, issues: &mut Vec<ValidationIssue>) {
        for (name, selection) in [
            ("implementation", &self.implementation),
            ("reviewer", &self.reviewer),
            ("review_diagnosis", &self.review_diagnosis),
        ] {
            if let Some(config) = selection {
                for mut issue in config.validation_issues() {
                    issue.path = format!("/{name}{}", issue.path);
                    issues.push(issue);
                }
            }
        }
        if let Some(config) = &self.review_diagnosis
            && (config.role_key.as_deref() != Some(crate::orchestrator::ORCHESTRATOR_ROLE_KEY)
                || config
                    .model
                    .as_deref()
                    .is_none_or(|model| model.trim().is_empty())
                || config.model != self.reviewer_model
                || self.reviewer.as_ref().and_then(|r| r.model.as_ref()) != config.model.as_ref()
                || self.verify_existing_sha.is_some()
                || self.feedback.failure_reason != Some(FailureReason::ReviewRejected)
                || self.feedback.previous_feedback.is_none()
                || self.project.review_policy != MergePolicy::FullAutonomy
                || self.task.kind != TaskKind::Implementation)
        {
            issues.push(ValidationIssue::body(
                "/review_diagnosis",
                "invalid_format",
                "Diagnosis requires an autonomous review retry on the same configured model.",
            ));
        }
    }
}

/// Canonical non-null Git object id, with no ref, revision syntax or whitespace.
#[must_use]
pub fn is_full_commit_sha(value: &str) -> bool {
    matches!(value.len(), 40 | 64)
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
        && value.bytes().any(|b| b != b'0')
}

/// Project repository context carried inside a `merge_run` command payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectRepoContext {
    /// Project display name.
    pub project_name: String,
    /// Configured default branch; the only allowed merge target (normally `dev`).
    pub default_branch: String,
    /// Optional repository URL/identifier (credentials redacted).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository_url: Option<String>,
}

impl Validate for ProjectRepoContext {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/project_name", &self.project_name, 200);
        if !is_valid_branch_name(&self.default_branch) || is_protected_branch(&self.default_branch)
        {
            issues.push(ValidationIssue::body(
                "/default_branch",
                "invalid_format",
                "Default branch must be a valid non-protected branch name.",
            ));
        }
        push_optional_text(
            &mut issues,
            "/repository_url",
            self.repository_url.as_deref(),
            2048,
        );
        issues
    }
}

/// Payload for `kind = merge_run`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MergeRunPayload {
    /// Project repository context.
    pub project: ProjectRepoContext,
    /// Task branch to merge (never the target branch).
    pub task_branch: String,
    /// Target branch; must equal the project default branch and never `main`/`master`.
    pub target_branch: String,
    /// Expected base commit for the run/branch, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_base_commit: Option<String>,
    /// Require the target to be the verified base before making a new merge.
    /// An already completed merge can still be acknowledged after lease recovery.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub require_verified_base: bool,
    /// Expected task branch head commit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_head_commit: Option<String>,
    /// Run attempt number the merge belongs to.
    #[serde(default)]
    pub run_attempt: u32,
}

impl Validate for MergeRunPayload {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        for mut issue in self.project.validation_issues() {
            issue.path = format!("/project{}", issue.path);
            issues.push(issue);
        }
        if !is_valid_branch_name(&self.task_branch) || is_protected_branch(&self.task_branch) {
            issues.push(ValidationIssue::body(
                "/task_branch",
                "invalid_format",
                "Task branch must be a valid non-protected branch name.",
            ));
        }
        if !is_valid_branch_name(&self.target_branch) || is_protected_branch(&self.target_branch) {
            issues.push(ValidationIssue::body(
                "/target_branch",
                "invalid_format",
                "Target branch must be a valid non-protected branch name.",
            ));
        }
        if self.target_branch != self.project.default_branch {
            issues.push(ValidationIssue::body(
                "/target_branch",
                "invalid_value",
                "Target branch must equal the project default branch.",
            ));
        }
        if self.task_branch == self.target_branch {
            issues.push(ValidationIssue::body(
                "/task_branch",
                "invalid_value",
                "Task branch must differ from the merge target.",
            ));
        }
        push_optional_text(
            &mut issues,
            "/expected_base_commit",
            self.expected_base_commit.as_deref(),
            128,
        );
        push_optional_text(
            &mut issues,
            "/expected_head_commit",
            self.expected_head_commit.as_deref(),
            128,
        );
        if self.require_verified_base
            && (!self
                .expected_base_commit
                .as_deref()
                .is_some_and(is_full_commit_sha)
                || !self
                    .expected_head_commit
                    .as_deref()
                    .is_some_and(is_full_commit_sha)
                || self.expected_base_commit == self.expected_head_commit)
        {
            issues.push(ValidationIssue::body(
                "/expected_base_commit",
                "invalid_value",
                "A verified merge requires distinct full base and task commit ids.",
            ));
        }
        issues
    }
}

/// Kind-specific command payload encoded flat in the command envelope.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum CommandPayload {
    /// Two-phase task execution payload.
    RunTask(RunTaskPayload),
    /// Two-phase policy-approved merge payload.
    MergeRun(MergeRunPayload),
    /// `OpenCode` execution (P1 legacy kind).
    Opencode(OpencodeCommandPayload),
    /// Bounded argv command (P1 legacy kind).
    Command(CommandCommandPayload),
    /// Git/worktree operation (P1 legacy kind).
    Git(GitCommandPayload),
    /// Design/preview render (P1 kind).
    DesignRender(DesignRenderCommandPayload),
    /// Design AI variant generation.
    DesignGenerate(DesignGenerateCommandPayload),
    /// Worker self-update (P1 kind).
    WorkerUpdate(WorkerUpdateCommandPayload),
}

impl CommandPayload {
    /// Returns the command kind this payload belongs to.
    #[must_use]
    pub const fn kind(&self) -> CommandKind {
        match self {
            Self::RunTask(_) => CommandKind::RunTask,
            Self::MergeRun(_) => CommandKind::MergeRun,
            Self::Opencode(_) => CommandKind::Opencode,
            Self::Command(_) => CommandKind::Command,
            Self::Git(_) => CommandKind::Git,
            Self::DesignRender(_) => CommandKind::DesignRender,
            Self::DesignGenerate(_) => CommandKind::DesignGenerate,
            Self::WorkerUpdate(_) => CommandKind::WorkerUpdate,
        }
    }

    /// Validates the payload fields.
    #[must_use]
    pub fn validation_issues(&self) -> Vec<ValidationIssue> {
        match self {
            Self::RunTask(payload) => payload.validation_issues(),
            Self::MergeRun(payload) => payload.validation_issues(),
            Self::Opencode(payload) => payload.validation_issues(),
            Self::Command(payload) => payload.validation_issues(),
            Self::Git(payload) => payload.validation_issues(),
            Self::DesignRender(payload) => payload.validation_issues(),
            Self::DesignGenerate(payload) => payload.validation_issues(),
            Self::WorkerUpdate(payload) => payload.validation_issues(),
        }
    }
}

/// Command envelope delivered to a worker.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommandEnvelope {
    /// Protocol major version.
    pub protocol_version: u32,
    /// Stable command id (idempotency prefix).
    pub command_id: CommandId,
    /// Idempotency key for side effects.
    pub idempotency_key: String,
    /// Attempt number starting at 1 (increments on re-delivery).
    pub attempt: u32,
    /// Command kind.
    pub kind: CommandKind,
    /// Lease id.
    pub lease_id: LeaseId,
    /// Opaque single-use lease credential (never logged or persisted by workers).
    pub lease_token: String,
    /// Owning project.
    pub project_id: ProjectId,
    /// Task id when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Run id when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<RunId>,
    /// Issue timestamp.
    pub issued_at: Timestamp,
    /// Lease expiry timestamp.
    pub expires_at: Timestamp,
    /// Kind-specific payload.
    pub payload: CommandPayload,
}

impl Validate for CommandEnvelope {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.protocol_version != WORKER_PROTOCOL_VERSION {
            issues.push(ValidationIssue::body(
                "/protocol_version",
                "invalid_enum",
                "Unsupported worker protocol version.",
            ));
        }
        push_required_text(&mut issues, "/idempotency_key", &self.idempotency_key, 256);
        if self.attempt == 0 {
            issues.push(ValidationIssue::body(
                "/attempt",
                "out_of_range",
                "Attempt starts at 1.",
            ));
        }
        push_required_text(&mut issues, "/lease_token", &self.lease_token, 512);
        if self.payload.kind() != self.kind {
            issues.push(ValidationIssue::body(
                "/payload",
                "invalid_value",
                "Command payload does not match the command kind.",
            ));
        }
        if self.issued_at.unix_millis() >= self.expires_at.unix_millis() {
            issues.push(ValidationIssue::body(
                "/expires_at",
                "out_of_range",
                "expires_at must be after issued_at.",
            ));
        }
        for mut issue in self.payload.validation_issues() {
            issue.path = format!("/payload{}", issue.path);
            issues.push(issue);
        }
        issues
    }
}

/// `POST /api/v1/worker/leases/{lease_id}/extend` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LeaseExtendRequest {
    /// Worker id.
    pub worker_id: WorkerId,
    /// Lease credential.
    pub lease_token: String,
    /// Extension duration in milliseconds.
    pub extend_ms: u64,
}

impl Validate for LeaseExtendRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/lease_token", &self.lease_token, 512);
        if self.extend_ms == 0 {
            issues.push(ValidationIssue::body(
                "/extend_ms",
                "out_of_range",
                "Must be greater than 0.",
            ));
        }
        issues
    }
}

/// Lease extend response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LeaseExtendResponse {
    /// Lease id.
    pub lease_id: LeaseId,
    /// New expiry timestamp.
    pub expires_at: Timestamp,
}

/// Worker artifact declaration in results/events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerArtifactRef {
    /// Artifact kind (e.g. `screenshot`, `preview_html`, `video`, `trace`, `manifest`, `log`).
    pub kind: String,
    /// Relative POSIX path under the run/artifact output root.
    pub path: String,
    /// Content hash.
    pub sha256: Sha256Hash,
    /// Byte size.
    pub size_bytes: u64,
    /// Lowercase IANA MIME type.
    pub mime: String,
}

impl Validate for WorkerArtifactRef {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/kind", &self.kind, 64);
        if !is_safe_relative_posix_path(&self.path, false) {
            issues.push(ValidationIssue::body(
                "/path",
                "invalid_format",
                "Artifact path must be a relative POSIX path.",
            ));
        }
        if self.mime.is_empty() || !self.mime.contains('/') {
            issues.push(ValidationIssue::body(
                "/mime",
                "invalid_format",
                "MIME type must be lowercase type/subtype.",
            ));
        }
        issues
    }
}

/// Bounded inline or artifact-backed command output reference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommandOutputRef {
    /// Artifact id when persisted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_id: Option<ArtifactId>,
    /// Artifact content hash when persisted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<Sha256Hash>,
    /// Bounded inline output text when not persisted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inline: Option<String>,
    /// Total output bytes before truncation.
    #[serde(default)]
    pub bytes: u64,
    /// True when output was truncated to the cap.
    #[serde(default)]
    pub truncated: bool,
}

/// Result payload for `kind = opencode`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpencodeResult {
    /// `OpenCode` session id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    /// Bounded outcome summary.
    #[serde(default)]
    pub summary: String,
    /// Files changed by the run.
    #[serde(default)]
    pub changed_files: Vec<String>,
    /// Commit SHA created by the worker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit_sha: Option<String>,
    /// Token/cost usage.
    #[serde(default)]
    pub usage: TokenUsage,
    /// Artifact references.
    #[serde(default)]
    pub artifacts: Vec<WorkerArtifactRef>,
}

/// Result payload for `kind = command`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommandResult {
    /// Process exit code.
    pub exit_code: i32,
    /// Bounded stdout reference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stdout_ref: Option<CommandOutputRef>,
    /// Bounded stderr reference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stderr_ref: Option<CommandOutputRef>,
    /// Duration in milliseconds.
    pub duration_ms: u64,
    /// True when the process was killed by timeout.
    pub timed_out: bool,
}

/// Conflict details reported by a git operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GitConflictInfo {
    /// Conflicting paths when known.
    #[serde(default)]
    pub paths: Vec<String>,
    /// Bounded message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Result payload for `kind = git`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GitResult {
    /// Branch name.
    pub branch: String,
    /// Resulting head SHA.
    pub head_sha: String,
    /// Commit SHA when a commit was created.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit_sha: Option<String>,
    /// Changed files when reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed_files: Option<Vec<String>>,
    /// Diff stat summary when reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_stat: Option<String>,
    /// Conflict details when the action conflicted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict: Option<GitConflictInfo>,
}

/// Adapter version reported in render results.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AdapterVersionInfo {
    /// Adapter name.
    pub name: RendererAdapter,
    /// Adapter semver.
    pub adapter_version: String,
    /// Protocol version.
    pub protocol_version: u32,
}

/// Result payload for `kind = design.render`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DesignRenderResult {
    /// Normalized manifest.
    pub manifest: RenderManifest,
    /// Artifact references.
    #[serde(default)]
    pub artifacts: Vec<WorkerArtifactRef>,
    /// Adapter versions used.
    #[serde(default)]
    pub adapter_versions: Vec<AdapterVersionInfo>,
    /// Non-fatal warnings.
    #[serde(default)]
    pub warnings: Vec<String>,
}

/// Result payload for `kind = design.generate`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DesignGenerateResult {
    /// Normalized manifest with generated variants and sanitized artifacts.
    pub manifest: RenderManifest,
    /// Artifact references uploaded through the lease-bound artifact path.
    #[serde(default)]
    pub artifacts: Vec<WorkerArtifactRef>,
    /// Adapter/renderer versions used for preview normalization.
    #[serde(default)]
    pub adapter_versions: Vec<AdapterVersionInfo>,
    /// Non-fatal generation/sanitization warnings.
    #[serde(default)]
    pub warnings: Vec<String>,
    /// Source ref used for generation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<String>,
    /// Base/source commit the generation started from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_commit: Option<String>,
    /// Worker-owned isolated branch/ref containing generated candidate files.
    pub isolated_ref: String,
    /// Worker-owned isolated commit containing generated candidate files.
    pub isolated_commit: String,
    /// Bounded generation metadata (`OpenCode` session id, token/cost stats, prompt context counts).
    #[serde(default)]
    pub generation_metadata: Metadata,
}

/// Result payload for `kind = worker.update`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerUpdateResult {
    /// Version installed.
    pub installed_version: String,
    /// True when a restart was scheduled.
    pub restart_scheduled: bool,
    /// True when active leases were drained.
    pub drained: bool,
}

/// One commit summary reported in run evidence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommitSummary {
    /// Commit SHA.
    pub sha: String,
    /// Bounded commit subject/summary.
    #[serde(default)]
    pub subject: String,
}

impl Validate for CommitSummary {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/sha", &self.sha, 128);
        push_optional_text(&mut issues, "/subject", Some(&self.subject), 2000);
        issues
    }
}

/// Verify command evidence reported by a run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VerifyEvidence {
    /// Verify command that was executed.
    pub command: String,
    /// Process exit code when it ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    /// True when the verify command exceeded its timeout.
    #[serde(default)]
    pub timed_out: bool,
    /// Wall duration in milliseconds.
    #[serde(default)]
    pub duration_ms: u64,
    /// Bounded, redacted output summary.
    #[serde(default)]
    pub output: String,
    /// True when the output was truncated to its cap.
    #[serde(default)]
    pub output_truncated: bool,
}

impl Validate for VerifyEvidence {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/command", &self.command, 4000);
        push_optional_text(&mut issues, "/output", Some(&self.output), 16_384);
        issues
    }
}

/// Agent runtime statistics/session metadata reported by a run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AgentRunStats {
    /// Agent session id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    /// Model identifier when reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Agent duration in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    /// Token/cost usage.
    #[serde(default)]
    pub usage: TokenUsage,
    /// Additional bounded/redacted runtime stats.
    #[serde(default)]
    pub stats: Metadata,
}

impl Validate for AgentRunStats {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_optional_text(&mut issues, "/session_id", self.session_id.as_deref(), 512);
        push_optional_text(&mut issues, "/model", self.model.as_deref(), 256);
        issues
    }
}

/// Reviewer outcome evidence (verdict/findings/feedback or reviewer failure).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewerOutcome {
    /// Structured reviewer verdict when produced.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verdict: Option<ReviewVerdict>,
    /// Structured reviewer findings.
    #[serde(default)]
    pub findings: Vec<ReviewFinding>,
    /// Bounded reviewer feedback text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback: Option<String>,
    /// Bounded reviewer summary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Reviewer configuration/runtime failure when no usable verdict was produced.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<CommandError>,
    /// Reviewer session id when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    /// Actual model reported by the runtime for the reviewer session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

impl Validate for ReviewerOutcome {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_optional_text(&mut issues, "/feedback", self.feedback.as_deref(), 16_000);
        push_optional_text(&mut issues, "/summary", self.summary.as_deref(), 2000);
        push_optional_text(&mut issues, "/session_id", self.session_id.as_deref(), 512);
        push_optional_text(&mut issues, "/model", self.model.as_deref(), 256);
        if self.verdict.is_none() && self.failure.is_none() {
            issues.push(ValidationIssue::body(
                "/verdict",
                "required",
                "Reviewer outcome requires a verdict or a reviewer failure.",
            ));
        }
        for (index, finding) in self.findings.iter().enumerate() {
            push_optional_text(
                &mut issues,
                &format!("/findings/{index}/file"),
                Some(&finding.file),
                1024,
            );
            push_required_text(
                &mut issues,
                &format!("/findings/{index}/message"),
                &finding.message,
                4000,
            );
            if finding.line == Some(0) {
                issues.push(ValidationIssue::body(
                    format!("/findings/{index}/line"),
                    "out_of_range",
                    "Finding lines start at 1.",
                ));
            }
        }
        if let Some(failure) = &self.failure {
            for mut issue in failure.validation_issues() {
                issue.path = format!("/failure{}", issue.path);
                issues.push(issue);
            }
        }
        issues
    }
}

/// Typed failure evidence summarized inside a `RunTaskResult`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunTaskFailure {
    /// Typed failure reason.
    pub reason: FailureReason,
    /// Proposed failure classification (`infrastructure` or `task`), validated by core policy.
    pub classification: ProtocolFailureClass,
    /// Short bounded/redacted diagnostic message.
    pub message: String,
    /// Bounded structured diagnostics.
    #[serde(default)]
    pub diagnostics: Metadata,
    /// Advisory retryability.
    #[serde(default)]
    pub retryable: bool,
}

impl Validate for RunTaskFailure {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/message", &self.message, 2000);
        issues
    }
}

/// Typed result payload for `kind = run_task`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunTaskResult {
    /// Task branch name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch_name: Option<String>,
    /// Base/default branch name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_branch: Option<String>,
    /// Base commit SHA.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_commit: Option<String>,
    /// Head commit SHA produced by the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_commit: Option<String>,
    /// Commits created/contained on the task branch.
    #[serde(default)]
    pub commits: Vec<CommitSummary>,
    /// Changed files reported by the run.
    #[serde(default)]
    pub changed_files: Vec<String>,
    /// Bounded diff stat summary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_stat: Option<String>,
    /// Bounded diff summary text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_summary: Option<String>,
    /// Verify phase evidence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify: Option<VerifyEvidence>,
    /// Agent session/stats/tokens/cost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<AgentRunStats>,
    /// Reviewer verdict/findings/feedback or reviewer failure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer: Option<ReviewerOutcome>,
    /// Failure summary when the run failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<RunTaskFailure>,
    /// True when the worktree was dirty/unclean at result time.
    #[serde(default)]
    pub dirty_tree: bool,
    /// Bounded natural-language run summary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Structured read-only audit report returned for `TaskKind::Audit` runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audit_report: Option<crate::audit_tasks::AuditReportPayload>,
    /// Structured orchestrator plan returned for orchestrator goal runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orchestrator_plan: Option<crate::orchestrator::OrchestratorPlanPayload>,
    /// Artifact references declared by the run.
    #[serde(default)]
    pub artifacts: Vec<WorkerArtifactRef>,
}

impl Validate for RunTaskResult {
    #[allow(clippy::too_many_lines)]
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(branch) = self.branch_name.as_deref()
            && !is_valid_branch_name(branch)
        {
            issues.push(ValidationIssue::body(
                "/branch_name",
                "invalid_format",
                "Must be a valid git branch name.",
            ));
        }
        push_optional_text(
            &mut issues,
            "/base_branch",
            self.base_branch.as_deref(),
            255,
        );
        push_optional_text(
            &mut issues,
            "/base_commit",
            self.base_commit.as_deref(),
            128,
        );
        push_optional_text(
            &mut issues,
            "/head_commit",
            self.head_commit.as_deref(),
            128,
        );
        push_optional_text(&mut issues, "/diff_stat", self.diff_stat.as_deref(), 4000);
        push_optional_text(
            &mut issues,
            "/diff_summary",
            self.diff_summary.as_deref(),
            8000,
        );
        push_optional_text(&mut issues, "/summary", self.summary.as_deref(), 4000);
        if self.commits.len() > 1000 {
            issues.push(ValidationIssue::body(
                "/commits",
                "too_long",
                "At most 1000 commits may be reported.",
            ));
        }
        for (index, commit) in self.commits.iter().enumerate() {
            for mut issue in commit.validation_issues() {
                issue.path = format!("/commits/{index}{}", issue.path);
                issues.push(issue);
            }
        }
        if self.changed_files.len() > 1000 {
            issues.push(ValidationIssue::body(
                "/changed_files",
                "too_long",
                "At most 1000 changed files may be reported.",
            ));
        }
        for (index, file) in self.changed_files.iter().enumerate() {
            push_optional_text(
                &mut issues,
                &format!("/changed_files/{index}"),
                Some(file),
                1024,
            );
        }
        if let Some(verify) = &self.verify {
            for mut issue in verify.validation_issues() {
                issue.path = format!("/verify{}", issue.path);
                issues.push(issue);
            }
        }
        if let Some(agent) = &self.agent {
            for mut issue in agent.validation_issues() {
                issue.path = format!("/agent{}", issue.path);
                issues.push(issue);
            }
        }
        if let Some(reviewer) = &self.reviewer {
            for mut issue in reviewer.validation_issues() {
                issue.path = format!("/reviewer{}", issue.path);
                issues.push(issue);
            }
        }
        if let Some(audit_report) = &self.audit_report {
            for mut issue in audit_report.validation_issues() {
                issue.path = format!("/audit_report{}", issue.path);
                issues.push(issue);
            }
        }
        if let Some(orchestrator_plan) = &self.orchestrator_plan {
            for mut issue in orchestrator_plan.validation_issues() {
                issue.path = format!("/orchestrator_plan{}", issue.path);
                issues.push(issue);
            }
        }
        if let Some(failure) = &self.failure {
            for mut issue in failure.validation_issues() {
                issue.path = format!("/failure{}", issue.path);
                issues.push(issue);
            }
        }
        for (index, artifact) in self.artifacts.iter().enumerate() {
            for mut issue in artifact.validation_issues() {
                issue.path = format!("/artifacts/{index}{}", issue.path);
                issues.push(issue);
            }
        }
        issues
    }
}

/// Typed result payload for `kind = merge_run`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MergeRunResult {
    /// Target branch that was (or was to be) merged into (normally `dev`).
    pub target_branch: String,
    /// Task branch merged from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_branch: Option<String>,
    /// Merge commit SHA created or existing when already merged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_commit: Option<String>,
    /// Target branch head after the merge attempt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_head: Option<String>,
    /// True when the merge succeeded (or was already merged).
    #[serde(default)]
    pub merged: bool,
    /// Conflict details when the merge conflicted and was aborted cleanly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict: Option<GitConflictInfo>,
    /// Bounded failure reason when the merge did not succeed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_reason: Option<String>,
    /// Structured failure object when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<CommandError>,
    /// Post-merge status summary (for example `target_unchanged`, `merged`, `cleaned`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub post_merge_status: Option<String>,
}

impl Validate for MergeRunResult {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if !is_valid_branch_name(&self.target_branch) || is_protected_branch(&self.target_branch) {
            issues.push(ValidationIssue::body(
                "/target_branch",
                "invalid_format",
                "Target branch must be a valid non-protected branch name.",
            ));
        }
        if let Some(branch) = self.task_branch.as_deref()
            && !is_valid_branch_name(branch)
        {
            issues.push(ValidationIssue::body(
                "/task_branch",
                "invalid_format",
                "Must be a valid git branch name.",
            ));
        }
        push_optional_text(
            &mut issues,
            "/merge_commit",
            self.merge_commit.as_deref(),
            128,
        );
        push_optional_text(
            &mut issues,
            "/target_head",
            self.target_head.as_deref(),
            128,
        );
        push_optional_text(
            &mut issues,
            "/failure_reason",
            self.failure_reason.as_deref(),
            1000,
        );
        push_optional_text(
            &mut issues,
            "/post_merge_status",
            self.post_merge_status.as_deref(),
            128,
        );
        if self.merged && self.merge_commit.is_none() {
            issues.push(ValidationIssue::body(
                "/merge_commit",
                "required",
                "A successful merge result requires merge_commit.",
            ));
        }
        if let Some(conflict) = &self.conflict
            && conflict.paths.len() > 1000
        {
            issues.push(ValidationIssue::body(
                "/conflict/paths",
                "too_long",
                "At most 1000 conflicting paths may be reported.",
            ));
        }
        if let Some(failure) = &self.failure {
            for mut issue in failure.validation_issues() {
                issue.path = format!("/failure{}", issue.path);
                issues.push(issue);
            }
        }
        issues
    }
}

/// Kind-specific result payload encoded flat in the result request.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum CommandResultPayload {
    /// `run_task` result.
    RunTask(RunTaskResult),
    /// `merge_run` result.
    MergeRun(MergeRunResult),
    /// `OpenCode` result (P1 legacy kind).
    Opencode(OpencodeResult),
    /// Command result (P1 legacy kind).
    Command(CommandResult),
    /// Git result (P1 legacy kind).
    Git(GitResult),
    /// Design render result.
    DesignRender(DesignRenderResult),
    /// Design generation result.
    DesignGenerate(DesignGenerateResult),
    /// Worker update result.
    WorkerUpdate(WorkerUpdateResult),
}

impl CommandResultPayload {
    /// Validates the kind-specific result payload fields.
    #[must_use]
    pub fn validation_issues(&self) -> Vec<ValidationIssue> {
        match self {
            Self::RunTask(result) => result.validation_issues(),
            Self::MergeRun(result) => result.validation_issues(),
            Self::Opencode(_)
            | Self::Command(_)
            | Self::Git(_)
            | Self::DesignRender(_)
            | Self::DesignGenerate(_)
            | Self::WorkerUpdate(_) => Vec::new(),
        }
    }
}

/// Result submission status.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CommandResultStatus {
    /// Command succeeded.
    Succeeded,
    /// Command failed (task or infrastructure classification in `error`).
    Failed,
    /// Command was cancelled.
    Cancelled,
}

/// Error object in a command result or renderer error message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommandError {
    /// Stable error code (e.g. `sandbox_unavailable`, `toolchain_missing`).
    pub code: String,
    /// Proposed classification (`infrastructure` or `task`); validated by core classifier.
    pub classification: ProtocolFailureClass,
    /// Advisory retryability.
    pub retryable: bool,
    /// Short message (redacted, never secrets).
    pub message: String,
    /// Optional structured details.
    #[serde(default)]
    pub details: Metadata,
}

impl CommandError {
    /// Creates a command error with a typed proposed classification.
    #[must_use]
    pub fn new(
        code: impl Into<String>,
        classification: ProtocolFailureClass,
        retryable: bool,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            classification,
            retryable,
            message: message.into(),
            details: Metadata::new(),
        }
    }

    /// Validates the error object fields.
    #[must_use]
    pub fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/code", &self.code, 128);
        push_required_text(&mut issues, "/message", &self.message, 2000);
        issues
    }
}

/// `POST /api/v1/worker/commands/{command_id}/result` request body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommandResultRequest {
    /// Worker id.
    pub worker_id: WorkerId,
    /// Lease id.
    pub lease_id: LeaseId,
    /// Lease credential.
    pub lease_token: String,
    /// Idempotency key.
    pub idempotency_key: String,
    /// Terminal command status.
    pub status: CommandResultStatus,
    /// Start timestamp.
    pub started_at: Timestamp,
    /// Finish timestamp.
    pub finished_at: Timestamp,
    /// Kind-specific result object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<CommandResultPayload>,
    /// Token/cost usage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<TokenUsage>,
    /// Artifact references.
    #[serde(default)]
    pub artifacts: Vec<WorkerArtifactRef>,
    /// Error object for failed/cancelled commands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<CommandError>,
}

impl Validate for CommandResultRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/lease_token", &self.lease_token, 512);
        push_required_text(&mut issues, "/idempotency_key", &self.idempotency_key, 256);
        if self.finished_at.unix_millis() < self.started_at.unix_millis() {
            issues.push(ValidationIssue::body(
                "/finished_at",
                "out_of_range",
                "finished_at must not be before started_at.",
            ));
        }
        if self.status == CommandResultStatus::Succeeded && self.result.is_none() {
            issues.push(ValidationIssue::body(
                "/result",
                "required",
                "Succeeded results require a result payload.",
            ));
        }
        if self.status == CommandResultStatus::Failed && self.error.is_none() {
            issues.push(ValidationIssue::body(
                "/error",
                "required",
                "Failed results require an error object.",
            ));
        }
        if let Some(error) = &self.error {
            for mut issue in error.validation_issues() {
                issue.path = format!("/error{}", issue.path);
                issues.push(issue);
            }
        }
        if let Some(result) = &self.result {
            for mut issue in result.validation_issues() {
                issue.path = format!("/result{}", issue.path);
                issues.push(issue);
            }
        }
        for (index, artifact) in self.artifacts.iter().enumerate() {
            for mut issue in artifact.validation_issues() {
                issue.path = format!("/artifacts/{index}{}", issue.path);
                issues.push(issue);
            }
        }
        issues
    }
}

/// Successful/idempotent result submission response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CommandResultResponse {
    /// Command id.
    pub command_id: CommandId,
    /// Recorded terminal status.
    pub status: CommandResultStatus,
    /// Server time when recorded.
    pub recorded_at: Timestamp,
}

/// Run event types streamed by a worker.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
pub enum WorkerRunEventType {
    /// Run started.
    #[serde(rename = "run.started")]
    RunStarted,
    /// Progress update.
    #[serde(rename = "run.progress")]
    RunProgress,
    /// Bounded/redacted log line.
    #[serde(rename = "run.log")]
    RunLog,
    /// Artifact declared for upload.
    #[serde(rename = "run.artifact_declared")]
    RunArtifactDeclared,
    /// Execution phase changed.
    #[serde(rename = "run.phase_changed")]
    RunPhaseChanged,
    /// Worker/run heartbeat.
    #[serde(rename = "run.heartbeat")]
    RunHeartbeat,
}

impl WorkerRunEventType {
    /// Returns the stable dotted wire event type name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RunStarted => "run.started",
            Self::RunProgress => "run.progress",
            Self::RunLog => "run.log",
            Self::RunArtifactDeclared => "run.artifact_declared",
            Self::RunPhaseChanged => "run.phase_changed",
            Self::RunHeartbeat => "run.heartbeat",
        }
    }
}

/// One streamed run event in a batch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerRunEvent {
    /// Strictly increasing per-command sequence starting at 1.
    pub worker_seq: u64,
    /// Event type.
    #[serde(rename = "type")]
    pub event_type: WorkerRunEventType,
    /// Event timestamp.
    pub occurred_at: Timestamp,
    /// Event-specific payload object (bounded/redacted by worker/server).
    pub payload: serde_json::Value,
}

impl WorkerRunEvent {
    /// Validates sequence and payload shape.
    #[must_use]
    pub fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.worker_seq == 0 {
            issues.push(ValidationIssue::body(
                "/worker_seq",
                "out_of_range",
                "worker_seq starts at 1.",
            ));
        }
        if !self.payload.is_object() {
            issues.push(ValidationIssue::body(
                "/payload",
                "invalid_format",
                "Event payload must be a JSON object.",
            ));
        }
        issues
    }
}

/// `POST /api/v1/worker/commands/{command_id}/events` request body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerEventBatchRequest {
    /// Worker id.
    pub worker_id: WorkerId,
    /// Lease id.
    pub lease_id: LeaseId,
    /// Lease credential.
    pub lease_token: String,
    /// Events ordered by strictly increasing `worker_seq`.
    pub events: Vec<WorkerRunEvent>,
}

impl Validate for WorkerEventBatchRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/lease_token", &self.lease_token, 512);
        if self.events.is_empty() {
            issues.push(ValidationIssue::body(
                "/events",
                "required",
                "At least one event is required.",
            ));
        }
        let mut previous_seq: Option<u64> = None;
        for (index, event) in self.events.iter().enumerate() {
            for mut issue in event.validation_issues() {
                issue.path = format!("/events/{index}{}", issue.path);
                issues.push(issue);
            }
            if let Some(previous) = previous_seq
                && event.worker_seq <= previous
            {
                issues.push(ValidationIssue::body(
                    format!("/events/{index}/worker_seq"),
                    "invalid_value",
                    "worker_seq must strictly increase within a batch.",
                ));
            }
            previous_seq = Some(event.worker_seq);
        }
        issues
    }
}

/// Event batch acknowledgement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerEventBatchResponse {
    /// Highest `worker_seq` stored after this batch.
    pub accepted_up_to: u64,
}

/// Registered worker read model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerView {
    /// Worker id.
    pub id: WorkerId,
    /// Stable local worker key when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_key: Option<String>,
    /// Worker name.
    pub name: String,
    /// Worker version.
    pub version: String,
    /// Worker build commit.
    pub build_commit: String,
    /// `OpenCode` version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opencode_version: Option<String>,
    /// Operating system label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os: Option<String>,
    /// Architecture label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arch: Option<String>,
    /// Advertised protocol version.
    pub protocol_version: u32,
    /// Advertised capabilities.
    pub capabilities: WorkerCapabilities,
    /// Capacity slots.
    pub capacity_slots: u32,
    /// Presence/registration status.
    pub status: WorkerViewStatus,
    /// True when the worker binary is stale. Ops reports adapter compatibility separately.
    #[serde(default)]
    pub stale_build: bool,
    /// Last heartbeat time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_heartbeat_at: Option<Timestamp>,
    /// Registration time.
    pub registered_at: Timestamp,
    /// Last update time.
    pub updated_at: Timestamp,
    /// Revocation time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revoked_at: Option<Timestamp>,
}

/// Cursor page of workers.
pub type WorkerPage = crate::common::CursorPage<WorkerView>;

/// Returns true when `branch` is `main` or `master` (including `refs/heads/` prefixes).
#[must_use]
pub fn is_protected_branch(branch: &str) -> bool {
    let short = branch.strip_prefix("refs/heads/").unwrap_or(branch);
    short.eq_ignore_ascii_case("main") || short.eq_ignore_ascii_case("master")
}

/// Helper converting a lease-lost condition into the shared error envelope.
#[must_use]
pub fn lease_lost_envelope(
    request_id: crate::ids::RequestId,
    message: impl Into<String>,
) -> ApiErrorEnvelope {
    ApiErrorEnvelope::new(ErrorCode::LeaseLost, message, request_id)
}

/// Returns the HTTP status associated with `lease_lost` (409).
#[must_use]
pub const fn lease_lost_status() -> u16 {
    ErrorCode::LeaseLost.http_status()
}

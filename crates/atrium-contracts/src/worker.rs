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

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::{Metadata, TokenUsage};
use crate::domain::ProtocolFailureClass;
use crate::errors::{ApiErrorEnvelope, ErrorCode};
use crate::ids::{ArtifactId, CommandId, LeaseId, ProjectId, RunId, Sha256Hash, TaskId, WorkerId};
use crate::renderer::{
    RenderLimits, RenderManifest, RenderVariantRequest, RendererAdapter, RendererRegistration,
};
use crate::time::Timestamp;
use crate::validation::{
    Validate, ValidationIssue, is_safe_relative_posix_path, is_valid_branch_name, push_bounds,
    push_optional_text, push_required_text,
};

/// Worker protocol major version.
pub const WORKER_PROTOCOL_VERSION: u32 = 1;
/// Response alias: worker errors use the shared REST error envelope.
pub type WorkerErrorEnvelope = ApiErrorEnvelope;
/// Default maximum worker claim long-poll wait.
pub const DEFAULT_CLAIM_WAIT_MAX_MS: u64 = 25_000;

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

/// Command kind names registered by `docs/CONTRACTS.md` §6.2.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
pub enum CommandKind {
    /// Run `OpenCode` in a prepared worktree.
    #[serde(rename = "opencode")]
    Opencode,
    /// Run one bounded argv command.
    #[serde(rename = "command")]
    Command,
    /// Run one git/worktree operation (facts only; merge decisions stay server-side).
    #[serde(rename = "git")]
    Git,
    /// Render design/preview variants through an external adapter.
    #[serde(rename = "design.render")]
    DesignRender,
    /// Install a signed worker/renderer update after draining.
    #[serde(rename = "worker.update")]
    WorkerUpdate,
}

impl CommandKind {
    /// Every registered command kind.
    pub const ALL: &'static [Self] = &[
        Self::Opencode,
        Self::Command,
        Self::Git,
        Self::DesignRender,
        Self::WorkerUpdate,
    ];

    /// Returns the stable literal wire name (including dotted names).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Opencode => "opencode",
            Self::Command => "command",
            Self::Git => "git",
            Self::DesignRender => "design.render",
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
}

/// Git capability advertised by a worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GitCapability {
    /// Detected git version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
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
    /// Installed renderer adapters.
    #[serde(default)]
    pub renderers: Vec<RendererRegistration>,
    /// `OpenCode` capability.
    pub opencode: OpencodeCapability,
    /// Optional git capability.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<GitCapability>,
    /// Optional shell capability description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell: Option<String>,
}

/// Worker capacity announcement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerCapacity {
    /// Maximum concurrent command slots.
    pub slots: u32,
    /// Free-form scheduling labels (`wsl`, `gpu-none`, ...).
    #[serde(default)]
    pub labels: Vec<String>,
}

impl Validate for WorkerCapacity {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_bounds(&mut issues, "/slots", u64::from(self.slots), 1, 1024);
        for (index, label) in self.labels.iter().enumerate() {
            if label.is_empty() || label.len() > 64 {
                issues.push(ValidationIssue::body(
                    format!("/labels/{index}"),
                    "invalid_format",
                    "Capacity labels must be 1..=64 characters.",
                ));
            }
        }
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
        push_required_text(&mut issues, "/build_commit", &self.build_commit, 128);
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
    /// True when the worker build/adapters are stale.
    #[serde(default)]
    pub stale_build: bool,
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
    /// Total capacity slots.
    pub capacity_slots: u32,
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
}

impl Validate for HeartbeatRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/version", &self.version, 64);
        push_required_text(&mut issues, "/build_commit", &self.build_commit, 128);
        push_required_text(
            &mut issues,
            "/capabilities_digest",
            &self.capabilities_digest,
            256,
        );
        if self.load.capacity_slots == 0 {
            issues.push(ValidationIssue::body(
                "/load/capacity_slots",
                "out_of_range",
                "Capacity slots must be greater than 0.",
            ));
        }
        if self.load.used_slots > self.load.capacity_slots {
            issues.push(ValidationIssue::body(
                "/load/used_slots",
                "out_of_range",
                "Used slots cannot exceed capacity slots.",
            ));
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
    /// Desired worker state.
    pub desired_state: WorkerDesiredState,
    /// Lease TTL.
    pub lease_ttl_ms: u64,
    /// Commands the worker should cancel.
    #[serde(default)]
    pub cancel_requested: Vec<CommandId>,
    /// Accepted protocol version.
    pub protocol_version: u32,
    /// True when the worker build/adapters are stale.
    #[serde(default)]
    pub stale_build: bool,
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

/// Kind-specific command payload encoded flat in the command envelope.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum CommandPayload {
    /// `OpenCode` execution.
    Opencode(OpencodeCommandPayload),
    /// Bounded argv command.
    Command(CommandCommandPayload),
    /// Git/worktree operation.
    Git(GitCommandPayload),
    /// Design/preview render.
    DesignRender(DesignRenderCommandPayload),
    /// Worker self-update.
    WorkerUpdate(WorkerUpdateCommandPayload),
}

impl CommandPayload {
    /// Returns the command kind this payload belongs to.
    #[must_use]
    pub const fn kind(&self) -> CommandKind {
        match self {
            Self::Opencode(_) => CommandKind::Opencode,
            Self::Command(_) => CommandKind::Command,
            Self::Git(_) => CommandKind::Git,
            Self::DesignRender(_) => CommandKind::DesignRender,
            Self::WorkerUpdate(_) => CommandKind::WorkerUpdate,
        }
    }

    /// Validates the payload fields.
    #[must_use]
    pub fn validation_issues(&self) -> Vec<ValidationIssue> {
        match self {
            Self::Opencode(payload) => payload.validation_issues(),
            Self::Command(payload) => payload.validation_issues(),
            Self::Git(payload) => payload.validation_issues(),
            Self::DesignRender(payload) => payload.validation_issues(),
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

/// Kind-specific result payload encoded flat in the result request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum CommandResultPayload {
    /// `OpenCode` result.
    Opencode(OpencodeResult),
    /// Command result.
    Command(CommandResult),
    /// Git result.
    Git(GitResult),
    /// Design render result.
    DesignRender(DesignRenderResult),
    /// Worker update result.
    WorkerUpdate(WorkerUpdateResult),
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
    /// True when build/adapters are stale.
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

//! Additive wire contracts for Ops admin actions, typed reasons and backup/restore tooling (P7-03).
//!
//! Every mutating Ops action carries a typed [`OpsActionReasonCode`] and an optional bounded
//! [`OPS_ACTION_NOTE_MAX_CHARS`]-character note. DTOs in this module never contain raw tokens,
//! token hashes, session secrets, passwords or filesystem paths: responses return ids, counts,
//! timestamps and content hashes only.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::domain::{FailureReason, RunStatus, TaskStatus};
use crate::ids::{
    AccountId, AgentTokenId, CommandId, PatId, ProjectId, RunId, SessionId, Sha256Hash, TaskId,
    WorkerId,
};
use crate::ops::{LoopCounts, OpsBackupVerificationView, ProjectLoopState, ProjectLoopStopReason};
use crate::projects::ProjectStatus;
use crate::time::Timestamp;
use crate::validation::{
    Validate, ValidationIssue, push_bounds, push_optional_text, push_required_text,
};

/// Maximum characters accepted in an Ops action's optional free-form note.
pub const OPS_ACTION_NOTE_MAX_CHARS: usize = 500;
/// Maximum length of an `Idempotency-Key` header accepted by Ops action routes.
pub const OPS_IDEMPOTENCY_KEY_MAX_CHARS: usize = 200;
/// Default page size for bounded Ops loop listings.
pub const OPS_LOOP_LIST_DEFAULT_LIMIT: u32 = 50;
/// Maximum page size for bounded Ops loop listings.
pub const OPS_LOOP_LIST_MAX_LIMIT: u32 = 200;
/// Current backup manifest format version.
pub const OPS_BACKUP_FORMAT_VERSION: u32 = 1;
/// Maximum number of artifact entries accepted from a backup manifest.
pub const OPS_BACKUP_MAX_ARTIFACT_ENTRIES: usize = 500_000;
/// Fixed relative file name of the PostgreSQL dump inside a backup directory.
pub const OPS_BACKUP_DUMP_FILE_NAME: &str = "database.dump";
/// Fixed relative directory holding the artifact blob snapshot.
pub const OPS_BACKUP_ARTIFACTS_DIR: &str = "artifacts";
/// Fixed relative file name of the backup manifest.
pub const OPS_BACKUP_MANIFEST_FILE_NAME: &str = "manifest.json";

/// Typed reason code required on every Ops admin action.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum OpsActionReasonCode {
    /// Active incident response.
    Incident,
    /// Planned maintenance window.
    Maintenance,
    /// Deploy/drain/restart operation.
    Deploy,
    /// Stuck or expired worker lease recovery.
    StuckLease,
    /// Worker compromised or untrusted.
    WorkerCompromised,
    /// Credential/token leak remediation.
    TokenLeak,
    /// Suspicious or risky session remediation.
    SessionRisk,
    /// Backup verification or restore drill.
    BackupRestore,
    /// Any other documented operator reason.
    Other,
}

impl OpsActionReasonCode {
    /// All reason codes in declaration order.
    pub const ALL: [Self; 9] = [
        Self::Incident,
        Self::Maintenance,
        Self::Deploy,
        Self::StuckLease,
        Self::WorkerCompromised,
        Self::TokenLeak,
        Self::SessionRisk,
        Self::BackupRestore,
        Self::Other,
    ];

    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Incident => "incident",
            Self::Maintenance => "maintenance",
            Self::Deploy => "deploy",
            Self::StuckLease => "stuck_lease",
            Self::WorkerCompromised => "worker_compromised",
            Self::TokenLeak => "token_leak",
            Self::SessionRisk => "session_risk",
            Self::BackupRestore => "backup_restore",
            Self::Other => "other",
        }
    }

    /// Parses a stable `snake_case` reason code.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|code| code.as_str() == value)
    }
}

impl fmt::Display for OpsActionReasonCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Project loop control action kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OpsLoopActionKind {
    /// Halt new claims while leaving active leases untouched.
    Pause,
    /// Re-enable claims.
    Resume,
    /// Stop new claims and let active leases finish.
    Drain,
}

impl OpsLoopActionKind {
    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pause => "pause",
            Self::Resume => "resume",
            Self::Drain => "drain",
        }
    }

    /// Returns the persisted loop state targeted by this action.
    #[must_use]
    pub const fn target_state(self) -> ProjectLoopState {
        match self {
            Self::Pause => ProjectLoopState::Paused,
            Self::Resume => ProjectLoopState::Active,
            Self::Drain => ProjectLoopState::Draining,
        }
    }
}

/// Stuck-run recovery action kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OpsRunActionKind {
    /// Reconcile a stuck active run with an expired/missing lease (infrastructure retry).
    Recover,
    /// Requeue a failed run through real queue/task rules.
    Retry,
}

impl OpsRunActionKind {
    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Recover => "recover",
            Self::Retry => "retry",
        }
    }
}

/// Token kind targeted by an Ops token revoke action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OpsTokenKind {
    /// Personal access token.
    Pat,
    /// Worker-bound agent token.
    AgentToken,
}

impl OpsTokenKind {
    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pat => "pat",
            Self::AgentToken => "agent_token",
        }
    }
}

fn push_note_issues(issues: &mut Vec<ValidationIssue>, note: Option<&str>) {
    push_optional_text(issues, "/note", note, OPS_ACTION_NOTE_MAX_CHARS);
    if let Some(note) = note
        && note.chars().any(char::is_control)
    {
        issues.push(ValidationIssue::body(
            "/note",
            "invalid_format",
            "Must not contain control characters.",
        ));
    }
}

/// Request body for project loop pause/resume/drain actions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpsLoopActionRequest {
    /// Typed reason code for the action (required).
    pub reason_code: OpsActionReasonCode,
    /// Optional bounded operator note (redacted before audit/logging).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Optional expected current loop revision for optimistic concurrency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for OpsLoopActionRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_note_issues(&mut issues, self.note.as_deref());
        issues
    }
}

/// Request body for stuck-run recover/retry actions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpsRunActionRequest {
    /// Typed reason code for the action (required).
    pub reason_code: OpsActionReasonCode,
    /// Optional bounded operator note (redacted before audit/logging).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Optional expected run revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_run_revision: Option<u64>,
    /// Optional expected task revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_task_revision: Option<u64>,
}

impl Validate for OpsRunActionRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_note_issues(&mut issues, self.note.as_deref());
        issues
    }
}

/// Generic reasoned request body used by revoke, verify and restore-plan actions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpsReasonedActionRequest {
    /// Typed reason code for the action (required).
    pub reason_code: OpsActionReasonCode,
    /// Optional bounded operator note (redacted before audit/logging).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl Validate for OpsReasonedActionRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_note_issues(&mut issues, self.note.as_deref());
        issues
    }
}

/// Strict query for the bounded Ops project loops listing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpsLoopListQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque pagination cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

impl Validate for OpsLoopListQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(limit) = self.limit {
            push_bounds(
                &mut issues,
                "/limit",
                u64::from(limit),
                1,
                u64::from(OPS_LOOP_LIST_MAX_LIMIT),
            );
        }
        push_optional_text(&mut issues, "/cursor", self.cursor.as_deref(), 512);
        issues
    }
}

/// Safe project loop row for Ops loop controls.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsLoopItemView {
    /// Project id.
    pub project_id: ProjectId,
    /// Project name (redacted and bounded).
    pub project_name: String,
    /// Project lifecycle status.
    pub project_status: ProjectStatus,
    /// Persisted loop state.
    pub state: ProjectLoopState,
    /// Queue/task counts from the same snapshot query.
    pub counts: LoopCounts,
    /// Machine-readable reason for an automatic configuration/auth pause.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pause_reason: Option<String>,
    /// Bounded human-readable explanation/next step for an automatic pause.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pause_detail: Option<String>,
    /// Loop revision.
    pub revision: u64,
    /// Account that last changed the loop state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_by: Option<AccountId>,
    /// Last loop update timestamp.
    pub updated_at: Timestamp,
    /// Typed stop or pause reason, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_reason: Option<ProjectLoopStopReason>,
    /// Bounded human-readable stop/pause detail.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_detail: Option<String>,
    /// When the loop was stopped, if stopped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopped_at: Option<Timestamp>,
    /// Optional wall-clock loop deadline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline_at: Option<Timestamp>,
}

/// Response for `GET /api/v1/ops/loops`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsLoopListView {
    /// Server time when the listing was generated.
    pub server_time: Timestamp,
    /// Project loops in stable project-id order.
    pub items: Vec<OpsLoopItemView>,
    /// Opaque cursor for the next page when `has_more` is true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    /// True when more loops exist beyond this page.
    pub has_more: bool,
}

/// Response for loop pause/resume/drain actions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsLoopActionResponse {
    /// Project id.
    pub project_id: ProjectId,
    /// Action kind that was requested.
    pub action: OpsLoopActionKind,
    /// Resulting persisted loop state.
    pub state: ProjectLoopState,
    /// Queue/task counts after the action.
    pub counts: LoopCounts,
    /// Loop revision after the action (unchanged on idempotent no-op).
    pub revision: u64,
    /// Last update timestamp.
    pub updated_at: Timestamp,
    /// True when the loop was already in the requested state and nothing changed.
    pub replayed: bool,
}

/// Response for stuck-run recover/retry actions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsRunActionResponse {
    /// Run id.
    pub run_id: RunId,
    /// Owning task id.
    pub task_id: TaskId,
    /// Owning project id.
    pub project_id: ProjectId,
    /// Action kind that was requested.
    pub action: OpsRunActionKind,
    /// Run status after the action.
    pub run_status: RunStatus,
    /// Failure reason recorded on the failed run when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_reason: Option<FailureReason>,
    /// Task status after the action.
    pub task_status: TaskStatus,
    /// Normal agent attempts used by the task after the action.
    pub attempts_used: u32,
    /// Infrastructure failures spent by the task after the action.
    pub infra_attempts: u32,
    /// Active or newly queued `run_task` command id when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_command_id: Option<CommandId>,
    /// True when the action found the work already reconciled/requeued.
    pub replayed: bool,
}

/// Response for worker revoke actions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsWorkerRevokeResponse {
    /// Worker id.
    pub worker_id: WorkerId,
    /// Revocation timestamp (existing timestamp on replay).
    pub revoked_at: Timestamp,
    /// Persisted worker status after revocation (`offline`).
    pub status: String,
    /// Number of bound agent tokens revoked in the same transaction.
    pub revoked_agent_tokens: u64,
    /// Unexpired command and Git checkout leases awaiting expiry or recovery.
    pub active_leases: u64,
    /// True when the worker was already revoked.
    pub replayed: bool,
}

/// Request body for `POST /api/v1/ops/actions/workers/{worker_id}/capacity`.
///
/// Override fields use the three-state PATCH convention: omitted = unchanged, explicit `null` =
/// clear the override, a positive integer = set the override. The worker applies the persisted
/// desired overrides from its next heartbeat/registration response without a restart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpsWorkerCapacityRequest {
    /// Typed reason code for the action (required).
    pub reason_code: OpsActionReasonCode,
    /// Optional bounded operator note (redacted before audit/logging).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Capacity override: omitted = unchanged, `null` = clear, value = set (clamped to hardware
    /// recommendation by the worker).
    #[serde(
        default,
        deserialize_with = "crate::common::deserialize_double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub capacity_override: Option<Option<u32>>,
    /// Build/verify/render capacity override: omitted = unchanged, `null` = clear, value = set.
    #[serde(
        default,
        deserialize_with = "crate::common::deserialize_double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub build_capacity_override: Option<Option<u32>>,
}

impl Validate for OpsWorkerCapacityRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_note_issues(&mut issues, self.note.as_deref());
        if self.capacity_override.is_none() && self.build_capacity_override.is_none() {
            issues.push(ValidationIssue::body(
                "/capacity_override",
                "required",
                "At least one of capacity_override or build_capacity_override must be provided.",
            ));
        }
        if let Some(Some(value)) = self.capacity_override {
            push_bounds(
                &mut issues,
                "/capacity_override",
                u64::from(value),
                1,
                u64::from(crate::worker::MAX_WORKER_CAPACITY_OVERRIDE),
            );
        }
        if let Some(Some(value)) = self.build_capacity_override {
            push_bounds(
                &mut issues,
                "/build_capacity_override",
                u64::from(value),
                u64::from(crate::worker::MIN_WORKER_BUILD_CAPACITY_SLOTS),
                u64::from(crate::worker::MAX_WORKER_BUILD_CAPACITY_SLOTS),
            );
        }
        issues
    }
}

/// Response for worker capacity-override actions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsWorkerCapacityResponse {
    /// Worker id.
    pub worker_id: WorkerId,
    /// Effective reported capacity slots after the action.
    pub capacity_slots: u32,
    /// Hardware-recommended capacity slots reported by the worker.
    pub recommended_capacity_slots: u32,
    /// Effective reported heavy build/verify/render capacity slots.
    pub build_capacity_slots: u32,
    /// Persisted desired capacity override after the action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capacity_override: Option<u32>,
    /// Persisted desired build-capacity override after the action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build_capacity_override: Option<u32>,
    /// True when at least one persisted override value changed.
    pub changed: bool,
    /// Worker row update timestamp.
    pub updated_at: Timestamp,
    /// True when an idempotent replay returned the stored response.
    pub replayed: bool,
}

/// Maximum characters accepted in a worker/project name confirmation.
pub const OPS_WORKER_PROJECT_CONFIRM_MAX_CHARS: usize = 200;

/// Request body for `POST /api/v1/ops/actions/workers/{worker_id}/project-allowlist`.
///
/// Extends one existing bound worker's agent-token project allowlist by exactly one active
/// project whose loop is paused or stopped. The operator explicitly confirms both the exact
/// project and worker names; the worker identity, token secret, scopes, expiry and team grants
/// are never changed and the project loop is not started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpsWorkerProjectAllowRequest {
    /// Typed reason code for the action (required).
    pub reason_code: OpsActionReasonCode,
    /// Optional bounded operator note (redacted before audit/logging).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Active target project outside the worker's current allowlist.
    pub project_id: ProjectId,
    /// Exact selected project name (trimmed, case-sensitive) for explicit confirmation.
    pub confirm_project_name: String,
    /// Exact worker name (trimmed, case-sensitive) for explicit confirmation.
    pub confirm_worker_name: String,
}

impl Validate for OpsWorkerProjectAllowRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_note_issues(&mut issues, self.note.as_deref());
        for (path, value) in [
            ("/confirm_project_name", self.confirm_project_name.as_str()),
            ("/confirm_worker_name", self.confirm_worker_name.as_str()),
        ] {
            let trimmed = value.trim();
            push_required_text(
                &mut issues,
                path,
                trimmed,
                OPS_WORKER_PROJECT_CONFIRM_MAX_CHARS,
            );
            if trimmed.chars().any(char::is_control) {
                issues.push(ValidationIssue::body(
                    path,
                    "invalid_format",
                    "Must not contain control characters.",
                ));
            }
        }
        issues
    }
}

/// Response for worker project-allowlist extension actions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsWorkerProjectAllowResponse {
    /// Existing worker id (identity is unchanged).
    pub worker_id: WorkerId,
    /// Project added to (or already present in) the bound agent-token allowlist.
    pub project_id: ProjectId,
    /// Safe project name.
    pub project_name: String,
    /// True when a new `agent_token_projects` row was inserted.
    pub added: bool,
    /// Total projects now allowed for the bound agent token.
    pub allowlist_count: u64,
    /// True when the project was already allowed and no row was inserted.
    pub replayed: bool,
}

/// Response for PAT revoke actions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsPatRevokeResponse {
    /// PAT metadata id.
    pub token_id: PatId,
    /// Owning account id.
    pub account_id: AccountId,
    /// Revocation timestamp.
    pub revoked_at: Timestamp,
    /// True when the token was already revoked.
    pub replayed: bool,
}

/// Response for agent-token revoke actions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsAgentTokenRevokeResponse {
    /// Agent token metadata id.
    pub token_id: AgentTokenId,
    /// Bound worker id when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_id: Option<WorkerId>,
    /// Revocation timestamp.
    pub revoked_at: Timestamp,
    /// True when the token was already revoked.
    pub replayed: bool,
}

/// Response for single-session revoke actions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsSessionRevokeResponse {
    /// Session id.
    pub session_id: SessionId,
    /// Owning account id.
    pub account_id: AccountId,
    /// Revocation timestamp.
    pub revoked_at: Timestamp,
    /// True when the revoked session is the caller's current session.
    pub revoked_current_session: bool,
    /// True when the session was already revoked.
    pub replayed: bool,
}

/// Response for revoke-all-sessions-for-account actions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsAccountSessionsRevokeResponse {
    /// Target account id.
    pub account_id: AccountId,
    /// Number of active sessions revoked by this action.
    pub revoked_count: u64,
    /// True when the caller's own current session was among the revoked sessions.
    pub includes_current_session: bool,
    /// True when no active sessions were revoked (already revoked/expired).
    pub replayed: bool,
}

/// Response for the Ops backup verification action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsBackupVerifyResponse {
    /// Verification timestamp.
    pub verified_at: Timestamp,
    /// True when every referenced blob exists with matching hash/size and no unsafe path.
    pub healthy: bool,
    /// Deterministic digest of artifact metadata rows (hex; safe non-secret checksum).
    pub metadata_digest: String,
    /// Safe counts-only verification report.
    pub report: OpsBackupVerificationView,
    /// True when this response is an idempotent replay.
    pub replayed: bool,
}

/// Ordered, safe restore drill plan returned by the restore-drill plan action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsRestoreDrillPlanView {
    /// Plan format version.
    pub plan_version: u32,
    /// Always true: restoring live/host data requires explicit owner approval.
    pub requires_owner_approval: bool,
    /// Always true: automated drills target disposable databases and temp artifact roots only.
    pub uses_disposable_database_and_artifact_root: bool,
    /// Safe ordered operator steps (no host paths or credentials).
    pub steps: Vec<String>,
    /// Redacted CLI command template using environment variables for credentials.
    pub cli_command_template: String,
    /// Verification checks that must pass before the drill is considered complete.
    pub verification_checks: Vec<String>,
}

/// Response for the restore drill plan action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsRestoreDrillPlanResponse {
    /// Safe ordered plan.
    pub plan: OpsRestoreDrillPlanView,
    /// True when this response is an idempotent replay.
    pub replayed: bool,
}

// ---------------------------------------------------------------------------
// Backup manifest and verification contracts (shared by server Ops API and CLI)
// ---------------------------------------------------------------------------

/// Row counts for core tables captured in a backup manifest.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpsBackupTableCounts {
    /// Accounts table row count.
    pub accounts: u64,
    /// Projects table row count.
    pub projects: u64,
    /// Tasks table row count.
    pub tasks: u64,
    /// Runs table row count.
    pub runs: u64,
    /// Workers table row count.
    pub workers: u64,
    /// Artifacts metadata row count (including tombstones).
    pub artifacts: u64,
    /// Audit events row count.
    pub audit_events: u64,
    /// Realtime events row count.
    pub events: u64,
}

impl OpsBackupTableCounts {
    /// Returns true when every field matches `other`.
    #[must_use]
    pub const fn matches(&self, other: &Self) -> bool {
        self.accounts == other.accounts
            && self.projects == other.projects
            && self.tasks == other.tasks
            && self.runs == other.runs
            && self.workers == other.workers
            && self.artifacts == other.artifacts
            && self.audit_events == other.audit_events
            && self.events == other.events
    }

    /// Returns stable field names whose counts differ from `other`.
    #[must_use]
    pub fn mismatched_fields(&self, other: &Self) -> Vec<&'static str> {
        let mut fields = Vec::new();
        if self.accounts != other.accounts {
            fields.push("accounts");
        }
        if self.projects != other.projects {
            fields.push("projects");
        }
        if self.tasks != other.tasks {
            fields.push("tasks");
        }
        if self.runs != other.runs {
            fields.push("runs");
        }
        if self.workers != other.workers {
            fields.push("workers");
        }
        if self.artifacts != other.artifacts {
            fields.push("artifacts");
        }
        if self.audit_events != other.audit_events {
            fields.push("audit_events");
        }
        if self.events != other.events {
            fields.push("events");
        }
        fields
    }
}

/// Database metadata summary captured in a backup manifest and compared after restore.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpsBackupDatabaseSummary {
    /// Core table row counts.
    pub table_counts: OpsBackupTableCounts,
    /// Total artifact metadata rows (including tombstones).
    pub total_artifacts: u64,
    /// Active artifact metadata rows.
    pub active_artifacts: u64,
    /// Soft-deleted artifact metadata rows.
    pub soft_deleted_artifacts: u64,
    /// Purged artifact tombstones.
    pub purged_artifacts: u64,
    /// Logical metadata bytes of non-purged artifacts.
    pub total_metadata_bytes: u64,
    /// Deterministic artifact metadata digest (hex; safe non-secret checksum).
    pub metadata_digest: String,
    /// Highest applied database migration version (0 when unknown).
    pub migration_version: u64,
}

impl OpsBackupDatabaseSummary {
    /// Verifies internal artifact count invariants.
    #[must_use]
    pub const fn counts_consistent(&self) -> bool {
        self.active_artifacts
            .saturating_add(self.soft_deleted_artifacts)
            .saturating_add(self.purged_artifacts)
            == self.total_artifacts
            && self.table_counts.artifacts == self.total_artifacts
    }
}

/// One content-addressed artifact blob recorded in a backup manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpsBackupArtifactEntry {
    /// Canonical content-addressed storage key (`sha256/<aa>/<bb>/<64 hex>`).
    pub storage_key: String,
    /// Content hash of the blob.
    pub sha256: Sha256Hash,
    /// Blob byte size.
    pub size_bytes: u64,
}

/// Backup file (dump or manifest companion) descriptor with hash and size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpsBackupFileEntry {
    /// Simple relative file name inside the backup directory (no path separators).
    pub file: String,
    /// Content hash of the file.
    pub sha256: Sha256Hash,
    /// File byte size.
    pub size_bytes: u64,
}

/// Strict backup manifest written by `atrium-cli ops backup create`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpsBackupManifest {
    /// Manifest format version (currently [`OPS_BACKUP_FORMAT_VERSION`]).
    pub format_version: u32,
    /// Backup creation timestamp.
    pub created_at: Timestamp,
    /// Database metadata summary at snapshot time.
    pub database: OpsBackupDatabaseSummary,
    /// PostgreSQL dump descriptor.
    pub dump: OpsBackupFileEntry,
    /// Artifact blob entries sorted by `storage_key`.
    pub artifacts: Vec<OpsBackupArtifactEntry>,
}

/// Returns true when `value` is a canonical content-addressed artifact storage key.
#[must_use]
pub fn is_ops_backup_storage_key(value: &str) -> bool {
    let Some(rest) = value.strip_prefix("sha256/") else {
        return false;
    };
    let parts: Vec<&str> = rest.split('/').collect();
    if parts.len() != 3 {
        return false;
    }
    let (aa, bb, file) = (parts[0], parts[1], parts[2]);
    aa.len() == 2
        && bb.len() == 2
        && file.len() == 64
        && [aa, bb, file].iter().all(|part| {
            part.bytes()
                .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
        })
        && file.starts_with(aa)
        && &file[2..4] == bb
}

fn push_simple_file_issue(issues: &mut Vec<ValidationIssue>, path: &str, value: &str) {
    let valid = !value.is_empty()
        && value.chars().count() <= 200
        && value != "."
        && value != ".."
        && !value.contains(['/', '\\', ':', '\0'])
        && !value.chars().any(char::is_control);
    if !valid {
        issues.push(ValidationIssue::body(
            path,
            "invalid_format",
            "Must be a simple relative file name without path separators.",
        ));
    }
}

impl Validate for OpsBackupFileEntry {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_simple_file_issue(&mut issues, "/file", &self.file);
        issues
    }
}

impl Validate for OpsBackupDatabaseSummary {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if !self.metadata_digest.is_empty()
            && (self.metadata_digest.len() > 128
                || !self
                    .metadata_digest
                    .bytes()
                    .all(|byte| byte.is_ascii_hexdigit() || byte == b'-' || byte == b'_'))
        {
            issues.push(ValidationIssue::body(
                "/metadata_digest",
                "invalid_format",
                "Must be a bounded hexadecimal digest.",
            ));
        }
        if !self.counts_consistent() {
            issues.push(ValidationIssue::body(
                "/total_artifacts",
                "inconsistent_counts",
                "Artifact status counts must sum to total_artifacts.",
            ));
        }
        issues
    }
}

impl Validate for OpsBackupManifest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.format_version != OPS_BACKUP_FORMAT_VERSION {
            issues.push(ValidationIssue::body(
                "/format_version",
                "invalid_enum",
                "Unsupported backup manifest format version.",
            ));
        }
        issues.extend(self.database.validation_issues());
        issues.extend(self.dump.validation_issues());
        if self.artifacts.len() > OPS_BACKUP_MAX_ARTIFACT_ENTRIES {
            issues.push(ValidationIssue::body(
                "/artifacts",
                "too_many_items",
                "Backup manifest contains too many artifact entries.",
            ));
        }
        let mut previous: Option<&str> = None;
        for (index, entry) in self.artifacts.iter().enumerate() {
            let path = format!("/artifacts/{index}/storage_key");
            if !is_ops_backup_storage_key(&entry.storage_key) {
                issues.push(ValidationIssue::body(
                    path,
                    "invalid_format",
                    "Must be a canonical content-addressed artifact storage key.",
                ));
            }
            if let Some(prev) = previous
                && prev >= entry.storage_key.as_str()
            {
                issues.push(ValidationIssue::body(
                    "/artifacts",
                    "not_sorted_or_duplicate",
                    "Artifact entries must be unique and sorted by storage_key.",
                ));
            }
            previous = Some(entry.storage_key.as_str());
        }
        issues
    }
}

/// Result of checking the PostgreSQL dump file referenced by a manifest.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsBackupFileCheck {
    /// Dump file exists as a regular non-symlink file.
    pub present: bool,
    /// Dump file size matches the manifest.
    pub size_ok: bool,
    /// Dump file SHA-256 matches the manifest.
    pub sha256_ok: bool,
}

/// Result of checking every artifact file against the manifest.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsBackupArtifactCheck {
    /// Artifact entries expected by the manifest.
    pub expected: u64,
    /// Artifact files present with matching size and SHA-256.
    pub verified: u64,
    /// Expected artifact files missing from the backup.
    pub missing: u64,
    /// Expected artifact files with size or hash mismatch.
    pub corrupt: u64,
    /// Unexpected extra files found under the backup artifact root.
    pub extra: u64,
    /// Symlinks/unsafe entries observed while scanning the backup artifact root.
    pub unsafe_entries: u64,
    /// Total verified artifact bytes.
    pub total_bytes: u64,
}

/// Result of comparing a backup's database metadata against a live/restored database.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsBackupDatabaseCheck {
    /// True when a database check was performed.
    pub checked: bool,
    /// True when core table counts match the manifest.
    pub table_counts_match: bool,
    /// True when artifact metadata digest matches the manifest.
    pub metadata_digest_matches: bool,
    /// True when the DB + backup artifact root `verify_backup` report is healthy.
    pub artifacts_healthy: bool,
    /// Safe counts-only artifact verification report when checked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verification: Option<OpsBackupVerificationView>,
}

/// Result of `atrium-cli ops backup verify` (and shared verification service).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsBackupVerifyResult {
    /// Manifest format version.
    pub format_version: u32,
    /// Verification timestamp.
    pub verified_at: Timestamp,
    /// True when the manifest, dump, artifact snapshot and (when checked) database all match.
    pub valid: bool,
    /// True when the manifest parsed and passed strict validation.
    pub manifest_valid: bool,
    /// PostgreSQL dump file check.
    pub dump: OpsBackupFileCheck,
    /// Artifact snapshot check.
    pub artifacts: OpsBackupArtifactCheck,
    /// Database metadata check.
    pub database: OpsBackupDatabaseCheck,
    /// Safe deterministic issue codes (never contain paths, credentials or file contents).
    pub issues: Vec<String>,
}

/// Result of `atrium-cli ops backup create`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsBackupCreateResult {
    /// Manifest format version.
    pub format_version: u32,
    /// Backup creation timestamp.
    pub created_at: Timestamp,
    /// SHA-256 of the written manifest file.
    pub manifest_sha256: Sha256Hash,
    /// SHA-256 of the database dump file.
    pub dump_sha256: Sha256Hash,
    /// Number of artifact blobs copied into the backup.
    pub artifacts_copied: u64,
    /// Total artifact bytes copied.
    pub artifact_bytes: u64,
    /// Database metadata summary captured in the manifest.
    pub database: OpsBackupDatabaseSummary,
}

/// Result of `atrium-cli ops backup restore-drill`.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsRestoreDrillResult {
    /// Manifest format version.
    pub format_version: u32,
    /// Drill verification timestamp.
    pub verified_at: Timestamp,
    /// True when the restore and verification completed successfully.
    pub completed: bool,
    /// True when the restore targeted a newly created clean disposable database.
    pub restored_clean_database: bool,
    /// Number of artifact blobs restored into the clean artifact root.
    pub artifacts_copied: u64,
    /// Total restored artifact bytes.
    pub artifact_bytes: u64,
    /// True when restored core table counts match the manifest.
    pub table_counts_match: bool,
    /// True when the restored artifact metadata digest matches the manifest.
    pub metadata_digest_matches: bool,
    /// Safe counts-only artifact verification report of the restored DB + root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verification: Option<OpsBackupVerificationView>,
    /// True when the disposable database and temp artifact root were removed.
    pub cleanup_completed: bool,
    /// Safe deterministic issue codes (no paths, credentials or file contents).
    pub issues: Vec<String>,
}

/// Ensures a reason-note pair is bounded and free of control characters.
///
/// # Errors
///
/// Returns deterministic validation issues for an over-long or control-character note.
pub fn validate_ops_action_note(note: Option<&str>) -> Result<(), Vec<ValidationIssue>> {
    let mut issues = Vec::new();
    push_note_issues(&mut issues, note);
    if issues.is_empty() {
        Ok(())
    } else {
        crate::validation::sort_issues(&mut issues);
        Err(issues)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(value: &str) -> Timestamp {
        Timestamp::parse(value).expect("timestamp")
    }

    #[test]
    fn reason_codes_round_trip_all_known_values() {
        for code in OpsActionReasonCode::ALL {
            assert_eq!(OpsActionReasonCode::parse(code.as_str()), Some(code));
            let json = serde_json::to_value(code).expect("serialize");
            assert_eq!(json, serde_json::Value::String(code.as_str().to_owned()));
            let parsed: OpsActionReasonCode = serde_json::from_value(json).expect("deserialize");
            assert_eq!(parsed, code);
        }
        assert_eq!(OpsActionReasonCode::parse("not_a_reason"), None);
    }

    #[test]
    fn requests_are_strict_and_bound_notes() {
        assert!(
            serde_json::from_str::<OpsReasonedActionRequest>(r#"{"reason_code":"other"}"#).is_ok()
        );
        assert!(
            serde_json::from_str::<OpsReasonedActionRequest>(
                r#"{"reason_code":"other","token":"atr_pat_TEST_secret"}"#
            )
            .is_err()
        );
        assert!(
            serde_json::from_str::<OpsLoopActionRequest>(
                r#"{"reason_code":"not_a_code","note":"x"}"#
            )
            .is_err()
        );
        let request = OpsReasonedActionRequest {
            reason_code: OpsActionReasonCode::Maintenance,
            note: Some("x".repeat(OPS_ACTION_NOTE_MAX_CHARS + 1)),
        };
        let issues = request.validate().expect_err("note too long");
        assert!(issues.iter().any(|issue| issue.path == "/note"));
        let control = OpsReasonedActionRequest {
            reason_code: OpsActionReasonCode::Other,
            note: Some("line\nbreak".to_owned()),
        };
        assert!(control.validate().is_err());
        assert!(
            OpsReasonedActionRequest {
                reason_code: OpsActionReasonCode::Deploy,
                note: Some("planned rolling restart".to_owned()),
            }
            .validate()
            .is_ok()
        );
    }

    #[test]
    fn manifest_validation_checks_format_keys_order_and_digest() {
        let digest = "sha256:".to_owned() + &"a".repeat(64);
        let key = format!(
            "sha256/{}/{}/{}",
            "ab",
            "cd",
            "ab".to_owned() + "cd" + &"e".repeat(60)
        );
        let manifest = OpsBackupManifest {
            format_version: OPS_BACKUP_FORMAT_VERSION,
            created_at: ts("2026-12-15T12:00:00.000Z"),
            database: OpsBackupDatabaseSummary {
                table_counts: OpsBackupTableCounts::default(),
                total_artifacts: 0,
                active_artifacts: 0,
                soft_deleted_artifacts: 0,
                purged_artifacts: 0,
                total_metadata_bytes: 0,
                metadata_digest: "abcdef0123456789".to_owned(),
                migration_version: 16,
            },
            dump: OpsBackupFileEntry {
                file: OPS_BACKUP_DUMP_FILE_NAME.to_owned(),
                sha256: Sha256Hash::parse(&digest).expect("hash"),
                size_bytes: 10,
            },
            artifacts: vec![OpsBackupArtifactEntry {
                storage_key: key,
                sha256: Sha256Hash::parse(&digest).expect("hash"),
                size_bytes: 4,
            }],
        };
        assert!(manifest.validate().is_ok());
        let mut bad = manifest.clone();
        bad.format_version = 2;
        assert!(bad.validate().is_err());
        let mut traversal = manifest.clone();
        traversal.dump.file = "../database.dump".to_owned();
        assert!(traversal.validate().is_err());
        let mut unsorted = manifest;
        unsorted.artifacts.push(OpsBackupArtifactEntry {
            storage_key: format!(
                "sha256/{}/{}/{}",
                "aa",
                "bb",
                "aa".to_owned() + "bb" + &"c".repeat(60)
            ),
            sha256: Sha256Hash::parse(&digest).expect("hash"),
            size_bytes: 1,
        });
        assert!(unsorted.validate().is_err());
        assert!(is_ops_backup_storage_key(&format!(
            "sha256/{}/{}/{}",
            "ab",
            "cd",
            "ab".to_owned() + "cd" + &"e".repeat(60)
        )));
        assert!(!is_ops_backup_storage_key("../escape"));
    }
}

//! Additive wire contracts for read-only audit reports, findings and remediation links (P3-06).
//!
//! The structured audit report is a strict JSON object (`deny_unknown_fields`) produced by the
//! worker for `TaskKind::Audit` runs and persisted transactionally by the server. Validation and
//! redaction helpers here are shared by the worker parser, the server completion hook and tests,
//! so caps, severity allowlist, deterministic finding keys and remediation planning have a single
//! definition.
//!
//! # Deterministic agent JSON contract
//!
//! ```json
//! {
//!   "schema_version": 1,
//!   "summary": "Non-empty plain-text summary.",
//!   "scope": {
//!     "description": "What was audited.",
//!     "paths": ["src/lib.rs"]
//!   },
//!   "findings": [
//!     {
//!       "finding_key": "stable-kebab-key",
//!       "severity": "high",
//!       "title": "Optional short title",
//!       "description": "What is wrong and why it matters.",
//!       "evidence_refs": ["src/lib.rs:42", "artifact:sha256:..."],
//!       "recommended_remediation": "What to change."
//!     }
//!   ]
//! }
//! ```
//!
//! * `summary` and `scope.description` are required and non-empty.
//! * A report may contain zero findings (a clean audit) when summary/scope are present; an empty,
//!   missing or malformed report is classified as `audit_report_invalid` (configuration block, no
//!   fake completion).
//! * `finding_key` is a stable lowercase kebab-case slug (`^[a-z0-9]+(?:-[a-z0-9]+)*$`, max 64
//!   characters) unique within the report. [`derive_finding_key`] builds a deterministic key from
//!   free text when an explicit key is not supplied by a caller.
//! * Severity is one of `critical`, `high`, `medium`, `low`, `info`.
//! * Free text and evidence refs are redacted with the shared `atrium-core::redaction` rules before
//!   persistence/emission; absolute host paths and secrets are never accepted or returned.
//!
//! Event type constants and payload structs for `audit.report_created` and
//! `audit.remediation_created` are defined here additively; orchestrator change control adds them
//! to the known event registry and regenerated schema artifacts.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use atrium_core::redaction::{RedactionConfig, bound_text};

use crate::common::CursorPage;
use crate::domain::TaskStatus;
use crate::ids::{
    AccountId, AuditRequestId, ProjectId, RunId, TaskId, WireIdError, is_canonical_uuid_v7,
};
use crate::tasks::{MAX_TASK_TEXT_CHARS, TaskView};
use crate::time::Timestamp;
use crate::validation::{
    Validate, ValidationIssue, push_bounds, push_bounds_i64, push_optional_text,
};
use crate::worker::WorkerArtifactRef;

/// Current structured audit report schema version.
pub const AUDIT_REPORT_SCHEMA_VERSION: u32 = 1;
/// Event type emitted when a validated audit report is persisted.
pub const AUDIT_REPORT_CREATED_EVENT: &str = "audit.report_created";
/// Event type emitted when remediation tasks are linked to audit findings.
pub const AUDIT_REMEDIATION_CREATED_EVENT: &str = "audit.remediation_created";
/// Event type emitted when an audit finding is dismissed.
pub const AUDIT_FINDING_DISMISSED_EVENT: &str = "audit.finding_dismissed";
/// Event type emitted when a dismissed audit finding is restored.
pub const AUDIT_FINDING_RESTORED_EVENT: &str = "audit.finding_restored";
/// Event type emitted when an audit request + audit task are created.
pub const AUDIT_REQUEST_CREATED_EVENT: &str = "audit.request_created";
/// Default deterministic acceptance criteria for audit request tasks.
pub const AUDIT_REQUEST_ACCEPTANCE_CRITERIA: &str =
    "A structured findings report with evidence and suggested remediation; no project changes.";

/// Maximum characters of the report summary.
pub const MAX_AUDIT_SUMMARY_CHARS: usize = 4_000;
/// Maximum characters of the scope description.
pub const MAX_AUDIT_SCOPE_CHARS: usize = 2_000;
/// Maximum number of scope paths.
pub const MAX_AUDIT_SCOPE_PATHS: usize = 100;
/// Maximum number of findings in one report.
pub const MAX_AUDIT_FINDINGS: usize = 100;
/// Maximum characters of a deterministic finding key.
pub const MAX_AUDIT_FINDING_KEY_CHARS: usize = 64;
/// Maximum characters of an optional finding title.
pub const MAX_AUDIT_FINDING_TITLE_CHARS: usize = 200;
/// Maximum characters of a finding description or recommended remediation.
pub const MAX_AUDIT_FINDING_TEXT_CHARS: usize = 4_000;
/// Maximum number of evidence references per finding.
pub const MAX_AUDIT_EVIDENCE_REFS: usize = 20;
/// Maximum characters of one evidence reference.
pub const MAX_AUDIT_EVIDENCE_REF_CHARS: usize = 512;
/// Maximum serialized UTF-8 bytes of a validated audit report payload.
pub const MAX_AUDIT_REPORT_BYTES: usize = 64 * 1024;
/// Maximum raw UTF-8 bytes accepted before redaction (prevents oversized parse work).
pub const MAX_AUDIT_REPORT_INPUT_BYTES: usize = 256 * 1024;
/// Maximum number of findings selected for one remediation request.
pub const MAX_AUDIT_REMEDIATION_TASKS: usize = MAX_AUDIT_FINDINGS;
/// Maximum characters of an optional finding dismiss reason.
pub const MAX_AUDIT_DISMISS_REASON_CHARS: usize = 2_000;
/// Maximum characters of an optional audit request focus note.
pub const MAX_AUDIT_FOCUS_CHARS: usize = 2_000;
/// Minimum auto-created remediation task cap per audit request.
pub const MIN_AUDIT_AUTO_MAX_TASKS: u32 = 1;
/// Maximum auto-created remediation task cap per audit request.
pub const MAX_AUDIT_AUTO_MAX_TASKS: u32 = 20;
/// Default auto-created remediation task cap per audit request.
pub const DEFAULT_AUDIT_AUTO_MAX_TASKS: u32 = 8;
/// Maximum optional per-audit-task budget cap in micros (1,000,000 USD).
pub const MAX_AUDIT_BUDGET_MICROS: u64 = 1_000_000_000_000;

/// Strict prompt contract appended to the server-rendered agent prompt for audit runs.
pub const AUDIT_REPORT_PROMPT_CONTRACT: &str = r#"=== AUDIT REPORT CONTRACT ===
This is a read-only audit. Do not edit or create repository files, do not create commits or branches, and never merge or push. The worker verifies that the worktree and repository remain unchanged; any modification fails the audit run.
When finished, return exactly one JSON object and nothing else (no markdown fences, no commentary):
{"schema_version":1,"summary":"non-empty summary","scope":{"description":"what was audited","paths":["relative/path"]},"findings":[{"finding_key":"stable-kebab-key","severity":"critical|high|medium|low|info","title":"short title","description":"finding description","evidence_refs":["relative/path:line","artifact:sha256:..."],"recommended_remediation":"what to change"}]}
Rules:
- summary and scope.description are required and non-empty.
- findings may be empty only when the audit found no issues.
- finding_key is a stable lowercase kebab-case key (a-z0-9 with single hyphens, max 64 chars), unique in the report.
- severity must be one of: critical, high, medium, low, info.
- title, description, evidence_refs and recommended_remediation must not contain credentials, tokens, passwords, private keys or absolute host paths; secrets are redacted.
- caps: up to 100 findings, 20 evidence refs per finding, summary <= 4000 chars, finding text <= 4000 chars, report <= 64 KiB.
"#;

/// Stable identifier of a persisted audit report (`UUIDv7`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct AuditReportId(Uuid);

impl AuditReportId {
    /// Creates an audit report id from a UUID value.
    #[must_use]
    pub const fn from_uuid(value: Uuid) -> Self {
        Self(value)
    }

    /// Returns the underlying UUID.
    #[must_use]
    pub const fn as_uuid(self) -> Uuid {
        self.0
    }

    /// Parses a canonical lowercase hyphenated `UUIDv7` string.
    ///
    /// # Errors
    ///
    /// Returns [`WireIdError`] when the value is not canonical `UUIDv7` text.
    pub fn parse(value: &str) -> Result<Self, WireIdError> {
        if !is_canonical_uuid_v7(value) {
            return Err(WireIdError::InvalidFormat);
        }
        Uuid::parse_str(value)
            .map(Self)
            .map_err(|_| WireIdError::InvalidFormat)
    }
}

impl From<Uuid> for AuditReportId {
    fn from(value: Uuid) -> Self {
        Self(value)
    }
}

impl From<AuditReportId> for Uuid {
    fn from(value: AuditReportId) -> Self {
        value.0
    }
}

impl fmt::Display for AuditReportId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0.hyphenated())
    }
}

impl FromStr for AuditReportId {
    type Err = WireIdError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl TryFrom<String> for AuditReportId {
    type Error = WireIdError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<AuditReportId> for String {
    fn from(value: AuditReportId) -> Self {
        value.to_string()
    }
}

impl JsonSchema for AuditReportId {
    fn schema_name() -> Cow<'static, str> {
        "AuditReportId".into()
    }

    fn schema_id() -> Cow<'static, str> {
        concat!(module_path!(), "::AuditReportId").into()
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "format": "uuid",
            "pattern": crate::ids::UUID_V7_PATTERN,
            "description": "UUIDv7 string identifier (audit report id).",
        })
    }
}

/// Severity allowlist for audit findings.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum AuditFindingSeverity {
    /// Critical security, data-loss or safety issue.
    Critical,
    /// High-impact issue requiring prompt remediation.
    High,
    /// Medium-impact issue.
    Medium,
    /// Low-impact issue.
    Low,
    /// Informational note.
    Info,
}

impl AuditFindingSeverity {
    /// Every severity in descending order of impact.
    pub const ALL: &'static [Self] = &[
        Self::Critical,
        Self::High,
        Self::Medium,
        Self::Low,
        Self::Info,
    ];

    /// Returns the stable lowercase wire/database name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Critical => "critical",
            Self::High => "high",
            Self::Medium => "medium",
            Self::Low => "low",
            Self::Info => "info",
        }
    }

    /// Parses a wire/query/database severity name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "critical" => Some(Self::Critical),
            "high" => Some(Self::High),
            "medium" => Some(Self::Medium),
            "low" => Some(Self::Low),
            "info" => Some(Self::Info),
            _ => None,
        }
    }
}

impl fmt::Display for AuditFindingSeverity {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Durable remediation workflow status of an audit finding.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum AuditFindingStatus {
    /// Finding has no remediation task and is not dismissed.
    #[default]
    Open,
    /// Finding is linked to a remediation task.
    Created,
    /// Finding was dismissed with an optional bounded reason.
    Dismissed,
}

impl AuditFindingStatus {
    /// Every finding status in workflow order.
    pub const ALL: &'static [Self] = &[Self::Open, Self::Created, Self::Dismissed];

    /// Returns the stable lowercase wire/database name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Created => "created",
            Self::Dismissed => "dismissed",
        }
    }

    /// Parses a wire/database status name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "open" => Some(Self::Open),
            "created" => Some(Self::Created),
            "dismissed" => Some(Self::Dismissed),
            _ => None,
        }
    }
}

impl fmt::Display for AuditFindingStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// What a read-only audit request inspects.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum AuditScopeKind {
    /// Repository code, configuration, tests and verification gaps.
    #[default]
    Code,
    /// Documentation, runbooks, guides and their accuracy against the repository.
    Docs,
    /// Both code and documentation.
    All,
}

impl AuditScopeKind {
    /// Every scope in display order.
    pub const ALL: &'static [Self] = &[Self::Code, Self::Docs, Self::All];

    /// Returns the stable lowercase wire/database name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Code => "code",
            Self::Docs => "docs",
            Self::All => "all",
        }
    }

    /// Parses a wire/database scope name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "code" => Some(Self::Code),
            "docs" => Some(Self::Docs),
            "all" => Some(Self::All),
            _ => None,
        }
    }

    /// Human-readable scope label used in derived audit task titles and prompts.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Code => "Code",
            Self::Docs => "Docs",
            Self::All => "All",
        }
    }
}

impl fmt::Display for AuditScopeKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// How an audit report's findings become remediation tasks.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum AuditCreationMode {
    /// Persist the report and wait for a human to select findings.
    #[default]
    ReportOnly,
    /// Create remediation tasks automatically for findings at or above the threshold, up to the
    /// configured maximum.
    AutoCreate,
}

impl AuditCreationMode {
    /// Every mode in display order.
    pub const ALL: &'static [Self] = &[Self::ReportOnly, Self::AutoCreate];

    /// Returns the stable lowercase wire/database name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ReportOnly => "report_only",
            Self::AutoCreate => "auto_create",
        }
    }

    /// Parses a wire/database mode name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "report_only" => Some(Self::ReportOnly),
            "auto_create" => Some(Self::AutoCreate),
            _ => None,
        }
    }
}

impl fmt::Display for AuditCreationMode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

const fn default_audit_auto_threshold() -> AuditFindingSeverity {
    AuditFindingSeverity::High
}

const fn default_audit_auto_max_tasks() -> u32 {
    DEFAULT_AUDIT_AUTO_MAX_TASKS
}

/// `POST /api/v1/projects/{project_id}/audit-requests` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AuditRequestStartRequest {
    /// What the read-only audit inspects.
    #[serde(default)]
    pub scope: AuditScopeKind,
    /// Whether findings become remediation tasks automatically or wait for a human.
    #[serde(default)]
    pub mode: AuditCreationMode,
    /// Minimum severity that auto-create treats as eligible (at or above in urgency).
    #[serde(default = "default_audit_auto_threshold")]
    pub auto_threshold: AuditFindingSeverity,
    /// Maximum number of remediation tasks auto-create may generate for this report (1..=20).
    #[serde(default = "default_audit_auto_max_tasks")]
    pub auto_max_tasks: u32,
    /// Optional per-task spend cap (micros USD) applied to the created audit task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_micros: Option<u64>,
    /// Optional human focus note (max 2000 characters, credentials are rejected).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus_note: Option<String>,
}

impl Default for AuditRequestStartRequest {
    fn default() -> Self {
        Self {
            scope: AuditScopeKind::Code,
            mode: AuditCreationMode::ReportOnly,
            auto_threshold: AuditFindingSeverity::High,
            auto_max_tasks: DEFAULT_AUDIT_AUTO_MAX_TASKS,
            budget_micros: None,
            focus_note: None,
        }
    }
}

impl AuditRequestStartRequest {
    /// Returns the trimmed focus note when non-empty.
    #[must_use]
    pub fn normalized_focus_note(&self) -> Option<String> {
        self.focus_note
            .as_deref()
            .map(str::trim)
            .filter(|note| !note.is_empty())
            .map(str::to_owned)
    }
}

impl Validate for AuditRequestStartRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if !(MIN_AUDIT_AUTO_MAX_TASKS..=MAX_AUDIT_AUTO_MAX_TASKS).contains(&self.auto_max_tasks) {
            issues.push(ValidationIssue::body(
                "/auto_max_tasks",
                "out_of_range",
                format!(
                    "Auto max tasks must be between {MIN_AUDIT_AUTO_MAX_TASKS} and {MAX_AUDIT_AUTO_MAX_TASKS}."
                ),
            ));
        }
        if let Some(budget_micros) = self.budget_micros
            && budget_micros > MAX_AUDIT_BUDGET_MICROS
        {
            issues.push(ValidationIssue::body(
                "/budget_micros",
                "out_of_range",
                format!("Budget must be at most {MAX_AUDIT_BUDGET_MICROS} micros."),
            ));
        }
        if let Some(raw) = self.focus_note.as_deref() {
            let trimmed = raw.trim();
            if raw.chars().count() > MAX_AUDIT_FOCUS_CHARS {
                issues.push(ValidationIssue::body(
                    "/focus_note",
                    "too_long",
                    format!("Focus note must be at most {MAX_AUDIT_FOCUS_CHARS} characters."),
                ));
            }
            if raw
                .chars()
                .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
            {
                issues.push(ValidationIssue::body(
                    "/focus_note",
                    "invalid_format",
                    "Focus note must not contain control characters.",
                ));
            }
            if !trimmed.is_empty() && RedactionConfig::default().redact_text(trimmed) != trimmed {
                issues.push(ValidationIssue::body(
                    "/focus_note",
                    "secret_detected",
                    "Focus note contains a possible credential; remove it before starting the audit.",
                ));
            }
        }
        issues
    }
}

/// `GET /api/v1/projects/{project_id}/audit-requests` query.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AuditRequestListQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque pagination cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

impl Validate for AuditRequestListQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(limit) = self.limit {
            push_bounds(&mut issues, "/limit", u64::from(limit), 1, 200);
        }
        issues
    }
}

/// Persisted audit request read model with creation controls and live task/report linkage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AuditRequestView {
    /// Audit request id.
    pub id: AuditRequestId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Audit task created for this request.
    pub task_id: TaskId,
    /// Derived audit task title.
    pub title: String,
    /// Audit scope.
    pub scope: AuditScopeKind,
    /// Finding remediation creation mode.
    pub mode: AuditCreationMode,
    /// Auto-create severity threshold.
    pub auto_threshold: AuditFindingSeverity,
    /// Auto-create task cap.
    pub auto_max_tasks: u32,
    /// Optional per-task budget cap in micros USD.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_micros: Option<u64>,
    /// Optional human focus note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus_note: Option<String>,
    /// Number of remediation tasks auto-created when the report completed.
    pub auto_created_count: u32,
    /// When auto-create was evaluated for the completed report.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_completed_at: Option<Timestamp>,
    /// Creating account when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<AccountId>,
    /// Current audit task status.
    pub task_status: TaskStatus,
    /// Persisted audit report produced by the task, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report_id: Option<AuditReportId>,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// Cursor page of audit requests.
pub type AuditRequestPage = CursorPage<AuditRequestView>;

/// Report scope: what was audited and which relative paths were inspected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AuditScope {
    /// Human-readable scope description.
    pub description: String,
    /// Relative paths covered by the audit (safe relative references only).
    #[serde(default)]
    pub paths: Vec<String>,
}

impl Validate for AuditScope {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_trimmed_required(
            &mut issues,
            "/description",
            &self.description,
            MAX_AUDIT_SCOPE_CHARS,
        );
        if self.paths.len() > MAX_AUDIT_SCOPE_PATHS {
            issues.push(ValidationIssue::body(
                "/paths",
                "too_long",
                format!("At most {MAX_AUDIT_SCOPE_PATHS} scope paths are allowed."),
            ));
        }
        for (index, path) in self.paths.iter().enumerate() {
            push_evidence_ref_issues(&mut issues, &format!("/paths/{index}"), path);
        }
        issues
    }
}

/// One structured audit finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AuditFinding {
    /// Stable deterministic lowercase kebab-case key unique within the report.
    pub finding_key: String,
    /// Severity from the allowlist.
    pub severity: AuditFindingSeverity,
    /// Optional short title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Finding description.
    pub description: String,
    /// Relative evidence references (paths, artifact refs, identifiers).
    #[serde(default)]
    pub evidence_refs: Vec<String>,
    /// Recommended remediation for this finding.
    pub recommended_remediation: String,
}

impl Validate for AuditFinding {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if !is_valid_finding_key(&self.finding_key) {
            issues.push(ValidationIssue::body(
                "/finding_key",
                "invalid_format",
                "Finding key must be a lowercase kebab-case slug of at most 64 characters.",
            ));
        }
        push_optional_text(
            &mut issues,
            "/title",
            self.title.as_deref(),
            MAX_AUDIT_FINDING_TITLE_CHARS,
        );
        push_trimmed_required(
            &mut issues,
            "/description",
            &self.description,
            MAX_AUDIT_FINDING_TEXT_CHARS,
        );
        push_trimmed_required(
            &mut issues,
            "/recommended_remediation",
            &self.recommended_remediation,
            MAX_AUDIT_FINDING_TEXT_CHARS,
        );
        if self.evidence_refs.len() > MAX_AUDIT_EVIDENCE_REFS {
            issues.push(ValidationIssue::body(
                "/evidence_refs",
                "too_long",
                format!("At most {MAX_AUDIT_EVIDENCE_REFS} evidence references are allowed."),
            ));
        }
        for (index, reference) in self.evidence_refs.iter().enumerate() {
            push_evidence_ref_issues(&mut issues, &format!("/evidence_refs/{index}"), reference);
        }
        issues
    }
}

/// Strict structured audit report payload produced by an audit run and persisted by the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AuditReportPayload {
    /// Report schema version (must be 1).
    pub schema_version: u32,
    /// Non-empty plain-text audit summary.
    pub summary: String,
    /// Audit scope description and relative paths.
    pub scope: AuditScope,
    /// Structured findings (zero findings is valid for a clean audit).
    #[serde(default)]
    pub findings: Vec<AuditFinding>,
}

impl Validate for AuditReportPayload {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        collect_report_issues(self, "", &mut issues);
        issues
    }
}

/// Redaction metadata recorded with a persisted audit report.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AuditRedactionInfo {
    /// True when at least one field changed during redaction.
    #[serde(default)]
    pub redacted: bool,
    /// Number of fields changed during redaction.
    #[serde(default)]
    pub redacted_fields: u32,
}

/// Persisted audit finding read model: immutable finding content plus additive durable status and
/// dismiss/restore metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AuditFindingView {
    /// Stable deterministic lowercase kebab-case key unique within the report.
    pub finding_key: String,
    /// Severity from the allowlist.
    pub severity: AuditFindingSeverity,
    /// Optional short title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Finding description.
    pub description: String,
    /// Relative evidence references (paths, artifact refs, identifiers).
    #[serde(default)]
    pub evidence_refs: Vec<String>,
    /// Recommended remediation for this finding.
    pub recommended_remediation: String,
    /// Durable remediation workflow status (`open | created | dismissed`).
    #[serde(default)]
    pub status: AuditFindingStatus,
    /// Optional bounded dismiss reason; present while the finding is dismissed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dismiss_reason: Option<String>,
    /// When the finding was dismissed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dismissed_at: Option<Timestamp>,
    /// Account that dismissed the finding.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dismissed_by: Option<AccountId>,
    /// When the finding was last restored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restored_at: Option<Timestamp>,
    /// Account that restored the finding.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restored_by: Option<AccountId>,
}

impl AuditFindingView {
    /// Builds an `open` finding view from an immutable finding payload.
    #[must_use]
    pub fn open(finding: &AuditFinding) -> Self {
        Self {
            finding_key: finding.finding_key.clone(),
            severity: finding.severity,
            title: finding.title.clone(),
            description: finding.description.clone(),
            evidence_refs: finding.evidence_refs.clone(),
            recommended_remediation: finding.recommended_remediation.clone(),
            status: AuditFindingStatus::Open,
            dismiss_reason: None,
            dismissed_at: None,
            dismissed_by: None,
            restored_at: None,
            restored_by: None,
        }
    }
}

/// Persisted audit report read model returned by report endpoints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AuditReportView {
    /// Report id.
    pub id: AuditReportId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Audit task id.
    pub task_id: TaskId,
    /// Run that produced the report.
    pub run_id: RunId,
    /// Structured report schema version.
    pub schema_version: u32,
    /// Redacted plain-text summary.
    pub summary: String,
    /// Redacted audit scope.
    pub scope: AuditScope,
    /// Redacted structured findings with durable status and dismiss/restore metadata.
    #[serde(default)]
    pub findings: Vec<AuditFindingView>,
    /// Serialized byte size of the validated report payload.
    pub content_bytes: u64,
    /// Redaction metadata.
    pub redaction: AuditRedactionInfo,
    /// Bounded artifact references declared by the run (download via artifact auth).
    #[serde(default)]
    pub artifact_refs: Vec<WorkerArtifactRef>,
    /// Remediation task links created from this report.
    #[serde(default)]
    pub remediation_links: Vec<AuditRemediationLinkView>,
    /// Creation timestamp.
    pub created_at: Timestamp,
}

/// Link between audit finding key and the generated remediation task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AuditRemediationLinkView {
    /// Source audit report.
    pub report_id: AuditReportId,
    /// Source finding key.
    pub finding_key: String,
    /// Generated remediation task id.
    pub remediation_task_id: TaskId,
    /// Creation timestamp.
    pub created_at: Timestamp,
}

/// Cursor page of audit reports.
pub type AuditReportPage = CursorPage<AuditReportView>;

/// `GET .../audit-reports` list query.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AuditReportListQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque pagination cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Filter by audit task id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Filter by run id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<RunId>,
    /// Filter to reports containing at least one finding with a matching severity.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub severity: Vec<AuditFindingSeverity>,
    /// Include reports created at or after this timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_after: Option<Timestamp>,
    /// Include reports created before this timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_before: Option<Timestamp>,
}

impl Validate for AuditReportListQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(limit) = self.limit {
            push_bounds(&mut issues, "/limit", u64::from(limit), 1, 200);
        }
        if self.severity.len() > AuditFindingSeverity::ALL.len() {
            issues.push(ValidationIssue::body(
                "/severity",
                "out_of_range",
                "Too many severity filters.",
            ));
        }
        issues
    }
}

/// Selection mode for remediation task generation.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Ord, PartialOrd, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RemediationSelectionMode {
    /// Create remediation tasks for every finding in the report.
    All,
    /// Create remediation tasks only for the explicitly listed finding keys.
    Selected,
}

impl RemediationSelectionMode {
    /// Returns the stable lowercase wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Selected => "selected",
        }
    }
}

/// `POST /api/v1/audit-reports/{report_id}/remediation-tasks` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateRemediationTasksRequest {
    /// Explicit selection mode (`all` or `selected`).
    pub mode: RemediationSelectionMode,
    /// Finding keys to remediate when `mode = selected`; must be empty for `mode = all`.
    #[serde(default)]
    pub finding_keys: Vec<String>,
    /// Optional priority for generated tasks (defaults to 0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<i32>,
    /// Optional role key for generated tasks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_key: Option<String>,
    /// Optional parent goal task id in the same project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<TaskId>,
}

impl Validate for CreateRemediationTasksRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        match self.mode {
            RemediationSelectionMode::All => {
                if !self.finding_keys.is_empty() {
                    issues.push(ValidationIssue::body(
                        "/finding_keys",
                        "invalid_value",
                        "finding_keys must be empty when mode is all.",
                    ));
                }
            }
            RemediationSelectionMode::Selected => {
                if self.finding_keys.is_empty() {
                    issues.push(ValidationIssue::body(
                        "/finding_keys",
                        "required",
                        "At least one finding key is required when mode is selected.",
                    ));
                } else if self.finding_keys.len() > MAX_AUDIT_REMEDIATION_TASKS {
                    issues.push(ValidationIssue::body(
                        "/finding_keys",
                        "too_long",
                        format!(
                            "At most {MAX_AUDIT_REMEDIATION_TASKS} finding keys may be selected."
                        ),
                    ));
                }
                let mut seen = BTreeSet::new();
                for (index, key) in self.finding_keys.iter().enumerate() {
                    if !is_valid_finding_key(key) {
                        issues.push(ValidationIssue::body(
                            format!("/finding_keys/{index}"),
                            "invalid_format",
                            "Finding key must be a lowercase kebab-case slug.",
                        ));
                    }
                    if !seen.insert(key.as_str()) {
                        issues.push(ValidationIssue::body(
                            format!("/finding_keys/{index}"),
                            "duplicate",
                            "Finding keys must be unique.",
                        ));
                    }
                }
            }
        }
        if let Some(priority) = self.priority {
            push_bounds_i64(
                &mut issues,
                "/priority",
                i64::from(priority),
                -1_000_000,
                1_000_000,
            );
        }
        push_optional_text(&mut issues, "/role_key", self.role_key.as_deref(), 64);
        issues
    }
}

/// `POST /api/v1/audit-reports/{report_id}/findings/{finding_key}/dismiss` request body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DismissFindingRequest {
    /// Optional bounded reason for dismissing the finding (max 2000 characters, non-empty).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl Validate for DismissFindingRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(reason) = self.reason.as_deref() {
            if reason.trim().is_empty() {
                issues.push(ValidationIssue::body(
                    "/reason",
                    "required",
                    "Dismiss reason must not be empty when provided.",
                ));
            } else if reason.chars().count() > MAX_AUDIT_DISMISS_REASON_CHARS {
                issues.push(ValidationIssue::body(
                    "/reason",
                    "too_long",
                    format!(
                        "Dismiss reason must be at most {MAX_AUDIT_DISMISS_REASON_CHARS} characters."
                    ),
                ));
            } else if reason
                .chars()
                .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
            {
                issues.push(ValidationIssue::body(
                    "/reason",
                    "invalid_format",
                    "Dismiss reason must not contain control characters.",
                ));
            }
        }
        issues
    }
}

impl DismissFindingRequest {
    /// Returns the trimmed, secret-redacted, bounded dismiss reason, or `None` when absent/blank.
    #[must_use]
    pub fn normalized_reason(&self) -> Option<String> {
        let reason = self.reason.as_deref()?.trim();
        if reason.is_empty() {
            return None;
        }
        let redacted = RedactionConfig::default().redact_text(reason);
        let bounded = bound_text(&redacted, MAX_AUDIT_DISMISS_REASON_CHARS);
        let trimmed = bounded.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    }
}

/// `POST /api/v1/audit-reports/{report_id}/findings/{finding_key}/restore` request body.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RestoreFindingRequest {}

impl Validate for RestoreFindingRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        Vec::new()
    }
}

/// Deterministic draft of one remediation task derived from a report finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RemediationDraft {
    /// Source finding key.
    pub finding_key: String,
    /// Deterministic task title.
    pub title: String,
    /// Deterministic description referencing report and finding.
    pub description: String,
    /// Deterministic acceptance criteria referencing report and finding.
    pub acceptance_criteria: String,
    /// Requested or default priority.
    pub priority: i32,
    /// Optional role key.
    pub role_key: Option<String>,
    /// Optional parent goal in the same project.
    pub parent_id: Option<TaskId>,
}

/// Response of the remediation task generation endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CreateRemediationTasksResponse {
    /// Source audit report.
    pub report_id: AuditReportId,
    /// Finding-to-task links ordered by report finding order.
    #[serde(default)]
    pub links: Vec<AuditRemediationLinkView>,
    /// Linked remediation tasks ordered to match `links`.
    #[serde(default)]
    pub tasks: Vec<TaskView>,
}

/// Event payload for `audit.report_created`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AuditReportCreatedPayload {
    /// Report id.
    pub report_id: AuditReportId,
    /// Audit task id.
    pub task_id: TaskId,
    /// Run id.
    pub run_id: RunId,
    /// Number of findings.
    pub findings_count: u32,
    /// Serialized report byte size.
    pub content_bytes: u64,
    /// True when redaction changed any field.
    pub redacted: bool,
}

/// Event payload for `audit.remediation_created`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AuditRemediationCreatedPayload {
    /// Source report id.
    pub report_id: AuditReportId,
    /// Finding keys newly linked by this request.
    pub finding_keys: Vec<String>,
    /// Generated remediation task ids.
    pub remediation_task_ids: Vec<TaskId>,
    /// Number of links/events created by this request.
    pub created_count: u32,
}

/// Event payload for `audit.finding_dismissed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AuditFindingDismissedPayload {
    /// Source report id.
    pub report_id: AuditReportId,
    /// Dismissed finding key.
    pub finding_key: String,
    /// Optional bounded redacted dismiss reason.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Event payload for `audit.finding_restored`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AuditFindingRestoredPayload {
    /// Source report id.
    pub report_id: AuditReportId,
    /// Restored finding key.
    pub finding_key: String,
    /// Previous bounded redacted dismiss reason, retained for audit history.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_reason: Option<String>,
}

/// Event payload for `audit.request_created`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AuditRequestCreatedPayload {
    /// Created audit request id.
    pub request_id: AuditRequestId,
    /// Audit task created for the request.
    pub task_id: TaskId,
    /// Audit scope.
    pub scope: AuditScopeKind,
    /// Finding remediation creation mode.
    pub mode: AuditCreationMode,
    /// Auto-create severity threshold.
    pub auto_threshold: AuditFindingSeverity,
    /// Auto-create task cap.
    pub auto_max_tasks: u32,
    /// Optional per-task budget cap in micros USD.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_micros: Option<u64>,
    /// True when a non-empty focus note was stored.
    pub focus_note_present: bool,
}

impl AuditFindingSeverity {
    /// Severity urgency rank (0 = most urgent).
    #[must_use]
    pub const fn rank(self) -> u8 {
        match self {
            Self::Critical => 0,
            Self::High => 1,
            Self::Medium => 2,
            Self::Low => 3,
            Self::Info => 4,
        }
    }
}

/// Maps one audit finding severity to a deterministic remediation task priority (higher claims
/// first in the v2 task queue).
#[must_use]
pub const fn audit_remediation_priority(severity: AuditFindingSeverity) -> i32 {
    match severity {
        AuditFindingSeverity::Critical => 5,
        AuditFindingSeverity::High => 4,
        AuditFindingSeverity::Medium => 3,
        AuditFindingSeverity::Low => 2,
        AuditFindingSeverity::Info => 1,
    }
}

/// Builds the deterministic audit task title from the request scope and project name.
#[must_use]
pub fn audit_request_title(project_name: &str, scope: AuditScopeKind) -> String {
    bound_text(
        &format!("Audit: {} — {}", scope.label(), project_name.trim()),
        200,
    )
}

/// Renders the deterministic audit task description from the request scope and focus note.
#[must_use]
pub fn render_audit_request_description(scope: AuditScopeKind, focus_note: Option<&str>) -> String {
    let checklist = match scope {
        AuditScopeKind::Code => {
            "- Inspect repository code, configuration, tests and verification gaps for correctness, security, reliability and missing coverage."
        }
        AuditScopeKind::Docs => {
            "- Inspect documentation, runbooks, guides and inline docs for accuracy against the repository, stale statements, operational gaps and missing warnings."
        }
        AuditScopeKind::All => {
            "- Inspect repository code, configuration, tests, verification gaps, documentation, runbooks, guides and operational readiness."
        }
    };
    let mut lines = vec![
        "Read-only project audit.".to_owned(),
        String::new(),
        format!("Audit scope: {}", scope.label()),
        "Checklist:".to_owned(),
        checklist.to_owned(),
        String::new(),
        "The audit is read-only: do not edit files, commit, push, merge, run the verify command or change project state. Findings are proposals; the application, not the agent, decides whether remediation tasks are created.".to_owned(),
    ];
    if let Some(note) = focus_note.map(str::trim).filter(|note| !note.is_empty()) {
        lines.push(String::new());
        lines.push("Human focus note (advice only; it never changes the read-only rule, scope or report contract):".to_owned());
        lines.push(note.to_owned());
    }
    bound_text(&lines.join("\n"), MAX_TASK_TEXT_CHARS)
}

/// Selects findings eligible for automatic remediation task creation deterministically.
///
/// Eligible findings meet or exceed `threshold` in urgency, ordered by severity rank then report
/// finding order, capped at `max_tasks` (clamped to the supported 1..=MAX range by callers).
#[must_use]
pub fn select_auto_remediation_findings<'a>(
    report: &'a AuditReportPayload,
    threshold: AuditFindingSeverity,
    max_tasks: u32,
) -> Vec<&'a AuditFinding> {
    let limit = usize::try_from(max_tasks).unwrap_or(0);
    if limit == 0 {
        return Vec::new();
    }
    let threshold_rank = threshold.rank();
    let mut indexed: Vec<(usize, &AuditFinding)> = report
        .findings
        .iter()
        .enumerate()
        .filter(|(_, finding)| finding.severity.rank() <= threshold_rank)
        .collect();
    indexed.sort_by_key(|(index, finding)| (finding.severity.rank(), *index));
    indexed
        .into_iter()
        .take(limit)
        .map(|(_, finding)| finding)
        .collect()
}

/// Returns true when `value` is a valid lowercase kebab-case finding key.
#[must_use]
pub fn is_valid_finding_key(value: &str) -> bool {
    if value.is_empty() || value.chars().count() > MAX_AUDIT_FINDING_KEY_CHARS {
        return false;
    }
    let bytes = value.as_bytes();
    if bytes[0] == b'-' || bytes[bytes.len() - 1] == b'-' || value.contains("--") {
        return false;
    }
    bytes
        .iter()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-')
}

/// Builds a deterministic stable finding key from finding title/description text.
///
/// The key is a lowercase kebab-case slug of up to 48 characters plus an 8-hex FNV-1a suffix of
/// the trimmed input, always `<= 64` characters and safe for remediation link uniqueness.
#[must_use]
pub fn derive_finding_key(input: &str) -> String {
    let trimmed = input.trim();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in trimmed.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let mut slug = String::new();
    let mut last_hyphen = false;
    for character in trimmed.chars() {
        let lower = character.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            slug.push(lower);
            last_hyphen = false;
        } else if !slug.is_empty() && !last_hyphen {
            slug.push('-');
            last_hyphen = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.len() > 48 {
        slug.truncate(48);
        while slug.ends_with('-') {
            slug.pop();
        }
    }
    if slug.is_empty() {
        format!("finding-{:08x}", hash & 0xffff_ffff)
    } else {
        format!("{slug}-{:08x}", hash & 0xffff_ffff)
    }
}

/// Returns true when `value` is a safe relative evidence/scope reference.
///
/// Rejects empty/oversized text, control characters, absolute POSIX/Windows paths, home-relative
/// paths, URL userinfo-style absolute paths and parent-directory traversal segments.
#[must_use]
pub fn is_safe_audit_reference(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_AUDIT_EVIDENCE_REF_CHARS {
        return false;
    }
    if trimmed.chars().any(char::is_control) {
        return false;
    }
    if trimmed.starts_with('/')
        || trimmed.starts_with('\\')
        || trimmed.starts_with('~')
        || trimmed.starts_with("file:")
    {
        return false;
    }
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return false;
    }
    if trimmed
        .split(['/', '\\'])
        .any(|segment| segment == ".." || segment == "~")
    {
        return false;
    }
    true
}

/// Applies shared secret redaction to every free-text field of an audit report.
///
/// The finding keys are structural and validated separately; all human-readable text, scope paths,
/// evidence references and remediation text are redacted. The returned metadata records whether
/// and how many fields changed.
#[must_use]
pub fn redact_audit_report(
    report: &AuditReportPayload,
) -> (AuditReportPayload, AuditRedactionInfo) {
    let config = RedactionConfig::default();
    let mut changed = 0u32;
    let redact = |value: &str, changed: &mut u32| -> String {
        let redacted = config.redact_text(value);
        if redacted != value {
            *changed = changed.saturating_add(1);
        }
        redacted
    };
    let summary = redact(&report.summary, &mut changed);
    let scope = AuditScope {
        description: redact(&report.scope.description, &mut changed),
        paths: report
            .scope
            .paths
            .iter()
            .map(|path| redact(path, &mut changed))
            .collect(),
    };
    let findings = report
        .findings
        .iter()
        .map(|finding| AuditFinding {
            finding_key: finding.finding_key.clone(),
            severity: finding.severity,
            title: finding
                .title
                .as_deref()
                .map(|title| redact(title, &mut changed)),
            description: redact(&finding.description, &mut changed),
            evidence_refs: finding
                .evidence_refs
                .iter()
                .map(|reference| redact(reference, &mut changed))
                .collect(),
            recommended_remediation: redact(&finding.recommended_remediation, &mut changed),
        })
        .collect();
    (
        AuditReportPayload {
            schema_version: report.schema_version,
            summary,
            scope,
            findings,
        },
        AuditRedactionInfo {
            redacted: changed > 0,
            redacted_fields: changed,
        },
    )
}

/// Validates a raw report for input size, redacts it, and validates the redacted result.
///
/// Returns the redacted report plus redaction metadata. Raw invalid/oversized/malformed reports
/// and reports that become empty after redaction are rejected with deterministic issues.
///
/// # Errors
///
/// Returns sorted [`ValidationIssue`] values when the report is empty, malformed, over cap, uses
/// an unknown severity/key shape or is unsafe.
pub fn validate_and_redact_audit_report(
    report: &AuditReportPayload,
) -> Result<(AuditReportPayload, AuditRedactionInfo), Vec<ValidationIssue>> {
    let mut issues = Vec::new();
    let input_bytes = serde_json::to_vec(report).map_or(usize::MAX, |bytes| bytes.len());
    if input_bytes > MAX_AUDIT_REPORT_INPUT_BYTES {
        issues.push(ValidationIssue::body(
            "",
            "too_long",
            format!("Audit report input must be at most {MAX_AUDIT_REPORT_INPUT_BYTES} bytes."),
        ));
    }
    collect_report_issues(report, "", &mut issues);
    if !issues.is_empty() {
        crate::validation::sort_issues(&mut issues);
        return Err(issues);
    }
    let (redacted, info) = redact_audit_report(report);
    let mut redacted_issues = Vec::new();
    collect_report_issues(&redacted, "", &mut redacted_issues);
    if !redacted_issues.is_empty() {
        crate::validation::sort_issues(&mut redacted_issues);
        return Err(redacted_issues);
    }
    Ok((redacted, info))
}

/// Returns the serialized UTF-8 byte size of a report payload, saturating at `usize::MAX`.
#[must_use]
pub fn audit_report_bytes(report: &AuditReportPayload) -> usize {
    serde_json::to_vec(report).map_or(usize::MAX, |bytes| bytes.len())
}

/// Plans deterministic remediation task drafts for the selected report findings.
///
/// Selection is explicit (`all` or `selected`); requested keys must exist in the report and are
/// returned in report finding order. Generated titles, descriptions and acceptance criteria
/// reference both the report id and finding key deterministically and are redacted/bounded.
///
/// # Errors
///
/// Returns sorted validation issues for an invalid request, missing selected keys, an empty
/// finding set or a report with no findings.
pub fn plan_remediation(
    report_id: AuditReportId,
    report: &AuditReportPayload,
    request: &CreateRemediationTasksRequest,
) -> Result<Vec<RemediationDraft>, Vec<ValidationIssue>> {
    let mut issues = request.validation_issues();
    if issues.is_empty() {
        match request.mode {
            RemediationSelectionMode::All => {
                if report.findings.is_empty() {
                    issues.push(ValidationIssue::body(
                        "/finding_keys",
                        "empty",
                        "Report has no findings to remediate.",
                    ));
                }
            }
            RemediationSelectionMode::Selected => {
                let known: BTreeSet<&str> = report
                    .findings
                    .iter()
                    .map(|finding| finding.finding_key.as_str())
                    .collect();
                for (index, key) in request.finding_keys.iter().enumerate() {
                    if !known.contains(key.as_str()) {
                        issues.push(ValidationIssue::body(
                            format!("/finding_keys/{index}"),
                            "invalid_reference",
                            "Finding key does not exist in this report.",
                        ));
                    }
                }
            }
        }
    }
    if !issues.is_empty() {
        crate::validation::sort_issues(&mut issues);
        return Err(issues);
    }
    let selected_keys: BTreeSet<&str> = match request.mode {
        RemediationSelectionMode::All => report
            .findings
            .iter()
            .map(|finding| finding.finding_key.as_str())
            .collect(),
        RemediationSelectionMode::Selected => {
            request.finding_keys.iter().map(String::as_str).collect()
        }
    };
    let config = RedactionConfig::default();
    let priority = request.priority.unwrap_or(0);
    let mut drafts = Vec::new();
    for finding in &report.findings {
        if !selected_keys.contains(finding.finding_key.as_str()) {
            continue;
        }
        let title_source = finding
            .title
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .unwrap_or(finding.description.as_str());
        let short_title = bound_text(&normalize_whitespace(title_source), 150);
        let title = config.redact_text(&format!("Remediate audit finding: {short_title}"));
        let title = bound_text(&title, 200);
        let description_raw = format!(
            "Remediation task generated from audit report {report_id} for finding `{}`.\n\
             Severity: {}\n\nFinding:\n{}\n\nRecommended remediation:\n{}\n{}",
            finding.finding_key,
            finding.severity.as_str(),
            finding.description.trim(),
            finding.recommended_remediation.trim(),
            evidence_block(&finding.evidence_refs)
        );
        let description = bound_text(&config.redact_text(&description_raw), MAX_TASK_TEXT_CHARS);
        let acceptance_raw = format!(
            "Audit report {report_id} finding `{}` is addressed: {}\n\
             - The remediation is covered by tests or recorded evidence.\n\
             - The project verify command passes.",
            finding.finding_key,
            finding.recommended_remediation.trim()
        );
        let acceptance_criteria =
            bound_text(&config.redact_text(&acceptance_raw), MAX_TASK_TEXT_CHARS);
        drafts.push(RemediationDraft {
            finding_key: finding.finding_key.clone(),
            title,
            description,
            acceptance_criteria,
            priority,
            role_key: request.role_key.clone(),
            parent_id: request.parent_id,
        });
    }
    Ok(drafts)
}

/// Validates a persisted/read audit report payload as returned to clients (no redaction).
///
/// # Errors
///
/// Returns sorted validation issues from [`AuditReportPayload::validate`].
pub fn validate_audit_report(report: &AuditReportPayload) -> Result<(), Vec<ValidationIssue>> {
    report.validate()
}

fn normalize_whitespace(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn evidence_block(refs: &[String]) -> String {
    if refs.is_empty() {
        return String::new();
    }
    let mut block = String::from("\nEvidence references:\n");
    for reference in refs {
        block.push_str("- ");
        block.push_str(reference.trim());
        block.push('\n');
    }
    block
}

fn push_trimmed_required(
    issues: &mut Vec<ValidationIssue>,
    path: &str,
    value: &str,
    max_chars: usize,
) {
    if value.trim().is_empty() {
        issues.push(ValidationIssue::body(
            path,
            "required",
            "Must not be empty.",
        ));
    } else if value.chars().count() > max_chars {
        issues.push(ValidationIssue::body(
            path,
            "too_long",
            format!("Must be at most {max_chars} characters."),
        ));
    }
}

fn push_evidence_ref_issues(issues: &mut Vec<ValidationIssue>, path: &str, value: &str) {
    if value.trim().is_empty() {
        issues.push(ValidationIssue::body(
            path,
            "required",
            "Reference must not be empty.",
        ));
    } else if value.chars().count() > MAX_AUDIT_EVIDENCE_REF_CHARS {
        issues.push(ValidationIssue::body(
            path,
            "too_long",
            format!("Must be at most {MAX_AUDIT_EVIDENCE_REF_CHARS} characters."),
        ));
    } else if !is_safe_audit_reference(value) {
        issues.push(ValidationIssue::body(
            path,
            "invalid_format",
            "Reference must be a relative path or identifier, not an absolute host path.",
        ));
    }
}

fn collect_report_issues(
    report: &AuditReportPayload,
    prefix: &str,
    issues: &mut Vec<ValidationIssue>,
) {
    if report.schema_version != AUDIT_REPORT_SCHEMA_VERSION {
        issues.push(ValidationIssue::body(
            format!("{prefix}/schema_version"),
            "invalid_enum",
            "Unsupported audit report schema version.",
        ));
    }
    push_trimmed_required(
        issues,
        &format!("{prefix}/summary"),
        &report.summary,
        MAX_AUDIT_SUMMARY_CHARS,
    );
    for mut issue in report.scope.validation_issues() {
        issue.path = format!("{prefix}/scope{}", issue.path);
        issues.push(issue);
    }
    if report.findings.len() > MAX_AUDIT_FINDINGS {
        issues.push(ValidationIssue::body(
            format!("{prefix}/findings"),
            "too_long",
            format!("At most {MAX_AUDIT_FINDINGS} findings are allowed."),
        ));
    }
    let mut keys = BTreeSet::new();
    for (index, finding) in report.findings.iter().enumerate() {
        for mut issue in finding.validation_issues() {
            issue.path = format!("{prefix}/findings/{index}{}", issue.path);
            issues.push(issue);
        }
        if is_valid_finding_key(&finding.finding_key) && !keys.insert(finding.finding_key.as_str())
        {
            issues.push(ValidationIssue::body(
                format!("{prefix}/findings/{index}/finding_key"),
                "duplicate",
                "Finding keys must be unique within a report.",
            ));
        }
    }
    let bytes = report
        .summary
        .len()
        .saturating_add(report.scope.description.len())
        .saturating_add(report.scope.paths.iter().map(String::len).sum::<usize>())
        .saturating_add(
            report
                .findings
                .iter()
                .map(|finding| {
                    finding.finding_key.len()
                        + finding.title.as_deref().map_or(0, str::len)
                        + finding.description.len()
                        + finding.recommended_remediation.len()
                        + finding.evidence_refs.iter().map(String::len).sum::<usize>()
                })
                .sum::<usize>(),
        );
    if bytes > MAX_AUDIT_REPORT_BYTES || audit_report_bytes(report) > MAX_AUDIT_REPORT_BYTES {
        issues.push(ValidationIssue::body(
            prefix,
            "too_long",
            format!("Audit report must be at most {MAX_AUDIT_REPORT_BYTES} bytes."),
        ));
    }
    if report.findings.is_empty() && report.summary.trim().is_empty() {
        issues.push(ValidationIssue::body(
            format!("{prefix}/findings"),
            "empty",
            "Audit report must contain a summary, scope and findings or a clean-audit summary.",
        ));
    }
}

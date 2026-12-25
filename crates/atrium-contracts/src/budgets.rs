//! Additive wire contracts for budget limits, spend ledger entries and temporary boosts (P3-04).
//!
//! Money is always integer micro-units (`cost_micros`); no floating-point money appears on the
//! wire. Requests are strict (`deny_unknown_fields`) and validated through [`Validate`] so the
//! server maps failures to the `422 validation_failed` issue envelope. Response enums are open on
//! the client side per `docs/CONTRACTS.md` §5.2.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;

use atrium_core::boost::{MAX_BOOST_DURATION_MS, MAX_BOOST_SLOTS_PER_BOOST};
use atrium_core::budget::BudgetDay;
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::common::CursorPage;
use crate::ids::{
    AccountId, ProjectId, RunId, TaskId, UUID_V7_PATTERN, WireIdError, is_canonical_uuid_v7,
};
use crate::time::Timestamp;
use crate::validation::{
    Validate, ValidationIssue, push_bounds, push_optional_text, push_required_text,
};

/// Maximum value accepted for a budget cost or token limit (PostgreSQL `bigint` maximum).
pub const MAX_BUDGET_LIMIT_VALUE: u64 = 9_223_372_036_854_775_807;

/// Maximum number of per-task budget limit entries accepted in one limits update.
pub const MAX_TASK_BUDGET_LIMITS: usize = 200;

/// Maximum characters accepted in a boost grant/revoke reason.
pub const MAX_BOOST_REASON_CHARS: usize = 500;

/// Existing v1 event type emitted when budget limits/spend change.
pub const EVENT_BUDGET_UPDATED: &str = "budget.updated";
/// Existing v1 event type emitted when a budget scope is exhausted.
pub const EVENT_BUDGET_EXHAUSTED: &str = "budget.exhausted";
/// Additive v1 event type emitted when a Ready task starts waiting for budget.
pub const EVENT_BUDGET_WAIT_STARTED: &str = "budget.wait_started";
/// Additive v1 event type emitted once when a budget wait clears.
pub const EVENT_BUDGET_WAIT_CLEARED: &str = "budget.wait_cleared";
/// Additive v1 event type emitted when a temporary boost is granted.
pub const EVENT_BUDGET_BOOST_GRANTED: &str = "budget.boost_granted";
/// Additive v1 event type emitted when a temporary boost is revoked.
pub const EVENT_BUDGET_BOOST_REVOKED: &str = "budget.boost_revoked";
/// Existing v1 event type emitted once when a temporary boost expires/releases.
pub const EVENT_BUDGET_BOOST_EXPIRED: &str = "budget.boost_expired";
/// Additive v1 event type emitted when run usage is appended to the spend ledger.
pub const EVENT_BUDGET_SPEND_RECORDED: &str = "budget.spend_recorded";

macro_rules! define_budget_id {
    ($(#[$meta:meta])* $name:ident, $doc:literal) => {
        $(#[$meta])*
        #[doc = $doc]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(Uuid);

        impl $name {
            #[doc = concat!("Creates a ", $doc, " from a UUID value.")]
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
            /// Returns [`WireIdError`] when the string is not canonical `UUIDv7` text.
            pub fn parse(value: &str) -> Result<Self, WireIdError> {
                if !is_canonical_uuid_v7(value) {
                    return Err(WireIdError::InvalidFormat);
                }
                Uuid::parse_str(value)
                    .map(Self)
                    .map_err(|_| WireIdError::InvalidFormat)
            }
        }

        impl From<Uuid> for $name {
            fn from(value: Uuid) -> Self {
                Self(value)
            }
        }

        impl From<$name> for Uuid {
            fn from(value: $name) -> Self {
                value.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(formatter, "{}", self.0.hyphenated())
            }
        }

        impl FromStr for $name {
            type Err = WireIdError;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                Self::parse(value)
            }
        }

        impl TryFrom<String> for $name {
            type Error = WireIdError;

            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::parse(&value)
            }
        }

        impl From<$name> for String {
            fn from(value: $name) -> Self {
                value.to_string()
            }
        }

        impl JsonSchema for $name {
            fn schema_name() -> Cow<'static, str> {
                stringify!($name).into()
            }

            fn schema_id() -> Cow<'static, str> {
                concat!(module_path!(), "::", stringify!($name)).into()
            }

            fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
                json_schema!({
                    "type": "string",
                    "format": "uuid",
                    "pattern": UUID_V7_PATTERN,
                    "description": format!("UUIDv7 string identifier ({})", $doc),
                })
            }
        }
    };
}

define_budget_id!(
    /// Stable identifier of one append-only spend ledger entry.
    SpendLedgerEntryId,
    "spend ledger entry id"
);
define_budget_id!(
    /// Stable identifier of one temporary boost.
    BoostId,
    "temporary boost id"
);

/// Error returned when parsing a UTC spend bucket date fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpendBucketDateError {
    /// The value is not a valid `YYYY-MM-DD` UTC calendar date.
    InvalidDate,
}

impl fmt::Display for SpendBucketDateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("bucket date must be a valid YYYY-MM-DD UTC calendar date")
    }
}

impl std::error::Error for SpendBucketDateError {}

/// UTC calendar-day spend bucket (`YYYY-MM-DD`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SpendBucketDate(String);

impl SpendBucketDate {
    /// Parses and validates a strict `YYYY-MM-DD` UTC calendar date.
    ///
    /// # Errors
    ///
    /// Returns [`SpendBucketDateError::InvalidDate`] when the format or calendar date is invalid.
    pub fn parse(value: &str) -> Result<Self, SpendBucketDateError> {
        BudgetDay::parse(value)
            .map(|_| Self(value.to_owned()))
            .ok_or(SpendBucketDateError::InvalidDate)
    }

    /// Returns the canonical date string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SpendBucketDate {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl FromStr for SpendBucketDate {
    type Err = SpendBucketDateError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl TryFrom<String> for SpendBucketDate {
    type Error = SpendBucketDateError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<SpendBucketDate> for String {
    fn from(value: SpendBucketDate) -> Self {
        value.0
    }
}

impl JsonSchema for SpendBucketDate {
    fn schema_name() -> Cow<'static, str> {
        "SpendBucketDate".into()
    }

    fn schema_id() -> Cow<'static, str> {
        concat!(module_path!(), "::SpendBucketDate").into()
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "format": "date",
            "pattern": r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$",
            "description": "UTC calendar day bucket (YYYY-MM-DD).",
            "examples": ["2026-12-15"],
        })
    }
}

/// Non-negative cost/token limits for one budget scope.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BudgetLimitView {
    /// Maximum `cost_micros` in the scope (absent means unlimited).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_micros: Option<u64>,
    /// Maximum total tokens in the scope (absent means unlimited).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_tokens: Option<u64>,
}

/// Per-task budget limit view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskBudgetLimitView {
    /// Task the limit applies to.
    pub task_id: TaskId,
    /// Maximum task lifetime `cost_micros` (absent means unlimited).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_micros: Option<u64>,
    /// Maximum task lifetime total tokens (absent means unlimited).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_tokens: Option<u64>,
}

/// Project budget configuration view returned by `GET /api/v1/projects/{project_id}/budgets`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BudgetLimitsView {
    /// Owning project.
    pub project_id: ProjectId,
    /// Project lifetime total limit.
    pub project: BudgetLimitView,
    /// UTC daily bucket limit.
    pub daily: BudgetLimitView,
    /// Per-task limits, ordered by task id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tasks: Vec<TaskBudgetLimitView>,
    /// Aggregate optimistic concurrency revision (also carried as `ETag: W/"<revision>"`).
    pub revision: u64,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// Per-task limit entry in [`UpdateBudgetLimitsRequest`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskBudgetLimitInput {
    /// Task the limit applies to (must belong to the project).
    pub task_id: TaskId,
    /// Maximum task lifetime `cost_micros`; `null`/absent clears this dimension.
    #[serde(default)]
    pub limit_micros: Option<u64>,
    /// Maximum task lifetime total tokens; `null`/absent clears this dimension.
    #[serde(default)]
    pub limit_tokens: Option<u64>,
}

/// Strict `PUT /api/v1/projects/{project_id}/budgets` replacement request.
///
/// The request replaces the complete project/daily/per-task budget configuration. Omitted or
/// `null` limit fields clear those dimensions; an empty `task_limits` list removes all task limits.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateBudgetLimitsRequest {
    /// Project lifetime `cost_micros` limit.
    #[serde(default)]
    pub project_limit_micros: Option<u64>,
    /// Project lifetime total-token limit.
    #[serde(default)]
    pub project_limit_tokens: Option<u64>,
    /// UTC daily `cost_micros` limit.
    #[serde(default)]
    pub daily_limit_micros: Option<u64>,
    /// UTC daily total-token limit.
    #[serde(default)]
    pub daily_limit_tokens: Option<u64>,
    /// Per-task limits (max [`MAX_TASK_BUDGET_LIMITS`], unique task ids).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub task_limits: Vec<TaskBudgetLimitInput>,
    /// Optional optimistic concurrency guard; alternative to `If-Match`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

fn validate_limit_value(issues: &mut Vec<ValidationIssue>, path: &str, value: Option<u64>) {
    if let Some(value) = value
        && value > MAX_BUDGET_LIMIT_VALUE
    {
        issues.push(ValidationIssue::body(
            path,
            "out_of_range",
            format!("Must be at most {MAX_BUDGET_LIMIT_VALUE}."),
        ));
    }
}

impl Validate for UpdateBudgetLimitsRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        validate_limit_value(
            &mut issues,
            "/project_limit_micros",
            self.project_limit_micros,
        );
        validate_limit_value(
            &mut issues,
            "/project_limit_tokens",
            self.project_limit_tokens,
        );
        validate_limit_value(&mut issues, "/daily_limit_micros", self.daily_limit_micros);
        validate_limit_value(&mut issues, "/daily_limit_tokens", self.daily_limit_tokens);
        if self.task_limits.len() > MAX_TASK_BUDGET_LIMITS {
            issues.push(ValidationIssue::body(
                "/task_limits",
                "too_long",
                format!("Must contain at most {MAX_TASK_BUDGET_LIMITS} entries."),
            ));
        }
        let mut seen = BTreeSet::new();
        for (index, entry) in self.task_limits.iter().enumerate() {
            if !seen.insert(entry.task_id) {
                issues.push(ValidationIssue::body(
                    format!("/task_limits/{index}/task_id"),
                    "duplicate",
                    "Task limit entries must have unique task ids.",
                ));
            }
            if entry.limit_micros.is_none() && entry.limit_tokens.is_none() {
                issues.push(ValidationIssue::body(
                    format!("/task_limits/{index}"),
                    "required",
                    "Specify limit_micros, limit_tokens, or both.",
                ));
            }
            validate_limit_value(
                &mut issues,
                &format!("/task_limits/{index}/limit_micros"),
                entry.limit_micros,
            );
            validate_limit_value(
                &mut issues,
                &format!("/task_limits/{index}/limit_tokens"),
                entry.limit_tokens,
            );
        }
        issues
    }
}

/// Budget metric reported by a gate reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BudgetMetric {
    /// Monetary `cost_micros`.
    CostMicros,
    /// Total tokens (`input_tokens + output_tokens`).
    Tokens,
}

/// Budget gate decision returned to the supervisor/claim path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BudgetGateDecision {
    /// Task may be scheduled/claimed within budget.
    Allow,
    /// Task stays Ready/waiting without consuming an attempt.
    Wait,
    /// Task cap exceeded or unknown usage blocked by policy; needs attention.
    Block,
}

/// Stable gate reason codes.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum BudgetGateReasonCode {
    /// Project lifetime limit exceeded.
    ProjectBudgetExceeded,
    /// Daily UTC bucket limit exceeded.
    DailyBudgetExceeded,
    /// Per-task limit exceeded.
    TaskBudgetExceeded,
    /// Ledger contains entries with unknown cost.
    UnknownCost,
    /// Ledger contains entries with unknown token counts.
    UnknownTokens,
}

impl BudgetGateReasonCode {
    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ProjectBudgetExceeded => "project_budget_exceeded",
            Self::DailyBudgetExceeded => "daily_budget_exceeded",
            Self::TaskBudgetExceeded => "task_budget_exceeded",
            Self::UnknownCost => "unknown_cost",
            Self::UnknownTokens => "unknown_tokens",
        }
    }
}

/// One typed gate reason with optional observed/limit/overage values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BudgetGateReasonView {
    /// Stable reason code.
    pub code: BudgetGateReasonCode,
    /// Metric the reason applies to, when it is an over-limit violation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metric: Option<BudgetMetric>,
    /// Effective spend (recorded + in-flight reservation) for violations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spent: Option<u64>,
    /// Configured limit for violations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u64>,
    /// Amount over the limit for violations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub over_by: Option<u64>,
}

/// Deterministic budget gate result DTO (service output for P3-01 and tests).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BudgetGateView {
    /// Owning project.
    pub project_id: ProjectId,
    /// Evaluated task, when the gate is task-scoped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Final gate decision.
    pub decision: BudgetGateDecision,
    /// Typed over-limit and unknown-usage reasons.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reasons: Vec<BudgetGateReasonView>,
    /// Project lifetime recorded spend in micro-units.
    pub project_spent_micros: u64,
    /// Project lifetime recorded total tokens.
    pub project_spent_tokens: u64,
    /// UTC daily bucket recorded spend in micro-units.
    pub daily_spent_micros: u64,
    /// UTC daily bucket recorded total tokens.
    pub daily_spent_tokens: u64,
    /// Task lifetime recorded spend in micro-units.
    pub task_spent_micros: u64,
    /// Task lifetime recorded total tokens.
    pub task_spent_tokens: u64,
    /// Remaining project cost headroom (absent when unlimited).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_remaining_micros: Option<u64>,
    /// Remaining project token headroom (absent when unlimited).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_remaining_tokens: Option<u64>,
    /// Remaining daily cost headroom (absent when unlimited).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub daily_remaining_micros: Option<u64>,
    /// Remaining daily token headroom (absent when unlimited).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub daily_remaining_tokens: Option<u64>,
    /// Remaining task cost headroom (absent when unlimited).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_remaining_micros: Option<u64>,
    /// Remaining task token headroom (absent when unlimited).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_remaining_tokens: Option<u64>,
    /// In-flight reservation added to every scope, in micro-units.
    pub reserved_micros: u64,
    /// In-flight reservation added to every scope, in tokens.
    pub reserved_tokens: u64,
    /// Unknown-cost ledger entries observed.
    pub unknown_cost_entries: u64,
    /// Unknown-token ledger entries observed.
    pub unknown_token_entries: u64,
    /// Active temporary boost slots for the project at evaluation time.
    pub active_boost_slots: u32,
    /// Active temporary boost count for the project at evaluation time.
    pub active_boost_count: u32,
    /// Earliest active boost expiry, when one exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_boost_expiry: Option<Timestamp>,
    /// UTC day bucket of the evaluation.
    pub bucket_date: SpendBucketDate,
    /// Next UTC midnight after the evaluation instant.
    pub next_utc_day_rollover: Timestamp,
    /// Automatic wake time when the wait can clear without an external change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wake_at: Option<Timestamp>,
    /// Time the gate was evaluated.
    pub evaluated_at: Timestamp,
}

/// Append-only spend ledger entry read model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SpendLedgerEntryView {
    /// Ledger entry id.
    pub id: SpendLedgerEntryId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Owning task. Absent for task-independent design generation spend rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Owning run, when tied to a run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<RunId>,
    /// Run attempt number, when tied to a run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempt: Option<u32>,
    /// Source discriminator (for example `run_usage` or `adjustment`).
    pub source: String,
    /// UTC calendar day bucket (`YYYY-MM-DD`).
    pub bucket_date: SpendBucketDate,
    /// Known cost subtotal in integer micro-units (preserved even when `cost_known` is false).
    pub cost_micros: u64,
    /// Input/prompt tokens (known partial consumption is preserved even when `tokens_known` is false).
    pub tokens_in: u64,
    /// Output/completion tokens (known partial consumption is preserved even when `tokens_known` is false).
    pub tokens_out: u64,
    /// False when at least one provider cost observation was missing; any known subtotal in
    /// `cost_micros` is still preserved (never fabricated as a complete total).
    pub cost_known: bool,
    /// False when at least one provider token counter was not reported; known counters stay populated.
    pub tokens_known: bool,
    /// When the spend occurred (UTC).
    pub occurred_at: Timestamp,
    /// When the ledger row was appended (UTC).
    pub created_at: Timestamp,
}

/// Strict query for listing spend ledger entries of one project.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SpendLedgerQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque pagination cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Filter by task id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Filter by run id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<RunId>,
    /// Filter by UTC day bucket.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bucket_date: Option<SpendBucketDate>,
    /// Filter by source discriminator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

impl Validate for SpendLedgerQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(limit) = self.limit {
            push_bounds(&mut issues, "/limit", u64::from(limit), 1, 200);
        }
        push_optional_text(&mut issues, "/source", self.source.as_deref(), 64);
        if let Some(source) = self.source.as_deref()
            && source.trim().is_empty()
        {
            issues.push(ValidationIssue::body(
                "/source",
                "required",
                "Must not be blank.",
            ));
        }
        issues
    }
}

/// Cursor page of spend ledger entries.
pub type SpendLedgerPage = CursorPage<SpendLedgerEntryView>;

/// Temporary boost kind (`capacity_slots` in v1).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BoostKind {
    /// Bounded scheduling capacity-slot boost.
    #[default]
    CapacitySlots,
}

impl BoostKind {
    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CapacitySlots => "capacity_slots",
        }
    }
}

/// Boost lifecycle status at request/evaluation time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BoostStatus {
    /// Grant starts in the future (`now < starts_at`).
    Scheduled,
    /// Grant is currently active (`starts_at <= now < expires_at`).
    Active,
    /// Grant expired or was released as expired.
    Expired,
    /// Grant was revoked or released as revoked.
    Revoked,
}

/// Reason a boost released its capacity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BoostReleaseReason {
    /// The configured window elapsed.
    Expired,
    /// A manager/owner revoked the boost.
    Revoked,
}

/// Strict `POST /api/v1/projects/{project_id}/boosts` grant request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateBoostRequest {
    /// Boost kind; defaults to `capacity_slots`.
    #[serde(default)]
    pub kind: BoostKind,
    /// Bounded capacity slots granted while active.
    pub slots: u32,
    /// Inclusive window start.
    pub starts_at: Timestamp,
    /// Exclusive window end.
    pub expires_at: Timestamp,
    /// Optional bounded reason/note for the grant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl Validate for CreateBoostRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_bounds(
            &mut issues,
            "/slots",
            u64::from(self.slots),
            1,
            u64::from(MAX_BOOST_SLOTS_PER_BOOST),
        );
        let start = i128::from(self.starts_at.unix_millis());
        let end = i128::from(self.expires_at.unix_millis());
        if end <= start {
            issues.push(ValidationIssue::body(
                "/expires_at",
                "out_of_range",
                "Must be after starts_at.",
            ));
        } else if end - start > i128::from(MAX_BOOST_DURATION_MS) {
            issues.push(ValidationIssue::body(
                "/expires_at",
                "out_of_range",
                format!("Boost window must be at most {MAX_BOOST_DURATION_MS} ms."),
            ));
        }
        if let Some(reason) = self.reason.as_deref() {
            if reason.trim().is_empty() {
                issues.push(ValidationIssue::body(
                    "/reason",
                    "required",
                    "Must not be blank when provided.",
                ));
            } else {
                push_optional_text(&mut issues, "/reason", Some(reason), MAX_BOOST_REASON_CHARS);
            }
        }
        issues
    }
}

/// Strict `POST /api/v1/projects/{project_id}/boosts/{boost_id}/revoke` request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RevokeBoostRequest {
    /// Required reason for revoking the boost.
    pub reason: String,
}

impl Validate for RevokeBoostRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.reason.trim().is_empty() {
            issues.push(ValidationIssue::body(
                "/reason",
                "required",
                "Must not be empty.",
            ));
        } else {
            push_required_text(&mut issues, "/reason", &self.reason, MAX_BOOST_REASON_CHARS);
        }
        issues
    }
}

/// Temporary boost read model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BoostView {
    /// Boost id.
    pub id: BoostId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Boost kind.
    pub kind: BoostKind,
    /// Configured capacity slots.
    pub slots: u32,
    /// Optional grant reason/note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Inclusive window start.
    pub starts_at: Timestamp,
    /// Exclusive window end.
    pub expires_at: Timestamp,
    /// Lifecycle status at the evaluation time.
    pub status: BoostStatus,
    /// Slots effective at the evaluation time (zero unless active).
    pub effective_slots: u32,
    /// Revocation timestamp when revoked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revoked_at: Option<Timestamp>,
    /// Required reason recorded when revoked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revoke_reason: Option<String>,
    /// Persisted release timestamp once capacity released.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub released_at: Option<Timestamp>,
    /// Persisted release reason once capacity released.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub released_reason: Option<BoostReleaseReason>,
    /// Account that granted the boost, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<AccountId>,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// Strict query for listing a project's temporary boosts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoostListQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque pagination cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Optional lifecycle status filter evaluated at request time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<BoostStatus>,
}

impl Validate for BoostListQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(limit) = self.limit {
            push_bounds(&mut issues, "/limit", u64::from(limit), 1, 200);
        }
        issues
    }
}

/// Cursor page of temporary boosts.
pub type BoostPage = CursorPage<BoostView>;

/// Payload for [`EVENT_BUDGET_WAIT_STARTED`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BudgetWaitStartedPayload {
    /// Owning project.
    pub project_id: ProjectId,
    /// Waiting task.
    pub task_id: TaskId,
    /// Stable reason codes that caused the wait.
    #[serde(default)]
    pub reason_codes: Vec<BudgetGateReasonCode>,
    /// Automatic wake time when waiting can clear without an external change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wake_at: Option<Timestamp>,
}

/// Payload for [`EVENT_BUDGET_WAIT_CLEARED`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BudgetWaitClearedPayload {
    /// Owning project.
    pub project_id: ProjectId,
    /// Task whose wait cleared.
    pub task_id: TaskId,
    /// Resulting gate decision (`allow` or `block`).
    pub decision: BudgetGateDecision,
}

/// Payload for [`EVENT_BUDGET_BOOST_GRANTED`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BudgetBoostGrantedPayload {
    /// Owning project.
    pub project_id: ProjectId,
    /// Granted boost id.
    pub boost_id: BoostId,
    /// Granted slots.
    pub slots: u32,
    /// Inclusive window start.
    pub starts_at: Timestamp,
    /// Exclusive window end.
    pub expires_at: Timestamp,
}

/// Payload for [`EVENT_BUDGET_BOOST_REVOKED`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BudgetBoostRevokedPayload {
    /// Owning project.
    pub project_id: ProjectId,
    /// Revoked boost id.
    pub boost_id: BoostId,
    /// Slots released by the revocation.
    pub released_slots: u32,
}

/// Payload for [`EVENT_BUDGET_SPEND_RECORDED`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BudgetSpendRecordedPayload {
    /// Owning project.
    pub project_id: ProjectId,
    /// Owning task when the spend belongs to a task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Owning run when the spend belongs to a run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<RunId>,
    /// Run/command attempt number when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempt: Option<u32>,
    /// UTC day bucket of the spend.
    pub bucket_date: SpendBucketDate,
    /// Cost in integer micro-units.
    pub cost_micros: u64,
    /// Input tokens.
    pub tokens_in: u64,
    /// Output tokens.
    pub tokens_out: u64,
    /// Whether cost was reported.
    pub cost_known: bool,
    /// Whether token counts were reported.
    pub tokens_known: bool,
}

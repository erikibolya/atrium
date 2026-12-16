//! Budget evaluation rules over integer micro-units and token counts.
//!
//! Money is represented as integer micro-units (`cost_micros`) rather than floating point. The
//! module stays pure and deterministic: it never reads a clock, database or environment. Callers
//! pass an explicit `now` in Unix milliseconds so UTC day boundaries and rollover wake times are
//! reproducible in tests.
//!
//! # Semantics
//!
//! - A scope is within budget while `spent <= limit`; spending more than the limit is over budget
//!   and yields a typed [`BudgetViolation`] with a stable [`BudgetReasonCode`].
//! - Scopes are the project total, the current UTC calendar day bucket (`YYYY-MM-DD`) and an
//!   optional per-task total. Each scope checks both `cost_micros` and total tokens
//!   (`input_tokens + output_tokens`).
//! - An optional in-flight reservation is added to every scope before comparison. Arithmetic is
//!   overflow-safe: comparisons use 128-bit accumulators so `u64::MAX` inputs can never wrap into a
//!   false "within budget" result.
//! - Over budget on the project or daily scope produces a `Wait` decision (the task stays queued);
//!   over budget on the task scope produces a `Block` decision so the task needs attention without
//!   consuming another attempt. A daily-only wait wakes at the next UTC midnight
//!   ([`next_utc_day_rollover_millis`]); project or task overages need an external change (budget
//!   raise, spend adjustment or boost) and therefore report no automatic wake time.
//! - Missing/unknown provider cost or token usage is never silently treated as zero. Callers pass
//!   unknown-entry counts and an explicit [`UnknownCostPolicy`]. `AllowWithWarning` keeps
//!   scheduling moving while surfacing the unknown entries in the result (the documented default);
//!   `Wait` keeps the task queued and `Block` blocks for attention.
//!
//! The original single-limit [`BudgetEvaluation`] / [`evaluate_budget`] API is preserved.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Milliseconds in one UTC day.
pub const MILLIS_PER_DAY: i64 = 86_400_000;

/// Result of comparing spend with a limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetEvaluation {
    /// Spend observed so far, in integer micro-units.
    pub spent_micros: u64,
    /// Configured limit, in integer micro-units.
    pub limit_micros: u64,
}

impl BudgetEvaluation {
    /// True when spend is within the limit (`spent <= limit`).
    #[must_use]
    pub const fn is_within_budget(&self) -> bool {
        self.spent_micros <= self.limit_micros
    }

    /// True when spend exceeds the limit (`spent > limit`).
    #[must_use]
    pub const fn is_over_budget(&self) -> bool {
        self.spent_micros > self.limit_micros
    }

    /// Amount by which spend exceeds the limit, or zero when still within budget.
    #[must_use]
    pub const fn over_by_micros(&self) -> u64 {
        self.spent_micros.saturating_sub(self.limit_micros)
    }

    /// Remaining spend before the limit is exceeded (zero when over budget).
    #[must_use]
    pub const fn remaining_micros(&self) -> u64 {
        self.limit_micros.saturating_sub(self.spent_micros)
    }
}

/// Evaluates spend against a limit.
///
/// Spending exactly up to the limit is still within budget; exceeding it is over budget.
#[must_use]
pub const fn evaluate_budget(spent_micros: u64, limit_micros: u64) -> BudgetEvaluation {
    BudgetEvaluation {
        spent_micros,
        limit_micros,
    }
}

/// A UTC calendar day bucket (`YYYY-MM-DD`) used for daily spend limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct BudgetDay {
    /// Gregorian year.
    pub year: i32,
    /// Month in `1..=12`.
    pub month: u8,
    /// Day of month in `1..=31`.
    pub day: u8,
}

impl BudgetDay {
    /// Creates a validated UTC calendar day.
    #[must_use]
    pub fn new(year: i32, month: u8, day: u8) -> Option<Self> {
        if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
            return None;
        }
        Some(Self { year, month, day })
    }

    /// Returns the UTC calendar day containing the given Unix millisecond instant.
    #[must_use]
    pub fn from_unix_millis(unix_millis: i64) -> Self {
        let days = unix_millis.div_euclid(MILLIS_PER_DAY);
        let (year, month, day) = civil_from_days(days);
        let month = u8::try_from(month).unwrap_or(1);
        let day = u8::try_from(day).unwrap_or(1);
        Self { year, month, day }
    }

    /// Parses a strict `YYYY-MM-DD` UTC calendar date.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        let bytes = value.as_bytes();
        if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
            return None;
        }
        let year = parse_date_digits(&bytes[0..4])?;
        let month = u8::try_from(parse_date_digits(&bytes[5..7])?).ok()?;
        let day = u8::try_from(parse_date_digits(&bytes[8..10])?).ok()?;
        Self::new(year, month, day)
    }

    /// Returns the inclusive start of this day in Unix milliseconds.
    #[must_use]
    pub fn start_unix_millis(self) -> i64 {
        let days = days_from_civil(self.year, self.month, self.day);
        let millis = i128::from(days) * i128::from(MILLIS_PER_DAY);
        i64::try_from(millis).unwrap_or(if millis < 0 { i64::MIN } else { i64::MAX })
    }

    /// Returns the exclusive end (next midnight) of this day in Unix milliseconds.
    #[must_use]
    pub fn end_unix_millis(self) -> i64 {
        self.start_unix_millis().saturating_add(MILLIS_PER_DAY)
    }
}

impl fmt::Display for BudgetDay {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{:04}-{:02}-{:02}",
            self.year, self.month, self.day
        )
    }
}

/// Returns the UTC calendar day bucket containing `unix_millis`.
#[must_use]
pub fn utc_day_bucket(unix_millis: i64) -> BudgetDay {
    BudgetDay::from_unix_millis(unix_millis)
}

/// Returns the Unix millisecond instant of the next UTC midnight after `unix_millis`.
#[must_use]
pub fn next_utc_day_rollover_millis(unix_millis: i64) -> i64 {
    utc_day_bucket(unix_millis).end_unix_millis()
}

/// Returns the inclusive start and exclusive end of the UTC day containing `unix_millis`.
#[must_use]
pub fn utc_day_bounds_millis(unix_millis: i64) -> (i64, i64) {
    let day = utc_day_bucket(unix_millis);
    (day.start_unix_millis(), day.end_unix_millis())
}

/// Cost and token limits for one budget scope.
///
/// `None` means the dimension is unlimited. A limit of zero is valid and only allows zero spend
/// (`spent <= limit`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetLimit {
    /// Maximum `cost_micros` allowed in the scope.
    pub limit_micros: Option<u64>,
    /// Maximum total tokens (`input_tokens + output_tokens`) allowed in the scope.
    pub limit_tokens: Option<u64>,
}

impl BudgetLimit {
    /// Creates a limit pair.
    #[must_use]
    pub const fn new(limit_micros: Option<u64>, limit_tokens: Option<u64>) -> Self {
        Self {
            limit_micros,
            limit_tokens,
        }
    }

    /// An unlimited scope.
    pub const UNLIMITED: Self = Self {
        limit_micros: None,
        limit_tokens: None,
    };

    /// True when neither dimension is bounded.
    #[must_use]
    pub const fn is_unlimited(&self) -> bool {
        self.limit_micros.is_none() && self.limit_tokens.is_none()
    }

    /// True when at least one dimension is bounded.
    #[must_use]
    pub const fn has_any(&self) -> bool {
        !self.is_unlimited()
    }
}

/// Observed or reserved spend in integer micro-units and token counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpendAmount {
    /// Monetary cost in integer micro-units.
    pub cost_micros: u64,
    /// Input/prompt tokens.
    pub input_tokens: u64,
    /// Output/completion tokens.
    pub output_tokens: u64,
}

impl SpendAmount {
    /// Zero spend.
    pub const ZERO: Self = Self {
        cost_micros: 0,
        input_tokens: 0,
        output_tokens: 0,
    };

    /// Creates a spend amount.
    #[must_use]
    pub const fn new(cost_micros: u64, input_tokens: u64, output_tokens: u64) -> Self {
        Self {
            cost_micros,
            input_tokens,
            output_tokens,
        }
    }

    /// Total tokens (`input_tokens + output_tokens`), saturating at `u64::MAX`.
    #[must_use]
    pub const fn total_tokens(&self) -> u64 {
        self.input_tokens.saturating_add(self.output_tokens)
    }

    /// Component-wise saturating addition.
    #[must_use]
    pub const fn saturating_add(&self, other: Self) -> Self {
        Self {
            cost_micros: self.cost_micros.saturating_add(other.cost_micros),
            input_tokens: self.input_tokens.saturating_add(other.input_tokens),
            output_tokens: self.output_tokens.saturating_add(other.output_tokens),
        }
    }

    /// True when cost and both token counters are zero.
    #[must_use]
    pub const fn is_zero(&self) -> bool {
        self.cost_micros == 0 && self.input_tokens == 0 && self.output_tokens == 0
    }
}

/// Limits for the three budget scopes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetLimits {
    /// Project lifetime total limit.
    pub project: BudgetLimit,
    /// Current UTC day bucket limit.
    pub daily: BudgetLimit,
    /// Optional per-task lifetime total limit.
    pub task: BudgetLimit,
}

impl BudgetLimits {
    /// Creates scope limits.
    #[must_use]
    pub const fn new(project: BudgetLimit, daily: BudgetLimit, task: BudgetLimit) -> Self {
        Self {
            project,
            daily,
            task,
        }
    }
}

/// Recorded spend snapshot and optional in-flight reservation for one gate evaluation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetSpendSnapshot {
    /// Project lifetime recorded spend.
    pub project_total: SpendAmount,
    /// Recorded spend in the current UTC day bucket.
    pub daily: SpendAmount,
    /// Recorded spend for the evaluated task.
    pub task_total: SpendAmount,
    /// In-flight reservation added to the project and daily scopes while runs are admitted.
    pub in_flight_reservation: SpendAmount,
    /// In-flight reservation added to the task scope. When `None`, `in_flight_reservation` is
    /// used for the task scope too (single-task gate callers).
    #[serde(default)]
    pub task_in_flight_reservation: Option<SpendAmount>,
    /// Number of ledger entries whose cost is unknown.
    pub unknown_cost_entries: u64,
    /// Number of ledger entries whose token counts are unknown.
    pub unknown_token_entries: u64,
}

/// Policy for ledger entries with unknown/missing cost or token usage.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnknownCostPolicy {
    /// Allow scheduling and surface the unknown entries in the gate result (documented default).
    #[default]
    AllowWithWarning,
    /// Keep the task waiting until the missing usage is corrected or the policy changes.
    Wait,
    /// Block the task for human attention.
    Block,
}

/// Stable reason codes for an over-budget or unknown-usage gate result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BudgetReasonCode {
    /// Project lifetime spend exceeds the project limit.
    ProjectBudgetExceeded,
    /// Today's UTC spend exceeds the daily limit.
    DailyBudgetExceeded,
    /// Task spend exceeds the task limit.
    TaskBudgetExceeded,
    /// At least one ledger entry has unknown cost.
    UnknownCost,
    /// At least one ledger entry has unknown token counts.
    UnknownTokens,
}

impl BudgetReasonCode {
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

impl fmt::Display for BudgetReasonCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Budget metric a violation refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BudgetMetric {
    /// Monetary `cost_micros`.
    CostMicros,
    /// Total tokens (`input_tokens + output_tokens`).
    Tokens,
}

/// Budget scope a violation refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BudgetScopeKind {
    /// Project lifetime total.
    Project,
    /// UTC daily bucket.
    Daily,
    /// Per-task total.
    Task,
}

/// One over-budget violation with exact observed/limit values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetViolation {
    /// Scope that exceeded its limit.
    pub scope: BudgetScopeKind,
    /// Metric that exceeded its limit.
    pub metric: BudgetMetric,
    /// Stable reason code for this violation.
    pub reason: BudgetReasonCode,
    /// Effective spend (recorded + in-flight reservation), saturated to `u64::MAX`.
    pub spent: u64,
    /// Configured limit.
    pub limit: u64,
    /// Amount by which spend exceeds the limit, saturated to `u64::MAX`.
    pub over_by: u64,
}

/// Remaining headroom per scope; `None` means the scope is unlimited.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetRemaining {
    /// Remaining project cost before the limit is exceeded.
    pub project_micros: Option<u64>,
    /// Remaining project tokens before the limit is exceeded.
    pub project_tokens: Option<u64>,
    /// Remaining daily cost before the limit is exceeded.
    pub daily_micros: Option<u64>,
    /// Remaining daily tokens before the limit is exceeded.
    pub daily_tokens: Option<u64>,
    /// Remaining task cost before the limit is exceeded.
    pub task_micros: Option<u64>,
    /// Remaining task tokens before the limit is exceeded.
    pub task_tokens: Option<u64>,
}

/// Gate decision for scheduling/claiming a task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BudgetGateDecision {
    /// Task may be scheduled/claimed within budget.
    Allow,
    /// Task stays Ready/waiting without consuming attempts.
    Wait,
    /// Task cap exceeded or unknown usage blocked by policy; needs attention.
    Block,
}

/// Complete deterministic budget gate evaluation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetGateEvaluation {
    /// Final decision.
    pub decision: BudgetGateDecision,
    /// Over-limit violations across project, daily and task scopes.
    pub violations: Vec<BudgetViolation>,
    /// Remaining headroom per bounded scope.
    pub remaining: BudgetRemaining,
    /// Effective project spend including the in-flight reservation.
    pub effective_project: SpendAmount,
    /// Effective daily spend including the in-flight reservation.
    pub effective_daily: SpendAmount,
    /// Effective task spend including the in-flight reservation.
    pub effective_task: SpendAmount,
    /// In-flight reservation included in every scope.
    pub reservation: SpendAmount,
    /// Number of unknown-cost ledger entries observed.
    pub unknown_cost_entries: u64,
    /// Number of unknown-token ledger entries observed.
    pub unknown_token_entries: u64,
    /// Unknown-usage reason codes that apply to this evaluation.
    pub unknown_reasons: Vec<BudgetReasonCode>,
    /// UTC day bucket of the evaluated instant.
    pub day_bucket: BudgetDay,
    /// Unix milliseconds of the next UTC midnight after `now`.
    pub next_utc_day_rollover_unix_millis: i64,
    /// Automatic wake time when waiting can clear without an external change (daily-only wait).
    pub wake_at_unix_millis: Option<i64>,
}

impl BudgetGateEvaluation {
    /// True when the decision is [`BudgetGateDecision::Allow`].
    #[must_use]
    pub const fn is_allowed(&self) -> bool {
        matches!(self.decision, BudgetGateDecision::Allow)
    }

    /// True when the decision is [`BudgetGateDecision::Wait`].
    #[must_use]
    pub const fn is_waiting(&self) -> bool {
        matches!(self.decision, BudgetGateDecision::Wait)
    }

    /// True when the decision is [`BudgetGateDecision::Block`].
    #[must_use]
    pub const fn is_blocked(&self) -> bool {
        matches!(self.decision, BudgetGateDecision::Block)
    }
}

pub(crate) fn add_u128(left: u64, right: u64) -> u128 {
    u128::from(left) + u128::from(right)
}

fn clamp_u128(value: u128) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

fn check_scope_metric(
    violations: &mut Vec<BudgetViolation>,
    scope: BudgetScopeKind,
    reason: BudgetReasonCode,
    metric: BudgetMetric,
    effective: u128,
    limit: Option<u64>,
) -> Option<u64> {
    let limit = limit?;
    let limit_u128 = u128::from(limit);
    if effective > limit_u128 {
        violations.push(BudgetViolation {
            scope,
            metric,
            reason,
            spent: clamp_u128(effective),
            limit,
            over_by: clamp_u128(effective - limit_u128),
        });
    }
    Some(clamp_u128(u128::from(limit).saturating_sub(effective)))
}

/// Evaluates project, daily and task limits against recorded spend plus an optional reservation.
///
/// The boundary is exact: `spent == limit` is within budget and produces no violation.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn evaluate_budget_gate(
    now_unix_millis: i64,
    limits: &BudgetLimits,
    spend: &BudgetSpendSnapshot,
    unknown_policy: UnknownCostPolicy,
) -> BudgetGateEvaluation {
    let reservation = spend.in_flight_reservation;
    let task_reservation = spend.task_in_flight_reservation.unwrap_or(reservation);
    let project_cost = add_u128(spend.project_total.cost_micros, reservation.cost_micros);
    let project_tokens = add_u128(spend.project_total.input_tokens, reservation.input_tokens)
        + add_u128(spend.project_total.output_tokens, reservation.output_tokens);
    let daily_cost = add_u128(spend.daily.cost_micros, reservation.cost_micros);
    let daily_tokens = add_u128(spend.daily.input_tokens, reservation.input_tokens)
        + add_u128(spend.daily.output_tokens, reservation.output_tokens);
    let task_cost = add_u128(spend.task_total.cost_micros, task_reservation.cost_micros);
    let task_tokens = add_u128(spend.task_total.input_tokens, task_reservation.input_tokens)
        + add_u128(
            spend.task_total.output_tokens,
            task_reservation.output_tokens,
        );

    let mut violations = Vec::new();
    let remaining = BudgetRemaining {
        project_micros: check_scope_metric(
            &mut violations,
            BudgetScopeKind::Project,
            BudgetReasonCode::ProjectBudgetExceeded,
            BudgetMetric::CostMicros,
            project_cost,
            limits.project.limit_micros,
        ),
        project_tokens: check_scope_metric(
            &mut violations,
            BudgetScopeKind::Project,
            BudgetReasonCode::ProjectBudgetExceeded,
            BudgetMetric::Tokens,
            project_tokens,
            limits.project.limit_tokens,
        ),
        daily_micros: check_scope_metric(
            &mut violations,
            BudgetScopeKind::Daily,
            BudgetReasonCode::DailyBudgetExceeded,
            BudgetMetric::CostMicros,
            daily_cost,
            limits.daily.limit_micros,
        ),
        daily_tokens: check_scope_metric(
            &mut violations,
            BudgetScopeKind::Daily,
            BudgetReasonCode::DailyBudgetExceeded,
            BudgetMetric::Tokens,
            daily_tokens,
            limits.daily.limit_tokens,
        ),
        task_micros: check_scope_metric(
            &mut violations,
            BudgetScopeKind::Task,
            BudgetReasonCode::TaskBudgetExceeded,
            BudgetMetric::CostMicros,
            task_cost,
            limits.task.limit_micros,
        ),
        task_tokens: check_scope_metric(
            &mut violations,
            BudgetScopeKind::Task,
            BudgetReasonCode::TaskBudgetExceeded,
            BudgetMetric::Tokens,
            task_tokens,
            limits.task.limit_tokens,
        ),
    };

    let mut unknown_reasons = Vec::new();
    if spend.unknown_cost_entries > 0 {
        unknown_reasons.push(BudgetReasonCode::UnknownCost);
    }
    if spend.unknown_token_entries > 0 {
        unknown_reasons.push(BudgetReasonCode::UnknownTokens);
    }
    let has_unknown = !unknown_reasons.is_empty();

    let has_task_violation = violations
        .iter()
        .any(|violation| violation.scope == BudgetScopeKind::Task);
    let has_wait_violation = violations.iter().any(|violation| {
        matches!(
            violation.scope,
            BudgetScopeKind::Project | BudgetScopeKind::Daily
        )
    });

    let decision =
        if has_task_violation || (has_unknown && unknown_policy == UnknownCostPolicy::Block) {
            BudgetGateDecision::Block
        } else if has_wait_violation || (has_unknown && unknown_policy == UnknownCostPolicy::Wait) {
            BudgetGateDecision::Wait
        } else {
            BudgetGateDecision::Allow
        };

    let day_bucket = utc_day_bucket(now_unix_millis);
    let next_rollover = day_bucket.end_unix_millis();
    let unknown_wait = has_unknown
        && matches!(
            unknown_policy,
            UnknownCostPolicy::Wait | UnknownCostPolicy::Block
        );
    let daily_only_wait = decision == BudgetGateDecision::Wait
        && !unknown_wait
        && !violations.is_empty()
        && violations
            .iter()
            .all(|violation| violation.scope == BudgetScopeKind::Daily);
    let wake_at_unix_millis = daily_only_wait.then_some(next_rollover);

    BudgetGateEvaluation {
        decision,
        violations,
        remaining,
        effective_project: spend.project_total.saturating_add(reservation),
        effective_daily: spend.daily.saturating_add(reservation),
        effective_task: spend.task_total.saturating_add(task_reservation),
        reservation,
        unknown_cost_entries: spend.unknown_cost_entries,
        unknown_token_entries: spend.unknown_token_entries,
        unknown_reasons,
        day_bucket,
        next_utc_day_rollover_unix_millis: next_rollover,
        wake_at_unix_millis,
    }
}

fn parse_date_digits(slice: &[u8]) -> Option<i32> {
    let mut value: i32 = 0;
    for byte in slice {
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value
            .checked_mul(10)?
            .checked_add(i32::from(*byte - b'0'))?;
    }
    Some(value)
}

const fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

const fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

fn days_from_civil(year: i32, month: u8, day: u8) -> i64 {
    let year = i64::from(year);
    let adjusted_year = if month <= 2 { year - 1 } else { year };
    let era = if adjusted_year >= 0 {
        adjusted_year
    } else {
        adjusted_year - 399
    } / 400;
    let year_of_era = adjusted_year - era * 400;
    let shifted_month = (i64::from(month) + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = if month <= 2 { year + 1 } else { year };
    (
        i32::try_from(year).unwrap_or(i32::MAX),
        u32::try_from(month).unwrap_or(1),
        u32::try_from(day).unwrap_or(1),
    )
}

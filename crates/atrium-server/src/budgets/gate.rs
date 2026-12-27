//! Budget gate service for the scheduler/claim path (P3-01/P2-01 integration point).
//!
//! # Admission policy (documented, honest)
//!
//! - The gate evaluates recorded ledger spend for the project lifetime, the current UTC day
//!   bucket and the task lifetime against configured limits using the shared pure core rules
//!   (`spent <= limit` is within budget).
//! - Project/daily overage returns [`BudgetGateDecision::Wait`]: the task stays `Ready` with no
//!   attempt consumed and a persisted `budget_waits` row. `budget.wait_started` /
//!   `budget.wait_cleared` events and audit rows are written exactly once per wait transition.
//! - Task-level overage (or an unknown-usage `Block` policy) transitions a `Ready` task to
//!   `Blocked` with `needs_attention_reason = "budget_exhausted"` without touching attempts and
//!   cancels any queued `run_task` command.
//! - Optional in-flight reservations are persisted in `budget_reservations`. `gate_and_reserve_in_tx`
//!   locks the project row, sums active reservations plus the caller-supplied reservation estimate
//!   and stores the reservation when allowed; `record_run_spend_in_tx` consumes it on completion,
//!   and expired/cancelled reservations release deterministically. When callers pass no reservation
//!   amount, the documented bounded-overshoot policy applies: concurrent admissions made while
//!   recorded spend is within budget may overshoot by the actual recorded usage of those in-flight
//!   runs (never fabricated spend). Callers that need conserved no-overshoot budgeting pass a
//!   per-run estimate/token reservation.
//! - Wake hints: wait rows store the deterministic UTC rollover wake time; `wake_schedule_in_tx`
//!   reports due waits, the next open wait wake time, the next UTC midnight, the next boost
//!   transition and the next reservation expiry. Budget raise/boost/spend mutations also emit
//!   durable project events (`budget.updated`, `budget.boost_*`, `budget.spend_recorded`,
//!   `budget.wait_cleared`) in the same transaction.

use atrium_contracts::budgets::{
    BudgetGateDecision as WireDecision, BudgetGateReasonCode, BudgetGateReasonView, BudgetGateView,
    BudgetMetric, EVENT_BUDGET_WAIT_CLEARED, EVENT_BUDGET_WAIT_STARTED, SpendBucketDate,
};
use atrium_contracts::ids::{ProjectId, TaskId};
use atrium_core::TaskStatus;
use atrium_core::budget::{
    BudgetGateDecision as CoreDecision, BudgetGateEvaluation, BudgetMetric as CoreMetric,
    BudgetReasonCode as CoreReasonCode, BudgetScopeKind as CoreScope, BudgetSpendSnapshot,
    BudgetViolation, SpendAmount, UnknownCostPolicy, evaluate_budget_gate,
    next_utc_day_rollover_millis,
};
use serde_json::{Value, json};
use sqlx::{PgPool, Postgres, Row, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::budgets::boosts::{
    BoostWindowSummary, active_boost_summary_in_conn, next_boost_transition_in_conn,
    sweep_expired_boosts_in_tx,
};
use crate::budgets::error::{
    BudgetActor, BudgetError, append_budget_event_in_tx, datetime_from_unix_millis,
    record_budget_audit_in_tx, timestamp_from_datetime, utc_date_of,
};
use crate::budgets::ledger::{active_reserved_in_conn, sum_spend_in_conn};
use crate::budgets::limits::fetch_limits_in_conn;
use crate::queue::{TaskRecord, TaskTransitionInput, lock_task_in_tx, transition_task_in_tx};

/// Default lifetime of a persisted in-flight reservation (1 hour).
pub const DEFAULT_RESERVATION_TTL: Duration = Duration::seconds(3_600);

/// Audit action recorded when a task starts waiting for budget.
pub const AUDIT_BUDGET_WAIT_STARTED: &str = "budget.wait_started";
/// Audit action recorded when a task's budget wait clears.
pub const AUDIT_BUDGET_WAIT_CLEARED: &str = "budget.wait_cleared";

/// Request for one budget gate evaluation/reservation.
#[derive(Debug, Clone)]
pub struct GateRequest {
    /// Owning project.
    pub project_id: Uuid,
    /// Optional task being gated.
    pub task_id: Option<Uuid>,
    /// Explicit server time.
    pub now: OffsetDateTime,
    /// Optional caller-supplied cost/token reservation estimate.
    pub reservation: SpendAmount,
    /// Whether the reservation cost is known (false preserves unknown vs zero price).
    pub reservation_cost_known: bool,
    /// Whether the reservation token estimate is known.
    pub reservation_tokens_known: bool,
    /// Reservation phase (`run`, `agent`, `reviewer`, `design`).
    pub reservation_phase: &'static str,
    /// Optional run associated with the reservation at acquisition time.
    pub reservation_run_id: Option<Uuid>,
    /// Optional design generation job associated with a task-independent reservation.
    pub reservation_design_generation_job_id: Option<Uuid>,
    /// Task-independent screenshot discussion command.
    pub capture_command_id: Option<Uuid>,
    /// Optional idempotency key for the reservation record.
    pub reservation_key: Option<String>,
    /// Reservation lifetime before automatic release.
    pub reservation_ttl: Duration,
    /// Policy applied to unknown-cost/token ledger entries.
    pub unknown_policy: UnknownCostPolicy,
    /// Optional audit/event actor (defaults to system).
    pub actor: Option<BudgetActor>,
}

impl GateRequest {
    /// Creates a check-only request with no reservation and the default unknown-cost policy.
    #[must_use]
    pub fn new(project_id: Uuid, now: OffsetDateTime) -> Self {
        Self {
            project_id,
            task_id: None,
            now,
            reservation: SpendAmount::ZERO,
            reservation_cost_known: true,
            reservation_tokens_known: true,
            reservation_phase: "run",
            reservation_run_id: None,
            reservation_design_generation_job_id: None,
            capture_command_id: None,
            reservation_key: None,
            reservation_ttl: DEFAULT_RESERVATION_TTL,
            unknown_policy: UnknownCostPolicy::default(),
            actor: None,
        }
    }

    /// Attaches the task being gated.
    #[must_use]
    pub const fn with_task(mut self, task_id: Uuid) -> Self {
        self.task_id = Some(task_id);
        self
    }

    /// Attaches a reservation estimate and optional idempotency key.
    #[must_use]
    pub fn with_reservation(
        mut self,
        reservation: SpendAmount,
        reservation_key: Option<String>,
    ) -> Self {
        self.reservation = reservation;
        self.reservation_key = reservation_key;
        self
    }

    /// Attaches a model-call estimate (including review) and preserves known vs unknown price.
    #[must_use]
    pub fn with_call_estimate(
        mut self,
        estimate: &atrium_core::budget::ModelCallEstimate,
        reservation_key: Option<String>,
    ) -> Self {
        self.reservation = estimate.reservation_amount();
        self.reservation_cost_known = estimate.cost_known();
        self.reservation_tokens_known = estimate.tokens_known;
        self.reservation_phase = estimate.phase.as_str();
        self.reservation_key = reservation_key;
        self
    }

    /// Attaches a whole-run estimate (agent plus optional reviewer) and preserves known/unknown.
    #[must_use]
    pub fn with_run_estimate(
        mut self,
        estimate: &atrium_core::budget::RunBudgetEstimate,
        reservation_run_id: Option<Uuid>,
        reservation_key: Option<String>,
    ) -> Self {
        self.reservation = estimate.reservation_amount();
        self.reservation_cost_known = estimate.cost_known;
        self.reservation_tokens_known = estimate.tokens_known;
        self.reservation_phase = "run";
        self.reservation_run_id = reservation_run_id;
        self.reservation_key = reservation_key;
        self
    }

    /// Attaches a design generation job owning a task-independent reservation.
    #[must_use]
    pub fn with_design_generation_job(mut self, design_generation_job_id: Uuid) -> Self {
        self.reservation_design_generation_job_id = Some(design_generation_job_id);
        self
    }

    /// Overrides reservation metadata (known flags, phase, run id).
    #[must_use]
    pub fn with_reservation_metadata(
        mut self,
        cost_known: bool,
        tokens_known: bool,
        phase: &'static str,
        run_id: Option<Uuid>,
    ) -> Self {
        self.reservation_cost_known = cost_known;
        self.reservation_tokens_known = tokens_known;
        self.reservation_phase = phase;
        self.reservation_run_id = run_id;
        self
    }

    /// Attaches an audit/event actor.
    #[must_use]
    pub fn with_actor(mut self, actor: BudgetActor) -> Self {
        self.actor = Some(actor);
        self
    }
}

/// Result of one budget gate evaluation, including wait/reservation transitions.
#[derive(Debug, Clone)]
pub struct GateOutcome {
    /// Owning project.
    pub project_id: Uuid,
    /// Evaluated task, when task-scoped.
    pub task_id: Option<Uuid>,
    /// Explicit evaluation time.
    pub now: OffsetDateTime,
    /// Core gate evaluation.
    pub evaluation: BudgetGateEvaluation,
    /// Recorded spend snapshot plus the reservation included in the evaluation.
    pub spend: BudgetSpendSnapshot,
    /// Active boost summary for the project at evaluation time.
    pub boost_summary: BoostWindowSummary,
    /// Newly acquired or reused reservation id, when any.
    pub reservation_id: Option<Uuid>,
    /// True when this call inserted a new `budget.wait_started` row/event/audit.
    pub wait_started: bool,
    /// True when this call cleared an open wait and emitted `budget.wait_cleared`.
    pub wait_cleared: bool,
    /// True when this call transitioned a Ready task to Blocked for task-cap policy.
    pub task_blocked: bool,
}

impl GateOutcome {
    /// Final core gate decision.
    #[must_use]
    pub const fn decision(&self) -> CoreDecision {
        self.evaluation.decision
    }

    /// Converts the outcome into the wire gate view DTO.
    ///
    /// # Errors
    ///
    /// Returns [`BudgetError::CorruptRow`] when a timestamp/date is out of range.
    #[allow(clippy::too_many_lines)]
    pub fn to_view(&self) -> Result<BudgetGateView, BudgetError> {
        let mut reasons: Vec<BudgetGateReasonView> = self
            .evaluation
            .violations
            .iter()
            .map(|violation| BudgetGateReasonView {
                code: wire_reason_code(violation.reason),
                metric: Some(wire_metric(violation.metric)),
                spent: Some(violation.spent),
                limit: Some(violation.limit),
                over_by: Some(violation.over_by),
            })
            .collect();
        for reason in &self.evaluation.unknown_reasons {
            reasons.push(BudgetGateReasonView {
                code: wire_reason_code(*reason),
                metric: None,
                spent: None,
                limit: None,
                over_by: None,
            });
        }
        let evaluation = &self.evaluation;
        Ok(BudgetGateView {
            project_id: ProjectId::from_uuid(self.project_id),
            task_id: self.task_id.map(TaskId::from_uuid),
            decision: match evaluation.decision {
                CoreDecision::Allow => WireDecision::Allow,
                CoreDecision::Wait => WireDecision::Wait,
                CoreDecision::Block => WireDecision::Block,
            },
            reasons,
            project_spent_micros: self.spend.project_total.cost_micros,
            project_spent_tokens: self.spend.project_total.total_tokens(),
            daily_spent_micros: self.spend.daily.cost_micros,
            daily_spent_tokens: self.spend.daily.total_tokens(),
            task_spent_micros: self.spend.task_total.cost_micros,
            task_spent_tokens: self.spend.task_total.total_tokens(),
            project_remaining_micros: evaluation.remaining.project_micros,
            project_remaining_tokens: evaluation.remaining.project_tokens,
            daily_remaining_micros: evaluation.remaining.daily_micros,
            daily_remaining_tokens: evaluation.remaining.daily_tokens,
            task_remaining_micros: evaluation.remaining.task_micros,
            task_remaining_tokens: evaluation.remaining.task_tokens,
            reserved_micros: self.spend.in_flight_reservation.cost_micros,
            reserved_tokens: self.spend.in_flight_reservation.total_tokens(),
            unknown_cost_entries: evaluation.unknown_cost_entries,
            unknown_token_entries: evaluation.unknown_token_entries,
            active_boost_slots: self.boost_summary.active_slots,
            active_boost_count: self.boost_summary.active_count,
            next_boost_expiry: self
                .boost_summary
                .next_expiry_at
                .map(timestamp_from_datetime)
                .transpose()?,
            bucket_date: SpendBucketDate::parse(&evaluation.day_bucket.to_string())
                .map_err(|_| BudgetError::CorruptRow)?,
            next_utc_day_rollover: timestamp_from_datetime(datetime_from_unix_millis(
                evaluation.next_utc_day_rollover_unix_millis,
            )?)?,
            wake_at: evaluation
                .wake_at_unix_millis
                .map(datetime_from_unix_millis)
                .transpose()?
                .map(timestamp_from_datetime)
                .transpose()?,
            evaluated_at: timestamp_from_datetime(self.now)?,
        })
    }
}

/// Wake schedule snapshot for a project, consumed by the P3-01 supervisor/wake broker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BudgetWakeSchedule {
    /// Owning project.
    pub project_id: Uuid,
    /// Earliest scheduled wake across open waits, boost transitions and reservation expiry.
    pub next_wake_at: Option<OffsetDateTime>,
    /// Number of open budget waits for the project.
    pub open_wait_count: u64,
    /// Task ids with an open wait whose wake time is due at `now`.
    pub due_wait_task_ids: Vec<Uuid>,
    /// Next UTC midnight after `now` (daily rollover hint).
    pub next_utc_midnight: OffsetDateTime,
    /// Next boost start/expiry transition.
    pub next_boost_transition_at: Option<OffsetDateTime>,
    /// Next active reservation expiry.
    pub next_reservation_expiry_at: Option<OffsetDateTime>,
}

fn wire_reason_code(reason: CoreReasonCode) -> BudgetGateReasonCode {
    match reason {
        CoreReasonCode::ProjectBudgetExceeded => BudgetGateReasonCode::ProjectBudgetExceeded,
        CoreReasonCode::DailyBudgetExceeded => BudgetGateReasonCode::DailyBudgetExceeded,
        CoreReasonCode::TaskBudgetExceeded => BudgetGateReasonCode::TaskBudgetExceeded,
        CoreReasonCode::UnknownCost => BudgetGateReasonCode::UnknownCost,
        CoreReasonCode::UnknownTokens => BudgetGateReasonCode::UnknownTokens,
    }
}

fn wire_metric(metric: CoreMetric) -> BudgetMetric {
    match metric {
        CoreMetric::CostMicros => BudgetMetric::CostMicros,
        CoreMetric::Tokens => BudgetMetric::Tokens,
    }
}

fn scope_label(scope: CoreScope) -> &'static str {
    match scope {
        CoreScope::Project => "project",
        CoreScope::Daily => "daily",
        CoreScope::Task => "task",
    }
}

fn metric_label(metric: CoreMetric) -> &'static str {
    match metric {
        CoreMetric::CostMicros => "cost_micros",
        CoreMetric::Tokens => "tokens",
    }
}

fn decision_label(decision: CoreDecision) -> &'static str {
    match decision {
        CoreDecision::Allow => "allow",
        CoreDecision::Wait => "wait",
        CoreDecision::Block => "block",
    }
}

fn violation_json(violation: &BudgetViolation) -> Value {
    json!({
        "code": violation.reason.as_str(),
        "scope": scope_label(violation.scope),
        "metric": metric_label(violation.metric),
        "spent": violation.spent,
        "limit": violation.limit,
        "over_by": violation.over_by,
    })
}

fn unix_millis_of(value: OffsetDateTime) -> i64 {
    i64::try_from(value.unix_timestamp_nanos() / 1_000_000).unwrap_or(i64::MAX)
}

/// Locks the project row to serialize budget admissions with usage settlement.
///
/// Admissions hold this row lock while reading spend and active reservations, so every
/// settlement path that records spend and consumes a reservation must take the same lock before
/// touching either table. Without it, an admission could observe pre-settlement spend and a
/// post-settlement consumed reservation in one transaction and over-admit capacity. Unlike
/// [`lock_project_active`], archived projects remain settleable so late actual usage is never
/// dropped.
pub(crate) async fn lock_project_budget_serialization_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> Result<(), BudgetError> {
    let row = sqlx::query("SELECT id FROM projects WHERE id = $1 FOR NO KEY UPDATE")
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await?;
    if row.is_none() {
        return Err(BudgetError::NotFound("project"));
    }
    Ok(())
}

async fn lock_project_active(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> Result<(), BudgetError> {
    // Serialize budget admissions/expiry sweeps without blocking foreign-key KEY SHARE locks from
    // concurrent audit/event inserts on the same project row (FOR UPDATE would deadlock when a
    // design claim holds a reservation and then inserts its claim audit row).
    let row = sqlx::query("SELECT status FROM projects WHERE id = $1 FOR NO KEY UPDATE")
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(row) = row else {
        return Err(BudgetError::NotFound("project"));
    };
    let status: String = row.try_get("status")?;
    if status != "active" {
        return Err(BudgetError::Conflict("Project is archived and read-only."));
    }
    Ok(())
}

/// Predicate (over alias `r`) matching reservations that may be released: active rows plus
/// provisionally consumed generic-delivery rows whose link is still ambiguous because another
/// unclaimed same-phase reservation for the same run (or unbound task scope) could own the
/// generic spend row. Confirmed consumed rows stay completed.
const RELEASABLE_RESERVATION_PREDICATE: &str = "(r.status = 'active' OR (r.status = 'consumed' \
    AND r.spend_link_provisional = true \
    AND EXISTS ( \
        SELECT 1 FROM budget_reservations other \
        JOIN spend_ledger s ON s.id = r.spend_entry_id \
        WHERE other.project_id = r.project_id \
          AND (other.run_id = r.run_id \
               OR (r.task_id IS NOT NULL AND other.task_id = r.task_id \
                   AND other.run_id IS NULL \
                   AND other.reservation_key NOT LIKE 'run-estimate:%')) \
          AND other.reservation_key <> r.reservation_key \
          AND other.status IN ('active', 'consumed', 'released') \
          AND other.spend_entry_id IS NULL \
          AND other.phase <> 'design' \
          AND ((s.source = 'reviewer_usage' AND other.phase IN ('reviewer', 'run')) \
               OR (s.source = 'run_usage' AND other.phase IN ('agent', 'run')) \
               OR (s.source NOT IN ('reviewer_usage', 'run_usage') \
                   AND other.phase = r.phase)))))";

async fn release_expired_reservations_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    now: OffsetDateTime,
) -> Result<(), BudgetError> {
    let sql = format!(
        "UPDATE budget_reservations AS r \
         SET status = 'released', released_reason = 'expired', released_at = $2, updated_at = $2 \
         WHERE r.project_id = $1 AND {RELEASABLE_RESERVATION_PREDICATE} \
           AND r.expires_at IS NOT NULL AND r.expires_at <= $2"
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(now)
        .execute(tx.as_mut())
        .await?;
    Ok(())
}

pub(crate) struct GateComputation {
    pub(crate) spend: BudgetSpendSnapshot,
    pub(crate) evaluation: BudgetGateEvaluation,
    pub(crate) boost_summary: BoostWindowSummary,
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn compute_gate_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Option<Uuid>,
    now: OffsetDateTime,
    candidate_reservation: SpendAmount,
    unknown_policy: UnknownCostPolicy,
) -> Result<GateComputation, BudgetError> {
    if let Some(task_id) = task_id {
        let task_project: Option<Uuid> =
            sqlx::query_scalar("SELECT project_id FROM tasks WHERE id = $1")
                .bind(task_id)
                .fetch_optional(tx.as_mut())
                .await?;
        let Some(task_project) = task_project else {
            return Err(BudgetError::NotFound("task"));
        };
        if task_project != project_id {
            return Err(BudgetError::Validation(
                "Budget gate task does not belong to the project.",
            ));
        }
    }
    let limits = fetch_limits_in_conn(tx.as_mut(), project_id).await?;
    let bucket_date = utc_date_of(now);
    let totals = sum_spend_in_conn(tx.as_mut(), project_id, task_id, bucket_date).await?;
    let existing_project_reserved =
        active_reserved_in_conn(tx.as_mut(), project_id, None, now).await?;
    let existing_task_reserved = if task_id.is_some() {
        active_reserved_in_conn(tx.as_mut(), project_id, task_id, now).await?
    } else {
        SpendAmount::ZERO
    };
    let project_reserved = existing_project_reserved.saturating_add(candidate_reservation);
    let task_reserved = existing_task_reserved.saturating_add(candidate_reservation);
    let spend = BudgetSpendSnapshot {
        project_total: totals.project,
        daily: totals.daily,
        task_total: totals.task,
        in_flight_reservation: project_reserved,
        task_in_flight_reservation: Some(task_reserved),
        unknown_cost_entries: totals.unknown_cost_entries,
        unknown_token_entries: totals.unknown_token_entries,
    };
    let limits_core = limits.limits_for_task(task_id);
    let evaluation =
        evaluate_budget_gate(unix_millis_of(now), &limits_core, &spend, unknown_policy);
    let boost_summary = active_boost_summary_in_conn(tx.as_mut(), project_id, now).await?;
    Ok(GateComputation {
        spend,
        evaluation,
        boost_summary,
    })
}

struct WaitTransition {
    wait_started: bool,
    wait_cleared: bool,
    task_blocked: bool,
}

#[allow(clippy::too_many_lines)]
async fn apply_wait_state_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
    now: OffsetDateTime,
    evaluation: &BudgetGateEvaluation,
    actor: &BudgetActor,
) -> Result<WaitTransition, BudgetError> {
    let task: TaskRecord = lock_task_in_tx(tx, task_id)
        .await?
        .ok_or(BudgetError::NotFound("task"))?;
    if task.project_id != project_id {
        return Err(BudgetError::Validation(
            "Budget gate task does not belong to the project.",
        ));
    }
    let open_wait: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM budget_waits WHERE task_id = $1 AND cleared_at IS NULL FOR UPDATE",
    )
    .bind(task_id)
    .fetch_optional(tx.as_mut())
    .await?;

    let mut reason_codes: Vec<&'static str> = Vec::new();
    let mut reason_values: Vec<Value> = Vec::new();
    for violation in &evaluation.violations {
        if !reason_codes.contains(&violation.reason.as_str()) {
            reason_codes.push(violation.reason.as_str());
        }
        reason_values.push(violation_json(violation));
    }
    for reason in &evaluation.unknown_reasons {
        if !reason_codes.contains(&reason.as_str()) {
            reason_codes.push(reason.as_str());
        }
        reason_values.push(json!({ "code": reason.as_str() }));
    }
    let primary_reason = reason_codes
        .first()
        .copied()
        .unwrap_or_else(|| decision_label(evaluation.decision));
    let reasons_json = Value::Array(reason_values);
    let wake_at = evaluation
        .wake_at_unix_millis
        .map(datetime_from_unix_millis)
        .transpose()?;

    let mut transition = WaitTransition {
        wait_started: false,
        wait_cleared: false,
        task_blocked: false,
    };
    if evaluation.is_waiting() {
        if let Some(wait_id) = open_wait {
            sqlx::query(
                "UPDATE budget_waits SET reason_code = $2, reasons = $3, wake_at = $4, \
                     updated_at = $5 WHERE id = $1",
            )
            .bind(wait_id)
            .bind(primary_reason)
            .bind(sqlx::types::Json(reasons_json))
            .bind(wake_at)
            .bind(now)
            .execute(tx.as_mut())
            .await?;
        } else {
            let wait_id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO budget_waits \
                    (id, task_id, project_id, reason_code, reasons, wake_at, started_at, \
                     created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $7, $7)",
            )
            .bind(wait_id)
            .bind(task_id)
            .bind(project_id)
            .bind(primary_reason)
            .bind(sqlx::types::Json(reasons_json))
            .bind(wake_at)
            .bind(now)
            .execute(tx.as_mut())
            .await?;
            let wake_ts = wake_at.map(timestamp_from_datetime).transpose()?;
            let payload = json!({
                "project_id": project_id.to_string(),
                "task_id": task_id.to_string(),
                "reason_codes": reason_codes,
                "wake_at": wake_ts,
            });
            append_budget_event_in_tx(
                tx,
                EVENT_BUDGET_WAIT_STARTED,
                project_id,
                Some(task_id),
                None,
                actor.queue_actor,
                payload,
                now,
            )
            .await?;
            let metadata = json!({
                "task_id": task_id.to_string(),
                "reason_codes": reason_codes,
                "wake_at": wake_ts,
                "decision": decision_label(evaluation.decision),
            });
            record_budget_audit_in_tx(
                tx,
                actor,
                AUDIT_BUDGET_WAIT_STARTED,
                project_id,
                "task",
                task_id,
                metadata,
            )
            .await?;
            transition.wait_started = true;
        }
    } else {
        if let Some(wait_id) = open_wait {
            sqlx::query("UPDATE budget_waits SET cleared_at = $2, updated_at = $2 WHERE id = $1")
                .bind(wait_id)
                .bind(now)
                .execute(tx.as_mut())
                .await?;
            let label = decision_label(evaluation.decision);
            let payload = json!({
                "project_id": project_id.to_string(),
                "task_id": task_id.to_string(),
                "decision": label,
            });
            append_budget_event_in_tx(
                tx,
                EVENT_BUDGET_WAIT_CLEARED,
                project_id,
                Some(task_id),
                None,
                actor.queue_actor,
                payload,
                now,
            )
            .await?;
            let metadata = json!({
                "task_id": task_id.to_string(),
                "decision": label,
            });
            record_budget_audit_in_tx(
                tx,
                actor,
                AUDIT_BUDGET_WAIT_CLEARED,
                project_id,
                "task",
                task_id,
                metadata,
            )
            .await?;
            transition.wait_cleared = true;
        }
        if evaluation.is_blocked() && task.status == TaskStatus::Ready {
            crate::queue::tx::cancel_queued_run_in_tx(
                tx,
                task_id,
                atrium_core::EscalationSkipReason::BudgetInsufficient,
                actor.queue_actor,
                now,
            )
            .await?;
            transition_task_in_tx(
                tx,
                &TaskTransitionInput {
                    task_id,
                    expected_status: Some(TaskStatus::Ready),
                    expected_revision: Some(task.revision),
                    to: TaskStatus::Blocked,
                    reason: Some("budget_exhausted".to_owned()),
                    attempt_budget: None,
                    actor: actor.queue_actor,
                    now,
                },
            )
            .await?;
            transition.task_blocked = true;
        }
    }
    Ok(transition)
}

/// Evaluates the budget gate inside a transaction without acquiring a new reservation.
///
/// Applies wait started/cleared transitions and task-cap blocking in the same transaction.
///
/// # Errors
///
/// Returns validation, not-found, conflict or storage errors.
pub async fn evaluate_gate_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    request: &GateRequest,
) -> Result<GateOutcome, BudgetError> {
    lock_project_active(tx, request.project_id).await?;
    release_expired_reservations_in_tx(tx, request.project_id, request.now).await?;
    sweep_expired_boosts_in_tx(
        tx,
        Some(request.project_id),
        request.now,
        &BudgetActor::system(),
    )
    .await?;
    let computation = compute_gate_in_tx(
        tx,
        request.project_id,
        request.task_id,
        request.now,
        SpendAmount::ZERO,
        request.unknown_policy,
    )
    .await?;
    let actor = request.actor.clone().unwrap_or_else(BudgetActor::system);
    let mut wait_started = false;
    let mut wait_cleared = false;
    let mut task_blocked = false;
    // A linked preview or a single model phase shares the limits, but
    // does not decide admission of the task's next complete run.
    if let Some(task_id) = request.task_id
        && request.reservation_phase == "run"
        && request.reservation_run_id.is_none()
    {
        let transition = apply_wait_state_in_tx(
            tx,
            request.project_id,
            task_id,
            request.now,
            &computation.evaluation,
            &actor,
        )
        .await?;
        wait_started = transition.wait_started;
        wait_cleared = transition.wait_cleared;
        task_blocked = transition.task_blocked;
    }
    Ok(GateOutcome {
        project_id: request.project_id,
        task_id: request.task_id,
        now: request.now,
        evaluation: computation.evaluation,
        spend: computation.spend,
        boost_summary: computation.boost_summary,
        reservation_id: None,
        wait_started,
        wait_cleared,
        task_blocked,
    })
}

/// Evaluates the budget gate and acquires an idempotent persisted reservation when allowed.
///
/// Locks the project row so concurrent admissions cannot double-spend conserved reservations.
///
/// # Errors
///
/// Returns validation, not-found, conflict, idempotency-conflict or storage errors.
#[allow(clippy::too_many_lines)]
pub async fn gate_and_reserve_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    request: &GateRequest,
) -> Result<GateOutcome, BudgetError> {
    lock_project_active(tx, request.project_id).await?;
    release_expired_reservations_in_tx(tx, request.project_id, request.now).await?;
    sweep_expired_boosts_in_tx(
        tx,
        Some(request.project_id),
        request.now,
        &BudgetActor::system(),
    )
    .await?;

    if let Some(command) = request.capture_command_id {
        let valid: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM worker_commands c JOIN capture_turns t ON t.command_id=c.id
             WHERE c.id=$1 AND c.project_id=$2 AND c.kind='capture.chat')",
        ).bind(command).bind(request.project_id).fetch_one(tx.as_mut()).await?;
        if !valid
            || request.task_id.is_some()
            || request.reservation_design_generation_job_id.is_some()
            || request.reservation_run_id.is_some()
            || request.reservation_phase != "capture"
            || request.reservation_key.as_deref() != Some(format!("capture:{command}").as_str())
        {
            return Err(BudgetError::Validation("Invalid capture reservation."));
        }
    } else if request.reservation_phase == "capture" {
        return Err(BudgetError::Validation("Missing capture command."));
    }
    let mut reused_reservation_id: Option<Uuid> = None;
    let mut candidate = request.reservation;
    if let Some(key) = request.reservation_key.as_deref() {
        let key = key.trim();
        if key.is_empty() || key.chars().count() > 300 {
            return Err(BudgetError::Validation(
                "Reservation key must be 1..=300 non-blank characters.",
            ));
        }
        let existing = sqlx::query(
            "SELECT id, status, task_id, run_id, design_generation_job_id, phase, cost_micros, \
                    tokens, cost_known, tokens_known FROM budget_reservations \
             WHERE project_id = $1 AND reservation_key = $2 FOR UPDATE",
        )
        .bind(request.project_id)
        .bind(key)
        .fetch_optional(tx.as_mut())
        .await?;
        if let Some(row) = existing {
            let id: Uuid = row.try_get("id")?;
            let status: String = row.try_get("status")?;
            let existing_task: Option<Uuid> = row.try_get("task_id")?;
            let existing_run: Option<Uuid> = row.try_get("run_id")?;
            let existing_design_job: Option<Uuid> = row.try_get("design_generation_job_id")?;
            let existing_phase: String = row.try_get("phase")?;
            let existing_cost: i64 = row.try_get("cost_micros")?;
            let existing_tokens: i64 = row.try_get("tokens")?;
            let existing_cost_known: bool = row.try_get("cost_known")?;
            let existing_tokens_known: bool = row.try_get("tokens_known")?;
            if status != "active" {
                return Err(BudgetError::Conflict(
                    "Reservation key was already used for a released reservation.",
                ));
            }
            if existing_task != request.task_id {
                return Err(BudgetError::Conflict(
                    "Reservation key belongs to a different task.",
                ));
            }
            if existing_run != request.reservation_run_id {
                return Err(BudgetError::Conflict(
                    "Reservation key belongs to a different run.",
                ));
            }
            if existing_design_job != request.reservation_design_generation_job_id {
                return Err(BudgetError::Conflict(
                    "Reservation key belongs to a different design generation job.",
                ));
            }
            let expected_cost = i64::try_from(candidate.cost_micros)
                .map_err(|_| BudgetError::Validation("Reservation cost is out of range."))?;
            let expected_tokens = i64::try_from(candidate.total_tokens())
                .map_err(|_| BudgetError::Validation("Reservation tokens are out of range."))?;
            if existing_phase != request.reservation_phase
                || existing_cost != expected_cost
                || existing_tokens != expected_tokens
                || existing_cost_known != request.reservation_cost_known
                || existing_tokens_known != request.reservation_tokens_known
            {
                return Err(BudgetError::IdempotencyConflict(
                    "Reservation key was reused with a conflicting payload.",
                ));
            }
            reused_reservation_id = Some(id);
            candidate = SpendAmount::ZERO;
        }
    }
    let needs_new_reservation = reused_reservation_id.is_none()
        && (request.reservation_key.is_some() || !candidate.is_zero());
    if needs_new_reservation && request.task_id.is_none() && request.reservation_key.is_none() {
        return Err(BudgetError::Validation(
            "Task-independent budget reservations require an idempotency key.",
        ));
    }
    if needs_new_reservation
        && request.task_id.is_none()
        && request.reservation_design_generation_job_id.is_none()
        && request.capture_command_id.is_none()
    {
        return Err(BudgetError::Validation(
            "Task-independent budget reservations require a design or capture job.",
        ));
    }
    if request.reservation_ttl.is_negative() {
        return Err(BudgetError::Validation(
            "Reservation TTL must not be negative.",
        ));
    }
    if !matches!(
        request.reservation_phase,
        "run" | "agent" | "reviewer" | "design" | "capture"
    ) {
        return Err(BudgetError::Validation("Unknown reservation phase."));
    }

    let mut computation = compute_gate_in_tx(
        tx,
        request.project_id,
        request.task_id,
        request.now,
        candidate,
        request.unknown_policy,
    )
    .await?;
    // A direct enqueue can arrive before the first supervisor tick. Avoid a
    // circular wait when an unstarted dependent holds the project/day budget.
    if computation.evaluation.decision == CoreDecision::Wait
        && request.reservation_phase == "run"
        && request.reservation_run_id.is_none()
        && let Some(task) = request.task_id
        && request
            .reservation_key
            .as_deref()
            .is_some_and(|k| k.starts_with("run-estimate:"))
        && crate::queue::dependencies::defer_waiting_estimates(
            tx,
            Some((request.project_id, task)),
            request.now,
        )
        .await?
    {
        computation = compute_gate_in_tx(
            tx,
            request.project_id,
            request.task_id,
            request.now,
            candidate,
            request.unknown_policy,
        )
        .await?;
    }
    let actor = request.actor.clone().unwrap_or_else(BudgetActor::system);

    let mut reservation_id = reused_reservation_id;
    if computation.evaluation.is_allowed() && needs_new_reservation {
        let key = match (request.reservation_key.as_deref(), request.task_id) {
            (Some(value), _) => value.trim().to_owned(),
            (None, Some(task_id)) => format!("gate:{task_id}:{}", Uuid::now_v7()),
            (None, None) => format!("gate:project:{}:{}", request.project_id, Uuid::now_v7()),
        };
        let cost_micros = i64::try_from(candidate.cost_micros)
            .map_err(|_| BudgetError::Validation("Reservation cost is out of range."))?;
        let tokens = i64::try_from(candidate.total_tokens())
            .map_err(|_| BudgetError::Validation("Reservation tokens are out of range."))?;
        let expires_at: Option<OffsetDateTime> = if request.reservation_ttl.is_zero() {
            None
        } else {
            Some(request.now.checked_add(request.reservation_ttl).ok_or(
                BudgetError::Validation("Reservation expiry is out of range."),
            )?)
        };
        let id = Uuid::now_v7();
        let insert = sqlx::query(
            "INSERT INTO budget_reservations \
                (id, project_id, task_id, design_generation_job_id, run_id, reservation_key, \
                 phase, cost_micros, tokens, cost_known, tokens_known, status, expires_at, \
                 created_at, updated_at, capture_command_id) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, 'active', $12, $13, $13, $14)",
        )
        .bind(id)
        .bind(request.project_id)
        .bind(request.task_id)
        .bind(request.reservation_design_generation_job_id)
        .bind(request.reservation_run_id)
        .bind(&key)
        .bind(request.reservation_phase)
        .bind(cost_micros)
        .bind(tokens)
        .bind(request.reservation_cost_known)
        .bind(request.reservation_tokens_known)
        .bind(expires_at)
        .bind(request.now)
        .bind(request.capture_command_id)
        .execute(tx.as_mut())
        .await;
        match insert {
            Ok(_) => reservation_id = Some(id),
            Err(error) if crate::budgets::error::is_unique_violation(&error) => {
                return Err(BudgetError::IdempotencyConflict(
                    "Reservation key was already used.",
                ));
            }
            Err(error) => return Err(BudgetError::Database(error)),
        }
    }

    let mut wait_started = false;
    let mut wait_cleared = false;
    let mut task_blocked = false;
    if let Some(task_id) = request.task_id
        && request.reservation_phase == "run"
        && request.reservation_run_id.is_none()
    {
        let transition = apply_wait_state_in_tx(
            tx,
            request.project_id,
            task_id,
            request.now,
            &computation.evaluation,
            &actor,
        )
        .await?;
        wait_started = transition.wait_started;
        wait_cleared = transition.wait_cleared;
        task_blocked = transition.task_blocked;
    }
    Ok(GateOutcome {
        project_id: request.project_id,
        task_id: request.task_id,
        now: request.now,
        evaluation: computation.evaluation,
        spend: computation.spend,
        boost_summary: computation.boost_summary,
        reservation_id,
        wait_started,
        wait_cleared,
        task_blocked,
    })
}

/// Releases an active persisted reservation by key (idempotent).
///
/// # Errors
///
/// Returns validation or database errors.
pub async fn release_reservation_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    reservation_key: &str,
    reason: &str,
    now: OffsetDateTime,
) -> Result<bool, BudgetError> {
    let key = reservation_key.trim();
    if key.is_empty() || key.chars().count() > 300 {
        return Err(BudgetError::Validation(
            "Reservation key must be 1..=300 non-blank characters.",
        ));
    }
    if !matches!(reason, "released" | "cancelled" | "completed" | "expired") {
        return Err(BudgetError::Validation(
            "Unknown reservation release reason.",
        ));
    }
    let sql = format!(
        "UPDATE budget_reservations AS r \
         SET status = 'released', released_reason = $2, released_at = $3, updated_at = $3 \
         WHERE r.reservation_key = $1 AND {RELEASABLE_RESERVATION_PREDICATE}"
    );
    let result = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(key)
        .bind(reason)
        .bind(now)
        .execute(tx.as_mut())
        .await?;
    Ok(result.rows_affected() > 0)
}

/// Releases all active reservations for a task with a valid release reason (idempotent).
///
/// Returns the number of rows transitioned from `active` to `released`.
///
/// # Errors
///
/// Returns validation or database errors.
pub async fn release_reservations_for_task_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task_id: Uuid,
    reason: &str,
    now: OffsetDateTime,
) -> Result<u64, BudgetError> {
    if !matches!(reason, "released" | "cancelled" | "completed" | "expired") {
        return Err(BudgetError::Validation(
            "Unknown reservation release reason.",
        ));
    }
    let sql = format!(
        "UPDATE budget_reservations AS r \
         SET status = 'released', released_reason = $2, released_at = $3, updated_at = $3 \
         WHERE r.task_id = $1 AND {RELEASABLE_RESERVATION_PREDICATE}"
    );
    let result = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(task_id)
        .bind(reason)
        .bind(now)
        .execute(tx.as_mut())
        .await?;
    Ok(result.rows_affected())
}

/// Releases all active reservations for a run with a valid release reason (idempotent).
///
/// # Errors
///
/// Returns validation or database errors.
pub async fn release_reservations_for_run_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    run_id: Uuid,
    reason: &str,
    now: OffsetDateTime,
) -> Result<u64, BudgetError> {
    if !matches!(reason, "released" | "cancelled" | "completed" | "expired") {
        return Err(BudgetError::Validation(
            "Unknown reservation release reason.",
        ));
    }
    let sql = format!(
        "UPDATE budget_reservations AS r \
         SET status = 'released', released_reason = $2, released_at = $3, updated_at = $3 \
         WHERE r.run_id = $1 AND {RELEASABLE_RESERVATION_PREDICATE}"
    );
    let result = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(run_id)
        .bind(reason)
        .bind(now)
        .execute(tx.as_mut())
        .await?;
    Ok(result.rows_affected())
}

/// Releases only the reservations owned by a run or its unclaimed `run_task` command.
/// Claim binds the admission estimate to the run. Until then, only the unbound run
/// estimate belongs to this command. A linked design job, a separate model call or
/// a later attempt can share the task id and must keep its own reservation.
/// Whole-task cancellation uses [`release_reservations_for_task_in_tx`] instead.
///
/// # Errors
///
/// Returns validation or database errors.
pub async fn release_reservations_for_scope_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task_id: Option<Uuid>,
    run_id: Option<Uuid>,
    reason: &str,
    now: OffsetDateTime,
) -> Result<u64, BudgetError> {
    if !matches!(reason, "released" | "cancelled" | "completed" | "expired") {
        return Err(BudgetError::Validation(
            "Unknown reservation release reason.",
        ));
    }
    let sql = format!(
        "UPDATE budget_reservations AS r \
         SET status = 'released', released_reason = $1, released_at = $2, updated_at = $2 \
         WHERE {RELEASABLE_RESERVATION_PREDICATE} \
           AND r.design_generation_job_id IS NULL \
           AND (r.run_id = $3 \
                OR ($3::uuid IS NULL AND r.run_id IS NULL AND r.task_id = $4 \
                    AND r.phase = 'run' AND r.reservation_key LIKE 'run-estimate:%'))"
    );
    let result = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(reason)
        .bind(now)
        .bind(run_id)
        .bind(task_id)
        .execute(tx.as_mut())
        .await?;
    Ok(result.rows_affected())
}

/// Releases expired reservations for one project without requiring a gate evaluation.
///
/// # Errors
///
/// Returns database errors.
pub async fn release_expired_reservations(
    pool: &PgPool,
    project_id: Uuid,
    now: OffsetDateTime,
) -> Result<u64, BudgetError> {
    let mut tx = pool.begin().await?;
    let sql = format!(
        "UPDATE budget_reservations AS r \
         SET status = 'released', released_reason = 'expired', released_at = $2, updated_at = $2 \
         WHERE r.project_id = $1 AND {RELEASABLE_RESERVATION_PREDICATE} \
           AND r.expires_at IS NOT NULL AND r.expires_at <= $2"
    );
    let result = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(now)
        .execute(tx.as_mut())
        .await?;
    tx.commit().await?;
    Ok(result.rows_affected())
}

/// Re-evaluates open waits for a project after a budget/spend/boost change, clearing those that
/// now allow/block and updating wake times for those still waiting.
///
/// # Errors
///
/// Returns conflict, not-found or storage errors.
pub async fn reconcile_waits_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    now: OffsetDateTime,
    actor: &BudgetActor,
) -> Result<usize, BudgetError> {
    lock_project_active(tx, project_id).await?;
    release_expired_reservations_in_tx(tx, project_id, now).await?;
    sweep_expired_boosts_in_tx(tx, Some(project_id), now, &BudgetActor::system()).await?;
    let wait_rows = sqlx::query(
        "SELECT id, task_id FROM budget_waits \
         WHERE project_id = $1 AND cleared_at IS NULL ORDER BY id FOR UPDATE",
    )
    .bind(project_id)
    .fetch_all(tx.as_mut())
    .await?;
    let mut cleared = 0usize;
    for row in &wait_rows {
        let task_id: Uuid = row.try_get("task_id")?;
        // Re-evaluate the wait with the same whole-run estimate used by admission. A partial
        // budget increase that still cannot cover the pending run must keep the wait (and its
        // Hub reason) open instead of clearing it based only on already-recorded spend. If the
        // task holds a pending whole-run estimate, `compute_gate_in_tx` already counts it.
        // A separate model phase or previous run still consumes its own capacity.
        let has_active_reservation: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM budget_reservations \
             WHERE project_id = $1 AND task_id = $2 AND status = 'active' \
               AND phase='run' AND run_id IS NULL AND design_generation_job_id IS NULL \
               AND reservation_key LIKE 'run-estimate:' || task_id::text || ':rev:%' \
               AND (expires_at IS NULL OR expires_at > $3) \
             ORDER BY created_at DESC, id DESC LIMIT 1",
        )
        .bind(project_id)
        .bind(task_id)
        .bind(now)
        .fetch_optional(tx.as_mut())
        .await?;
        let candidate = if has_active_reservation.is_some() {
            SpendAmount::ZERO
        } else {
            crate::budgets::ai::estimate_run_in_tx(tx, project_id, task_id)
                .await?
                .reservation_amount()
        };
        let computation = compute_gate_in_tx(
            tx,
            project_id,
            Some(task_id),
            now,
            candidate,
            UnknownCostPolicy::default(),
        )
        .await?;
        let transition =
            apply_wait_state_in_tx(tx, project_id, task_id, now, &computation.evaluation, actor)
                .await?;
        if transition.wait_cleared {
            cleared += 1;
        }
    }
    Ok(cleared)
}

/// Computes the deterministic wake schedule for one project at `now`.
///
/// Sweeps expired boosts/reservations in the caller's transaction.
///
/// # Errors
///
/// Returns not-found or storage errors.
#[allow(clippy::too_many_lines)]
pub async fn wake_schedule_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    now: OffsetDateTime,
) -> Result<BudgetWakeSchedule, BudgetError> {
    let exists: Option<i32> = sqlx::query_scalar("SELECT 1 FROM projects WHERE id = $1")
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await?;
    if exists.is_none() {
        return Err(BudgetError::NotFound("project"));
    }
    release_expired_reservations_in_tx(tx, project_id, now).await?;
    sweep_expired_boosts_in_tx(tx, Some(project_id), now, &BudgetActor::system()).await?;
    let wait_rows = sqlx::query(
        "SELECT task_id, wake_at FROM budget_waits \
         WHERE project_id = $1 AND cleared_at IS NULL ORDER BY task_id",
    )
    .bind(project_id)
    .fetch_all(tx.as_mut())
    .await?;
    let mut due_task_ids = Vec::new();
    let mut next_wait_wake: Option<OffsetDateTime> = None;
    for row in &wait_rows {
        let task_id: Uuid = row.try_get("task_id")?;
        let wake_at: Option<OffsetDateTime> = row.try_get("wake_at")?;
        if let Some(wake_at) = wake_at {
            if wake_at <= now {
                due_task_ids.push(task_id);
            }
            next_wait_wake = Some(match next_wait_wake {
                Some(current) => current.min(wake_at),
                None => wake_at,
            });
        }
    }
    let next_boost_transition = next_boost_transition_in_conn(tx.as_mut(), project_id, now).await?;
    let next_reservation_expiry: Option<OffsetDateTime> = sqlx::query_scalar(
        "SELECT MIN(expires_at) FROM budget_reservations \
         WHERE project_id = $1 AND status = 'active' AND expires_at IS NOT NULL",
    )
    .bind(project_id)
    .fetch_one(tx.as_mut())
    .await?;
    let next_utc_midnight =
        datetime_from_unix_millis(next_utc_day_rollover_millis(unix_millis_of(now)))?;
    let mut next_wake_at: Option<OffsetDateTime> = None;
    for candidate in [
        next_wait_wake,
        next_boost_transition,
        next_reservation_expiry,
    ]
    .into_iter()
    .flatten()
    {
        next_wake_at = Some(match next_wake_at {
            Some(current) => current.min(candidate),
            None => candidate,
        });
    }
    Ok(BudgetWakeSchedule {
        project_id,
        next_wake_at,
        open_wait_count: u64::try_from(wait_rows.len()).unwrap_or(u64::MAX),
        due_wait_task_ids: due_task_ids,
        next_utc_midnight,
        next_boost_transition_at: next_boost_transition,
        next_reservation_expiry_at: next_reservation_expiry,
    })
}

/// PostgreSQL-backed budget gate service.
#[derive(Debug, Clone)]
pub struct BudgetGateService {
    pool: PgPool,
}

impl BudgetGateService {
    /// Creates a service over the shared pool.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Returns the underlying pool.
    #[must_use]
    pub const fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Evaluates the gate in its own transaction (commits wait/boost sweep effects).
    ///
    /// # Errors
    ///
    /// Returns validation, not-found, conflict or storage errors.
    pub async fn evaluate_gate(&self, request: &GateRequest) -> Result<GateOutcome, BudgetError> {
        let mut tx = self.pool.begin().await?;
        let outcome = evaluate_gate_in_tx(&mut tx, request).await?;
        tx.commit().await?;
        Ok(outcome)
    }

    /// Evaluates the gate and acquires an idempotent reservation in its own transaction.
    ///
    /// # Errors
    ///
    /// Returns validation, not-found, conflict, idempotency-conflict or storage errors.
    pub async fn gate_and_reserve(
        &self,
        request: &GateRequest,
    ) -> Result<GateOutcome, BudgetError> {
        let mut tx = self.pool.begin().await?;
        let outcome = gate_and_reserve_in_tx(&mut tx, request).await?;
        tx.commit().await?;
        Ok(outcome)
    }

    /// Releases an active reservation by key in its own transaction.
    ///
    /// # Errors
    ///
    /// Returns validation or storage errors.
    pub async fn release_reservation(
        &self,
        reservation_key: &str,
        reason: &str,
        now: OffsetDateTime,
    ) -> Result<bool, BudgetError> {
        let mut tx = self.pool.begin().await?;
        let released = release_reservation_in_tx(&mut tx, reservation_key, reason, now).await?;
        tx.commit().await?;
        Ok(released)
    }

    /// Reconciles open waits for a project in its own transaction.
    ///
    /// # Errors
    ///
    /// Returns conflict, not-found or storage errors.
    pub async fn reconcile_waits(
        &self,
        project_id: Uuid,
        now: OffsetDateTime,
        actor: &BudgetActor,
    ) -> Result<usize, BudgetError> {
        let mut tx = self.pool.begin().await?;
        let cleared = reconcile_waits_in_tx(&mut tx, project_id, now, actor).await?;
        tx.commit().await?;
        Ok(cleared)
    }

    /// Returns the wake schedule for one project.
    ///
    /// # Errors
    ///
    /// Returns not-found or storage errors.
    pub async fn wake_schedule(
        &self,
        project_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<BudgetWakeSchedule, BudgetError> {
        let mut tx = self.pool.begin().await?;
        let schedule = wake_schedule_in_tx(&mut tx, project_id, now).await?;
        tx.commit().await?;
        Ok(schedule)
    }
}

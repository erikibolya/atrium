//! Read-only budget status projection for Hub display: remaining project/daily/task budget,
//! active reservations, unknown-cost entries and open wait reasons (AT-S02).

use atrium_contracts::budgets::{
    BudgetGateDecision as WireDecision, BudgetGateReasonCode, BudgetGateReasonView, BudgetMetric,
    SpendBucketDate,
};
use atrium_contracts::ids::{ProjectId, TaskId};
use atrium_core::budget::{
    BudgetGateDecision as CoreDecision, BudgetMetric as CoreMetric,
    BudgetReasonCode as CoreReasonCode,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgPool, Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::budgets::error::{BudgetError, datetime_from_unix_millis, timestamp_from_datetime};
use crate::budgets::gate::GateRequest;
use crate::budgets::gate::compute_gate_in_tx;

/// One open budget wait shown in the Hub.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BudgetWaitStatusView {
    /// Waiting task.
    pub task_id: TaskId,
    /// Task title (redacted/stored title).
    pub task_title: String,
    /// Primary reason code (`daily_budget_exceeded`, ...).
    pub reason_code: String,
    /// Structured reasons persisted by the gate.
    pub reasons: Vec<Value>,
    /// Automatic wake time when one exists.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wake_at: Option<String>,
    /// When the wait started.
    pub started_at: String,
}

/// Read-only budget status projection returned by `GET /api/v1/projects/{project_id}/budgets/status`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BudgetStatusView {
    /// Owning project.
    pub project_id: ProjectId,
    /// Optional task scope used for the task limit view.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Gate decision at evaluation time (`allow`, `wait`, `block`).
    pub decision: WireDecision,
    /// Typed reasons (over-limit / unknown usage).
    pub reasons: Vec<BudgetGateReasonView>,
    /// Project lifetime recorded spend.
    pub project_spent_micros: u64,
    /// Project lifetime recorded tokens.
    pub project_spent_tokens: u64,
    /// Project lifetime limit when configured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_limit_micros: Option<u64>,
    /// Project lifetime token limit when configured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_limit_tokens: Option<u64>,
    /// Remaining project cost budget.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_remaining_micros: Option<u64>,
    /// Remaining project token budget.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_remaining_tokens: Option<u64>,
    /// UTC daily recorded spend.
    pub daily_spent_micros: u64,
    /// UTC daily recorded tokens.
    pub daily_spent_tokens: u64,
    /// Daily cost limit when configured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daily_limit_micros: Option<u64>,
    /// Daily token limit when configured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daily_limit_tokens: Option<u64>,
    /// Remaining daily cost budget.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daily_remaining_micros: Option<u64>,
    /// Remaining daily token budget.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daily_remaining_tokens: Option<u64>,
    /// Task recorded spend (zero when no task scope).
    pub task_spent_micros: u64,
    /// Task recorded tokens.
    pub task_spent_tokens: u64,
    /// Task cost limit when configured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_limit_micros: Option<u64>,
    /// Task token limit when configured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_limit_tokens: Option<u64>,
    /// Remaining task cost budget.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_remaining_micros: Option<u64>,
    /// Remaining task token budget.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_remaining_tokens: Option<u64>,
    /// Active in-flight reservation cost.
    pub reserved_micros: u64,
    /// Active in-flight reservation tokens.
    pub reserved_tokens: u64,
    /// Unknown-cost ledger entries.
    pub unknown_cost_entries: u64,
    /// Unknown-token ledger entries.
    pub unknown_token_entries: u64,
    /// Open budget waits (including their waiting reason codes).
    pub waits: Vec<BudgetWaitStatusView>,
    /// UTC day bucket of the evaluation.
    pub bucket_date: SpendBucketDate,
    /// Next UTC midnight rollover.
    pub next_utc_day_rollover: String,
    /// Evaluation timestamp.
    pub evaluated_at: String,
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

/// Builds the read-only budget status projection inside one transaction/snapshot.
///
/// # Errors
///
/// Returns validation, not-found or storage errors.
#[allow(clippy::too_many_lines)]
pub async fn budget_status_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Option<Uuid>,
    now: OffsetDateTime,
) -> Result<BudgetStatusView, BudgetError> {
    let exists: Option<Uuid> = sqlx::query_scalar("SELECT id FROM projects WHERE id = $1")
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await?;
    if exists.is_none() {
        return Err(BudgetError::NotFound("project"));
    }
    let request = match task_id {
        Some(task_id) => GateRequest::new(project_id, now).with_task(task_id),
        None => GateRequest::new(project_id, now),
    };
    let computation = compute_gate_in_tx(
        tx,
        project_id,
        task_id,
        now,
        atrium_core::budget::SpendAmount::ZERO,
        request.unknown_policy,
    )
    .await?;
    let limits = crate::budgets::limits::fetch_limits_in_conn(tx.as_mut(), project_id).await?;
    let limits_core = limits.limits_for_task(task_id);
    let evaluation = &computation.evaluation;
    let mut reasons: Vec<BudgetGateReasonView> = evaluation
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
    for reason in &evaluation.unknown_reasons {
        reasons.push(BudgetGateReasonView {
            code: wire_reason_code(*reason),
            metric: None,
            spent: None,
            limit: None,
            over_by: None,
        });
    }
    let wait_rows = sqlx::query(
        "SELECT w.task_id, t.title, w.reason_code, w.reasons, w.wake_at, w.started_at \
         FROM budget_waits w JOIN tasks t ON t.id = w.task_id \
         WHERE w.project_id = $1 AND w.cleared_at IS NULL \
           AND ($2::uuid IS NULL OR w.task_id = $2) \
         ORDER BY w.started_at ASC, w.id ASC",
    )
    .bind(project_id)
    .bind(task_id)
    .fetch_all(tx.as_mut())
    .await?;
    let mut waits = Vec::with_capacity(wait_rows.len());
    for row in &wait_rows {
        let task_uuid: Uuid = row.try_get("task_id")?;
        let title: String = row.try_get("title")?;
        let reason_code: String = row.try_get("reason_code")?;
        let reasons_json: sqlx::types::Json<Value> = row.try_get("reasons")?;
        let reasons_vec = match reasons_json.0 {
            Value::Array(items) => items,
            _ => Vec::new(),
        };
        let wake_at: Option<OffsetDateTime> = row.try_get("wake_at")?;
        let started_at: OffsetDateTime = row.try_get("started_at")?;
        waits.push(BudgetWaitStatusView {
            task_id: TaskId::from_uuid(task_uuid),
            task_title: title,
            reason_code,
            reasons: reasons_vec,
            wake_at: wake_at
                .map(timestamp_from_datetime)
                .transpose()?
                .map(|ts| ts.to_string()),
            started_at: timestamp_from_datetime(started_at)?.to_string(),
        });
    }
    let bucket_date = SpendBucketDate::parse(&evaluation.day_bucket.to_string())
        .map_err(|_| BudgetError::CorruptRow)?;
    let next_rollover = timestamp_from_datetime(datetime_from_unix_millis(
        evaluation.next_utc_day_rollover_unix_millis,
    )?)?;
    Ok(BudgetStatusView {
        project_id: ProjectId::from_uuid(project_id),
        task_id: task_id.map(TaskId::from_uuid),
        decision: match evaluation.decision {
            CoreDecision::Allow => WireDecision::Allow,
            CoreDecision::Wait => WireDecision::Wait,
            CoreDecision::Block => WireDecision::Block,
        },
        reasons,
        project_spent_micros: computation.spend.project_total.cost_micros,
        project_spent_tokens: computation.spend.project_total.total_tokens(),
        project_limit_micros: limits_core.project.limit_micros,
        project_limit_tokens: limits_core.project.limit_tokens,
        project_remaining_micros: evaluation.remaining.project_micros,
        project_remaining_tokens: evaluation.remaining.project_tokens,
        daily_spent_micros: computation.spend.daily.cost_micros,
        daily_spent_tokens: computation.spend.daily.total_tokens(),
        daily_limit_micros: limits_core.daily.limit_micros,
        daily_limit_tokens: limits_core.daily.limit_tokens,
        daily_remaining_micros: evaluation.remaining.daily_micros,
        daily_remaining_tokens: evaluation.remaining.daily_tokens,
        task_spent_micros: computation.spend.task_total.cost_micros,
        task_spent_tokens: computation.spend.task_total.total_tokens(),
        task_limit_micros: limits_core.task.limit_micros,
        task_limit_tokens: limits_core.task.limit_tokens,
        task_remaining_micros: evaluation.remaining.task_micros,
        task_remaining_tokens: evaluation.remaining.task_tokens,
        reserved_micros: computation.spend.in_flight_reservation.cost_micros,
        reserved_tokens: computation.spend.in_flight_reservation.total_tokens(),
        unknown_cost_entries: evaluation.unknown_cost_entries,
        unknown_token_entries: evaluation.unknown_token_entries,
        waits,
        bucket_date,
        next_utc_day_rollover: next_rollover.to_string(),
        evaluated_at: timestamp_from_datetime(now)?.to_string(),
    })
}

/// PostgreSQL-backed read-only budget status service.
#[derive(Debug, Clone)]
pub struct BudgetStatusService {
    pool: PgPool,
}

impl BudgetStatusService {
    /// Creates a service over the shared pool.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Returns the remaining budget and open wait reasons for a project/task.
    ///
    /// # Errors
    ///
    /// Returns validation, not-found or storage errors.
    pub async fn status(
        &self,
        project_id: Uuid,
        task_id: Option<Uuid>,
        now: OffsetDateTime,
    ) -> Result<BudgetStatusView, BudgetError> {
        let mut tx = self.pool.begin().await?;
        let view = budget_status_in_tx(&mut tx, project_id, task_id, now).await?;
        tx.commit().await?;
        Ok(view)
    }
}

//! AI model-call budget estimation and atomic reservation lifecycle (AT-S02).
//!
//! Estimates are computed deterministically from project `settings.ai_budget` (or `budget`):
//! optional per-million-token pricing and agent/reviewer token estimates. A missing price stays
//! `None` (unknown) and reserves zero cost with `cost_known = false`; an explicit zero price is
//! `Some(0)` / `cost_known = true`. The whole-run estimate includes the reviewer phase unless the
//! task is an audit (which never launches a reviewer model).
//!
//! Reservations are acquired through [`gate_and_reserve_in_tx`] which locks the project row and
//! therefore serializes concurrent requests for the last remaining capacity. Settlement records
//! actual provider usage idempotently (including missing values as honest unknown rows), and
//! cancellation/timeout release active reservations without losing late actual consumption.

use atrium_core::budget::{
    AiBudgetConfig, BudgetGateDecision, ModelCallEstimate, ModelCallPhase, ReportedUsage,
    RunBudgetEstimate, TokenEstimate, estimate_run_budget, parse_ai_budget_config,
};
use serde_json::json;
use sqlx::{Postgres, Row, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::budgets::error::BudgetError;
use crate::budgets::gate::{
    GateOutcome, GateRequest, gate_and_reserve_in_tx, lock_project_budget_serialization_in_tx,
    release_reservation_in_tx,
};
use crate::budgets::ledger::{
    RunPhaseUsage, SpendRecordOutcome, record_model_call_usage_in_tx,
    resolve_model_call_spend_key_in_tx,
};
use crate::budgets::settings::{load_project_settings_in_conn, task_kind_in_conn};

/// Default lifetime for a model-call reservation (30 minutes).
pub const DEFAULT_CALL_RESERVATION_TTL: Duration = Duration::seconds(1_800);

/// Phase label accepted by the reservation table.
fn phase_check(phase: ModelCallPhase) -> &'static str {
    phase.as_str()
}

/// Loads project AI budget configuration inside the caller's transaction/connection.
///
/// # Errors
///
/// Returns not-found or database errors.
pub async fn load_ai_budget_config_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> Result<AiBudgetConfig, BudgetError> {
    let settings = load_project_settings_in_conn(tx.as_mut(), project_id).await?;
    Ok(parse_ai_budget_config(&settings))
}

/// Computes the deterministic whole-run estimate (agent plus reviewer when applicable) for a task.
///
/// # Errors
///
/// Returns not-found or database errors.
pub async fn estimate_run_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
) -> Result<RunBudgetEstimate, BudgetError> {
    let task_project: Option<Uuid> =
        sqlx::query_scalar("SELECT project_id FROM tasks WHERE id = $1")
            .bind(task_id)
            .fetch_optional(tx.as_mut())
            .await?;
    if task_project != Some(project_id) {
        return Err(BudgetError::NotFound("task"));
    }
    let task_kind = task_kind_in_conn(tx.as_mut(), task_id).await?;
    let config = load_ai_budget_config_in_tx(tx, project_id).await?;
    let reviewer_tokens = (task_kind != "audit").then_some(config.reviewer_tokens);
    Ok(estimate_run_budget(
        config.agent_tokens,
        reviewer_tokens,
        config.price,
    ))
}

/// Computes one phase estimate for a task using the project's AI budget configuration.
///
/// # Errors
///
/// Returns not-found or database errors.
pub async fn estimate_call_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
    phase: ModelCallPhase,
) -> Result<ModelCallEstimate, BudgetError> {
    let config = load_ai_budget_config_in_tx(tx, project_id).await?;
    let task_project: Option<Uuid> =
        sqlx::query_scalar("SELECT project_id FROM tasks WHERE id = $1")
            .bind(task_id)
            .fetch_optional(tx.as_mut())
            .await?;
    if task_project != Some(project_id) {
        return Err(BudgetError::NotFound("task"));
    }
    let tokens: TokenEstimate = match phase {
        ModelCallPhase::Agent => config.agent_tokens,
        ModelCallPhase::Reviewer => config.reviewer_tokens,
    };
    Ok(atrium_core::budget::estimate_model_call(
        phase,
        tokens,
        config.price,
    ))
}

async fn next_run_reservation_key_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
    revision: u64,
    now: OffsetDateTime,
    estimate: &RunBudgetEstimate,
) -> Result<String, BudgetError> {
    let base = format!("run-estimate:{task_id}:rev:{revision}");
    let revision_pattern = format!("{base}:n%");
    let task_pattern = format!("run-estimate:{task_id}:rev:%");
    let active = sqlx::query(
        "SELECT reservation_key,cost_micros,tokens,cost_known,tokens_known FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND phase = 'run' AND status = 'active' \
           AND run_id IS NULL AND design_generation_job_id IS NULL AND reservation_key LIKE $3 \
           AND (expires_at IS NULL OR expires_at > $4) \
         ORDER BY created_at DESC, id DESC LIMIT 1 FOR UPDATE",
    )
    .bind(project_id)
    .bind(task_id)
    .bind(&task_pattern)
    .bind(now)
    .fetch_optional(tx.as_mut())
    .await?;
    if let Some(row) = active {
        let key: String = row.try_get("reservation_key")?;
        let amount = estimate.reservation_amount();
        if i64::try_from(amount.cost_micros).ok() == Some(row.try_get("cost_micros")?)
            && i64::try_from(amount.total_tokens()).ok() == Some(row.try_get("tokens")?)
            && estimate.cost_known == row.try_get::<bool, _>("cost_known")?
            && estimate.tokens_known == row.try_get::<bool, _>("tokens_known")?
        {
            return Ok(key);
        }
        // The project changed its prices or token estimates while the command
        // was queued. Keep the old receipt immutable and use a new key. The
        // replacement must pass today's gate, including both model phases.
        release_reservation_in_tx(tx, &key, "released", now).await?;
    }
    let existing = sqlx::query_scalar::<_, i64>(
        "SELECT count(*)::bigint FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND (reservation_key=$3 OR reservation_key LIKE $4)",
    )
    .bind(project_id)
    .bind(task_id)
    .bind(&base)
    .bind(&revision_pattern)
    .fetch_one(tx.as_mut())
    .await?;
    if existing == 0 {
        Ok(base)
    } else {
        Ok(format!("{base}:n{existing}"))
    }
}

/// Record the original deadline before a reprice or extension changes the
/// stored reservation. A transaction delayed by a row lock cannot buy itself
/// more time by extending a hold after it expired.
#[derive(Clone, Copy)]
pub(crate) struct ClaimHold {
    pub(crate) expires_at: Option<OffsetDateTime>,
}

/// Validates that a queued `run_task` may start under its active whole-run reservation.
///
/// Every admission path reserves a whole-run estimate before the command is queued, so a task
/// without any active run-estimate reservation is rejected at claim time. The reservation is
/// task-scoped until bound to a run and remains valid across metadata-only task revision bumps
/// (for example retry-guidance edits) while the queued command is unchanged. The reservation must
/// be active and unexpired; an expired/released reservation blocks the claim so delayed execution
/// cannot launch paid model calls without reserved capacity. Expired active rows for the task are
/// marked released with reason `expired` in the same transaction.
///
/// # Errors
///
/// Returns database errors.
pub async fn run_reservation_valid_for_claim_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
    _revision: u64,
    now: OffsetDateTime,
) -> Result<bool, BudgetError> {
    Ok(run_claim_hold_in_tx(tx, project_id, task_id, now)
        .await?
        .is_some())
}

pub(crate) async fn run_claim_hold_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
    now: OffsetDateTime,
) -> Result<Option<ClaimHold>, BudgetError> {
    let pattern = format!("run-estimate:{task_id}:rev:%");
    let rows: Vec<(Uuid, OffsetDateTime, Option<OffsetDateTime>)> = sqlx::query_as(
        "SELECT id, created_at, expires_at FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND phase = 'run' AND status = 'active' \
           AND run_id IS NULL \
           AND reservation_key LIKE $3 \
         ORDER BY id ASC FOR UPDATE",
    )
    .bind(project_id)
    .bind(task_id)
    .bind(&pattern)
    .fetch_all(tx.as_mut())
    .await?;
    // Same ordering as pending_run_reservation_in_tx. Lock rows in id order.
    let hold = rows
        .into_iter()
        .filter(|(_, _, expires_at)| expires_at.is_none_or(|expires_at| expires_at > now))
        .max_by_key(|(id, created_at, _)| (*created_at, *id))
        .map(|(_, _, expires_at)| ClaimHold { expires_at });
    // Release expired rows even when another reserved row keeps the claim valid, so mixed-expiry
    // rows never linger as active capacity candidates for later renewal.
    sqlx::query(
        "UPDATE budget_reservations \
         SET status = 'released', released_reason = 'expired', released_at = $4, updated_at = $4 \
         WHERE project_id = $1 AND task_id = $2 AND reservation_key LIKE $3 \
           AND run_id IS NULL AND status = 'active' \
           AND expires_at IS NOT NULL AND expires_at <= $4",
    )
    .bind(project_id)
    .bind(task_id)
    .bind(&pattern)
    .bind(now)
    .execute(tx.as_mut())
    .await?;
    Ok(hold)
}

/// Lock the same pending admission for model escalation and concrete run binding.
pub(crate) async fn pending_run_reservation_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
    now: OffsetDateTime,
) -> Result<Option<(Uuid, u64)>, BudgetError> {
    let row: Option<(Uuid, i64)> = sqlx::query_as(
        "SELECT id, cost_micros FROM budget_reservations
         WHERE project_id=$1 AND task_id=$2 AND phase='run' AND status='active'
           AND run_id IS NULL AND reservation_key LIKE $3
           AND (expires_at IS NULL OR expires_at > $4)
         ORDER BY created_at DESC, id DESC LIMIT 1 FOR UPDATE",
    )
    .bind(project_id)
    .bind(task_id)
    .bind(format!("run-estimate:{task_id}:rev:%"))
    .bind(now)
    .fetch_optional(tx.as_mut())
    .await?;
    row.map(|(id, cost)| {
        Ok((
            id,
            u64::try_from(cost).map_err(|_| BudgetError::CorruptRow)?,
        ))
    })
    .transpose()
}

/// Binds the task revision's pending whole-run reservation to the concrete run created on claim.
///
/// A reservation is created by the supervisor before a run exists; binding it at claim time makes
/// capacity, consumption and late-delivery isolation run-scoped instead of task-scoped.
///
/// # Errors
///
/// Returns database errors.
pub async fn bind_run_reservation_to_run_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
    _revision: u64,
    run_id: Uuid,
    escalation_cost: Option<i64>,
    now: OffsetDateTime,
) -> Result<Option<Uuid>, BudgetError> {
    let Some((id, _)) = pending_run_reservation_in_tx(tx, project_id, task_id, now).await? else {
        return Ok(None);
    };
    // Apply the approved increase only after both phase models passed the worker catalog.
    sqlx::query(
        "UPDATE budget_reservations SET run_id = $2, updated_at = $3,
                 cost_micros = COALESCE($4, cost_micros), cost_known = cost_known OR $4 IS NOT NULL
                 WHERE id = $1",
    )
    .bind(id)
    .bind(run_id)
    .bind(now)
    .bind(escalation_cost)
    .execute(tx.as_mut())
    .await?;
    Ok(Some(id))
}

/// Validates that a run still holds an active, unexpired reservation before a model phase
/// (including the reviewer phase) launches.
///
/// Whole-run (`phase = 'run'`) reservations cover both agent and reviewer phases; dedicated
/// phase reservations cover only their own phase. A run with no reservation rows at all is
/// rejected so no model call can launch unreserved. Expired active rows for the run are released
/// as `expired`.
///
/// # Errors
///
/// Returns validation, not-found or database errors.
pub async fn run_phase_reservation_valid_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
    run_id: Uuid,
    phase: &str,
    now: OffsetDateTime,
) -> Result<bool, BudgetError> {
    Ok(
        run_phase_hold_in_tx(tx, project_id, task_id, run_id, phase, now)
            .await?
            .is_some(),
    )
}

pub(crate) async fn run_phase_hold_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
    run_id: Uuid,
    phase: &str,
    now: OffsetDateTime,
) -> Result<Option<ClaimHold>, BudgetError> {
    if !matches!(phase, "agent" | "reviewer") {
        return Err(BudgetError::Validation("Unsupported model call phase."));
    }
    let run_project: Option<Uuid> = sqlx::query_scalar(
        "SELECT t.project_id FROM runs r JOIN tasks t ON t.id = r.task_id \
         WHERE r.id = $1 AND r.task_id = $2",
    )
    .bind(run_id)
    .bind(task_id)
    .fetch_optional(tx.as_mut())
    .await?;
    if run_project != Some(project_id) {
        return Err(BudgetError::Validation(
            "Reservation run does not match the task/project.",
        ));
    }
    // Lock every active reservation for the run before deciding expiry. This serializes phase
    // authorization with competing gate admissions (which release expired rows after locking the
    // project), so an authorization that succeeds cannot have its reservation released between
    // the validity check and the lease extension.
    let rows: Vec<(Uuid, String, Option<OffsetDateTime>)> = sqlx::query_as(
        "SELECT id, phase, expires_at FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND run_id = $3 AND status = 'active' \
         ORDER BY id ASC FOR UPDATE",
    )
    .bind(project_id)
    .bind(task_id)
    .bind(run_id)
    .fetch_all(tx.as_mut())
    .await?;
    // Renewal covers every matching live row. Track the earliest finite
    // deadline so none can lapse during the wait and then be extended.
    let hold = rows
        .into_iter()
        .filter(|(_, row_phase, expires_at)| {
            (row_phase == "run" || row_phase == phase) && expires_at.is_none_or(|end| end > now)
        })
        .min_by_key(|(_, _, end)| (end.is_none(), *end))
        .map(|(_, _, expires_at)| ClaimHold { expires_at });
    // Release expired rows even when another reserved row keeps this phase valid, so a mixed
    // expiry set never leaves an expired row active for renewal to extend.
    sqlx::query(
        "UPDATE budget_reservations \
         SET status = 'released', released_reason = 'expired', released_at = $4, updated_at = $4 \
         WHERE project_id = $1 AND task_id = $2 AND run_id = $3 AND status = 'active' \
           AND expires_at IS NOT NULL AND expires_at <= $4",
    )
    .bind(project_id)
    .bind(task_id)
    .bind(run_id)
    .bind(now)
    .execute(tx.as_mut())
    .await?;
    Ok(hold)
}

/// Validates that a named model-call reservation is still active and unexpired.
///
/// Releases the reservation as `expired` when its TTL elapsed; returns `false` for unknown keys,
/// already released/consumed rows and expired rows.
///
/// # Errors
///
/// Returns database errors.
pub async fn model_call_reservation_valid_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    reservation_key: &str,
    now: OffsetDateTime,
) -> Result<bool, BudgetError> {
    let key = reservation_key.trim();
    if key.is_empty() || key.chars().count() > 300 {
        return Err(BudgetError::Validation(
            "Reservation key must be 1..=300 non-blank characters.",
        ));
    }
    let row = sqlx::query(
        "SELECT status, expires_at FROM budget_reservations \
         WHERE reservation_key = $1 FOR UPDATE",
    )
    .bind(key)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some(row) = row else {
        return Ok(false);
    };
    let status: String = row.try_get("status")?;
    let expires_at: Option<OffsetDateTime> = row.try_get("expires_at")?;
    if status != "active" {
        return Ok(false);
    }
    if expires_at.is_some_and(|expires_at| expires_at <= now) {
        sqlx::query(
            "UPDATE budget_reservations \
             SET status = 'released', released_reason = 'expired', released_at = $2, updated_at = $2 \
             WHERE reservation_key = $1 AND status = 'active'",
        )
        .bind(key)
        .bind(now)
        .execute(tx.as_mut())
        .await?;
        return Ok(false);
    }
    Ok(true)
}

/// Estimates and atomically reserves the whole run budget (agent + reviewer) before scheduling.
///
/// Uses the existing project/day/task budget limits through [`gate_and_reserve_in_tx`]. The
/// reservation is idempotent across repeated scheduler ticks for the same task revision.
///
/// # Errors
///
/// Returns validation, not-found, conflict, idempotency-conflict or storage errors.
pub async fn estimate_and_reserve_run_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    request: &GateRequest,
) -> Result<(GateOutcome, RunBudgetEstimate), BudgetError> {
    let task_id = request.task_id.ok_or(BudgetError::Validation(
        "Run budget reservation requires a task id.",
    ))?;
    // Both the settings and the choice of a pending estimate must be read
    // under the same serialization lock as the gate and any settlement.
    lock_project_budget_serialization_in_tx(tx, request.project_id).await?;
    let revision: Option<i64> =
        sqlx::query_scalar("SELECT revision FROM tasks WHERE id = $1 AND project_id = $2")
            .bind(task_id)
            .bind(request.project_id)
            .fetch_optional(tx.as_mut())
            .await?;
    let Some(revision) = revision else {
        return Err(BudgetError::NotFound("task"));
    };
    let revision = u64::try_from(revision).map_err(|_| BudgetError::CorruptRow)?;
    let estimate = estimate_run_in_tx(tx, request.project_id, task_id).await?;
    let key = next_run_reservation_key_in_tx(
        tx,
        request.project_id,
        task_id,
        revision,
        request.now,
        &estimate,
    )
    .await?;
    let reservation_request =
        request
            .clone()
            .with_run_estimate(&estimate, request.reservation_run_id, Some(key));
    let outcome = Box::pin(gate_and_reserve_in_tx(tx, &reservation_request)).await?;
    Ok((outcome, estimate))
}

/// Ensures a queued run admission has an active whole-run reservation for the current revision.
///
/// Admission and claim use the same project/day/task limits. Repeating an admission reuses
/// an unchanged estimate, including across metadata-only task revisions. A changed price,
/// token estimate or completeness flag requires a fresh reservation. Claimants must also
/// check the original admission for expiry before calling this function.
///
/// # Errors
///
/// Returns validation, not-found, conflict, idempotency-conflict or storage errors.
pub async fn ensure_run_admission_reservation_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
    now: OffsetDateTime,
) -> Result<BudgetGateDecision, BudgetError> {
    let request = GateRequest::new(project_id, now)
        .with_task(task_id)
        .with_actor(crate::budgets::BudgetActor::system());
    let (outcome, _estimate) = estimate_and_reserve_run_in_tx(tx, &request).await?;
    Ok(outcome.decision())
}

/// Deterministic reservation key for one design generation command attempt.
#[must_use]
pub fn design_generation_reservation_key(job_id: Uuid, command_id: Uuid) -> String {
    format!("design-generate:{job_id}:command:{command_id}")
}

/// Computes the deterministic design generation model-call estimate from project AI pricing and
/// agent token estimates. Design generation launches one designer model call (no reviewer phase);
/// missing pricing stays unknown (`cost_known = false`) while explicit zero pricing stays known.
///
/// # Errors
///
/// Returns not-found or database errors.
pub async fn estimate_design_generation_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> Result<ModelCallEstimate, BudgetError> {
    let config = load_ai_budget_config_in_tx(tx, project_id).await?;
    Ok(atrium_core::budget::estimate_model_call(
        atrium_core::budget::ModelCallPhase::Agent,
        config.agent_tokens,
        config.price,
    ))
}

/// Estimates and atomically reserves design generation capacity for one command before the
/// command is queued/claimed. Shares the same project/day (and optional linked task) limits and
/// active reservation accounting as every other AI model call. Repeated calls with the same
/// job/command key reuse an active reservation idempotently.
///
/// # Errors
///
/// Returns validation, not-found, conflict, idempotency-conflict or storage errors.
pub async fn reserve_design_generation_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    design_generation_job_id: Uuid,
    task_id: Option<Uuid>,
    command_id: Uuid,
    now: OffsetDateTime,
) -> Result<(GateOutcome, ModelCallEstimate), BudgetError> {
    let job_project: Option<Uuid> =
        sqlx::query_scalar("SELECT project_id FROM design_generation_jobs WHERE id = $1")
            .bind(design_generation_job_id)
            .fetch_optional(tx.as_mut())
            .await?;
    if job_project != Some(project_id) {
        return Err(BudgetError::NotFound("design generation job"));
    }
    if let Some(task_id) = task_id {
        let task_project: Option<Uuid> =
            sqlx::query_scalar("SELECT project_id FROM tasks WHERE id = $1")
                .bind(task_id)
                .fetch_optional(tx.as_mut())
                .await?;
        if task_project != Some(project_id) {
            return Err(BudgetError::Validation(
                "Design generation task does not belong to the project.",
            ));
        }
    }
    lock_project_budget_serialization_in_tx(tx, project_id).await?;
    let estimate = estimate_design_generation_in_tx(tx, project_id).await?;
    let key = design_generation_reservation_key(design_generation_job_id, command_id);
    let mut gate_request = GateRequest::new(project_id, now)
        .with_actor(crate::budgets::BudgetActor::system())
        .with_call_estimate(&estimate, Some(key))
        .with_reservation_metadata(estimate.cost_known(), estimate.tokens_known, "design", None)
        .with_design_generation_job(design_generation_job_id);
    gate_request.task_id = task_id;
    let outcome = gate_and_reserve_in_tx(tx, &gate_request).await?;
    Ok((outcome, estimate))
}

/// Reuse the locked command's exact reservation. A changed estimate needs a
/// new command key, even when it would now be cheaper. Only dispatch may
/// create that key. Running leases retain their original admission.
pub(crate) async fn admit_design_claim_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    job_id: Uuid,
    task_id: Option<Uuid>,
    command_id: Uuid,
    now: OffsetDateTime,
) -> Result<Option<ClaimHold>, BudgetError> {
    lock_project_budget_serialization_in_tx(tx, project_id).await?;
    let Some(hold) = design_claim_hold_in_tx(tx, project_id, job_id, command_id, now).await? else {
        return Ok(None);
    };
    // The active key cannot disappear between the validity check and gate.
    // A mismatch leaves the old receipt intact for later reconciliation.
    match reserve_design_generation_in_tx(tx, project_id, job_id, task_id, command_id, now).await {
        Ok((gate, _)) if gate.evaluation.is_allowed() => return Ok(Some(hold)),
        Ok(_) | Err(BudgetError::IdempotencyConflict(_)) => {}
        Err(error) => return Err(error),
    }
    let key = design_generation_reservation_key(job_id, command_id);
    release_reservation_in_tx(tx, &key, "released", now).await?;
    Ok(None)
}

/// Extends one active design generation reservation to cover a claimed/renewed command lease.
///
/// The existing later expiry is preserved; only reservations that would expire before the new
/// lease expiry are extended. Null-expiry reservations remain unbounded.
///
/// # Errors
///
/// Returns database errors.
pub async fn extend_design_generation_reservation_for_lease_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    design_generation_job_id: Uuid,
    command_id: Uuid,
    lease_expires_at: OffsetDateTime,
    now: OffsetDateTime,
) -> Result<u64, BudgetError> {
    let key = design_generation_reservation_key(design_generation_job_id, command_id);
    let result = sqlx::query(
        "UPDATE budget_reservations \
         SET expires_at = $4, updated_at = $5 \
         WHERE project_id = $1 AND design_generation_job_id = $2 AND reservation_key = $3 \
           AND phase = 'design' AND status = 'active' \
           AND expires_at IS NOT NULL AND expires_at > $5 AND expires_at < $4",
    )
    .bind(project_id)
    .bind(design_generation_job_id)
    .bind(&key)
    .bind(lease_expires_at)
    .bind(now)
    .execute(tx.as_mut())
    .await?;
    Ok(result.rows_affected())
}

/// Validates that a queued/running `design.generate` command holds an active, unexpired
/// reservation for its exact job/command key. Expired active design reservations for the job are
/// released as `expired` in the same transaction.
///
/// # Errors
///
/// Returns database errors.
pub async fn design_generation_reservation_valid_for_claim_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    design_generation_job_id: Uuid,
    command_id: Uuid,
    now: OffsetDateTime,
) -> Result<bool, BudgetError> {
    Ok(
        design_claim_hold_in_tx(tx, project_id, design_generation_job_id, command_id, now)
            .await?
            .is_some(),
    )
}

pub(crate) async fn design_claim_hold_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    design_generation_job_id: Uuid,
    command_id: Uuid,
    now: OffsetDateTime,
) -> Result<Option<ClaimHold>, BudgetError> {
    let key = design_generation_reservation_key(design_generation_job_id, command_id);
    // Lock every active reservation for the job before deciding expiry. Competing gate admissions
    // release expired reservations after locking the project; locking the matching rows here makes
    // that release wait and re-evaluate, so a successful claim/renewal always keeps its active
    // reservation alive through the granted lease.
    let rows: Vec<(Uuid, String, String, Option<OffsetDateTime>)> = sqlx::query_as(
        "SELECT id, reservation_key, phase, expires_at FROM budget_reservations \
         WHERE project_id = $1 AND design_generation_job_id = $2 AND status = 'active' \
         ORDER BY id ASC FOR UPDATE",
    )
    .bind(project_id)
    .bind(design_generation_job_id)
    .fetch_all(tx.as_mut())
    .await?;
    let hold = rows
        .into_iter()
        .find(|(_, row_key, row_phase, expires_at)| {
            row_key == &key
                && row_phase == "design"
                && expires_at.is_none_or(|expires_at| expires_at > now)
        })
        .map(|(_, _, _, expires_at)| ClaimHold { expires_at });
    // Release expired rows even when the matching reservation is still valid, so mixed-expiry
    // rows cannot stay active and be extended by a later claim/renewal.
    sqlx::query(
        "UPDATE budget_reservations \
         SET status = 'released', released_reason = 'expired', released_at = $3, updated_at = $3 \
         WHERE project_id = $1 AND design_generation_job_id = $2 AND status = 'active' \
           AND expires_at IS NOT NULL AND expires_at <= $3",
    )
    .bind(project_id)
    .bind(design_generation_job_id)
    .bind(now)
    .execute(tx.as_mut())
    .await?;
    Ok(hold)
}

/// Releases all active reservations for one design generation job with a valid release reason.
///
/// # Errors
///
/// Returns validation or database errors.
pub async fn release_design_generation_reservations_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    design_generation_job_id: Uuid,
    reason: &str,
    now: OffsetDateTime,
) -> Result<u64, BudgetError> {
    if !matches!(reason, "released" | "cancelled" | "completed" | "expired") {
        return Err(BudgetError::Validation(
            "Unknown reservation release reason.",
        ));
    }
    let result = sqlx::query(
        "UPDATE budget_reservations \
         SET status = 'released', released_reason = $3, released_at = $4, updated_at = $4 \
         WHERE project_id = $1 AND design_generation_job_id = $2 AND status = 'active'",
    )
    .bind(project_id)
    .bind(design_generation_job_id)
    .bind(reason)
    .bind(now)
    .execute(tx.as_mut())
    .await?;
    Ok(result.rows_affected())
}

/// Request to atomically reserve one model call (agent or reviewer) before launch.
#[derive(Debug, Clone)]
pub struct ModelCallReservationRequest {
    /// Owning project.
    pub project_id: Uuid,
    /// Task the call belongs to.
    pub task_id: Uuid,
    /// Run the call belongs to, when known.
    pub run_id: Option<Uuid>,
    /// Model call phase.
    pub phase: ModelCallPhase,
    /// Caller-supplied estimate (use [`estimate_call_in_tx`] or pass `None` for default).
    pub estimate: Option<ModelCallEstimate>,
    /// Required idempotency key for this call reservation.
    pub reservation_key: String,
    /// Reservation lifetime before timeout release.
    pub ttl: Duration,
    /// Explicit evaluation time.
    pub now: OffsetDateTime,
    /// Optional actor.
    pub actor: Option<crate::budgets::BudgetActor>,
    /// Policy applied to unknown-cost ledger entries.
    pub unknown_policy: atrium_core::budget::UnknownCostPolicy,
}

/// Outcome of one model-call settlement.
#[derive(Debug, Clone)]
pub struct ModelCallSettlement {
    /// Ledger append outcome (new or idempotent replay).
    pub spend: SpendRecordOutcome,
    /// Reservation status after settlement (`consumed`, `expired`, `released`, ...).
    pub reservation_status: String,
    /// True when the ledger append replayed an existing identical entry.
    pub replayed: bool,
}

/// Atomically reserves one model call before launching the model.
///
/// # Errors
///
/// Returns validation, not-found, conflict, idempotency-conflict or storage errors.
pub async fn reserve_model_call_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    request: &ModelCallReservationRequest,
) -> Result<GateOutcome, BudgetError> {
    let key = request.reservation_key.trim();
    if key.is_empty() || key.chars().count() > 300 {
        return Err(BudgetError::Validation(
            "Reservation key must be 1..=300 non-blank characters.",
        ));
    }
    if let Some(run_id) = request.run_id {
        let run_owner: Option<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT r.task_id, t.project_id FROM runs r JOIN tasks t ON t.id = r.task_id \
             WHERE r.id = $1",
        )
        .bind(run_id)
        .fetch_optional(tx.as_mut())
        .await?;
        if run_owner != Some((request.task_id, request.project_id)) {
            return Err(BudgetError::Validation(
                "Model call reservation run does not belong to the task/project.",
            ));
        }
    }
    lock_project_budget_serialization_in_tx(tx, request.project_id).await?;
    let estimate = match &request.estimate {
        Some(estimate) => *estimate,
        None => estimate_call_in_tx(tx, request.project_id, request.task_id, request.phase).await?,
    };
    let mut gate_request = GateRequest::new(request.project_id, request.now)
        .with_task(request.task_id)
        .with_call_estimate(&estimate, Some(key.to_owned()));
    gate_request.reservation_ttl = request.ttl;
    gate_request.reservation_run_id = request.run_id;
    gate_request.unknown_policy = request.unknown_policy;
    if let Some(actor) = &request.actor {
        gate_request.actor = Some(actor.clone());
    }
    gate_request.reservation_phase = phase_check(request.phase);
    gate_and_reserve_in_tx(tx, &gate_request).await
}

/// Settlement request for a previously reserved model call.
#[derive(Debug, Clone)]
pub struct ModelCallSettlementRequest {
    /// Reservation idempotency key.
    pub reservation_key: String,
    /// Actual reported usage (missing values stay `None`, explicit zero stays `Some(0)`).
    pub usage: ReportedUsage,
    /// Optional source override (defaults to `run_usage` for agent, `reviewer_usage` for reviewer).
    pub source: Option<String>,
    /// When the usage occurred.
    pub occurred_at: OffsetDateTime,
    /// Optional actor.
    pub actor: Option<crate::budgets::BudgetActor>,
}

/// Settlement report separating known consumption subtotals from completeness flags.
///
/// Numeric subtotals in [`Self::usage`] are persisted even when the matching completeness flag is
/// `false` (for example two billed steps where only one reported cost). Explicit zero with a
/// complete flag stays known zero; missing usage stays unknown.
#[derive(Debug, Clone)]
pub struct ModelCallSettlementReport {
    /// Reservation idempotency key.
    pub reservation_key: String,
    /// Known consumption subtotals; `None` fields remain unknown.
    pub usage: ReportedUsage,
    /// True only when cost is a complete total, never merely because a partial subtotal exists.
    pub cost_complete: bool,
    /// True only when both token counters are complete totals.
    pub tokens_complete: bool,
    /// Optional source override (defaults to `run_usage` for agent, `reviewer_usage` for reviewer).
    pub source: Option<String>,
    /// When the usage occurred.
    pub occurred_at: OffsetDateTime,
    /// Optional actor.
    pub actor: Option<crate::budgets::BudgetActor>,
}

fn default_source_for_phase(phase: &str) -> &'static str {
    match phase {
        "reviewer" => "reviewer_usage",
        _ => "run_usage",
    }
}

/// Settles a reserved model call with actual usage atomically and idempotently.
///
/// Known subtotals and completeness are derived from the presence of each value, preserving the
/// legacy behavior for fully-known/unknown [`ReportedUsage`] callers. Callers that observed a
/// partial subtotal with incomplete coverage should use [`settle_model_call_report_in_tx`].
///
/// Missing usage is recorded honestly as an unknown ledger row; explicit zero remains known zero.
/// Late/duplicate delivery after timeout/expiry still records actual consumption once (never
/// lost, never double counted) and a conflicting replay returns [`BudgetError::IdempotencyConflict`].
///
/// # Errors
///
/// Returns validation, not-found, conflict, idempotency-conflict or storage errors.
pub async fn settle_model_call_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    request: &ModelCallSettlementRequest,
) -> Result<ModelCallSettlement, BudgetError> {
    let report = ModelCallSettlementReport {
        reservation_key: request.reservation_key.clone(),
        usage: request.usage,
        cost_complete: request.usage.cost_known(),
        tokens_complete: request.usage.tokens_known(),
        source: request.source.clone(),
        occurred_at: request.occurred_at,
        actor: request.actor.clone(),
    };
    settle_model_call_report_in_tx(tx, &report).await
}

/// Settles a reserved model call while keeping known consumption subtotals independent from
/// completeness flags (partial cost/token subtotals survive `cost_known = false` /
/// `tokens_known = false` instead of being discarded or upgraded to complete).
///
/// # Errors
///
/// Returns validation, not-found, conflict, idempotency-conflict or storage errors.
#[allow(clippy::too_many_lines)]
pub async fn settle_model_call_report_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    report: &ModelCallSettlementReport,
) -> Result<ModelCallSettlement, BudgetError> {
    let key = report.reservation_key.trim();
    if key.is_empty() || key.chars().count() > 300 {
        return Err(BudgetError::Validation(
            "Reservation key must be 1..=300 non-blank characters.",
        ));
    }
    let reservation_project: Option<Uuid> =
        sqlx::query_scalar("SELECT project_id FROM budget_reservations WHERE reservation_key = $1")
            .bind(key)
            .fetch_optional(tx.as_mut())
            .await?;
    let Some(reservation_project) = reservation_project else {
        return Err(BudgetError::NotFound("reservation"));
    };
    // Preserve the admission lock order (project row before reservation row) so settlement and
    // competing gate admissions serialize without deadlocking.
    lock_project_budget_serialization_in_tx(tx, reservation_project).await?;
    let row = sqlx::query(
        "SELECT id, project_id, task_id, run_id, phase, status, spend_entry_id, \
                spend_link_provisional \
         FROM budget_reservations WHERE reservation_key = $1 FOR UPDATE",
    )
    .bind(key)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some(row) = row else {
        return Err(BudgetError::NotFound("reservation"));
    };
    let reservation_id: Uuid = row.try_get("id")?;
    let project_id: Uuid = row.try_get("project_id")?;
    let task_id: Uuid = row.try_get("task_id")?;
    let run_id: Option<Uuid> = row.try_get("run_id")?;
    let phase: String = row.try_get("phase")?;
    let previous_status: String = row.try_get("status")?;
    let linked_spend_entry_id: Option<Uuid> = row.try_get("spend_entry_id")?;
    let linked_spend_provisional: bool = row.try_get("spend_link_provisional")?;
    let Some(run_id) = run_id else {
        return Err(BudgetError::Validation(
            "Model call settlement requires a run id on the reservation.",
        ));
    };
    let attempt: Option<i32> = sqlx::query_scalar("SELECT attempt_number FROM runs WHERE id = $1")
        .bind(run_id)
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(attempt) = attempt else {
        return Err(BudgetError::NotFound("run"));
    };
    let attempt = u32::try_from(attempt).map_err(|_| BudgetError::CorruptRow)?;
    let source = report
        .source
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map_or_else(
            || default_source_for_phase(&phase).to_owned(),
            str::to_owned,
        );
    let phase_usage = RunPhaseUsage::new(
        source.clone(),
        report.usage,
        report.cost_complete,
        report.tokens_complete,
    );
    // Model-call spend rows are keyed by the reservation id so distinct reservations in the same
    // phase/run/source each contribute once, while replaying this reservation (even with a changed
    // source label) resolves back to its linked row and conflicts instead of adding spend. A
    // generic run-phase row recorded first is claimed by at most one same-phase reservation.
    let idempotency_key = resolve_model_call_spend_key_in_tx(
        tx,
        project_id,
        task_id,
        run_id,
        attempt,
        &phase,
        &phase_usage,
        reservation_id,
        key,
        linked_spend_entry_id,
        linked_spend_provisional,
        &previous_status,
        report.occurred_at,
    )
    .await?;
    let outcome = record_model_call_usage_in_tx(
        tx,
        project_id,
        task_id,
        run_id,
        attempt,
        &phase_usage,
        report.occurred_at,
        report.actor.clone(),
        key,
        &idempotency_key,
    )
    .await?;
    let current_status: String =
        sqlx::query_scalar("SELECT status FROM budget_reservations WHERE reservation_key = $1")
            .bind(key)
            .fetch_one(tx.as_mut())
            .await?;
    Ok(ModelCallSettlement {
        replayed: outcome.replayed,
        spend: outcome,
        reservation_status: current_status,
    })
}

/// Cancels/releases a reserved model call by key idempotently.
///
/// # Errors
///
/// Returns validation or database errors.
pub async fn cancel_model_call_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    reservation_key: &str,
    now: OffsetDateTime,
) -> Result<bool, BudgetError> {
    release_reservation_in_tx(tx, reservation_key, "cancelled", now).await
}

/// Emits a bounded metadata summary for a run budget estimate (used by audits/events/tests).
#[must_use]
pub fn estimate_summary_json(estimate: &RunBudgetEstimate) -> serde_json::Value {
    json!({
        "cost_micros": estimate.cost_micros,
        "cost_known": estimate.cost_known,
        "tokens_known": estimate.tokens_known,
        "input_tokens": estimate.tokens.input_tokens,
        "output_tokens": estimate.tokens.output_tokens,
        "agent_cost_micros": estimate.agent.cost_micros,
        "agent_cost_known": estimate.agent.cost_known(),
        "reviewer_cost_micros": estimate.reviewer.map(|phase| phase.cost_micros),
        "reviewer_cost_known": estimate.reviewer.map(|phase| phase.cost_known()),
    })
}

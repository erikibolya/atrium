//! Deterministic project-loop safety gates evaluated inside the supervisor tick.
//!
//! Order matches the legacy supervisor: wall-clock deadline, durable budget exhaustion, then the
//! repeated task-attributable failure streak. The first exhausted gate wins. The no-progress gate
//! is intentionally not ported in this slice: the new schema has no task `completed_at` column and
//! the queue/worker claim model differs from the legacy in-process queue, so a faithful
//! "claimable ready work vs legitimate wait" predicate has no proven equivalent yet. This
//! limitation is documented in `docs/TESTING.md` and reported with the feature.
//!
//! All reads happen inside the caller's tick transaction; the caller persists each stop through
//! `apply_project_loop_transition_in_tx` so the loop state, event and audit rows commit atomically.

use atrium_core::budget::{
    BudgetMetric, BudgetSpendSnapshot, SpendAmount, UnknownCostPolicy, evaluate_budget_gate,
};
use sqlx::{Postgres, Row, Transaction};
use time::{OffsetDateTime, UtcOffset};
use uuid::Uuid;

use crate::budgets::fetch_limits_in_conn;
use crate::budgets::ledger::sum_spend_in_conn;
use crate::queue::ProjectLoopStopReason;
use crate::runs::failure::persisted_run_is_task_attributable;
use crate::supervisor::error::SupervisorError;

/// One deterministic safety-gate stop decision for an active loop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopGateStop {
    /// Owning project.
    pub project_id: Uuid,
    /// Loop revision observed before the stop (used as the conditional update guard).
    pub revision: u64,
    /// Typed stop reason persisted on the loop.
    pub reason: ProjectLoopStopReason,
    /// Human-readable bounded detail persisted on the loop.
    pub detail: String,
}

fn wire_timestamp(value: OffsetDateTime) -> String {
    let millis = i64::try_from(value.unix_timestamp_nanos() / 1_000_000).unwrap_or(i64::MAX);
    atrium_contracts::time::Timestamp::from_unix_millis(millis)
        .map_or_else(|_| millis.to_string(), |timestamp| timestamp.to_string())
}

fn unix_millis(value: OffsetDateTime) -> i64 {
    i64::try_from(value.unix_timestamp_nanos() / 1_000_000).unwrap_or(i64::MAX)
}

fn metric_label(metric: BudgetMetric) -> &'static str {
    match metric {
        BudgetMetric::CostMicros => "cost",
        BudgetMetric::Tokens => "tokens",
    }
}

/// Evaluates all active project loops and returns the stops that should be persisted.
///
/// # Errors
///
/// Returns storage or corrupt-row errors from the gate queries.
pub async fn evaluate_loop_safety_gates_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    now: OffsetDateTime,
    max_consecutive_failures: u32,
) -> Result<Vec<LoopGateStop>, SupervisorError> {
    let rows = sqlx::query(
        "SELECT pl.project_id, pl.revision, pl.deadline_at, pl.started_at \
         FROM project_loops pl JOIN projects p ON p.id = pl.project_id \
         WHERE pl.state = 'active' AND p.status = 'active' AND p.deleted_at IS NULL \
         ORDER BY pl.project_id",
    )
    .fetch_all(tx.as_mut())
    .await?;
    let mut stops = Vec::new();
    for row in &rows {
        let project_id: Uuid = row.try_get("project_id")?;
        let revision_i64: i64 = row.try_get("revision")?;
        let revision = u64::try_from(revision_i64)
            .map_err(|_| SupervisorError::Internal("loop revision out of range"))?;
        let deadline_at: Option<OffsetDateTime> = row.try_get("deadline_at")?;
        let started_at: Option<OffsetDateTime> = row.try_get("started_at")?;

        if let Some(deadline) = deadline_at
            && now >= deadline
        {
            stops.push(LoopGateStop {
                project_id,
                revision,
                reason: ProjectLoopStopReason::Deadline,
                detail: format!(
                    "The loop deadline of {} was reached at {}.",
                    wire_timestamp(deadline),
                    wire_timestamp(now)
                ),
            });
            continue;
        }

        if let Some(detail) = budget_exhaustion_detail_in_tx(tx, project_id, now).await? {
            stops.push(LoopGateStop {
                project_id,
                revision,
                reason: ProjectLoopStopReason::BudgetExhausted,
                detail,
            });
            continue;
        }

        if max_consecutive_failures > 0
            && repeated_failure_tripped_in_tx(tx, project_id, started_at, max_consecutive_failures)
                .await?
        {
            stops.push(LoopGateStop {
                project_id,
                revision,
                reason: ProjectLoopStopReason::RepeatedFailure,
                detail: format!(
                    "The last {max_consecutive_failures} task-attributable terminal runs for the project all failed."
                ),
            });
        }
    }
    Ok(stops)
}

/// Evaluates recorded spend (not temporary reservations) against the project and daily limits.
async fn budget_exhaustion_detail_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    now: OffsetDateTime,
) -> Result<Option<String>, SupervisorError> {
    let limits = fetch_limits_in_conn(tx.as_mut(), project_id).await?;
    let bucket_date = now.to_offset(UtcOffset::UTC).date();
    let totals = sum_spend_in_conn(tx.as_mut(), project_id, None, bucket_date).await?;
    let spend = BudgetSpendSnapshot {
        project_total: totals.project,
        daily: totals.daily,
        task_total: totals.task,
        in_flight_reservation: SpendAmount::ZERO,
        task_in_flight_reservation: None,
        unknown_cost_entries: totals.unknown_cost_entries,
        unknown_token_entries: totals.unknown_token_entries,
    };
    let evaluation = evaluate_budget_gate(
        unix_millis(now),
        &limits.limits_for_task(None),
        &spend,
        UnknownCostPolicy::AllowWithWarning,
    );
    if evaluation.violations.is_empty() {
        return Ok(None);
    }
    let details: Vec<String> = evaluation
        .violations
        .iter()
        .map(|violation| {
            format!(
                "{} {} spent {} > limit {}",
                violation.reason.as_str(),
                metric_label(violation.metric),
                violation.spent,
                violation.limit
            )
        })
        .collect();
    Ok(Some(format!(
        "Project budget exhausted: {}.",
        details.join("; ")
    )))
}

/// True when the latest `limit` task-attributable terminal runs are all failed.
///
/// Infrastructure-shaped failures (including `verify_failed` feedback naming `MSB3026`/`MSB3027`)
/// are skipped via the shared [`RunFailureClassifier`] and never count toward the streak. The
/// streak is scoped to `started_at` so a resume/start resets old failures; a null marker keeps the
/// historical unscoped behavior for pre-existing rows.
async fn repeated_failure_tripped_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    started_at: Option<OffsetDateTime>,
    limit: u32,
) -> Result<bool, SupervisorError> {
    let (streak, _) = failure_streak_in_tx(tx, project_id, started_at, None, Some(limit)).await?;
    Ok(streak >= limit)
}

/// Count task failures and excluded infrastructure failures since the latest success or
/// cancellation. Both window bounds apply to run starts; completion order defines the streak.
/// The loop can stop at its threshold, while session reports need both exact counts.
pub(crate) async fn failure_streak_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    started_at: Option<OffsetDateTime>,
    upper: Option<OffsetDateTime>,
    stop_at: Option<u32>,
) -> Result<(u32, u32), sqlx::Error> {
    const PAGE_SIZE: u16 = 64;
    let mut before: Option<(OffsetDateTime, Uuid)> = None;
    let mut streak = 0_u32;
    let mut excluded = 0_u32;
    loop {
        let rows = sqlx::query(
            "SELECT r.id, COALESCE(r.finished_at, r.started_at, r.created_at) AS terminal_at, \
                    r.status, r.failure_reason, r.failure_class, \
                    CASE WHEN r.failure_reason = 'verify_failed' THEN r.verify_output END AS verify_output \
             FROM runs r JOIN tasks t ON t.id = r.task_id \
             WHERE t.project_id = $1 AND r.status IN ('succeeded', 'failed', 'cancelled') \
               AND ($2::timestamptz IS NULL OR COALESCE(r.started_at, r.created_at) >= $2) \
               AND ($3::timestamptz IS NULL OR COALESCE(r.started_at, r.created_at) <= $3) \
               AND ($4::timestamptz IS NULL OR \
                    (COALESCE(r.finished_at, r.started_at, r.created_at), r.id) < ($4, $5)) \
             ORDER BY terminal_at DESC, r.id DESC LIMIT $6",
        )
        .bind(project_id)
        .bind(started_at)
        .bind(upper)
        .bind(before.map(|(at, _)| at))
        .bind(before.map(|(_, id)| id))
        .bind(i64::from(PAGE_SIZE))
        .fetch_all(tx.as_mut())
        .await?;
        for row in &rows {
            if row.try_get::<&str, _>("status")? != "failed" {
                return Ok((streak, excluded));
            }
            if task_attributable_failure(
                row.try_get("failure_reason")?,
                row.try_get("failure_class")?,
                row.try_get("verify_output")?,
            ) {
                streak = streak.saturating_add(1);
                if stop_at == Some(streak) {
                    return Ok((streak, excluded));
                }
            } else {
                excluded = excluded.saturating_add(1);
            }
        }
        let Some(last) = rows.get(usize::from(PAGE_SIZE) - 1) else {
            return Ok((streak, excluded));
        };
        before = Some((last.try_get("terminal_at")?, last.try_get("id")?));
    }
}

fn task_attributable_failure(
    failure_reason: Option<&str>,
    failure_class: Option<&str>,
    feedback: Option<&str>,
) -> bool {
    persisted_run_is_task_attributable(failure_reason, failure_class, feedback)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persisted_failure_classification_excludes_infrastructure_and_lock_markers() {
        assert!(!task_attributable_failure(
            Some("lease_expired"),
            None,
            None
        ));
        assert!(!task_attributable_failure(Some("lease_lost"), None, None));
        assert!(!task_attributable_failure(Some("timeout"), None, None));
        assert!(!task_attributable_failure(
            Some("verify_failed"),
            None,
            Some("error MSB3026: could not copy file")
        ));
        assert!(!task_attributable_failure(
            Some("verify_failed"),
            Some("infrastructure"),
            Some("msb3027 lock")
        ));
        assert!(task_attributable_failure(
            Some("verify_failed"),
            Some("task_attributable"),
            Some("assertion failed")
        ));
        assert!(task_attributable_failure(
            Some("opencode_failed"),
            None,
            None
        ));
        assert!(task_attributable_failure(None, None, None));
        assert!(!task_attributable_failure(
            Some("unexpected"),
            Some("infrastructure"),
            None
        ));
        assert!(
            !task_attributable_failure(Some("review_rejected"), Some("review_rejection"), None),
            "routine review rejections must not stop the project loop"
        );
        assert!(!task_attributable_failure(
            Some("review_rejected"),
            None,
            Some("please add a test")
        ));
    }
}

//! Deterministic run-to-agent assignment and agent-capacity gating (P9-11 follow-up).
//!
//! A role-scoped task is backed by active permanent roster agents (`agent_instances`) and active
//! temporary externalist agents (`temporary_agent_boost_agents` under an active, unexpired boost).
//! Claims assign at most one active desk per agent (`starting`/`running`/`waiting_for_approval`)
//! and respect both role capacity and project-wide agent capacity. Active runs without an
//! assignment (legacy rows) and roleless runs still consume project-wide capacity so real agent
//! capacity can never be overrun. Roleless tasks stay claimable without an agent (legacy
//! behavior); projects with zero active agents keep the legacy unassigned behavior for every
//! role. A finished Design builder whose review was suspended for missing
//! evidence keeps its assignment history and releases the desk permanently.

use sqlx::{Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::queue::error::QueueError;
use crate::queue::model::TaskRecord;

/// SQL predicate appended to the queued-command candidate query (`c` = `worker_commands`,
/// `t` = `tasks`, `$3` = claim time). Mirrors [`assign_agent_for_task_in_tx`].
///
/// A task without an explicit team occupies the selected agent's team only. Legacy runs
/// with neither team still count against every matching role, as before.
/// Roleless tasks are left ungated (legacy unassigned behavior). Role tasks require either zero
/// active agents in the project (legacy unassigned fallback) or both project-wide total capacity
/// and role-level capacity headroom.
pub(crate) const CANDIDATE_AGENT_CAPACITY_SQL: &str = concat!(
    "AND (c.kind <> 'run_task' OR t.role_key IS NULL OR (",
    "  (",
    "    (SELECT count(*) FROM agent_instances a ",
    "      WHERE a.project_id = t.project_id AND a.status = 'active') ",
    "    + (SELECT count(*) FROM temporary_agent_boost_agents ta ",
    "       JOIN temporary_agent_boosts b ON b.id = ta.boost_id ",
    "       WHERE ta.project_id = t.project_id AND ta.status = 'active' ",
    "         AND b.status = 'active' ",
    "         AND (b.mode = 'taskset' OR (b.expires_at IS NOT NULL AND b.expires_at > $3))) = 0 ",
    "    OR (",
    "      (",
    "        (SELECT count(*) FROM agent_instances a ",
    "          WHERE a.project_id = t.project_id AND a.status = 'active') ",
    "        + (SELECT count(*) FROM temporary_agent_boost_agents ta ",
    "            JOIN temporary_agent_boosts b ON b.id = ta.boost_id ",
    "            WHERE ta.project_id = t.project_id AND ta.status = 'active' ",
    "              AND b.status = 'active' ",
    "              AND (b.mode = 'taskset' OR (b.expires_at IS NOT NULL AND b.expires_at > $3))) ",
    "        > (SELECT count(*) FROM runs r JOIN tasks rt ON rt.id = r.task_id ",
    "             WHERE rt.project_id = t.project_id AND rt.deleted_at IS NULL ",
    "               AND r.design_agent_released_at IS NULL AND r.status IN ('starting', 'running', 'waiting_for_approval'))",
    "      )",
    "      AND (",
    "        (SELECT count(*) FROM agent_instances a LEFT JOIN roles ar ON ar.id = a.role_id ",
    "          WHERE a.project_id = t.project_id AND a.status = 'active' ",
    "            AND COALESCE(a.role_key, ar.key) = t.role_key ",
    "            AND (t.team_id IS NULL OR a.team_id IS NULL OR a.team_id = t.team_id)) ",
    "        + (SELECT count(*) FROM temporary_agent_boost_agents ta ",
    "             JOIN temporary_agent_boosts b ON b.id = ta.boost_id ",
    "             WHERE ta.project_id = t.project_id AND ta.status = 'active' ",
    "               AND b.status = 'active' ",
    "               AND (b.mode = 'taskset' OR (b.expires_at IS NOT NULL AND b.expires_at > $3)) ",
    "               AND ta.role_key = t.role_key ",
    "               AND (t.team_id IS NULL OR b.team_id IS NULL OR b.team_id = t.team_id)) ",
    "        > (SELECT count(*) FROM runs r JOIN tasks rt ON rt.id = r.task_id ",
    "             WHERE rt.project_id = t.project_id AND rt.deleted_at IS NULL ",
    "               AND r.design_agent_released_at IS NULL AND r.status IN ('starting', 'running', 'waiting_for_approval') ",
    "               AND rt.role_key = t.role_key ",
    "               AND (t.team_id IS NULL OR COALESCE(r.agent_team_id, rt.team_id) IS NULL OR COALESCE(r.agent_team_id, rt.team_id) = t.team_id))",
    "      )",
    "    )",
    "  )",
    "))"
);

/// Result of deterministic agent selection for one `run_task` claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AgentAssignment {
    /// Assign to a permanent roster agent.
    Permanent(Uuid),
    /// Assign to a temporary externalist boost agent.
    Temporary(Uuid),
    /// No active agents exist in the project, or the task has no role: unassigned legacy claim.
    UnassignedLegacy,
    /// No matching available agent or capacity right now.
    NoCapacity,
}

impl AgentAssignment {
    /// Returns `(agent_id, temporary_agent_id)` for the `runs` insert.
    #[must_use]
    pub(crate) fn columns(self) -> Option<(Option<Uuid>, Option<Uuid>)> {
        match self {
            Self::Permanent(agent_id) => Some((Some(agent_id), None)),
            Self::Temporary(temporary_agent_id) => Some((None, Some(temporary_agent_id))),
            Self::UnassignedLegacy => Some((None, None)),
            Self::NoCapacity => None,
        }
    }
}

/// Selects the deterministic run-to-agent assignment under a per-project advisory lock.
///
/// Capacity rules:
/// - Roleless tasks are unassigned and ungated (legacy behavior) but their active runs still
///   count as project-wide capacity consumers for role tasks.
/// - Projects with zero active permanent + active temporary agents allow legacy unassigned claims
///   for role tasks as well.
/// - Project-wide total active runs (including legacy/unassigned rows) must stay below the total
///   active agent count.
/// - Role tasks additionally require role-level capacity (active agents matching role/team >
///   active runs for tasks of that role/team).
/// - Candidate order is deterministic: matching permanent agents first, then temporary boost
///   agents. Prefer a team match and explicit model, then stable desk order. Agents with an
///   active run are skipped (also enforced by partial unique indexes on `runs`).
///
/// # Errors
///
/// Returns database errors surfaced as internal queue errors.
#[allow(clippy::too_many_lines)]
pub(crate) async fn assign_agent_for_task_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    now: OffsetDateTime,
) -> Result<AgentAssignment, QueueError> {
    let Some(role_key) = task
        .role_key
        .as_deref()
        .map(str::trim)
        .filter(|role| !role.is_empty())
    else {
        return Ok(AgentAssignment::UnassignedLegacy);
    };

    let lock_key = format!("atrium-agent-capacity:{}", task.project_id);
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(&lock_key)
        .execute(tx.as_mut())
        .await?;

    let totals = sqlx::query(
        "SELECT \
            (SELECT count(*)::bigint FROM agent_instances a \
              WHERE a.project_id = $1 AND a.status = 'active') AS permanent_total, \
            (SELECT count(*)::bigint FROM temporary_agent_boost_agents ta \
              JOIN temporary_agent_boosts b ON b.id = ta.boost_id \
              WHERE ta.project_id = $1 AND ta.status = 'active' AND b.status = 'active' \
                AND (b.mode = 'taskset' \
                     OR (b.expires_at IS NOT NULL AND b.expires_at > $2))) AS temporary_total, \
            (SELECT count(*)::bigint FROM runs r \
              JOIN tasks rt ON rt.id = r.task_id \
              WHERE rt.project_id = $1 AND rt.deleted_at IS NULL \
                AND r.design_agent_released_at IS NULL AND r.status IN ('starting', 'running', 'waiting_for_approval')) AS total_used",
    )
    .bind(task.project_id)
    .bind(now)
    .fetch_one(tx.as_mut())
    .await?;
    let permanent_total: i64 = totals.try_get("permanent_total")?;
    let temporary_total: i64 = totals.try_get("temporary_total")?;
    let total_used: i64 = totals.try_get("total_used")?;
    let total_capacity = permanent_total
        .max(0)
        .saturating_add(temporary_total.max(0));
    if total_capacity == 0 {
        return Ok(AgentAssignment::UnassignedLegacy);
    }
    if total_used.max(0) >= total_capacity {
        return Ok(AgentAssignment::NoCapacity);
    }

    let role_counts = sqlx::query(
        "SELECT \
            (SELECT count(*)::bigint FROM agent_instances a \
              LEFT JOIN roles ar ON ar.id = a.role_id \
              WHERE a.project_id = $1 AND a.status = 'active' \
                AND COALESCE(a.role_key, ar.key) = $3 \
                AND ($4::uuid IS NULL OR a.team_id IS NULL OR a.team_id = $4)) \
              AS permanent_role, \
            (SELECT count(*)::bigint FROM temporary_agent_boost_agents ta \
              JOIN temporary_agent_boosts b ON b.id = ta.boost_id \
              WHERE ta.project_id = $1 AND ta.status = 'active' AND b.status = 'active' \
                AND (b.mode = 'taskset' \
                     OR (b.expires_at IS NOT NULL AND b.expires_at > $2)) \
                AND ta.role_key = $3 \
                AND ($4::uuid IS NULL OR b.team_id IS NULL OR b.team_id = $4)) \
              AS temporary_role, \
            (SELECT count(*)::bigint FROM runs r \
              JOIN tasks rt ON rt.id = r.task_id \
              WHERE rt.project_id = $1 AND rt.deleted_at IS NULL \
                AND r.design_agent_released_at IS NULL AND r.status IN ('starting', 'running', 'waiting_for_approval') \
                AND rt.role_key = $3 \
                AND ($4::uuid IS NULL OR COALESCE(r.agent_team_id, rt.team_id) IS NULL OR COALESCE(r.agent_team_id, rt.team_id) = $4)) \
              AS role_used",
    )
    .bind(task.project_id)
    .bind(now)
    .bind(role_key)
    .bind(task.team_id)
    .fetch_one(tx.as_mut())
    .await?;
    let permanent_role: i64 = role_counts.try_get("permanent_role")?;
    let temporary_role: i64 = role_counts.try_get("temporary_role")?;
    let role_used: i64 = role_counts.try_get("role_used")?;
    let role_capacity = permanent_role.max(0).saturating_add(temporary_role.max(0));
    if role_capacity == 0 || role_used.max(0) >= role_capacity {
        return Ok(AgentAssignment::NoCapacity);
    }

    let permanent_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT a.id FROM agent_instances a \
         LEFT JOIN roles ar ON ar.id = a.role_id \
         WHERE a.project_id = $1 AND a.status = 'active' \
           AND COALESCE(a.role_key, ar.key) = $2 \
           AND ($3::uuid IS NULL OR a.team_id IS NULL OR a.team_id = $3) \
           AND NOT EXISTS ( \
               SELECT 1 FROM runs r \
               WHERE r.agent_id = a.id \
                 AND r.design_agent_released_at IS NULL AND r.status IN ('starting', 'running', 'waiting_for_approval') \
           ) \
         ORDER BY (a.team_id IS NOT DISTINCT FROM $3) DESC, \
                  (a.model IS NOT NULL AND btrim(a.model) <> '') DESC, \
                  a.system_managed DESC, a.desk_index ASC NULLS LAST, a.created_at ASC, a.id ASC \
         LIMIT 1",
    )
    .bind(task.project_id)
    .bind(role_key)
    .bind(task.team_id)
    .fetch_optional(tx.as_mut())
    .await?;
    if let Some(agent_id) = permanent_id {
        return Ok(AgentAssignment::Permanent(agent_id));
    }

    let temporary_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT ta.id FROM temporary_agent_boost_agents ta \
         JOIN temporary_agent_boosts b ON b.id = ta.boost_id \
         WHERE ta.project_id = $1 AND ta.status = 'active' AND b.status = 'active' \
           AND (b.mode = 'taskset' \
                OR (b.expires_at IS NOT NULL AND b.expires_at > $2)) \
           AND ta.role_key = $3 \
           AND ($4::uuid IS NULL OR b.team_id IS NULL OR b.team_id = $4) \
           AND NOT EXISTS ( \
               SELECT 1 FROM runs r \
               WHERE r.temporary_agent_id = ta.id \
                 AND r.design_agent_released_at IS NULL AND r.status IN ('starting', 'running', 'waiting_for_approval') \
           ) \
         ORDER BY (b.team_id IS NOT DISTINCT FROM $4) DESC, ta.created_at ASC, ta.id ASC \
         LIMIT 1",
    )
    .bind(task.project_id)
    .bind(now)
    .bind(role_key)
    .bind(task.team_id)
    .fetch_optional(tx.as_mut())
    .await?;
    if let Some(temporary_agent_id) = temporary_id {
        return Ok(AgentAssignment::Temporary(temporary_agent_id));
    }
    Ok(AgentAssignment::NoCapacity)
}

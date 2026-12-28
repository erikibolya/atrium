//! AT-S05 optional bounded escalation policy persistence and decision integration.
//!
//! The project policy lives in `projects.settings.escalation` and defaults to disabled. When
//! enabled, a single durable `task_escalations` row records the one allowed transition per task
//! (reason, new failure hypothesis, approved stronger model and estimated cost). The triggering
//! failed run and the next escalated run both expose that context on the run read model, while
//! actual usage continues to be persisted through the existing run usage/spend ledger fields.

use atrium_core::budget::{
    BudgetSpendSnapshot, SpendAmount, UnknownCostPolicy, evaluate_budget_gate,
};
use atrium_core::{
    EscalationDecision, EscalationInput, EscalationPolicy, EscalationSkipReason, FailureClass,
    FailureReason, evaluate_escalation,
};
use serde_json::{Value, json};
use sqlx::types::Json;
use sqlx::{Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::budgets::ledger::{active_reserved_in_conn, sum_spend_in_conn};
use crate::budgets::limits::fetch_limits_in_conn;
use crate::queue::{
    QueueActor, QueueConfig, QueueError, RunRecord, TaskRecord, load_run_in_tx, record_audit_in_tx,
};
use crate::runs::evidence::{append_run_event_in_tx, redact_bounded};

/// Loads the optional project escalation policy, failing closed to disabled when malformed.
///
/// # Errors
///
/// Returns database errors when the project settings row cannot be read.
pub async fn load_project_escalation_policy_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> Result<EscalationPolicy, QueueError> {
    let settings: Option<Json<Value>> =
        sqlx::query_scalar("SELECT settings FROM projects WHERE id = $1")
            .bind(project_id)
            .fetch_optional(tx.as_mut())
            .await?;
    let Some(Json(settings)) = settings else {
        return Ok(EscalationPolicy::default());
    };
    let Ok(policy) = EscalationPolicy::from_settings(&settings) else {
        return Ok(EscalationPolicy::default());
    };
    let models_valid = policy.model.as_deref().is_none_or(|model| {
        atrium_contracts::model_defaults::valid_model_reference(model).is_some()
    }) && policy
        .approved_models
        .iter()
        .all(|model| atrium_contracts::model_defaults::valid_model_reference(model).is_some());
    if models_valid {
        Ok(policy)
    } else {
        Ok(EscalationPolicy::default())
    }
}

/// Returns remaining cost budget across all bounded scopes, or `None` when every scope is
/// unlimited in both cost and tokens. Includes the just-failed run's reported usage unless it is
/// already in the ledger so the escalation decision cannot overspend a newly exceeded limit.
///
/// A bounded token limit with zero headroom (exhausted or exceeded) yields `Some(0)` regardless of
/// monetary headroom: the escalation policy only carries a monetary estimate, so it cannot prove a
/// token-bounded stronger attempt fits and must fail closed with `budget_insufficient`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) async fn remaining_budget_micros_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
    run: &RunRecord,
    now: OffsetDateTime,
) -> Result<Option<u64>, QueueError> {
    let limits_record = fetch_limits_in_conn(tx.as_mut(), project_id)
        .await
        .map_err(QueueError::from)?;
    let limits = limits_record.limits_for_task(Some(task_id));
    if limits.project.is_unlimited() && limits.daily.is_unlimited() && limits.task.is_unlimited() {
        return Ok(None);
    }

    let bucket_date = crate::budgets::error::utc_date_of(now);
    let mut totals = sum_spend_in_conn(tx.as_mut(), project_id, Some(task_id), bucket_date)
        .await
        .map_err(QueueError::from)?;

    let attempt = i64::from(run.attempt_number);
    let already_recorded: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM spend_ledger WHERE run_id = $1 AND attempt = $2)",
    )
    .bind(run.id)
    .bind(attempt)
    .fetch_one(tx.as_mut())
    .await?;
    if !already_recorded {
        let run_cost_micros = run
            .cost_usd
            .filter(|value| value.is_finite() && *value >= 0.0)
            .map_or(0, |value| (value * 1_000_000.0).round() as u64);
        let tokens_in = u64::try_from(run.tokens_in.unwrap_or(0).max(0)).unwrap_or(0);
        let tokens_out = u64::try_from(run.tokens_out.unwrap_or(0).max(0)).unwrap_or(0);
        let current = SpendAmount::new(run_cost_micros, tokens_in, tokens_out);
        totals.project = totals.project.saturating_add(current);
        totals.daily = totals.daily.saturating_add(current);
        totals.task = totals.task.saturating_add(current);
    }

    let mut project_reserved = active_reserved_in_conn(tx.as_mut(), project_id, None, now)
        .await
        .map_err(QueueError::from)?;
    let mut task_reserved = active_reserved_in_conn(tx.as_mut(), project_id, Some(task_id), now)
        .await
        .map_err(QueueError::from)?;
    // The policy estimates this retry, which S02 has already admitted. Replace
    // its monetary estimate only; all token and other reservations remain counted.
    if let Some((_, reserved)) =
        crate::budgets::ai::pending_run_reservation_in_tx(tx, project_id, task_id, now).await?
    {
        project_reserved.cost_micros = project_reserved.cost_micros.saturating_sub(reserved);
        task_reserved.cost_micros = task_reserved.cost_micros.saturating_sub(reserved);
    }
    let spend = BudgetSpendSnapshot {
        project_total: totals.project,
        daily: totals.daily,
        task_total: totals.task,
        in_flight_reservation: project_reserved,
        task_in_flight_reservation: Some(task_reserved),
        unknown_cost_entries: totals.unknown_cost_entries,
        unknown_token_entries: totals.unknown_token_entries,
    };
    let now_unix_millis = i64::try_from(now.unix_timestamp_nanos() / 1_000_000).unwrap_or(i64::MAX);
    let evaluation = evaluate_budget_gate(
        now_unix_millis,
        &limits,
        &spend,
        UnknownCostPolicy::AllowWithWarning,
    );
    let token_limit_exhausted = [
        evaluation.remaining.project_tokens,
        evaluation.remaining.daily_tokens,
        evaluation.remaining.task_tokens,
    ]
    .into_iter()
    .flatten()
    .any(|headroom| headroom == 0);
    if token_limit_exhausted {
        return Ok(Some(0));
    }
    let mut remaining: Option<u64> = None;
    for headroom in [
        evaluation.remaining.project_micros,
        evaluation.remaining.daily_micros,
        evaluation.remaining.task_micros,
    ]
    .into_iter()
    .flatten()
    {
        remaining = Some(remaining.map_or(headroom, |current| current.min(headroom)));
    }
    Ok(remaining)
}

/// Shared claim and escalation routing: task, implementation role and reviewer tags.
pub(crate) const TASK_WORKER_TAGS: &str = concat!(
    "NOT EXISTS (",
    "  SELECT 1 FROM unnest(",
    "    COALESCE(t.required_capabilities, '{}'::text[])",
    "    || COALESCE((SELECT r.required_capabilities FROM roles r ",
    "      LEFT JOIN teams rt ON rt.id = r.team_id ",
    "      WHERE r.project_id = t.project_id AND r.key = t.role_key AND r.status = 'active' ",
    "        AND (r.team_id = t.team_id OR r.team_id IS NULL OR rt.is_default) ",
    "      ORDER BY CASE WHEN r.team_id = t.team_id THEN 0 WHEN r.team_id IS NULL THEN 1 ELSE 2 END, ",
    "               r.id ASC LIMIT 1), '{}'::text[])",
    "    || COALESCE((SELECT r.required_capabilities FROM roles r ",
    "      LEFT JOIN teams rt ON rt.id = r.team_id ",
    "      WHERE r.project_id = t.project_id AND r.key = 'reviewer' AND r.status = 'active' ",
    "        AND (r.team_id = t.team_id OR r.team_id IS NULL OR rt.is_default) ",
    "      ORDER BY CASE WHEN r.team_id = t.team_id THEN 0 WHEN r.team_id IS NULL THEN 1 ELSE 2 END, ",
    "               r.id ASC LIMIT 1), '{}'::text[])",
    "  ) AS required(tag) WHERE NOT (required.tag = ANY(w.capability_tags))",
    ")"
);

/// `t` is the candidate task, `w` the worker, $3 the evaluation time and $4 the
/// exclusive heartbeat cutoff. One live token must cover both project and team.
pub(crate) const ELIGIBLE_WORKER: &str = "
    w.revoked_at IS NULL AND w.status IN ('idle', 'busy', 'degraded')
    AND NOT EXISTS (SELECT FROM active_worker_updates u WHERE u.worker_id=w.id)
    AND w.last_heartbeat_at > $4
    AND w.capabilities->'command_kinds' @> '[\"run_task\"]'::jsonb
    AND EXISTS (
        SELECT 1 FROM agent_tokens tok
        JOIN agent_token_projects tp ON tp.token_id = tok.id
        WHERE tok.worker_id = w.id AND tp.project_id = t.project_id
          AND tok.revoked_at IS NULL AND (tok.expires_at IS NULL OR tok.expires_at > $3)
          AND tok.scopes && ARRAY['worker:claim','worker:*']::text[]
          AND (NOT EXISTS (SELECT 1 FROM agent_token_teams a WHERE a.token_id = tok.id)
               OR EXISTS (SELECT 1 FROM agent_token_teams a
                          WHERE a.token_id = tok.id AND a.team_id = t.team_id)))";

/// Evaluate each worker independently. A duplicated token cannot create a slot,
/// and an overcommitted worker cannot hide another worker's free capacity.
async fn model_capacity_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task_id: Uuid,
    model: &str,
    worker_id: Option<Uuid>,
    now: OffsetDateTime,
    queue: &QueueConfig,
) -> Result<(bool, bool), QueueError> {
    let sql = format!(
        "SELECT count(*) > 0, COALESCE(bool_or(
            LEAST(w.capacity_slots, w.capacity_override) >
            (SELECT count(*) FROM worker_commands wc WHERE wc.worker_id=w.id
             AND wc.status IN ('claimed','running')
             AND command_lease_deadline(wc.lease_expires_at, wc.lease_renewed_at,
                 CASE WHEN wc.kind='capture.chat' THEN $7::interval ELSE $6::interval END) > $3)
        ), false)
        FROM tasks t CROSS JOIN workers w
        WHERE t.id=$1 AND ($5::uuid IS NULL OR w.id=$5)
        AND {ELIGIBLE_WORKER} AND {TASK_WORKER_TAGS}
        AND w.capabilities->'opencode'->'models' @> jsonb_build_array($2::text)"
    );
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(task_id)
        .bind(model)
        .bind(now)
        .bind(now.checked_sub(queue.worker_offline_after).unwrap_or(now))
        .bind(worker_id)
        .bind(queue.lease_ttl)
        .bind(crate::queue::DEFAULT_LEASE_TTL)
        .fetch_one(tx.as_mut())
        .await?)
}

/// Loads previously persisted substantive failure hypotheses for a task other than the current
/// decision.
///
/// Escalation novelty must survive restarts and non-consecutive repeats (for example A, B, A), so
/// it is checked against the persisted failure feedback text rather than only the current
/// consecutive streak. Hypotheses are derived from substantive feedback evidence with the shared
/// eligibility rule and are deliberately separate from `feedback_signature`: generic
/// boilerplate or the review gate's fingerprint can never satisfy or block novelty.
async fn persisted_hypotheses_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task_id: Uuid,
    current_decision_id: Uuid,
) -> Result<Vec<String>, QueueError> {
    let rows: Vec<Option<String>> = sqlx::query_scalar(
        "SELECT feedback FROM review_decisions \
         WHERE task_id = $1 AND id <> $2 AND feedback IS NOT NULL \
         ORDER BY created_at DESC, id DESC",
    )
    .bind(task_id)
    .bind(current_decision_id)
    .fetch_all(tx.as_mut())
    .await?;
    let mut hypotheses = Vec::new();
    for feedback in rows.into_iter().flatten() {
        if let Some(hypothesis) = atrium_core::normalize_escalation_hypothesis(&feedback)
            && !hypotheses.contains(&hypothesis)
        {
            hypotheses.push(hypothesis);
        }
    }
    Ok(hypotheses)
}

/// Durable pending escalation loaded for dispatch-time revalidation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PendingEscalation {
    /// Only the automatic retry of this exact revision may consume the override.
    pub same_retry: bool,
    /// Persisted escalation id.
    pub id: Uuid,
    /// Stable reason label recorded when the escalation was accepted.
    pub reason: String,
    /// Failure reason label that triggered the escalation.
    pub failure_reason: String,
    /// New hypothesis/signature that justified the escalation.
    pub hypothesis: String,
    /// Approved stronger model selected for the next attempt.
    pub to_model: String,
    /// Estimated cost in micro-units recorded at escalation time.
    pub estimated_cost_micros: u64,
    /// Run that triggered the escalation.
    pub trigger_run_id: Uuid,
}

/// Lock and revalidate the pending override before checking the two actual phase models.
/// The caller binds the adjusted cost only on a successful claim.
pub(crate) async fn dispatch_target_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    command_id: Uuid,
    context: &crate::queue::ClaimContext,
    base_model: Option<&str>,
    queue: &QueueConfig,
) -> Result<Option<PendingEscalation>, QueueError> {
    let Some(row) = sqlx::query(
        "SELECT id, reason, failure_reason, hypothesis, to_model, \
         estimated_cost_micros, trigger_run_id, retry_command_id, retry_revision \
         FROM task_escalations \
         WHERE task_id = $1 AND escalated_run_id IS NULL AND invalidated_at IS NULL \
         FOR UPDATE",
    )
    .bind(task.id)
    .fetch_optional(tx.as_mut())
    .await?
    else {
        return Ok(None);
    };
    let retry_command_id: Uuid = row.try_get("retry_command_id")?;
    let mut pending = PendingEscalation {
        same_retry: retry_command_id == command_id
            && u64::try_from(row.try_get::<i64, _>("retry_revision")?).ok() == Some(task.revision),
        id: row.try_get("id")?,
        reason: row.try_get("reason")?,
        failure_reason: row.try_get("failure_reason")?,
        hypothesis: row.try_get("hypothesis")?,
        to_model: row.try_get("to_model")?,
        estimated_cost_micros: u64::try_from(row.try_get::<i64, _>("estimated_cost_micros")?)
            .map_err(|_| QueueError::CorruptRow("escalation cost"))?,
        trigger_run_id: row.try_get("trigger_run_id")?,
    };
    if let Some(reason) = revalidate_pending_escalation_in_tx(
        tx,
        task,
        context.worker_id,
        base_model,
        &mut pending,
        context.now,
        queue,
    )
    .await?
    {
        if !invalidate_pending_escalation_in_tx(
            tx,
            task.project_id,
            task.id,
            retry_command_id,
            reason,
            QueueActor::Worker(context.worker_id),
            context.now,
        )
        .await?
        {
            return Err(QueueError::Internal("escalation invalidation race"));
        }
        return Ok(None);
    }
    Ok(Some(pending))
}

/// Revalidates a pending escalation immediately before a queued run is dispatched.
///
/// Returns `Ok(None)` when the escalation may still be applied; in that case the pending
/// escalation's `estimated_cost_micros` is refreshed to the amount actually reserved (the larger
/// of the recorded estimate and the current policy estimate). Otherwise returns the skip reason
/// and the caller must invalidate the pending transition and dispatch the run on the normal model.
///
/// # Errors
///
/// Returns database errors when policy, worker availability/capacity, budget or the trigger run
/// cannot be read; an internal error rolls back the claim transaction.
#[allow(clippy::too_many_lines)]
pub(crate) async fn revalidate_pending_escalation_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    worker_id: Uuid,
    base_model: Option<&str>,
    escalation: &mut PendingEscalation,
    now: OffsetDateTime,
    queue: &QueueConfig,
) -> Result<Option<EscalationSkipReason>, QueueError> {
    let (project_id, task_id) = (task.project_id, task.id);
    if !escalation.same_retry {
        return Ok(Some(EscalationSkipReason::RetryLimitExhausted));
    }
    // Serialize dispatch revalidation with concurrent project policy updates such as approval
    // revocation. Locking the project row before reading `settings` prevents a claim that is
    // waiting behind an uncommitted revocation from acting on the stale approved-model snapshot.
    // `FOR NO KEY UPDATE` still serializes competing escalation claims (and blocks policy/key
    // updates) without conflicting with the `FOR KEY SHARE` locks already taken on the project row
    // by foreign-key checks in the same claim transaction (event/audit inserts), which would
    // otherwise deadlock when two claims upgrade KEY SHARE to UPDATE concurrently.
    let locked_project: Option<i32> =
        sqlx::query_scalar("SELECT 1 FROM projects WHERE id = $1 FOR NO KEY UPDATE")
            .bind(project_id)
            .fetch_optional(tx.as_mut())
            .await?;
    if locked_project.is_none() {
        return Ok(Some(EscalationSkipReason::Disabled));
    }
    let policy = load_project_escalation_policy_in_tx(tx, project_id).await?;
    if !policy.enabled {
        return Ok(Some(EscalationSkipReason::Disabled));
    }
    if policy.approved_target_model() != Some(escalation.to_model.as_str()) {
        return Ok(Some(EscalationSkipReason::ModelUnavailable));
    }
    if base_model == Some(escalation.to_model.as_str()) {
        return Ok(Some(EscalationSkipReason::ModelUnavailable));
    }
    // The claiming worker itself must be project-eligible and advertise the stronger model, not
    // merely coexist with another worker that can run it.
    let (available, capacity) = model_capacity_in_tx(
        tx,
        task_id,
        &escalation.to_model,
        Some(worker_id),
        now,
        queue,
    )
    .await?;
    if !available {
        return Ok(Some(EscalationSkipReason::ModelUnavailable));
    }
    if !capacity {
        return Ok(Some(EscalationSkipReason::CapacityUnavailable));
    }
    let trigger_run = load_run_in_tx(tx, escalation.trigger_run_id)
        .await?
        .ok_or(QueueError::CorruptRow("escalation trigger run"))?;
    // A zeroed or removed estimate in the current policy fails closed instead of bypassing the
    // budget guard. The recorded estimate is still used as a floor so lowering the configured
    // estimate after recording cannot cheapen the revalidated escalation.
    if policy.estimated_cost_micros == 0 {
        return Ok(Some(EscalationSkipReason::BudgetInsufficient));
    }
    let Some((_, base_cost)) =
        crate::budgets::ai::pending_run_reservation_in_tx(tx, project_id, task_id, now).await?
    else {
        return Ok(Some(EscalationSkipReason::BudgetInsufficient));
    };
    let required_cost = escalation
        .estimated_cost_micros
        .max(policy.estimated_cost_micros)
        .max(base_cost);
    if let Some(remaining) =
        remaining_budget_micros_in_tx(tx, project_id, task_id, &trigger_run, now).await?
        && remaining < required_cost
    {
        return Ok(Some(EscalationSkipReason::BudgetInsufficient));
    }
    // Leave the locked reservation unchanged until the claim binds it to a run.
    escalation.estimated_cost_micros = required_cost;
    Ok(None)
}

async fn advance_revision(
    tx: &mut Transaction<'_, Postgres>,
    run_id: Uuid,
    now: OffsetDateTime,
) -> Result<u64, QueueError> {
    let revision: i64 = sqlx::query_scalar(
        "UPDATE runs SET revision=revision+1, updated_at=$2 WHERE id=$1 RETURNING revision",
    )
    .bind(run_id)
    .bind(now)
    .fetch_one(tx.as_mut())
    .await?;
    u64::try_from(revision).map_err(|_| QueueError::CorruptRow("escalation revision"))
}

/// Invalidate only the override owned by this command, including when a
/// budget decision cancels the command before model selection. Return false
/// if this retry had no outstanding override.
///
/// The durable `task_escalations` row stays (so the one-transition-per-task invariant remains) and
/// later attempts return to the normal model.
///
/// # Errors
///
/// Returns database/event persistence errors; an error rolls back the claim transaction.
pub(crate) async fn invalidate_pending_escalation_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
    retry_command_id: Uuid,
    reason: EscalationSkipReason,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<bool, QueueError> {
    let Some(row) = sqlx::query(
        "UPDATE task_escalations SET invalidated_at = $2, invalidation_reason = $3 \
         WHERE task_id = $1 AND project_id=$4 AND retry_command_id=$5 \
           AND escalated_run_id IS NULL AND invalidated_at IS NULL \
         RETURNING id, trigger_run_id, failure_reason, to_model",
    )
    .bind(task_id)
    .bind(now)
    .bind(reason.as_str())
    .bind(project_id)
    .bind(retry_command_id)
    .fetch_optional(tx.as_mut())
    .await?
    else {
        return Ok(false);
    };
    let trigger_run = load_run_in_tx(tx, row.try_get("trigger_run_id")?)
        .await?
        .ok_or(QueueError::CorruptRow("escalation trigger run"))?;
    let revision = advance_revision(tx, trigger_run.id, now).await?;
    append_run_event_in_tx(
        tx,
        project_id,
        task_id,
        trigger_run.id,
        trigger_run.worker_id,
        "run.escalation_skipped",
        json!({
            "reason": reason.as_str(),
            "failure_reason": row.try_get::<&str,_>("failure_reason")?,
            "policy": "enabled",
            "phase": "dispatch_revalidation",
            "escalation_id": row.try_get::<Uuid,_>("id")?,
            "model": row.try_get::<&str,_>("to_model")?,
        }),
        actor,
        now,
        Some(revision),
    )
    .await?;
    Ok(true)
}

/// Resolves the implementation model that the failed/next normal attempt actually uses.
///
/// A valid model reported by the worker runtime is authoritative for the failed attempt;
/// otherwise the same inheritance order as dispatch payload construction is resolved from the
/// database (`agent_instances` -> team role -> project role -> instance role default). Returning
/// `None` means no layer configured a model (custom role with a worker runtime default), in which
/// case only the worker-reported model can prove the escalation target is identical.
async fn current_implementation_model_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
    agent_id: Option<Uuid>,
    reported_model: Option<&str>,
) -> Result<Option<String>, QueueError> {
    if let Some(model) =
        reported_model.and_then(atrium_contracts::model_defaults::valid_model_reference)
    {
        return Ok(Some(model.to_owned()));
    }
    let task_row =
        sqlx::query("SELECT role_key, team_id FROM tasks WHERE id = $1 AND project_id = $2")
            .bind(task_id)
            .bind(project_id)
            .fetch_optional(tx.as_mut())
            .await?;
    let Some(task_row) = task_row else {
        return Ok(None);
    };
    let role_key: Option<String> = task_row.try_get("role_key")?;
    let team_id: Option<Uuid> = task_row.try_get("team_id")?;
    let role_key = role_key
        .map(|key| key.trim().to_owned())
        .filter(|key| !key.is_empty())
        .unwrap_or_else(|| atrium_core::roles::DEFAULT_TASK_ROLE_KEY.to_owned());

    // A temporary or legacy assignment has no permanent desk override. Never
    // look up some other desk by role: it may be busy or belong to another team.
    let agent_model: Option<String> =
        sqlx::query_scalar("SELECT model FROM agent_instances WHERE project_id=$1 AND id=$2")
            .bind(project_id)
            .bind(agent_id)
            .fetch_optional(tx.as_mut())
            .await?
            .flatten();
    let selection = crate::model_defaults::resolve_agent_model_in(
        tx.as_mut(),
        project_id,
        team_id,
        Some(&role_key),
        agent_model.as_deref(),
    )
    .await?;
    Ok(selection.full_reference())
}

/// Details of an escalation accepted and persisted for a task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedEscalation {
    /// Persisted escalation id.
    pub id: Uuid,
    /// Stable reason label.
    pub reason: String,
    /// Approved stronger model selected for the next attempt.
    pub model: String,
    /// New hypothesis/signature that justified the escalation.
    pub hypothesis: String,
    /// Estimated cost in micro-units.
    pub estimated_cost_micros: u64,
    /// Run that triggered the escalation.
    pub trigger_run_id: Uuid,
}

async fn record_skip_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    run: &RunRecord,
    failure_reason: FailureReason,
    reason: EscalationSkipReason,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let revision = advance_revision(tx, run.id, now).await?;
    append_run_event_in_tx(
        tx,
        task.project_id,
        task.id,
        run.id,
        run.worker_id,
        "run.escalation_skipped",
        json!({
            "reason": reason.as_str(),
            "failure_reason": failure_reason.as_str(),
            "policy": "enabled",
        }),
        actor,
        now,
        Some(revision),
    )
    .await
}

/// Evaluates the project's optional escalation policy after a task-attributable failure and, when
/// every guard passes, persists the single escalation transition and visible run context.
///
/// Callers must pass `retry_allowed = false` when attempt/review limits stopped the retry; the
/// function also refuses to act when a durable `task_escalations` row already exists so restarts
/// and races can never produce a second escalation for the same task.
///
/// # Errors
///
/// Returns database/event/audit persistence errors; an internal error rolls back the completion
/// transaction.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub async fn maybe_escalate_after_failure_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    run: &RunRecord,
    failure_reason: FailureReason,
    failure_class: FailureClass,
    hypothesis: Option<&str>,
    reported_model: Option<&str>,
    current_decision_id: Uuid,
    retry_allowed: bool,
    next_command_id: Option<Uuid>,
    actor: QueueActor,
    context: &crate::queue::CompletionContext,
) -> Result<Option<RecordedEscalation>, QueueError> {
    let now = context.recorded_at;
    let policy = load_project_escalation_policy_in_tx(tx, task.project_id).await?;
    if !policy.enabled {
        return Ok(None);
    }

    let already_escalated: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM task_escalations WHERE task_id = $1)")
            .bind(task.id)
            .fetch_one(tx.as_mut())
            .await?;
    // The rejection gate may have allowed retry but S02 blocked the task at
    // enqueue. Report the actual budget denial, not an exhausted review limit.
    if !already_escalated
        && next_command_id.is_none()
        && task.needs_attention_reason.as_deref() == Some("budget_exhausted")
    {
        record_skip_in_tx(
            tx,
            task,
            run,
            failure_reason,
            EscalationSkipReason::BudgetInsufficient,
            actor,
            now,
        )
        .await?;
        return Ok(None);
    }

    let hypothesis_text = hypothesis
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let repeated_history = persisted_hypotheses_in_tx(tx, task.id, current_decision_id).await?;
    let (model_available, capacity_available) = match policy.approved_target_model() {
        Some(model) => {
            model_capacity_in_tx(tx, task.id, model, None, now, &context.queue_config).await?
        }
        None => (false, false),
    };
    let remaining_budget_micros =
        remaining_budget_micros_in_tx(tx, task.project_id, task.id, run, now).await?;
    let current_model = current_implementation_model_in_tx(
        tx,
        task.project_id,
        task.id,
        run.agent_id,
        reported_model,
    )
    .await?;

    let input = EscalationInput {
        failure_class,
        hypothesis: hypothesis_text.as_deref(),
        previous_hypotheses: &repeated_history,
        retry_allowed,
        already_escalated,
        current_model: current_model.as_deref(),
        model_available,
        capacity_available,
        remaining_budget_micros,
    };
    let decision = evaluate_escalation(&policy, &input);
    let plan = match decision {
        EscalationDecision::Skip(reason) => {
            record_skip_in_tx(tx, task, run, failure_reason, reason, actor, now).await?;
            return Ok(None);
        }
        EscalationDecision::Escalate(plan) => plan,
    };

    let Some(next_command_id) = next_command_id else {
        record_skip_in_tx(
            tx,
            task,
            run,
            failure_reason,
            EscalationSkipReason::BudgetInsufficient,
            actor,
            now,
        )
        .await?;
        return Ok(None);
    };
    let escalation_id = Uuid::now_v7();
    let hypothesis = redact_bounded(&plan.hypothesis, 256);
    let model = redact_bounded(&plan.model, 256);
    let reason = redact_bounded(&plan.reason, 128);
    let failure_label = failure_reason.as_str();
    let cost_i64 = i64::try_from(plan.estimated_cost_micros)
        .map_err(|_| QueueError::Internal("escalation cost"))?;
    let inserted_id: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO task_escalations \
         (id, project_id, task_id, trigger_run_id, reason, failure_reason, hypothesis, \
          to_model, estimated_cost_micros, created_at, retry_command_id, retry_revision) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) \
         ON CONFLICT (task_id) DO NOTHING RETURNING id",
    )
    .bind(escalation_id)
    .bind(task.project_id)
    .bind(task.id)
    .bind(run.id)
    .bind(&reason)
    .bind(failure_label)
    .bind(&hypothesis)
    .bind(&model)
    .bind(cost_i64)
    .bind(now)
    .bind(next_command_id)
    .bind(i64::try_from(task.revision).map_err(|_| QueueError::CorruptRow("task revision"))?)
    .fetch_optional(tx.as_mut())
    .await?;

    let Some(escalation_id) = inserted_id else {
        record_skip_in_tx(
            tx,
            task,
            run,
            failure_reason,
            EscalationSkipReason::AlreadyEscalated,
            actor,
            now,
        )
        .await?;
        return Ok(None);
    };

    let new_revision: i64 = sqlx::query_scalar(
        "UPDATE runs SET escalation_reason = $2, escalation_failure_reason = $3, \
         escalation_hypothesis = $4, escalation_model = $5, \
         escalation_estimated_cost_micros = $6, escalation_trigger_run_id = $1, \
         revision = revision + 1, updated_at = $7 \
         WHERE id = $1 RETURNING revision",
    )
    .bind(run.id)
    .bind(&reason)
    .bind(failure_label)
    .bind(&hypothesis)
    .bind(&model)
    .bind(cost_i64)
    .bind(now)
    .fetch_one(tx.as_mut())
    .await?;
    let revision = u64::try_from(new_revision)
        .map_err(|_| QueueError::CorruptRow("run escalation revision"))?;

    let event_revision = Some(revision);
    append_run_event_in_tx(
        tx,
        task.project_id,
        task.id,
        run.id,
        run.worker_id,
        "run.escalated",
        json!({
            "escalation_id": escalation_id,
            "reason": reason,
            "failure_reason": failure_label,
            "hypothesis": hypothesis,
            "model": model,
            "estimated_cost_micros": plan.estimated_cost_micros,
            "trigger_run_id": run.id,
            "next_command_id": next_command_id,
            "task_status": task.status.as_str(),
        }),
        actor,
        now,
        event_revision,
    )
    .await?;

    record_audit_in_tx(
        tx,
        actor,
        "run.escalation_recorded",
        Some(task.project_id),
        "run",
        run.id,
        json!({
            "escalation_id": escalation_id,
            "task_id": task.id,
            "failure_reason": failure_label,
            "reason": reason,
            "model": model,
            "estimated_cost_micros": plan.estimated_cost_micros,
            "trigger_run_id": run.id,
            "next_command_id": next_command_id,
        }),
    )
    .await?;

    Ok(Some(RecordedEscalation {
        id: escalation_id,
        reason,
        model,
        hypothesis,
        estimated_cost_micros: plan.estimated_cost_micros,
        trigger_run_id: run.id,
    }))
}

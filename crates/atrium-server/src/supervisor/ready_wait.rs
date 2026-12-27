//! Deterministic supervisor check for long-waiting Ready work (AT-S04).
//!
//! The check reads Ready tasks, worker presence/capacity, project loop/schedule state, open budget
//! waits, dependency links and review occupancy at an explicit `now`, classifies each long-waiting
//! task through the pure [`atrium_core::ready_wait`] rules, and maintains at most one open durable
//! incident per project (`supervisor_ready_incidents`). It never enqueues commands, starts runs or
//! mutates task/queue state; only incident bookkeeping, append-only events and audit rows are
//! written for actionable incidents and their automatic resolution.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use atrium_contracts::ids::{ProjectId, TaskId};
use atrium_contracts::supervisor::{
    ReadyHoldReason, ReadyHoldView, ReadyWaitCause as WireCause, ReadyWaitIncidentStatus,
    ReadyWaitIncidentView, ReadyWaitResolution, ReadyWaitSeverity, ReadyWaitState as WireState,
    ReadyWaitView,
};
use atrium_core::ready_wait::{
    ReadyWaitCause, ReadyWaitEvaluation, ReadyWaitInput, ReadyWaitProjectState, ReadyWaitState,
    ReadyWaitTask, evaluate_ready_wait,
};
use atrium_core::redaction::{RedactionConfig, bound_text};
use serde_json::{Value, json};
use sqlx::types::Json;
use sqlx::{Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::queue::tx::{NewEvent, append_event_in_tx, record_audit_in_tx};
use crate::queue::{ProjectLoopState, QueueActor};
use crate::supervisor::config::SupervisorConfig;
use crate::supervisor::error::SupervisorError;

/// Same durable advisory lock key as the supervisor plan publisher (serializes incident checks).
pub(crate) const SUPERVISOR_READY_WAIT_LOCK_KEY: i64 = 7_301_041_091_701;
const MAX_INCIDENT_TASK_IDS: usize = 50;
const INCIDENT_TEXT_MAX_CHARS: usize = 1_000;

#[derive(Debug, Clone)]
struct IncidentRow {
    id: Uuid,
    project_id: Uuid,
    cause: ReadyWaitCause,
    status: ReadyWaitIncidentStatus,
    severity: ReadyWaitSeverity,
    ready_task_count: u32,
    oldest_ready_at: OffsetDateTime,
    oldest_wait_ms: u64,
    summary: String,
    explanation: String,
    recommendation: String,
    task_ids: Vec<Uuid>,
    opened_at: OffsetDateTime,
    last_observed_at: OffsetDateTime,
    resolved_at: Option<OffsetDateTime>,
    resolution: Option<ReadyWaitResolution>,
    revision: u64,
}

#[derive(Debug, Clone)]
struct ProjectContext {
    project_id: Uuid,
    status: String,
    loop_state: ReadyWaitProjectState,
    paused_by_schedule: bool,
    schedule_open: bool,
    base_capacity_setting: Option<u32>,
}

fn unix_millis(value: OffsetDateTime) -> i64 {
    i64::try_from(value.unix_timestamp_nanos() / 1_000_000).unwrap_or(i64::MAX)
}

fn datetime_from_millis(millis: i64) -> Result<OffsetDateTime, SupervisorError> {
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(millis) * 1_000_000)
        .map_err(|_| SupervisorError::Internal("timestamp out of range"))
}

fn parse_loop_state(raw: &str) -> ReadyWaitProjectState {
    match ProjectLoopState::parse(raw) {
        Some(ProjectLoopState::Paused) => ReadyWaitProjectState::Paused,
        Some(ProjectLoopState::Draining) => ReadyWaitProjectState::Draining,
        Some(ProjectLoopState::Active) => ReadyWaitProjectState::Active,
        Some(ProjectLoopState::Stopped) | None => ReadyWaitProjectState::Stopped,
    }
}

fn parse_wire_cause(cause: ReadyWaitCause) -> WireCause {
    match cause {
        ReadyWaitCause::WorkerUnavailable => WireCause::WorkerUnavailable,
        ReadyWaitCause::Capacity => WireCause::Capacity,
        ReadyWaitCause::Dependencies => WireCause::Dependencies,
        ReadyWaitCause::WorkingHours => WireCause::WorkingHours,
        ReadyWaitCause::Review => WireCause::Review,
        ReadyWaitCause::Budget => WireCause::Budget,
    }
}

fn parse_state(state: ReadyWaitState) -> WireState {
    match state {
        ReadyWaitState::Healthy => WireState::Healthy,
        ReadyWaitState::Waiting => WireState::Waiting,
        ReadyWaitState::Alert => WireState::Alert,
        ReadyWaitState::Suppressed => WireState::Suppressed,
    }
}

fn severity_for(cause: ReadyWaitCause) -> ReadyWaitSeverity {
    match cause {
        ReadyWaitCause::WorkerUnavailable => ReadyWaitSeverity::Critical,
        _ => ReadyWaitSeverity::Warning,
    }
}

fn sanitize_text(text: &str) -> String {
    let redacted = RedactionConfig::default()
        .with_max_chars(INCIDENT_TEXT_MAX_CHARS)
        .redact_text(text);
    bound_text(&redacted, INCIDENT_TEXT_MAX_CHARS)
}

fn task_ids_json(task_ids: &[Uuid]) -> Value {
    Value::Array(
        task_ids
            .iter()
            .map(|id| Value::String(id.to_string()))
            .collect(),
    )
}

fn parse_task_ids(value: &Value) -> Vec<Uuid> {
    value.as_array().map_or_else(Vec::new, |items| {
        items
            .iter()
            .filter_map(Value::as_str)
            .filter_map(|raw| Uuid::parse_str(raw).ok())
            .collect()
    })
}

fn map_incident_row(row: &sqlx::postgres::PgRow) -> Result<IncidentRow, SupervisorError> {
    let cause_raw: String = row.try_get("cause")?;
    let cause = ReadyWaitCause::parse(&cause_raw).ok_or(SupervisorError::CorruptRow)?;
    let status_raw: String = row.try_get("status")?;
    let status = match status_raw.as_str() {
        "open" => ReadyWaitIncidentStatus::Open,
        "resolved" => ReadyWaitIncidentStatus::Resolved,
        _ => return Err(SupervisorError::CorruptRow),
    };
    let severity_raw: String = row.try_get("severity")?;
    let severity = match severity_raw.as_str() {
        "warning" => ReadyWaitSeverity::Warning,
        "critical" => ReadyWaitSeverity::Critical,
        _ => return Err(SupervisorError::CorruptRow),
    };
    let resolution_raw: Option<String> = row.try_get("resolution")?;
    let resolution = match resolution_raw.as_deref() {
        None => None,
        Some("picked_up") => Some(ReadyWaitResolution::PickedUp),
        Some("legitimate_wait") => Some(ReadyWaitResolution::LegitimateWait),
        Some("cleared") => Some(ReadyWaitResolution::Cleared),
        Some(_) => return Err(SupervisorError::CorruptRow),
    };
    let ready_task_count: i32 = row.try_get("ready_task_count")?;
    let oldest_wait_ms: i64 = row.try_get("oldest_wait_ms")?;
    let task_ids_json: Json<Value> = row.try_get("task_ids")?;
    Ok(IncidentRow {
        id: row.try_get("id")?,
        project_id: row.try_get("project_id")?,
        cause,
        status,
        severity,
        ready_task_count: u32::try_from(ready_task_count.max(0)).unwrap_or(0),
        oldest_ready_at: row.try_get("oldest_ready_at")?,
        oldest_wait_ms: u64::try_from(oldest_wait_ms.max(0)).unwrap_or(0),
        summary: row.try_get("summary")?,
        explanation: row.try_get("explanation")?,
        recommendation: row.try_get("recommendation")?,
        task_ids: parse_task_ids(&task_ids_json.0),
        opened_at: row.try_get("opened_at")?,
        last_observed_at: row.try_get("last_observed_at")?,
        resolved_at: row.try_get("resolved_at")?,
        resolution,
        revision: u64::try_from(row.try_get::<i64, _>("revision")?.max(1)).unwrap_or(1),
    })
}

fn incident_to_view(row: &IncidentRow) -> Result<ReadyWaitIncidentView, SupervisorError> {
    let timestamp = |value: OffsetDateTime| {
        let millis = unix_millis(value);
        atrium_contracts::time::Timestamp::from_unix_millis(millis)
            .map_err(|_| SupervisorError::Internal("incident timestamp out of range"))
    };
    Ok(ReadyWaitIncidentView {
        id: row.id.to_string(),
        project_id: ProjectId::from_uuid(row.project_id),
        cause: parse_wire_cause(row.cause),
        status: row.status,
        severity: row.severity,
        ready_task_count: row.ready_task_count,
        oldest_ready_at: timestamp(row.oldest_ready_at)?,
        oldest_wait_ms: row.oldest_wait_ms,
        summary: row.summary.clone(),
        explanation: row.explanation.clone(),
        recommendation: row.recommendation.clone(),
        task_ids: row
            .task_ids
            .iter()
            .map(|id| TaskId::from_uuid(*id))
            .collect(),
        opened_at: timestamp(row.opened_at)?,
        last_observed_at: timestamp(row.last_observed_at)?,
        resolved_at: row.resolved_at.map(timestamp).transpose()?,
        resolution: row.resolution,
    })
}

const INCIDENT_COLUMNS: &str = "id, project_id, cause, status, severity, ready_task_count, \
    oldest_ready_at, oldest_wait_ms, summary, explanation, recommendation, task_ids, opened_at, \
    last_observed_at, resolved_at, resolution, revision";

async fn load_open_incident_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> Result<Option<IncidentRow>, SupervisorError> {
    let sql = format!(
        "SELECT {INCIDENT_COLUMNS} FROM supervisor_ready_incidents \
         WHERE project_id = $1 AND status = 'open' FOR UPDATE"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await?;
    row.as_ref().map(map_incident_row).transpose()
}

async fn load_open_incident_readonly_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> Result<Option<IncidentRow>, SupervisorError> {
    let sql = format!(
        "SELECT {INCIDENT_COLUMNS} FROM supervisor_ready_incidents \
         WHERE project_id = $1 AND status = 'open'"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await?;
    row.as_ref().map(map_incident_row).transpose()
}

async fn load_recent_incidents_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    limit: i64,
) -> Result<Vec<IncidentRow>, SupervisorError> {
    let sql = format!(
        "SELECT {INCIDENT_COLUMNS} FROM supervisor_ready_incidents \
         WHERE project_id = $1 ORDER BY opened_at DESC, id DESC LIMIT $2"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(limit)
        .fetch_all(tx.as_mut())
        .await?;
    rows.iter().map(map_incident_row).collect()
}

async fn load_project_context_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    now: OffsetDateTime,
) -> Result<Option<ProjectContext>, SupervisorError> {
    let row = sqlx::query(
        "SELECT p.id, p.status, p.settings, \
                CASE WHEN pl.deadline_at <= $2 THEN 'stopped' ELSE COALESCE(pl.state, 'active') END AS loop_state, \
                COALESCE(pl.paused_by_schedule, false) AS paused_by_schedule, \
                CASE WHEN COALESCE(ps.enabled, false) \
                     THEN atrium_schedule_open(ps.timezone, ps.windows, ps.manual_override_until, $2) \
                     ELSE true END AS schedule_open \
         FROM projects p \
         LEFT JOIN project_loops pl ON pl.project_id = p.id \
         LEFT JOIN project_schedules ps ON ps.project_id = p.id \
         WHERE p.id = $1 AND p.deleted_at IS NULL",
    )
    .bind(project_id)
    .bind(now)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let settings: Json<Value> = row.try_get("settings")?;
    let base_capacity_setting = settings
        .0
        .get("supervisor_base_slots")
        .or_else(|| settings.0.get("max_concurrent_runs"))
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| *value > 0);
    let loop_raw: String = row.try_get("loop_state")?;
    Ok(Some(ProjectContext {
        project_id: row.try_get("id")?,
        status: row.try_get("status")?,
        loop_state: parse_loop_state(&loop_raw),
        paused_by_schedule: row.try_get("paused_by_schedule")?,
        schedule_open: row.try_get("schedule_open")?,
        base_capacity_setting,
    }))
}

#[derive(Debug, Clone)]
struct BriefNodeLink {
    node_id: String,
    task_id: Uuid,
    open: bool,
}

/// Extracts dependency node ids referenced in the generated `Dependencies:` section appended to a
/// brief-converted task description. Only lines in the final dependency section are considered;
/// citation references and ordinary description text are ignored.
fn referenced_dependency_node_ids(description: &str) -> Vec<&str> {
    let Some(start) = description.rfind("Dependencies:") else {
        return Vec::new();
    };
    let section = &description[start + "Dependencies:".len()..];
    let mut node_ids = Vec::new();
    for line in section.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("<<<") {
            break;
        }
        let Some(item) = trimmed.strip_prefix("- ") else {
            continue;
        };
        if let Some(open) = item.rfind('(')
            && let Some(rest) = item[open + 1..].strip_suffix(')')
        {
            let node_id = rest.trim();
            if !node_id.is_empty() {
                node_ids.push(node_id);
            }
        }
    }
    node_ids
}

/// Resolves brief dependency links within the originating `(brief_id, revision)` of each Ready
/// task. Node ids are only unique per brief revision, so unrelated briefs or other revisions that
/// reuse the same node id must never masquerade as open dependencies.
fn has_open_brief_dependency(
    task_id: Uuid,
    description: &str,
    origins_by_task: &HashMap<Uuid, Vec<(Uuid, i64)>>,
    links_by_scope: &HashMap<(Uuid, i64), Vec<BriefNodeLink>>,
) -> bool {
    let Some(origins) = origins_by_task.get(&task_id) else {
        return false;
    };
    let referenced = referenced_dependency_node_ids(description);
    if referenced.is_empty() {
        return false;
    }
    origins.iter().any(|scope| {
        links_by_scope.get(scope).is_some_and(|links| {
            links.iter().any(|link| {
                link.open && link.task_id != task_id && referenced.contains(&link.node_id.as_str())
            })
        })
    })
}

/// The planner has already checked the candidate files in this transaction.
/// Standalone incident checks and read-only GETs must inspect their own snapshot.
#[derive(Clone, Copy)]
pub(super) enum Proof<'a> {
    Planned,
    Inspect(Option<&'a crate::artifacts::ArtifactStore>),
}

struct InputWait {
    design: bool,
    capture: bool,
}

impl InputWait {
    async fn load(
        tx: &mut Transaction<'_, Postgres>,
        row: &sqlx::postgres::PgRow,
        proof: Proof<'_>,
        project: Uuid,
        task: Uuid,
        now: OffsetDateTime,
    ) -> Result<Self, SupervisorError> {
        let mut wait = Self {
            design: row.try_get("held")?,
            capture: row.try_get("capture_held")?,
        };
        if let Proof::Inspect(store) = proof {
            if !wait.design
                && row
                    .try_get::<Option<Uuid>, _>("design_handoff_id")?
                    .is_some()
            {
                wait.design = crate::design::handoff::waiting(tx, store, task, now).await?;
            }
            if !wait.capture && row.try_get::<bool, _>("capture_required")? {
                wait.capture =
                    crate::queue::evidence::capture_waiting(tx, store, project, task, now).await?;
            }
        }
        Ok(wait)
    }
}

async fn load_ready_tasks_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    proof: Proof<'_>,
    now: OffsetDateTime,
) -> Result<Vec<(ReadyWaitTask, InputWait)>, SupervisorError> {
    let rows = sqlx::query(
        "SELECT t.id, t.description, t.created_at, t.design_handoff_id, \
                EXISTS(SELECT FROM design_implementation_holds h WHERE h.task_id=t.id) AS held, \
                EXISTS(SELECT FROM capture_evidence_holds h WHERE h.task_id=t.id) AS capture_held, \
                EXISTS(SELECT FROM task_capture_inputs i WHERE i.task_id=t.id) AS capture_required, \
                COALESCE(( \
                    SELECT max(e.occurred_at) FROM events e \
                    WHERE e.task_id = t.id AND e.type = 'task.status_changed' \
                      AND e.payload->>'to_status' = 'ready' \
                ), t.created_at) AS ready_since, \
                EXISTS( \
                    SELECT 1 FROM budget_waits bw \
                    WHERE bw.task_id = t.id AND bw.cleared_at IS NULL \
                ) AS has_budget_wait, \
                (EXISTS( \
                    SELECT 1 FROM tasks c \
                    WHERE c.parent_id = t.id AND c.deleted_at IS NULL \
                      AND c.status NOT IN ('done', 'cancelled') \
                ) OR EXISTS( \
                    SELECT FROM open_task_dependencies td WHERE td.task_id=t.id \
                )) AS has_open_dependency \
         FROM tasks t \
         WHERE t.project_id = $1 AND t.deleted_at IS NULL AND t.status = 'ready' \
           AND t.kind <> 'design_study' \
           AND NOT EXISTS (SELECT FROM project_loops pl WHERE pl.project_id=t.project_id \
             AND (pl.only_generation_job_id IS NOT NULL OR pl.only_task_id <> t.id)) \
         ORDER BY ready_since ASC, t.id ASC",
    )
    .bind(project_id)
    .fetch_all(tx.as_mut())
    .await?;
    let dependency_rows = sqlx::query(
        "SELECT l.brief_id, l.revision, l.node_id, l.task_id, \
                (t.deleted_at IS NULL AND t.status NOT IN ('done', 'cancelled')) AS is_open \
         FROM brief_node_links l \
         JOIN tasks t ON t.id = l.task_id \
         WHERE l.project_id = $1",
    )
    .bind(project_id)
    .fetch_all(tx.as_mut())
    .await?;
    let mut origins_by_task: HashMap<Uuid, Vec<(Uuid, i64)>> = HashMap::new();
    let mut links_by_scope: HashMap<(Uuid, i64), Vec<BriefNodeLink>> = HashMap::new();
    for row in &dependency_rows {
        let brief_id: Uuid = row.try_get("brief_id")?;
        let revision: i64 = row.try_get("revision")?;
        let node_id: String = row.try_get("node_id")?;
        let task_id: Uuid = row.try_get("task_id")?;
        let is_open: bool = row.try_get("is_open")?;
        origins_by_task
            .entry(task_id)
            .or_default()
            .push((brief_id, revision));
        links_by_scope
            .entry((brief_id, revision))
            .or_default()
            .push(BriefNodeLink {
                node_id,
                task_id,
                open: is_open,
            });
    }
    let mut tasks = Vec::with_capacity(rows.len());
    for row in &rows {
        let task_id: Uuid = row.try_get("id")?;
        let description: String = row.try_get("description")?;
        let ready_since: OffsetDateTime = row.try_get("ready_since")?;
        let has_budget_wait: bool = row.try_get("has_budget_wait")?;
        let wait = InputWait::load(tx, row, proof, project_id, task_id, now).await?;
        let has_open_dependency = wait.design
            || wait.capture
            || row.try_get::<bool, _>("has_open_dependency")?
            || has_open_brief_dependency(task_id, &description, &origins_by_task, &links_by_scope);
        tasks.push((
            ReadyWaitTask {
                task_id,
                ready_since_ms: unix_millis(ready_since),
                has_open_dependency,
                has_open_budget_wait: has_budget_wait,
            },
            wait,
        ));
    }
    Ok(tasks)
}

#[derive(Debug, Clone, Copy)]
struct WorkerSnapshot {
    active: u32,
    capacity_slots: u32,
    free_slots: u32,
    in_flight: u32,
}

async fn load_worker_snapshot_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    now: OffsetDateTime,
    threshold: OffsetDateTime,
) -> Result<WorkerSnapshot, SupervisorError> {
    // Only workers that can actually claim this project's run_task commands are eligible: a
    // fresh, non-revoked worker bound to an active (non-revoked, non-expired) agent token that
    // satisfies the claim route's `worker:claim` scope (or `worker:*` wildcard), allowlists this
    // project, and advertises `run_task` capability. Capacity is the worker's available lanes
    // after its active leases (including leases for other projects, since those occupy the
    // shared worker).
    let rows = sqlx::query(
        "SELECT LEAST(w.capacity_slots, w.capacity_override) AS capacity_slots, \
                (SELECT count(*) FROM worker_commands wc \
                 WHERE wc.worker_id = w.id \
                   AND wc.status IN ('claimed', 'running') \
                   AND command_lease_deadline(wc.lease_expires_at, wc.lease_renewed_at, $4) > $2) AS active_leases \
         FROM workers w \
         WHERE w.revoked_at IS NULL \
           AND w.status IN ('idle', 'busy', 'degraded') \
           AND NOT EXISTS (SELECT FROM active_worker_updates u WHERE u.worker_id=w.id) \
           AND w.last_heartbeat_at > $3 \
           AND ( \
             jsonb_typeof(w.capabilities->'command_kinds') IS DISTINCT FROM 'array' \
             OR jsonb_array_length(w.capabilities->'command_kinds') = 0 \
             OR (w.capabilities->'command_kinds') ? 'run_task' \
           ) \
           AND EXISTS ( \
             SELECT 1 FROM agent_tokens t \
             JOIN agent_token_projects tp ON tp.token_id = t.id \
             WHERE t.worker_id = w.id AND tp.project_id = $1 \
               AND t.revoked_at IS NULL \
               AND (t.expires_at IS NULL OR t.expires_at > $2) \
               AND ('worker:claim' = ANY(t.scopes) OR 'worker:*' = ANY(t.scopes)) \
           ) \
         ORDER BY w.id",
    )
    .bind(project_id)
    .bind(now)
    .bind(threshold)
    .bind(crate::queue::DEFAULT_LEASE_TTL)
    .fetch_all(tx.as_mut())
    .await?;
    let mut active = 0_u32;
    let mut capacity = 0_u32;
    let mut free = 0_u32;
    let mut used = 0_u32;
    for row in &rows {
        active = active.saturating_add(1);
        let slots: i32 = row.try_get("capacity_slots")?;
        let slots = u32::try_from(slots.max(0)).unwrap_or(0);
        let leases: i64 = row.try_get("active_leases")?;
        let leases = u32::try_from(leases.max(0)).unwrap_or(u32::MAX);
        let busy = leases.min(slots);
        capacity = capacity.saturating_add(slots);
        free = free.saturating_add(slots.saturating_sub(busy));
        used = used.saturating_add(busy);
    }
    Ok(WorkerSnapshot {
        active,
        capacity_slots: capacity,
        free_slots: free,
        in_flight: used,
    })
}

/// Counts occupied project lanes, pending reviews and the subset of lanes
/// occupied by reviews from one snapshot.
///
/// Only commands holding an unexpired worker lease and active runs without such a command count.
/// A merely `queued` command reserves no worker lane: when an eligible worker has a free slot the
/// command can be claimed, so counting it as occupied capacity would raise a false capacity alarm
/// for an idle worker with a pending command.
async fn load_occupancy_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    now: OffsetDateTime,
    proof: Proof<'_>,
) -> Result<(u32, u32, u32), SupervisorError> {
    let (active,pending,review,unleased):(i64,i64,i64,Vec<Uuid>) = sqlx::query_as(
        "SELECT count(*), \
            (SELECT count(*) FROM runs r JOIN tasks t ON t.id=r.task_id \
             WHERE t.project_id=$1 AND t.deleted_at IS NULL AND r.status='waiting_for_approval') \
            + (SELECT count(*) FROM tasks t WHERE t.project_id=$1 AND t.deleted_at IS NULL AND t.status='review'), \
            count(*) FILTER (WHERE reviewing), \
            COALESCE(array_agg(input_task) FILTER (WHERE reviewing AND input_task IS NOT NULL),'{}'::uuid[]) \
         FROM ( \
            SELECT t.deleted_at IS NULL AND t.status='review' AS reviewing, NULL::uuid AS input_task \
            FROM worker_commands wc LEFT JOIN tasks t ON t.id=wc.task_id \
            WHERE wc.project_id = $1 \
              AND wc.status IN ('claimed', 'running') \
              AND command_lease_deadline(wc.lease_expires_at, wc.lease_renewed_at, $3) > $2 \
            UNION ALL \
            SELECT t.deleted_at IS NULL AND (t.status='review' OR r.status='waiting_for_approval'), \
                   CASE WHEN t.design_handoff_id IS NOT NULL OR EXISTS ( \
                     SELECT FROM task_capture_inputs i WHERE i.task_id=t.id) THEN t.id END \
            FROM runs r JOIN tasks t ON t.id = r.task_id \
            WHERE t.project_id = $1 \
              AND r.status IN ('starting', 'running', 'waiting_for_approval') \
              AND NOT EXISTS (SELECT FROM task_evidence_holds h WHERE h.task_id=r.task_id) \
              AND NOT EXISTS ( \
                SELECT 1 FROM worker_commands wc2 \
                WHERE wc2.run_id = r.id \
                  AND wc2.status IN ('claimed', 'running') \
                  AND command_lease_deadline(wc2.lease_expires_at, wc2.lease_renewed_at, $3) > $2 \
              ) \
         ) lanes",
    )
    .bind(project_id)
    .bind(now)
    .bind(crate::queue::DEFAULT_LEASE_TTL)
    .fetch_one(tx.as_mut())
    .await?;
    // A GET may precede the tick which records a missing file. Ignore the
    // idle review in both counts, never a worker with a live lease.
    let mut missing = 0;
    if let Proof::Inspect(store) = proof {
        for task in unleased {
            if crate::design::handoff::waiting(tx, store, task, now).await?
                || crate::queue::evidence::capture_waiting(tx, store, project_id, task, now).await?
            {
                missing += 1;
            }
        }
    }
    let count = |value: i64| u32::try_from(value.max(0)).unwrap_or(u32::MAX);
    Ok((
        count(active - missing),
        count(pending),
        count(review - missing),
    ))
}

async fn load_active_boost_slots_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    now: OffsetDateTime,
) -> Result<u32, SupervisorError> {
    let total: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(slots), 0)::bigint FROM temporary_boosts \
         WHERE project_id = $1 AND revoked_at IS NULL AND released_at IS NULL \
           AND starts_at <= $2 AND expires_at > $2",
    )
    .bind(project_id)
    .bind(now)
    .fetch_one(tx.as_mut())
    .await?;
    Ok(u32::try_from(total.max(0)).unwrap_or(u32::MAX))
}

fn project_cap(
    base_setting: Option<u32>,
    config: &SupervisorConfig,
    pool_capacity: u32,
    active_boost_slots: u32,
) -> u32 {
    let fallback = config.base_project_capacity.unwrap_or(pool_capacity);
    let base = base_setting.unwrap_or(fallback).min(pool_capacity);
    let total = u128::from(base) + u128::from(active_boost_slots);
    u32::try_from(total.min(u128::from(pool_capacity))).unwrap_or(pool_capacity)
}

#[derive(Debug, Clone, Copy, Default)]
struct EvaluationFacts {
    design_waiting_count: u32,
    capture_waiting_count: u32,
    in_flight: u32,
    free_slots: u32,
    workers_active: u32,
    capacity_slots: u32,
    review_pending: u32,
    review_occupied_lanes: u32,
}

async fn evaluate_project_snapshot_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    context: &ProjectContext,
    now: OffsetDateTime,
    config: &SupervisorConfig,
    deploy_draining: bool,
    proof: Proof<'_>,
) -> Result<(ReadyWaitEvaluation, EvaluationFacts), SupervisorError> {
    let threshold_ms = i64::try_from(config.ready_wait_threshold_ms()).unwrap_or(i64::MAX);
    if context.status != "active" {
        let input = ReadyWaitInput {
            now_unix_millis: unix_millis(now),
            threshold_ms,
            project_state: ReadyWaitProjectState::Paused,
            paused_by_schedule: false,
            schedule_open: true,
            deploy_draining: true,
            workers_active: 0,
            capacity_slots: 0,
            free_slots: 0,
            in_flight: 0,
            project_in_flight: 0,
            project_cap: 0,
            review_pending: 0,
            review_occupied_lanes: 0,
            tasks: Vec::new(),
        };
        let evaluation = evaluate_ready_wait(&input);
        return Ok((evaluation, EvaluationFacts::default()));
    }
    let ready = load_ready_tasks_in_tx(tx, context.project_id, proof, now).await?;
    let design_waits: BTreeSet<_> = ready
        .iter()
        .filter_map(|(task, waiting)| waiting.design.then_some(task.task_id))
        .collect();
    let capture_waits: BTreeSet<_> = ready
        .iter()
        .filter_map(|(task, waiting)| waiting.capture.then_some(task.task_id))
        .collect();
    let worker_snapshot =
        load_worker_snapshot_in_tx(tx, context.project_id, now, config.heartbeat_threshold(now))
            .await?;
    let workers_active = worker_snapshot.active;
    let capacity_slots = worker_snapshot.capacity_slots;
    let free_slots = worker_snapshot.free_slots;
    let in_flight = worker_snapshot.in_flight;
    let (project_in_flight, review_pending, review_occupied_lanes) =
        load_occupancy_in_tx(tx, context.project_id, now, proof).await?;
    let active_boost_slots = load_active_boost_slots_in_tx(tx, context.project_id, now).await?;
    let cap = project_cap(
        context.base_capacity_setting,
        config,
        capacity_slots,
        active_boost_slots,
    );
    let input = ReadyWaitInput {
        now_unix_millis: unix_millis(now),
        threshold_ms,
        project_state: context.loop_state,
        paused_by_schedule: context.paused_by_schedule,
        schedule_open: context.schedule_open,
        deploy_draining,
        workers_active,
        capacity_slots,
        free_slots,
        in_flight,
        project_in_flight,
        project_cap: cap,
        review_pending,
        review_occupied_lanes,
        tasks: ready.into_iter().map(|(task, _)| task).collect(),
    };
    let mut evaluation = evaluate_ready_wait(&input);
    let (design_waiting_count, capture_waiting_count) =
        explain_inputs(&mut evaluation, &design_waits, &capture_waits);
    let facts = EvaluationFacts {
        design_waiting_count,
        capture_waiting_count,
        in_flight,
        free_slots,
        workers_active,
        capacity_slots,
        review_pending,
        review_occupied_lanes,
    };
    Ok((evaluation, facts))
}

fn explain_inputs(
    evaluation: &mut ReadyWaitEvaluation,
    design: &BTreeSet<Uuid>,
    capture: &BTreeSet<Uuid>,
) -> (u32, u32) {
    if evaluation.cause != Some(ReadyWaitCause::Dependencies) {
        return (0, 0);
    }
    let count = |ids: &BTreeSet<Uuid>| {
        u32::try_from(
            evaluation
                .pickup_task_ids
                .iter()
                .filter(|id| ids.contains(id))
                .count(),
        )
        .unwrap_or(u32::MAX)
    };
    let design = count(design);
    let capture = count(capture);
    if design > 0 && design == evaluation.primary_task_count {
        "The approved Design references are missing or being rebuilt."
            .clone_into(&mut evaluation.explanation);
        "Check the approved preview in Design. Wait for a running rebuild or restore the missing files."
            .clone_into(&mut evaluation.recommendation);
    } else if capture > 0 && capture == evaluation.primary_task_count {
        "A required Capture input is unavailable.".clone_into(&mut evaluation.explanation);
        "Restore the original Capture files and annotations."
            .clone_into(&mut evaluation.recommendation);
    }
    if design > 0 && design < evaluation.primary_task_count {
        evaluation
            .recommendation
            .push_str(" Also check missing or rebuilding previews in Design.");
    }
    if capture > 0
        && (capture < evaluation.primary_task_count || design == evaluation.primary_task_count)
    {
        evaluation
            .recommendation
            .push_str(" Also restore the original Capture files and annotations.");
    }
    (design, capture)
}

async fn evaluate_project_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    context: &ProjectContext,
    now: OffsetDateTime,
    config: &SupervisorConfig,
    deploy_draining: bool,
    proof: Proof<'_>,
) -> Result<(ReadyWaitEvaluation, Vec<IncidentRow>), SupervisorError> {
    let (evaluation, facts) =
        evaluate_project_snapshot_in_tx(tx, context, now, config, deploy_draining, proof).await?;
    let incident_updates = reconcile_incident_in_tx(tx, context, &evaluation, now, facts).await?;
    Ok((evaluation, incident_updates))
}

async fn append_incident_event_and_audit(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    event_type: &str,
    incident_id: Uuid,
    revision: u64,
    payload: Value,
    now: OffsetDateTime,
) -> Result<(), SupervisorError> {
    let bounded_payload = match payload {
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(key, value)| {
                    let value = match value {
                        Value::String(text) => Value::String(sanitize_text(&text)),
                        other => other,
                    };
                    (key, value)
                })
                .collect(),
        ),
        other => other,
    };
    let event = NewEvent::new(
        event_type,
        Some(project_id),
        QueueActor::System,
        bounded_payload.clone(),
        now,
    )
    .with_resource(
        "supervisor_ready_incident",
        incident_id.to_string(),
        Some(revision),
    );
    append_event_in_tx(tx, &event).await?;
    record_audit_in_tx(
        tx,
        QueueActor::System,
        event_type,
        Some(project_id),
        "supervisor_ready_incident",
        incident_id,
        bounded_payload,
    )
    .await?;
    Ok(())
}

async fn replace_incident_pickup_tasks_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    incident_id: Uuid,
    task_ids: &[Uuid],
    attributed_at: OffsetDateTime,
) -> Result<(), SupervisorError> {
    // Keep the original attribution time for tasks already attributed to this incident; tasks
    // that join on this check are attributed at the check time, so an earlier claim/retry event
    // from before attribution can never resolve the incident.
    sqlx::query(
        "DELETE FROM supervisor_ready_incident_pickup_tasks \
         WHERE incident_id = $1 AND NOT (task_id = ANY($2::uuid[]))",
    )
    .bind(incident_id)
    .bind(task_ids)
    .execute(tx.as_mut())
    .await?;
    if task_ids.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO supervisor_ready_incident_pickup_tasks (incident_id, task_id, attributed_at) \
         SELECT $1, unnest($2::uuid[]), $3 \
         ON CONFLICT (incident_id, task_id) DO NOTHING",
    )
    .bind(incident_id)
    .bind(task_ids)
    .bind(attributed_at)
    .execute(tx.as_mut())
    .await?;
    Ok(())
}

async fn load_incident_pickup_task_ids_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    incident_id: Uuid,
) -> Result<Vec<Uuid>, SupervisorError> {
    let task_ids = sqlx::query_scalar::<_, Uuid>(
        "SELECT task_id FROM supervisor_ready_incident_pickup_tasks \
         WHERE incident_id = $1 ORDER BY task_id",
    )
    .bind(incident_id)
    .fetch_all(tx.as_mut())
    .await?;
    Ok(task_ids)
}

/// Returns true when any task attributed to an incident has actually been picked up
/// (`running`, `review` or `done`) at or since that task was attributed to the incident.
///
/// Current status alone is not enough: a claimed task may fail/retry back to `ready` or become
/// `blocked` before the next deterministic check, so the claim's `task.status_changed` event to a
/// picked-up status at or after attribution is also durable evidence of the pickup. Tasks that
/// join an existing incident later are attributed at the check time where they first appeared, so
/// a claim that happened after the incident opened but before that task joined the incident does
/// not resolve it.
async fn incident_tasks_were_picked_up(
    tx: &mut Transaction<'_, Postgres>,
    incident_id: Uuid,
    task_ids: &[Uuid],
    opened_at: OffsetDateTime,
) -> Result<bool, SupervisorError> {
    if task_ids.is_empty() {
        return Ok(false);
    }
    let picked_up: bool = sqlx::query_scalar(
        "SELECT EXISTS( \
            SELECT 1 FROM tasks \
            WHERE id = ANY($2) AND deleted_at IS NULL \
              AND status IN ('running', 'review', 'done') \
         ) OR EXISTS( \
            SELECT 1 FROM events e \
            LEFT JOIN supervisor_ready_incident_pickup_tasks p \
              ON p.incident_id = $1 AND p.task_id = e.task_id \
            WHERE e.task_id = ANY($2) \
              AND e.type = 'task.status_changed' \
              AND e.occurred_at >= COALESCE(p.attributed_at, $3) \
              AND e.payload->>'to_status' IN ('running', 'review', 'done') \
         )",
    )
    .bind(incident_id)
    .bind(task_ids)
    .bind(opened_at)
    .fetch_one(tx.as_mut())
    .await?;
    Ok(picked_up)
}

#[allow(clippy::too_many_lines)]
async fn open_incident_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    context: &ProjectContext,
    evaluation: &ReadyWaitEvaluation,
    now: OffsetDateTime,
    facts: EvaluationFacts,
) -> Result<IncidentRow, SupervisorError> {
    let Some(cause) = evaluation.cause else {
        return Err(SupervisorError::Internal(
            "alert evaluation without primary cause",
        ));
    };
    let severity = severity_for(cause);
    let oldest_ready_at = evaluation
        .primary_oldest_ready_at_ms
        .or(evaluation.oldest_ready_at_ms)
        .map(datetime_from_millis)
        .transpose()?
        .unwrap_or(now);
    let oldest_wait_ms = i64::try_from(
        evaluation
            .primary_oldest_wait_ms
            .or(evaluation.oldest_wait_ms)
            .unwrap_or(0),
    )
    .unwrap_or(i64::MAX);
    let ready_task_count = i32::try_from(evaluation.primary_task_count.max(1)).unwrap_or(i32::MAX);
    let summary = sanitize_text(&evaluation.summary);
    let explanation = sanitize_text(&evaluation.explanation);
    let recommendation = sanitize_text(&evaluation.recommendation);
    let task_ids = task_ids_json(&evaluation.task_ids);
    let cause_counts: serde_json::Map<String, Value> = evaluation
        .cause_counts
        .iter()
        .map(|(cause, count)| (cause.as_str().to_owned(), Value::from(*count)))
        .collect();
    let details = json!({
        "cause_counts": cause_counts,
        "workers_active": facts.workers_active,
        "capacity_slots": facts.capacity_slots,
        "in_flight": facts.in_flight,
        "free_slots": facts.free_slots,
        "review_pending": facts.review_pending,
        "review_occupied_lanes": facts.review_occupied_lanes,
        "deploy_draining": false,
    });
    let incident_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO supervisor_ready_incidents \
         (id, project_id, cause, status, severity, ready_task_count, oldest_ready_at, \
          oldest_wait_ms, summary, explanation, recommendation, task_ids, details, \
          opened_at, last_observed_at, created_at, updated_at, revision) \
         VALUES ($1, $2, $3, 'open', $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $13, $13, $13, 1)",
    )
    .bind(incident_id)
    .bind(context.project_id)
    .bind(cause.as_str())
    .bind(match severity {
        ReadyWaitSeverity::Warning => "warning",
        ReadyWaitSeverity::Critical => "critical",
    })
    .bind(ready_task_count)
    .bind(oldest_ready_at)
    .bind(oldest_wait_ms)
    .bind(&summary)
    .bind(&explanation)
    .bind(&recommendation)
    .bind(Json(task_ids))
    .bind(Json(details))
    .bind(now)
    .execute(tx.as_mut())
    .await?;
    replace_incident_pickup_tasks_in_tx(tx, incident_id, &evaluation.pickup_task_ids, now).await?;
    let payload = json!({
        "incident_id": incident_id,
        "project_id": context.project_id,
        "cause": cause.as_str(),
        "severity": match severity {
            ReadyWaitSeverity::Warning => "warning",
            ReadyWaitSeverity::Critical => "critical",
        },
        "ready_task_count": evaluation.primary_task_count,
        "oldest_wait_ms": evaluation.primary_oldest_wait_ms.unwrap_or(0),
        "summary": summary,
        "explanation": explanation,
        "recommendation": recommendation,
        "task_ids": evaluation.task_ids.iter().map(Uuid::to_string).collect::<Vec<_>>(),
    });
    append_incident_event_and_audit(
        tx,
        context.project_id,
        "supervisor.ready_incident_opened",
        incident_id,
        1,
        payload,
        now,
    )
    .await?;
    Ok(IncidentRow {
        id: incident_id,
        project_id: context.project_id,
        cause,
        status: ReadyWaitIncidentStatus::Open,
        severity,
        ready_task_count: u32::try_from(ready_task_count).unwrap_or(0),
        oldest_ready_at,
        oldest_wait_ms: u64::try_from(oldest_wait_ms).unwrap_or(0),
        summary,
        explanation,
        recommendation,
        task_ids: evaluation.task_ids.clone(),
        opened_at: now,
        last_observed_at: now,
        resolved_at: None,
        resolution: None,
        revision: 1,
    })
}

#[allow(clippy::too_many_lines)]
async fn update_incident_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    incident: IncidentRow,
    evaluation: &ReadyWaitEvaluation,
    now: OffsetDateTime,
    facts: EvaluationFacts,
) -> Result<IncidentRow, SupervisorError> {
    let Some(cause) = evaluation.cause else {
        return Err(SupervisorError::Internal(
            "alert evaluation without primary cause",
        ));
    };
    let severity = severity_for(cause);
    let oldest_ready_at = evaluation
        .primary_oldest_ready_at_ms
        .or(evaluation.oldest_ready_at_ms)
        .map(datetime_from_millis)
        .transpose()?
        .unwrap_or(now);
    let oldest_wait_ms = i64::try_from(
        evaluation
            .primary_oldest_wait_ms
            .or(evaluation.oldest_wait_ms)
            .unwrap_or(0),
    )
    .unwrap_or(i64::MAX);
    let ready_task_count = i32::try_from(evaluation.primary_task_count.max(1)).unwrap_or(i32::MAX);
    let summary = sanitize_text(&evaluation.summary);
    let explanation = sanitize_text(&evaluation.explanation);
    let recommendation = sanitize_text(&evaluation.recommendation);
    let task_ids = task_ids_json(&evaluation.task_ids);
    let cause_counts: serde_json::Map<String, Value> = evaluation
        .cause_counts
        .iter()
        .map(|(cause, count)| (cause.as_str().to_owned(), Value::from(*count)))
        .collect();
    let details = json!({
        "cause_counts": cause_counts,
        "workers_active": facts.workers_active,
        "capacity_slots": facts.capacity_slots,
        "in_flight": facts.in_flight,
        "free_slots": facts.free_slots,
        "review_pending": facts.review_pending,
        "review_occupied_lanes": facts.review_occupied_lanes,
        "deploy_draining": false,
    });
    sqlx::query(
        "UPDATE supervisor_ready_incidents SET cause = $1, severity = $2, \
         ready_task_count = $3, oldest_ready_at = $4, oldest_wait_ms = $5, \
         summary = $6, explanation = $7, recommendation = $8, task_ids = $9, \
         details = $10, last_observed_at = $11, updated_at = $11, \
         revision = revision + 1 \
         WHERE id = $12 AND status = 'open'",
    )
    .bind(cause.as_str())
    .bind(match severity {
        ReadyWaitSeverity::Warning => "warning",
        ReadyWaitSeverity::Critical => "critical",
    })
    .bind(ready_task_count)
    .bind(oldest_ready_at)
    .bind(oldest_wait_ms)
    .bind(&summary)
    .bind(&explanation)
    .bind(&recommendation)
    .bind(Json(task_ids))
    .bind(Json(details))
    .bind(now)
    .bind(incident.id)
    .execute(tx.as_mut())
    .await?;
    replace_incident_pickup_tasks_in_tx(tx, incident.id, &evaluation.pickup_task_ids, now).await?;
    let updated_revision = incident.revision.saturating_add(1);
    let mut updated = incident;
    updated.cause = cause;
    updated.severity = severity;
    updated.ready_task_count = u32::try_from(ready_task_count).unwrap_or(0);
    updated.oldest_ready_at = oldest_ready_at;
    updated.oldest_wait_ms = u64::try_from(oldest_wait_ms).unwrap_or(0);
    updated.summary = summary;
    updated.explanation = explanation;
    updated.recommendation = recommendation;
    updated.task_ids.clone_from(&evaluation.task_ids);
    updated.last_observed_at = now;
    updated.revision = updated_revision;
    Ok(updated)
}

async fn resolve_incident_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    incident: IncidentRow,
    resolution: ReadyWaitResolution,
    now: OffsetDateTime,
) -> Result<IncidentRow, SupervisorError> {
    let resolution_str = match resolution {
        ReadyWaitResolution::PickedUp => "picked_up",
        ReadyWaitResolution::LegitimateWait => "legitimate_wait",
        ReadyWaitResolution::Cleared => "cleared",
    };
    sqlx::query(
        "UPDATE supervisor_ready_incidents SET status = 'resolved', resolved_at = $1, \
         resolution = $2, last_observed_at = $1, updated_at = $1, \
         revision = revision + 1 \
         WHERE id = $3 AND status = 'open'",
    )
    .bind(now)
    .bind(resolution_str)
    .bind(incident.id)
    .execute(tx.as_mut())
    .await?;
    let payload = json!({
        "incident_id": incident.id,
        "project_id": project_id,
        "cause": incident.cause.as_str(),
        "resolution": resolution_str,
        "opened_at": unix_millis(incident.opened_at),
        "resolved_at": unix_millis(now),
        "ready_task_count": incident.ready_task_count,
        "task_ids": incident.task_ids.iter().map(Uuid::to_string).collect::<Vec<_>>(),
    });
    let resolved_revision = incident.revision.saturating_add(1);
    append_incident_event_and_audit(
        tx,
        project_id,
        "supervisor.ready_incident_resolved",
        incident.id,
        resolved_revision,
        payload,
        now,
    )
    .await?;
    let mut resolved = incident;
    resolved.status = ReadyWaitIncidentStatus::Resolved;
    resolved.resolved_at = Some(now);
    resolved.resolution = Some(resolution);
    resolved.last_observed_at = now;
    resolved.revision = resolved_revision;
    Ok(resolved)
}

async fn reconcile_incident_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    context: &ProjectContext,
    evaluation: &ReadyWaitEvaluation,
    now: OffsetDateTime,
    facts: EvaluationFacts,
) -> Result<Vec<IncidentRow>, SupervisorError> {
    let existing = load_open_incident_in_tx(tx, context.project_id).await?;
    let picked_up = match &existing {
        Some(incident) => {
            let complete_task_ids = load_incident_pickup_task_ids_in_tx(tx, incident.id).await?;
            let attribution_ids = if complete_task_ids.is_empty() {
                incident.task_ids.as_slice()
            } else {
                complete_task_ids.as_slice()
            };
            incident_tasks_were_picked_up(tx, incident.id, attribution_ids, incident.opened_at)
                .await?
        }
        None => false,
    };
    if let Some(incident) = existing {
        if evaluation.state == ReadyWaitState::Alert && !picked_up {
            let updated = update_incident_in_tx(tx, incident, evaluation, now, facts).await?;
            return Ok(vec![updated]);
        }
        // Pickup attribution is independent of the remaining queue mix: a mixed queue may still
        // contain legitimate long-waiting work (dependencies, budget, review, working hours) after
        // an incident task was claimed, so resolve as `picked_up` even when the aggregate state is
        // `waiting`/`suppressed` rather than `healthy`. Durable pickup events also cover a claimed
        // task that was retried back to `ready` or became `blocked` before this check.
        let resolution = if picked_up {
            ReadyWaitResolution::PickedUp
        } else {
            match evaluation.state {
                ReadyWaitState::Healthy => ReadyWaitResolution::Cleared,
                _ => ReadyWaitResolution::LegitimateWait,
            }
        };
        let resolved =
            resolve_incident_in_tx(tx, context.project_id, incident, resolution, now).await?;
        if evaluation.state != ReadyWaitState::Alert {
            return Ok(vec![resolved]);
        }
        // The previous episode was picked up, but the current snapshot still has actionable
        // long-waiting work (for example a retried task that waited past the threshold again).
        // Keep episodes separate: resolve the old incident and open a new one.
        let opened = open_incident_in_tx(tx, context, evaluation, now, facts).await?;
        return Ok(vec![resolved, opened]);
    }
    if evaluation.state == ReadyWaitState::Alert {
        let opened = open_incident_in_tx(tx, context, evaluation, now, facts).await?;
        return Ok(vec![opened]);
    }
    Ok(Vec::new())
}

// Only the read model counts work outside the current selection. The incident
// evaluator and the planner must continue to consider eligible work alone.
async fn queue_hold(
    tx: &mut Transaction<'_, Postgres>,
    context: &ProjectContext,
    now: OffsetDateTime,
    draining: bool,
) -> Result<Option<ReadyHoldView>, SupervisorError> {
    if context.status != "active" {
        return Ok(None);
    }
    let row = sqlx::query(
        "SELECT pl.state, pl.revision, pl.only_generation_job_id IS NOT NULL AS preview,
                (SELECT count(*) FROM tasks t WHERE t.project_id=pl.project_id
                 AND t.status='ready' AND t.deleted_at IS NULL AND t.kind<>'design_study') AS ready_count
         FROM project_loops pl WHERE pl.project_id=$1
           AND (pl.only_generation_job_id IS NOT NULL OR pl.stop_reason='deadline'
             OR (pl.state='active' AND pl.deadline_at <= $2))"
    ).bind(context.project_id).bind(now).fetch_optional(tx.as_mut()).await?;
    let Some(row) = row else { return Ok(None) };
    let preview = row.try_get::<bool, _>("preview")?;
    let ready_count = u32::try_from(row.try_get::<i64, _>("ready_count")?).unwrap_or(u32::MAX);
    if !preview && ready_count == 0 {
        return Ok(None);
    }
    let state = parse_loop_state(row.try_get("state")?);
    let reason = if !preview
        || (state == ReadyWaitProjectState::Active
            && context.loop_state == ReadyWaitProjectState::Stopped)
    {
        ReadyHoldReason::Deadline
    } else if context.paused_by_schedule {
        ReadyHoldReason::WorkingHours
    } else if state == ReadyWaitProjectState::Active {
        ReadyHoldReason::PreviewOnly
    } else {
        ReadyHoldReason::PreviewPaused
    };
    let preview_revision = if reason == ReadyHoldReason::PreviewPaused
        && !draining
        && matches!(
            state,
            ReadyWaitProjectState::Paused | ReadyWaitProjectState::Stopped
        ) {
        Some(
            u64::try_from(row.try_get::<i64, _>("revision")?)
                .map_err(|_| SupervisorError::Internal("invalid selection revision"))?,
        )
    } else {
        None
    };
    Ok(Some(ReadyHoldView {
        reason,
        ready_count,
        preview_revision,
    }))
}

/// Reads the live Ready-wait diagnostics for one project inside an existing transaction.
///
/// This path is strictly read-only: it evaluates the current snapshot and loads persisted
/// incident history without inserting, updating, locking or resolving incident rows and without
/// appending events or audit records. Incident reconciliation happens only in
/// [`check_all_in_tx`] (scheduled supervisor ticks / explicit `check_ready_wait`).
pub(crate) async fn read_project_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    now: OffsetDateTime,
    config: &SupervisorConfig,
    store: Option<&crate::artifacts::ArtifactStore>,
) -> Result<ReadyWaitView, SupervisorError> {
    let deploy_draining: bool =
        sqlx::query_scalar("SELECT deploy_draining FROM supervisor_state WHERE id = 1")
            .fetch_optional(tx.as_mut())
            .await?
            .unwrap_or(false);
    let Some(context) = load_project_context_in_tx(tx, project_id, now).await? else {
        return Err(SupervisorError::NotFound("project"));
    };
    let (evaluation, facts) = evaluate_project_snapshot_in_tx(
        tx,
        &context,
        now,
        config,
        deploy_draining,
        Proof::Inspect(store),
    )
    .await?;
    let open_incident = load_open_incident_readonly_in_tx(tx, project_id).await?;
    let recent = load_recent_incidents_in_tx(tx, project_id, 20).await?;
    let incidents = recent
        .iter()
        .map(incident_to_view)
        .collect::<Result<Vec<_>, _>>()?;
    let empty_metadata = |counts: &BTreeMap<ReadyWaitCause, u32>| {
        let map: serde_json::Map<String, Value> = counts
            .iter()
            .map(|(cause, count)| (cause.as_str().to_owned(), Value::from(*count)))
            .collect();
        map
    };
    let timestamp = |millis: i64| {
        atrium_contracts::time::Timestamp::from_unix_millis(millis)
            .map_err(|_| SupervisorError::Internal("evaluation timestamp out of range"))
    };
    let evaluated_at = timestamp(unix_millis(now))?;
    let oldest_ready_at = evaluation.oldest_ready_at_ms.map(timestamp).transpose()?;
    Ok(ReadyWaitView {
        project_id: ProjectId::from_uuid(project_id),
        hold: queue_hold(tx, &context, now, deploy_draining).await?,
        evaluated_at,
        threshold_ms: config.ready_wait_threshold_ms(),
        state: parse_state(evaluation.state),
        cause: evaluation.cause.map(parse_wire_cause),
        alert: evaluation.state.is_alert(),
        total_ready_count: evaluation.total_ready_count,
        long_waiting_count: evaluation.long_waiting_count,
        primary_task_count: evaluation.primary_task_count,
        design_waiting_count: facts.design_waiting_count,
        capture_waiting_count: facts.capture_waiting_count,
        primary_oldest_ready_at: evaluation
            .primary_oldest_ready_at_ms
            .map(timestamp)
            .transpose()?,
        primary_oldest_wait_ms: evaluation.primary_oldest_wait_ms,
        oldest_ready_at,
        oldest_wait_ms: evaluation.oldest_wait_ms,
        task_ids: evaluation
            .task_ids
            .iter()
            .map(|id| TaskId::from_uuid(*id))
            .collect(),
        summary: evaluation.summary.clone(),
        explanation: evaluation.explanation.clone(),
        recommendation: evaluation.recommendation.clone(),
        cause_counts: empty_metadata(&evaluation.cause_counts),
        open_incident: open_incident.as_ref().map(incident_to_view).transpose()?,
        incidents,
    })
}

/// Runs the Ready-wait check for every active project inside an existing supervisor transaction.
/// Resolves open incidents for projects that are no longer active/deleted.
pub(super) async fn check_all_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    now: OffsetDateTime,
    config: &SupervisorConfig,
    proof: Proof<'_>,
) -> Result<usize, SupervisorError> {
    let deploy_draining: bool =
        sqlx::query_scalar("SELECT deploy_draining FROM supervisor_state WHERE id = 1")
            .fetch_optional(tx.as_mut())
            .await?
            .unwrap_or(false);
    let project_ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM projects WHERE status = 'active' AND deleted_at IS NULL ORDER BY id",
    )
    .fetch_all(tx.as_mut())
    .await?;
    let active_set: BTreeSet<Uuid> = project_ids.iter().copied().collect();
    let mut changed = 0_usize;
    for project_id in &project_ids {
        let Some(context) = load_project_context_in_tx(tx, *project_id, now).await? else {
            continue;
        };
        let (_, updates) =
            evaluate_project_in_tx(tx, &context, now, config, deploy_draining, proof).await?;
        changed = changed.saturating_add(updates.len());
    }
    // Resolve incidents whose project was archived/deleted or otherwise no longer active.
    let open_project_ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT project_id FROM supervisor_ready_incidents WHERE status = 'open' ORDER BY project_id",
    )
    .fetch_all(tx.as_mut())
    .await?;
    for project_id in open_project_ids {
        if active_set.contains(&project_id) {
            continue;
        }
        if let Some(incident) = load_open_incident_in_tx(tx, project_id).await? {
            sqlx::query(
                "UPDATE supervisor_ready_incidents SET status = 'resolved', resolved_at = $1, \
                 resolution = 'cleared', last_observed_at = $1, updated_at = $1, \
                 revision = revision + 1 \
                 WHERE id = $2 AND status = 'open'",
            )
            .bind(now)
            .bind(incident.id)
            .execute(tx.as_mut())
            .await?;
            let payload = json!({
                "incident_id": incident.id,
                "project_id": project_id,
                "cause": incident.cause.as_str(),
                "resolution": "cleared",
                "opened_at": unix_millis(incident.opened_at),
                "resolved_at": unix_millis(now),
                "ready_task_count": incident.ready_task_count,
                "task_ids": incident.task_ids.iter().map(Uuid::to_string).collect::<Vec<_>>(),
            });
            append_incident_event_and_audit(
                tx,
                project_id,
                "supervisor.ready_incident_resolved",
                incident.id,
                incident.revision.saturating_add(1),
                payload,
                now,
            )
            .await?;
            changed = changed.saturating_add(1);
        }
    }
    Ok(changed)
}

/// Truncates persisted incident task ids to the documented bound (kept for symmetry/tests).
#[allow(dead_code)]
fn bound_task_ids(mut ids: Vec<Uuid>) -> Vec<Uuid> {
    ids.truncate(MAX_INCIDENT_TASK_IDS);
    ids
}

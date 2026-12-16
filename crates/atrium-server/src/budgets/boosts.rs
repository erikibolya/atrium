//! Temporary boost grant/revoke/list/sweep service and active-capacity lookup (P3-04).

use atrium_contracts::budgets::{
    BoostId, BoostKind as WireBoostKind, BoostListQuery, BoostPage,
    BoostReleaseReason as WireReleaseReason, BoostStatus as WireBoostStatus, BoostView,
    CreateBoostRequest, EVENT_BUDGET_BOOST_EXPIRED, EVENT_BUDGET_BOOST_GRANTED,
    EVENT_BUDGET_BOOST_REVOKED, MAX_BOOST_REASON_CHARS,
};
use atrium_contracts::ids::{AccountId, ProjectId};
use atrium_contracts::validation::Validate;
use atrium_core::boost::{
    BoostCapacityAllocation, BoostKind as CoreBoostKind, BoostReleaseReason as CoreReleaseReason,
    BoostSnapshot, BoostStatus as CoreBoostStatus, BoostValidationError, combine_boost_capacity,
    evaluate_boost, projected_boost_slots, validate_boost_grant, validate_combined_boost_capacity,
};
use atrium_core::redaction::{bound_text, redact_text};
use serde_json::json;
use sqlx::postgres::PgRow;
use sqlx::{PgConnection, PgPool, Postgres, QueryBuilder, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::api::http::{
    CursorPosition, datetime_from_micros, datetime_micros, decode_cursor, encode_cursor,
};
use crate::budgets::error::{
    BudgetActor, BudgetError, append_budget_event_in_tx, datetime_from_timestamp,
    record_budget_audit_in_tx, timestamp_from_datetime,
};

/// Audit action recorded when a temporary boost is granted.
pub const AUDIT_BOOST_GRANTED: &str = "budget.boost_granted";
/// Audit action recorded when a temporary boost is revoked.
pub const AUDIT_BOOST_REVOKED: &str = "budget.boost_revoked";
/// Audit action recorded once when a temporary boost expires and releases capacity.
pub const AUDIT_BOOST_EXPIRED: &str = "budget.boost_expired";

const BOOST_COLUMNS: &str = concat!(
    "id, project_id, team_id, kind, slots, reason, starts_at, expires_at, revoked_at, revoked_by, ",
    "revoke_reason, released_at, released_reason, created_by, created_at, updated_at"
);

/// Persisted temporary boost row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoostRecord {
    /// Boost id.
    pub id: Uuid,
    /// Owning project.
    pub project_id: Uuid,
    /// Team scope (defaults to the project default team when omitted).
    pub team_id: Option<Uuid>,
    /// Boost kind.
    pub kind: CoreBoostKind,
    /// Configured capacity slots.
    pub slots: u32,
    /// Optional grant reason/note (redacted).
    pub reason: Option<String>,
    /// Inclusive window start.
    pub starts_at: OffsetDateTime,
    /// Exclusive window end.
    pub expires_at: OffsetDateTime,
    /// Revocation timestamp.
    pub revoked_at: Option<OffsetDateTime>,
    /// Account that revoked the boost.
    pub revoked_by: Option<Uuid>,
    /// Required revocation reason (redacted).
    pub revoke_reason: Option<String>,
    /// Persisted release timestamp.
    pub released_at: Option<OffsetDateTime>,
    /// Persisted release reason.
    pub released_reason: Option<CoreReleaseReason>,
    /// Account that granted the boost.
    pub created_by: Option<Uuid>,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
    /// Last update timestamp.
    pub updated_at: OffsetDateTime,
}

fn to_unix_millis(value: OffsetDateTime) -> i64 {
    i64::try_from(value.unix_timestamp_nanos() / 1_000_000).unwrap_or(i64::MAX)
}

impl BoostRecord {
    /// Builds the pure core snapshot for this row.
    #[must_use]
    pub fn snapshot(&self) -> BoostSnapshot {
        BoostSnapshot {
            slots: self.slots,
            starts_at_ms: to_unix_millis(self.starts_at),
            expires_at_ms: to_unix_millis(self.expires_at),
            revoked_at_ms: self.revoked_at.map(to_unix_millis),
            released_at_ms: self.released_at.map(to_unix_millis),
            released_reason: self.released_reason,
        }
    }

    /// Evaluates this boost at an injected `now`.
    #[must_use]
    pub fn evaluate(&self, now: OffsetDateTime) -> atrium_core::boost::BoostEvaluation {
        evaluate_boost(&self.snapshot(), to_unix_millis(now))
    }

    /// Converts the record into the wire view evaluated at `now`.
    ///
    /// # Errors
    ///
    /// Returns [`BudgetError::CorruptRow`] when a timestamp is out of range.
    pub fn to_view(&self, now: OffsetDateTime) -> Result<BoostView, BudgetError> {
        let evaluation = self.evaluate(now);
        let status = match evaluation.status {
            CoreBoostStatus::Scheduled => WireBoostStatus::Scheduled,
            CoreBoostStatus::Active => WireBoostStatus::Active,
            CoreBoostStatus::Expired => WireBoostStatus::Expired,
            CoreBoostStatus::Revoked => WireBoostStatus::Revoked,
        };
        Ok(BoostView {
            id: BoostId::from_uuid(self.id),
            project_id: ProjectId::from_uuid(self.project_id),
            kind: WireBoostKind::CapacitySlots,
            slots: self.slots,
            reason: self.reason.clone(),
            starts_at: timestamp_from_datetime(self.starts_at)?,
            expires_at: timestamp_from_datetime(self.expires_at)?,
            status,
            effective_slots: evaluation.effective_slots,
            revoked_at: self.revoked_at.map(timestamp_from_datetime).transpose()?,
            revoke_reason: self.revoke_reason.clone(),
            released_at: self.released_at.map(timestamp_from_datetime).transpose()?,
            released_reason: self.released_reason.map(|reason| match reason {
                CoreReleaseReason::Expired => WireReleaseReason::Expired,
                CoreReleaseReason::Revoked => WireReleaseReason::Revoked,
            }),
            created_by: self.created_by.map(AccountId::from_uuid),
            created_at: timestamp_from_datetime(self.created_at)?,
            updated_at: timestamp_from_datetime(self.updated_at)?,
        })
    }
}

/// Summary of active/scheduled temporary boost capacity for one project at a point in time.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BoostWindowSummary {
    /// Sum of active boost slots (before any external global/worker cap).
    pub active_slots: u32,
    /// Number of active boosts contributing capacity.
    pub active_count: u32,
    /// Earliest expiry among active boosts.
    pub next_expiry_at: Option<OffsetDateTime>,
    /// Earliest lifecycle transition (active expiry or scheduled start).
    pub next_transition_at: Option<OffsetDateTime>,
}

/// Input for granting a temporary boost.
#[derive(Debug, Clone)]
pub struct GrantBoostInput {
    /// Owning project.
    pub project_id: Uuid,
    /// Boost kind.
    pub kind: WireBoostKind,
    /// Bounded slots.
    pub slots: u32,
    /// Inclusive window start.
    pub starts_at: OffsetDateTime,
    /// Exclusive window end.
    pub expires_at: OffsetDateTime,
    /// Optional grant reason.
    pub reason: Option<String>,
    /// Acting account id recorded as creator.
    pub created_by: Option<Uuid>,
    /// Explicit server timestamp.
    pub now: OffsetDateTime,
    /// Audit/event actor.
    pub actor: BudgetActor,
}

/// Input for revoking a temporary boost.
#[derive(Debug, Clone)]
pub struct RevokeBoostInput {
    /// Owning project.
    pub project_id: Uuid,
    /// Boost to revoke.
    pub boost_id: Uuid,
    /// Required revoke reason.
    pub reason: String,
    /// Acting account id recorded as revoker.
    pub revoked_by: Option<Uuid>,
    /// Explicit server timestamp.
    pub now: OffsetDateTime,
    /// Audit/event actor.
    pub actor: BudgetActor,
}

/// Outcome of a boost revocation (idempotent replay never emits duplicate events/audit).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevokeBoostOutcome {
    /// Current persisted boost row.
    pub boost: BoostRecord,
    /// True when this call released capacity (not an idempotent replay).
    pub released: bool,
    /// True when the boost was already revoked before this call.
    pub replayed: bool,
}

/// Input for the create-boost request conversion helper.
impl GrantBoostInput {
    /// Builds a grant input from a validated wire request.
    ///
    /// # Errors
    ///
    /// Returns a validation error for an unrepresentable timestamp.
    #[allow(clippy::too_many_arguments)]
    pub fn from_request(
        project_id: Uuid,
        request: &CreateBoostRequest,
        created_by: Option<Uuid>,
        now: OffsetDateTime,
        actor: BudgetActor,
    ) -> Result<Self, BudgetError> {
        Ok(Self {
            project_id,
            kind: request.kind,
            slots: request.slots,
            starts_at: datetime_from_timestamp(request.starts_at)?,
            expires_at: datetime_from_timestamp(request.expires_at)?,
            reason: request.reason.clone(),
            created_by,
            now,
            actor,
        })
    }
}

fn map_boost_row(row: &PgRow) -> Result<BoostRecord, BudgetError> {
    let kind_raw: String = row.try_get("kind")?;
    let kind = match kind_raw.as_str() {
        "capacity_slots" => CoreBoostKind::CapacitySlots,
        _ => return Err(BudgetError::CorruptRow),
    };
    let slots_raw: i32 = row.try_get("slots")?;
    let slots = u32::try_from(slots_raw).map_err(|_| BudgetError::CorruptRow)?;
    let released_reason_raw: Option<String> = row.try_get("released_reason")?;
    let released_reason = match released_reason_raw.as_deref() {
        None => None,
        Some("expired") => Some(CoreReleaseReason::Expired),
        Some("revoked") => Some(CoreReleaseReason::Revoked),
        Some(_) => return Err(BudgetError::CorruptRow),
    };
    Ok(BoostRecord {
        id: row.try_get("id")?,
        project_id: row.try_get("project_id")?,
        team_id: row.try_get("team_id")?,
        kind,
        slots,
        reason: row.try_get("reason")?,
        starts_at: row.try_get("starts_at")?,
        expires_at: row.try_get("expires_at")?,
        revoked_at: row.try_get("revoked_at")?,
        revoked_by: row.try_get("revoked_by")?,
        revoke_reason: row.try_get("revoke_reason")?,
        released_at: row.try_get("released_at")?,
        released_reason,
        created_by: row.try_get("created_by")?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
    })
}

fn sanitize_reason(reason: &str, required: bool) -> Result<Option<String>, BudgetError> {
    let trimmed = reason.trim();
    if trimmed.is_empty() {
        if required {
            return Err(BudgetError::Validation(
                "A bounded reason is required for this boost action.",
            ));
        }
        return Ok(None);
    }
    if trimmed.chars().count() > MAX_BOOST_REASON_CHARS {
        return Err(BudgetError::Validation(
            "Boost reason must be at most 500 characters.",
        ));
    }
    let redacted = redact_text(trimmed);
    let bounded = bound_text(&redacted, MAX_BOOST_REASON_CHARS);
    let bounded = bounded.trim().to_owned();
    if bounded.is_empty() {
        return Ok(None);
    }
    Ok(Some(bounded))
}

fn map_grant_validation(error: BoostValidationError) -> BudgetError {
    match error {
        BoostValidationError::InvalidSlots => {
            BudgetError::Validation("Boost slots must be between 1 and the per-boost maximum.")
        }
        BoostValidationError::InvalidWindow => {
            BudgetError::Validation("Boost window must end after it starts.")
        }
        BoostValidationError::WindowTooLong => {
            BudgetError::Validation("Boost window exceeds the maximum duration.")
        }
        BoostValidationError::AlreadyExpired => {
            BudgetError::Validation("Boost window must end in the future.")
        }
        BoostValidationError::CombinedCapacityExceeded => {
            BudgetError::Conflict("Project boost capacity would exceed the combined limit.")
        }
    }
}

async fn lock_project_status(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> Result<(), BudgetError> {
    let row = sqlx::query("SELECT status FROM projects WHERE id = $1 FOR UPDATE")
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

async fn load_unreleased_for_update_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> Result<Vec<BoostRecord>, BudgetError> {
    let sql = format!(
        "SELECT {BOOST_COLUMNS} FROM temporary_boosts \
         WHERE project_id = $1 AND released_at IS NULL ORDER BY expires_at, id FOR UPDATE"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .fetch_all(tx.as_mut())
        .await?;
    rows.iter().map(map_boost_row).collect()
}

async fn load_unreleased_in_conn(
    conn: &mut PgConnection,
    project_id: Uuid,
) -> Result<Vec<BoostRecord>, BudgetError> {
    let sql = format!(
        "SELECT {BOOST_COLUMNS} FROM temporary_boosts \
         WHERE project_id = $1 AND released_at IS NULL ORDER BY expires_at, id"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .fetch_all(&mut *conn)
        .await?;
    rows.iter().map(map_boost_row).collect()
}

fn summary_from_snapshots(snapshots: &[BoostSnapshot], now: OffsetDateTime) -> BoostWindowSummary {
    let now_ms = to_unix_millis(now);
    let mut active_slots: u32 = 0;
    let mut active_count: u32 = 0;
    let mut next_expiry_ms: Option<i64> = None;
    let mut next_transition_ms: Option<i64> = None;
    for snapshot in snapshots {
        let evaluation = evaluate_boost(snapshot, now_ms);
        if evaluation.is_active()
            && snapshot.released_at_ms.is_none()
            && evaluation.effective_slots > 0
        {
            active_slots = active_slots.saturating_add(evaluation.effective_slots);
            active_count = active_count.saturating_add(1);
            next_expiry_ms = Some(match next_expiry_ms {
                Some(current) => current.min(snapshot.expires_at_ms),
                None => snapshot.expires_at_ms,
            });
        }
        if let Some(transition) = evaluation.next_transition_at_ms {
            next_transition_ms = Some(match next_transition_ms {
                Some(current) => current.min(transition),
                None => transition,
            });
        }
    }
    BoostWindowSummary {
        active_slots,
        active_count,
        next_expiry_at: next_expiry_ms.and_then(|ms| {
            OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000).ok()
        }),
        next_transition_at: next_transition_ms.and_then(|ms| {
            OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000).ok()
        }),
    }
}

/// Computes the active boost summary for one project without mutating state.
///
/// # Errors
///
/// Returns database or corrupt-row errors.
pub async fn active_boost_summary_in_conn(
    conn: &mut PgConnection,
    project_id: Uuid,
    now: OffsetDateTime,
) -> Result<BoostWindowSummary, BudgetError> {
    let records = load_unreleased_in_conn(conn, project_id).await?;
    let snapshots: Vec<BoostSnapshot> = records.iter().map(BoostRecord::snapshot).collect();
    Ok(summary_from_snapshots(&snapshots, now))
}

/// Sweeps expired unreleased boosts into the released state once, emitting one event and one audit
/// row per released boost in the caller's transaction.
///
/// # Errors
///
/// Returns database or corrupt-row errors.
#[allow(clippy::too_many_lines)]
pub async fn sweep_expired_boosts_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Option<Uuid>,
    now: OffsetDateTime,
    actor: &BudgetActor,
) -> Result<Vec<BoostRecord>, BudgetError> {
    let select_sql = format!(
        "SELECT {BOOST_COLUMNS} FROM temporary_boosts \
         WHERE released_at IS NULL AND revoked_at IS NULL AND expires_at <= $1 \
           AND ($2::uuid IS NULL OR project_id = $2) \
         ORDER BY expires_at, id FOR UPDATE"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(select_sql))
        .bind(now)
        .bind(project_id)
        .fetch_all(tx.as_mut())
        .await?;
    let mut released = Vec::new();
    for row in &rows {
        let candidate = map_boost_row(row)?;
        let update_sql = format!(
            "UPDATE temporary_boosts \
             SET released_at = $2, released_reason = 'expired', updated_at = $2 \
             WHERE id = $1 AND released_at IS NULL AND revoked_at IS NULL AND expires_at <= $2 \
             RETURNING {BOOST_COLUMNS}"
        );
        let updated = sqlx::query(sqlx::AssertSqlSafe(update_sql))
            .bind(candidate.id)
            .bind(now)
            .fetch_optional(tx.as_mut())
            .await?;
        let Some(updated) = updated else {
            continue;
        };
        let record = map_boost_row(&updated)?;
        let payload = json!({
            "project_id": record.project_id.to_string(),
            "boost_id": record.id.to_string(),
            "released_slots": record.slots,
        });
        append_budget_event_in_tx(
            tx,
            EVENT_BUDGET_BOOST_EXPIRED,
            record.project_id,
            None,
            None,
            actor.queue_actor,
            payload,
            now,
        )
        .await?;
        let metadata = json!({
            "boost_id": record.id.to_string(),
            "project_id": record.project_id.to_string(),
            "slots": record.slots,
            "released_reason": "expired",
        });
        record_budget_audit_in_tx(
            tx,
            actor,
            AUDIT_BOOST_EXPIRED,
            record.project_id,
            "temporary_boost",
            record.id,
            metadata,
        )
        .await?;
        released.push(record);
    }
    Ok(released)
}

/// Grants a temporary boost inside a transaction.
///
/// # Errors
///
/// Returns validation, not-found, archived/combined-cap conflict or database errors.
#[allow(clippy::too_many_lines)]
pub async fn grant_boost_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &GrantBoostInput,
) -> Result<BoostRecord, BudgetError> {
    grant_boost_for_team_in_tx(tx, input, None).await
}

/// Grants a temporary boost scoped to an explicit team (or project default when `None`).
///
/// # Errors
///
/// Returns validation, not-found, archived/combined-cap conflict or database errors.
#[allow(clippy::too_many_lines)]
pub async fn grant_boost_for_team_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &GrantBoostInput,
    team_id: Option<Uuid>,
) -> Result<BoostRecord, BudgetError> {
    lock_project_status(tx, input.project_id).await?;
    if !matches!(input.kind, WireBoostKind::CapacitySlots) {
        return Err(BudgetError::Validation("Unsupported boost kind."));
    }
    let starts_ms = to_unix_millis(input.starts_at);
    let expires_ms = to_unix_millis(input.expires_at);
    let now_ms = to_unix_millis(input.now);
    validate_boost_grant(input.slots, starts_ms, expires_ms, now_ms)
        .map_err(map_grant_validation)?;
    let reason = match input.reason.as_deref() {
        Some(reason) => sanitize_reason(reason, false)?,
        None => None,
    };
    let existing = load_unreleased_for_update_in_tx(tx, input.project_id).await?;
    let snapshots: Vec<BoostSnapshot> = existing.iter().map(BoostRecord::snapshot).collect();
    validate_combined_boost_capacity(&snapshots, input.slots, now_ms)
        .map_err(map_grant_validation)?;
    let id = Uuid::now_v7();
    let insert_sql = format!(
        "INSERT INTO temporary_boosts \
            (id, project_id, team_id, kind, slots, reason, starts_at, expires_at, created_by, \
             created_at, updated_at) \
         VALUES ($1, $2, $9, 'capacity_slots', $3, $4, $5, $6, $7, $8, $8) \
         RETURNING {BOOST_COLUMNS}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(insert_sql))
        .bind(id)
        .bind(input.project_id)
        .bind(
            i32::try_from(input.slots)
                .map_err(|_| BudgetError::Validation("Boost slots are out of range."))?,
        )
        .bind(reason.as_deref())
        .bind(input.starts_at)
        .bind(input.expires_at)
        .bind(input.created_by)
        .bind(input.now)
        .bind(team_id)
        .fetch_one(tx.as_mut())
        .await?;
    let record = map_boost_row(&row)?;
    let payload = json!({
        "project_id": record.project_id.to_string(),
        "boost_id": record.id.to_string(),
        "slots": record.slots,
        "starts_at": timestamp_from_datetime(record.starts_at)?,
        "expires_at": timestamp_from_datetime(record.expires_at)?,
    });
    append_budget_event_in_tx(
        tx,
        EVENT_BUDGET_BOOST_GRANTED,
        record.project_id,
        None,
        None,
        input.actor.queue_actor,
        payload,
        input.now,
    )
    .await?;
    let metadata = json!({
        "boost_id": record.id.to_string(),
        "slots": record.slots,
        "starts_at": timestamp_from_datetime(record.starts_at)?,
        "expires_at": timestamp_from_datetime(record.expires_at)?,
        "reason": record.reason.as_deref(),
    });
    record_budget_audit_in_tx(
        tx,
        &input.actor,
        AUDIT_BOOST_GRANTED,
        record.project_id,
        "temporary_boost",
        record.id,
        metadata,
    )
    .await?;
    Ok(record)
}

/// Revokes a temporary boost inside a transaction, releasing capacity immediately.
///
/// Repeating the revoke returns the already-revoked row without emitting another event/audit.
///
/// # Errors
///
/// Returns validation, not-found, archived/expired conflict or database errors.
#[allow(clippy::too_many_lines)]
pub async fn revoke_boost_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &RevokeBoostInput,
) -> Result<RevokeBoostOutcome, BudgetError> {
    lock_project_status(tx, input.project_id).await?;
    let select_sql = format!(
        "SELECT {BOOST_COLUMNS} FROM temporary_boosts \
         WHERE id = $1 AND project_id = $2 FOR UPDATE"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(select_sql))
        .bind(input.boost_id)
        .bind(input.project_id)
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(row) = row else {
        return Err(BudgetError::NotFound("boost"));
    };
    let current = map_boost_row(&row)?;
    if current.revoked_at.is_some() {
        return Ok(RevokeBoostOutcome {
            boost: current,
            released: false,
            replayed: true,
        });
    }
    if current.released_at.is_some() || current.expires_at <= input.now {
        return Err(BudgetError::Conflict("Boost has already expired."));
    }
    let reason = sanitize_reason(&input.reason, true)?.ok_or(BudgetError::Validation(
        "A bounded revoke reason is required.",
    ))?;
    let update_sql = format!(
        "UPDATE temporary_boosts \
         SET revoked_at = $3, revoked_by = $4, revoke_reason = $5, \
             released_at = $3, released_reason = 'revoked', updated_at = $3 \
         WHERE id = $1 AND project_id = $2 AND revoked_at IS NULL AND released_at IS NULL \
         RETURNING {BOOST_COLUMNS}"
    );
    let updated = sqlx::query(sqlx::AssertSqlSafe(update_sql))
        .bind(input.boost_id)
        .bind(input.project_id)
        .bind(input.now)
        .bind(input.revoked_by)
        .bind(reason.as_str())
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(updated) = updated else {
        let reload_sql = format!(
            "SELECT {BOOST_COLUMNS} FROM temporary_boosts WHERE id = $1 AND project_id = $2"
        );
        let reloaded = sqlx::query(sqlx::AssertSqlSafe(reload_sql))
            .bind(input.boost_id)
            .bind(input.project_id)
            .fetch_optional(tx.as_mut())
            .await?
            .ok_or(BudgetError::NotFound("boost"))?;
        let row = map_boost_row(&reloaded)?;
        if row.revoked_at.is_some() {
            return Ok(RevokeBoostOutcome {
                boost: row,
                released: false,
                replayed: true,
            });
        }
        return Err(BudgetError::Conflict("Boost could not be revoked."));
    };
    let record = map_boost_row(&updated)?;
    let payload = json!({
        "project_id": record.project_id.to_string(),
        "boost_id": record.id.to_string(),
        "released_slots": record.slots,
    });
    append_budget_event_in_tx(
        tx,
        EVENT_BUDGET_BOOST_REVOKED,
        record.project_id,
        None,
        None,
        input.actor.queue_actor,
        payload,
        input.now,
    )
    .await?;
    let metadata = json!({
        "boost_id": record.id.to_string(),
        "slots": record.slots,
        "released_reason": "revoked",
        "reason": reason.as_str(),
    });
    record_budget_audit_in_tx(
        tx,
        &input.actor,
        AUDIT_BOOST_REVOKED,
        record.project_id,
        "temporary_boost",
        record.id,
        metadata,
    )
    .await?;
    Ok(RevokeBoostOutcome {
        boost: record,
        released: true,
        replayed: false,
    })
}

fn wire_status_for_sql(status: WireBoostStatus) -> &'static str {
    match status {
        WireBoostStatus::Scheduled => "scheduled",
        WireBoostStatus::Active => "active",
        WireBoostStatus::Expired => "expired",
        WireBoostStatus::Revoked => "revoked",
    }
}

/// Lists temporary boosts for one project, sweeping expiry and returning a cursor page.
///
/// # Errors
///
/// Returns validation, invalid-cursor or database errors.
#[allow(clippy::too_many_lines)]
pub async fn list_boosts_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    query: &BoostListQuery,
    now: OffsetDateTime,
) -> Result<BoostPage, BudgetError> {
    query
        .validate()
        .map_err(|_| BudgetError::Validation("Invalid boost list query."))?;
    let limit = query.limit.unwrap_or(50);
    if !(1..=200).contains(&limit) {
        return Err(BudgetError::Validation("Limit must be between 1 and 200."));
    }
    let status_label = query.status.map_or("", wire_status_for_sql);
    let scope = format!("boosts:v1:project={project_id}:status={status_label}");
    let cursor = query
        .cursor
        .as_deref()
        .map(|value| decode_cursor(value, &scope).map_err(|_| BudgetError::InvalidCursor))
        .transpose()?;
    let cursor_time = cursor
        .map(|position| datetime_from_micros(position.key).map_err(|_| BudgetError::InvalidCursor))
        .transpose()?;
    sweep_expired_boosts_in_tx(tx, Some(project_id), now, &BudgetActor::system()).await?;

    let mut builder = QueryBuilder::<Postgres>::new(format!(
        "SELECT {BOOST_COLUMNS} FROM temporary_boosts WHERE project_id = "
    ));
    builder.push_bind(project_id);
    match query.status {
        Some(WireBoostStatus::Active) => {
            builder
                .push(" AND released_at IS NULL AND revoked_at IS NULL AND starts_at <= ")
                .push_bind(now)
                .push(" AND expires_at > ")
                .push_bind(now);
        }
        Some(WireBoostStatus::Scheduled) => {
            builder
                .push(" AND released_at IS NULL AND revoked_at IS NULL AND starts_at > ")
                .push_bind(now)
                .push(" AND expires_at > ")
                .push_bind(now);
        }
        Some(WireBoostStatus::Expired) => {
            builder.push(
                " AND (released_reason = 'expired' OR \
                   (released_at IS NULL AND revoked_at IS NULL AND expires_at <= ",
            );
            builder.push_bind(now);
            builder.push("))");
        }
        Some(WireBoostStatus::Revoked) => {
            builder.push(" AND (released_reason = 'revoked' OR revoked_at IS NOT NULL)");
        }
        None => {}
    }
    if let (Some(created_at), Some(cursor)) = (cursor_time, cursor) {
        builder
            .push(" AND (created_at, id) < (")
            .push_bind(created_at)
            .push(", ")
            .push_bind(cursor.id)
            .push(")");
    }
    builder
        .push(" ORDER BY created_at DESC, id DESC LIMIT ")
        .push_bind(i64::from(limit) + 1);
    let rows = builder.build().fetch_all(tx.as_mut()).await?;
    let page_size = usize::try_from(limit).map_err(|_| BudgetError::Internal("limit"))?;
    let has_more = rows.len() > page_size;
    let mut items = Vec::with_capacity(rows.len().min(page_size));
    let mut last_position = None;
    for row in rows.iter().take(page_size) {
        let record = map_boost_row(row)?;
        let key =
            datetime_micros(record.created_at).map_err(|_| BudgetError::Internal("cursor key"))?;
        last_position = Some(CursorPosition { key, id: record.id });
        items.push(record.to_view(now)?);
    }
    let next_cursor = if has_more {
        last_position
            .map(|position| {
                encode_cursor(&scope, position).map_err(|_| BudgetError::Internal("cursor encode"))
            })
            .transpose()?
    } else {
        None
    };
    Ok(BoostPage::new(items, next_cursor))
}

/// Returns active boosts and summary inside a transaction, sweeping expired rows first.
///
/// # Errors
///
/// Returns database or corrupt-row errors.
pub async fn active_boosts_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    now: OffsetDateTime,
) -> Result<(Vec<BoostRecord>, BoostWindowSummary), BudgetError> {
    sweep_expired_boosts_in_tx(tx, Some(project_id), now, &BudgetActor::system()).await?;
    let records = load_unreleased_in_conn(tx.as_mut(), project_id).await?;
    let snapshots: Vec<BoostSnapshot> = records.iter().map(BoostRecord::snapshot).collect();
    let summary = summary_from_snapshots(&snapshots, now);
    let active = records
        .into_iter()
        .filter(|record| record.evaluate(now).is_active())
        .collect();
    Ok((active, summary))
}

/// Combines active boosts with a base capacity under an explicit global/worker cap.
///
/// # Errors
///
/// Returns database or corrupt-row errors.
pub async fn active_boost_capacity_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    base_capacity: u32,
    max_capacity: u32,
    now: OffsetDateTime,
) -> Result<(BoostCapacityAllocation, BoostWindowSummary), BudgetError> {
    sweep_expired_boosts_in_tx(tx, Some(project_id), now, &BudgetActor::system()).await?;
    let records = load_unreleased_in_conn(tx.as_mut(), project_id).await?;
    let snapshots: Vec<BoostSnapshot> = records.iter().map(BoostRecord::snapshot).collect();
    let allocation =
        combine_boost_capacity(base_capacity, max_capacity, &snapshots, to_unix_millis(now));
    let summary = BoostWindowSummary {
        active_slots: allocation.active_slots,
        active_count: allocation.active_boost_count,
        next_expiry_at: allocation.next_expiry_at_ms.and_then(|ms| {
            OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000).ok()
        }),
        next_transition_at: allocation.next_transition_at_ms.and_then(|ms| {
            OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000).ok()
        }),
    };
    Ok((allocation, summary))
}

/// Returns the earliest future boost transition instant for one project.
///
/// # Errors
///
/// Returns database or corrupt-row errors.
pub async fn next_boost_transition_in_conn(
    conn: &mut PgConnection,
    project_id: Uuid,
    now: OffsetDateTime,
) -> Result<Option<OffsetDateTime>, BudgetError> {
    let records = load_unreleased_in_conn(conn, project_id).await?;
    let mut next: Option<i64> = None;
    for record in &records {
        let evaluation = record.evaluate(now);
        if evaluation.should_release {
            return Ok(Some(now));
        }
        if let Some(transition) = evaluation.next_transition_at_ms {
            next = Some(match next {
                Some(current) => current.min(transition),
                None => transition,
            });
        }
    }
    Ok(next
        .and_then(|ms| OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000).ok()))
}

/// PostgreSQL-backed temporary boost service.
#[derive(Debug, Clone)]
pub struct BoostService {
    pool: PgPool,
}

impl BoostService {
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

    /// Grants a boost in its own transaction.
    ///
    /// # Errors
    ///
    /// Returns validation, not-found, conflict or database errors.
    pub async fn grant_boost(&self, input: &GrantBoostInput) -> Result<BoostRecord, BudgetError> {
        let mut tx = self.pool.begin().await?;
        let record = grant_boost_in_tx(&mut tx, input).await?;
        tx.commit().await?;
        Ok(record)
    }

    /// Revokes a boost in its own transaction (idempotent replay).
    ///
    /// # Errors
    ///
    /// Returns validation, not-found, conflict or database errors.
    pub async fn revoke_boost(
        &self,
        input: &RevokeBoostInput,
    ) -> Result<RevokeBoostOutcome, BudgetError> {
        let mut tx = self.pool.begin().await?;
        let outcome = revoke_boost_in_tx(&mut tx, input).await?;
        tx.commit().await?;
        Ok(outcome)
    }

    /// Lists boosts for a project with cursor pagination and expiry sweep.
    ///
    /// # Errors
    ///
    /// Returns validation, invalid-cursor or database errors.
    pub async fn list_boosts(
        &self,
        project_id: Uuid,
        query: &BoostListQuery,
        now: OffsetDateTime,
    ) -> Result<BoostPage, BudgetError> {
        let mut tx = self.pool.begin().await?;
        let page = list_boosts_in_tx(&mut tx, project_id, query, now).await?;
        tx.commit().await?;
        Ok(page)
    }

    /// Fetches one boost for a project after sweeping expired rows.
    ///
    /// # Errors
    ///
    /// Returns not-found or database errors.
    pub async fn get_boost(
        &self,
        project_id: Uuid,
        boost_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<BoostRecord, BudgetError> {
        let mut tx = self.pool.begin().await?;
        sweep_expired_boosts_in_tx(&mut tx, Some(project_id), now, &BudgetActor::system()).await?;
        let sql = format!(
            "SELECT {BOOST_COLUMNS} FROM temporary_boosts WHERE id = $1 AND project_id = $2"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(boost_id)
            .bind(project_id)
            .fetch_optional(tx.as_mut())
            .await?;
        let Some(row) = row else {
            return Err(BudgetError::NotFound("boost"));
        };
        let record = map_boost_row(&row)?;
        tx.commit().await?;
        Ok(record)
    }

    /// Sweeps expired boosts (optionally across all projects) and persists release events/audit.
    ///
    /// # Errors
    ///
    /// Returns database errors.
    pub async fn sweep_expired(
        &self,
        project_id: Option<Uuid>,
        now: OffsetDateTime,
    ) -> Result<Vec<BoostRecord>, BudgetError> {
        let mut tx = self.pool.begin().await?;
        let released =
            sweep_expired_boosts_in_tx(&mut tx, project_id, now, &BudgetActor::system()).await?;
        tx.commit().await?;
        Ok(released)
    }

    /// Returns active boosts for one project in its own transaction.
    ///
    /// # Errors
    ///
    /// Returns database errors.
    pub async fn active_boosts(
        &self,
        project_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Vec<BoostRecord>, BudgetError> {
        let mut tx = self.pool.begin().await?;
        let (active, _summary) = active_boosts_in_tx(&mut tx, project_id, now).await?;
        tx.commit().await?;
        Ok(active)
    }

    /// Returns the active boost summary for one project.
    ///
    /// # Errors
    ///
    /// Returns database errors.
    pub async fn active_boost_summary(
        &self,
        project_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<BoostWindowSummary, BudgetError> {
        let mut tx = self.pool.begin().await?;
        let (_active, summary) = active_boosts_in_tx(&mut tx, project_id, now).await?;
        tx.commit().await?;
        Ok(summary)
    }

    /// Returns combined boost capacity under an explicit global/worker cap for P3-01.
    ///
    /// # Errors
    ///
    /// Returns database errors.
    pub async fn active_capacity(
        &self,
        project_id: Uuid,
        base_capacity: u32,
        max_capacity: u32,
        now: OffsetDateTime,
    ) -> Result<(BoostCapacityAllocation, BoostWindowSummary), BudgetError> {
        let mut tx = self.pool.begin().await?;
        let (allocation, summary) =
            active_boost_capacity_in_tx(&mut tx, project_id, base_capacity, max_capacity, now)
                .await?;
        tx.commit().await?;
        Ok((allocation, summary))
    }

    /// Returns projected active+scheduled slots for grant validation diagnostics.
    ///
    /// # Errors
    ///
    /// Returns database errors.
    pub async fn projected_slots(
        &self,
        project_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<u32, BudgetError> {
        let mut conn = self.pool.acquire().await?;
        let records = load_unreleased_in_conn(&mut conn, project_id).await?;
        let snapshots: Vec<BoostSnapshot> = records.iter().map(BoostRecord::snapshot).collect();
        Ok(projected_boost_slots(&snapshots, to_unix_millis(now)))
    }
}

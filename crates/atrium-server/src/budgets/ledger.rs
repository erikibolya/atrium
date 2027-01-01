//! Append-only, idempotent spend ledger service, run-completion hook and read queries.
//!
//! The ledger is the canonical spend record for budgets and metrics. Entries are immutable
//! (database trigger rejects UPDATE/DELETE/TRUNCATE) and keyed uniquely by run/attempt/source and
//! an explicit idempotency key, so duplicate or concurrent worker result completions never double
//! count. Known consumption subtotals are stored independently from completeness flags: missing
//! provider data marks `cost_known = false` / `tokens_known = false` while any already-known
//! token/cost subtotal is retained; no estimates or missing values are fabricated.

use atrium_contracts::budgets::{
    EVENT_BUDGET_SPEND_RECORDED, SpendBucketDate, SpendLedgerEntryId, SpendLedgerEntryView,
    SpendLedgerPage, SpendLedgerQuery,
};
use atrium_contracts::common::{CursorPage, TokenUsage};
use atrium_contracts::ids::{ProjectId, RunId, TaskId};
use atrium_core::budget::SpendAmount;
use serde_json::json;
use sqlx::postgres::PgRow;
use sqlx::{PgConnection, PgPool, Postgres, QueryBuilder, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::api::http::{
    CursorPosition, datetime_from_micros, datetime_micros, decode_cursor, encode_cursor,
};
use crate::budgets::error::{
    BudgetActor, BudgetError, append_budget_event_in_tx, format_bucket_date, parse_bucket_date,
    record_budget_audit_in_tx, timestamp_from_datetime, utc_date_of,
};
use crate::budgets::gate::lock_project_budget_serialization_in_tx;

/// Audit action recorded when a spend entry is appended to the ledger.
pub const AUDIT_BUDGET_SPEND_RECORDED: &str = "budget.spend_recorded";

/// Default ledger source for worker-reported run usage.
pub const SOURCE_RUN_USAGE: &str = "run_usage";

const SPEND_ENTRY_COLUMNS: &str = concat!(
    "id, project_id, task_id, design_generation_job_id, run_id, attempt, source, ",
    "idempotency_key, bucket_date, cost_micros, tokens_in, tokens_out, cost_known, tokens_known, ",
    "occurred_at, created_at"
);

/// Stored append-only spend ledger row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpendLedgerEntry {
    /// Entry id.
    pub id: Uuid,
    /// Owning project.
    pub project_id: Uuid,
    /// Owning task. `None` for task-independent design generation spend rows.
    pub task_id: Option<Uuid>,
    /// Owning design generation job, when the spend belongs to design generation.
    pub design_generation_job_id: Option<Uuid>,
    /// Owning run, when tied to a run.
    pub run_id: Option<Uuid>,
    /// Run attempt number, when tied to a run.
    pub attempt: Option<u32>,
    /// Source discriminator.
    pub source: String,
    /// Unique idempotency key.
    pub idempotency_key: String,
    /// UTC day bucket.
    pub bucket_date: time::Date,
    /// Cost in integer micro-units.
    pub cost_micros: u64,
    /// Input tokens.
    pub tokens_in: u64,
    /// Output tokens.
    pub tokens_out: u64,
    /// False when cost was not reported.
    pub cost_known: bool,
    /// False when token counts were not reported.
    pub tokens_known: bool,
    /// When the spend occurred.
    pub occurred_at: OffsetDateTime,
    /// When the row was appended.
    pub created_at: OffsetDateTime,
}

impl SpendLedgerEntry {
    /// Converts the row into the wire view.
    ///
    /// # Errors
    ///
    /// Returns [`BudgetError::CorruptRow`] when a stored date or timestamp is malformed.
    pub fn to_view(&self) -> Result<SpendLedgerEntryView, BudgetError> {
        Ok(SpendLedgerEntryView {
            id: SpendLedgerEntryId::from_uuid(self.id),
            project_id: ProjectId::from_uuid(self.project_id),
            task_id: self.task_id.map(TaskId::from_uuid),
            run_id: self.run_id.map(RunId::from_uuid),
            attempt: self.attempt,
            source: self.source.clone(),
            bucket_date: SpendBucketDate::parse(&format_bucket_date(self.bucket_date))
                .map_err(|_| BudgetError::CorruptRow)?,
            cost_micros: self.cost_micros,
            tokens_in: self.tokens_in,
            tokens_out: self.tokens_out,
            cost_known: self.cost_known,
            tokens_known: self.tokens_known,
            occurred_at: timestamp_from_datetime(self.occurred_at)?,
            created_at: timestamp_from_datetime(self.created_at)?,
        })
    }
}

/// Input to append one idempotent spend ledger row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSpendEntry {
    /// Owning project.
    pub project_id: Uuid,
    /// Owning task. `None` for task-independent design generation spend rows.
    pub task_id: Option<Uuid>,
    /// Owning design generation job when the spend belongs to design generation.
    pub design_generation_job_id: Option<Uuid>,
    /// Owning run, when tied to a run.
    pub run_id: Option<Uuid>,
    /// Run attempt number, required when `run_id` is set.
    pub attempt: Option<u32>,
    /// Source discriminator (`run_usage`, `adjustment`, ...).
    pub source: String,
    /// Unique idempotency key.
    pub idempotency_key: String,
    /// Known cost subtotal in integer micro-units (preserved even when `cost_known` is false).
    pub cost_micros: u64,
    /// Input tokens (preserved even when only one token counter is known).
    pub tokens_in: u64,
    /// Output tokens (preserved even when only one token counter is known).
    pub tokens_out: u64,
    /// Whether reported cost is complete (false marks a missing observation/partial subtotal).
    pub cost_known: bool,
    /// Whether both token counters are complete (false marks a missing observation/partial subtotal).
    pub tokens_known: bool,
    /// When the spend occurred.
    pub occurred_at: OffsetDateTime,
    /// When the row is appended.
    pub created_at: OffsetDateTime,
}

/// Outcome of an idempotent ledger append.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpendRecordOutcome {
    /// Stored ledger entry (new or existing).
    pub entry: SpendLedgerEntry,
    /// True when the append replayed an identical existing entry.
    pub replayed: bool,
}

/// One reported model/phase usage entry using explicit known subtotals plus completeness flags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunPhaseUsage {
    /// Ledger source discriminator (`run_usage`, `reviewer_usage`, ...).
    pub source: String,
    /// Reported usage where `None` preserves missing/unknown instead of zero; numeric values are
    /// known consumption subtotals even when the matching completeness flag is false.
    pub usage: atrium_core::budget::ReportedUsage,
    /// True when the reported cost is a complete total rather than a partial known subtotal.
    pub cost_complete: bool,
    /// True when both reported token counters are complete totals rather than partial subtotals.
    pub tokens_complete: bool,
}

impl RunPhaseUsage {
    /// Builds a phase usage entry from explicit known subtotals and independent completeness
    /// flags. A completeness flag can never be true when its numeric total is unknown.
    #[must_use]
    pub fn new(
        source: impl Into<String>,
        usage: atrium_core::budget::ReportedUsage,
        cost_complete: bool,
        tokens_complete: bool,
    ) -> Self {
        Self {
            source: source.into(),
            cost_complete: cost_complete && usage.cost_micros.is_some(),
            tokens_complete: tokens_complete
                && usage.input_tokens.is_some()
                && usage.output_tokens.is_some(),
            usage,
        }
    }

    /// Builds a phase usage entry from a legacy fully-known-or-unknown [`ReportedUsage`] value.
    #[must_use]
    pub fn from_usage(
        source: impl Into<String>,
        usage: atrium_core::budget::ReportedUsage,
    ) -> Self {
        Self::new(source, usage, usage.cost_known(), usage.tokens_known())
    }
}

/// Input for the P2-06 run completion spend hook.
#[derive(Debug, Clone)]
pub struct RunSpendRecord {
    /// Owning project.
    pub project_id: Uuid,
    /// Owning task.
    pub task_id: Uuid,
    /// Owning run.
    pub run_id: Uuid,
    /// Run attempt number.
    pub attempt: u32,
    /// Reported worker usage; `None` records an honest unknown-usage row.
    pub usage: Option<TokenUsage>,
    /// When the usage occurred (usually the completion timestamp).
    pub occurred_at: OffsetDateTime,
    /// Optional source discriminator (defaults to `run_usage`).
    pub source: Option<String>,
    /// Optional audit actor (defaults to system).
    pub actor: Option<BudgetActor>,
}

fn map_entry_row(row: &PgRow) -> Result<SpendLedgerEntry, BudgetError> {
    let attempt: Option<i32> = row.try_get("attempt")?;
    let attempt = attempt
        .map(|value| u32::try_from(value).map_err(|_| BudgetError::CorruptRow))
        .transpose()?;
    Ok(SpendLedgerEntry {
        id: row.try_get("id")?,
        project_id: row.try_get("project_id")?,
        task_id: row.try_get("task_id")?,
        design_generation_job_id: row.try_get("design_generation_job_id")?,
        run_id: row.try_get("run_id")?,
        attempt,
        source: row.try_get("source")?,
        idempotency_key: row.try_get("idempotency_key")?,
        bucket_date: row.try_get("bucket_date")?,
        cost_micros: optional_u64(row.try_get::<i64, _>("cost_micros")?)?,
        tokens_in: optional_u64(row.try_get::<i64, _>("tokens_in")?)?,
        tokens_out: optional_u64(row.try_get::<i64, _>("tokens_out")?)?,
        cost_known: row.try_get("cost_known")?,
        tokens_known: row.try_get("tokens_known")?,
        occurred_at: row.try_get("occurred_at")?,
        created_at: row.try_get("created_at")?,
    })
}

fn optional_u64(value: i64) -> Result<u64, BudgetError> {
    u64::try_from(value).map_err(|_| BudgetError::CorruptRow)
}

fn validate_entry(entry: &NewSpendEntry, capture: Option<Uuid>) -> Result<(), BudgetError> {
    if entry.source.trim().is_empty() || entry.source.chars().count() > 64 {
        return Err(BudgetError::Validation(
            "Spend entry source must be 1..=64 non-blank characters.",
        ));
    }
    if entry.idempotency_key.trim().is_empty() || entry.idempotency_key.chars().count() > 300 {
        return Err(BudgetError::Validation(
            "Spend entry idempotency key must be 1..=300 non-blank characters.",
        ));
    }
    if entry.task_id.is_none() && entry.design_generation_job_id.is_none() && capture.is_none() {
        return Err(BudgetError::Validation(
            "Spend entries require a task or design generation job.",
        ));
    }
    if entry.run_id.is_some() && entry.attempt.is_none() {
        return Err(BudgetError::Validation(
            "Run spend entries require an attempt number.",
        ));
    }
    if entry.attempt == Some(0) {
        return Err(BudgetError::Validation(
            "Run spend attempt must be at least 1.",
        ));
    }
    // Completeness flags are independent from known consumption subtotals: `cost_known = false`
    // or `tokens_known = false` marks at least one missing observation, while any known subtotal
    // (including a zero from a partially reported counter) is still stored so consumption already
    // observed is never discarded.
    for value in [entry.cost_micros, entry.tokens_in, entry.tokens_out] {
        if i64::try_from(value).is_err() {
            return Err(BudgetError::Validation(
                "Spend amounts must fit in signed 64-bit integer columns.",
            ));
        }
    }
    Ok(())
}

fn same_spend(existing: &SpendLedgerEntry, requested: &NewSpendEntry) -> bool {
    existing.project_id == requested.project_id
        && existing.task_id == requested.task_id
        && existing.design_generation_job_id == requested.design_generation_job_id
        && existing.run_id == requested.run_id
        && existing.attempt == requested.attempt
        && existing.source == requested.source.trim()
        // Delivery time is not part of spend identity: an identical late replay after UTC
        // midnight must match the original entry and preserve its original daily bucket.
        && existing.cost_micros == requested.cost_micros
        && existing.tokens_in == requested.tokens_in
        && existing.tokens_out == requested.tokens_out
        && existing.cost_known == requested.cost_known
        && existing.tokens_known == requested.tokens_known
}

/// Appends one spend ledger row inside a transaction. Generic reports use
/// `(run_id, attempt, source)` as their key; model calls have separate reservation keys.
///
/// Identical replays return the stored row with `replayed = true`; a conflicting payload for the
/// same key returns [`BudgetError::IdempotencyConflict`].
///
/// # Errors
///
/// Returns validation, conflict, not-found or database errors.
#[allow(clippy::too_many_lines)]
pub async fn append_spend_entry_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    entry: &NewSpendEntry,
) -> Result<SpendRecordOutcome, BudgetError> {
    append_owned_spend(tx, entry, None).await
}

#[allow(clippy::too_many_lines)]
async fn append_owned_spend(
    tx: &mut Transaction<'_, Postgres>,
    entry: &NewSpendEntry,
    capture: Option<Uuid>,
) -> Result<SpendRecordOutcome, BudgetError> {
    validate_entry(entry, capture)?;
    if let Some(task_id) = entry.task_id {
        let task_project: Option<Uuid> =
            sqlx::query_scalar("SELECT project_id FROM tasks WHERE id = $1")
                .bind(task_id)
                .fetch_optional(tx.as_mut())
                .await?;
        if task_project != Some(entry.project_id) {
            return Err(BudgetError::Validation(
                "Spend entry task does not belong to the project.",
            ));
        }
    }
    if let Some(job_id) = entry.design_generation_job_id {
        let job_project: Option<Uuid> =
            sqlx::query_scalar("SELECT project_id FROM design_generation_jobs WHERE id = $1")
                .bind(job_id)
                .fetch_optional(tx.as_mut())
                .await?;
        if job_project != Some(entry.project_id) {
            return Err(BudgetError::Validation(
                "Spend entry design generation job does not belong to the project.",
            ));
        }
    }
    if let Some(run_id) = entry.run_id {
        let run_row = sqlx::query("SELECT task_id, attempt_number FROM runs WHERE id = $1")
            .bind(run_id)
            .fetch_optional(tx.as_mut())
            .await?;
        let Some(run_row) = run_row else {
            return Err(BudgetError::NotFound("run"));
        };
        let run_task: Uuid = run_row.try_get("task_id")?;
        let run_attempt: i32 = run_row.try_get("attempt_number")?;
        let run_attempt = u32::try_from(run_attempt).map_err(|_| BudgetError::CorruptRow)?;
        if Some(run_task) != entry.task_id || entry.attempt != Some(run_attempt) {
            return Err(BudgetError::Validation(
                "Spend entry does not match the run task/attempt.",
            ));
        }
    }

    let source = entry.source.trim();
    let idempotency_key = entry.idempotency_key.trim();
    let bucket_date = utc_date_of(entry.occurred_at);
    let id = Uuid::now_v7();
    let insert_sql = format!(
        "INSERT INTO spend_ledger \
            (id, project_id, task_id, design_generation_job_id, run_id, attempt, source, \
             idempotency_key, bucket_date, cost_micros, tokens_in, tokens_out, cost_known, \
             tokens_known, occurred_at, created_at, capture_command_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17) \
         ON CONFLICT DO NOTHING RETURNING {SPEND_ENTRY_COLUMNS}"
    );
    let inserted = sqlx::query(sqlx::AssertSqlSafe(insert_sql))
        .bind(id)
        .bind(entry.project_id)
        .bind(entry.task_id)
        .bind(entry.design_generation_job_id)
        .bind(entry.run_id)
        .bind(
            entry
                .attempt
                .map(|attempt| {
                    i32::try_from(attempt)
                        .map_err(|_| BudgetError::Validation("Attempt out of range."))
                })
                .transpose()?,
        )
        .bind(source)
        .bind(idempotency_key)
        .bind(bucket_date)
        .bind(
            i64::try_from(entry.cost_micros)
                .map_err(|_| BudgetError::Validation("Cost out of range."))?,
        )
        .bind(
            i64::try_from(entry.tokens_in)
                .map_err(|_| BudgetError::Validation("Tokens out of range."))?,
        )
        .bind(
            i64::try_from(entry.tokens_out)
                .map_err(|_| BudgetError::Validation("Tokens out of range."))?,
        )
        .bind(entry.cost_known)
        .bind(entry.tokens_known)
        .bind(entry.occurred_at)
        .bind(entry.created_at)
        .bind(capture)
        .fetch_optional(tx.as_mut())
        .await?;
    if let Some(row) = inserted {
        return Ok(SpendRecordOutcome {
            entry: map_entry_row(&row)?,
            replayed: false,
        });
    }

    let existing_sql = format!(
        "SELECT {SPEND_ENTRY_COLUMNS} FROM spend_ledger \
         WHERE idempotency_key = $1 \
            OR ($2::uuid IS NOT NULL AND run_id = $2 AND attempt = $3 AND source = $4) \
         ORDER BY (idempotency_key = $1) DESC, created_at ASC, id ASC LIMIT 1"
    );
    let existing_row = sqlx::query(sqlx::AssertSqlSafe(existing_sql))
        .bind(idempotency_key)
        .bind(entry.run_id)
        .bind(
            entry
                .attempt
                .map(|attempt| {
                    i32::try_from(attempt)
                        .map_err(|_| BudgetError::Validation("Attempt out of range."))
                })
                .transpose()?,
        )
        .bind(source)
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(existing_row) = existing_row else {
        return Err(BudgetError::Internal("spend ledger conflict"));
    };
    let existing = map_entry_row(&existing_row)?;
    if !same_spend(&existing, entry) {
        return Err(BudgetError::IdempotencyConflict(
            "Spend ledger entry conflicts with an existing entry for the same key.",
        ));
    }
    Ok(SpendRecordOutcome {
        entry: existing,
        replayed: true,
    })
}

/// Records reported run/phase usage entries keyed idempotently by run/attempt/source.
///
/// Unlike the legacy `TokenUsage` wrapper this preserves partial/unknown values separately from
/// completeness: missing data sets `cost_known`/`tokens_known` flags to false while any known
/// subtotal is still stored, and an explicit reported zero stays a known zero. Repeated delivery
/// replays existing entries without double counting;
/// a conflicting payload for the same key returns [`BudgetError::IdempotencyConflict`]. Active
/// reservations for the task are consumed once in the same transaction and events/audit rows are
/// emitted once per newly appended entry.
///
/// # Errors
///
/// Returns validation, conflict, not-found or database errors.
#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
pub async fn record_run_phase_usage_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
    run_id: Uuid,
    attempt: u32,
    usages: &[RunPhaseUsage],
    occurred_at: OffsetDateTime,
    actor: Option<BudgetActor>,
) -> Result<Vec<SpendRecordOutcome>, BudgetError> {
    record_run_phase_usage_scoped_in_tx(
        tx,
        project_id,
        task_id,
        run_id,
        attempt,
        usages,
        occurred_at,
        actor,
        None,
    )
    .await
}

/// Records reported usage entries and consumes either the named reservation or at most one
/// matching reservation per new entry in the same transaction.
///
/// # Errors
///
/// Returns validation, conflict, not-found or database errors.
#[allow(clippy::too_many_arguments)]
pub async fn record_run_phase_usage_scoped_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
    run_id: Uuid,
    attempt: u32,
    usages: &[RunPhaseUsage],
    occurred_at: OffsetDateTime,
    actor: Option<BudgetActor>,
    consume_reservation_key: Option<&str>,
) -> Result<Vec<SpendRecordOutcome>, BudgetError> {
    record_run_phase_usage_scoped_with_key_in_tx(
        tx,
        project_id,
        task_id,
        run_id,
        attempt,
        usages,
        occurred_at,
        actor,
        consume_reservation_key,
        None,
    )
    .await
}

/// Records one reserved model call's usage under a reservation-scoped idempotency key.
///
/// Distinct reservations in the same phase/run/source each append their own ledger row; replaying
/// the same reservation (even with a changed source label) resolves to the reservation's original
/// row through the key override instead of adding spend.
///
/// # Errors
///
/// Returns validation, conflict, not-found or database errors.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn record_model_call_usage_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
    run_id: Uuid,
    attempt: u32,
    usage: &RunPhaseUsage,
    occurred_at: OffsetDateTime,
    actor: Option<BudgetActor>,
    consume_reservation_key: &str,
    idempotency_key: &str,
) -> Result<SpendRecordOutcome, BudgetError> {
    let mut outcomes = record_run_phase_usage_scoped_with_key_in_tx(
        tx,
        project_id,
        task_id,
        run_id,
        attempt,
        std::slice::from_ref(usage),
        occurred_at,
        actor,
        Some(consume_reservation_key),
        Some(idempotency_key),
    )
    .await?;
    outcomes
        .pop()
        .ok_or(BudgetError::Internal("model call settlement outcome"))
}

fn usage_phase(source: &str) -> Option<&'static str> {
    match source {
        "reviewer_usage" => Some("reviewer"),
        SOURCE_RUN_USAGE => Some("agent"),
        _ => None,
    }
}

/// Lock the reservation that a new generic report can cover. An exact run
/// always wins over a legacy task-only reservation, then a dedicated phase
/// over a whole-run hold. If a distinct model call already settled, only a
/// second unlinked reservation on this run can justify *additional* spend.
/// A released reservation can still receive late actuals without reopening it.
/// A task-only hold created after this run finished cannot belong to it.
/// Use the server's finish time: delivery can arrive well into the next run.
async fn generic_spend_candidate(
    tx: &mut Transaction<'_, Postgres>,
    task_id: Uuid,
    run_id: Uuid,
    source: &str,
    additional: bool,
) -> Result<Option<Uuid>, BudgetError> {
    let phase = usage_phase(source);
    if additional && phase.is_none() {
        return Ok(None);
    }
    Ok(sqlx::query_scalar(
        "SELECT id FROM budget_reservations
         WHERE spend_entry_id IS NULL AND phase <> 'design'
           AND ($3::text IS NULL OR phase IN ($3, 'run'))
           AND (status = 'active' OR ($4 AND status IN ('released', 'consumed')))
           AND (run_id = $2 OR (NOT $4 AND task_id = $1 AND run_id IS NULL
                                AND reservation_key NOT LIKE 'run-estimate:%'
                                AND NOT EXISTS (SELECT 1 FROM runs r WHERE r.id = $2
                                                AND r.finished_at < budget_reservations.created_at)))
         ORDER BY CASE WHEN run_id = $2 THEN 0 ELSE 1 END,
                  CASE WHEN status = 'active' THEN 0 ELSE 1 END,
                  CASE WHEN phase = $3 THEN 0 WHEN phase = 'run' THEN 1 ELSE 2 END,
                  created_seq, created_at, id
         LIMIT 1 FOR UPDATE",
    )
    .bind(task_id)
    .bind(run_id)
    .bind(phase)
    .bind(additional)
    .fetch_optional(tx.as_mut())
    .await?)
}

/// Only a dedicated phase and its whole-run counterpart can share a standard
/// usage source. Custom sources retain same-phase matching.
async fn other_spend_candidates(
    tx: &mut Transaction<'_, Postgres>,
    run_id: Uuid,
    reservation_id: Uuid,
    phase: &str,
    source: &str,
) -> Result<Vec<(Uuid, String)>, BudgetError> {
    let counterpart = match (phase, usage_phase(source)) {
        ("run", dedicated) => dedicated,
        (_, Some(dedicated)) if phase == dedicated => Some("run"),
        _ => None,
    };
    // Two rows suffice to distinguish a unique alternative from ambiguity.
    Ok(sqlx::query_as(
        "SELECT id, phase FROM budget_reservations \
         WHERE run_id = $1 AND id <> $2 AND phase IN ($3, $4) \
           AND status IN ('active', 'consumed', 'released') AND spend_entry_id IS NULL \
         ORDER BY created_seq LIMIT 2 FOR UPDATE",
    )
    .bind(run_id)
    .bind(reservation_id)
    .bind(phase)
    .bind(counterpart)
    .fetch_all(tx.as_mut())
    .await?)
}

async fn link_generic_spend_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    reservation_id: Uuid,
    run_id: Uuid,
    entry_id: Uuid,
    at: OffsetDateTime,
) -> Result<(), BudgetError> {
    let result = sqlx::query(
        "UPDATE budget_reservations \
         SET status = CASE WHEN status = 'active' THEN 'consumed' ELSE status END, \
             released_reason = CASE WHEN status = 'active' THEN 'completed' ELSE released_reason END, \
             released_at = CASE WHEN status = 'active' THEN $2 ELSE released_at END, \
             updated_at = $2, run_id = COALESCE(run_id, $3), spend_entry_id = $4, \
             spend_link_provisional = true \
         WHERE id = $1 AND spend_entry_id IS NULL AND (run_id IS NULL OR run_id = $3)",
    )
    .bind(reservation_id)
    .bind(at)
    .bind(run_id)
    .bind(entry_id)
    .execute(tx.as_mut())
    .await?;
    if result.rows_affected() != 1 {
        return Err(BudgetError::Internal("generic spend reservation link lost"));
    }
    Ok(())
}

/// Resolves which ledger key a model-call reservation settlement must use.
///
/// A reservation consumed once is permanently linked to its ledger row (`spend_entry_id`) so
/// replays resolve to that row even after other same-phase reservations settle. A generic
/// run-phase delivery recorded first can be reconciled with at most one unclaimed reservation;
/// the remaining same-phase reservations still append their own model-call-keyed rows.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(crate) async fn resolve_model_call_spend_key_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
    run_id: Uuid,
    attempt: u32,
    phase: &str,
    phase_usage: &RunPhaseUsage,
    reservation_id: Uuid,
    reservation_key: &str,
    linked_spend_entry_id: Option<Uuid>,
    linked_spend_provisional: bool,
    previous_status: &str,
    now: OffsetDateTime,
) -> Result<String, BudgetError> {
    let own_key = format!("model-call:{reservation_id}");
    let source = phase_usage.source.trim();
    let attempt_i32 = i32::try_from(attempt).map_err(|_| BudgetError::CorruptRow)?;
    let requested_for = |entry: &SpendLedgerEntry| NewSpendEntry {
        project_id,
        task_id: Some(task_id),
        design_generation_job_id: None,
        run_id: Some(run_id),
        attempt: Some(attempt),
        source: source.to_owned(),
        idempotency_key: String::new(),
        cost_micros: phase_usage.usage.cost_micros.unwrap_or(0),
        tokens_in: phase_usage.usage.input_tokens.unwrap_or(0),
        tokens_out: phase_usage.usage.output_tokens.unwrap_or(0),
        cost_known: phase_usage.cost_complete && phase_usage.usage.cost_micros.is_some(),
        tokens_known: phase_usage.tokens_complete
            && phase_usage.usage.input_tokens.is_some()
            && phase_usage.usage.output_tokens.is_some(),
        occurred_at: entry.occurred_at,
        created_at: entry.created_at,
    };
    let matches_usage = |entry: &SpendLedgerEntry| same_spend(entry, &requested_for(entry));
    if let Some(entry_id) = linked_spend_entry_id {
        let linked_row = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {SPEND_ENTRY_COLUMNS} FROM spend_ledger WHERE id = $1"
        )))
        .bind(entry_id)
        .fetch_optional(tx.as_mut())
        .await?;
        let Some(linked_row) = linked_row else {
            return Err(BudgetError::Internal("reservation spend entry missing"));
        };
        let linked = map_entry_row(&linked_row)?;
        if linked.idempotency_key.starts_with("model-call:") || matches_usage(&linked) {
            return Ok(linked.idempotency_key);
        }
        if !linked_spend_provisional || linked.source != source {
            return Ok(linked.idempotency_key);
        }
        let others = other_spend_candidates(tx, run_id, reservation_id, phase, source).await?;
        if others.is_empty() {
            return Ok(linked.idempotency_key);
        }
        detach_provisional_spend_link_in_tx(tx, reservation_id, entry_id, now).await?;
        // A dedicated reservation settling first disproves the tentative assignment.
        // Move it to the sole cross-phase alternative so its estimate isn't held on
        // top of the generic spend. Same-phase calls retain their independent holds.
        if let [(other_id, other_phase)] = others.as_slice()
            && other_phase != phase
        {
            link_generic_spend_in_tx(tx, *other_id, run_id, entry_id, now).await?;
            return Ok(own_key);
        }
    }
    let own_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM spend_ledger WHERE idempotency_key = $1)")
            .bind(&own_key)
            .fetch_one(tx.as_mut())
            .await?;
    if own_exists {
        return Ok(own_key);
    }
    let unclaimed_rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {SPEND_ENTRY_COLUMNS} FROM spend_ledger s \
         WHERE s.run_id = $1 AND s.attempt = $2 AND s.source = $3 \
           AND s.idempotency_key NOT LIKE 'model-call:%' \
           AND NOT EXISTS (SELECT 1 FROM budget_reservations r WHERE r.spend_entry_id = s.id) \
         ORDER BY s.created_at ASC, s.id ASC"
    )))
    .bind(run_id)
    .bind(attempt_i32)
    .bind(source)
    .fetch_all(tx.as_mut())
    .await?;
    let unclaimed = unclaimed_rows
        .iter()
        .map(map_entry_row)
        .collect::<Result<Vec<_>, _>>()?;
    if let Some(generic) = unclaimed.iter().find(|entry| matches_usage(entry)) {
        return Ok(generic.idempotency_key.clone());
    }
    // Matching keyed usage takes the provisional row. Detaching restores the
    // previous owner's outstanding estimate unless it was released or expired.
    let provisional_rows = sqlx::query(sqlx::AssertSqlSafe(
        "SELECT s.id, \
                s.project_id, s.task_id, s.design_generation_job_id, s.run_id, s.attempt, \
                s.source, s.idempotency_key, s.bucket_date, s.cost_micros, s.tokens_in, \
                s.tokens_out, s.cost_known, s.tokens_known, s.occurred_at, s.created_at, \
                r.id AS owner_id \
         FROM spend_ledger s \
         JOIN budget_reservations r ON r.spend_entry_id = s.id AND r.spend_link_provisional = true \
         WHERE s.run_id = $1 AND s.attempt = $2 AND s.source = $3 \
           AND s.idempotency_key NOT LIKE 'model-call:%' \
           AND r.reservation_key <> $4 \
           AND (r.phase = $5 OR r.phase = 'run' OR $5 = 'run') \
         ORDER BY s.created_at ASC, s.id ASC, r.created_at ASC, r.id ASC",
    ))
    .bind(run_id)
    .bind(attempt_i32)
    .bind(source)
    .bind(reservation_key)
    .bind(phase)
    .fetch_all(tx.as_mut())
    .await?;
    for row in &provisional_rows {
        let generic = map_entry_row(row)?;
        if !matches_usage(&generic) {
            continue;
        }
        let owner_id: Uuid = row.try_get("owner_id")?;
        if detach_provisional_spend_link_in_tx(tx, owner_id, generic.id, now).await? {
            return Ok(generic.idempotency_key);
        }
    }
    if let Some(generic) = unclaimed.first() {
        // A cancelled or expired reservation can still receive late usage.
        if !other_spend_candidates(tx, run_id, reservation_id, phase, source)
            .await?
            .is_empty()
        {
            return Ok(own_key);
        }
        // Preserve conflict semantics for a differing single-reservation generic delivery.
        return Ok(generic.idempotency_key.clone());
    }
    if previous_status == "consumed" {
        let claimed_generic_exists: bool = sqlx::query_scalar(
            "SELECT EXISTS( \
                 SELECT 1 FROM budget_reservations r \
                 JOIN spend_ledger s ON s.id = r.spend_entry_id \
                 WHERE s.run_id = $1 AND s.attempt = $2 AND s.source = $3 \
                   AND s.idempotency_key NOT LIKE 'model-call:%')",
        )
        .bind(run_id)
        .bind(attempt_i32)
        .bind(source)
        .fetch_one(tx.as_mut())
        .await?;
        if claimed_generic_exists {
            return Ok(own_key);
        }
        return Err(BudgetError::IdempotencyConflict(
            "Reservation was already settled under a different source.",
        ));
    }
    Ok(own_key)
}

/// Detaches a provisional generic-delivery link from a reservation that has not actually been
/// settled yet. A generic delivery provisionally consumed the oldest matching reservation; when
/// the generic row is reassigned to the reservation whose keyed usage matches, the previous
/// owner's estimate must keep conserving capacity (or expire if it lapsed) until its own
/// settlement arrives instead of silently releasing capacity for usage that is still outstanding.
async fn detach_provisional_spend_link_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    reservation_id: Uuid,
    entry_id: Uuid,
    now: OffsetDateTime,
) -> Result<bool, BudgetError> {
    let detached = sqlx::query(
        "UPDATE budget_reservations \
         SET status = CASE \
                 WHEN status <> 'consumed' THEN status \
                 WHEN expires_at IS NOT NULL AND expires_at <= $3 THEN 'released' \
                 ELSE 'active' \
             END, \
             released_reason = CASE \
                 WHEN status <> 'consumed' THEN released_reason \
                 WHEN expires_at IS NOT NULL AND expires_at <= $3 THEN 'expired' \
                 ELSE NULL \
             END, \
             released_at = CASE \
                 WHEN status <> 'consumed' THEN released_at \
                 WHEN expires_at IS NOT NULL AND expires_at <= $3 THEN $3 \
                 ELSE NULL \
             END, \
             updated_at = $3, \
             spend_entry_id = NULL, \
             spend_link_provisional = false \
         WHERE id = $1 AND spend_entry_id = $2 AND spend_link_provisional = true",
    )
    .bind(reservation_id)
    .bind(entry_id)
    .bind(now)
    .execute(tx.as_mut())
    .await?;
    Ok(detached.rows_affected() == 1)
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
async fn record_run_phase_usage_scoped_with_key_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
    run_id: Uuid,
    attempt: u32,
    usages: &[RunPhaseUsage],
    occurred_at: OffsetDateTime,
    actor: Option<BudgetActor>,
    consume_reservation_key: Option<&str>,
    idempotency_key_override: Option<&str>,
) -> Result<Vec<SpendRecordOutcome>, BudgetError> {
    if attempt == 0 {
        return Err(BudgetError::Validation(
            "Run spend attempt must be at least 1.",
        ));
    }
    if usages.is_empty() {
        return Err(BudgetError::Validation(
            "Run spend record requires at least one usage entry.",
        ));
    }
    let run_row = sqlx::query(
        "SELECT t.project_id, r.task_id, r.attempt_number \
         FROM runs r JOIN tasks t ON t.id = r.task_id WHERE r.id = $1",
    )
    .bind(run_id)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some(run_row) = run_row else {
        return Err(BudgetError::NotFound("run"));
    };
    let run_project: Uuid = run_row.try_get("project_id")?;
    let run_task: Uuid = run_row.try_get("task_id")?;
    let run_attempt: i32 = run_row.try_get("attempt_number")?;
    let run_attempt = u32::try_from(run_attempt).map_err(|_| BudgetError::CorruptRow)?;
    if run_project != project_id || run_task != task_id || run_attempt != attempt {
        return Err(BudgetError::Validation(
            "Run spend record does not match the run/task/project.",
        ));
    }
    // Serialize spend recording and reservation consumption with budget admissions so a
    // competing admission never observes pre-settlement spend together with a consumed
    // reservation (or a released/consumed estimate that hides the actual usage).
    lock_project_budget_serialization_in_tx(tx, project_id).await?;
    let mut outcomes = Vec::with_capacity(usages.len());
    for phase in usages {
        let source = phase.source.trim();
        if source.is_empty() {
            return Err(BudgetError::Validation(
                "Spend entry source must be 1..=64 non-blank characters.",
            ));
        }
        let usage = phase.usage;
        // Known consumption subtotals are persisted exactly as observed; completeness flags are
        // stored independently and can never claim a missing numeric total is complete.
        let cost_known = phase.cost_complete && usage.cost_micros.is_some();
        let tokens_known =
            phase.tokens_complete && usage.input_tokens.is_some() && usage.output_tokens.is_some();
        let mut new_entry = NewSpendEntry {
            project_id,
            task_id: Some(task_id),
            design_generation_job_id: None,
            run_id: Some(run_id),
            attempt: Some(attempt),
            source: source.to_owned(),
            idempotency_key: idempotency_key_override.map_or_else(
                || format!("run:{run_id}:attempt:{attempt}:{source}"),
                str::to_owned,
            ),
            cost_micros: usage.cost_micros.unwrap_or(0),
            tokens_in: usage.input_tokens.unwrap_or(0),
            tokens_out: usage.output_tokens.unwrap_or(0),
            cost_known,
            tokens_known,
            occurred_at,
            created_at: occurred_at,
        };
        let mut candidate = None;
        if idempotency_key_override.is_none() {
            // A generic report has only one identity. Once used, a change to it
            // must conflict even if another reservation happens to be available.
            let existing_rows = sqlx::query(sqlx::AssertSqlSafe(format!(
                "SELECT {SPEND_ENTRY_COLUMNS} FROM spend_ledger \
                 WHERE run_id = $1 AND attempt = $2 AND source = $3 \
                 ORDER BY (idempotency_key = $4) DESC, created_at ASC, id ASC"
            )))
            .bind(run_id)
            .bind(i32::try_from(attempt).map_err(|_| BudgetError::CorruptRow)?)
            .bind(source)
            .bind(&new_entry.idempotency_key)
            .fetch_all(tx.as_mut())
            .await?;
            let existing = existing_rows
                .iter()
                .map(map_entry_row)
                .collect::<Result<Vec<_>, _>>()?;
            if let Some(matching) = existing.iter().find(|entry| same_spend(entry, &new_entry)) {
                new_entry.idempotency_key = matching.idempotency_key.clone();
            } else if consume_reservation_key.is_none()
                && existing
                    .iter()
                    .all(|row| row.idempotency_key.starts_with("model-call:"))
            {
                candidate =
                    generic_spend_candidate(tx, task_id, run_id, source, !existing.is_empty())
                        .await?;
                if !existing.is_empty() && candidate.is_none() {
                    return Err(BudgetError::IdempotencyConflict(
                        "Spend ledger entry conflicts with an existing entry for the same key.",
                    ));
                }
            } else if !existing.is_empty() {
                return Err(BudgetError::IdempotencyConflict(
                    "Spend ledger entry conflicts with an existing entry for the same key.",
                ));
            }
        }
        let outcome = append_spend_entry_in_tx(tx, &new_entry).await?;
        // Reservation consumption is idempotent and independent from whether the ledger append
        // replayed: a pre-existing identical spend row must never leave its reservation active
        // (which would double-hold capacity), while repeated delivery stays a no-op once consumed.
        if let Some(key) = consume_reservation_key {
            sqlx::query(
                "UPDATE budget_reservations \
                 SET status = CASE WHEN status = 'active' THEN 'consumed' ELSE status END, \
                     released_reason = CASE WHEN status = 'active' THEN 'completed' \
                                            ELSE released_reason END, \
                     released_at = CASE WHEN status = 'active' THEN $1 ELSE released_at END, \
                     updated_at = CASE WHEN status = 'active' THEN $1 ELSE updated_at END, \
                     run_id = COALESCE(run_id, $2), \
                     spend_entry_id = COALESCE(spend_entry_id, $4), \
                     spend_link_provisional = false \
                 WHERE reservation_key = $3 \
                   AND (run_id IS NULL OR run_id = $2) \
                   AND (status = 'active' \
                        OR (status IN ('consumed', 'released') AND spend_entry_id IS NULL) \
                        OR (status IN ('consumed', 'released') AND spend_entry_id = $4))",
            )
            .bind(occurred_at)
            .bind(run_id)
            .bind(key)
            .bind(outcome.entry.id)
            .execute(tx.as_mut())
            .await?;
        } else if !outcome.replayed
            && let Some(reservation_id) = candidate
        {
            link_generic_spend_in_tx(tx, reservation_id, run_id, outcome.entry.id, occurred_at)
                .await?;
        }
        if outcome.replayed {
            outcomes.push(outcome);
            continue;
        }

        let actor = actor.clone().unwrap_or_else(BudgetActor::system);
        let bucket_label = format_bucket_date(outcome.entry.bucket_date);
        let payload = json!({
            "project_id": project_id.to_string(),
            "task_id": task_id.to_string(),
            "run_id": run_id.to_string(),
            "attempt": attempt,
            "source": source,
            "bucket_date": bucket_label.as_str(),
            "cost_micros": outcome.entry.cost_micros,
            "tokens_in": outcome.entry.tokens_in,
            "tokens_out": outcome.entry.tokens_out,
            "cost_known": outcome.entry.cost_known,
            "tokens_known": outcome.entry.tokens_known,
        });
        append_budget_event_in_tx(
            tx,
            EVENT_BUDGET_SPEND_RECORDED,
            project_id,
            Some(task_id),
            Some(run_id),
            actor.queue_actor,
            payload,
            occurred_at,
        )
        .await?;
        let metadata = json!({
            "spend_entry_id": outcome.entry.id.to_string(),
            "task_id": task_id.to_string(),
            "run_id": run_id.to_string(),
            "attempt": attempt,
            "source": source,
            "bucket_date": bucket_label.as_str(),
            "cost_micros": outcome.entry.cost_micros,
            "tokens_in": outcome.entry.tokens_in,
            "tokens_out": outcome.entry.tokens_out,
            "cost_known": outcome.entry.cost_known,
            "tokens_known": outcome.entry.tokens_known,
        });
        record_budget_audit_in_tx(
            tx,
            &actor,
            AUDIT_BUDGET_SPEND_RECORDED,
            project_id,
            "spend_ledger_entry",
            outcome.entry.id,
            metadata,
        )
        .await?;
        outcomes.push(outcome);
    }
    Ok(outcomes)
}

/// Convenience wrapper recording one reported usage entry under `run_usage`.
///
/// # Errors
///
/// Returns validation, conflict, not-found or database errors.
pub async fn record_run_spend_with_usage_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    record: RunSpendRecord,
    usage: atrium_core::budget::ReportedUsage,
) -> Result<SpendRecordOutcome, BudgetError> {
    let source = record
        .source
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(SOURCE_RUN_USAGE)
        .to_owned();
    let mut outcomes = record_run_phase_usage_in_tx(
        tx,
        record.project_id,
        record.task_id,
        record.run_id,
        record.attempt,
        &[RunPhaseUsage::from_usage(source, usage)],
        record.occurred_at,
        record.actor,
    )
    .await?;
    Ok(outcomes.remove(0))
}

/// Records run usage spend from a worker completion inside the completion transaction.
///
/// The row is keyed by `run:<run_id>:attempt:<attempt>:<source>`; identical replays never double
/// count. Missing usage (`usage = None`) records an honest unknown entry with zero amounts.
/// Active task reservations are consumed in the same transaction and a bounded
/// `budget.spend_recorded` event + audit row are emitted once for a newly appended row.
///
/// # Errors
///
/// Returns validation, conflict, not-found or database errors.
pub async fn record_run_spend_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    record: RunSpendRecord,
) -> Result<SpendRecordOutcome, BudgetError> {
    if record.attempt == 0 {
        return Err(BudgetError::Validation(
            "Run spend attempt must be at least 1.",
        ));
    }
    let usage = match record.usage {
        Some(usage) => atrium_core::budget::ReportedUsage::known(
            usage.input_tokens,
            usage.output_tokens,
            usage.cost_micros,
        ),
        None => atrium_core::budget::ReportedUsage::UNKNOWN,
    };
    let (project, task, run, at) = (
        record.project_id,
        record.task_id,
        record.run_id,
        record.occurred_at,
    );
    // Legacy callers can reserve a task's budget in several unbound tranches
    // before creating its run. A single aggregate completion closes those holds.
    // Never sweep them for a run with its own reservation or a phase report.
    lock_project_budget_serialization_in_tx(tx, project).await?;
    let legacy = record
        .source
        .as_deref()
        .is_none_or(|s| s.trim() == SOURCE_RUN_USAGE)
        && !sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM budget_reservations WHERE run_id = $1)",
        )
        .bind(run)
        .fetch_one(tx.as_mut())
        .await?;
    let outcome = record_run_spend_with_usage_in_tx(tx, record, usage).await?;
    if legacy && !outcome.replayed {
        sqlx::query(
            "WITH tranches AS ( \
                 UPDATE budget_reservations \
                 SET status = 'consumed', released_reason = 'completed', released_at = $4, \
                     updated_at = $4, run_id = $3 \
                 WHERE project_id = $1 AND task_id = $2 AND run_id IS NULL AND phase = 'run' \
                   AND status = 'active' AND reservation_key NOT LIKE 'run-estimate:%' \
                   AND NOT EXISTS (SELECT 1 FROM runs r WHERE r.id = $3 \
                                   AND r.finished_at < budget_reservations.created_at) \
                   AND EXISTS (SELECT 1 FROM budget_reservations owner \
                               WHERE owner.spend_entry_id = $5 AND owner.phase = 'run') \
                 RETURNING id \
             ) UPDATE budget_reservations SET spend_link_provisional = false \
               WHERE spend_entry_id = $5 AND EXISTS (SELECT 1 FROM tranches)",
        )
        .bind(project)
        .bind(task)
        .bind(run)
        .bind(at)
        .bind(outcome.entry.id)
        .execute(tx.as_mut())
        .await?;
    }
    Ok(outcome)
}

/// Default ledger source for worker-reported design generation usage.
pub const SOURCE_DESIGN_GENERATION_USAGE: &str = "design_generation_usage";

/// Records actual AI usage for one `design.generate` command inside the completion/recovery
/// transaction. The idempotency key is scoped to the job + worker command so repeated deliveries
/// of the same command result (or late delivery after cancel/lease timeout) never double count,
/// while a genuinely retried job command records its own billed usage once. The matching active
/// reservation (when still active) is consumed in the same transaction; an already expired or
/// cancelled reservation is left as-is and consumption never touches a newer retry reservation.
///
/// # Errors
///
/// Returns validation, conflict, not-found or database errors.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub async fn record_design_generation_usage_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    design_generation_job_id: Uuid,
    task_id: Option<Uuid>,
    command_id: Uuid,
    attempt: Option<u32>,
    usage: atrium_core::budget::ReportedUsage,
    cost_complete: bool,
    tokens_complete: bool,
    consume_reservation_key: Option<&str>,
    occurred_at: OffsetDateTime,
    actor: Option<BudgetActor>,
) -> Result<SpendRecordOutcome, BudgetError> {
    if attempt == Some(0) {
        return Err(BudgetError::Validation(
            "Design generation spend attempt must be at least 1.",
        ));
    }
    // Serialize design-generation settlement with competing admissions exactly like run/reviewer
    // settlement so actual usage and reservation consumption become visible atomically to the
    // gate and the last available capacity cannot be over-admitted while settlement is in flight.
    lock_project_budget_serialization_in_tx(tx, project_id).await?;
    let cost_known = cost_complete && usage.cost_micros.is_some();
    let tokens_known =
        tokens_complete && usage.input_tokens.is_some() && usage.output_tokens.is_some();
    let new_entry = NewSpendEntry {
        project_id,
        task_id,
        design_generation_job_id: Some(design_generation_job_id),
        run_id: None,
        attempt,
        source: SOURCE_DESIGN_GENERATION_USAGE.to_owned(),
        idempotency_key: format!(
            "design-generation:{design_generation_job_id}:command:{command_id}:usage"
        ),
        cost_micros: usage.cost_micros.unwrap_or(0),
        tokens_in: usage.input_tokens.unwrap_or(0),
        tokens_out: usage.output_tokens.unwrap_or(0),
        cost_known,
        tokens_known,
        occurred_at,
        created_at: occurred_at,
    };
    let outcome = append_spend_entry_in_tx(tx, &new_entry).await?;
    if let Some(key) = consume_reservation_key {
        let key = key.trim();
        if !key.is_empty() {
            sqlx::query(
                "UPDATE budget_reservations \
                 SET status = 'consumed', released_reason = 'completed', \
                     released_at = $1, updated_at = $1 \
                 WHERE reservation_key = $2 AND design_generation_job_id = $3 AND status = 'active'",
            )
            .bind(occurred_at)
            .bind(key)
            .bind(design_generation_job_id)
            .execute(tx.as_mut())
            .await?;
        }
    }
    if outcome.replayed {
        return Ok(outcome);
    }

    let actor = actor.unwrap_or_else(BudgetActor::system);
    let bucket_label = format_bucket_date(outcome.entry.bucket_date);
    let mut payload = json!({
        "project_id": project_id.to_string(),
        "bucket_date": bucket_label.as_str(),
        "cost_micros": outcome.entry.cost_micros,
        "tokens_in": outcome.entry.tokens_in,
        "tokens_out": outcome.entry.tokens_out,
        "cost_known": outcome.entry.cost_known,
        "tokens_known": outcome.entry.tokens_known,
    });
    if let Some(object) = payload.as_object_mut() {
        if let Some(task_id) = task_id {
            object.insert("task_id".to_owned(), json!(task_id.to_string()));
        }
        if let Some(attempt) = attempt {
            object.insert("attempt".to_owned(), json!(attempt));
        }
    }
    append_budget_event_in_tx(
        tx,
        EVENT_BUDGET_SPEND_RECORDED,
        project_id,
        task_id,
        None,
        actor.queue_actor,
        payload,
        occurred_at,
    )
    .await?;
    let mut metadata = json!({
        "spend_entry_id": outcome.entry.id.to_string(),
        "design_generation_job_id": design_generation_job_id.to_string(),
        "command_id": command_id.to_string(),
        "source": SOURCE_DESIGN_GENERATION_USAGE,
        "bucket_date": bucket_label.as_str(),
        "cost_micros": outcome.entry.cost_micros,
        "tokens_in": outcome.entry.tokens_in,
        "tokens_out": outcome.entry.tokens_out,
        "cost_known": outcome.entry.cost_known,
        "tokens_known": outcome.entry.tokens_known,
    });
    if let Some(object) = metadata.as_object_mut() {
        if let Some(task_id) = task_id {
            object.insert("task_id".to_owned(), json!(task_id.to_string()));
        }
        if let Some(attempt) = attempt {
            object.insert("attempt".to_owned(), json!(attempt));
        }
    }
    record_budget_audit_in_tx(
        tx,
        &actor,
        AUDIT_BUDGET_SPEND_RECORDED,
        project_id,
        "spend_ledger_entry",
        outcome.entry.id,
        metadata,
    )
    .await?;
    Ok(outcome)
}

/// Aggregated recorded spend for a project, current day bucketed and optional task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpendTotals {
    /// Project lifetime recorded spend and tokens.
    pub project: SpendAmount,
    /// Current UTC day recorded spend and tokens.
    pub daily: SpendAmount,
    /// Task lifetime recorded spend and tokens (zero when no task was requested).
    pub task: SpendAmount,
    /// Unknown-cost ledger entries across the project.
    pub unknown_cost_entries: u64,
    /// Unknown-token ledger entries across the project.
    pub unknown_token_entries: u64,
    /// UTC day bucket the daily total covers.
    pub bucket_date: time::Date,
}

fn sum_i64_to_u64(value: i64) -> Result<u64, BudgetError> {
    u64::try_from(value).map_err(|_| BudgetError::CorruptRow)
}

/// Sums recorded ledger spend for one project/day/task inside a connection.
///
/// # Errors
///
/// Returns database or corrupt-row errors.
#[allow(clippy::too_many_lines)]
pub async fn sum_spend_in_conn(
    conn: &mut PgConnection,
    project_id: Uuid,
    task_id: Option<Uuid>,
    bucket_date: time::Date,
) -> Result<SpendTotals, BudgetError> {
    let row = sqlx::query(
        "SELECT \
            LEAST(COALESCE(SUM(cost_micros), 0), 9223372036854775807)::bigint AS project_cost, \
            LEAST(COALESCE(SUM(tokens_in), 0), 9223372036854775807)::bigint AS project_tokens_in, \
            LEAST(COALESCE(SUM(tokens_out), 0), 9223372036854775807)::bigint AS project_tokens_out, \
            COUNT(*) FILTER (WHERE NOT cost_known)::bigint AS unknown_cost, \
            COUNT(*) FILTER (WHERE NOT tokens_known)::bigint AS unknown_tokens, \
            LEAST(COALESCE(SUM(cost_micros) FILTER (WHERE bucket_date = $2), 0), \
                  9223372036854775807)::bigint AS daily_cost, \
            LEAST(COALESCE(SUM(tokens_in) FILTER (WHERE bucket_date = $2), 0), \
                  9223372036854775807)::bigint AS daily_tokens_in, \
            LEAST(COALESCE(SUM(tokens_out) FILTER (WHERE bucket_date = $2), 0), \
                  9223372036854775807)::bigint AS daily_tokens_out, \
            LEAST(COALESCE(SUM(cost_micros) FILTER (WHERE task_id = $3), 0), \
                  9223372036854775807)::bigint AS task_cost, \
            LEAST(COALESCE(SUM(tokens_in) FILTER (WHERE task_id = $3), 0), \
                  9223372036854775807)::bigint AS task_tokens_in, \
            LEAST(COALESCE(SUM(tokens_out) FILTER (WHERE task_id = $3), 0), \
                  9223372036854775807)::bigint AS task_tokens_out \
         FROM spend_ledger WHERE project_id = $1",
    )
    .bind(project_id)
    .bind(bucket_date)
    .bind(task_id)
    .fetch_one(&mut *conn)
    .await?;
    Ok(SpendTotals {
        project: SpendAmount::new(
            sum_i64_to_u64(row.try_get("project_cost")?)?,
            sum_i64_to_u64(row.try_get("project_tokens_in")?)?,
            sum_i64_to_u64(row.try_get("project_tokens_out")?)?,
        ),
        daily: SpendAmount::new(
            sum_i64_to_u64(row.try_get("daily_cost")?)?,
            sum_i64_to_u64(row.try_get("daily_tokens_in")?)?,
            sum_i64_to_u64(row.try_get("daily_tokens_out")?)?,
        ),
        task: SpendAmount::new(
            sum_i64_to_u64(row.try_get("task_cost")?)?,
            sum_i64_to_u64(row.try_get("task_tokens_in")?)?,
            sum_i64_to_u64(row.try_get("task_tokens_out")?)?,
        ),
        unknown_cost_entries: sum_i64_to_u64(row.try_get("unknown_cost")?)?,
        unknown_token_entries: sum_i64_to_u64(row.try_get("unknown_tokens")?)?,
        bucket_date,
    })
}

/// Sums active (non-expired) reservations for the project and optional task.
///
/// A generic run-phase delivery provisionally links its spend row to the oldest same-phase
/// reservation without knowing which reservation actually produced the usage. When another
/// same-phase reservation is still unclaimed, that ambiguity is attributed conservatively: the
/// largest outstanding estimate keeps holding capacity instead of assuming the generic usage
/// belonged to the reservation with the larger estimate. Concretely, the provisional owner adds
/// `max(0, owner_estimate - min_other_unclaimed_held_estimate)` per metric, which yields
/// `spend + sum(estimates) - min(estimate)` across the ambiguous same-phase set. The extra hold
/// disappears as soon as keyed settlement confirms or detaches the provisional link, or the
/// provisional owner expires.
///
/// # Errors
///
/// Returns database or corrupt-row errors.
#[allow(clippy::too_many_lines)]
pub async fn active_reserved_in_conn(
    conn: &mut PgConnection,
    project_id: Uuid,
    task_id: Option<Uuid>,
    now: OffsetDateTime,
) -> Result<SpendAmount, BudgetError> {
    let row = sqlx::query(
        "SELECT \
            LEAST(COALESCE(SUM(cost_micros), 0), 9223372036854775807)::bigint AS cost_micros, \
            LEAST(COALESCE(SUM(tokens), 0), 9223372036854775807)::bigint AS tokens \
         FROM budget_reservations \
         WHERE project_id = $1 AND status = 'active' \
           AND (expires_at IS NULL OR expires_at > $2) \
           AND ($3::uuid IS NULL OR task_id = $3)",
    )
    .bind(project_id)
    .bind(now)
    .bind(task_id)
    .fetch_one(&mut *conn)
    .await?;
    let mut cost_micros = sum_i64_to_u64(row.try_get("cost_micros")?)?;
    let mut tokens = sum_i64_to_u64(row.try_get("tokens")?)?;

    // Provisional generic-delivery owners keep their reservation estimate conservatively
    // attributed while another same-phase reservation could still own the generic spend row.
    let provisional_owners = sqlx::query(
        "SELECT r.reservation_key, r.run_id, r.task_id, r.cost_micros, r.tokens, \
                r.expires_at, s.source \
         FROM budget_reservations r \
         JOIN spend_ledger s ON s.id = r.spend_entry_id \
         WHERE r.project_id = $1 \
           AND r.status = 'consumed' \
           AND r.spend_link_provisional = true \
           AND ($3::uuid IS NULL OR r.task_id = $3)",
    )
    .bind(project_id)
    .bind(now)
    .bind(task_id)
    .fetch_all(&mut *conn)
    .await?;
    for owner in &provisional_owners {
        let Some(run_id) = owner.try_get::<Option<Uuid>, _>("run_id")? else {
            continue;
        };
        let owner_task_id: Option<Uuid> = owner.try_get("task_id")?;
        let owner_key: String = owner.try_get("reservation_key")?;
        let owner_cost = sum_i64_to_u64(owner.try_get("cost_micros")?)?;
        let owner_tokens = sum_i64_to_u64(owner.try_get("tokens")?)?;
        let owner_expires_at: Option<OffsetDateTime> = owner.try_get("expires_at")?;
        let owner_live = owner_expires_at.is_none_or(|expires_at| expires_at > now);
        let owner_held_cost = if owner_live { owner_cost } else { 0 };
        let owner_held_tokens = if owner_live { owner_tokens } else { 0 };
        let source: String = owner.try_get("source")?;
        let source_phase = usage_phase(&source);
        let min_others = sqlx::query(
            "SELECT COUNT(*)::bigint AS candidate_count, \
                    COALESCE(MIN(CASE WHEN status = 'active' \
                                        AND (expires_at IS NULL OR expires_at > $6) \
                                      THEN cost_micros ELSE 0 END), 0)::bigint AS min_cost, \
                    COALESCE(MIN(CASE WHEN status = 'active' \
                                        AND (expires_at IS NULL OR expires_at > $6) \
                                      THEN tokens ELSE 0 END), 0)::bigint AS min_tokens \
             FROM budget_reservations \
             WHERE project_id = $1 \
               AND (run_id = $2 \
                    OR ($5::uuid IS NOT NULL AND task_id = $5 AND run_id IS NULL \
                        AND reservation_key NOT LIKE 'run-estimate:%')) \
               AND reservation_key <> $3 \
               AND status IN ('active', 'consumed', 'released') \
               AND spend_entry_id IS NULL \
               AND phase <> 'design' \
               AND ($4::text IS NULL OR phase IN ($4::text, 'run'))",
        )
        .bind(project_id)
        .bind(run_id)
        .bind(&owner_key)
        .bind(source_phase)
        .bind(owner_task_id)
        .bind(now)
        .fetch_one(&mut *conn)
        .await?;
        let candidate_count = sum_i64_to_u64(min_others.try_get("candidate_count")?)?;
        if candidate_count == 0 {
            continue;
        }
        let min_other_cost = sum_i64_to_u64(min_others.try_get("min_cost")?)?;
        let min_other_tokens = sum_i64_to_u64(min_others.try_get("min_tokens")?)?;
        let extra_cost = owner_held_cost.saturating_sub(min_other_cost);
        let extra_tokens = owner_held_tokens.saturating_sub(min_other_tokens);
        cost_micros = cost_micros.saturating_add(extra_cost);
        tokens = tokens.saturating_add(extra_tokens);
    }
    Ok(SpendAmount::new(cost_micros, tokens, 0))
}

/// Per-task spend aggregate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskSpendTotal {
    /// Task id.
    pub task_id: Uuid,
    /// Recorded spend/tokens for the task.
    pub spend: SpendAmount,
}

/// Per-day spend aggregate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DailySpendTotal {
    /// UTC day bucket.
    pub bucket_date: time::Date,
    /// Recorded spend/tokens for the day.
    pub spend: SpendAmount,
}

/// PostgreSQL-backed spend ledger read service (for budgets, supervisor and P3-08 metrics).
#[derive(Debug, Clone)]
pub struct SpendLedgerService {
    pool: PgPool,
}

impl SpendLedgerService {
    /// Creates a read service over the shared pool.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Returns the underlying pool.
    #[must_use]
    pub const fn pool(&self) -> &PgPool {
        &self.pool
    }

    async fn require_project(
        &self,
        conn: &mut PgConnection,
        project_id: Uuid,
    ) -> Result<(), BudgetError> {
        let exists: Option<i32> = sqlx::query_scalar("SELECT 1 FROM projects WHERE id = $1")
            .bind(project_id)
            .fetch_optional(&mut *conn)
            .await?;
        if exists.is_none() {
            return Err(BudgetError::NotFound("project"));
        }
        Ok(())
    }

    /// Returns project/day spend totals at `now`.
    ///
    /// # Errors
    ///
    /// Returns not-found or storage errors.
    pub async fn project_totals(
        &self,
        project_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<SpendTotals, BudgetError> {
        let mut conn = self.pool.acquire().await?;
        self.require_project(&mut conn, project_id).await?;
        sum_spend_in_conn(&mut conn, project_id, None, utc_date_of(now)).await
    }

    /// Returns project/day/task spend totals at `now`.
    ///
    /// # Errors
    ///
    /// Returns not-found or storage errors.
    pub async fn task_totals(
        &self,
        project_id: Uuid,
        task_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<SpendTotals, BudgetError> {
        let mut conn = self.pool.acquire().await?;
        self.require_project(&mut conn, project_id).await?;
        sum_spend_in_conn(&mut conn, project_id, Some(task_id), utc_date_of(now)).await
    }

    /// Returns spend per task, optionally filtered to one UTC day bucket.
    ///
    /// # Errors
    ///
    /// Returns storage errors.
    pub async fn spend_by_task(
        &self,
        project_id: Uuid,
        bucket_date: Option<time::Date>,
    ) -> Result<Vec<TaskSpendTotal>, BudgetError> {
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query(
            "SELECT task_id, \
                LEAST(COALESCE(SUM(cost_micros), 0), 9223372036854775807)::bigint AS cost_micros, \
                LEAST(COALESCE(SUM(tokens_in), 0), 9223372036854775807)::bigint AS tokens_in, \
                LEAST(COALESCE(SUM(tokens_out), 0), 9223372036854775807)::bigint AS tokens_out \
             FROM spend_ledger \
             WHERE project_id = $1 AND task_id IS NOT NULL \
               AND ($2::date IS NULL OR bucket_date = $2) \
             GROUP BY task_id ORDER BY task_id",
        )
        .bind(project_id)
        .bind(bucket_date)
        .fetch_all(&mut *conn)
        .await?;
        let mut totals = Vec::with_capacity(rows.len());
        for row in &rows {
            totals.push(TaskSpendTotal {
                task_id: row.try_get("task_id")?,
                spend: SpendAmount::new(
                    sum_i64_to_u64(row.try_get("cost_micros")?)?,
                    sum_i64_to_u64(row.try_get("tokens_in")?)?,
                    sum_i64_to_u64(row.try_get("tokens_out")?)?,
                ),
            });
        }
        Ok(totals)
    }

    /// Returns spend per UTC day for the inclusive date range `[from, to]`.
    ///
    /// # Errors
    ///
    /// Returns storage errors.
    pub async fn spend_by_day(
        &self,
        project_id: Uuid,
        from: time::Date,
        to: time::Date,
    ) -> Result<Vec<DailySpendTotal>, BudgetError> {
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query(
            "SELECT bucket_date, \
                LEAST(COALESCE(SUM(cost_micros), 0), 9223372036854775807)::bigint AS cost_micros, \
                LEAST(COALESCE(SUM(tokens_in), 0), 9223372036854775807)::bigint AS tokens_in, \
                LEAST(COALESCE(SUM(tokens_out), 0), 9223372036854775807)::bigint AS tokens_out \
             FROM spend_ledger WHERE project_id = $1 AND bucket_date BETWEEN $2 AND $3 \
             GROUP BY bucket_date ORDER BY bucket_date",
        )
        .bind(project_id)
        .bind(from)
        .bind(to)
        .fetch_all(&mut *conn)
        .await?;
        let mut totals = Vec::with_capacity(rows.len());
        for row in &rows {
            totals.push(DailySpendTotal {
                bucket_date: row.try_get("bucket_date")?,
                spend: SpendAmount::new(
                    sum_i64_to_u64(row.try_get("cost_micros")?)?,
                    sum_i64_to_u64(row.try_get("tokens_in")?)?,
                    sum_i64_to_u64(row.try_get("tokens_out")?)?,
                ),
            });
        }
        Ok(totals)
    }

    /// Lists ledger entries newest-first with keyset cursor pagination and filters.
    ///
    /// # Errors
    ///
    /// Returns validation, invalid-cursor or storage errors.
    #[allow(clippy::too_many_lines)]
    pub async fn list_entries(
        &self,
        project_id: Uuid,
        query: &SpendLedgerQuery,
    ) -> Result<SpendLedgerPage, BudgetError> {
        use atrium_contracts::validation::Validate;
        query
            .validate()
            .map_err(|_| BudgetError::Validation("Invalid spend ledger query."))?;
        let limit = query.limit.unwrap_or(50);
        if !(1..=200).contains(&limit) {
            return Err(BudgetError::Validation("Limit must be between 1 and 200."));
        }
        let scope = format!(
            "spend:v1:project={}:task={}:run={}:date={}:source={}",
            project_id,
            query.task_id.map_or_else(String::new, |id| id.to_string()),
            query.run_id.map_or_else(String::new, |id| id.to_string()),
            query
                .bucket_date
                .as_ref()
                .map_or("", SpendBucketDate::as_str),
            query.source.as_deref().unwrap_or_default()
        );
        let cursor = query
            .cursor
            .as_deref()
            .map(|value| decode_cursor(value, &scope).map_err(|_| BudgetError::InvalidCursor))
            .transpose()?;
        let cursor_time = cursor
            .map(|position| {
                datetime_from_micros(position.key).map_err(|_| BudgetError::InvalidCursor)
            })
            .transpose()?;
        let cursor_id = cursor.map(|position| position.id);
        let bucket_date = query
            .bucket_date
            .as_ref()
            .map(|date| parse_bucket_date(date.as_str()))
            .transpose()?;
        let mut builder = QueryBuilder::<Postgres>::new(format!(
            "SELECT {SPEND_ENTRY_COLUMNS} FROM spend_ledger WHERE project_id = "
        ));
        builder.push_bind(project_id);
        if let Some(task_id) = query.task_id {
            builder.push(" AND task_id = ").push_bind(task_id.as_uuid());
        }
        if let Some(run_id) = query.run_id {
            builder.push(" AND run_id = ").push_bind(run_id.as_uuid());
        }
        if let Some(bucket_date) = bucket_date {
            builder.push(" AND bucket_date = ").push_bind(bucket_date);
        }
        if let Some(source) = query.source.as_deref() {
            builder.push(" AND source = ").push_bind(source.trim());
        }
        if let (Some(created_at), Some(id)) = (cursor_time, cursor_id) {
            builder
                .push(" AND (created_at, id) < (")
                .push_bind(created_at)
                .push(", ")
                .push_bind(id)
                .push(")");
        }
        builder
            .push(" ORDER BY created_at DESC, id DESC LIMIT ")
            .push_bind(i64::from(limit) + 1);
        let mut conn = self.pool.acquire().await?;
        let rows = builder.build().fetch_all(&mut *conn).await?;
        let page_size = usize::try_from(limit).map_err(|_| BudgetError::Internal("limit"))?;
        let has_more = rows.len() > page_size;
        let mut items = Vec::with_capacity(rows.len().min(page_size));
        let mut last_position = None;
        for row in rows.iter().take(page_size) {
            let entry = map_entry_row(row)?;
            let key = datetime_micros(entry.created_at)
                .map_err(|_| BudgetError::Internal("cursor key"))?;
            last_position = Some(CursorPosition { key, id: entry.id });
            items.push(entry.to_view()?);
        }
        let next_cursor = if has_more {
            last_position
                .map(|position| {
                    encode_cursor(&scope, position)
                        .map_err(|_| BudgetError::Internal("cursor encode"))
                })
                .transpose()?
        } else {
            None
        };
        Ok(CursorPage::new(items, next_cursor))
    }
}

/// Record one authenticated dispatch. A late charge links to the released hold
/// without changing its cancellation/expiry history or producing a second event.
pub(crate) async fn record_capture_usage_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    command: Uuid,
    usage: Option<&atrium_contracts::capture_chat::Usage>,
    now: OffsetDateTime,
) -> Result<(), BudgetError> {
    lock_project_budget_serialization_in_tx(tx, project).await?;
    let input = usage.and_then(|u| u.tokens_in);
    let output = usage.and_then(|u| u.tokens_out);
    let cost = usage.and_then(|u| u.cost_micros);
    let entry = NewSpendEntry {
        project_id: project,
        task_id: None,
        design_generation_job_id: None,
        run_id: None,
        attempt: None,
        source: "capture_chat_usage".to_owned(),
        idempotency_key: format!("capture:{command}"),
        cost_micros: cost.unwrap_or_default(),
        tokens_in: input.unwrap_or_default(),
        tokens_out: output.unwrap_or_default(),
        cost_known: cost.is_some() && usage.is_some_and(|u| u.cost_complete),
        tokens_known: input.is_some()
            && output.is_some()
            && usage.is_some_and(|u| u.tokens_complete),
        occurred_at: now,
        created_at: now,
    };
    let outcome = append_owned_spend(tx, &entry, Some(command)).await?;
    let linked=sqlx::query("UPDATE budget_reservations SET spend_entry_id=$1,
        status=CASE WHEN status='active' THEN 'consumed' ELSE status END,
        released_reason=coalesce(released_reason,'completed'),released_at=coalesce(released_at,$2),updated_at=$2
        WHERE capture_command_id=$3 AND project_id=$4 AND phase='capture' AND spend_entry_id IS NULL")
        .bind(outcome.entry.id).bind(now).bind(command).bind(project).execute(tx.as_mut()).await?;
    if outcome.replayed {
        return Ok(());
    }
    if linked.rows_affected() != 1 {
        return Err(BudgetError::Conflict("No matching capture reservation."));
    }
    let actor = BudgetActor::system();
    let metadata = json!({"project_id":project,"command_id":command,"source":entry.source,
        "spend_entry_id":outcome.entry.id,"bucket_date":format_bucket_date(outcome.entry.bucket_date),
        "cost_micros":entry.cost_micros,"tokens_in":entry.tokens_in,"tokens_out":entry.tokens_out,
        "cost_known":entry.cost_known,"tokens_known":entry.tokens_known});
    append_budget_event_in_tx(
        tx,
        EVENT_BUDGET_SPEND_RECORDED,
        project,
        None,
        None,
        actor.queue_actor,
        metadata.clone(),
        now,
    )
    .await?;
    record_budget_audit_in_tx(
        tx,
        &actor,
        AUDIT_BUDGET_SPEND_RECORDED,
        project,
        "spend_ledger_entry",
        outcome.entry.id,
        metadata,
    )
    .await?;
    Ok(())
}

//! Append-only, idempotent spend ledger service, run-completion hook and read queries.
//!
//! The ledger is the canonical spend record for budgets and metrics. Entries are immutable
//! (database trigger rejects UPDATE/DELETE/TRUNCATE) and keyed uniquely by run/attempt/source and
//! an explicit idempotency key, so duplicate or concurrent worker result completions never double
//! count. Missing provider cost/token usage is recorded honestly as a row with `cost_known = false`
//! / `tokens_known = false` and zero amounts; no estimates are fabricated.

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

/// Audit action recorded when a spend entry is appended to the ledger.
pub const AUDIT_BUDGET_SPEND_RECORDED: &str = "budget.spend_recorded";

/// Default ledger source for worker-reported run usage.
pub const SOURCE_RUN_USAGE: &str = "run_usage";

const SPEND_ENTRY_COLUMNS: &str = concat!(
    "id, project_id, task_id, run_id, attempt, source, idempotency_key, bucket_date, ",
    "cost_micros, tokens_in, tokens_out, cost_known, tokens_known, occurred_at, created_at"
);

/// Stored append-only spend ledger row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpendLedgerEntry {
    /// Entry id.
    pub id: Uuid,
    /// Owning project.
    pub project_id: Uuid,
    /// Owning task.
    pub task_id: Uuid,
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
            task_id: TaskId::from_uuid(self.task_id),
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
    /// Owning task.
    pub task_id: Uuid,
    /// Owning run, when tied to a run.
    pub run_id: Option<Uuid>,
    /// Run attempt number, required when `run_id` is set.
    pub attempt: Option<u32>,
    /// Source discriminator (`run_usage`, `adjustment`, ...).
    pub source: String,
    /// Unique idempotency key.
    pub idempotency_key: String,
    /// Cost in integer micro-units (zero when `cost_known` is false).
    pub cost_micros: u64,
    /// Input tokens (zero when `tokens_known` is false).
    pub tokens_in: u64,
    /// Output tokens (zero when `tokens_known` is false).
    pub tokens_out: u64,
    /// Whether cost was reported.
    pub cost_known: bool,
    /// Whether token counts were reported.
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

fn validate_entry(entry: &NewSpendEntry) -> Result<(), BudgetError> {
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
    if (!entry.cost_known && entry.cost_micros != 0)
        || (!entry.tokens_known && (entry.tokens_in != 0 || entry.tokens_out != 0))
    {
        return Err(BudgetError::Validation(
            "Unknown cost/token entries must store zero amounts.",
        ));
    }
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
        && existing.run_id == requested.run_id
        && existing.attempt == requested.attempt
        && existing.source == requested.source.trim()
        && existing.bucket_date == utc_date_of(requested.occurred_at)
        && existing.cost_micros == requested.cost_micros
        && existing.tokens_in == requested.tokens_in
        && existing.tokens_out == requested.tokens_out
        && existing.cost_known == requested.cost_known
        && existing.tokens_known == requested.tokens_known
}

/// Appends one spend ledger row inside a transaction, idempotently keyed by `idempotency_key` and
/// `(run_id, attempt, source)`.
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
    validate_entry(entry)?;
    let task_project: Option<Uuid> =
        sqlx::query_scalar("SELECT project_id FROM tasks WHERE id = $1")
            .bind(entry.task_id)
            .fetch_optional(tx.as_mut())
            .await?;
    if task_project != Some(entry.project_id) {
        return Err(BudgetError::Validation(
            "Spend entry task does not belong to the project.",
        ));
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
        if run_task != entry.task_id || entry.attempt != Some(run_attempt) {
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
            (id, project_id, task_id, run_id, attempt, source, idempotency_key, bucket_date, \
             cost_micros, tokens_in, tokens_out, cost_known, tokens_known, occurred_at, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15) \
         ON CONFLICT DO NOTHING RETURNING {SPEND_ENTRY_COLUMNS}"
    );
    let inserted = sqlx::query(sqlx::AssertSqlSafe(insert_sql))
        .bind(id)
        .bind(entry.project_id)
        .bind(entry.task_id)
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
         ORDER BY created_at ASC, id ASC LIMIT 1"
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
#[allow(clippy::too_many_lines)]
pub async fn record_run_spend_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    record: RunSpendRecord,
) -> Result<SpendRecordOutcome, BudgetError> {
    if record.attempt == 0 {
        return Err(BudgetError::Validation(
            "Run spend attempt must be at least 1.",
        ));
    }
    let run_row = sqlx::query(
        "SELECT t.project_id, r.task_id, r.attempt_number \
         FROM runs r JOIN tasks t ON t.id = r.task_id WHERE r.id = $1",
    )
    .bind(record.run_id)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some(run_row) = run_row else {
        return Err(BudgetError::NotFound("run"));
    };
    let project_id: Uuid = run_row.try_get("project_id")?;
    let task_id: Uuid = run_row.try_get("task_id")?;
    let run_attempt: i32 = run_row.try_get("attempt_number")?;
    let run_attempt = u32::try_from(run_attempt).map_err(|_| BudgetError::CorruptRow)?;
    if project_id != record.project_id || task_id != record.task_id || run_attempt != record.attempt
    {
        return Err(BudgetError::Validation(
            "Run spend record does not match the run/task/project.",
        ));
    }
    let source = record
        .source
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(SOURCE_RUN_USAGE)
        .to_owned();
    let (cost_micros, tokens_in, tokens_out, cost_known, tokens_known) = match record.usage {
        Some(usage) => (
            usage.cost_micros,
            usage.input_tokens,
            usage.output_tokens,
            true,
            true,
        ),
        None => (0, 0, 0, false, false),
    };
    let idempotency_key = format!(
        "run:{}:attempt:{}:{}",
        record.run_id, record.attempt, source
    );
    let new_entry = NewSpendEntry {
        project_id: record.project_id,
        task_id: record.task_id,
        run_id: Some(record.run_id),
        attempt: Some(record.attempt),
        source: source.clone(),
        idempotency_key,
        cost_micros,
        tokens_in,
        tokens_out,
        cost_known,
        tokens_known,
        occurred_at: record.occurred_at,
        created_at: record.occurred_at,
    };
    let outcome = append_spend_entry_in_tx(tx, &new_entry).await?;
    if outcome.replayed {
        return Ok(outcome);
    }
    sqlx::query(
        "UPDATE budget_reservations SET status = 'consumed', released_reason = 'completed', \
             released_at = $2, updated_at = $2, \
             run_id = COALESCE(run_id, $3) \
         WHERE task_id = $1 AND status = 'active'",
    )
    .bind(record.task_id)
    .bind(record.occurred_at)
    .bind(record.run_id)
    .execute(tx.as_mut())
    .await?;

    let actor = record.actor.unwrap_or_else(BudgetActor::system);
    let bucket_label = format_bucket_date(outcome.entry.bucket_date);
    let payload = json!({
        "project_id": record.project_id.to_string(),
        "task_id": record.task_id.to_string(),
        "run_id": record.run_id.to_string(),
        "attempt": record.attempt,
        "source": source.as_str(),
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
        record.project_id,
        Some(record.task_id),
        Some(record.run_id),
        actor.queue_actor,
        payload,
        record.occurred_at,
    )
    .await?;
    let metadata = json!({
        "spend_entry_id": outcome.entry.id.to_string(),
        "task_id": record.task_id.to_string(),
        "run_id": record.run_id.to_string(),
        "attempt": record.attempt,
        "source": source.as_str(),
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
        record.project_id,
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
/// # Errors
///
/// Returns database or corrupt-row errors.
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
    let cost_micros = sum_i64_to_u64(row.try_get("cost_micros")?)?;
    let tokens = sum_i64_to_u64(row.try_get("tokens")?)?;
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
             WHERE project_id = $1 AND ($2::date IS NULL OR bucket_date = $2) \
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

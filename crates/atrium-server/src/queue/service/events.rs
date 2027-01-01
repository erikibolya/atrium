//! Validate the incoming batch once and check replay under the command lock.

use serde_json::Value;
use sqlx::{PgConnection, types::Json};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::queue::QueueError;
use crate::queue::model::{
    MAX_EVENT_BATCH_SIZE, MAX_PAYLOAD_BYTES, WorkerEventInput, normalize_object_payload,
    validate_event_type,
};

#[derive(serde::Serialize)]
pub(super) struct NormalizedEvent<'a> {
    pub worker_seq: u64,
    pub event_type: &'a str,
    pub payload: Value,
    // Occurrence time is recorded on first delivery only.
    #[serde(skip)]
    pub occurred_at: OffsetDateTime,
}

pub(super) fn normalize(
    batch: &[WorkerEventInput],
) -> Result<Vec<NormalizedEvent<'_>>, QueueError> {
    if batch.is_empty() || batch.len() > MAX_EVENT_BATCH_SIZE {
        return Err(QueueError::Validation(
            "Event batch must contain between 1 and 200 events.",
        ));
    }
    let mut normalized = Vec::with_capacity(batch.len());
    let mut previous_seq = 0_u64;
    for event in batch {
        if event.worker_seq == 0 {
            return Err(QueueError::Validation("worker_seq starts at 1."));
        }
        if event.worker_seq <= previous_seq {
            return Err(QueueError::Validation(
                "worker_seq must strictly increase within a batch.",
            ));
        }
        validate_event_type(&event.event_type)?;
        normalized.push(NormalizedEvent {
            worker_seq: event.worker_seq,
            event_type: &event.event_type,
            payload: normalize_object_payload(&event.payload, MAX_PAYLOAD_BYTES)?,
            occurred_at: event.occurred_at,
        });
        previous_seq = event.worker_seq;
    }
    Ok(normalized)
}

pub(super) async fn check_prefix(
    conn: &mut PgConnection,
    command: Uuid,
    batch: &[NormalizedEvent<'_>],
) -> Result<u64, QueueError> {
    // events_command_worker_seq_key supplies both the last sequence and the
    // individual replay lookups. A fresh batch never reads old log bodies.
    let last: i64 = sqlx::query_scalar(
        "SELECT COALESCE(max(worker_seq), 0) FROM events
         WHERE command_id=$1 AND worker_seq IS NOT NULL",
    )
    .bind(command)
    .fetch_one(&mut *conn)
    .await?;
    let last = u64::try_from(last).map_err(|_| QueueError::CorruptRow("worker sequence"))?;
    let count = batch.partition_point(|event| event.worker_seq <= last);
    if count > 0 {
        // Compare both sides as PostgreSQL prints them. Decimal exponents can
        // decode as integers in Rust, and jsonb equality alone loses 1 vs 1.0.
        let (present, matches): (i64, bool) = sqlx::query_as(
            r#"SELECT count(e.worker_seq),
                      COALESCE(bool_and(e.type=b.event_type AND
                          e.payload::text COLLATE "C" = b.payload::text), false)
               FROM jsonb_to_recordset($2::jsonb) AS b(worker_seq bigint, event_type text, payload jsonb)
               LEFT JOIN events e ON e.command_id=$1 AND e.worker_seq=b.worker_seq"#,
        )
        .bind(command)
        .bind(Json(&batch[..count]))
        .fetch_one(conn)
        .await?;
        if usize::try_from(present) != Ok(count) {
            return Err(QueueError::Validation(
                "Worker event sequence must increase without gaps.",
            ));
        }
        if !matches {
            return Err(QueueError::IdempotencyConflict(
                "Worker event sequence was reused with a different payload.",
            ));
        }
    }
    Ok(last)
}

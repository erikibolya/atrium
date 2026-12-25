//! Per-actor/route idempotency cache helpers for MCP write tools.
//!
//! MCP reuses the existing generic `knowledge_idempotency_keys` table (migration 0006) with
//! MCP-namespaced actor/route keys instead of adding another cache table. The row is claimed in
//! the same transaction as the domain mutation and completed with a tiny JSON pointer to the
//! created resource; concurrent duplicates block on the primary key and then replay or conflict.

use serde_json::Value;
use sqlx::types::Json;
use sqlx::{Postgres, Row, Transaction};
use time::{Duration, OffsetDateTime};

/// Idempotency cache TTL (24 hours per CONTRACTS §1.4).
pub(crate) const IDEMPOTENCY_TTL: Duration = Duration::hours(24);

/// Result of claiming an idempotency key inside a transaction.
pub(crate) enum ClaimOutcome {
    /// Key is newly claimed; the caller must perform the mutation and complete the row.
    Proceed,
    /// Key was already completed with the stored response body.
    Replay(Value),
}

/// Errors returned by the MCP idempotency cache helpers.
pub(crate) enum IdempotencyError {
    /// Same key was reused with a different request hash.
    Conflict,
    /// Stored idempotency row is incomplete or could not be completed.
    Incomplete,
    /// PostgreSQL operation failed.
    Database(sqlx::Error),
}

impl From<sqlx::Error> for IdempotencyError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

/// Computes the canonical request fingerprint for an MCP mutation.
pub(crate) fn request_hash(route: &str, canonical_body: &[u8]) -> String {
    crate::knowledge::request_fingerprint(&[route.as_bytes(), canonical_body])
}

/// Claims `key` for `actor_key`+`route` or returns the previous completed response.
///
/// # Errors
///
/// Returns [`IdempotencyError::Conflict`] when the key was reused with a different request hash,
/// [`IdempotencyError::Incomplete`] for corrupt cache rows, or [`IdempotencyError::Database`].
pub(crate) async fn claim_or_replay(
    tx: &mut Transaction<'_, Postgres>,
    actor_key: &str,
    route: &str,
    key: &str,
    hash: &str,
    now: OffsetDateTime,
) -> Result<ClaimOutcome, IdempotencyError> {
    let expired_before = now - IDEMPOTENCY_TTL;
    sqlx::query(
        "DELETE FROM knowledge_idempotency_keys \
         WHERE actor_key = $1 AND route = $2 AND idempotency_key = $3 AND created_at <= $4",
    )
    .bind(actor_key)
    .bind(route)
    .bind(key)
    .bind(expired_before)
    .execute(tx.as_mut())
    .await?;
    let inserted: Option<String> = sqlx::query_scalar(
        "INSERT INTO knowledge_idempotency_keys \
            (actor_key, route, idempotency_key, request_hash, created_at) \
         VALUES ($1, $2, $3, $4, $5) \
         ON CONFLICT (actor_key, route, idempotency_key) DO NOTHING \
         RETURNING idempotency_key",
    )
    .bind(actor_key)
    .bind(route)
    .bind(key)
    .bind(hash)
    .bind(now)
    .fetch_optional(tx.as_mut())
    .await?;
    if inserted.is_some() {
        return Ok(ClaimOutcome::Proceed);
    }
    let row = sqlx::query(
        "SELECT request_hash, response_status, response_body FROM knowledge_idempotency_keys \
         WHERE actor_key = $1 AND route = $2 AND idempotency_key = $3 FOR UPDATE",
    )
    .bind(actor_key)
    .bind(route)
    .bind(key)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some(row) = row else {
        return Err(IdempotencyError::Incomplete);
    };
    let stored_hash: String = row.try_get("request_hash")?;
    if stored_hash != hash {
        return Err(IdempotencyError::Conflict);
    }
    let status: Option<i32> = row.try_get("response_status")?;
    let body: Option<Json<Value>> = row.try_get("response_body")?;
    match (status, body) {
        (Some(_), Some(body)) => Ok(ClaimOutcome::Replay(body.0)),
        _ => Err(IdempotencyError::Incomplete),
    }
}

/// Completes a claimed key with the JSON response pointer object.
///
/// # Errors
///
/// Returns [`IdempotencyError::Incomplete`] when the claim row was not updated exactly once or
/// [`IdempotencyError::Database`].
pub(crate) async fn finish(
    tx: &mut Transaction<'_, Postgres>,
    actor_key: &str,
    route: &str,
    key: &str,
    hash: &str,
    response: &Value,
) -> Result<(), IdempotencyError> {
    let updated = sqlx::query(
        "UPDATE knowledge_idempotency_keys \
         SET response_status = 200, response_body = $4 \
         WHERE actor_key = $1 AND route = $2 AND idempotency_key = $3 \
           AND request_hash = $5 AND response_status IS NULL",
    )
    .bind(actor_key)
    .bind(route)
    .bind(key)
    .bind(Json(response))
    .bind(hash)
    .execute(tx.as_mut())
    .await?;
    if updated.rows_affected() != 1 {
        return Err(IdempotencyError::Incomplete);
    }
    Ok(())
}

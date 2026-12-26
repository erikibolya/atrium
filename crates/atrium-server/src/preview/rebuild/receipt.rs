//! A single preview job can serve several callers and change without a
//! study revision. Bind each submission to the view it actually returned.
use super::{PreviewRebuildRecord, rebuild_job_view};
use crate::api::access::authorize_project_conn;
use crate::api::http::database_error;
use crate::artifacts::sha256_hex;
use crate::authz::Capability;
use crate::design::artifacts::Inspection;
use crate::design::mutation::DesignWrite;
use crate::error::{ApiError, ApiResult, ErrorCode};
use atrium_contracts::preview::PreviewRebuildResponse;
use sqlx::{Postgres, Transaction};

pub(super) enum Receipt<'a> {
    Started,
    Joined,
    Replay(Option<&'a str>),
}

pub(super) async fn acknowledge(
    mut tx: Transaction<'_, Postgres>,
    write: &DesignWrite<'_>,
    inspection: Inspection<'_>,
    record: &PreviewRebuildRecord,
    key_hash: Option<&str>,
    request_hash: &str,
    receipt: Receipt<'_>,
) -> ApiResult<PreviewRebuildResponse> {
    let job = rebuild_job_view(record)?;
    let digest = sha256_hex(&serde_json::to_vec(&job).map_err(|_| ApiError::internal_error())?);
    let needs_read = match receipt {
        Receipt::Started => false,
        Receipt::Joined => true,
        Receipt::Replay(original) => original != Some(digest.as_str()),
    };
    if needs_read {
        authorize_project_conn(
            tx.as_mut(),
            write.actor,
            record.project_id,
            Capability::DesignRead,
            &["design:read"],
        )
        .await?;
    }
    if let Some(key) = key_hash {
        let inserted = sqlx::query(
            "INSERT INTO preview_rebuild_idempotency_keys(key_hash,request_hash,job_id,response_hash)
             VALUES($1,$2,$3,$4) ON CONFLICT DO NOTHING",
        )
        .bind(key)
        .bind(request_hash)
        .bind(record.id)
        .bind(digest)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        // Same-variant submissions serialize on the study. A different
        // variant racing for this key must roll back its dispatch.
        if inserted.rows_affected() != 1 {
            return Err(ApiError::new(
                ErrorCode::IdempotencyConflict,
                "Rebuild request key is already in use.",
            ));
        }
    }
    write.commit(tx, inspection).await?;
    Ok(PreviewRebuildResponse {
        job,
        replayed: !matches!(receipt, Receipt::Started),
    })
}

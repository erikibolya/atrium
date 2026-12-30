//! Both endpoints resolve the same original capture, never arbitrary P4 ids,
//! derived previews, traces, active content or client-supplied storage keys.
use std::io::Cursor;

use atrium_contracts::migration::export::ExportArtifact;
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

use super::{data::VISIBLE, limit};
use crate::AppState;
use crate::api::http::conflict_error;
use crate::artifacts::storage::{parse_content_hash, storage_key_for};
use crate::error::{ApiError, ApiResult};

#[derive(sqlx::FromRow, Clone, PartialEq, Eq)]
pub(super) struct Source {
    id: Uuid,
    kind: String,
    sha256: String,
    storage_key: String,
    size_bytes: i64,
    media_width: i32,
    media_height: i32,
    revision: i64,
    retention_until: Option<OffsetDateTime>,
}

pub(super) async fn sources(
    conn: &mut PgConnection,
    project: Uuid,
    now: OffsetDateTime,
    id: Option<Uuid>,
    lock: bool,
) -> ApiResult<Vec<Source>> {
    // The second pass runs in the audit transaction. Protect the original
    // artifact and link until the final credential check completes.
    let locks = if lock { "FOR SHARE OF a NOWAIT" } else { "" };
    let sql = format!("{VISIBLE}
        SELECT a.id,a.kind,a.sha256,a.storage_key,a.size_bytes,c.media_width,c.media_height,a.revision,a.retention_until
        FROM captures c JOIN rounds r ON r.id=c.round_id AND r.capture_id=c.id
        JOIN artifacts a ON a.id=c.media_artifact_id
        JOIN projects p ON p.id=a.project_id AND p.deleted_at IS NULL
        WHERE ($3::uuid IS NULL OR a.id=$3) AND c.kind='screenshot' AND c.source IN ('extension','desktop')
        AND NOT a.active_content AND a.mime='image/png'
        AND a.task_id IS NOT DISTINCT FROM c.task_id AND a.run_id IS NOT DISTINCT FROM c.run_id
        AND ((a.kind='capture_media' AND a.source='upload' AND a.uploaded_by=c.created_by_account_id
            AND a.security_flags='{{}}' AND a.metadata='{{}}'
            AND EXISTS (SELECT FROM visual_round_artifacts l WHERE l.round_id=r.id
                AND l.kind='screenshot' AND l.artifact_id=a.id {locks_link}))
          OR (a.kind='screenshot' AND a.source='legacy_import' AND c.source_client='legacy-import'
            AND a.security_flags='{{\"active_content\":false,\"secret_scanned\":false}}'
            AND a.metadata=jsonb_build_object('media',jsonb_build_object('width',c.media_width,'height',c.media_height))
            AND EXISTS (SELECT FROM legacy_id_map m JOIN legacy_import_history h USING(atrium_id)
                JOIN legacy_import_batches b USING(plan_sha256,source_system)
                WHERE m.atrium_id=a.id AND m.source_system='redline' AND m.entity_kind='artifact'
                AND b.imported_by=a.uploaded_by AND h.project_id=a.project_id
                AND h.record @> jsonb_build_object('capture_id',c.id,'round_id',r.id,'kind',a.kind,
                    'sha256',a.sha256,'size_bytes',a.size_bytes,'mime',a.mime))))
        AND NOT EXISTS (SELECT FROM visual_derived_artifacts d WHERE d.artifact_id=a.id)
        ORDER BY a.id LIMIT 1025 {locks}",locks_link=if lock {"FOR SHARE OF l NOWAIT"} else {""});
    let rows = sqlx::query_as::<_, Source>(sqlx::AssertSqlSafe(sql))
        .bind(project)
        .bind(now)
        .bind(id)
        .fetch_all(conn)
        .await
        .map_err(|error| crate::api::http::lock_error(&error))?;
    if rows.len() > 1024 {
        return Err(limit());
    }
    if id.is_some() && rows.is_empty() {
        return Err(ApiError::not_found());
    }
    if rows.windows(2).any(|pair| pair[0].id == pair[1].id) {
        return Err(invalid());
    }
    Ok(rows)
}

fn invalid() -> ApiError {
    conflict_error("Project artifact verification failed.")
}

impl Source {
    pub(super) fn live(&self, now: OffsetDateTime) -> bool {
        self.retention_until.is_none_or(|end| end > now)
    }

    pub(super) async fn verified(
        &self,
        state: &AppState,
        budget: &mut u64,
    ) -> ApiResult<Option<(ExportArtifact, Vec<u8>)>> {
        let size = u64::try_from(self.size_bytes).map_err(|_| invalid())?;
        let store = state.artifact_store().clone();
        let config = store.config();
        if size
            > config
                .effective_max_bytes("image/png")
                .min(25 * 1024 * 1024)
        {
            return Err(limit());
        }
        *budget = budget.checked_sub(size).ok_or_else(limit)?;
        let width = u32::try_from(self.media_width).map_err(|_| invalid())?;
        let height = u32::try_from(self.media_height).map_err(|_| invalid())?;
        if width.max(height) > config.max_image_dimension
            || u64::from(width) * u64::from(height) > config.max_image_pixels.min(32_000_000)
        {
            return Err(limit());
        }
        let digest = self.sha256.clone();
        let key = storage_key_for(parse_content_hash(&digest).map_err(|_| invalid())?);
        if key != self.storage_key {
            return Err(invalid());
        }
        let bytes = tokio::task::spawn_blocking(move || {
            let bytes = store
                .read_blob_verified(&key, &digest, Some(size))
                .map_err(|_| invalid())?;
            Ok::<_, ApiError>(clean_png(&bytes, width, height)?.then_some(bytes))
        })
        .await
        .map_err(|_| invalid())??;
        Ok(bytes.map(|bytes| {
            (
                ExportArtifact {
                    artifact_id: self.id,
                    sha256: self.sha256.clone(),
                    size_bytes: size,
                    mime: "image/png".into(),
                    kind: self.kind.clone(),
                },
                bytes,
            )
        }))
    }
}

// Reject invalid framing, dimensions, compression and trailing payloads.
// Skip valid images carrying arbitrary metadata rather than rewriting the blob.
fn clean_png(bytes: &[u8], width: u32, height: u32) -> ApiResult<bool> {
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(invalid());
    }
    let mut rest = &bytes[8..];
    let mut clean = true;
    loop {
        let header = rest.get(..8).ok_or_else(invalid)?;
        let length = u32::from_be_bytes(header[..4].try_into().map_err(|_| invalid())?) as usize;
        rest = rest
            .get(length.checked_add(12).ok_or_else(invalid)?..)
            .ok_or_else(invalid)?;
        match &header[4..] {
            b"IHDR" | b"IDAT" | b"PLTE" | b"tRNS" | b"sRGB" | b"gAMA" | b"pHYs" | b"cHRM" => {}
            b"IEND" if rest.is_empty() && length == 0 => break,
            b"IEND" => return Err(invalid()),
            _ => clean = false,
        }
    }
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.ignore_checksums(false);
    let mut reader = decoder.read_info().map_err(|_| invalid())?;
    let info = reader.info();
    if (info.width, info.height) != (width, height) {
        return Err(invalid());
    }
    if info.is_animated() || info.interlaced {
        return Ok(false);
    }
    for _ in 0..height {
        reader
            .next_row()
            .map_err(|_| invalid())?
            .ok_or_else(invalid)?;
    }
    reader.finish().map_err(|_| invalid())?;
    // Even valid compressed data can carry printable credentials. Reject
    // recognisable strings; the operator must still review rendered pixels.
    for run in bytes
        .split(|byte| !byte.is_ascii_graphic() && *byte != b' ')
        .filter(|run| run.len() >= 8)
    {
        let text = std::str::from_utf8(run).map_err(|_| invalid())?;
        if text.len() > 4096 || atrium_core::redaction::redact_text(text) != text {
            return Ok(false);
        }
    }
    Ok(clean)
}

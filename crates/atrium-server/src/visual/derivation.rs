//! Optional evidence previews. Decode only during blocking upload preparation,
//! before taking database locks. No queue of waiting decoders or detached jobs.

mod annotate;
mod contact;
mod screenshot;

use std::collections::HashMap;
use std::io::{Read, Seek};
use std::time::{Duration, Instant};

use atrium_contracts::capture::CaptureKind;
use atrium_contracts::ids::PatId;
use atrium_contracts::visual::{CaptureUploadMetadata, DerivationSummaryView};
use serde_json::json;
use sqlx::{Acquire, Postgres, Transaction};
use time::OffsetDateTime;
use tokio::sync::Semaphore;

use super::media::{DetectedMedia, VisualConfig};
use super::{repo::NewCaptureRow, write::CaptureWrite};
use crate::api::http::database_error;
use crate::artifacts::service::{DERIVATION_ORIGIN, DerivedFiles, PendingBlob, PublishedBlobs};
use crate::artifacts::{ArtifactActor, ArtifactService, ArtifactStore, IngestInput, StagedUpload};
use crate::error::ApiResult;

const MAX_INPUT: usize = 8 * 1024 * 1024;

/// Verify each preview on detail and replay. List reads remain metadata-only.
pub(super) async fn verify(
    state: &crate::AppState,
    conn: &mut sqlx::PgConnection,
    summary: &mut DerivationSummaryView,
) -> ApiResult<()> {
    check(state, conn, vec![summary], true).await
}

/// Batch the lookup and filesystem work once per page; lists probe paths
/// and lengths only, while single-item reads hash the source and preview.
pub(super) async fn check(
    state: &crate::AppState,
    conn: &mut sqlx::PgConnection,
    summaries: Vec<&mut DerivationSummaryView>,
    hash: bool,
) -> ApiResult<()> {
    let ids: Vec<_> = summaries
        .iter()
        .flat_map(|summary| &summary.artifacts)
        .map(|a| a.artifact_id.as_uuid())
        .collect();
    if ids.is_empty() {
        return Ok(());
    }
    let sql = format!(
        "SELECT id,project_id,storage_key,sha256,size_bytes,origin.* FROM artifacts {DERIVATION_ORIGIN}
        WHERE id=ANY($1) AND origin.parent_key IS NOT NULL"
    );
    let files = sqlx::query_as::<_, DerivedFiles>(sqlx::AssertSqlSafe(sql))
        .bind(ids)
        .fetch_all(conn)
        .await
        .map_err(|e| database_error(&e))?;
    let store = state.artifact_store().clone();
    let now = state.auth().now();
    let available = tokio::task::spawn_blocking(move || {
        files
            .into_iter()
            .filter(|file| file.check(&store, hash, now))
            .map(|file| (file.id, file.sha256))
            .collect::<HashMap<_, _>>()
    })
    .await
    .unwrap_or_default();
    for summary in summaries {
        if summary.artifacts.is_empty() {
            continue;
        }
        summary.artifacts.retain(|a| {
            available
                .get(&a.artifact_id.as_uuid())
                .is_some_and(|digest| digest == a.sha256.as_str())
        });
        if summary.artifacts.is_empty() {
            *summary = DerivationSummaryView::unavailable("preview_unavailable");
        }
    }
    Ok(())
}

pub(super) fn prepare(
    store: &ArtifactStore,
    config: &VisualConfig,
    metadata: &CaptureUploadMetadata,
    media: &DetectedMedia,
    staged: &StagedUpload,
    reader: &mut (impl Read + Seek),
) -> Vec<Preview> {
    static DECODERS: Semaphore = Semaphore::const_new(2);
    let enabled = match (metadata.kind, media.mime.as_str()) {
        (CaptureKind::Screenshot, "image/png") => config.png_thumbnails || config.png_annotated,
        (CaptureKind::Video, "video/webm") => config.webm_contact_sheets,
        _ => false,
    };
    if !enabled || staged.size_bytes() > MAX_INPUT as u64 {
        return vec![];
    }
    let Ok(_permit) = DECODERS.try_acquire() else {
        return vec![];
    };
    // Reserve a decoder before allocating. Never read a larger file or a
    // replacement at the staging pathname into a preview decoder.
    let mut buffer = vec![0; usize::try_from(staged.size_bytes()).expect("bounded by MAX_INPUT")];
    if reader
        .rewind()
        .and_then(|()| reader.read_exact(&mut buffer))
        .is_err()
        || crate::artifacts::content_sha256(&buffer) != staged.content_hash()
    {
        return vec![];
    }
    let bytes = buffer.as_slice();
    match (metadata.kind, media.mime.as_str()) {
        (CaptureKind::Screenshot, "image/png") => {
            screenshot::prepare(store, config, metadata, bytes).unwrap_or_default()
        }
        (CaptureKind::Video, "video/webm") => {
            let sheet = metadata
                .media
                .duration_ms
                .and_then(|ms| u32::try_from(ms).ok())
                .and_then(|ms| contact::decode(bytes, media.width, media.height, ms));
            sheet
                .and_then(|sheet| {
                    Image {
                        kind: Kind::ContactSheet(sheet.timestamps_ms),
                        width: sheet.width,
                        height: sheet.height,
                        pixels: sheet.rgb,
                    }
                    .stage(
                        store,
                        bytes,
                        Instant::now() + Duration::from_secs(1),
                    )
                })
                .into_iter()
                .collect()
        }
        _ => vec![],
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Thumbnail,
    Annotated,
    ContactSheet([u32; 4]),
}

impl Kind {
    fn names(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Thumbnail => ("thumbnail", "capture_thumbnail", "thumbnail.png"),
            Self::Annotated => ("annotated_png", "capture_annotated_png", "annotated.png"),
            Self::ContactSheet(_) => (
                "contact_sheet",
                "capture_contact_sheet",
                "contact-sheet.png",
            ),
        }
    }
}

struct Image {
    kind: Kind,
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

pub(super) struct Preview {
    kind: Kind,
    file: StagedUpload,
    width: u32,
    height: u32,
}

impl Image {
    fn stage(self, store: &ArtifactStore, original: &[u8], deadline: Instant) -> Option<Preview> {
        let limit = if matches!(self.kind, Kind::Annotated) {
            MAX_INPUT
        } else {
            512 * 1024
        };
        let color = if matches!(self.kind, Kind::ContactSheet(_)) {
            png::ColorType::Rgb
        } else {
            png::ColorType::Rgba
        };
        let encode = |filter| {
            if Instant::now() >= deadline {
                return None;
            }
            // Write directly to a fixed-size slice. The encoder cannot grow
            // the compressed output beyond the publication limit.
            let mut output = vec![0_u8; limit];
            let mut cursor = std::io::Cursor::new(output.as_mut_slice());
            let mut encoder = png::Encoder::new(&mut cursor, self.width, self.height);
            encoder.set_color(color);
            encoder.set_compression(png::Compression::Fast);
            if let Some(filter) = filter {
                encoder.set_filter(filter);
            }
            let mut writer = encoder.write_header().ok()?;
            writer.write_image_data(&self.pixels).ok()?;
            writer.finish().ok()?;
            let size = usize::try_from(cursor.position()).ok()?;
            output.truncate(size);
            Some(output)
        };
        let mut png = encode(None)?;
        // Avoid aliasing the original, even for an already thumbnail-sized
        // PNG. Use a different filter without copying ancillary metadata.
        if png == original {
            png = encode(Some(png::Filter::Sub))?;
        }
        if png == original {
            png = encode(Some(png::Filter::NoFilter))?;
        }
        if Instant::now() >= deadline || png == original {
            return None;
        }
        let mut file = store.stage_upload().ok()?;
        file.append(&png).ok()?;
        file.finish().ok()?;
        Some(Preview {
            kind: self.kind,
            file,
            width: self.width,
            height: self.height,
        })
    }
}

impl Preview {
    // Isolate quota, inspection, audit, link and publication failures in a
    // savepoint. Keep the P4 rollback guard until the outer upload commits.
    pub async fn publish(
        self,
        tx: &mut Transaction<'_, Postgres>,
        write: &CaptureWrite<'_>,
        capture: &NewCaptureRow,
        expiry: Option<OffsetDateTime>,
    ) -> ApiResult<Option<PublishedBlobs>> {
        let mut nested = tx.begin().await.map_err(|e| database_error(&e))?;
        let kind = self.kind.names().0;
        if let Ok(files) = self.install(&mut nested, write, capture, expiry).await {
            nested.commit().await.map_err(|e| database_error(&e))?;
            Ok(Some(files))
        } else {
            nested.rollback().await.map_err(|e| database_error(&e))?;
            tracing::warn!(
                kind,
                "capture preview unavailable; retaining original upload"
            );
            Ok(None)
        }
    }

    async fn install(
        self,
        tx: &mut Transaction<'_, Postgres>,
        write: &CaptureWrite<'_>,
        capture: &NewCaptureRow,
        expiry: Option<OffsetDateTime>,
    ) -> ApiResult<PublishedBlobs> {
        let store = write.state.artifact_store();
        let service = ArtifactService::new(write.state.pool().clone(), store.clone());
        let (kind, artifact_kind, filename) = self.kind.names();
        let mut metadata = json!({"width":self.width,"height":self.height});
        if let Kind::ContactSheet(times) = self.kind {
            metadata["timestamps_ms"] = json!(times);
        }
        let input = IngestInput {
            project_id: capture.project_id,
            task_id: capture.task_id,
            run_id: capture.run_id,
            filename: filename.into(),
            kind: Some(artifact_kind.into()),
            source: "visual".into(),
            retention_until: expiry,
            actor: ArtifactActor::User {
                account_id: write.actor.account_id,
                token_id: write.actor.principal.token_id.map(PatId::as_uuid),
            },
        };
        let (artifact, pending) = service
            .stage_user_in_tx(
                tx,
                self.file,
                input,
                capture.created_at,
                Some(write.context),
                write.actor.allowed_team_ids().as_deref(),
            )
            .await?;
        sqlx::query(
            "INSERT INTO visual_derived_artifacts
            (id, project_id, capture_id, round_id, source_artifact_id, artifact_id, kind, status, metadata, created_at, updated_at)
            VALUES ($1,$2,$3,$4,$5,$1,$6,'ready',$7,$8,$8)",
        )
        // Share the artifact UUID so reverse lookups use the derivation PK.
        .bind(artifact.artifact.id.as_uuid())
        .bind(capture.project_id)
        .bind(capture.id)
        .bind(capture.round_id)
        .bind(capture.media_artifact_id)
        .bind(kind)
        .bind(metadata)
        .bind(capture.created_at)
        .execute(tx.as_mut())
        .await
        .map_err(|e| database_error(&e))?;
        PendingBlob::publish_all(store, vec![pending])
    }
}

//! Validate the original capture and the precise round being submitted.
//! A copied intake round has its own id, but references the same files. No
//! receipt can stand in for a live link, the original metadata or its bytes.

use atrium_contracts::capture::{
    Annotation, CaptureKind, RoundArtifact, RoundArtifactKind, RoundKind, VisualCapture,
    VisualRound,
};
use atrium_contracts::common::ActorRef;
use atrium_contracts::ids::{ArtifactId, RunId, Sha256Hash, TaskId};
use atrium_contracts::proof::ProofRoundUploadResponse;
use atrium_contracts::visual::{
    CaptureUploadResponse, IntakeLinkKind, IntakeTaskLinkView, UploadPartMetadata,
};
use serde_json::Value;
use sqlx::{PgConnection, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use super::media::{ALLOWED_IMAGE_MIMES, ALLOWED_VIDEO_MIMES};
use super::repo::{self, CaptureRow};
use super::write::CaptureWrite;
use crate::artifacts::{
    ArtifactRecord, ArtifactStore, map_artifact_row, parse_content_hash, storage_key_for,
};
use crate::error::{ApiError, ApiResult};
use crate::queue::QueueError;
use crate::visual_proof::{WorkerProofContext, service::proof_artifact_view};

mod screenshots;
mod task;
pub(crate) use screenshots::{Screenshot, screenshots};
pub(crate) use task::{Inputs, inspect, required};

pub(crate) const UNAVAILABLE: &str = "Capture evidence is missing, expired or changed. Restore the original files and notes before continuing.";

fn unavailable() -> QueueError {
    QueueError::Conflict(UNAVAILABLE)
}

type Checked<T> = Result<T, QueueError>;

/// Diagnostics run in a repeatable-read, read-only transaction. All writes
/// take row locks and return the SQLSTATE to the queue on contention.
#[derive(Clone, Copy)]
pub(crate) enum Read {
    Locked,
    Snapshot,
}

impl Read {
    fn sql(self, sql: &'static str, lock: &'static str) -> sqlx::AssertSqlSafe<String> {
        let suffix = if matches!(self, Self::Locked) {
            lock
        } else {
            ""
        };
        sqlx::AssertSqlSafe(format!("{sql} {suffix}"))
    }
}

struct SourceRound {
    read: Read,
    round: VisualRound,
    files: Vec<ArtifactRecord>,
    original_upload: Option<VisualCapture>,
}

struct WorkerSource {
    worker: Uuid,
    command: Uuid,
    submission: Option<String>,
    annotations: Vec<Annotation>,
}

struct Selection {
    source: Uuid,
    proof: Option<(VisualRound, Vec<Annotation>)>,
}

pub(super) fn upload_fingerprint(capture: &VisualCapture, round: &VisualRound) -> Checked<String> {
    let bytes = serde_json::to_vec(&(capture, round)).map_err(|_| unavailable())?;
    Ok(crate::artifacts::sha256_hex(&bytes))
}

impl SourceRound {
    async fn load(
        conn: &mut PgConnection,
        read: Read,
        project: Uuid,
        capture: Uuid,
        id: Uuid,
    ) -> Checked<Self> {
        // The parent lock prevents an additional ordinal from appearing
        // between checking the set and committing the link. Retention and
        // cleanup take conflicting locks on the artifact rows.
        let row = sqlx::query(read.sql(
            "SELECT * FROM visual_rounds WHERE id=$1 AND project_id=$2 AND capture_id=$3",
            "FOR UPDATE NOWAIT",
        ))
        .bind(id)
        .bind(project)
        .bind(capture)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(QueueError::NotFound("visual round"))?;
        let stored = repo::map_round_row(&row).map_err(|_| unavailable())?;
        let rows = sqlx::query(read.sql(
            "SELECT a.*,ra.ordinal,ra.kind AS round_kind FROM visual_round_artifacts ra
             JOIN artifacts a ON a.id=ra.artifact_id WHERE ra.round_id=$1 ORDER BY ra.ordinal",
            "FOR SHARE OF ra,a NOWAIT",
        ))
        .bind(id)
        .fetch_all(&mut *conn)
        .await?;
        if rows.is_empty() {
            return Err(unavailable());
        }
        let mut files = Vec::with_capacity(rows.len());
        let mut artifacts = Vec::with_capacity(rows.len());
        for (index, row) in rows.iter().enumerate() {
            let file = map_artifact_row(row).map_err(|_| unavailable())?;
            let ordinal: i32 = row.try_get("ordinal")?;
            if file.project_id != project
                || file.is_deleted()
                || file.active_content
                || usize::try_from(ordinal) != Ok(index)
                || storage_key_for(parse_content_hash(&file.sha256).map_err(|_| unavailable())?)
                    != file.storage_key
            {
                return Err(unavailable());
            }
            artifacts.push(RoundArtifact {
                kind: repo::parse_round_artifact_kind(row.try_get("round_kind")?)
                    .map_err(|_| unavailable())?,
                artifact_id: ArtifactId::from_uuid(file.id),
                sha256: Sha256Hash::parse(&file.sha256).map_err(|_| unavailable())?,
            });
            files.push(file);
        }
        let round = repo::visual_round(&stored, artifacts).map_err(|_| unavailable())?;
        Ok(Self {
            read,
            round,
            files,
            original_upload: None,
        })
    }

    async fn original(conn: &mut PgConnection, read: Read, capture: &CaptureRow) -> Checked<Self> {
        let mut original =
            Self::load(conn, read, capture.project_id, capture.id, capture.round_id).await?;
        let round = &original.round;
        // CaptureRow.task_id can include a later task link. Bind the
        // original files to the immutable task/run on the upload instead.
        let author: Uuid = sqlx::query_scalar(read.sql(
            "SELECT c.created_by_account_id FROM visual_captures c
             JOIN visual_rounds r ON r.id=c.round_id AND r.capture_id=c.id AND r.project_id=c.project_id
             WHERE c.id=$1 AND c.project_id=$2 AND c.round_id=$3 AND c.created_by_kind='user'
               AND c.created_by_account_id=r.created_by_account_id
               AND c.task_id IS NOT DISTINCT FROM r.task_id AND c.run_id IS NOT DISTINCT FROM r.run_id
               AND r.kind IN ('intake','revision')",
            "FOR SHARE OF c NOWAIT",
        )).bind(capture.id).bind(capture.project_id).bind(capture.round_id)
            .fetch_optional(&mut *conn).await?.ok_or_else(unavailable)?;
        let trace_only = capture.trace_artifact_id == Some(capture.media_artifact_id);
        if round.created_by != ActorRef::user(author.to_string())
            || capture.created_by_id != author.to_string()
            || (trace_only && capture.kind != CaptureKind::Trace)
            || (capture.kind == CaptureKind::Trace && capture.trace_artifact_id.is_none())
            || original.files.len()
                != 1 + usize::from(capture.trace_artifact_id.is_some() && !trace_only)
        {
            return Err(unavailable());
        }
        for (index, (file, item)) in original.files.iter().zip(&round.artifacts).enumerate() {
            if file.uploaded_by != Some(author)
                || file.task_id != round.task_id.map(TaskId::as_uuid)
                || file.run_id != round.run_id.map(RunId::as_uuid)
                || file.worker_id.is_some()
                || file.worker_command_id.is_some()
            {
                return Err(unavailable());
            }
            if index == 0
                && (file.id != capture.media_artifact_id
                    || file.sha256 != capture.media_sha256
                    || file.size_bytes != capture.media_size_bytes
                    || file.mime != capture.media_mime)
            {
                return Err(unavailable());
            }
            if trace_only || index == 1 {
                if Some(file.id) != capture.trace_artifact_id
                    || file.kind.as_deref() != Some("capture_trace")
                    || Some(&file.sha256) != capture.trace_sha256.as_ref()
                    || file.mime != "application/json"
                    || item.kind != RoundArtifactKind::Trace
                {
                    return Err(unavailable());
                }
                sqlx::query(read.sql(
                    "SELECT capture_id FROM visual_trace_metadata WHERE capture_id=$1
                     AND trace_artifact_id=$2 AND redacted AND byte_size=$3 AND version=1
                     AND metadata @> '{\"scrubbed\":true,\"headers_removed\":true,\"cookies_removed\":true,
                                        \"query_tokens_removed\":true,\"keystrokes_removed\":true}'::jsonb",
                    "FOR SHARE NOWAIT",
                ))
                .bind(capture.id)
                .bind(file.id)
                .bind(i64::try_from(file.size_bytes).map_err(|_| unavailable())?)
                .fetch_optional(&mut *conn)
                .await?
                .ok_or_else(unavailable)?;
            } else {
                let (kind, allowed) = match capture.kind {
                    CaptureKind::Video => (RoundArtifactKind::Video, ALLOWED_VIDEO_MIMES),
                    CaptureKind::Trace | CaptureKind::Screenshot => {
                        (RoundArtifactKind::Screenshot, ALLOWED_IMAGE_MIMES)
                    }
                };
                if item.kind != kind
                    || file.kind.as_deref() != Some("capture_media")
                    || !allowed.contains(&file.mime.as_str())
                {
                    return Err(unavailable());
                }
            }
        }
        original.original_upload = Some(original.checked_upload(conn, capture).await?);
        Ok(original)
    }

    /// Even a contiguous set of notes may have lost its final pin. New
    /// uploads commit the entire original snapshot; older ones have the
    /// server's immutable count, media digest and trace presence.
    async fn checked_upload(
        &self,
        conn: &mut PgConnection,
        row: &CaptureRow,
    ) -> Checked<VisualCapture> {
        let rows = sqlx::query(self.read.sql(
            "SELECT * FROM visual_annotations WHERE capture_id=$1 ORDER BY ordinal",
            "FOR SHARE NOWAIT",
        ))
        .bind(row.id)
        .fetch_all(&mut *conn)
        .await?;
        let mut notes = Vec::with_capacity(rows.len());
        for (index, item) in rows.iter().enumerate() {
            let note = repo::map_annotation_row(item).map_err(|_| unavailable())?;
            if item.try_get::<Uuid, _>("round_id")? != row.round_id
                || usize::try_from(item.try_get::<i32, _>("ordinal")?) != Ok(index)
                || note.author.as_ref() != Some(&self.round.created_by)
            {
                return Err(unavailable());
            }
            notes.push(note);
        }
        let mut stored = repo::visual_capture(row, notes).map_err(|_| unavailable())?;
        stored.task_id = self.round.task_id;
        stored.run_id = self.round.run_id;
        let audits: Vec<Value> = sqlx::query_scalar(
            "SELECT metadata FROM audit_events WHERE project_id=$1 AND target_id=$2
             AND action='capture.created' AND target_type='capture' AND outcome='success'
             AND actor_type='user' AND actor_account_id::text=$3 LIMIT 2",
        )
        .bind(row.project_id)
        .bind(row.id)
        .bind(&row.created_by_id)
        .fetch_all(conn)
        .await?;
        let [metadata] = audits.as_slice() else {
            return Err(unavailable());
        };
        if metadata["capture_id"] != row.id.to_string()
            || metadata["round_id"] != row.round_id.to_string()
            || metadata["media_sha256"] != row.media_sha256
            || metadata["annotation_count"] != stored.annotations.len()
            || metadata["trace_attached"] != row.trace_artifact_id.is_some()
            || (metadata.get("input_sha256").is_some()
                && metadata["input_sha256"] != upload_fingerprint(&stored, &self.round)?)
        {
            return Err(unavailable());
        }
        Ok(stored)
    }

    async fn worker(&self, conn: &mut PgConnection) -> Checked<WorkerSource> {
        let row = sqlx::query(self.read.sql(
            "SELECT m.source_worker_id, m.worker_command_id, m.artifact_refs, m.submission_sha256, m.annotations
             FROM visual_proof_round_metadata m
             JOIN worker_commands c ON c.id=m.worker_command_id AND c.worker_id=m.source_worker_id
              AND c.kind='run_task' AND c.task_id=m.task_id AND c.run_id=m.run_id AND c.project_id=m.project_id
             JOIN runs r ON r.id=m.run_id AND r.task_id=m.task_id AND r.worker_id=m.source_worker_id
             JOIN tasks t ON t.id=m.task_id AND t.project_id=m.project_id AND t.deleted_at IS NULL
              WHERE m.round_id=$1 AND m.project_id=$2 AND m.task_id=$3 AND m.run_id=$4",
            "FOR SHARE OF m,c,r,t NOWAIT",
        )).bind(self.round.id.as_uuid()).bind(self.round.project_id.as_uuid())
            .bind(self.round.task_id.map(TaskId::as_uuid)).bind(self.round.run_id.map(RunId::as_uuid))
            .fetch_optional(&mut *conn).await?.ok_or_else(unavailable)?;
        let worker: Uuid = row.try_get("source_worker_id").map_err(|_| unavailable())?;
        let command: Uuid = row
            .try_get("worker_command_id")
            .map_err(|_| unavailable())?;
        let refs: Option<Value> = row.try_get("artifact_refs").map_err(|_| unavailable())?;
        let submission: Option<String> = row
            .try_get("submission_sha256")
            .map_err(|_| unavailable())?;
        let annotations: Value = row.try_get("annotations").map_err(|_| unavailable())?;
        let current = serde_json::to_value(&self.round.artifacts).map_err(|_| unavailable())?;
        if self.round.kind != RoundKind::Proof
            || self.round.created_by != ActorRef::worker(worker.to_string())
            || refs.is_some() != submission.is_some()
            || refs.as_ref().is_some_and(|expected| *expected != current)
            || !self
                .files
                .iter()
                .zip(&self.round.artifacts)
                .all(|(file, item)| {
                    file.worker_id == Some(worker)
                        && file.worker_command_id == Some(command)
                        && file.source == "worker"
                        && file.uploaded_by.is_none()
                        && file.task_id == self.round.task_id.map(TaskId::as_uuid)
                        && file.run_id == self.round.run_id.map(RunId::as_uuid)
                        && file.kind.as_deref() == Some(repo::round_artifact_kind_str(item.kind))
                })
        {
            return Err(unavailable());
        }
        let annotations: Vec<Annotation> =
            serde_json::from_value(annotations).map_err(|_| unavailable())?;
        if refs.is_none() {
            self.check_historical_upload(conn, worker, annotations.len())
                .await?;
        }
        Ok(WorkerSource {
            worker,
            command,
            submission,
            annotations,
        })
    }

    /// Before the sidecar stored a manifest the server already wrote the
    /// ordered IDs to an append-only event in the upload transaction. Require
    /// one unambiguous server event; a later worker event cannot replace it.
    async fn check_historical_upload(
        &self,
        conn: &mut PgConnection,
        worker: Uuid,
        annotation_count: usize,
    ) -> Checked<()> {
        let events: Vec<Value> = sqlx::query_scalar(
            "SELECT payload FROM events WHERE project_id=$1 AND task_id=$2 AND run_id=$3
             AND worker_id=$4 AND actor_type='worker' AND actor_id=worker_id::text
             AND type='run.event' AND resource_kind='run' AND resource_id=run_id::text
             AND command_id IS NULL AND worker_seq IS NULL
             AND payload->>'event_type'='proof_round_uploaded' AND payload->>'round_id'=$5
             LIMIT 2",
        )
        .bind(self.round.project_id.as_uuid())
        .bind(self.round.task_id.map(TaskId::as_uuid))
        .bind(self.round.run_id.map(RunId::as_uuid))
        .bind(worker)
        .bind(self.round.id.to_string())
        .fetch_all(conn)
        .await?;
        let [event] = events.as_slice() else {
            return Err(unavailable());
        };
        let ids: Vec<_> = self.files.iter().map(|file| file.id).collect();
        if event["capture_id"] != self.round.capture_id.to_string()
            || event["round_number"] != self.round.round_number
            || event["annotation_count"] != annotation_count
            || event["artifact_ids"] != serde_json::json!(ids)
        {
            return Err(unavailable());
        }
        Ok(())
    }

    /// A task may reference the original upload, an attached copy, or an
    /// intake copied from a specific proof. The latter requires both sources.
    async fn intake(
        conn: &mut PgConnection,
        project: Uuid,
        task: Uuid,
        capture_id: Uuid,
    ) -> Checked<Self> {
        let capture = repo::load_capture_row(conn, capture_id)
            .await?
            .filter(|c| c.project_id == project)
            .ok_or_else(unavailable)?;
        let mut original = Self::original(conn, Read::Locked, &capture).await?;
        let targets: Vec<Uuid> = sqlx::query_scalar(
            "SELECT r.id FROM visual_rounds r JOIN tasks t ON t.id=r.task_id AND t.project_id=r.project_id
             WHERE r.project_id=$1 AND r.task_id=$2 AND r.capture_id=$3 AND t.deleted_at IS NULL
               AND r.kind IN ('intake','revision') ORDER BY r.round_number FOR SHARE OF t NOWAIT"
        ).bind(project).bind(task).bind(capture_id).fetch_all(&mut *conn).await?;
        if targets.is_empty() {
            return Err(unavailable());
        }
        for target in targets {
            original.selection(conn, task, target).await?;
        }
        Ok(original)
    }

    async fn selection(
        &mut self,
        conn: &mut PgConnection,
        task: Uuid,
        target: Uuid,
    ) -> Checked<Selection> {
        let project = self.round.project_id.as_uuid();
        let capture = self.round.capture_id.as_uuid();
        let original = self.round.id.as_uuid();
        if target == original {
            if self.round.task_id.map(TaskId::as_uuid) != Some(task) {
                return Err(unavailable());
            }
            return Ok(Selection {
                source: original,
                proof: None,
            });
        }
        let copied = Self::load(conn, self.read, project, capture, target).await?;
        let source: Option<Uuid> = sqlx::query_scalar(self.read.sql(
            "SELECT l.source_round_id FROM visual_task_links l JOIN visual_rounds r ON r.id=l.round_id
             WHERE l.project_id=$1 AND l.task_id=$2 AND l.capture_id=$3 AND l.round_id=$4
               AND r.task_id=l.task_id AND r.run_id IS NULL AND r.kind IN ('intake','revision')
               AND r.created_by_kind='user' AND r.created_by_id=l.created_by_account_id::text
               AND l.created_by_account_id=r.created_by_account_id
               AND (l.kind='created_task' OR COALESCE(l.source_round_id,$5)=$5)
               AND EXISTS(SELECT FROM events e WHERE e.type='visual.task_linked'
                 AND e.task_id=l.task_id AND e.project_id=l.project_id AND e.actor_type='user'
                 AND e.actor_id=r.created_by_id AND e.payload->>'kind'=l.kind
                 AND e.payload->>'capture_id'=l.capture_id::text AND e.payload->>'round_id'=l.round_id::text
                 AND (CASE WHEN e.payload ? 'source_round_id'
                       THEN e.payload->>'source_round_id'=l.source_round_id::text
                       ELSE COALESCE(l.source_round_id,$5)=$5 END))",
            "FOR SHARE OF l NOWAIT",
        )).bind(project).bind(task).bind(capture).bind(target).bind(original)
            .fetch_optional(&mut *conn).await?.ok_or_else(unavailable)?;
        // A historical copy can only identify the original after a complete
        // comparison. Never infer a selected proof from a matching filename.
        let source = source.unwrap_or(original);
        let proof = self.check_copy(conn, &copied.round, source).await?;
        Ok(Selection { source, proof })
    }

    async fn check_copy(
        &mut self,
        conn: &mut PgConnection,
        target: &VisualRound,
        source: Uuid,
    ) -> Checked<Option<(VisualRound, Vec<Annotation>)>> {
        if source == self.round.id.as_uuid() {
            if target.artifacts != self.round.artifacts {
                return Err(unavailable());
            }
            return Ok(None);
        }
        let selected = Self::load(
            conn,
            self.read,
            self.round.project_id.as_uuid(),
            self.round.capture_id.as_uuid(),
            source,
        )
        .await?;
        if target.artifacts != selected.round.artifacts {
            return Err(unavailable());
        }
        if selected.round.kind == RoundKind::Proof {
            let origin = selected.worker(conn).await?;
            self.files.extend(selected.files);
            return Ok(Some((selected.round, origin.annotations)));
        } else if selected.round.artifacts != self.round.artifacts {
            return Err(unavailable());
        }
        Ok(None)
    }

    async fn verify(self, store: &ArtifactStore) -> ApiResult<Option<OffsetDateTime>> {
        let mut files = crate::artifacts::VerifiedFiles::new(store);
        for file in &self.files {
            files.include(file);
        }
        if !files.available().await? {
            return Err(unavailable().into());
        }
        Ok(files.expires_at)
    }
}

pub(super) async fn upload(
    conn: &mut PgConnection,
    write: &CaptureWrite<'_>,
    cached: &CaptureUploadResponse,
    incoming: &[UploadPartMetadata],
    task: Option<Uuid>,
    run: Option<Uuid>,
) -> ApiResult<Option<OffsetDateTime>> {
    let receipt = &cached.capture.capture;
    let capture = repo::load_capture_row(conn, receipt.id.as_uuid())
        .await?
        .filter(|row| row.project_id == write.project_id)
        .ok_or_else(ApiError::not_found)?;
    let original = SourceRound::original(conn, Read::Locked, &capture).await?;
    let mut stored = repo::capture_view_from_row(conn, &capture).await?.capture;
    stored.task_id = original.round.task_id;
    stored.run_id = original.round.run_id;
    if stored != *receipt
        || stored.created_by != ActorRef::user(write.actor.account_id.to_string())
        || stored.task_id.map(TaskId::as_uuid) != task
        || stored.run_id.map(RunId::as_uuid) != run
        || cached.round.round != original.round
        || cached.uploaded_parts.len() != original.files.len()
        || incoming.len() != original.files.len()
    {
        return Err(unavailable().into());
    }
    for ((part, expected), file) in cached
        .uploaded_parts
        .iter()
        .zip(incoming)
        .zip(&original.files)
    {
        if part.artifact_id.as_uuid() != file.id
            || part.part_name != expected.part_name
            || part.sha256 != expected.sha256
            || part.sha256.as_str() != file.sha256
            || part.mime != expected.mime
            || part.mime != file.mime
            || part.size_bytes != expected.size_bytes
            || part.size_bytes != file.size_bytes
        {
            return Err(unavailable().into());
        }
    }
    original.verify(write.state.artifact_store()).await
}

pub(super) async fn linked(
    conn: &mut PgConnection,
    write: &CaptureWrite<'_>,
    capture: &CaptureRow,
    source: Uuid,
    task: Uuid,
    target: &VisualRound,
    kind: IntakeLinkKind,
) -> ApiResult<(IntakeTaskLinkView, Option<OffsetDateTime>)> {
    let link = repo::load_task_link(
        conn,
        capture.id,
        write.actor.account_id,
        task,
        target.id.as_uuid(),
        source,
        kind,
    )
    .await?
    .ok_or_else(ApiError::not_found)?;
    if link.project_id.as_uuid() != write.project_id
        || capture.project_id != write.project_id
        || target.project_id != link.project_id
        || target.capture_id != link.capture_id
        || target.task_id != Some(link.task_id)
        || target.run_id.is_some()
        || target.created_by != ActorRef::user(write.actor.account_id.to_string())
    {
        return Err(ApiError::not_found());
    }
    let mut original = SourceRound::original(conn, Read::Locked, capture).await?;
    let copied = SourceRound::load(
        conn,
        Read::Locked,
        write.project_id,
        capture.id,
        target.id.as_uuid(),
    )
    .await?;
    if copied.round != *target {
        return Err(unavailable().into());
    }
    original.check_copy(conn, target, source).await?;
    let expires = original.verify(write.state.artifact_store()).await?;
    Ok((link, expires))
}

pub(super) async fn confirmation(
    conn: &mut PgConnection,
    store: &ArtifactStore,
    round: &repo::RoundRow,
) -> ApiResult<Option<OffsetDateTime>> {
    let task = round.task_id.ok_or_else(unavailable)?;
    let mut input = SourceRound::intake(conn, round.project_id, task, round.capture_id).await?;
    let proof = SourceRound::load(
        conn,
        Read::Locked,
        round.project_id,
        round.capture_id,
        round.id,
    )
    .await?;
    // Older manually stored evidence has no command metadata. A missing
    // worker sidecar must never turn a worker upload into such a legacy file.
    let manual = proof.files.iter().all(|file| {
        file.source != "worker"
            && file.uploaded_by.is_some()
            && file.kind.as_deref() == Some("proof")
            && file.task_id == Some(task)
            && file.run_id.is_none()
            && file.worker_id.is_none()
            && file.worker_command_id.is_none()
    });
    if !manual {
        proof.worker(conn).await?;
    }
    input.files.extend(proof.files);
    input.verify(store).await
}

pub(crate) enum ProofFiles {
    Staged,
    Published,
}

/// The immutable proof metadata and the request identify the precise receipt.
/// A new file has already been inspected in staging; its final hash is checked
/// by the shared promotion path. Replays always inspect the published bytes.
pub(crate) async fn worker_proof(
    conn: &mut PgConnection,
    store: &ArtifactStore,
    scope: &WorkerProofContext,
    receipt: &ProofRoundUploadResponse,
    submission: &str,
    files: ProofFiles,
) -> ApiResult<Option<OffsetDateTime>> {
    let mut input =
        SourceRound::intake(conn, scope.project_id, scope.task_id, scope.capture_id).await?;
    let round = &receipt.round.round;
    if round.project_id.as_uuid() != scope.project_id
        || round.task_id.map(TaskId::as_uuid) != Some(scope.task_id)
        || round.run_id.map(RunId::as_uuid) != Some(scope.run_id)
        || round.capture_id.as_uuid() != scope.capture_id
        || !receipt.proof_is_evidence_only
        || !receipt.requires_explicit_review_decision
        || receipt.automerge_permitted
        || receipt.round.confirmation.is_some()
    {
        return Err(unavailable().into());
    }
    let proof = SourceRound::load(
        conn,
        Read::Locked,
        scope.project_id,
        scope.capture_id,
        round.id.as_uuid(),
    )
    .await?;
    let origin = proof.worker(conn).await?;
    if proof.round != *round
        || origin.worker != scope.worker_id
        || origin.command != scope.command_id
        || origin
            .submission
            .as_deref()
            .is_some_and(|value| value != submission)
        || origin.annotations != receipt.annotations
        || proof.files.len() != receipt.artifacts.len()
        || !proof
            .files
            .iter()
            .zip(&round.artifacts)
            .zip(&receipt.artifacts)
            .all(|((file, item), view)| proof_artifact_view(item, file, true) == *view)
    {
        return Err(unavailable().into());
    }
    let expiry = proof
        .files
        .iter()
        .filter_map(|file| file.retention_until)
        .min();
    if matches!(files, ProofFiles::Published) {
        input.files.extend(proof.files);
    }
    Ok(input.verify(store).await?.into_iter().chain(expiry).min())
}

//! Worker visual proof upload helpers for captures and proof rounds (P5-06).
//!
//! The worker collects bounded proof artifacts produced by a run (screenshots/videos/contact
//! sheets/trace/manifest files under `<worktree>/.atrium/proof/`) and uploads them as a proof
//! round through the leased worker proof route with a stable idempotency key and retries. All
//! upload/IO failures are fixed, secret-free and classified as infrastructure by the shared
//! [`atrium_core::FailureReason`]/[`atrium_core::RunFailureClassifier`] rules; the worker never
//! fabricates a proof round or turns a proof upload failure into a task-attributable failure.

pub mod collect;
pub mod upload;

use atrium_contracts::capture::RoundArtifactKind;
use atrium_contracts::ids::CommandId;
use atrium_contracts::worker::{CommandEnvelope, WorkerArtifactRef};
use atrium_core::redaction::{RedactionConfig, bound_text};

pub use collect::{
    CollectedProof, CollectedProofArtifact, MAX_COLLECTED_PROOF_ARTIFACTS, PROOF_DIRECTORY,
    ProofCollectError, collect_worktree_proof,
};
pub use upload::{
    DEFAULT_PROOF_REQUEST_TIMEOUT, DEFAULT_PROOF_RETRY_DELAY, DEFAULT_PROOF_UPLOAD_ATTEMPTS,
    HttpProofRoundUploader, HttpProofWire, ProofArtifactUpload, ProofRoundUploadReceipt,
    ProofRoundUploadRequest, ProofRoundUploader, ProofRoundWire, ProofUploadError,
    ProofUploadErrorKind, ProofUploadFuture, RetryingProofUploader,
};

fn artifact_kind_label(kind: RoundArtifactKind) -> &'static str {
    match kind {
        RoundArtifactKind::AnnotatedPng => "annotated_png",
        RoundArtifactKind::Screenshot => "screenshot",
        RoundArtifactKind::Video => "video",
        RoundArtifactKind::ContactSheet => "contact_sheet",
        RoundArtifactKind::Trace => "trace",
        RoundArtifactKind::Manifest => "manifest",
    }
}

fn safe_display_filename(raw: &str, index: usize, mime: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-') {
                character
            } else {
                '_'
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches('.').trim_matches('_');
    let mut candidate = if cleaned.is_empty() {
        format!("proof-{index}")
    } else {
        cleaned.to_owned()
    };
    if !candidate.contains('.') {
        let extension = match mime {
            "image/png" => "png",
            "image/jpeg" => "jpg",
            "image/webp" => "webp",
            "video/mp4" => "mp4",
            "video/webm" => "webm",
            "application/json" => "json",
            _ => "bin",
        };
        candidate.push('.');
        candidate.push_str(extension);
    }
    let mut bounded = bound_text(&candidate, 120);
    if bounded.is_empty() {
        bounded = format!("proof-{index}");
    }
    bounded
}

/// Builds the idempotent proof round upload request for the active command envelope.
///
/// The idempotency key is stable per command (`proof-round-<command_id>`) so transport retries
/// replay the same server response without duplicating proof rounds or artifacts.
///
/// # Errors
///
/// Returns a fixed protocol error when the command lacks a run id or has no artifacts.
pub fn build_proof_upload_request(
    command: &CommandEnvelope,
    collected: &CollectedProof,
    redactor: Option<&RedactionConfig>,
) -> Result<ProofRoundUploadRequest, ProofUploadError> {
    let Some(run_id) = command.run_id else {
        return Err(ProofUploadError::new(
            ProofUploadErrorKind::Protocol,
            "Worker command is missing a run id for proof upload.",
            false,
        ));
    };
    if collected.artifacts.is_empty() {
        return Err(ProofUploadError::new(
            ProofUploadErrorKind::Rejected,
            "Worker proof upload has no artifacts.",
            false,
        ));
    }
    let summary_raw = format!("Worker proof round from run {run_id}");
    let summary = match redactor {
        Some(redactor) => redactor.redact_text(&summary_raw),
        None => summary_raw,
    };
    let artifacts = collected
        .artifacts
        .iter()
        .enumerate()
        .map(|(index, artifact)| ProofArtifactUpload {
            part_name: format!("artifact_{index}"),
            kind: artifact.kind,
            filename: safe_display_filename(&artifact.filename, index, &artifact.mime),
            path: artifact.path.clone(),
            mime: artifact.mime.clone(),
            sha256: artifact.sha256.clone(),
            size_bytes: artifact.size_bytes,
        })
        .collect();
    Ok(ProofRoundUploadRequest {
        run_id,
        command_id: command.command_id,
        lease_id: command.lease_id,
        lease_token: command.lease_token.clone(),
        idempotency_key: idempotency_key_for(command.command_id),
        summary: Some(bound_text(&summary, 256)),
        annotations: Vec::new(),
        artifacts,
    })
}

/// Returns the stable idempotency key for one command's proof round upload.
#[must_use]
pub fn idempotency_key_for(command_id: CommandId) -> String {
    format!("proof-round-{command_id}")
}

/// Maps collected proof artifacts to worker result artifact references (relative POSIX paths).
#[must_use]
pub fn proof_artifact_refs(collected: &CollectedProof) -> Vec<WorkerArtifactRef> {
    collected
        .artifacts
        .iter()
        .enumerate()
        .map(|(index, artifact)| {
            let filename = safe_display_filename(&artifact.filename, index, &artifact.mime);
            WorkerArtifactRef {
                kind: format!("proof_{}", artifact_kind_label(artifact.kind)),
                path: format!("{PROOF_DIRECTORY}/{filename}"),
                sha256: artifact.sha256.clone(),
                size_bytes: artifact.size_bytes,
                mime: artifact.mime.clone(),
            }
        })
        .collect()
}

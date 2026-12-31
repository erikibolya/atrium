//! Additive wire contracts for visual proof rounds and compare summaries (P5-06).
//!
//! Request DTOs are strict (`deny_unknown_fields`) and validated through [`Validate`]; response
//! DTOs are additive views built on the canonical capture/annotation/round types from
//! [`crate::capture`], [`crate::visual`] and [`crate::runs`]. Visual proof is evidence only: a
//! proof round never bypasses verify/review/merge gates and a human confirmation is an
//! acknowledgement only.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::capture::{
    Annotation, AnnotationShape, AnnotationTime, CAPTURE_SCHEMA_VERSION, CaptureKind,
    MAX_CAPTURE_NOTE_CHARS, RoundArtifactKind, VisualRound,
};
use crate::common::{ActorRef, CursorPage};
use crate::domain::{TaskKind, TaskStatus};
use crate::ids::{ArtifactId, CaptureId, ProjectId, RoundId, RunId, Sha256Hash, TaskId};
use crate::reviews::{ReviewDecisionView, ReviewSummaryView};
use crate::runs::{RunView, VerifyResultView};
use crate::time::Timestamp;
use crate::validation::{Validate, ValidationIssue, push_optional_text, sort_issues};
use crate::visual::{
    CaptureView, NeedsAttentionReason, ProofCompareSummaryView, RoundView, VisualConfirmationView,
};
use atrium_core::visual as core_visual;

/// Maximum proof artifacts accepted in one worker proof round upload.
pub const MAX_PROOF_ARTIFACTS: usize = 12;
/// Maximum proof annotations accepted in one worker proof round upload.
pub const MAX_PROOF_ANNOTATIONS: usize = 200;
/// Maximum bytes of the proof upload metadata JSON part.
pub const MAX_PROOF_METADATA_BYTES: u64 = 1024 * 1024;
/// Maximum proof rounds returned in one compare history payload.
pub const MAX_PROOF_COMPARE_ROUNDS: usize = 200;
/// Maximum proof artifact views resolved per round.
pub const MAX_PROOF_ARTIFACT_VIEWS: usize = 64;

/// One artifact file descriptor inside a worker proof round upload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProofRoundArtifactUpload {
    /// Round artifact kind (`screenshot`, `video`, `contact_sheet`, `trace`, `manifest`,
    /// `annotated_png`).
    pub kind: RoundArtifactKind,
    /// Multipart file part name carrying the artifact bytes (for example `artifact_0`).
    pub part_name: String,
    /// Optional safe display filename (never used as a storage path).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    /// Optional declared content hash verified after staging.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<Sha256Hash>,
    /// Optional declared byte size verified after staging.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
    /// Optional declared lowercase MIME type verified against magic-byte sniffing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime: Option<String>,
}

impl ProofRoundArtifactUpload {
    /// Validates the artifact descriptor fields and returns sorted issues.
    #[must_use]
    pub fn issues(&self, prefix: &str) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if !is_valid_part_name(&self.part_name) {
            issues.push(ValidationIssue::body(
                format!("{prefix}/part_name"),
                "invalid_format",
                "Part name must be 1..=64 lowercase letters, digits or underscores, starting with a letter.",
            ));
        }
        if let Some(filename) = self.filename.as_deref() {
            let trimmed = filename.trim();
            if trimmed.is_empty()
                || trimmed.chars().count() > 255
                || trimmed.contains('/')
                || trimmed.contains('\\')
                || trimmed.contains('\0')
                || trimmed.contains(':')
                || trimmed.chars().any(char::is_control)
            {
                issues.push(ValidationIssue::body(
                    format!("{prefix}/filename"),
                    "invalid_format",
                    "Filename must be a safe display name without path separators or control characters.",
                ));
            }
        }
        if let Some(mime) = self.mime.as_deref()
            && !is_valid_mime(mime)
        {
            issues.push(ValidationIssue::body(
                format!("{prefix}/mime"),
                "invalid_format",
                "MIME type must be lowercase IANA type/subtype.",
            ));
        }
        if self.size_bytes == Some(0) {
            issues.push(ValidationIssue::body(
                format!("{prefix}/size_bytes"),
                "out_of_range",
                "Declared size must be greater than 0 when set.",
            ));
        }
        issues
    }
}

/// Strict metadata part for a worker proof round upload
/// (`POST /api/v1/worker/runs/{run_id}/proof-rounds`).
///
/// The server allocates `round_number`, derives `kind = proof`, links the round to the worker's
/// run/task and capture chain, stores artifacts through the shared P4-01 artifact store and
/// persists annotations against the proof round only.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProofRoundUploadMetadata {
    /// Proof manifest schema version (must be 1).
    pub schema_version: u32,
    /// Optional capture to link the proof round to (same project and task chain). When omitted the
    /// server links the task's original intake capture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capture_id: Option<CaptureId>,
    /// Optional plain-text proof summary (max 4000 chars, redacted before persistence).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Optional round notes. Timecodes require exactly one visual artifact (`video`, `screenshot`,
    /// `annotated_png` or `contact_sheet`), which must be a video with a known positive duration.
    /// Times are relative to that proof video, independent of the linked capture.
    #[serde(default)]
    pub annotations: Vec<Annotation>,
    /// Artifact file descriptors in multipart order.
    pub artifacts: Vec<ProofRoundArtifactUpload>,
    /// Optional bounded client label (for example `worker`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_client: Option<String>,
}

impl Validate for ProofRoundUploadMetadata {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.schema_version != CAPTURE_SCHEMA_VERSION {
            issues.push(ValidationIssue::body(
                "/schema_version",
                "invalid_enum",
                "Unsupported proof upload schema version.",
            ));
        }
        push_optional_text(
            &mut issues,
            "/summary",
            self.summary.as_deref(),
            MAX_CAPTURE_NOTE_CHARS,
        );
        if let Some(source_client) = self.source_client.as_deref()
            && source_client.chars().count() > crate::visual::MAX_SOURCE_CLIENT_CHARS
        {
            issues.push(ValidationIssue::body(
                "/source_client",
                "too_long",
                format!(
                    "Must be at most {} characters.",
                    crate::visual::MAX_SOURCE_CLIENT_CHARS
                ),
            ));
        }
        if self.annotations.len() > MAX_PROOF_ANNOTATIONS {
            issues.push(ValidationIssue::body(
                "/annotations",
                "too_long",
                format!("At most {MAX_PROOF_ANNOTATIONS} proof annotations are allowed."),
            ));
        }
        let mut seen_ids = std::collections::BTreeSet::new();
        let mut pin_numbers = Vec::new();
        for (index, annotation) in self.annotations.iter().enumerate() {
            let prefix = format!("/annotations/{index}");
            if !seen_ids.insert(annotation.id) {
                issues.push(ValidationIssue::body(
                    format!("{prefix}/id"),
                    "duplicate",
                    "Annotation ids must be unique.",
                ));
            }
            if let Err(mut annotation_issues) = annotation.validate() {
                for issue in &mut annotation_issues {
                    issue.path = format!("{prefix}{}", issue.path);
                }
                issues.extend(annotation_issues);
            }
            if let AnnotationShape::Pin { number, .. } = &annotation.shape {
                pin_numbers.push(*number);
            }
        }
        for core_issue in core_visual::pin_number_issues(&pin_numbers) {
            issues.push(ValidationIssue::body(
                core_issue.path,
                core_issue.code,
                core_issue.message,
            ));
        }
        if self.artifacts.is_empty() {
            issues.push(ValidationIssue::body(
                "/artifacts",
                "required",
                "A proof round requires at least one artifact.",
            ));
        } else if self.artifacts.len() > MAX_PROOF_ARTIFACTS {
            issues.push(ValidationIssue::body(
                "/artifacts",
                "too_long",
                format!("At most {MAX_PROOF_ARTIFACTS} proof artifacts are allowed."),
            ));
        }
        let mut part_names = std::collections::BTreeSet::new();
        for (index, artifact) in self.artifacts.iter().enumerate() {
            let prefix = format!("/artifacts/{index}");
            if !part_names.insert(artifact.part_name.as_str()) {
                issues.push(ValidationIssue::body(
                    format!("{prefix}/part_name"),
                    "duplicate",
                    "Artifact part names must be unique.",
                ));
            }
            issues.extend(artifact.issues(&prefix));
        }
        sort_issues(&mut issues);
        issues
    }
}

/// Validates proof annotations against the proof medium, independent of the linked capture.
///
/// Only pass `Video` for a single unambiguous visual artifact. Timed notes use its inspected
/// duration. Untimed notes belong to the round and require no timeline.
#[must_use]
pub fn proof_annotation_issues(
    annotations: &[Annotation],
    proof_kind: CaptureKind,
    video_duration_ms: Option<u64>,
) -> Vec<ValidationIssue> {
    let video_duration_ms = video_duration_ms.filter(|ms| *ms > 0);
    let mut issues = Vec::new();
    if annotations.len() > MAX_PROOF_ANNOTATIONS {
        issues.push(ValidationIssue::body(
            "/annotations",
            "too_long",
            format!("At most {MAX_PROOF_ANNOTATIONS} proof annotations are allowed."),
        ));
    }
    let mut seen_ids = std::collections::BTreeSet::new();
    let mut pin_numbers = Vec::new();
    for (index, annotation) in annotations.iter().enumerate() {
        let prefix = format!("/annotations/{index}");
        if !seen_ids.insert(annotation.id) {
            issues.push(ValidationIssue::body(
                format!("{prefix}/id"),
                "duplicate",
                "Annotation ids must be unique.",
            ));
        }
        if let Err(mut annotation_issues) = annotation.validate() {
            for issue in &mut annotation_issues {
                issue.path = format!("{prefix}{}", issue.path);
            }
            issues.extend(annotation_issues);
        }
        let is_video = proof_kind == CaptureKind::Video;
        match (&annotation.time, is_video) {
            (None, _) => {}
            (Some(_), false) => issues.push(ValidationIssue::body(
                format!("{prefix}/time"),
                "invalid_value",
                "Timecodes require a single proof video as the only visual artifact.",
            )),
            (Some(AnnotationTime::Point(point)), true) => {
                for core_issue in core_visual::time_point_issues(
                    point.at_ms,
                    video_duration_ms,
                    &format!("{prefix}/time"),
                ) {
                    issues.push(ValidationIssue::body(
                        core_issue.path,
                        core_issue.code,
                        core_issue.message,
                    ));
                }
            }
            (Some(AnnotationTime::Range(range)), true) => {
                for core_issue in core_visual::time_range_issues(
                    range.start_ms,
                    range.end_ms,
                    video_duration_ms,
                    &format!("{prefix}/time"),
                ) {
                    issues.push(ValidationIssue::body(
                        core_issue.path,
                        core_issue.code,
                        core_issue.message,
                    ));
                }
            }
        }
        if let AnnotationShape::Pin { number, .. } = &annotation.shape {
            pin_numbers.push(*number);
        }
    }
    for core_issue in core_visual::pin_number_issues(&pin_numbers) {
        issues.push(ValidationIssue::body(
            core_issue.path,
            core_issue.code,
            core_issue.message,
        ));
    }
    sort_issues(&mut issues);
    issues
}

/// Resolved artifact view for compare/history payloads (artifact IDs only; downloads always go
/// through access-checked `/api/v1/artifacts/{artifact_id}` endpoints, never capability URLs).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProofArtifactView {
    /// Round artifact kind.
    pub kind: RoundArtifactKind,
    /// Artifact metadata id.
    pub artifact_id: ArtifactId,
    /// Content hash declared on the round artifact link.
    pub sha256: Sha256Hash,
    /// Safe display filename when the artifact metadata is available.
    pub filename: String,
    /// Sniffed lowercase MIME type when available.
    pub mime: String,
    /// Byte size when available.
    pub size_bytes: u64,
    /// Decoded image width when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    /// Decoded image height when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// True when the artifact metadata exists and the blob is neither soft-deleted nor purged.
    /// False reports unavailable/expired evidence honestly instead of fabricating previews.
    pub available: bool,
}

/// Annotation note/count diff between original intake and latest proof annotations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProofAnnotationDiffView {
    /// Original annotation count.
    pub original_count: u32,
    /// Proof annotation count.
    pub proof_count: u32,
    /// Redacted plain-text notes present only in proof annotations.
    #[serde(default)]
    pub added_notes: Vec<String>,
    /// Redacted plain-text notes present only in original annotations.
    #[serde(default)]
    pub removed_notes: Vec<String>,
    /// Redacted plain-text notes present in both sets.
    #[serde(default)]
    pub persisting_notes: Vec<String>,
    /// True when any note list was truncated by caps.
    pub truncated: bool,
}

/// Response for a worker proof round upload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProofRoundUploadResponse {
    /// Created immutable proof round (server-allocated round number and links).
    pub round: RoundView,
    /// Resolved artifact metadata for the uploaded proof artifacts.
    #[serde(default)]
    pub artifacts: Vec<ProofArtifactView>,
    /// Persisted proof annotations (redacted, bounded).
    #[serde(default)]
    pub annotations: Vec<Annotation>,
    /// Always true: proof is evidence only.
    pub proof_is_evidence_only: bool,
    /// Always true: verify/review decisions remain mandatory.
    pub requires_explicit_review_decision: bool,
    /// Always false: proof evidence never authorizes automatic merge.
    pub automerge_permitted: bool,
}

/// One round with resolved proof artifacts and round-scoped proof annotations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VisualProofRoundView {
    /// Canonical round view (flattened): ids, kind, round number, artifacts refs, chain links.
    #[serde(flatten)]
    pub round: RoundView,
    /// Proof annotations persisted for this round (redacted plain text); empty for intake/revision.
    #[serde(default)]
    pub annotations: Vec<Annotation>,
    /// Resolved artifact views (availability reported honestly).
    #[serde(default)]
    pub artifact_details: Vec<ProofArtifactView>,
    /// True for the original intake round selected for comparison.
    pub is_original: bool,
    /// True for the latest proof round selected for comparison.
    pub is_latest_proof: bool,
}

/// Task context embedded in the proof compare view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct VisualProofTaskView {
    /// Task id.
    pub id: TaskId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Task title.
    pub title: String,
    /// Task kind.
    pub kind: TaskKind,
    /// Task status.
    pub status: TaskStatus,
    /// Task priority.
    pub priority: i32,
    /// Optional role key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_key: Option<String>,
    /// Optimistic task revision.
    pub revision: u64,
    /// Persisted needs-attention reason detail, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs_attention_reason: Option<String>,
}

/// Full proof comparison read model for a task.
///
/// Carries the original intake capture/annotations, latest proof round artifacts/annotations,
/// bounded round history, confirmations, verify/review status, needs-attention reasons and
/// evidence-only gate flags. Artifact IDs only; no storage paths or capability URLs.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VisualProofCompareView {
    /// Owning project.
    pub project_id: ProjectId,
    /// Owning task.
    pub task_id: TaskId,
    /// Task context.
    pub task: VisualProofTaskView,
    /// Original intake round, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_round: Option<RoundView>,
    /// Latest proof round, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_proof_round: Option<RoundView>,
    /// Round chain history oldest-first with proof annotations and resolved artifacts (bounded).
    #[serde(default)]
    pub rounds: Vec<VisualProofRoundView>,
    /// Original intake capture with its original annotations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_capture: Option<CaptureView>,
    /// Original intake annotations (plain copy for convenience).
    #[serde(default)]
    pub original_annotations: Vec<Annotation>,
    /// Latest proof round annotations (round-scoped; empty when none).
    #[serde(default)]
    pub proof_annotations: Vec<Annotation>,
    /// Annotation note/count diff.
    pub annotation_diff: ProofAnnotationDiffView,
    /// Resolved artifacts of the original intake round.
    #[serde(default)]
    pub original_artifacts: Vec<ProofArtifactView>,
    /// Resolved artifacts of the latest proof round.
    #[serde(default)]
    pub proof_artifacts: Vec<ProofArtifactView>,
    /// Human confirmations recorded for the latest proof round.
    #[serde(default)]
    pub confirmations: Vec<VisualConfirmationView>,
    /// Latest human confirmation for the latest proof round, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_confirmation: Option<VisualConfirmationView>,
    /// Latest run context for the task, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_run: Option<RunView>,
    /// Verify status of the latest run, when recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify: Option<VerifyResultView>,
    /// Review status/summary of the latest run, when recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<ReviewSummaryView>,
    /// Latest review decision for audit display, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_review_decision: Option<ReviewDecisionView>,
    /// Needs-attention reasons from the same projection as the board/needs-attention API.
    #[serde(default)]
    pub needs_attention: Vec<NeedsAttentionReason>,
    /// Whether the persisted round chain is structurally valid.
    pub chain_valid: bool,
    /// True when the latest proof round is also the latest round overall.
    pub latest_proof_is_latest_round: bool,
    /// True when the latest proof round has at least one human acknowledgement.
    pub latest_proof_confirmed: bool,
    /// True when the latest proof round is unconfirmed and still the latest round.
    pub needs_confirmation: bool,
    /// True when an intake round exists.
    pub has_original: bool,
    /// True when a proof round exists.
    pub has_proof: bool,
    /// Always true: proof rounds are evidence only.
    pub proof_is_evidence_only: bool,
    /// Always true: an explicit review decision remains required.
    pub requires_explicit_review_decision: bool,
    /// Always false: proof evidence never permits automatic merge.
    pub automerge_permitted: bool,
    /// Optimistic task revision for ETag/revision checks.
    pub revision: u64,
    /// Snapshot generation timestamp.
    pub generated_at: Timestamp,
}

impl VisualProofCompareView {
    /// Returns the P5-02 summary projection for clients that only need the lightweight chain view.
    #[must_use]
    pub fn summary(&self) -> ProofCompareSummaryView {
        ProofCompareSummaryView {
            project_id: self.project_id,
            task_id: self.task_id,
            original_round: self.original_round.clone(),
            latest_proof_round: self.latest_proof_round.clone(),
            rounds: self
                .rounds
                .iter()
                .map(|round| round.round.clone())
                .collect(),
            original_capture: self.original_capture.clone(),
            confirmations: self.confirmations.clone(),
            latest_confirmation: self.latest_confirmation.clone(),
            chain_valid: self.chain_valid,
            proof_is_evidence_only: self.proof_is_evidence_only,
            requires_explicit_review_decision: self.requires_explicit_review_decision,
            automerge_permitted: self.automerge_permitted,
        }
    }
}

/// Task summary row for the project visual-proof overview.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct VisualProofTaskSummaryView {
    /// Task id.
    pub task_id: TaskId,
    /// Task title.
    pub title: String,
    /// Task kind.
    pub kind: TaskKind,
    /// Task status.
    pub status: TaskStatus,
    /// Latest round id overall.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_round_id: Option<RoundId>,
    /// Latest round kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_round_kind: Option<crate::capture::RoundKind>,
    /// Latest round number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_round_number: Option<u32>,
    /// Original intake round id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_round_id: Option<RoundId>,
    /// Latest proof round id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_proof_round_id: Option<RoundId>,
    /// True when the latest proof round is also the latest round overall.
    pub latest_proof_is_latest_round: bool,
    /// True when the latest proof round has at least one human acknowledgement.
    pub latest_proof_confirmed: bool,
    /// True when the latest proof round is unconfirmed and still the latest round.
    pub needs_confirmation: bool,
    /// Original annotation count.
    pub original_annotation_count: u32,
    /// Latest proof annotation count.
    pub proof_annotation_count: u32,
    /// Latest proof artifact count.
    pub proof_artifact_count: u32,
    /// Needs-attention reasons from the shared projection.
    #[serde(default)]
    pub needs_attention: Vec<NeedsAttentionReason>,
    /// Whether the persisted round chain is valid.
    pub chain_valid: bool,
    /// Always true: proof rounds are evidence only.
    pub proof_is_evidence_only: bool,
    /// Always true: an explicit review decision remains required.
    pub requires_explicit_review_decision: bool,
    /// Always false: proof evidence never permits automatic merge.
    pub automerge_permitted: bool,
}

/// Project visual-proof overview page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct VisualProofProjectView {
    /// Project id.
    pub project_id: ProjectId,
    /// Snapshot generation timestamp.
    pub generated_at: Timestamp,
    /// Total tasks with visual rounds.
    pub total: u32,
    /// True when the item list was bounded.
    pub truncated: bool,
    /// Task summaries ordered by needs-attention/updated order.
    #[serde(default)]
    pub items: Vec<VisualProofTaskSummaryView>,
}

/// Event payload emitted when a worker proof round is accepted (`proof.round_created`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProofRoundCreatedPayload {
    /// Task id.
    pub task_id: TaskId,
    /// Run id that produced the proof.
    pub run_id: RunId,
    /// Created proof round id.
    pub round_id: RoundId,
    /// Capture linked to the proof round.
    pub capture_id: CaptureId,
    /// Monotonic round number allocated by the server.
    pub round_number: u32,
    /// Number of proof artifacts linked.
    pub artifact_count: u32,
    /// Number of proof annotations persisted.
    pub annotation_count: u32,
    /// True when the round chain was valid at creation time.
    pub chain_valid: bool,
}

impl Validate for ProofRoundCreatedPayload {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.round_number == 0 {
            issues.push(ValidationIssue::body(
                "/round_number",
                "out_of_range",
                "Round number starts at 1.",
            ));
        }
        if self.artifact_count == 0 {
            issues.push(ValidationIssue::body(
                "/artifact_count",
                "out_of_range",
                "A proof round requires at least one artifact.",
            ));
        }
        if usize::try_from(self.artifact_count).unwrap_or(usize::MAX) > MAX_PROOF_ARTIFACTS {
            issues.push(ValidationIssue::body(
                "/artifact_count",
                "out_of_range",
                format!("At most {MAX_PROOF_ARTIFACTS} proof artifacts are allowed."),
            ));
        }
        if usize::try_from(self.annotation_count).unwrap_or(usize::MAX) > MAX_PROOF_ANNOTATIONS {
            issues.push(ValidationIssue::body(
                "/annotation_count",
                "out_of_range",
                format!("At most {MAX_PROOF_ANNOTATIONS} proof annotations are allowed."),
            ));
        }
        issues
    }
}

/// Run evidence event payload for an uploaded proof round (`run.event` inner payload).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProofRoundRunEvidencePayload {
    /// Created proof round id.
    pub round_id: RoundId,
    /// Monotonic round number.
    pub round_number: u32,
    /// Capture linked to the proof round.
    pub capture_id: CaptureId,
    /// Linked artifact ids (bounded).
    #[serde(default)]
    pub artifact_ids: Vec<ArtifactId>,
    /// Persisted annotation count.
    pub annotation_count: u32,
    /// Redacted bounded summary when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

impl Validate for ProofRoundRunEvidencePayload {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.round_number == 0 {
            issues.push(ValidationIssue::body(
                "/round_number",
                "out_of_range",
                "Round number starts at 1.",
            ));
        }
        if self.artifact_ids.len() > MAX_PROOF_ARTIFACTS {
            issues.push(ValidationIssue::body(
                "/artifact_ids",
                "too_long",
                format!("At most {MAX_PROOF_ARTIFACTS} artifact ids are allowed."),
            ));
        }
        push_optional_text(
            &mut issues,
            "/summary",
            self.summary.as_deref(),
            MAX_CAPTURE_NOTE_CHARS,
        );
        issues
    }
}

/// Confirmation event payload (acknowledgement only; never a merge approval).
///
/// Additive alias over [`crate::visual::ProofConfirmedPayload`] kept here for P5-06 fixtures.
pub type ProofConfirmationPayload = crate::visual::ProofConfirmedPayload;

/// Convenience conversion from a visual proof round view to the canonical round document.
impl From<VisualProofRoundView> for VisualRound {
    fn from(view: VisualProofRoundView) -> Self {
        view.round.round
    }
}

/// Convenience conversion listing proof annotations on a round view.
impl VisualProofRoundView {
    /// Returns the proof annotation count for this round.
    #[must_use]
    pub fn annotation_count(&self) -> usize {
        self.annotations.len()
    }

    /// Returns the original capture actor kind label for UI badges.
    #[must_use]
    pub fn round_actor(&self) -> &ActorRef {
        &self.round.round.created_by
    }
}

fn is_valid_part_name(value: &str) -> bool {
    let mut bytes = value.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    first.is_ascii_lowercase()
        && value.len() <= 64
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

fn is_valid_mime(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 100
        && value.contains('/')
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase()
                || byte.is_ascii_digit()
                || matches!(byte, b'/' | b'+' | b'.' | b'-')
        })
}

/// Returns the `CursorPage` alias for future project overview pagination use.
pub type ProofArtifactPage = CursorPage<ProofArtifactView>;

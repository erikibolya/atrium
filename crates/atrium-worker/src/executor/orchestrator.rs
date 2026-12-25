//! Read-only orchestrator planning helpers and intake attachment staging (Aria goal runs).

use std::fmt::Write as _;
use std::path::Path;

use atrium_contracts::domain::TaskKind as WireTaskKind;
use atrium_contracts::orchestrator::{
    MAX_ORCHESTRATOR_PLAN_INPUT_BYTES, ORCHESTRATOR_PLAN_PROMPT_CONTRACT, ORCHESTRATOR_ROLE_KEY,
    OrchestratorPlanPayload,
};
use atrium_contracts::validation::Validate;
use atrium_contracts::worker::RunTaskPayload;
use sha2::{Digest, Sha256};

use super::{AttachmentFetcher, ExecFailure, ExecRedactor};
use atrium_core::FailureReason;

/// Returns true for Aria orchestrator planning runs.
pub(super) fn is_orchestrator(payload: &RunTaskPayload) -> bool {
    payload.task.kind == WireTaskKind::Implementation
        && payload
            .task
            .role_key
            .as_deref()
            .is_some_and(|role| role.eq_ignore_ascii_case(ORCHESTRATOR_ROLE_KEY))
}

/// Read-only runs skip builds and commits. Actionable plans still receive independent review.
pub(super) fn is_read_only(payload: &RunTaskPayload) -> bool {
    payload.task.kind == WireTaskKind::Audit || is_orchestrator(payload)
}

fn attachment_root(task_id: &str) -> String {
    format!(".atrium/intake/{task_id}")
}

/// Builds the agent prompt with attachment paths and (for orchestrator runs) the plan contract.
pub(super) fn build_prompt(payload: &RunTaskPayload, task_id: &str) -> String {
    let mut prompt = payload.agent_prompt.text.trim_end().to_owned();
    if !payload.attachments.is_empty() {
        prompt.push_str("\n\n=== ATTACHMENTS ===\n");
        prompt.push_str(
            "The following intake attachments were staged as read-only reference files inside this worktree:\n",
        );
        for attachment in &payload.attachments {
            let _ = writeln!(
                prompt,
                "- {} ({} · {} · {} bytes)",
                attachment.relative_path,
                attachment.filename,
                attachment.mime,
                attachment.size_bytes
            );
        }
        prompt.push_str(
            "Read them with your tools when useful. Do not modify or commit them; the worker removes staged attachments after the run.\n",
        );
    }
    if is_orchestrator(payload) {
        prompt.push_str("\n\n");
        prompt.push_str(ORCHESTRATOR_PLAN_PROMPT_CONTRACT.trim_end());
    }
    let _ = task_id;
    prompt
}

fn safe_relative_segments(relative_path: &str) -> Option<Vec<&str>> {
    if relative_path.is_empty() || relative_path.starts_with('/') || relative_path.contains('\\') {
        return None;
    }
    let segments: Vec<&str> = relative_path.split('/').collect();
    if segments
        .iter()
        .any(|segment| segment.is_empty() || *segment == "." || *segment == "..")
    {
        return None;
    }
    Some(segments)
}

/// Downloads and stages all intake attachments into the prepared worktree.
///
/// # Errors
///
/// Returns an infrastructure `artifact_io_failed` failure when no fetcher is configured, a
/// download fails, or the content hash does not match the server-declared sha256.
pub(super) async fn stage_attachments(
    fetcher: Option<&std::sync::Arc<dyn AttachmentFetcher>>,
    payload: &RunTaskPayload,
    task_id: &str,
    worktree_root: &Path,
    redactor: &ExecRedactor,
) -> Result<(), ExecFailure> {
    if payload.attachments.is_empty() {
        return Ok(());
    }
    let Some(fetcher) = fetcher else {
        return Err(ExecFailure::new(
            FailureReason::ArtifactIoFailed,
            "attachment_fetcher_unavailable",
            true,
            "Attachments were supplied but the worker has no attachment downloader configured.",
            redactor,
        ));
    };
    cleanup_staged_attachments(worktree_root, task_id);
    for attachment in &payload.attachments {
        let Some(segments) = safe_relative_segments(&attachment.relative_path) else {
            return Err(ExecFailure::new(
                FailureReason::ArtifactIoFailed,
                "attachment_path_invalid",
                false,
                "Attachment path was not a safe relative POSIX path.",
                redactor,
            ));
        };
        let bytes = fetcher
            .fetch(attachment.artifact_id)
            .await
            .map_err(|error| {
                ExecFailure::new(
                    FailureReason::ArtifactIoFailed,
                    "attachment_download_failed",
                    true,
                    format!("Attachment download failed: {}", redactor.text(&error, 200)),
                    redactor,
                )
            })?;
        let mut hasher = Sha256::new();
        hasher.update(&bytes);
        let digest = hasher.finalize();
        let mut hex = String::with_capacity(digest.len() * 2);
        for byte in digest {
            let _ = write!(hex, "{byte:02x}");
        }
        let expected = attachment.sha256.to_string();
        if expected != format!("sha256:{hex}") {
            return Err(ExecFailure::new(
                FailureReason::ArtifactIoFailed,
                "attachment_hash_mismatch",
                false,
                "Downloaded attachment content did not match its sha256 hash.",
                redactor,
            ));
        }
        let mut target = worktree_root.to_path_buf();
        for segment in segments {
            target.push(segment);
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                ExecFailure::new(
                    FailureReason::ArtifactIoFailed,
                    "attachment_stage_failed",
                    false,
                    format!(
                        "Attachment staging failed: {}",
                        redactor.text(&error.to_string(), 200)
                    ),
                    redactor,
                )
            })?;
        }
        std::fs::write(&target, &bytes).map_err(|error| {
            ExecFailure::new(
                FailureReason::ArtifactIoFailed,
                "attachment_stage_failed",
                false,
                format!(
                    "Attachment staging failed: {}",
                    redactor.text(&error.to_string(), 200)
                ),
                redactor,
            )
        })?;
    }
    Ok(())
}

/// Removes only this task's staged intake attachments (and empty parent dirs).
pub(super) fn cleanup_staged_attachments(worktree_root: &Path, task_id: &str) {
    let task_dir = worktree_root.join(attachment_root(task_id));
    let _ = std::fs::remove_dir_all(&task_dir);
    let intake_dir = worktree_root.join(".atrium/intake");
    let _ = std::fs::remove_dir(&intake_dir);
    let atrium_dir = worktree_root.join(".atrium");
    let _ = std::fs::remove_dir(&atrium_dir);
}

/// Typed planner output parsing failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum PlanParseError {
    /// Empty output.
    Empty,
    /// Output exceeded the raw input cap.
    Oversized,
    /// Not one JSON object (also covers invalid JSON).
    Malformed,
    /// Parsed but failed contract validation.
    Invalid { path: String, code: String },
}

impl PlanParseError {
    pub(super) fn message(&self) -> String {
        match self {
            Self::Empty => "Orchestrator returned an empty plan.".to_owned(),
            Self::Oversized => format!(
                "Orchestrator plan exceeded the {MAX_ORCHESTRATOR_PLAN_INPUT_BYTES}-byte input cap."
            ),
            Self::Malformed => {
                "Orchestrator output did not match the strict JSON plan contract.".to_owned()
            }
            Self::Invalid { path, code } => format!(
                "Orchestrator plan failed contract validation at `{}` ({code}).",
                if path.is_empty() { "/" } else { path.as_str() }
            ),
        }
    }
}

fn strip_code_fence(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("```") {
        let rest = rest
            .strip_prefix("json")
            .or_else(|| rest.strip_prefix("JSON"))
            .unwrap_or(rest);
        let rest = rest.trim_start_matches(['\r', '\n']);
        if let Some(end) = rest.rfind("```") {
            return rest[..end].trim();
        }
        return rest.trim();
    }
    trimmed
}

/// Parses, validates and redacts one orchestrator plan from agent output.
///
/// # Errors
///
/// Returns [`PlanParseError`] for empty, oversized, malformed or contract-invalid output.
pub(super) fn parse_plan(
    raw: &str,
    redactor: &ExecRedactor,
) -> Result<OrchestratorPlanPayload, PlanParseError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(PlanParseError::Empty);
    }
    if raw.len() > MAX_ORCHESTRATOR_PLAN_INPUT_BYTES {
        return Err(PlanParseError::Oversized);
    }
    let json_text = strip_code_fence(trimmed);
    let mut plan: OrchestratorPlanPayload =
        serde_json::from_str(json_text).map_err(|_| PlanParseError::Malformed)?;
    if let Err(issues) = plan.validate() {
        let first = issues.first();
        return Err(PlanParseError::Invalid {
            path: first.map_or_else(String::new, |issue| issue.path.clone()),
            code: first.map_or_else(|| "invalid".to_owned(), |issue| issue.code.clone()),
        });
    }
    let redact = |text: &str| redactor.config().redact_text(text);
    plan.summary = redact(&plan.summary);
    plan.evidence = redact(&plan.evidence);
    for (index, rule) in plan.rules.iter().enumerate() {
        if [
            rule.source.as_str(),
            rule.applies_to.as_str(),
            rule.rule.as_str(),
        ]
        .into_iter()
        .any(|text| redact(text) != text)
        {
            return Err(PlanParseError::Invalid {
                path: format!("/rules/{index}"),
                code: "sensitive_value".to_owned(),
            });
        }
    }
    for check in &mut plan.checks {
        check.source = redact(&check.source);
        check.initial = redact(&check.initial);
        check.expected = redact(&check.expected);
        check.test = redact(&check.test);
    }
    for draft in &mut plan.tasks {
        draft.title = redact(&draft.title);
        draft.description = redact(&draft.description);
        draft.acceptance_criteria = redact(&draft.acceptance_criteria);
    }
    if let Err(issues) = plan.validate() {
        let first = issues.first();
        return Err(PlanParseError::Invalid {
            path: first.map_or_else(String::new, |issue| issue.path.clone()),
            code: first.map_or_else(|| "invalid".to_owned(), |issue| issue.code.clone()),
        });
    }
    Ok(plan)
}

/// Maps a plan parse failure to the typed configuration failure returned to the server.
pub(super) fn plan_failure(error: &PlanParseError, redactor: &ExecRedactor) -> ExecFailure {
    ExecFailure::new(
        FailureReason::ConfigurationFailed,
        "orchestrator_plan_invalid",
        false,
        error.message(),
        redactor,
    )
    .with_diagnostic("stage", serde_json::json!("orchestrator"), redactor)
}

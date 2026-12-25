//! Read-only audit execution helpers for `TaskKind::Audit` runs (P3-06).
//!
//! # Read-only contract
//!
//! The audit executor reuses the server-rendered agent prompt, appends the deterministic
//! [`AUDIT_REPORT_PROMPT_CONTRACT`] JSON contract, and runs exactly one agent session in the
//! prepared worktree. It never commits, verifies, reviews or merges. After the agent finishes the
//! worker verifies that the worktree branch/head/dirty state and the base repository default branch
//! are unchanged; any mutation fails the run with the task-attributable `audit_worktree_modified`
//! (or `audit_repository_modified`) error (`verify_dirty_tree` failure reason) instead of silently
//! ignoring changes.
//!
//! # Report parsing and failure classification
//!
//! The agent must return exactly one strict JSON object matching
//! [`atrium_contracts::audit_tasks::AuditReportPayload`] (`deny_unknown_fields`). Malformed, empty
//! or oversized output is classified as [`FailureReason::AuditReportInvalid`]: the core
//! `FailureClass::Configuration` block path refunds the claimed agent attempt, blocks the task for
//! attention and never fabricates a successful audit report. OpenCode/session/timeout failures
//! remain infrastructure failures handled by the shared classifier. All report text is redacted
//! with the run-scoped secret set before it is returned in the bounded result payload; large
//! evidence stays referenced through relative evidence refs / P2-07 artifact references.

use atrium_contracts::audit_tasks::{
    AUDIT_REPORT_PROMPT_CONTRACT, AuditReportPayload, MAX_AUDIT_REPORT_INPUT_BYTES,
    validate_and_redact_audit_report,
};
use atrium_contracts::validation::Validate;

use crate::runtime::CommandContext;
use crate::worktree::{PreparedWorktree, WorktreeError};

use super::ExecRedactor;

/// Appends the deterministic audit report JSON contract to the server-rendered base prompt.
///
/// The contract is always appended (never skipped based on prompt content) so untrusted task
/// text cannot suppress or spoof the audit report contract.
#[must_use]
pub(super) fn audit_prompt(base_prompt: &str) -> String {
    format!(
        "{}\n\n{}",
        base_prompt.trim_end(),
        AUDIT_REPORT_PROMPT_CONTRACT.trim_end()
    )
}

/// Typed audit report parsing failure (safe messages only; never echoes raw agent output).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum AuditReportError {
    /// The agent returned empty/whitespace output.
    Empty,
    /// The raw output exceeded the bounded pre-parse cap.
    Oversized,
    /// The output was not one strict audit report JSON object.
    Malformed,
    /// The report parsed but violated the audit report contract/caps.
    Invalid {
        /// First deterministic validation issue path.
        path: String,
        /// First deterministic validation issue code.
        code: String,
    },
}

impl AuditReportError {
    #[allow(clippy::unused_self)]
    pub(super) const fn code(&self) -> &'static str {
        "audit_report_invalid"
    }

    #[allow(clippy::unused_self)]
    pub(super) const fn kind(&self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::Oversized => "oversized",
            Self::Malformed => "malformed",
            Self::Invalid { .. } => "invalid",
        }
    }

    pub(super) fn message(&self) -> String {
        match self {
            Self::Empty => {
                "Audit agent returned an empty report; a strict structured report is required."
                    .to_owned()
            }
            Self::Oversized => {
                format!("Audit report exceeded the {MAX_AUDIT_REPORT_INPUT_BYTES}-byte input cap.")
            }
            Self::Malformed => {
                "Audit agent output did not match the strict structured audit report contract."
                    .to_owned()
            }
            Self::Invalid { path, code } => format!(
                "Audit report failed contract validation at `{}` ({code}).",
                if path.is_empty() { "/" } else { path.as_str() }
            ),
        }
    }
}

/// Parses, validates, redacts and bounds one strict JSON audit report from agent output.
///
/// Only a single JSON object with no surrounding prose/markdown is accepted.
///
/// # Errors
///
/// Returns [`AuditReportError`] for empty, oversized, malformed or contract-invalid output.
pub(super) fn parse_audit_report(
    raw: &str,
    redactor: &ExecRedactor,
) -> Result<AuditReportPayload, AuditReportError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AuditReportError::Empty);
    }
    if raw.len() > MAX_AUDIT_REPORT_INPUT_BYTES {
        return Err(AuditReportError::Oversized);
    }
    let report: AuditReportPayload =
        serde_json::from_str(trimmed).map_err(|_| AuditReportError::Malformed)?;
    if let Err(issues) = report.validate() {
        let first = issues.first();
        return Err(AuditReportError::Invalid {
            path: first.map_or_else(String::new, |issue| issue.path.clone()),
            code: first.map_or_else(|| "invalid".to_owned(), |issue| issue.code.clone()),
        });
    }
    // Apply the run-scoped known-secret redactor first (worker token, lease token, OpenCode
    // secrets), then the shared contract redaction/validation pass.
    let redacted = redact_with_exec(report, redactor);
    let (report, _info) = validate_and_redact_audit_report(&redacted).map_err(|issues| {
        let first = issues.first();
        AuditReportError::Invalid {
            path: first.map_or_else(String::new, |issue| issue.path.clone()),
            code: first.map_or_else(|| "invalid".to_owned(), |issue| issue.code.clone()),
        }
    })?;
    Ok(report)
}

fn redact_with_exec(report: AuditReportPayload, redactor: &ExecRedactor) -> AuditReportPayload {
    let redact = |text: &str| redactor.config().redact_text(text);
    AuditReportPayload {
        schema_version: report.schema_version,
        summary: redact(&report.summary),
        scope: atrium_contracts::audit_tasks::AuditScope {
            description: redact(&report.scope.description),
            paths: report.scope.paths.iter().map(|p| redact(p)).collect(),
        },
        findings: report
            .findings
            .into_iter()
            .map(|finding| atrium_contracts::audit_tasks::AuditFinding {
                finding_key: finding.finding_key,
                severity: finding.severity,
                title: finding.title.as_deref().map(redact),
                description: redact(&finding.description),
                evidence_refs: finding
                    .evidence_refs
                    .iter()
                    .map(|reference| redact(reference))
                    .collect(),
                recommended_remediation: redact(&finding.recommended_remediation),
            })
            .collect(),
    }
}

/// Verifies the base repository's default branch head still matches the commit prepared for the
/// audit run.
///
/// Returns `Ok(true)` when unchanged, `Ok(false)` when the base branch moved (mutation attempt),
/// and a typed worktree error for repository/runner failures (infrastructure).
///
/// # Errors
///
/// Returns [`WorktreeError`] when the base branch/repository cannot be resolved.
pub(super) fn repository_base_unchanged(
    context: &CommandContext,
    project_id: &str,
    prepared: &PreparedWorktree,
) -> Result<bool, WorktreeError> {
    let resolved = context
        .services
        .worktree()
        .resolve_base(project_id, Some(&prepared.base_branch))?;
    Ok(resolved.commit == prepared.base_commit)
}

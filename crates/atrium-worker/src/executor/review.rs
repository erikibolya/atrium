//! Strict reviewer verdict parsing for the P2-06 run executor.
//!
//! The server-rendered reviewer template ends with the `=== VERDICT CONTRACT ===` section requiring
//! exactly one JSON object and nothing else:
//!
//! ```json
//! {"verdict":"approve"|"reject","summary":"...","findings":[{"file":"...","line":1,
//!   "severity":"blocker"|"major"|"minor"|"nit","message":"..."}],"feedback":"..."}
//! ```
//!
//! The parser is strict: surrounding whitespace is tolerated, but any other text, unknown fields,
//! unsupported verdict/severity values, missing/empty finding messages, or a `reject` without a
//! finding or non-empty feedback is rejected as malformed. Malformed reviewer output is a reviewer
//! configuration failure (blocks for attention, never a fake approval and never consumes a task
//! attempt).

use atrium_contracts::domain::{ReviewFinding, ReviewFindingSeverity, ReviewVerdict};
use serde::Deserialize;

use super::ExecRedactor;

/// Maximum reviewer findings accepted from one verdict.
const MAX_FINDINGS: usize = 200;
/// Contract bounds matching `ReviewerOutcome` validation.
const MAX_SUMMARY_CHARS: usize = 2_000;
const MAX_FEEDBACK_CHARS: usize = 16_000;
const MAX_FINDING_FILE_CHARS: usize = 1_024;
const MAX_FINDING_MESSAGE_CHARS: usize = 4_000;

/// Parsed, redacted, bounded reviewer verdict.
pub(super) struct ParsedVerdict {
    pub(super) verdict: ReviewVerdict,
    pub(super) findings: Vec<ReviewFinding>,
    pub(super) feedback: Option<String>,
    pub(super) summary: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawVerdict {
    verdict: String,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    findings: Vec<RawFinding>,
    #[serde(default)]
    feedback: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFinding {
    file: String,
    #[serde(default)]
    line: Option<u32>,
    severity: String,
    message: String,
}

/// Parses one strict reviewer verdict JSON object from the reviewer session summary.
///
/// # Errors
///
/// Returns a fixed, safe diagnostic message when the output is not exactly one valid verdict object
/// satisfying the contract rules.
pub(super) fn parse_reviewer_verdict(
    raw: &str,
    redactor: &ExecRedactor,
) -> Result<ParsedVerdict, &'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Reviewer returned an empty response.");
    }
    let parsed: RawVerdict = serde_json::from_str(trimmed)
        .map_err(|_| "Reviewer output did not match the structured verdict contract.")?;
    let verdict = match parsed.verdict.trim().to_ascii_lowercase().as_str() {
        "approve" => ReviewVerdict::Approve,
        "reject" => ReviewVerdict::Reject,
        _ => return Err("Reviewer verdict must be `approve` or `reject`."),
    };
    if parsed.findings.len() > MAX_FINDINGS {
        return Err("Reviewer returned too many findings.");
    }
    let mut findings = Vec::with_capacity(parsed.findings.len());
    for finding in parsed.findings {
        let message = finding.message.trim();
        if message.is_empty() {
            return Err("Reviewer finding message must not be empty.");
        }
        let severity = match finding.severity.trim().to_ascii_lowercase().as_str() {
            "blocker" => ReviewFindingSeverity::Blocker,
            "major" => ReviewFindingSeverity::Major,
            "minor" => ReviewFindingSeverity::Minor,
            "nit" => ReviewFindingSeverity::Nit,
            _ => return Err("Reviewer finding severity is not supported."),
        };
        if finding.line == Some(0) {
            return Err("Reviewer finding line numbers start at 1.");
        }
        findings.push(ReviewFinding {
            file: redactor.text(finding.file.trim(), MAX_FINDING_FILE_CHARS),
            line: finding.line,
            severity,
            message: redactor.text(message, MAX_FINDING_MESSAGE_CHARS),
        });
    }
    let summary = parsed
        .summary
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| redactor.text(text, MAX_SUMMARY_CHARS));
    let feedback = parsed
        .feedback
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| redactor.text(text, MAX_FEEDBACK_CHARS));
    if verdict == ReviewVerdict::Reject && findings.is_empty() && feedback.is_none() {
        return Err("A reject verdict must include a finding or non-empty feedback.");
    }
    Ok(ParsedVerdict {
        verdict,
        findings,
        feedback,
        summary,
    })
}

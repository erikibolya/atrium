//! Deterministic review feedback fingerprints and retry/split/block rules.
//!
//! The reviewer evidence fingerprint is a lowercase SHA-256 hex digest over the verdict, typed
//! error code/message, normalized summary/feedback and the blocker/major findings sorted by
//! severity, file, line and message. Timestamps, approval IDs and the order in which the model
//! listed findings are not part of the hash. A new signature means the reviewer is asking for
//! something different (progress); the same signature repeated means the builder is stuck on the
//! same requirement.

use std::collections::HashSet;
use std::fmt;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::model::TaskStatus;

mod excerpt;

/// Reviewer verdict recorded as evidence; it is never the final task decision by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewVerdict {
    /// The reviewer approved the run.
    Approve,
    /// The reviewer rejected the run and supplied feedback/findings.
    Reject,
    /// The reviewer could not produce a usable verdict.
    Error,
}

impl ReviewVerdict {
    /// Returns the stable `snake_case` wire name of this verdict.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::Reject => "reject",
            Self::Error => "error",
        }
    }
}

impl fmt::Display for ReviewVerdict {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Severity of one reviewer finding.
///
/// Declaration order is significant: sorting findings by severity places `Blocker` before
/// `Major`, which keeps the feedback signature stable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewFindingSeverity {
    /// Blocks approval; must be fixed.
    Blocker,
    /// Significant issue; included in the feedback signature.
    Major,
    /// Minor issue; excluded from the signature.
    Minor,
    /// Trivial nit; excluded from the signature.
    Nit,
}

impl ReviewFindingSeverity {
    /// Returns the stable `snake_case` wire name of this severity.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Blocker => "blocker",
            Self::Major => "major",
            Self::Minor => "minor",
            Self::Nit => "nit",
        }
    }

    /// True for `Blocker` and `Major` findings, which participate in the signature.
    #[must_use]
    pub const fn is_significant(self) -> bool {
        matches!(self, Self::Blocker | Self::Major)
    }
}

impl fmt::Display for ReviewFindingSeverity {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// One structured reviewer finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewFinding {
    /// File path the finding refers to (empty when unlocated).
    pub file: String,
    /// Optional one-based line number.
    pub line: Option<u32>,
    /// Severity of the finding.
    pub severity: ReviewFindingSeverity,
    /// Finding message text.
    pub message: String,
}

impl ReviewFinding {
    /// Creates a finding.
    #[must_use]
    pub fn new(
        file: impl Into<String>,
        line: Option<u32>,
        severity: ReviewFindingSeverity,
        message: impl Into<String>,
    ) -> Self {
        Self {
            file: file.into(),
            line,
            severity,
            message: message.into(),
        }
    }
}

/// Reviewer evidence used to compute a feedback signature.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewEvidence {
    /// Reviewer verdict; `None` cannot describe a decision and produces no signature.
    pub verdict: Option<ReviewVerdict>,
    /// Stable machine-readable error code when the reviewer errored.
    pub error_code: Option<String>,
    /// Short reviewer summary.
    pub summary: Option<String>,
    /// Structured findings.
    pub findings: Vec<ReviewFinding>,
    /// Reviewer error message.
    pub error: Option<String>,
    /// Reviewer feedback text.
    pub feedback: Option<String>,
}

/// Deterministic fingerprint of reviewer evidence that drives automatic retries.
#[derive(Debug, Clone, Copy)]
pub struct ReviewFeedbackSignature;

impl ReviewFeedbackSignature {
    /// Full signature length (lowercase SHA-256 hex).
    pub const LENGTH: usize = 64;
    /// Short prefix suitable for a compact UI label.
    pub const SHORT_LENGTH: usize = 12;

    /// Computes the signature from structured review evidence.
    ///
    /// Returns `None` when `evidence.verdict` is `None`, because a missing verdict cannot describe
    /// a review decision.
    #[must_use]
    pub fn compute(evidence: &ReviewEvidence) -> Option<String> {
        Self::compute_parts(
            evidence.verdict,
            evidence.error_code.as_deref(),
            evidence.summary.as_deref(),
            &evidence.findings,
            evidence.error.as_deref(),
            evidence.feedback.as_deref(),
        )
    }

    /// Computes the signature from individual review evidence fields.
    ///
    /// Returns `None` when `verdict` is `None`.
    #[must_use]
    pub fn compute_parts(
        verdict: Option<ReviewVerdict>,
        error_code: Option<&str>,
        summary: Option<&str>,
        findings: &[ReviewFinding],
        error: Option<&str>,
        feedback: Option<&str>,
    ) -> Option<String> {
        let verdict = verdict?;

        let mut payload = String::with_capacity(512);
        append_field(&mut payload, "verdict", verdict.as_str());
        append_field(&mut payload, "errorCode", &normalize(error_code));
        append_field(&mut payload, "summary", &normalize(summary));
        append_field(&mut payload, "feedback", &normalize(feedback));
        append_field(&mut payload, "error", &normalize(error));

        let mut significant: Vec<NormalizedFinding> = findings
            .iter()
            .filter(|finding| finding.severity.is_significant())
            .map(|finding| NormalizedFinding {
                severity: finding.severity,
                file: normalize(Some(&finding.file)),
                line: finding.line,
                message: normalize(Some(&finding.message)),
            })
            .collect();
        significant.sort();

        append_field(&mut payload, "findings", &significant.len().to_string());
        for finding in &significant {
            let line = finding
                .line
                .map_or_else(String::new, |line| line.to_string());
            append_field(
                &mut payload,
                "finding",
                &format!(
                    "{}|{}|{}|{}",
                    finding.severity, finding.file, line, finding.message
                ),
            );
        }

        let digest = Sha256::digest(payload.as_bytes());
        Some(hex_lower(&digest))
    }

    /// Returns a short display prefix of a signature, never claiming more precision than it has.
    #[must_use]
    pub fn shorten(signature: &str) -> String {
        let trimmed = signature.trim();
        trimmed.chars().take(Self::SHORT_LENGTH).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct NormalizedFinding {
    severity: ReviewFindingSeverity,
    file: String,
    line: Option<u32>,
    message: String,
}

impl Ord for NormalizedFinding {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.severity
            .cmp(&other.severity)
            .then_with(|| self.file.cmp(&other.file))
            .then_with(|| {
                self.line
                    .unwrap_or(u32::MAX)
                    .cmp(&other.line.unwrap_or(u32::MAX))
            })
            .then_with(|| self.message.cmp(&other.message))
    }
}

impl PartialOrd for NormalizedFinding {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

fn append_field(payload: &mut String, name: &str, value: &str) {
    payload.push_str(name);
    payload.push(':');
    payload.push_str(&value.len().to_string());
    payload.push(':');
    payload.push_str(value);
    payload.push('\n');
}

fn normalize(value: Option<&str>) -> String {
    value.map_or_else(String::new, |text| {
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    })
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    output
}

/// Prior automatic review rejection signatures, newest first.
///
/// A substantive human decision ends the automatic history. A synthetic unblock
/// only starts a new streak; older signatures remain in the distinct count.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewFeedbackHistory {
    /// Signatures of prior automatic rejections, newest first.
    pub signatures: Vec<String>,
    /// Older signatures separated by a streak reset.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub before_reset: Vec<String>,
}

impl ReviewFeedbackHistory {
    /// Creates a history from signatures ordered newest first.
    #[must_use]
    pub fn new(signatures_newest_first: Vec<String>) -> Self {
        Self {
            signatures: signatures_newest_first,
            before_reset: Vec::new(),
        }
    }

    /// Returns a history with `signature` prepended as the newest entry.
    #[must_use]
    pub fn with_signature(&self, signature: impl Into<String>) -> Self {
        let mut signatures = Vec::with_capacity(self.signatures.len() + 1);
        signatures.push(signature.into());
        signatures.extend(self.signatures.iter().cloned());
        Self {
            signatures,
            before_reset: self.before_reset.clone(),
        }
    }

    /// Counts consecutive prior signatures equal to `signature` from the newest entry.
    ///
    /// Returns zero for an empty or blank signature.
    #[must_use]
    pub fn consecutive_same_signature(&self, signature: &str) -> u32 {
        if signature.trim().is_empty() {
            return 0;
        }

        let count = self
            .signatures
            .iter()
            .take_while(|prior| prior.as_str() == signature)
            .count();
        u32::try_from(count).unwrap_or(u32::MAX)
    }

    /// Number of times `signature` has occurred including the current rejection.
    ///
    /// This is `1 + consecutive_same_signature(signature)` when `signature` is non-blank, and one
    /// when the signature is missing.
    #[must_use]
    pub fn same_signature_repeat(&self, signature: &str) -> u32 {
        if signature.trim().is_empty() {
            return 1;
        }

        self.consecutive_same_signature(signature).saturating_add(1)
    }

    /// Counts distinct signatures including the current `signature`, with a minimum of one.
    #[must_use]
    pub fn distinct_signature_count(&self, signature: Option<&str>) -> u32 {
        let mut distinct = HashSet::new();
        if let Some(current) = signature
            && !current.trim().is_empty()
        {
            distinct.insert(current);
        }
        for prior in self.signatures.iter().chain(&self.before_reset) {
            distinct.insert(prior.as_str());
        }

        u32::try_from(distinct.len().max(1)).unwrap_or(u32::MAX)
    }
}

/// Configured bounds of the automatic review-feedback retry policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewFeedbackLimits {
    /// Maximum repeat count of one signature before stalling; zero stalls on first occurrence, a
    /// negative value disables the guard.
    pub same_signature_limit: i32,
    /// Maximum distinct signatures before splitting; a non-positive value disables the cap.
    pub max_distinct_attempts: i32,
    /// Independent blocker count that splits immediately; a non-positive value disables the check.
    pub multiple_blocker_limit: i32,
}

impl ReviewFeedbackLimits {
    /// Safe defaults tuned for autonomous review iteration: `(1, 12, 2)`.
    ///
    /// A repeated identical signature still stalls immediately after one repeat and two
    /// independent blockers still split, while progressing review rounds can continue through
    /// up to twelve distinct feedback signatures before requiring human unblocking.
    pub const DEFAULT: Self = Self {
        same_signature_limit: 1,
        max_distinct_attempts: 12,
        multiple_blocker_limit: 2,
    };
}

impl Default for ReviewFeedbackLimits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Extra agent attempts automatically granted for a progressing review rejection.
pub const REVIEW_PROGRESS_EXTENSION_STEP: u32 = 2;
/// Hard cap for automatic review-progress attempt extensions.
pub const REVIEW_PROGRESS_EXTENSION_CAP: u32 = 24;

/// Returns the extended `max_attempts` when a new, progressing reviewer rejection has exhausted
/// the agent budget and remains within the same-signature, blocker and distinct-signature limits.
///
/// Returns `None` when the budget is not exhausted, the task is already at the cap, the rejection
/// repeats a signature, has too many independent blockers or exceeds the distinct-signature limit.
#[must_use]
pub fn progressing_review_extension_max_attempts(
    attempts_used: u32,
    max_attempts: u32,
    same_signature_repeat: u32,
    distinct_signatures: u32,
    independent_blockers: u32,
    limits: &ReviewFeedbackLimits,
) -> Option<u32> {
    if max_attempts == 0
        || attempts_used < max_attempts
        || max_attempts >= REVIEW_PROGRESS_EXTENSION_CAP
    {
        return None;
    }
    if same_signature_repeat != 1 {
        return None;
    }
    if limits.same_signature_limit >= 0
        && i64::from(same_signature_repeat) > i64::from(limits.same_signature_limit)
    {
        return None;
    }
    if limits.multiple_blocker_limit > 0
        && i64::from(independent_blockers) >= i64::from(limits.multiple_blocker_limit)
    {
        return None;
    }
    if limits.max_distinct_attempts > 0
        && i64::from(distinct_signatures) > i64::from(limits.max_distinct_attempts)
    {
        return None;
    }
    Some(
        max_attempts
            .saturating_add(REVIEW_PROGRESS_EXTENSION_STEP)
            .min(REVIEW_PROGRESS_EXTENSION_CAP),
    )
}

/// What the deterministic review-feedback policy does with a rejection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewFeedbackAction {
    /// Return the task to `Ready` with the reviewer feedback.
    Retry,
    /// Split stalled or multi-blocker feedback into a remediation goal; the original task blocks.
    Split,
    /// Block the task for a human.
    Block,
}

impl ReviewFeedbackAction {
    /// Returns the stable `snake_case` wire name of this action.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Retry => "retry",
            Self::Split => "split",
            Self::Block => "block",
        }
    }
}

impl fmt::Display for ReviewFeedbackAction {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Stable reason code for a review-feedback decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewFeedbackReason {
    /// A prerequisite can only be supplied by a human.
    ExternalDependency,
    /// Repeated recoveries have failed; offer a split to a human.
    ScopeBudgetEscalation,
    /// Feedback changed (or is under the limits); return to `Ready`.
    NewFeedback,
    /// The same signature repeated beyond the configured limit.
    SameSignature,
    /// Too many distinct signatures were seen.
    DistinctSignatureLimit,
    /// Multiple independent blocker findings cannot be answered by one attempt.
    MultipleBlockers,
    /// The hard agent attempt budget is spent.
    AgentBudget,
    /// A task, project or daily budget is exhausted.
    BudgetExhausted,
    /// Reviewer configuration or run evidence is invalid.
    ConfigurationFailure,
}

impl ReviewFeedbackReason {
    /// Returns the stable `snake_case` wire name of this reason.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ExternalDependency => "external_dependency",
            Self::ScopeBudgetEscalation => "scope_budget_escalation",
            Self::NewFeedback => "new_feedback",
            Self::SameSignature => "same_signature",
            Self::DistinctSignatureLimit => "distinct_signature_limit",
            Self::MultipleBlockers => "multiple_blockers",
            Self::AgentBudget => "agent_budget",
            Self::BudgetExhausted => "budget_exhausted",
            Self::ConfigurationFailure => "configuration_failure",
        }
    }
}

impl fmt::Display for ReviewFeedbackReason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Inputs for one deterministic review-feedback decision.
// Evidence, configuration and both budgets are independent and may coincide.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewFeedbackInput {
    /// Required evidence cannot be produced by another implementation run.
    #[serde(default)]
    pub requires_human_evidence: bool,
    /// Committed recovery unblocks for this task, across streak resets.
    #[serde(default)]
    pub prior_recovery_unblocks: u32,
    /// Composable feedback signature for the current rejection.
    pub signature: Option<String>,
    /// Number of times the current signature has repeated, including this rejection.
    pub same_signature_repeat: u32,
    /// Number of distinct signatures seen, including this rejection.
    pub distinct_signatures: u32,
    /// Number of independent blocker findings (distinct files/messages).
    pub independent_blockers: u32,
    /// True when the normal agent attempt budget is spent.
    pub agent_budget_exhausted: bool,
    /// True when a task/project/daily budget is exhausted.
    pub budget_exhausted: bool,
    /// True when reviewer configuration or run evidence is unusable.
    pub configuration_failure: bool,
}

impl Default for ReviewFeedbackInput {
    fn default() -> Self {
        Self {
            requires_human_evidence: false,
            prior_recovery_unblocks: 0,
            signature: None,
            same_signature_repeat: 1,
            distinct_signatures: 1,
            independent_blockers: 0,
            agent_budget_exhausted: false,
            budget_exhausted: false,
            configuration_failure: false,
        }
    }
}

/// Deterministic review-feedback decision with the recomputed counters kept as evidence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewResolution {
    /// Retry, split or block.
    pub action: ReviewFeedbackAction,
    /// Stable reason code for the decision.
    pub reason: ReviewFeedbackReason,
    /// Next persisted task status: `Ready` for retry, `Blocked` for split/block.
    pub next_status: TaskStatus,
    /// Feedback signature, echoed for evidence.
    pub signature: Option<String>,
    /// Normalized same-signature repeat count.
    pub same_signature_repeat: u32,
    /// Normalized distinct-signature count.
    pub distinct_signatures: u32,
    /// Normalized independent-blocker count.
    pub independent_blockers: u32,
}

impl ReviewResolution {
    /// True when the task returns to `Ready` with feedback.
    #[must_use]
    pub fn is_retry(&self) -> bool {
        self.action == ReviewFeedbackAction::Retry
    }

    /// True when the task follows the split path.
    #[must_use]
    pub fn is_split(&self) -> bool {
        self.action == ReviewFeedbackAction::Split
    }

    /// True when the task is blocked for a human.
    #[must_use]
    pub fn is_block(&self) -> bool {
        self.action == ReviewFeedbackAction::Block
    }
}

/// Pure retry rule for reviewer rejections and reviewer errors.
#[derive(Debug, Clone, Copy)]
pub struct ReviewFeedbackPolicy;

impl ReviewFeedbackPolicy {
    /// Lifetime limit on unattended review recoveries per task.
    pub const RECOVERY_LIMIT: u32 = 2;

    /// Stable reasons where a normal queue action would bypass review recovery.
    #[must_use]
    pub fn is_review_block(reason: Option<&str>) -> bool {
        matches!(
            reason,
            Some(
                "same_signature"
                    | "distinct_signature_limit"
                    | "multiple_blockers"
                    | "agent_budget"
                    | "max_attempts"
                    | "external_dependency"
                    | "scope_budget_escalation"
            )
        )
    }

    /// An uncertain merge needs an interactive check of the target branch.
    /// It does not count towards the lifetime limit on reviewer rejections.
    pub const MERGE_RECONCILIATION_REQUIRED: &'static str = "merge_reconciliation_required";

    /// Reasons requiring evidence from a human before a new attempt.
    #[must_use]
    pub fn requires_evidence(reason: Option<&str>) -> bool {
        matches!(
            reason,
            Some("external_dependency" | Self::MERGE_RECONCILIATION_REQUIRED)
        )
    }

    /// These blocks require explicit guidance even with remaining budget.
    #[must_use]
    pub fn requires_guidance(reason: Option<&str>) -> bool {
        Self::requires_evidence(reason) || reason == Some("scope_budget_escalation")
    }

    /// A reserved finding category or an explicit sentence requesting owner evidence.
    /// Do not infer this from references to builds, digests, missing tests or documents.
    #[must_use]
    pub fn requires_human_evidence(text: &str) -> bool {
        Self::human_evidence_request(text).is_some()
    }

    /// Locate the actual request so a bounded decision or retry can tell the
    /// owner what to provide. Use the same recognition rules as the gate.
    #[must_use]
    pub fn human_evidence_request(text: &str) -> Option<&str> {
        let tagged = text.trim_start().strip_prefix("[requires_human_evidence]");
        let body = tagged.unwrap_or(text);
        let separators = ['.', '!', '?', ';', '\n'];
        body.split_inclusive(separators)
            .find(|sentence| {
                let normalized = sentence
                    .trim_end_matches(separators)
                    .trim_start_matches([' ', '-', '*', '\t'])
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .to_ascii_lowercase();
                [
                    "deployment-owner evidence is required",
                    "requires deployment-owner evidence",
                    "deployment-owner evidence required",
                    "only the deployment owner can provide",
                    "owner-supplied evidence is required",
                ]
                .iter()
                .any(|phrase| {
                    normalized
                        .strip_prefix(phrase)
                        .is_some_and(|tail| tail.is_empty() || tail.starts_with([' ', ':', ',']))
                })
            })
            .map(str::trim)
            .or_else(|| tagged.map(|_| text.trim_start()))
    }

    /// Evaluates one review rejection deterministically.
    ///
    /// Evaluation order is deliberate:
    ///
    /// 1. Invalid configuration, external evidence or exhausted spend blocks for a human.
    ///    After two recoveries, a further stall or agent exhaustion recommends a split.
    /// 2. Multiple independent blockers split immediately.
    /// 3. A repeated signature beyond `same_signature_limit` splits as stalled.
    /// 4. Too many distinct signatures splits as unbounded review churn.
    /// 5. An exhausted hard agent budget blocks.
    /// 6. Otherwise the feedback changed/is progressing and the task returns to `Ready` with the
    ///    reviewer feedback.
    ///
    /// A limit of zero for `same_signature_limit` stalls on the first occurrence; a negative value
    /// disables that guard. `max_distinct_attempts <= 0` and `multiple_blocker_limit <= 0` disable
    /// their respective checks.
    #[must_use]
    pub fn evaluate(
        input: &ReviewFeedbackInput,
        limits: &ReviewFeedbackLimits,
    ) -> ReviewResolution {
        let repeat = input.same_signature_repeat.max(1);
        let distinct = input.distinct_signatures.max(1);
        let blockers = input.independent_blockers;

        let decision = |action: ReviewFeedbackAction,
                        reason: ReviewFeedbackReason,
                        next_status: TaskStatus| ReviewResolution {
            action,
            reason,
            next_status,
            signature: input.signature.clone(),
            same_signature_repeat: repeat,
            distinct_signatures: distinct,
            independent_blockers: blockers,
        };

        if input.configuration_failure {
            return decision(
                ReviewFeedbackAction::Block,
                ReviewFeedbackReason::ConfigurationFailure,
                TaskStatus::Blocked,
            );
        }

        if input.requires_human_evidence {
            return decision(
                ReviewFeedbackAction::Block,
                ReviewFeedbackReason::ExternalDependency,
                TaskStatus::Blocked,
            );
        }

        if input.budget_exhausted {
            return decision(
                ReviewFeedbackAction::Block,
                ReviewFeedbackReason::BudgetExhausted,
                TaskStatus::Blocked,
            );
        }

        let stalled = |reason| {
            if input.prior_recovery_unblocks >= Self::RECOVERY_LIMIT {
                decision(
                    ReviewFeedbackAction::Split,
                    ReviewFeedbackReason::ScopeBudgetEscalation,
                    TaskStatus::Blocked,
                )
            } else if reason == ReviewFeedbackReason::AgentBudget {
                decision(ReviewFeedbackAction::Block, reason, TaskStatus::Blocked)
            } else {
                decision(ReviewFeedbackAction::Split, reason, TaskStatus::Blocked)
            }
        };
        if limits.multiple_blocker_limit > 0
            && i64::from(blockers) >= i64::from(limits.multiple_blocker_limit)
        {
            return stalled(ReviewFeedbackReason::MultipleBlockers);
        }

        if limits.same_signature_limit >= 0
            && i64::from(repeat) > i64::from(limits.same_signature_limit)
        {
            return stalled(ReviewFeedbackReason::SameSignature);
        }

        if limits.max_distinct_attempts > 0
            && i64::from(distinct) > i64::from(limits.max_distinct_attempts)
        {
            return stalled(ReviewFeedbackReason::DistinctSignatureLimit);
        }

        if input.agent_budget_exhausted {
            return stalled(ReviewFeedbackReason::AgentBudget);
        }

        decision(
            ReviewFeedbackAction::Retry,
            ReviewFeedbackReason::NewFeedback,
            TaskStatus::Ready,
        )
    }
}

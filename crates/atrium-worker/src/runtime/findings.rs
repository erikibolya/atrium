//! Bound the inputs to the review gate independently of unrelated evidence.
//! Only optional comments use whatever space remains in the final receipt.

use atrium_contracts::domain::ReviewFinding;
use atrium_contracts::validation::JsonSize;
use atrium_contracts::worker::{CommandResultPayload, CommandResultRequest, ReviewerOutcome};
use atrium_core::ReviewFindingSeverity;

use super::{RESULT_ENVELOPE_TARGET_BYTES, result_envelope_size};

type Indexed = (usize, ReviewFinding);

fn significant(item: &ReviewFinding) -> bool {
    ReviewFindingSeverity::from(item.severity).is_significant()
}

/// The same verdict can accompany a tiny verify log or 16,384 four-byte
/// characters. Reserve that space even for the short log, so neither the
/// log nor file lists, minor comments, session IDs or diagnosis change the
/// significant findings used by the server's feedback signature.
pub(super) fn bound_significant(reviewer: &mut ReviewerOutcome) {
    const REVIEW_BYTES: usize = RESULT_ENVELOPE_TARGET_BYTES - 16_384 * 4;
    let text = serde_json::json!([reviewer.summary, reviewer.feedback]);
    let budget = REVIEW_BYTES
        .saturating_sub(JsonSize::measure(&text).map_or(usize::MAX, JsonSize::required));
    let mut remaining = budget;
    for item in reviewer.findings.iter().filter(|item| significant(item)) {
        let Some(left) = remaining.checked_sub(bytes(item)) else {
            let required = reviewer
                .findings
                .iter()
                .enumerate()
                .filter(|(_, item)| significant(item))
                .map(|(i, item)| (i, item.clone()))
                .collect();
            for (index, bounded) in fit_group(required, budget).0 {
                reviewer.findings[index] = bounded;
            }
            return;
        };
        remaining = left;
    }
}

pub(super) fn fit_comments(request: &mut CommandResultRequest) {
    if result_envelope_size(request) <= RESULT_ENVELOPE_TARGET_BYTES {
        return;
    }
    let Some(CommandResultPayload::RunTask(run)) = &mut request.result else {
        return;
    };
    let Some(reviewer) = run.reviewer.as_mut().filter(|r| !r.findings.is_empty()) else {
        return;
    };
    // Minor comments are excluded from the feedback signature. They must
    // never cause an otherwise identical blocker or major finding to change.
    let (mut kept, optional): (Vec<_>, Vec<_>) = std::mem::take(&mut reviewer.findings)
        .into_iter()
        .enumerate()
        .partition(|(_, item)| significant(item));
    let budget = RESULT_ENVELOPE_TARGET_BYTES.saturating_sub(result_envelope_size(request));
    let left = kept
        .iter()
        .fold(budget, |left, (_, item)| left.saturating_sub(bytes(item)));
    if left > 0 {
        let (comments, _) = fit_group(optional, left);
        let mut available = left;
        for comment in comments {
            let size = bytes(&comment.1);
            if size <= available {
                kept.push(comment);
                available -= size;
            }
        }
    }
    kept.sort_unstable_by_key(|(index, _)| *index);
    if let Some(CommandResultPayload::RunTask(run)) = &mut request.result
        && let Some(reviewer) = &mut run.reviewer
    {
        reviewer.findings = kept.into_iter().map(|(_, item)| item).collect();
    }
}

fn bytes(item: &ReviewFinding) -> usize {
    // Reserve the comma and space even for the first item. The final envelope
    // check still accounts for redaction and the outer HTTP request.
    JsonSize::measure(&serde_json::json!(item))
        .map_or(usize::MAX, |size| size.required().saturating_add(2))
}

fn fit_group(originals: Vec<Indexed>, budget: usize) -> (Vec<Indexed>, usize) {
    let remaining = |items: &[Indexed]| {
        items
            .iter()
            .try_fold(budget, |left, (_, item)| left.checked_sub(bytes(item)))
    };
    if let Some(left) = remaining(&originals) {
        return (originals, left);
    }
    let mut candidates = Vec::with_capacity(originals.len());
    for limit in [2048, 1024, 512, 256, 128, 64] {
        let path_limit = if limit <= 256 { limit } else { 1024 };
        candidates.clear();
        candidates.extend(
            originals
                .iter()
                .map(|(i, item)| (*i, item.bounded(path_limit, limit))),
        );
        if let Some(left) = remaining(&candidates) {
            return (candidates, left);
        }
    }
    // All significant findings remain mandatory even when this requires
    // shortening verify output or reporting an infrastructure output limit.
    (candidates, 0)
}

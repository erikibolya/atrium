//! The decision is a display copy of the reviewer evidence. The policy and
//! signature have already used the full findings, retained in the receipt.

use atrium_contracts::domain::ReviewFinding;
use atrium_contracts::validation::JsonSize;
use atrium_core::ReviewFindingSeverity;
use atrium_core::redaction::RedactionConfig;
use serde_json::{Value, json};

use crate::queue::QueueError;
use crate::queue::model::{
    InsertReviewDecisionInput, MAX_PAYLOAD_BYTES, ReviewDecisionSource, normalize_json_value,
    normalize_object_payload,
};

const FINDINGS_BYTES: usize = 131_072;

pub(super) fn evidence(input: &InsertReviewDecisionInput) -> Result<(Value, Value), QueueError> {
    let mut policy = input.policy_snapshot.clone();
    let findings = match normalize_json_value(&input.findings, FINDINGS_BYTES) {
        Err(QueueError::PayloadTooLarge { .. })
            if input.source == ReviewDecisionSource::ReviewerAgent =>
        {
            let redacted = RedactionConfig::default().redact_json_value(&input.findings);
            let items: Vec<ReviewFinding> = serde_json::from_value(redacted)
                .map_err(|_| QueueError::Validation("Invalid reviewer findings."))?;
            policy["findings_count"] = json!(items.len());
            policy["findings_truncated"] = json!(true);
            compact(items)?
        }
        other => other?,
    };
    Ok((
        findings,
        normalize_object_payload(&policy, MAX_PAYLOAD_BYTES)?,
    ))
}

fn bytes(value: &Value) -> Result<usize, QueueError> {
    JsonSize::measure(value)
        .map(JsonSize::required)
        .map_err(|_| QueueError::Internal("review findings encoding"))
}

fn compact(items: Vec<ReviewFinding>) -> Result<Value, QueueError> {
    // Shorten comments first, retaining the original order. Always derive an
    // excerpt from the receipt, never from an already clipped display string.
    let significant =
        |item: &ReviewFinding| ReviewFindingSeverity::from(item.severity).is_significant();
    let mut candidates = Vec::with_capacity(items.len());
    for include_significant in [false, true] {
        if !items
            .iter()
            .any(|item| significant(item) == include_significant)
        {
            continue;
        }
        for limit in [2048, 1024, 512, 256, 128, 64, 32] {
            let path_limit = if limit <= 128 { limit } else { 1024 };
            candidates.clear();
            candidates.extend(items.iter().map(|item| {
                if include_significant || !significant(item) {
                    item.bounded(path_limit, limit)
                } else {
                    item.clone()
                }
            }));
            let value = json!(candidates);
            if bytes(&value)? <= FINDINGS_BYTES {
                return Ok(value);
            }
        }
    }

    // A legacy client can exceed the current worker's 200-finding limit with
    // thousands of tiny findings. If even the keys don't fit, prefer blockers.
    candidates.sort_by_key(|item| ReviewFindingSeverity::from(item.severity));
    let mut remaining = FINDINGS_BYTES - 2; // brackets
    let mut kept = Vec::new();
    for item in candidates {
        let value = json!(item);
        let needed = bytes(&value)? + if kept.is_empty() { 0 } else { 2 }; // ", "
        if needed > remaining {
            break;
        }
        kept.push(value);
        remaining -= needed;
    }
    Ok(Value::Array(kept))
}

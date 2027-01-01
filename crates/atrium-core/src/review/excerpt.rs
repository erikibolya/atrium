//! Keep the identity and the actionable part of a redacted review when
//! shortening the worker receipt or the separate decision display copy.

use super::{ReviewFeedbackPolicy, normalize};
use crate::redaction::{TRUNCATION_SUFFIX, bound_text};
use sha2::{Digest, Sha256};

const OWNER: &str = "[requires_human_evidence] ";

impl ReviewFeedbackPolicy {
    /// Bound an already redacted finding message, summary or feedback.
    /// Preserve the owner's request even when it follows the character limit.
    #[must_use]
    pub fn bounded_evidence(value: &str, limit: usize) -> String {
        excerpt(value, limit, true)
    }

    /// Bound a redacted location without interpreting a path as a request.
    #[must_use]
    pub fn bounded_location(value: &str, limit: usize) -> String {
        excerpt(value, limit, false)
    }
}

fn excerpt(value: &str, limit: usize, evidence: bool) -> String {
    if value.chars().nth(limit).is_none() {
        return value.to_owned();
    }
    // Whitespace alone must not create another automatic retry. Hash the
    // entire normalized field before clipping so distinct tails stay distinct.
    let normalized = normalize(Some(value));
    let request = evidence
        .then(|| ReviewFeedbackPolicy::human_evidence_request(value))
        .flatten();
    if normalized.chars().nth(limit).is_none()
        && (request.is_none() || ReviewFeedbackPolicy::requires_human_evidence(&normalized))
    {
        return normalized;
    }
    let digest = format!("{:x}", Sha256::digest(normalized.as_bytes()));
    let suffix = format!(" {}{TRUNCATION_SUFFIX}", &digest[..16]);
    let keep = limit.saturating_sub(suffix.chars().count());
    let mut body = normalized;
    if let Some(request) = request {
        let action = normalize(Some(request));
        if !body.starts_with(&action) && !body.starts_with(&format!("{OWNER}{action}")) {
            body = format!("{action} {}", body.strip_prefix(OWNER).unwrap_or(&body));
        }
        if !body.starts_with(OWNER) {
            body.insert_str(0, OWNER);
        }
        if keep < OWNER.len() {
            return bound_text(&body, limit);
        }
    }
    if keep == 0 {
        return bound_text(&body, limit);
    }
    body.truncate(body.char_indices().nth(keep).map_or(body.len(), |(i, _)| i));
    body.push_str(&suffix);
    body
}

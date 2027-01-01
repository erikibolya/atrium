//! Allocate the retry handoff after diagnosis and explicit owner requests.

use std::collections::BTreeSet;

use atrium_contracts::domain::ReviewFinding;
use atrium_core::redaction::TRUNCATION_SUFFIX;
use atrium_core::{ReviewFeedbackPolicy, ReviewFindingSeverity};

use super::{HANDOFF_CHARS, redact_bounded};
use crate::review::gate::finding_identity;

// Include the newline before each additional part.
pub(super) fn remaining(parts: &[String]) -> usize {
    let used: usize = parts.iter().map(|part| part.chars().count() + 1).sum();
    HANDOFF_CHARS.saturating_sub(used)
}

struct Entry<'a> {
    severity: ReviewFindingSeverity,
    owner: Option<&'a str>,
    prefix: String,
    message: &'a str,
    length: usize,
    limit: usize,
}

impl<'a> Entry<'a> {
    fn new(finding: &'a ReviewFinding) -> Self {
        let severity = ReviewFindingSeverity::from(finding.severity);
        let file = finding.file.trim();
        let location = match (file.is_empty(), finding.line) {
            (false, Some(line)) => format!("{file}:{line}"),
            (false, None) => file.to_owned(),
            (true, Some(line)) => format!("line {line}"),
            (true, None) => "general".to_owned(),
        };
        let prefix = format!("- [{}] {location}: ", finding.severity.as_str());
        let message = finding.message.trim();
        Self {
            severity,
            owner: ReviewFeedbackPolicy::human_evidence_request(message),
            length: prefix.chars().count() + message.chars().count(),
            prefix,
            message,
            limit: 0,
        }
    }

    fn priority(&self) -> (bool, ReviewFindingSeverity) {
        (
            self.owner.is_none() || !self.severity.is_significant(),
            self.severity,
        )
    }

    fn render(&self) -> String {
        if self.length <= self.limit {
            return format!("{}{}", self.prefix, self.message);
        }
        let prefix_space = (self.limit / 3)
            .max(32)
            .max(self.limit.saturating_sub(self.message.chars().count()))
            .min(self.limit);
        let prefix = middle_clip(&self.prefix, prefix_space);
        let space = self.limit - prefix.chars().count();
        let mut message = middle_clip(self.message, space);
        if let Some(request) = self.owner
            && !message.contains(request)
        {
            // A request in the omitted middle takes precedence over context.
            let request_len = request.chars().count();
            if request_len + TRUNCATION_SUFFIX.chars().count() + 1 < space {
                let context = middle_clip(self.message, space - request_len - 1);
                message = format!("{request} {context}");
            } else {
                message = middle_clip(request, space);
            }
        }
        format!("{prefix}{message}")
    }
}

fn middle_clip(text: &str, limit: usize) -> String {
    let length = text.chars().count();
    if length <= limit {
        return text.to_owned();
    }
    let marker = TRUNCATION_SUFFIX.chars().count();
    if limit <= marker {
        return text.chars().take(limit).collect();
    }
    let keep = limit - marker;
    let mut result: String = text.chars().take(keep.div_ceil(2)).collect();
    result.push_str(TRUNCATION_SUFFIX);
    result.extend(text.chars().skip(length - keep / 2));
    result
}

fn allocate(entries: &mut [Entry<'_>], budget: usize) {
    if entries.is_empty() {
        return;
    }
    // Reserve a short excerpt for every significant finding before expanding
    // owner requests, blockers and majors in that order. Within a priority,
    // satisfy short entries first and share the remainder among long ones.
    let mut left = budget.saturating_sub(entries.len() - 1);
    // Leave room for concrete requests even when hundreds of majors compete
    // for the handoff. Unused space flows back to the remaining entries.
    let reserve = (left / entries.len() * 3 / 4).min(128);
    for entry in &mut *entries {
        entry.limit = entry.length.min(reserve);
        left -= entry.limit;
    }
    for group in entries.chunk_by_mut(|a, b| a.priority() == b.priority()) {
        let mut order: Vec<_> = group.iter_mut().collect();
        order.sort_unstable_by_key(|entry| entry.length);
        let count = order.len();
        for (index, entry) in order.into_iter().enumerate() {
            let extra = (entry.length - entry.limit).min(left / (count - index));
            entry.limit += extra;
            left -= extra;
        }
    }
}

pub(super) fn append(parts: &mut Vec<String>, findings: &[ReviewFinding]) {
    let mut ordered: Vec<_> = findings
        .iter()
        .map(|item| (item, Entry::new(item)))
        .collect();
    // A newline can start an owner request even if a duplicate with spaces
    // does not. Select the owner-bearing copy before deduplication.
    ordered.sort_by_key(|(_, entry)| entry.priority());
    let mut seen = BTreeSet::new();
    let mut entries: Vec<_> = ordered
        .into_iter()
        .filter(|(finding, entry)| {
            seen.insert((
                entry.severity,
                finding_identity(&finding.file, finding.line, &finding.message),
            ))
        })
        .map(|(_, entry)| entry)
        .collect();
    let count = entries.partition_point(|entry| entry.severity.is_significant());
    let (required, comments) = entries.split_at_mut(count);
    allocate(required, remaining(parts));
    parts.extend(
        required
            .iter()
            .filter(|entry| entry.limit > 0)
            .map(Entry::render),
    );
    let mut left = remaining(parts);
    for entry in comments {
        if left == 0 {
            break;
        }
        parts.push(redact_bounded(
            &format!("{}{}", entry.prefix, entry.message),
            left,
        ));
        left = left.saturating_sub(entry.length + 1);
    }
}

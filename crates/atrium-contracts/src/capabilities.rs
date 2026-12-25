//! Worker capability tag matching shared by server, worker and wire validation.
//!
//! Tags are short lowercase tokens such as `playwright`, `cybersec`, `os:linux`,
//! `toolchain:dotnet` or `renderer:playwright`. Tasks and roles declare requirement tags; a worker
//! is eligible for a task only when every effective requirement tag is present in the worker's
//! advertised effective tag set.

use std::collections::BTreeSet;

use crate::validation::ValidationIssue;

/// Maximum requirement/capability tags accepted on a task, role or worker.
pub const MAX_CAPABILITY_TAGS: usize = 16;
/// Maximum worker effective tags (explicit labels + derived toolchain/renderer/OS tags).
pub const MAX_WORKER_CAPABILITY_TAGS: usize = 64;
/// Maximum length of one capability tag in ASCII bytes.
pub const MAX_CAPABILITY_TAG_CHARS: usize = 64;

/// Normalizes one capability tag to trimmed lowercase.
///
/// Returns `None` when the tag is empty, too long or contains characters outside
/// `[a-z0-9._:-]` or does not start with an ASCII letter/digit.
#[must_use]
pub fn normalize_capability_tag(raw: &str) -> Option<String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() || trimmed.len() > MAX_CAPABILITY_TAG_CHARS {
        return None;
    }
    let mut chars = trimmed.chars();
    let first = chars.next()?;
    if !first.is_ascii_lowercase() && !first.is_ascii_digit() {
        return None;
    }
    if !trimmed.chars().all(|ch| {
        ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '.' | '_' | ':' | '-')
    }) {
        return None;
    }
    Some(trimmed)
}

/// Validates and normalizes a requirement tag list into a deterministic deduplicated order.
///
/// When invalid tags or too many tags are present, validation issues are pushed and the original
/// tags are returned so callers can surface structured errors.
#[must_use]
pub fn normalize_requirement_tags(
    mut issues: Vec<ValidationIssue>,
    path: &str,
    tags: &[String],
) -> (Vec<ValidationIssue>, Vec<String>) {
    let mut normalized = Vec::new();
    let mut seen = BTreeSet::new();
    for (index, raw) in tags.iter().enumerate() {
        let Some(tag) = normalize_capability_tag(raw) else {
            issues.push(ValidationIssue::body(
                format!("{path}/{index}"),
                "invalid_format",
                "Capability tags must be 1-64 lowercase letters, digits or . _ : -.",
            ));
            continue;
        };
        if !seen.insert(tag.clone()) {
            issues.push(ValidationIssue::body(
                format!("{path}/{index}"),
                "duplicate",
                "Capability tags must be unique.",
            ));
            continue;
        }
        normalized.push(tag);
    }
    if normalized.len() > MAX_CAPABILITY_TAGS {
        issues.push(ValidationIssue::body(
            path,
            "too_long",
            format!("At most {MAX_CAPABILITY_TAGS} capability tags are allowed."),
        ));
    }
    (issues, normalized)
}

/// Returns true when every required tag is present in the worker tag set.
#[must_use]
pub fn worker_satisfies(worker_tags: &[String], required: &[String]) -> bool {
    let advertised: BTreeSet<&str> = worker_tags.iter().map(String::as_str).collect();
    required.iter().all(|tag| advertised.contains(tag.as_str()))
}

/// Builds the deterministic effective capability set advertised by a worker.
///
/// Explicit labels are normalized; toolchains contribute `toolchain:<name>`, renderer adapters
/// contribute `renderer:<kind>` (or adapter id when no kind is available), and OS/arch contribute
/// `os:<os>` / `arch:<arch>`. Invalid or duplicate tags are skipped and the result is capped at
/// [`MAX_WORKER_CAPABILITY_TAGS`].
#[must_use]
pub fn derive_worker_capability_tags(
    explicit_labels: &[String],
    toolchains: &[String],
    renderers: &[String],
    os: Option<&str>,
    arch: Option<&str>,
) -> Vec<String> {
    let mut tags = BTreeSet::new();
    let mut push = |raw: &str| {
        if let Some(tag) = normalize_capability_tag(raw)
            && tags.len() < MAX_WORKER_CAPABILITY_TAGS
        {
            tags.insert(tag);
        }
    };
    for label in explicit_labels {
        push(label);
    }
    for toolchain in toolchains {
        if let Some(tag) = normalize_capability_tag(toolchain) {
            push(&format!("toolchain:{tag}"));
        }
    }
    for renderer in renderers {
        if let Some(tag) = normalize_capability_tag(renderer) {
            push(&format!("renderer:{tag}"));
        }
    }
    if let Some(os) = os {
        push(&format!("os:{}", os.trim().to_ascii_lowercase()));
    }
    if let Some(arch) = arch {
        push(&format!("arch:{}", arch.trim().to_ascii_lowercase()));
    }
    tags.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_and_matches_tags() {
        assert_eq!(
            normalize_capability_tag(" Playwright "),
            Some("playwright".to_owned())
        );
        assert_eq!(
            normalize_capability_tag("os:linux"),
            Some("os:linux".to_owned())
        );
        assert_eq!(normalize_capability_tag(""), None);
        assert_eq!(normalize_capability_tag("bad tag"), None);
        assert_eq!(normalize_capability_tag("_bad"), None);
        assert!(worker_satisfies(
            &["playwright".to_owned(), "os:linux".to_owned()],
            &["playwright".to_owned()]
        ));
        assert!(!worker_satisfies(
            &["playwright".to_owned()],
            &["cybersec".to_owned()]
        ));
    }

    #[test]
    fn derives_effective_tags_deterministically() {
        let tags = derive_worker_capability_tags(
            &["Playwright".to_owned(), "team:e2e".to_owned()],
            &["dotnet".to_owned()],
            &["chromium".to_owned()],
            Some("Linux"),
            Some("x86_64"),
        );
        assert_eq!(
            tags,
            vec![
                "arch:x86_64",
                "os:linux",
                "playwright",
                "renderer:chromium",
                "team:e2e",
                "toolchain:dotnet",
            ]
        );
    }
}

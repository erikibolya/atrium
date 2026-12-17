//! Deterministic autonomy proposal-pass validation and read-only output parsing.
//!
//! The server has no in-process model client, so the session finalization path generates
//! deterministic follow-up candidates from persisted tasks and runs. This module is the single
//! validation gate shared by that pass (and a future/read-only Orchestrator proposal pass):
//! titles/descriptions/acceptance/rationale are bounded, priority is 1..=5, the suggested role
//! must be an active, assignable, non-reviewer project role, duplicate titles are dropped, and
//! the per-session and project-wide open-proposal caps are enforced before any row is inserted.

use atrium_contracts::validation::ValidationIssue;

/// Minimum remaining session budget required before a proposal pass may run (0.50 USD).
pub const MIN_PROPOSAL_PASS_BUDGET_MICROS: u64 = 500_000;
/// Project-wide cap on open (`proposed`) proposals.
pub const MAX_OPEN_PROPOSALS_PER_PROJECT: u32 = 20;
/// Maximum proposal title length (same as the autonomy proposal contract).
pub const MAX_PROPOSAL_TITLE_CHARS: usize = 160;
/// Maximum proposal description length.
pub const MAX_PROPOSAL_DESCRIPTION_CHARS: usize = 8000;
/// Maximum proposal acceptance-criteria length.
pub const MAX_PROPOSAL_ACCEPTANCE_CHARS: usize = 4000;
/// Maximum proposal rationale length.
pub const MAX_PROPOSAL_RATIONALE_CHARS: usize = 2000;
const REVIEWER_ROLE_KEY: &str = "reviewer";

/// One candidate proposal produced by the deterministic or read-only proposal pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposalDraft {
    /// Short title.
    pub title: String,
    /// Bounded description.
    pub description: String,
    /// Required acceptance criteria.
    pub acceptance_criteria: String,
    /// Why the session proposes this work.
    pub rationale: String,
    /// Assignable project role key; `reviewer` is never accepted.
    pub role_key: Option<String>,
    /// Priority 1..=5 (higher is more urgent).
    pub priority: u32,
    /// Informational budget estimate in micro-units.
    pub estimated_budget_micros: u64,
}

/// Validation failure for one proposal draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposalValidationError {
    /// JSON-pointer-like field path.
    pub path: &'static str,
    /// Stable validation code.
    pub code: &'static str,
    /// Human-readable message.
    pub message: &'static str,
}

impl ProposalValidationError {
    fn new(path: &'static str, code: &'static str, message: &'static str) -> Self {
        Self {
            path,
            code,
            message,
        }
    }

    /// Converts the failure into a shared contract validation issue for HTTP responses.
    #[must_use]
    pub fn to_validation_issue(&self) -> ValidationIssue {
        ValidationIssue::body(self.path, self.code, self.message)
    }
}

/// Result of applying the deterministic selection/validation pass.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProposalSelection {
    /// Validated drafts that may be inserted, in ordinal order.
    pub drafts: Vec<ProposalDraft>,
    /// Invalid drafts dropped by validation.
    pub dropped_invalid: u32,
    /// Duplicate-title drafts dropped.
    pub dropped_duplicates: u32,
    /// Valid drafts dropped because the session/open-proposal cap was reached.
    pub dropped_over_cap: u32,
}

/// Parses and validates a read-only proposal-pass JSON array.
///
/// The input is one JSON array of objects (optionally wrapped in a single fenced code block).
/// Field names accept both `snake_case` and `camelCase`; capped/unescaped text is preserved as
/// plain data and never trusted as HTML or SQL.
///
/// # Errors
///
/// Returns [`ProposalValidationError`] when the payload is not a JSON array or an item is not an
/// object or lacks a title.
pub fn parse_proposal_pass_output(
    raw: &str,
) -> Result<Vec<ProposalDraft>, ProposalValidationError> {
    let trimmed = raw.trim();
    let unfenced = if let Some(rest) = trimmed.strip_prefix("```") {
        let body = rest.split_once('\n').map_or("", |(_, body)| body);
        body.trim()
            .strip_suffix("```")
            .map_or(body.trim(), str::trim)
    } else {
        trimmed
    };
    let value: serde_json::Value = serde_json::from_str(unfenced).map_err(|_| {
        ProposalValidationError::new(
            "",
            "invalid_json",
            "Proposal pass output must be a JSON array of proposal objects.",
        )
    })?;
    let Some(items) = value.as_array() else {
        return Err(ProposalValidationError::new(
            "",
            "invalid_type",
            "Proposal pass output must be a JSON array of proposal objects.",
        ));
    };
    let mut drafts = Vec::with_capacity(items.len());
    for item in items {
        let Some(object) = item.as_object() else {
            return Err(ProposalValidationError::new(
                "/proposals",
                "invalid_type",
                "Every proposal pass item must be a JSON object.",
            ));
        };
        let string_field = |snake: &str, camel: &str| -> String {
            object
                .get(snake)
                .or_else(|| object.get(camel))
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .unwrap_or("")
                .to_owned()
        };
        let title = string_field("title", "title");
        if title.is_empty() {
            return Err(ProposalValidationError::new(
                "/title",
                "required",
                "Proposal title is required.",
            ));
        }
        let priority = object
            .get("priority")
            .and_then(serde_json::Value::as_u64)
            .and_then(|value| u32::try_from(value).ok())
            .unwrap_or(3);
        let estimated_budget_micros = object
            .get("estimated_budget_micros")
            .or_else(|| object.get("estimatedBudgetMicros"))
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        let role_key = object
            .get("role_key")
            .or_else(|| object.get("roleKey"))
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        drafts.push(ProposalDraft {
            title,
            description: string_field("description", "description"),
            acceptance_criteria: string_field("acceptance_criteria", "acceptanceCriteria"),
            rationale: string_field("rationale", "rationale"),
            role_key,
            priority,
            estimated_budget_micros,
        });
    }
    Ok(drafts)
}

/// Validates one proposal draft against the bounded contract.
///
/// # Errors
///
/// Returns the first [`ProposalValidationError`] found for the draft.
pub fn validate_proposal_draft(
    draft: &ProposalDraft,
    allowed_roles: &[String],
) -> Result<ProposalDraft, ProposalValidationError> {
    let title = draft.title.trim();
    if title.is_empty() {
        return Err(ProposalValidationError::new(
            "/title",
            "required",
            "Proposal title is required.",
        ));
    }
    if title.chars().count() > MAX_PROPOSAL_TITLE_CHARS {
        return Err(ProposalValidationError::new(
            "/title",
            "too_long",
            "Proposal title must be at most 160 characters.",
        ));
    }
    let description = draft.description.trim();
    if description.chars().count() > MAX_PROPOSAL_DESCRIPTION_CHARS {
        return Err(ProposalValidationError::new(
            "/description",
            "too_long",
            "Proposal description must be at most 8000 characters.",
        ));
    }
    let acceptance = draft.acceptance_criteria.trim();
    if acceptance.is_empty() {
        return Err(ProposalValidationError::new(
            "/acceptance_criteria",
            "required",
            "Proposal acceptance criteria are required.",
        ));
    }
    if acceptance.chars().count() > MAX_PROPOSAL_ACCEPTANCE_CHARS {
        return Err(ProposalValidationError::new(
            "/acceptance_criteria",
            "too_long",
            "Proposal acceptance criteria must be at most 4000 characters.",
        ));
    }
    let rationale = draft.rationale.trim();
    if rationale.is_empty() {
        return Err(ProposalValidationError::new(
            "/rationale",
            "required",
            "Proposal rationale is required.",
        ));
    }
    if rationale.chars().count() > MAX_PROPOSAL_RATIONALE_CHARS {
        return Err(ProposalValidationError::new(
            "/rationale",
            "too_long",
            "Proposal rationale must be at most 2000 characters.",
        ));
    }
    if !(1..=5).contains(&draft.priority) {
        return Err(ProposalValidationError::new(
            "/priority",
            "out_of_range",
            "Proposal priority must be between 1 and 5.",
        ));
    }
    let role_key = match draft.role_key.as_deref().map(str::trim) {
        Some(role) if !role.is_empty() => {
            if role.eq_ignore_ascii_case(REVIEWER_ROLE_KEY) {
                return Err(ProposalValidationError::new(
                    "/role_key",
                    "invalid_role",
                    "A proposal cannot be assigned to the reviewer role.",
                ));
            }
            if !allowed_roles.iter().any(|allowed| allowed == role) {
                return Err(ProposalValidationError::new(
                    "/role_key",
                    "invalid_role",
                    "Proposal role must be an active role in the project.",
                ));
            }
            Some(role.to_owned())
        }
        _ => None,
    };
    if role_key.is_none() {
        return Err(ProposalValidationError::new(
            "/role_key",
            "required",
            "Proposal role is required.",
        ));
    }
    Ok(ProposalDraft {
        title: title.to_owned(),
        description: description.to_owned(),
        acceptance_criteria: acceptance.to_owned(),
        rationale: rationale.to_owned(),
        role_key,
        priority: draft.priority,
        estimated_budget_micros: draft.estimated_budget_micros,
    })
}

/// Validates, de-duplicates and caps proposal drafts before insertion.
#[must_use]
pub fn select_proposal_drafts(
    drafts: Vec<ProposalDraft>,
    allowed_roles: &[String],
    max_proposals: u32,
    open_slots: u32,
) -> ProposalSelection {
    let cap = usize::try_from(max_proposals.min(open_slots)).unwrap_or(usize::MAX);
    let mut selection = ProposalSelection::default();
    let mut seen_titles = std::collections::BTreeSet::new();
    for draft in drafts {
        if selection.drafts.len() >= cap {
            selection.dropped_over_cap = selection.dropped_over_cap.saturating_add(1);
            continue;
        }
        let Ok(validated) = validate_proposal_draft(&draft, allowed_roles) else {
            selection.dropped_invalid = selection.dropped_invalid.saturating_add(1);
            continue;
        };
        let normalized_title = validated.title.to_lowercase();
        if !seen_titles.insert(normalized_title) {
            selection.dropped_duplicates = selection.dropped_duplicates.saturating_add(1);
            continue;
        }
        selection.drafts.push(validated);
    }
    selection
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roles() -> Vec<String> {
        vec![
            "programmer".to_owned(),
            "qa".to_owned(),
            "reviewer".to_owned(),
        ]
    }

    fn draft(title: &str, role: &str) -> ProposalDraft {
        ProposalDraft {
            title: title.to_owned(),
            description: "description".to_owned(),
            acceptance_criteria: "acceptance".to_owned(),
            rationale: "rationale".to_owned(),
            role_key: Some(role.to_owned()),
            priority: 3,
            estimated_budget_micros: 0,
        }
    }

    #[test]
    fn parser_accepts_fenced_array_and_normalizes_camel_case_fields() {
        let raw = r#"```json
        [{"title":"Add metrics","description":"d","acceptanceCriteria":"a","rationale":"r","roleKey":"programmer","priority":2}]
        ```"#;
        let drafts = parse_proposal_pass_output(raw).expect("parse");
        assert_eq!(drafts.len(), 1);
        assert_eq!(drafts[0].title, "Add metrics");
        assert_eq!(drafts[0].acceptance_criteria, "a");
        assert_eq!(drafts[0].role_key.as_deref(), Some("programmer"));
        assert_eq!(drafts[0].priority, 2);
    }

    #[test]
    fn selection_drops_invalid_reviewer_duplicate_and_over_cap_drafts() {
        let drafts = vec![
            draft("Add metrics", "programmer"),
            draft("add METRICS", "qa"),
            draft("Reviewer proposal", "reviewer"),
            draft("Unknown role", "ghost"),
            draft("Second feature", "qa"),
            draft("Third feature", "programmer"),
        ];
        let selection = select_proposal_drafts(drafts, &roles(), 2, 10);
        assert_eq!(selection.drafts.len(), 2);
        assert_eq!(selection.drafts[0].title, "Add metrics");
        assert_eq!(selection.drafts[1].title, "Second feature");
        assert_eq!(selection.dropped_duplicates, 1);
        assert_eq!(selection.dropped_invalid, 2);
        assert_eq!(selection.dropped_over_cap, 1);
    }

    #[test]
    fn open_slot_cap_limits_selection() {
        let drafts = vec![draft("One", "programmer"), draft("Two", "qa")];
        let selection = select_proposal_drafts(drafts, &roles(), 5, 1);
        assert_eq!(selection.drafts.len(), 1);
        assert_eq!(selection.dropped_over_cap, 1);
    }

    #[test]
    fn validation_rejects_overlong_title_and_blank_acceptance() {
        let mut long = draft("x", "programmer");
        long.title = "x".repeat(MAX_PROPOSAL_TITLE_CHARS + 1);
        assert_eq!(
            validate_proposal_draft(&long, &roles()).unwrap_err().code,
            "too_long"
        );
        let mut blank = draft("Title", "programmer");
        blank.acceptance_criteria = "   ".to_owned();
        assert_eq!(
            validate_proposal_draft(&blank, &roles()).unwrap_err().code,
            "required"
        );
    }
}

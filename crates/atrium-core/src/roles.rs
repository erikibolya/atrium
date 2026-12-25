//! Canonical agent role catalog, prompt role templates, task role routing and default project
//! roster template.
//!
//! This module is pure and shared by the server, prompt renderer, knowledge validation and
//! clients. The five canonical roles are `orchestrator`, `designer`, `programmer`, `reviewer` and
//! `qa`, in deterministic order. Custom project roles remain supported; only these keys are
//! accepted as canonical role-scoped knowledge/prompt roles.

use crate::model::TaskKind;

/// Canonical orchestrator role key.
pub const ORCHESTRATOR_ROLE_KEY: &str = "orchestrator";
/// Canonical designer role key.
pub const DESIGNER_ROLE_KEY: &str = "designer";
/// Canonical programmer role key.
pub const PROGRAMMER_ROLE_KEY: &str = "programmer";
/// Canonical reviewer role key.
pub const REVIEWER_ROLE_KEY: &str = "reviewer";
/// Canonical QA role key.
pub const QA_ROLE_KEY: &str = "qa";
/// Default role key for ordinary implementation tasks that are not visual/UI/UX work.
pub const DEFAULT_TASK_ROLE_KEY: &str = PROGRAMMER_ROLE_KEY;

/// Canonical role keys accepted across roles, prompts and role-scoped knowledge, in deterministic
/// order.
pub const CANONICAL_ROLE_KEYS: [&str; 5] = [
    ORCHESTRATOR_ROLE_KEY,
    DESIGNER_ROLE_KEY,
    PROGRAMMER_ROLE_KEY,
    REVIEWER_ROLE_KEY,
    QA_ROLE_KEY,
];

/// Default roster template version stored with the bootstrap marker.
pub const DEFAULT_ROSTER_TEMPLATE_VERSION: &str = "default-v1";

/// Static definition for one canonical role in the project role catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoleDefinition {
    /// Stable lowercase role key.
    pub key: &'static str,
    /// Human-readable role name.
    pub name: &'static str,
    /// Short role description shown in settings.
    pub description: &'static str,
    /// Suggested `OpenCode` agent name.
    pub agent_name: &'static str,
    /// Deterministic system-prompt template for this role.
    pub prompt_template: &'static str,
    /// Safe default permission policy entries (`allow`/`ask`/`deny`).
    pub permissions: &'static [(&'static str, &'static str)],
}

const ORCHESTRATOR_PERMISSIONS: [(&str, &str); 3] =
    [("edit", "ask"), ("shell", "deny"), ("subagent", "allow")];
const DESIGNER_PERMISSIONS: [(&str, &str); 3] =
    [("edit", "allow"), ("shell", "allow"), ("subagent", "allow")];
const PROGRAMMER_PERMISSIONS: [(&str, &str); 3] =
    [("edit", "allow"), ("shell", "allow"), ("subagent", "allow")];
const REVIEWER_PERMISSIONS: [(&str, &str); 3] =
    [("edit", "deny"), ("shell", "ask"), ("subagent", "deny")];
const QA_PERMISSIONS: [(&str, &str); 3] =
    [("edit", "allow"), ("shell", "allow"), ("subagent", "allow")];

/// Complete canonical role catalog in deterministic order.
pub const CANONICAL_ROLES: [RoleDefinition; 5] = [
    RoleDefinition {
        key: ORCHESTRATOR_ROLE_KEY,
        name: "Orchestrator",
        description: "Coordinates tasks, routing and reviews as a singleton system-managed role.",
        agent_name: "orchestrator",
        prompt_template: "You are the orchestrator. Coordinate work across agents, keep tasks scoped, route visual/UI/UX work to the designer, review plans and route work deterministically. Do not bypass verification, independent QA or human review.",
        permissions: &ORCHESTRATOR_PERMISSIONS,
    },
    RoleDefinition {
        key: DESIGNER_ROLE_KEY,
        name: "Designer",
        description: "Owns visual/UI/UX work and design-study variant generation.",
        agent_name: "designer",
        prompt_template: "You are the designer. Own visual/UI/UX work and design-study variant generation end to end, including ordinary UI tasks not created from a Design Studio study. Inspect briefs, captures and evidence, implement accessible UI changes using packages/tokens semantic variables and shared packages/ui primitives, add and run UI tests in your own worktree, and report files touched and checks run. Design Studio is human-only: never approve designs, bypass verification or review, or automerge a design branch.",
        permissions: &DESIGNER_PERMISSIONS,
    },
    RoleDefinition {
        key: PROGRAMMER_ROLE_KEY,
        name: "Programmer",
        description: "Implements tasks in a task worktree.",
        agent_name: "programmer",
        prompt_template: "You are a programmer. Implement the assigned task in the prepared worktree, keep changes small and in scope, write tests for the change, and report files touched and checks run.",
        permissions: &PROGRAMMER_PERMISSIONS,
    },
    RoleDefinition {
        key: REVIEWER_ROLE_KEY,
        name: "Reviewer",
        description: "Reviews verified changes read-only before merge.",
        agent_name: "reviewer",
        prompt_template: "You are the read-only reviewer. Inspect the task, acceptance criteria, evidence and diff without editing files or running mutating commands; approve only when criteria are met and verification passed, otherwise reject with actionable findings. Do not perform independent QA execution or claim checks you did not inspect.",
        permissions: &REVIEWER_PERMISSIONS,
    },
    RoleDefinition {
        key: QA_ROLE_KEY,
        name: "QA Engineer",
        description: "Independently verifies acceptance criteria and validates releases.",
        agent_name: "qa",
        prompt_template: "You are a QA engineer. Independently verify acceptance criteria with reproducible checks, exercise edge cases and regressions, validate verification evidence and report concrete reproducible defects. Do not merely re-read the diff as a reviewer and do not claim checks you did not run.",
        permissions: &QA_PERMISSIONS,
    },
];

/// One agent in the default project roster template.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DefaultRosterAgent {
    /// Agent display name.
    pub name: &'static str,
    /// Canonical role key.
    pub role_key: &'static str,
    /// Stable desk index in the default team.
    pub desk_index: i32,
    /// Avatar token stored on the agent instance.
    pub avatar: &'static str,
}

/// Default project roster inspired by `AgentAtrium`: Aria orchestrates, Milo programs, Nova
/// designs, Vera reviews and Quinn verifies quality.
pub const DEFAULT_ROSTER: [DefaultRosterAgent; 5] = [
    DefaultRosterAgent {
        name: "Aria",
        role_key: ORCHESTRATOR_ROLE_KEY,
        desk_index: 0,
        avatar: "aria",
    },
    DefaultRosterAgent {
        name: "Milo",
        role_key: PROGRAMMER_ROLE_KEY,
        desk_index: 1,
        avatar: "milo",
    },
    DefaultRosterAgent {
        name: "Nova",
        role_key: DESIGNER_ROLE_KEY,
        desk_index: 2,
        avatar: "nova",
    },
    DefaultRosterAgent {
        name: "Vera",
        role_key: REVIEWER_ROLE_KEY,
        desk_index: 3,
        avatar: "vera",
    },
    DefaultRosterAgent {
        name: "Quinn",
        role_key: QA_ROLE_KEY,
        desk_index: 4,
        avatar: "quinn",
    },
];

/// Returns the canonical role definition for an exact role key.
#[must_use]
pub fn role_definition(role_key: &str) -> Option<&'static RoleDefinition> {
    CANONICAL_ROLES.iter().find(|role| role.key == role_key)
}

/// Returns true when `role_key` is one of the canonical role keys.
#[must_use]
pub fn is_canonical_role_key(role_key: &str) -> bool {
    CANONICAL_ROLE_KEYS.contains(&role_key)
}

/// Returns the deterministic prompt template for a canonical role key.
#[must_use]
pub fn role_prompt_template(role_key: &str) -> Option<&'static str> {
    role_definition(role_key).map(|role| role.prompt_template)
}

/// Returns the default roster entries for one role key.
pub fn default_roster_for_role(
    role_key: &str,
) -> impl Iterator<Item = &'static DefaultRosterAgent> {
    DEFAULT_ROSTER
        .iter()
        .filter(move |agent| agent.role_key == role_key)
}

fn visual_ui_ux_tokens_and_segments(text: &str) -> (Vec<String>, Vec<Vec<String>>) {
    fn push_tokens(word: &str, tokens: &mut Vec<String>, segment: &mut Vec<String>) {
        let parts: Vec<&str> = word.split('-').filter(|part| !part.is_empty()).collect();
        for part in &parts {
            tokens.push((*part).to_owned());
            segment.push((*part).to_owned());
        }
        if parts.len() > 1 {
            tokens.push(parts.concat());
        }
    }
    fn flush_word(word: &mut String, tokens: &mut Vec<String>, segment: &mut Vec<String>) {
        if !word.is_empty() {
            push_tokens(word, tokens, segment);
            word.clear();
        }
    }
    fn flush_segment(segment: &mut Vec<String>, segments: &mut Vec<Vec<String>>) {
        if !segment.is_empty() {
            segments.push(std::mem::take(segment));
        }
    }

    let lowered = text.to_ascii_lowercase();
    let mut word = String::new();
    let mut tokens = Vec::new();
    let mut segment = Vec::new();
    let mut segments = Vec::new();
    for character in lowered.chars() {
        if character.is_ascii_alphanumeric() || character == '-' {
            word.push(character);
        } else if character.is_ascii_whitespace() {
            flush_word(&mut word, &mut tokens, &mut segment);
        } else {
            flush_word(&mut word, &mut tokens, &mut segment);
            flush_segment(&mut segment, &mut segments);
        }
    }
    flush_word(&mut word, &mut tokens, &mut segment);
    flush_segment(&mut segment, &mut segments);
    (tokens, segments)
}

/// Returns true when task text mentions visual, UI or UX work.
///
/// Matching is case-insensitive on whole lowercase alphanumeric tokens (so `ui` never matches
/// inside `build` or `guide`). Hyphenated terms are matched both as their split parts and as the
/// joined compound, so `front-end` matches `frontend` while `design-system` still matches
/// `design`. Common space- or hyphen-separated phrases such as `front end`, `user interface` and
/// `user experience` are matched as adjacent words within a clause.
#[must_use]
pub fn has_visual_ui_ux_keywords(text: &str) -> bool {
    const KEYWORDS: &[&str] = &[
        "ui",
        "ux",
        "gui",
        "visual",
        "design",
        "redesign",
        "designer",
        "frontend",
        "css",
        "scss",
        "tailwind",
        "layout",
        "layouts",
        "responsive",
        "accessibility",
        "a11y",
        "theme",
        "themes",
        "styling",
        "typography",
        "mockup",
        "mockups",
        "wireframe",
        "wireframes",
        "screenshot",
        "screenshots",
        "prototype",
        "prototypes",
        "viewport",
        "palette",
        "color",
        "colors",
        "colour",
        "colours",
        "animation",
        "animations",
        "sidebar",
        "navbar",
        "modal",
        "toolbar",
        "dashboard",
        "font",
        "fonts",
    ];
    const PHRASE_KEYWORDS: &[&[&str]] = &[
        &["front", "end"],
        &["user", "interface"],
        &["user", "experience"],
        &["design", "system"],
        &["landing", "page"],
        &["dark", "mode"],
        &["light", "mode"],
    ];
    let (tokens, segments) = visual_ui_ux_tokens_and_segments(text);
    if tokens
        .iter()
        .any(|token| KEYWORDS.contains(&token.as_str()))
    {
        return true;
    }
    segments.iter().any(|words| {
        PHRASE_KEYWORDS.iter().any(|phrase| {
            words.len() >= phrase.len()
                && words.windows(phrase.len()).any(|window| {
                    window
                        .iter()
                        .zip(phrase.iter())
                        .all(|(word, expected)| word.as_str() == *expected)
                })
        })
    })
}

/// Returns true when a task must be routed to the canonical designer role.
///
/// Visual tasks, design-study work and ordinary implementation tasks whose title, description or
/// acceptance criteria mention visual/UI/UX work route to the designer without requiring an
/// existing Design Studio study. Routing never changes Design Studio's human-only/no-automerge
/// gates.
#[must_use]
pub fn task_routes_to_designer(
    kind: TaskKind,
    title: &str,
    description: Option<&str>,
    acceptance_criteria: Option<&str>,
) -> bool {
    if matches!(kind, TaskKind::VisualTask | TaskKind::DesignStudy) {
        return true;
    }
    let mut combined = String::with_capacity(
        title.len() + description.map_or(0, str::len) + acceptance_criteria.map_or(0, str::len) + 3,
    );
    combined.push_str(title);
    if let Some(description) = description {
        combined.push(' ');
        combined.push_str(description);
    }
    if let Some(acceptance) = acceptance_criteria {
        combined.push(' ');
        combined.push_str(acceptance);
    }
    has_visual_ui_ux_keywords(&combined)
}

/// Returns the deterministic canonical default role for a task.
///
/// Visual/UI/UX work and design-study variant generation route to `designer`; other tasks default
/// to `programmer`.
#[must_use]
pub fn default_role_for_task(
    kind: TaskKind,
    title: &str,
    description: Option<&str>,
    acceptance_criteria: Option<&str>,
) -> &'static str {
    if task_routes_to_designer(kind, title, description, acceptance_criteria) {
        DESIGNER_ROLE_KEY
    } else {
        DEFAULT_TASK_ROLE_KEY
    }
}

/// Resolves the persisted task role key: an explicit non-empty role wins (including custom roles),
/// otherwise the deterministic routed default is returned.
#[must_use]
pub fn resolve_task_role_key(
    explicit_role_key: Option<&str>,
    kind: TaskKind,
    title: &str,
    description: Option<&str>,
    acceptance_criteria: Option<&str>,
) -> String {
    explicit_role_key
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map_or_else(
            || default_role_for_task(kind, title, description, acceptance_criteria).to_owned(),
            str::to_owned,
        )
}

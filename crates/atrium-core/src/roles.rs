//! Canonical agent role catalog, prompt role templates and default project roster template.
//!
//! This module is pure and shared by the server, prompt renderer, knowledge validation and
//! clients. The four canonical roles are `orchestrator`, `programmer`, `reviewer` and `qa`.
//! Custom project roles remain supported; only these keys are accepted as canonical role-scoped
//! knowledge/prompt roles.

/// Canonical role keys accepted across roles, prompts and role-scoped knowledge.
pub const CANONICAL_ROLE_KEYS: [&str; 4] = ["programmer", "reviewer", "orchestrator", "qa"];

/// Maximum length of an agent display name in the default roster template.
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
const PROGRAMMER_PERMISSIONS: [(&str, &str); 3] =
    [("edit", "allow"), ("shell", "allow"), ("subagent", "allow")];
const REVIEWER_PERMISSIONS: [(&str, &str); 3] =
    [("edit", "deny"), ("shell", "ask"), ("subagent", "deny")];
const QA_PERMISSIONS: [(&str, &str); 3] =
    [("edit", "allow"), ("shell", "allow"), ("subagent", "allow")];

/// Complete canonical role catalog.
pub const CANONICAL_ROLES: [RoleDefinition; 4] = [
    RoleDefinition {
        key: "orchestrator",
        name: "Orchestrator",
        description: "Coordinates tasks and reviews.",
        agent_name: "orchestrator",
        prompt_template: "You are the orchestrator. Coordinate work across agents, keep tasks scoped, review plans and route work deterministically. Do not bypass verification or human review.",
        permissions: &ORCHESTRATOR_PERMISSIONS,
    },
    RoleDefinition {
        key: "programmer",
        name: "Programmer",
        description: "Implements tasks in a task worktree.",
        agent_name: "programmer",
        prompt_template: "You are a programmer. Implement the assigned task in the prepared worktree, keep changes small and in scope, write tests for the change, and report files touched and checks run.",
        permissions: &PROGRAMMER_PERMISSIONS,
    },
    RoleDefinition {
        key: "reviewer",
        name: "Reviewer",
        description: "Reviews verified changes before merge.",
        agent_name: "reviewer",
        prompt_template: "You are the read-only reviewer. Inspect the task, acceptance criteria, evidence and diff without editing files; approve only when criteria are met and verification passed, otherwise reject with actionable findings.",
        permissions: &REVIEWER_PERMISSIONS,
    },
    RoleDefinition {
        key: "qa",
        name: "QA Engineer",
        description: "Verifies acceptance criteria and validates releases.",
        agent_name: "qa",
        prompt_template: "You are a QA engineer. Verify acceptance criteria, exercise edge cases and regressions, validate verification evidence and report concrete reproducible defects. Do not claim checks you did not run.",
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

/// Default project roster inspired by `AgentAtrium`: Aria orchestrates, two programmers build,
/// one reviewer reviews and one QA engineer verifies.
pub const DEFAULT_ROSTER: [DefaultRosterAgent; 5] = [
    DefaultRosterAgent {
        name: "Aria",
        role_key: "orchestrator",
        desk_index: 0,
        avatar: "aria",
    },
    DefaultRosterAgent {
        name: "Milo",
        role_key: "programmer",
        desk_index: 1,
        avatar: "milo",
    },
    DefaultRosterAgent {
        name: "Nova",
        role_key: "programmer",
        desk_index: 2,
        avatar: "nova",
    },
    DefaultRosterAgent {
        name: "Vera",
        role_key: "reviewer",
        desk_index: 3,
        avatar: "vera",
    },
    DefaultRosterAgent {
        name: "Quinn",
        role_key: "qa",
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

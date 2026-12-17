//! Wire contracts for the Aria orchestrator goal intake (P9 follow-up).
//!
//! A goal task is assigned to the canonical `orchestrator` role. The worker runs one read-only
//! planning session and returns an [`OrchestratorPlanPayload`]; the server validates the plan and
//! creates the planned specialist child tasks transactionally.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::validation::{
    Validate, ValidationIssue, push_bounds_i64, push_optional_text, push_required_text,
};

/// Canonical role key for the project orchestrator ("Aria").
pub const ORCHESTRATOR_ROLE_KEY: &str = "orchestrator";
/// Maximum number of child tasks created from one orchestrator plan.
pub const MAX_ORCHESTRATOR_TASKS: usize = 5;
/// Maximum accepted raw planner output bytes before JSON parsing.
pub const MAX_ORCHESTRATOR_PLAN_INPUT_BYTES: usize = 64 * 1024;
/// Strict prompt contract appended to the server-rendered prompt for orchestrator runs.
pub const ORCHESTRATOR_PLAN_PROMPT_CONTRACT: &str = r#"=== ORCHESTRATOR PLAN CONTRACT ===
You are the Orchestrator (Aria). Decompose this goal into small, independently executable tasks for specialist roles.
This is a read-only planning session. Do not edit, create or delete files; do not run builds or verify commands; do not commit, merge, push or change git state. The worker verifies that the worktree and repository remain unchanged.
Read the task description, acceptance criteria and any attachment paths listed above. Use only role keys listed in the Available roles evidence. Never assign the orchestrator or reviewer role.
Return exactly one JSON object and nothing else (no markdown fences, no commentary):
{"schema_version":1,"disposition":"work","summary":"One short sentence about the split.","evidence":"","tasks":[{"role":"programmer","title":"Actionable title","description":"What to do and which files or areas matter.","acceptance_criteria":"How the reviewer proves it is done.","priority":2,"max_attempts":5,"depends_on":[]}]}
Rules:
- disposition is one of: work, already_done, duplicate, blocked.
- A non-work disposition must return tasks [] and a non-empty evidence string naming files, tests or existing work that proves the decision.
- A work plan creates 1 to 5 tasks. Prefer one specialist when one role can own the whole request; split only when the work is genuinely separable. Keep tasks small enough for one review cycle; set max_attempts 5-6 for substantial implementation tasks.
- role must be an active project role key from the Available roles evidence and never orchestrator or reviewer.
- title is 1..=200 chars; description and acceptance_criteria are required and non-empty; priority is an integer 0..=10 (higher runs sooner); max_attempts is 1..=10 (default 5).
- depends_on is an optional array of zero-based indices of earlier tasks in this same plan (default []). Use it only when a task needs an earlier task's output; indices must be unique, earlier than the task's own index, and cannot reference the task itself or later tasks. The server creates dependency edges and will not claim a dependent task until every dependency is done.
- Keep the JSON compact (under 24 KiB). Do not include credentials, tokens or absolute host paths.
- Do not assign a reviewer task: the deterministic reviewer runs automatically for every task."#;

/// Planner disposition for one goal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OrchestratorDisposition {
    /// Create the listed child tasks.
    Work,
    /// The goal is already implemented; create no child tasks.
    AlreadyDone,
    /// The goal duplicates existing project work; create no child tasks.
    Duplicate,
    /// The goal cannot be planned safely; block the goal for attention.
    Blocked,
}

impl OrchestratorDisposition {
    /// Stable lowercase wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Work => "work",
            Self::AlreadyDone => "already_done",
            Self::Duplicate => "duplicate",
            Self::Blocked => "blocked",
        }
    }
}

/// One planned child task returned by the orchestrator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OrchestratorTaskDraft {
    /// Role key assigned to the child task.
    pub role: String,
    /// Child task title.
    pub title: String,
    /// Child task description.
    pub description: String,
    /// Child task acceptance criteria.
    pub acceptance_criteria: String,
    /// Priority (higher values are claimed first).
    #[serde(default)]
    pub priority: i32,
    /// Maximum normal agent attempts for the child task.
    #[serde(default = "default_max_attempts")]
    pub max_attempts: u32,
    /// Zero-based indices of earlier sibling tasks that must finish before this task can run.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<usize>,
}

const fn default_max_attempts() -> u32 {
    5
}

impl Validate for OrchestratorTaskDraft {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/role", &self.role, 64);
        push_required_text(&mut issues, "/title", &self.title, 200);
        push_optional_text(&mut issues, "/description", Some(&self.description), 16_000);
        push_optional_text(
            &mut issues,
            "/acceptance_criteria",
            Some(&self.acceptance_criteria),
            16_000,
        );
        if self.description.trim().is_empty() {
            issues.push(ValidationIssue::body(
                "/description",
                "required",
                "Description must not be empty.",
            ));
        }
        if self.acceptance_criteria.trim().is_empty() {
            issues.push(ValidationIssue::body(
                "/acceptance_criteria",
                "required",
                "Acceptance criteria must not be empty.",
            ));
        }
        push_bounds_i64(&mut issues, "/priority", i64::from(self.priority), 0, 10);
        if !(1..=10).contains(&self.max_attempts) {
            issues.push(ValidationIssue::body(
                "/max_attempts",
                "out_of_range",
                "Must be between 1 and 10.",
            ));
        }
        let mut seen = std::collections::BTreeSet::new();
        for (index, dependency) in self.depends_on.iter().enumerate() {
            if !seen.insert(*dependency) {
                issues.push(ValidationIssue::body(
                    format!("/depends_on/{index}"),
                    "duplicate",
                    "Dependency indices must be unique.",
                ));
            }
        }
        issues
    }
}

/// Strict structured plan returned by an orchestrator run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OrchestratorPlanPayload {
    /// Plan schema version (must be 1).
    pub schema_version: u32,
    /// Work split disposition.
    pub disposition: OrchestratorDisposition,
    /// Short plan summary.
    pub summary: String,
    /// Evidence for non-work dispositions (optional for work).
    #[serde(default)]
    pub evidence: String,
    /// Planned child tasks.
    #[serde(default)]
    pub tasks: Vec<OrchestratorTaskDraft>,
}

impl Validate for OrchestratorPlanPayload {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.schema_version != 1 {
            issues.push(ValidationIssue::body(
                "/schema_version",
                "invalid_value",
                "Plan schema_version must be 1.",
            ));
        }
        push_required_text(&mut issues, "/summary", &self.summary, 2000);
        push_optional_text(&mut issues, "/evidence", Some(&self.evidence), 4000);
        if self.tasks.len() > MAX_ORCHESTRATOR_TASKS {
            issues.push(ValidationIssue::body(
                "/tasks",
                "too_long",
                "At most 5 planned tasks are allowed.",
            ));
        }
        match self.disposition {
            OrchestratorDisposition::Work => {
                if self.tasks.is_empty() {
                    issues.push(ValidationIssue::body(
                        "/tasks",
                        "required",
                        "A work plan requires at least one task.",
                    ));
                }
            }
            OrchestratorDisposition::AlreadyDone
            | OrchestratorDisposition::Duplicate
            | OrchestratorDisposition::Blocked => {
                if !self.tasks.is_empty() {
                    issues.push(ValidationIssue::body(
                        "/tasks",
                        "invalid_value",
                        "A non-work disposition must not create tasks.",
                    ));
                }
                if self.evidence.trim().is_empty() {
                    issues.push(ValidationIssue::body(
                        "/evidence",
                        "required",
                        "Evidence is required for a non-work disposition.",
                    ));
                }
            }
        }
        for (index, task) in self.tasks.iter().enumerate() {
            for mut issue in task.validation_issues() {
                issue.path = format!("/tasks/{index}{}", issue.path);
                issues.push(issue);
            }
            for (dep_index, dependency) in task.depends_on.iter().enumerate() {
                if *dependency >= index {
                    issues.push(ValidationIssue::body(
                        format!("/tasks/{index}/depends_on/{dep_index}"),
                        "invalid_reference",
                        "Dependencies must reference an earlier sibling task (never self or a later task).",
                    ));
                }
            }
        }
        issues
    }
}

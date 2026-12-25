//! Pure split planning/validation, retry-guidance and unblock rules (P3-02).
//!
//! Everything in this module is deterministic and free of I/O, async runtimes, databases and web
//! frameworks. The server translates request DTOs into these plain inputs, persists the planned
//! children through the queue/task transaction helpers and records audit/event rows; the rules
//! here decide *what* is valid and what the resulting goal tree looks like.
//!
//! # Split planning
//!
//! A split takes one existing parent task plus a bounded list of child drafts (or structured
//! review findings converted into drafts) and produces validated children in deterministic order:
//!
//! - The parent kind/status must be eligible and the parent lineage must be acyclic, same-project
//!   and within the configured depth cap (`max_depth` edges below the root).
//! - Existing children plus new drafts must stay within `max_children`.
//! - Draft keys are normalized and stable; missing keys are derived from the normalized title.
//!   Output children are sorted by key, never by input order.
//! - Title/description/acceptance text is bounded and passed through [`crate::redaction`] before
//!   it is returned.
//! - Parent goal status fields are derived with [`ParentGoalStatusRule`].
//!
//! Findings converted with [`drafts_from_findings`] receive stable keys derived from their
//! normalized severity/file/line/message and are emitted in deterministic severity/file/line/
//! message order, so reordering a reviewer's findings does not change the planned children.
//!
//! # Retry guidance and unblock
//!
//! [`validate_retry_guidance`] trims, redacts and bounds free-form human retry guidance.
//! [`plan_unblock`] validates a human unblock request: only `Blocked -> Ready` is accepted via the
//! shared [`TaskStateMachine`], extra agent attempts are bounded and explicit (never fabricated),
//! and an exhausted attempt budget requires an explicit extra-attempt grant.

use std::collections::{BTreeMap, BTreeSet};

use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::attempts::{AttemptBudget, BlockReason};
use crate::goal::ParentGoalStatusRule;
use crate::ids::{ProjectId, TaskId};
use crate::model::{TaskKind, TaskStatus};
use crate::redaction::{RedactionConfig, bound_text};
use crate::review::ReviewFindingSeverity;
use crate::state::TaskStateMachine;

/// Maximum number of children created by one split (existing children included).
pub const MAX_SPLIT_CHILDREN: usize = 20;
/// Maximum depth of a goal tree (number of edges below the root task). A root task has depth 0;
/// its children have depth 1. Splitting a task at depth `max_depth - 1` would create children at
/// depth `max_depth`.
pub const MAX_SPLIT_DEPTH: u8 = 3;
/// Maximum title length of one planned child (characters, after redaction).
pub const MAX_SPLIT_TITLE_CHARS: usize = 200;
/// Maximum description/acceptance-criteria length of one planned child (characters, after
/// redaction).
pub const MAX_SPLIT_TEXT_CHARS: usize = 16_000;
/// Maximum length of a stable child key (characters).
pub const MAX_SPLIT_KEY_CHARS: usize = 64;
/// Maximum retry guidance length (characters, after redaction).
pub const MAX_RETRY_GUIDANCE_CHARS: usize = 16_000;
/// Maximum number of extra agent attempts a human may grant in one unblock.
pub const MAX_UNBLOCK_EXTRA_ATTEMPTS: u32 = 25;
/// Hard ceiling for `tasks.max_attempts` after an explicit unblock grant.
pub const MAX_TASK_MAX_ATTEMPTS: u32 = 100;
/// Absolute priority bound shared with the task API/contracts.
pub const MAX_PRIORITY_ABS: i32 = 1_000_000;

/// Existing task node supplied to the split planner (parent, ancestors or existing children).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitTaskNode {
    /// Task id.
    pub id: TaskId,
    /// Owning project id.
    pub project_id: ProjectId,
    /// Parent task id when the node is a child.
    pub parent_id: Option<TaskId>,
    /// Task kind.
    pub kind: TaskKind,
    /// Task status.
    pub status: TaskStatus,
}

/// Bounded split planning limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitLimits {
    /// Maximum total children (existing plus new).
    pub max_children: usize,
    /// Maximum goal-tree depth in edges below the root.
    pub max_depth: u8,
}

impl SplitLimits {
    /// Creates explicit limits.
    #[must_use]
    pub const fn new(max_children: usize, max_depth: u8) -> Self {
        Self {
            max_children,
            max_depth,
        }
    }
}

impl Default for SplitLimits {
    fn default() -> Self {
        Self {
            max_children: MAX_SPLIT_CHILDREN,
            max_depth: MAX_SPLIT_DEPTH,
        }
    }
}

/// One bounded child task draft supplied to the split planner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitChildDraft {
    /// Optional stable key; missing keys are derived from the normalized title.
    pub key: Option<String>,
    /// Child title (required after trimming/redaction).
    pub title: String,
    /// Optional description.
    pub description: Option<String>,
    /// Optional acceptance criteria.
    pub acceptance_criteria: Option<String>,
    /// Optional task kind; defaults to `Implementation`.
    pub kind: Option<TaskKind>,
    /// Optional priority; defaults to the parent priority.
    pub priority: Option<i32>,
    /// Optional explicit parent id; when present it must equal the split parent task id.
    pub parent_id: Option<TaskId>,
    /// Optional client draft id used for cycle/self-parent validation; the server always assigns a
    /// fresh durable task id.
    pub draft_id: Option<TaskId>,
}

/// Inputs for one deterministic split plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitPlanInput {
    /// Parent task being split into a goal with children.
    pub parent: SplitTaskNode,
    /// Parent priority inherited by drafts without an explicit priority.
    pub parent_priority: i32,
    /// Existing tree nodes: the parent row, its ancestors and its existing children.
    pub existing_tasks: Vec<SplitTaskNode>,
    /// Child drafts (or drafts converted from findings).
    pub drafts: Vec<SplitChildDraft>,
    /// Bounds applied to the plan.
    pub limits: SplitLimits,
}

/// One validated child produced by the split planner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedChild {
    /// Normalized stable key, unique within the split batch.
    pub key: String,
    /// Redacted, bounded title.
    pub title: String,
    /// Redacted, bounded description when present.
    pub description: Option<String>,
    /// Redacted, bounded acceptance criteria when present.
    pub acceptance_criteria: Option<String>,
    /// Validated child kind.
    pub kind: TaskKind,
    /// Effective priority (explicit draft value or parent priority).
    pub priority: i32,
    /// Initial child status (always `Backlog`).
    pub status: TaskStatus,
    /// Owning project (inherited from the parent).
    pub project_id: ProjectId,
    /// Parent task id (the split parent).
    pub parent_id: TaskId,
}

/// Deterministic split plan returned to the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitPlan {
    /// Parent task id.
    pub parent_task_id: TaskId,
    /// Owning project id.
    pub project_id: ProjectId,
    /// Status derived from the child statuses by [`ParentGoalStatusRule::derive`].
    pub parent_derived_status: TaskStatus,
    /// Persisted parent status after applying [`ParentGoalStatusRule::next`] (when it returns a
    /// correction) or keeping the current status.
    pub parent_status_after: TaskStatus,
    /// Parent status correction returned by [`ParentGoalStatusRule::next`], if any.
    pub parent_status_correction: Option<TaskStatus>,
    /// Validated children sorted deterministically by stable key.
    pub children: Vec<PlannedChild>,
}

/// Structured review finding converted into a remediation child draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitFinding {
    /// Optional explicit stable key; otherwise a stable content-derived key is used.
    pub key: Option<String>,
    /// File path the finding refers to (empty when unlocated).
    pub file: String,
    /// Optional one-based line number.
    pub line: Option<u32>,
    /// Finding severity.
    pub severity: ReviewFindingSeverity,
    /// Finding message text.
    pub message: String,
}

/// Error returned by split planning, retry-guidance validation and unblock planning.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SplitError {
    /// A split request contained no child drafts or findings.
    #[error("a split requires at least one child draft or finding")]
    NoChildren,
    /// Existing plus requested children exceed the configured cap.
    #[error("split exceeds the child cap ({requested} requested, {existing} existing, max {max})")]
    TooManyChildren {
        /// Existing children already attached to the parent.
        existing: usize,
        /// Requested new children.
        requested: usize,
        /// Maximum allowed total children.
        max: usize,
    },
    /// The parent is at the maximum goal-tree depth.
    #[error("split exceeds the maximum goal depth of {max_depth}")]
    DepthExceeded {
        /// Maximum depth in edges below the root.
        max_depth: u8,
    },
    /// The parent task kind cannot be split into remediation children.
    #[error("task kind {kind} cannot be split into remediation children")]
    ParentKindIneligible {
        /// Ineligible parent kind.
        kind: TaskKind,
    },
    /// The parent task status cannot be split.
    #[error("task status {status} cannot be split")]
    ParentStatusIneligible {
        /// Ineligible parent status.
        status: TaskStatus,
    },
    /// A child draft uses an ineligible kind.
    #[error("child draft {index} uses ineligible kind {kind}")]
    ChildKindIneligible {
        /// Draft index in the request.
        index: usize,
        /// Ineligible child kind.
        kind: TaskKind,
    },
    /// The parent lineage or a draft belongs to a different project.
    #[error("split parent, lineage and children must belong to the same project")]
    ProjectMismatch,
    /// The parent/child graph contains a cycle.
    #[error("task graph contains a cycle at {task_id}")]
    CycleDetected {
        /// Task id where the cycle was detected.
        task_id: TaskId,
    },
    /// A draft names itself as its parent.
    #[error("child draft {index} cannot be its own parent")]
    SelfParent {
        /// Draft index in the request.
        index: usize,
    },
    /// A draft references a parent other than the split parent.
    #[error("child draft {index} has an invalid parent reference")]
    InvalidParentReference {
        /// Draft index in the request.
        index: usize,
    },
    /// Two drafts normalize to the same stable key.
    #[error("child draft {index} duplicates a stable key")]
    DuplicateKey {
        /// Draft index in the request.
        index: usize,
    },
    /// A child draft key is empty, too long or contains unsupported characters.
    #[error("child draft {index} has an invalid stable key")]
    InvalidKey {
        /// Draft index in the request.
        index: usize,
    },
    /// A child draft has no title.
    #[error("child draft {index} requires a title")]
    MissingTitle {
        /// Draft index in the request.
        index: usize,
    },
    /// A child draft title exceeds the title cap.
    #[error("child draft {index} title exceeds {max_chars} characters")]
    TitleTooLong {
        /// Draft index in the request.
        index: usize,
        /// Maximum characters.
        max_chars: usize,
    },
    /// A child draft text field exceeds the text cap.
    #[error("child draft {index} {field} exceeds {max_chars} characters")]
    TextTooLong {
        /// Draft index in the request.
        index: usize,
        /// Field name (`description` or `acceptance_criteria`).
        field: &'static str,
        /// Maximum characters.
        max_chars: usize,
    },
    /// A child draft priority is outside the allowed range.
    #[error("child draft {index} priority is outside the allowed range")]
    InvalidPriority {
        /// Draft index in the request.
        index: usize,
    },
    /// Two drafts reuse the same client draft id.
    #[error("child draft {index} duplicates a client draft id")]
    DuplicateDraftId {
        /// Draft index in the request.
        index: usize,
    },
    /// A lineage parent id has no corresponding task node.
    #[error("task lineage is missing ancestor {task_id}")]
    OrphanLineage {
        /// Missing ancestor task id.
        task_id: TaskId,
    },
    /// A finding used to build drafts has no message.
    #[error("finding {index} requires a message")]
    EmptyFinding {
        /// Finding index in the request.
        index: usize,
    },
    /// Retry guidance exceeds its cap.
    #[error("retry guidance exceeds {max_chars} characters")]
    RetryGuidanceTooLong {
        /// Maximum characters.
        max_chars: usize,
    },
    /// Unblock was attempted from a status other than `Blocked` or failed the state machine.
    #[error("task in status {from} cannot be unblocked")]
    UnblockInvalidState {
        /// Current task status.
        from: TaskStatus,
        /// Task kind validated by the state machine.
        kind: TaskKind,
    },
    /// The requested extra-attempt grant is outside the allowed range.
    #[error("unblock extra attempts must be between 0 and {max}")]
    UnblockExtraAttemptsOutOfRange {
        /// Maximum grant per unblock.
        max: u32,
    },
    /// The agent attempt budget is exhausted and no explicit extra grant was supplied.
    #[error(
        "agent attempt budget is exhausted ({attempts_used} of {max_attempts}); grant extra attempts"
    )]
    UnblockGrantRequired {
        /// Attempts already spent.
        attempts_used: u32,
        /// Current maximum attempts.
        max_attempts: u32,
    },
    /// The resulting `max_attempts` would exceed the hard ceiling.
    #[error("unblock grant would exceed the maximum of {max} attempts")]
    UnblockMaxAttemptsExceeded {
        /// Hard `max_attempts` ceiling.
        max: u32,
    },
}

/// Returns true when a parent task kind may be split into children.
#[must_use]
pub const fn parent_kind_eligible(kind: TaskKind) -> bool {
    !matches!(kind, TaskKind::DesignStudy)
}

/// Returns true when a parent task status may be split.
///
/// `Running` is excluded because an active execution must finish or be cancelled first;
/// `Done`/`Cancelled` are closed.
#[must_use]
pub const fn parent_status_eligible(status: TaskStatus) -> bool {
    matches!(
        status,
        TaskStatus::Backlog | TaskStatus::Ready | TaskStatus::Review | TaskStatus::Blocked
    )
}

/// Returns true when a child draft kind is eligible for a split-created remediation task.
///
/// Human-only Design Studio studies are never auto-created as remediation work.
#[must_use]
pub const fn child_kind_eligible(kind: TaskKind) -> bool {
    !matches!(kind, TaskKind::DesignStudy)
}

/// Plans and validates a split parent/children batch.
///
/// # Errors
///
/// Returns a typed [`SplitError`] when the parent kind/status is ineligible, the lineage or drafts
/// violate project/cycle/depth/cap rules, a key duplicates, or any text exceeds its bound.
#[allow(clippy::too_many_lines)]
pub fn plan_split(input: &SplitPlanInput) -> Result<SplitPlan, SplitError> {
    let parent = &input.parent;
    if !parent_kind_eligible(parent.kind) {
        return Err(SplitError::ParentKindIneligible { kind: parent.kind });
    }
    if !parent_status_eligible(parent.status) {
        return Err(SplitError::ParentStatusIneligible {
            status: parent.status,
        });
    }
    if input.drafts.is_empty() {
        return Err(SplitError::NoChildren);
    }

    let existing_by_id: BTreeMap<TaskId, &SplitTaskNode> = input
        .existing_tasks
        .iter()
        .map(|node| (node.id, node))
        .collect();

    let mut ancestor_ids = Vec::new();
    let mut visited = BTreeSet::new();
    visited.insert(parent.id);
    let mut current = parent.parent_id;
    while let Some(ancestor_id) = current {
        if !visited.insert(ancestor_id) {
            return Err(SplitError::CycleDetected {
                task_id: ancestor_id,
            });
        }
        let Some(node) = existing_by_id.get(&ancestor_id).copied() else {
            return Err(SplitError::OrphanLineage {
                task_id: ancestor_id,
            });
        };
        if node.project_id != parent.project_id {
            return Err(SplitError::ProjectMismatch);
        }
        ancestor_ids.push(ancestor_id);
        current = node.parent_id;
    }
    let child_depth = u64::try_from(ancestor_ids.len() + 1).unwrap_or(u64::MAX);
    if child_depth > u64::from(input.limits.max_depth) {
        return Err(SplitError::DepthExceeded {
            max_depth: input.limits.max_depth,
        });
    }

    let mut existing_children: Vec<&SplitTaskNode> = Vec::new();
    let mut existing_child_ids = BTreeSet::new();
    for node in &input.existing_tasks {
        if node.project_id != parent.project_id && node.parent_id == Some(parent.id) {
            return Err(SplitError::ProjectMismatch);
        }
        if node.parent_id == Some(parent.id) && node.id != parent.id {
            if node.project_id != parent.project_id {
                return Err(SplitError::ProjectMismatch);
            }
            if existing_child_ids.insert(node.id) {
                existing_children.push(node);
            }
        }
        if node.parent_id == Some(node.id) {
            return Err(SplitError::CycleDetected { task_id: node.id });
        }
    }
    let total_children = existing_children.len() + input.drafts.len();
    if total_children > input.limits.max_children {
        return Err(SplitError::TooManyChildren {
            existing: existing_children.len(),
            requested: input.drafts.len(),
            max: input.limits.max_children,
        });
    }

    let ancestor_set: BTreeSet<TaskId> = ancestor_ids.iter().copied().collect();
    let mut seen_keys: BTreeMap<String, usize> = BTreeMap::new();
    let mut seen_draft_ids = BTreeSet::new();
    let mut planned: Vec<PlannedChild> = Vec::with_capacity(input.drafts.len());

    for (index, draft) in input.drafts.iter().enumerate() {
        if let Some(draft_id) = draft.draft_id {
            if draft.parent_id == Some(draft_id) {
                return Err(SplitError::SelfParent { index });
            }
            if draft_id == parent.id
                || ancestor_set.contains(&draft_id)
                || existing_child_ids.contains(&draft_id)
            {
                return Err(SplitError::CycleDetected { task_id: draft_id });
            }
            if !seen_draft_ids.insert(draft_id) {
                return Err(SplitError::DuplicateDraftId { index });
            }
        }
        if let Some(parent_id) = draft.parent_id
            && parent_id != parent.id
        {
            return Err(SplitError::InvalidParentReference { index });
        }

        let redactor = RedactionConfig::default();
        let raw_title = draft.title.trim();
        if raw_title.is_empty() {
            return Err(SplitError::MissingTitle { index });
        }
        let title = redactor.redact_text(raw_title);
        let title = title.trim().to_owned();
        if title.is_empty() {
            return Err(SplitError::MissingTitle { index });
        }
        if title.chars().count() > MAX_SPLIT_TITLE_CHARS {
            return Err(SplitError::TitleTooLong {
                index,
                max_chars: MAX_SPLIT_TITLE_CHARS,
            });
        }

        let key = match &draft.key {
            Some(raw) => normalize_key(raw).ok_or(SplitError::InvalidKey { index })?,
            None => derive_title_key(&title),
        };
        if seen_keys.insert(key.clone(), index).is_some() {
            return Err(SplitError::DuplicateKey { index });
        }

        let description = bounded_optional_text(
            draft.description.as_deref(),
            index,
            "description",
            &redactor,
        )?;
        let acceptance_criteria = bounded_optional_text(
            draft.acceptance_criteria.as_deref(),
            index,
            "acceptance_criteria",
            &redactor,
        )?;

        let kind = draft.kind.unwrap_or(TaskKind::Implementation);
        if !child_kind_eligible(kind) {
            return Err(SplitError::ChildKindIneligible { index, kind });
        }
        let priority = draft.priority.unwrap_or(input.parent_priority);
        if !(-MAX_PRIORITY_ABS..=MAX_PRIORITY_ABS).contains(&priority) {
            return Err(SplitError::InvalidPriority { index });
        }

        planned.push(PlannedChild {
            key,
            title,
            description,
            acceptance_criteria,
            kind,
            priority,
            status: TaskStatus::Backlog,
            project_id: parent.project_id,
            parent_id: parent.id,
        });
    }

    planned.sort_by(|left, right| left.key.cmp(&right.key));

    let mut child_statuses: Vec<TaskStatus> =
        existing_children.iter().map(|child| child.status).collect();
    child_statuses.extend(planned.iter().map(|child| child.status));
    let parent_derived_status =
        ParentGoalStatusRule::derive(&child_statuses).unwrap_or(TaskStatus::Backlog);
    let parent_status_correction = ParentGoalStatusRule::next(parent.status, &child_statuses);
    let parent_status_after = parent_status_correction.unwrap_or(parent.status);

    Ok(SplitPlan {
        parent_task_id: parent.id,
        project_id: parent.project_id,
        parent_derived_status,
        parent_status_after,
        parent_status_correction,
        children: planned,
    })
}

/// Converts structured review findings into deterministic remediation child drafts.
///
/// Findings are ordered by severity (`blocker`, `major`, `minor`, `nit`), file, line and message;
/// keys are content-derived when not explicitly supplied. Empty messages are rejected.
///
/// # Errors
///
/// Returns [`SplitError::NoChildren`] for an empty input, [`SplitError::TooManyChildren`] when the
/// finding count exceeds `limits.max_children`, and [`SplitError::EmptyFinding`] for a finding
/// with a blank message.
pub fn drafts_from_findings(
    findings: &[SplitFinding],
    limits: &SplitLimits,
) -> Result<Vec<SplitChildDraft>, SplitError> {
    if findings.is_empty() {
        return Err(SplitError::NoChildren);
    }
    if findings.len() > limits.max_children {
        return Err(SplitError::TooManyChildren {
            existing: 0,
            requested: findings.len(),
            max: limits.max_children,
        });
    }

    let mut ordered: Vec<(usize, &SplitFinding)> = findings.iter().enumerate().collect();
    ordered.sort_by(|(left_index, left), (right_index, right)| {
        finding_sort_key(left)
            .cmp(&finding_sort_key(right))
            .then_with(|| left_index.cmp(right_index))
    });

    let mut drafts = Vec::with_capacity(ordered.len());
    for (original_index, finding) in ordered {
        let message = finding
            .message
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if message.is_empty() {
            return Err(SplitError::EmptyFinding {
                index: original_index,
            });
        }
        let file = finding.file.trim();
        let location = match (file.is_empty(), finding.line) {
            (false, Some(line)) => format!("{file}:{line}"),
            (false, None) => file.to_owned(),
            (true, Some(line)) => format!("line {line}"),
            (true, None) => "general".to_owned(),
        };
        let key = finding
            .key
            .clone()
            .unwrap_or_else(|| finding_key(finding, &message));
        let location_preview = truncate_chars(&location, 50);
        let message_preview = truncate_chars(&message, 70);
        let title = format!(
            "Fix {} finding in {location_preview}: {message_preview}",
            finding.severity.as_str()
        );
        let title = bound_text(&title, MAX_SPLIT_TITLE_CHARS);
        let description = format!(
            "Review finding remediation.\nseverity: {}\nlocation: {}\nmessage: {}",
            finding.severity.as_str(),
            location,
            message
        );
        let description = bound_text(&description, MAX_SPLIT_TEXT_CHARS);
        drafts.push(SplitChildDraft {
            key: Some(key),
            title,
            description: Some(description),
            acceptance_criteria: Some(
                "Resolve the review finding, add or update tests, and pass verify and review."
                    .to_owned(),
            ),
            kind: Some(TaskKind::Implementation),
            priority: None,
            parent_id: None,
            draft_id: None,
        });
    }
    Ok(drafts)
}

/// Validates, redacts and bounds optional human retry guidance.
///
/// Returns `Ok(None)` when the input is absent, blank or only whitespace (explicit clear).
///
/// # Errors
///
/// Returns [`SplitError::RetryGuidanceTooLong`] when the text exceeds
/// [`MAX_RETRY_GUIDANCE_CHARS`] characters before or after redaction.
pub fn validate_retry_guidance(raw: Option<&str>) -> Result<Option<String>, SplitError> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > MAX_RETRY_GUIDANCE_CHARS {
        return Err(SplitError::RetryGuidanceTooLong {
            max_chars: MAX_RETRY_GUIDANCE_CHARS,
        });
    }
    let redacted = RedactionConfig::default().redact_text(trimmed);
    let redacted = redacted.trim();
    if redacted.is_empty() {
        return Ok(None);
    }
    if redacted.chars().count() > MAX_RETRY_GUIDANCE_CHARS {
        return Err(SplitError::RetryGuidanceTooLong {
            max_chars: MAX_RETRY_GUIDANCE_CHARS,
        });
    }
    Ok(Some(redacted.to_owned()))
}

/// Inputs for validating one explicit human unblock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnblockInput {
    /// Current task status (must be `Blocked`).
    pub status: TaskStatus,
    /// Task kind validated by the state machine.
    pub kind: TaskKind,
    /// Agent attempts already spent.
    pub attempts_used: u32,
    /// Current maximum agent attempts.
    pub max_attempts: u32,
    /// Infrastructure failures already spent.
    pub infra_attempts: u32,
    /// Maximum infrastructure failures.
    pub max_infra_attempts: u32,
    /// Whether the human explicitly resets the review signature streak.
    pub reset_signature_streak: bool,
    /// Explicit extra agent attempts above `attempts_used`/`max_attempts`.
    pub grant_extra_attempts: u32,
}

/// Validated unblock plan returned by [`plan_unblock`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnblockPlan {
    /// Next task status (always `Ready`).
    pub next_status: TaskStatus,
    /// Attempt budget after applying the explicit choices.
    pub budget: AttemptBudget,
    /// Effective `max_attempts` after an explicit grant.
    pub max_attempts_after: u32,
    /// Whether the signature streak should be reset.
    pub reset_signature_streak: bool,
    /// Explicit extra attempts granted.
    pub grant_extra_attempts: u32,
}

/// Validates an explicit human unblock without fabricating attempts.
///
/// # Errors
///
/// Returns [`SplitError::UnblockInvalidState`] when the task is not `Blocked` or the state machine
/// rejects `Blocked -> Ready`, [`SplitError::UnblockExtraAttemptsOutOfRange`] for a grant above
/// [`MAX_UNBLOCK_EXTRA_ATTEMPTS`], [`SplitError::UnblockMaxAttemptsExceeded`] above
/// [`MAX_TASK_MAX_ATTEMPTS`], and [`SplitError::UnblockGrantRequired`] when the agent budget is
/// exhausted and no extra grant was supplied.
pub fn plan_unblock(input: &UnblockInput) -> Result<UnblockPlan, SplitError> {
    if input.status != TaskStatus::Blocked {
        return Err(SplitError::UnblockInvalidState {
            from: input.status,
            kind: input.kind,
        });
    }
    let next_status = TaskStateMachine::transition(input.status, TaskStatus::Ready, input.kind)
        .map_err(|_| SplitError::UnblockInvalidState {
            from: input.status,
            kind: input.kind,
        })?;
    if input.grant_extra_attempts > MAX_UNBLOCK_EXTRA_ATTEMPTS {
        return Err(SplitError::UnblockExtraAttemptsOutOfRange {
            max: MAX_UNBLOCK_EXTRA_ATTEMPTS,
        });
    }
    let base = input.max_attempts.max(input.attempts_used);
    let max_attempts_after = if input.grant_extra_attempts > 0 {
        let granted = base.checked_add(input.grant_extra_attempts).ok_or(
            SplitError::UnblockMaxAttemptsExceeded {
                max: MAX_TASK_MAX_ATTEMPTS,
            },
        )?;
        if granted > MAX_TASK_MAX_ATTEMPTS {
            return Err(SplitError::UnblockMaxAttemptsExceeded {
                max: MAX_TASK_MAX_ATTEMPTS,
            });
        }
        granted
    } else {
        input.max_attempts
    };
    if max_attempts_after > MAX_TASK_MAX_ATTEMPTS {
        return Err(SplitError::UnblockMaxAttemptsExceeded {
            max: MAX_TASK_MAX_ATTEMPTS,
        });
    }
    if input.attempts_used >= max_attempts_after {
        return Err(SplitError::UnblockGrantRequired {
            attempts_used: input.attempts_used,
            max_attempts: input.max_attempts,
        });
    }
    Ok(UnblockPlan {
        next_status,
        budget: AttemptBudget {
            agent_attempts: input.attempts_used,
            max_attempts: max_attempts_after,
            infrastructure_attempts: input.infra_attempts,
            max_infrastructure_attempts: input.max_infra_attempts,
        },
        max_attempts_after,
        reset_signature_streak: input.reset_signature_streak,
        grant_extra_attempts: input.grant_extra_attempts,
    })
}

/// Returns the stable reason label used when the infrastructure budget is exhausted.
#[must_use]
pub const fn infrastructure_exhausted_reason() -> &'static str {
    BlockReason::InfrastructureExhausted.as_str()
}

fn normalize_key(raw: &str) -> Option<String> {
    let normalized = raw.trim().to_ascii_lowercase();
    if normalized.is_empty() || normalized.chars().count() > MAX_SPLIT_KEY_CHARS {
        return None;
    }
    let allowed = normalized.chars().all(|character| {
        character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | ':')
    });
    allowed.then_some(normalized)
}

fn derive_title_key(title: &str) -> String {
    let normalized = title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    format!("draft-{}", sha256_prefix(normalized.as_bytes(), 16))
}

fn finding_key(finding: &SplitFinding, normalized_message: &str) -> String {
    let file = finding.file.trim().to_ascii_lowercase();
    let line = finding
        .line
        .map_or_else(String::new, |line| line.to_string());
    let message = normalized_message.to_ascii_lowercase();
    let material = format!("{}|{file}|{line}|{message}", finding.severity.as_str());
    format!("finding-{}", sha256_prefix(material.as_bytes(), 16))
}

fn finding_sort_key(finding: &SplitFinding) -> (ReviewFindingSeverity, String, u32, String) {
    (
        finding.severity,
        finding.file.trim().to_ascii_lowercase(),
        finding.line.unwrap_or(u32::MAX),
        finding
            .message
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase(),
    )
}

fn sha256_prefix(bytes: &[u8], hex_chars: usize) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(hex_chars);
    for byte in digest {
        if output.len() >= hex_chars {
            break;
        }
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        if output.len() >= hex_chars {
            break;
        }
        output.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    output
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    let keep = max_chars.saturating_sub(1);
    let mut output: String = text.chars().take(keep).collect();
    output.push('…');
    output
}

fn bounded_optional_text(
    raw: Option<&str>,
    index: usize,
    field: &'static str,
    redactor: &RedactionConfig,
) -> Result<Option<String>, SplitError> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let redacted = redactor.redact_text(trimmed);
    let redacted = redacted.trim();
    if redacted.is_empty() {
        return Ok(None);
    }
    if redacted.chars().count() > MAX_SPLIT_TEXT_CHARS {
        return Err(SplitError::TextTooLong {
            index,
            field,
            max_chars: MAX_SPLIT_TEXT_CHARS,
        });
    }
    Ok(Some(redacted.to_owned()))
}

impl BlockReason {
    /// Returns the stable `snake_case` wire/persistence label for a block reason.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MaxAttempts => "max_attempts",
            Self::InfrastructureExhausted => "infrastructure_exhausted",
            Self::ConfigurationFailure => "configuration_failure",
            Self::BudgetExhausted => "budget_exhausted",
            Self::ReviewStalled => "review_stalled",
            Self::ExternalDependency => "external_dependency",
            Self::ReviewConfigurationFailure => "review_configuration_failure",
        }
    }
}

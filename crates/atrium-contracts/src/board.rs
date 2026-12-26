//! Additive wire contracts for board snapshots, tab counts and child groups (P3-03).
//!
//! The wire DTOs mirror the pure projection in `atrium_core::board`: top-level cards are the only
//! entries in `BoardSnapshotView::items`, children are nested under an expanded goal card, and
//! tab counts are computed from the same snapshot as the cards. `BoardQuery` is the strict query
//! contract for `GET /api/v1/projects/{project_id}/board`; unknown fields are rejected when
//! deserialized and validation issues are reported through the shared `Validate` trait.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::MAX_PAGE_LIMIT;
use crate::domain::{TaskKind, TaskStatus};
use crate::ids::{AccountId, ProjectId, TaskId, TeamId};
use crate::time::Timestamp;
use crate::validation::{Validate, ValidationIssue, push_bounds, push_bounds_i64};

/// Maximum accepted trimmed search query length in Unicode scalar values.
pub const MAX_BOARD_SEARCH_CHARS: usize = 200;

/// Canonical board tab placement on the wire.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum BoardTab {
    /// Saved work waiting for explicit queueing.
    Backlog,
    /// Ready work, including goals with a ready child and no active child.
    Queued,
    /// `running` and `review` work, plus goals with an active child.
    InProgress,
    /// `blocked` work.
    Failed,
    /// `done` work and goals whose children are all closed.
    Done,
    /// Cancelled top-level cards, returned only when `include_cancelled=true`.
    Cancelled,
}

impl BoardTab {
    /// Default product tabs in display order; `Cancelled` is excluded from default counts/cards.
    pub const DEFAULT_TABS: [Self; 5] = [
        Self::Backlog,
        Self::Queued,
        Self::InProgress,
        Self::Failed,
        Self::Done,
    ];
    /// Every tab value in deterministic declaration order.
    pub const ALL: [Self; 6] = [
        Self::Backlog,
        Self::Queued,
        Self::InProgress,
        Self::Failed,
        Self::Done,
        Self::Cancelled,
    ];

    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Backlog => "backlog",
            Self::Queued => "queued",
            Self::InProgress => "in_progress",
            Self::Failed => "failed",
            Self::Done => "done",
            Self::Cancelled => "cancelled",
        }
    }

    /// True for the five default tabs (everything except [`BoardTab::Cancelled`]).
    #[must_use]
    pub const fn is_default(self) -> bool {
        !matches!(self, Self::Cancelled)
    }
}

impl From<atrium_core::board::BoardTab> for BoardTab {
    fn from(value: atrium_core::board::BoardTab) -> Self {
        match value {
            atrium_core::board::BoardTab::Backlog => Self::Backlog,
            atrium_core::board::BoardTab::Queued => Self::Queued,
            atrium_core::board::BoardTab::InProgress => Self::InProgress,
            atrium_core::board::BoardTab::Failed => Self::Failed,
            atrium_core::board::BoardTab::Done => Self::Done,
            atrium_core::board::BoardTab::Cancelled => Self::Cancelled,
        }
    }
}

impl From<BoardTab> for atrium_core::board::BoardTab {
    fn from(value: BoardTab) -> Self {
        match value {
            BoardTab::Backlog => Self::Backlog,
            BoardTab::Queued => Self::Queued,
            BoardTab::InProgress => Self::InProgress,
            BoardTab::Failed => Self::Failed,
            BoardTab::Done => Self::Done,
            BoardTab::Cancelled => Self::Cancelled,
        }
    }
}

/// Tab counts computed from one filtered board snapshot.
///
/// `total` always equals the sum of the per-tab fields. `cancelled` stays zero unless the query
/// explicitly includes cancelled cards.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BoardTabCounts {
    /// Cards placed in the `backlog` tab. Older servers combined saved and ready work.
    #[serde(default)]
    pub backlog: u32,
    /// Cards placed in the `queued` tab.
    pub queued: u32,
    /// Cards placed in the `in_progress` tab.
    pub in_progress: u32,
    /// Cards placed in the `failed` tab.
    pub failed: u32,
    /// Cards placed in the `done` tab.
    pub done: u32,
    /// Cards placed in the `cancelled` tab (only when `include_cancelled=true`).
    pub cancelled: u32,
    /// Sum of all tab counts.
    pub total: u32,
}

impl BoardTabCounts {
    /// Returns the count for one tab.
    #[must_use]
    pub const fn count(&self, tab: BoardTab) -> u32 {
        match tab {
            BoardTab::Backlog => self.backlog,
            BoardTab::Queued => self.queued,
            BoardTab::InProgress => self.in_progress,
            BoardTab::Failed => self.failed,
            BoardTab::Done => self.done,
            BoardTab::Cancelled => self.cancelled,
        }
    }

    /// Returns true when `total` equals the sum of the per-tab fields.
    #[must_use]
    pub fn is_consistent(&self) -> bool {
        self.total
            == self
                .backlog
                .saturating_add(self.queued)
                .saturating_add(self.in_progress)
                .saturating_add(self.failed)
                .saturating_add(self.done)
                .saturating_add(self.cancelled)
    }
}

/// Child summary nested under an expanded goal card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BoardChildView {
    /// Child task id.
    pub id: TaskId,
    /// Direct prerequisites visible to this reader whose status is not `done`.
    #[serde(default)]
    pub pending_dependency_count: u32,
    /// Creator's current display name, omitted for system tasks or when unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by_name: Option<String>,
    /// Account designated to approve this submission before queueing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_approver_id: Option<AccountId>,
    /// Original parent link (may point at an intermediate node in a flattened legacy chain).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<TaskId>,
    /// Child title.
    pub title: String,
    /// Child kind.
    pub kind: TaskKind,
    /// Child priority.
    pub priority: i32,
    /// Child persisted status.
    pub status: TaskStatus,
    /// True when the child is blocked or carries a non-empty attention reason.
    pub needs_attention: bool,
    /// Child attention reason, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs_attention_reason: Option<String>,
    /// Child revision.
    pub revision: u64,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// Top-level board card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BoardCardView {
    /// Root task id.
    pub id: TaskId,
    /// Direct prerequisites of this task, excluding children and hidden teams.
    #[serde(default)]
    pub pending_dependency_count: u32,
    /// Creator's current display name, omitted for system tasks or when unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by_name: Option<String>,
    /// Account designated to approve this submission before queueing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_approver_id: Option<AccountId>,
    /// Root title.
    pub title: String,
    /// Root description; omitted when empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Root kind.
    pub kind: TaskKind,
    /// Root priority.
    pub priority: i32,
    /// Persisted root status.
    pub status: TaskStatus,
    /// Derived goal status from the core parent-goal rule when this root has children.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub derived_status: Option<TaskStatus>,
    /// Placement tab actually used for grouping and counts.
    pub tab: BoardTab,
    /// True when the root itself is blocked or carries a non-empty attention reason.
    pub needs_attention: bool,
    /// Root attention reason, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs_attention_reason: Option<String>,
    /// True when the root has at least one child.
    pub is_goal: bool,
    /// Total child count.
    pub child_count: u32,
    /// Children that are not `done`/`cancelled`.
    pub open_child_count: u32,
    /// Children that are `done`/`cancelled`.
    pub closed_child_count: u32,
    /// Children in `running` or `review`.
    pub active_child_count: u32,
    /// Children that are blocked or carry an attention reason.
    pub attention_child_count: u32,
    /// True when this card is expanded and its `children` list is materialized.
    pub expanded: bool,
    /// Ordered visible children (empty when collapsed or not a goal).
    pub children: Vec<BoardChildView>,
    /// Root revision.
    pub revision: u64,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// Response for `GET /api/v1/projects/{project_id}/board`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BoardSnapshotView {
    /// Owning project.
    pub project_id: ProjectId,
    /// Snapshot revision (latest project stream event seq covered by this snapshot).
    pub revision: u64,
    /// Project stream sequence this snapshot reflects; also sent as `X-Atrium-Stream-Seq`.
    pub as_of_seq: u64,
    /// Server time when the snapshot was generated.
    pub server_time: Timestamp,
    /// Tab counts computed from the same filtered snapshot as `items` (all tabs, ignoring `tab`).
    pub counts: BoardTabCounts,
    /// Total top-level cards across all tabs for the filtered snapshot.
    pub total_count: u32,
    /// Page of top-level cards in deterministic newest-first order.
    pub items: Vec<BoardCardView>,
    /// Opaque cursor for the next page; present iff `has_more` is true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    /// True when more top-level cards exist beyond this page.
    pub has_more: bool,
}

/// Response for `GET /api/v1/tasks/{task_id}/children`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BoardChildPageView {
    /// Task whose direct children are listed.
    pub task_id: TaskId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Snapshot revision (latest project stream event seq covered by this snapshot).
    pub revision: u64,
    /// Project stream sequence this snapshot reflects.
    pub as_of_seq: u64,
    /// Server time when the snapshot was generated.
    pub server_time: Timestamp,
    /// Total direct children of the task.
    pub total_count: u32,
    /// Page of ordered children (creation/id ascending).
    pub items: Vec<BoardChildView>,
    /// Opaque cursor for the next page; present iff `has_more` is true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    /// True when more children exist beyond this page.
    pub has_more: bool,
}

/// Strict query parameters for the board snapshot endpoint.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardQuery {
    /// Placement tab filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<BoardTab>,
    /// Root status filters (repeatable query parameter).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub status: Vec<TaskStatus>,
    /// Root kind filters (repeatable query parameter).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kind: Vec<TaskKind>,
    /// Root priority exact-match filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<i32>,
    /// Optional team scope filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_id: Option<TeamId>,
    /// Optional literal case-insensitive search text (trimmed, max 200 chars).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub q: Option<String>,
    /// Goal ids whose children should be expanded (repeatable query parameter).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub expanded: Vec<TaskId>,
    /// Include cancelled top-level cards in the `cancelled` tab (default false).
    #[serde(default)]
    pub include_cancelled: bool,
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque pagination cursor bound to the endpoint and filters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

impl Validate for BoardQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(limit) = self.limit {
            push_bounds(
                &mut issues,
                "/limit",
                u64::from(limit),
                1,
                u64::from(MAX_PAGE_LIMIT),
            );
        }
        if let Some(priority) = self.priority {
            push_bounds_i64(
                &mut issues,
                "/priority",
                i64::from(priority),
                -1_000_000,
                1_000_000,
            );
        }
        if let Some(q) = &self.q
            && q.trim().chars().count() > MAX_BOARD_SEARCH_CHARS
        {
            issues.push(ValidationIssue::body(
                "/q",
                "too_long",
                format!("Must be at most {MAX_BOARD_SEARCH_CHARS} characters."),
            ));
        }
        issues
    }
}

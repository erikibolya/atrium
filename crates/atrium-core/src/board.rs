//! Pure deterministic board/goal projection rules over task snapshots (P3-03).
//!
//! # Projection semantics
//!
//! The projection is a pure function of one project's task snapshot, query filters and snapshot
//! metadata. It performs no I/O and never invents task state beyond the documented parent-goal
//! derivation.
//!
//! ## Tree construction and corrupt links
//!
//! - Tasks with `parent_id = None` are top-level roots.
//! - Every non-root task is nested under its resolved root's children list. Split goal trees are
//!   one level deep; deeper legacy chains are flattened into the root's ordered descendant list so
//!   no task is dropped or hidden.
//! - A task whose `parent_id` is missing from the snapshot (an orphan) is promoted to a top-level
//!   root; the dangling link is ignored for projection purposes.
//! - A self-parent or parent cycle is broken deterministically at the smallest task id in the
//!   cycle (by [`TaskId`] ordering); all other nodes in the cycle and any descendants pointing into
//!   it resolve to that root. The result is independent of input order and never panics.
//! - Duplicate task ids in a corrupt snapshot are resolved deterministically by retaining the
//!   lexicographically smallest row by `(id, created_at_ms, title, ...)`.
//!
//! ## Placement tabs
//!
//! Children never own top-level cards or tab counts. A task with no descendants is placed by its
//! own status: `backlog` -> [`BoardTab::Backlog`], `ready` -> [`BoardTab::Queued`], `running`/`review` ->
//! [`BoardTab::InProgress`], `blocked` -> [`BoardTab::Failed`], `done` -> [`BoardTab::Done`] and
//! `cancelled` -> [`BoardTab::Cancelled`].
//!
//! A goal (a root with at least one descendant) is placed from its children using the existing
//! [`ParentGoalStatusRule`] contract:
//!
//! - if any child is active (`running` or `review`), the goal is placed in
//!   [`BoardTab::InProgress`] regardless of the other child statuses;
//! - a goal with ready work is queued; a goal with blocked work and no ready or active
//!   children is blocked. Other open goals stay in Backlog. Closed goals appear in Done.
//!   The goal's stored status and [`ParentGoalStatusRule::derive`] remain separately available.
//!
//! Cancelled top-level cards are excluded from cards and tab counts by default. Setting
//! `include_cancelled = true` includes them in the `cancelled` tab. Cancelled children remain
//! visible in an expanded goal's child list and count as closed for goal derivation, as required
//! by the core parent-goal rule.
//!
//! ## Filters, search and counts
//!
//! - `status`, `kind` and `priority` filter on the top-level root task's persisted fields.
//! - `q` is trimmed, case-insensitive and literal (no wildcard/query syntax); the maximum length
//!   is enforced by the wire contract (see [`MAX_BOARD_SEARCH_CHARS`] and
//!   [`normalize_search_query`]). It matches the root or any descendant on `title` or
//!   `description`. If the root itself matches, all visible children remain; if only descendants
//!   match, the parent card surfaces and only matching descendants are returned when expanded.
//!   Counts still count the parent card once.
//! - `tab` filters the returned cards by placement tab. `tab_counts` and `total_count` are computed
//!   from the same filtered snapshot while ignoring only the `tab` filter, so
//!   `tab_counts.count(tab)` equals the number of top-level cards returned for that tab with the
//!   same other filters (and equals the selected card count when `tab` is set, before pagination).
//! - `expanded` controls whether a goal root's ordered children are materialized. Children are
//!   ordered by `created_at_ms` ascending then id ascending (creation/id order). Collapsed roots
//!   still report total child counts and attention counts.
//!
//! Top-level cards are ordered `created_at_ms` descending then id descending (the contract default
//! newest-first order). Pagination uses a keyset cursor over exactly that order so a stable
//! snapshot paginates without duplicates or gaps. Child pagination uses the ascending creation/id
//! order.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::goal::ParentGoalStatusRule;
use crate::ids::{ProjectId, TaskId};
use crate::model::{TaskKind, TaskStatus};

/// Maximum accepted trimmed search query length in Unicode scalar values.
pub const MAX_BOARD_SEARCH_CHARS: usize = 200;

/// Canonical board tab placement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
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
    /// Explicitly included `cancelled` top-level cards.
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

    /// Maps a raw task status to its default board tab.
    #[must_use]
    pub const fn from_status(status: TaskStatus) -> Self {
        match status {
            TaskStatus::Backlog => Self::Backlog,
            TaskStatus::Ready => Self::Queued,
            TaskStatus::Running | TaskStatus::Review => Self::InProgress,
            TaskStatus::Blocked => Self::Failed,
            TaskStatus::Done => Self::Done,
            TaskStatus::Cancelled => Self::Cancelled,
        }
    }

    /// True for the five default tabs (everything except [`BoardTab::Cancelled`]).
    #[must_use]
    pub const fn is_default(self) -> bool {
        !matches!(self, Self::Cancelled)
    }
}

/// Tab counts computed from one filtered board snapshot.
///
/// `total` always equals the sum of all tab fields (including `cancelled`, which stays zero when
/// cancelled cards are excluded).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardTabCounts {
    /// Cards placed in [`BoardTab::Backlog`].
    pub backlog: u32,
    /// Cards placed in [`BoardTab::Queued`].
    pub queued: u32,
    /// Cards placed in [`BoardTab::InProgress`].
    pub in_progress: u32,
    /// Cards placed in [`BoardTab::Failed`].
    pub failed: u32,
    /// Cards placed in [`BoardTab::Done`].
    pub done: u32,
    /// Cards placed in [`BoardTab::Cancelled`] (only when `include_cancelled` is true).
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

    /// Returns true when `total` equals the sum of the tab fields.
    #[must_use]
    pub fn is_consistent(&self) -> bool {
        self.total == self.sum_tabs()
    }

    /// Sums the per-tab fields with saturation.
    #[must_use]
    pub fn sum_tabs(&self) -> u32 {
        self.backlog
            .saturating_add(self.queued)
            .saturating_add(self.in_progress)
            .saturating_add(self.failed)
            .saturating_add(self.done)
            .saturating_add(self.cancelled)
    }

    fn increment(&mut self, tab: BoardTab) {
        match tab {
            BoardTab::Backlog => self.backlog = self.backlog.saturating_add(1),
            BoardTab::Queued => self.queued = self.queued.saturating_add(1),
            BoardTab::InProgress => self.in_progress = self.in_progress.saturating_add(1),
            BoardTab::Failed => self.failed = self.failed.saturating_add(1),
            BoardTab::Done => self.done = self.done.saturating_add(1),
            BoardTab::Cancelled => self.cancelled = self.cancelled.saturating_add(1),
        }
        self.total = self.total.saturating_add(1);
    }
}

/// One task row required by the pure board projection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardTask {
    /// Task id.
    pub id: TaskId,
    /// Parent goal task id when this task has a parent.
    pub parent_id: Option<TaskId>,
    /// Task title.
    pub title: String,
    /// Task description (empty when absent; included in literal text search).
    pub description: String,
    /// Persisted lifecycle status.
    pub status: TaskStatus,
    /// Task kind.
    pub kind: TaskKind,
    /// Task priority.
    pub priority: i32,
    /// Why the task needs human attention, if any.
    pub needs_attention_reason: Option<String>,
    /// Creation timestamp in Unix milliseconds (UTC).
    pub created_at_ms: i64,
    /// Last update timestamp in Unix milliseconds (UTC).
    pub updated_at_ms: i64,
    /// Persisted optimistic concurrency revision.
    pub revision: u64,
}

/// Pure board query filters.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BoardQuery {
    /// Optional placement-tab filter.
    pub tab: Option<BoardTab>,
    /// Optional root-status filter (empty means any status).
    pub status: Vec<TaskStatus>,
    /// Optional root-kind filter (empty means any kind).
    pub kind: Vec<TaskKind>,
    /// Optional root-priority exact-match filter.
    pub priority: Option<i32>,
    /// Optional raw search text (trimmed, case-insensitive, literal).
    pub q: Option<String>,
    /// Goal root ids whose children should be materialized.
    pub expanded: BTreeSet<TaskId>,
    /// Whether cancelled top-level cards are included.
    pub include_cancelled: bool,
}

/// Error returned when normalizing a board search query fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum BoardQueryError {
    /// The trimmed search query exceeds [`MAX_BOARD_SEARCH_CHARS`].
    #[error("board search query must be at most 200 characters")]
    SearchTooLong,
}

/// Normalizes a raw search query: trims whitespace, treats empty text as no filter, and enforces
/// the maximum length in Unicode scalar values.
///
/// # Errors
///
/// Returns [`BoardQueryError::SearchTooLong`] when the trimmed query exceeds
/// [`MAX_BOARD_SEARCH_CHARS`].
pub fn normalize_search_query(raw: &str) -> Result<Option<String>, BoardQueryError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > MAX_BOARD_SEARCH_CHARS {
        return Err(BoardQueryError::SearchTooLong);
    }
    Ok(Some(trimmed.to_owned()))
}

/// Snapshot metadata echoed onto the projection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoardSnapshotMeta {
    /// Owning project id.
    pub project_id: ProjectId,
    /// Snapshot revision (latest project stream event sequence at snapshot time).
    pub revision: u64,
    /// Stream sequence the snapshot reflects.
    pub as_of_seq: u64,
}

/// Child card summary nested under an expanded goal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardChild {
    /// Child task id.
    pub id: TaskId,
    /// Original parent link (may point at an intermediate node in a flattened legacy chain).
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
    pub needs_attention_reason: Option<String>,
    /// Child revision.
    pub revision: u64,
    /// Creation timestamp in Unix milliseconds (UTC).
    pub created_at_ms: i64,
    /// Last update timestamp in Unix milliseconds (UTC).
    pub updated_at_ms: i64,
}

/// Top-level board card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardCard {
    /// Root task id.
    pub id: TaskId,
    /// Root title.
    pub title: String,
    /// Root description (empty when absent).
    pub description: String,
    /// Root kind.
    pub kind: TaskKind,
    /// Root priority.
    pub priority: i32,
    /// Persisted root status.
    pub status: TaskStatus,
    /// Derived goal status from [`ParentGoalStatusRule::derive`] when this root has children.
    pub derived_status: Option<TaskStatus>,
    /// Placement tab actually used for board grouping and counts.
    pub tab: BoardTab,
    /// True when the root itself is blocked or has a non-empty attention reason.
    pub needs_attention: bool,
    /// Root attention reason, if any.
    pub needs_attention_reason: Option<String>,
    /// True when the root has at least one descendant.
    pub is_goal: bool,
    /// Total descendant count.
    pub child_count: u32,
    /// Descendants that are not `done`/`cancelled`.
    pub open_child_count: u32,
    /// Descendants that are `done`/`cancelled`.
    pub closed_child_count: u32,
    /// Descendants in `running` or `review`.
    pub active_child_count: u32,
    /// Descendants that are blocked or carry an attention reason.
    pub attention_child_count: u32,
    /// True when this card was expanded and its `children` list materialized.
    pub expanded: bool,
    /// Ordered visible children (empty when collapsed or not a goal).
    pub children: Vec<BoardChild>,
    /// Root revision.
    pub revision: u64,
    /// Creation timestamp in Unix milliseconds (UTC).
    pub created_at_ms: i64,
    /// Last update timestamp in Unix milliseconds (UTC).
    pub updated_at_ms: i64,
}

/// Pure board projection result (cards are filtered by `tab` but not yet paginated).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardProjection {
    /// Owning project id from the snapshot metadata.
    pub project_id: ProjectId,
    /// Snapshot revision echoed from metadata.
    pub revision: u64,
    /// Snapshot stream sequence echoed from metadata.
    pub as_of_seq: u64,
    /// Tab counts for the filtered snapshot (ignoring only the `tab` filter).
    pub tab_counts: BoardTabCounts,
    /// Total top-level cards across all tabs for the filtered snapshot.
    pub total_count: u32,
    /// Filtered cards in deterministic top-level order.
    pub cards: Vec<BoardCard>,
}

/// Keyset cursor position over `(created_at_ms, id)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoardCursor {
    /// Creation timestamp in Unix milliseconds.
    pub created_at_ms: i64,
    /// Tie-breaker task id.
    pub id: TaskId,
}

/// One page of top-level cards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardCardPage {
    /// Page items in deterministic order.
    pub items: Vec<BoardCard>,
    /// Next keyset cursor, present iff `has_more` is true.
    pub next_cursor: Option<BoardCursor>,
    /// True when more cards exist after this page.
    pub has_more: bool,
}

/// One page of goal children in ascending creation/id order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardChildPage {
    /// Page items in deterministic order.
    pub items: Vec<BoardChild>,
    /// Next keyset cursor, present iff `has_more` is true.
    pub next_cursor: Option<BoardCursor>,
    /// True when more children exist after this page.
    pub has_more: bool,
}

/// Returns true when a task needs human attention.
///
/// Terminal tasks (`done`, `cancelled`) never need attention; stale reasons or historical
/// attempt/signature counters on finished work must not resurface as active attention items.
#[must_use]
pub fn task_needs_attention(status: TaskStatus, reason: Option<&str>) -> bool {
    if matches!(status, TaskStatus::Done | TaskStatus::Cancelled) {
        return false;
    }
    status == TaskStatus::Blocked || reason.is_some_and(|value| !value.trim().is_empty())
}

/// Projects a project's task snapshot into the deterministic board read model.
///
/// The function is pure, order-independent for its input slice and tolerant of orphan or cyclic
/// parent references (see the module docs for the documented fallback). The caller is responsible
/// for enforcing the wire search length; [`normalize_search_query`] provides the shared rule.
#[allow(clippy::too_many_lines)]
#[must_use]
pub fn project_board(
    tasks: &[BoardTask],
    query: &BoardQuery,
    meta: BoardSnapshotMeta,
) -> BoardProjection {
    let normalized = normalize_tasks(tasks);
    let search = query
        .q
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_lowercase);

    let mut roots = Vec::new();
    let mut descendants: BTreeMap<TaskId, Vec<&BoardTask>> = BTreeMap::new();
    for task in normalized.values() {
        let root_id = resolve_root(task.id, &normalized);
        if root_id == task.id {
            roots.push(*task);
        } else {
            descendants.entry(root_id).or_default().push(*task);
        }
    }
    roots.sort_by(|left, right| {
        right
            .created_at_ms
            .cmp(&left.created_at_ms)
            .then_with(|| right.id.cmp(&left.id))
    });
    for children in descendants.values_mut() {
        children.sort_by(|left, right| {
            left.created_at_ms
                .cmp(&right.created_at_ms)
                .then_with(|| left.id.cmp(&right.id))
        });
    }

    let mut tab_counts = BoardTabCounts::default();
    let mut cards = Vec::new();

    for root in roots {
        let children = descendants.get(&root.id).map_or(&[][..], Vec::as_slice);
        let (tab, derived_status) = placement(root, children);

        if tab == BoardTab::Cancelled && !query.include_cancelled {
            continue;
        }
        if !query.status.is_empty() && !query.status.contains(&root.status) {
            continue;
        }
        if !query.kind.is_empty() && !query.kind.contains(&root.kind) {
            continue;
        }
        if query
            .priority
            .is_some_and(|priority| root.priority != priority)
        {
            continue;
        }

        let root_matches = search
            .as_deref()
            .is_none_or(|term| task_matches(root, term));
        let child_matches: Vec<bool> = match search.as_deref() {
            None => vec![true; children.len()],
            Some(term) => children
                .iter()
                .map(|child| task_matches(child, term))
                .collect(),
        };
        if !root_matches && !child_matches.iter().any(|matched| *matched) {
            continue;
        }

        tab_counts.increment(tab);
        if query.tab.is_some_and(|selected| selected != tab) {
            continue;
        }

        let mut open_child_count = 0_u32;
        let mut closed_child_count = 0_u32;
        let mut active_child_count = 0_u32;
        let mut attention_child_count = 0_u32;
        for child in children {
            if ParentGoalStatusRule::is_closed(child.status) {
                closed_child_count = closed_child_count.saturating_add(1);
            } else {
                open_child_count = open_child_count.saturating_add(1);
            }
            if is_active_status(child.status) {
                active_child_count = active_child_count.saturating_add(1);
            }
            if task_needs_attention(child.status, child.needs_attention_reason.as_deref()) {
                attention_child_count = attention_child_count.saturating_add(1);
            }
        }
        let child_count = u32::try_from(children.len()).unwrap_or(u32::MAX);

        let expanded = !children.is_empty() && query.expanded.contains(&root.id);
        let visible_children: Vec<BoardChild> = if expanded {
            children
                .iter()
                .zip(child_matches.iter())
                .filter(|(_, include)| root_matches || **include)
                .map(|(child, _)| child_view(child))
                .collect()
        } else {
            Vec::new()
        };

        cards.push(BoardCard {
            id: root.id,
            title: root.title.clone(),
            description: root.description.clone(),
            kind: root.kind,
            priority: root.priority,
            status: root.status,
            derived_status,
            tab,
            needs_attention: task_needs_attention(
                root.status,
                root.needs_attention_reason.as_deref(),
            ),
            needs_attention_reason: root.needs_attention_reason.clone(),
            is_goal: !children.is_empty(),
            child_count,
            open_child_count,
            closed_child_count,
            active_child_count,
            attention_child_count,
            expanded,
            children: visible_children,
            revision: root.revision,
            created_at_ms: root.created_at_ms,
            updated_at_ms: root.updated_at_ms,
        });
    }

    let total_count = tab_counts.total;
    BoardProjection {
        project_id: meta.project_id,
        revision: meta.revision,
        as_of_seq: meta.as_of_seq,
        tab_counts,
        total_count,
        cards,
    }
}

/// Paginates top-level cards in descending `(created_at_ms, id)` order using a keyset cursor.
///
/// `limit` is treated as at least 1; the wire handler validates `1..=200` before calling.
#[must_use]
pub fn paginate_cards(
    cards: Vec<BoardCard>,
    cursor: Option<BoardCursor>,
    limit: u32,
) -> BoardCardPage {
    let limit = usize::try_from(limit.max(1)).unwrap_or(usize::MAX);
    let mut filtered = cards.into_iter().filter(|card| {
        cursor.is_none_or(|cursor| {
            card.created_at_ms < cursor.created_at_ms
                || (card.created_at_ms == cursor.created_at_ms && card.id < cursor.id)
        })
    });
    let mut items = Vec::new();
    while items.len() < limit {
        let Some(card) = filtered.next() else {
            break;
        };
        items.push(card);
    }
    let has_more = filtered.next().is_some();
    let next_cursor = if has_more {
        items.last().map(|card| BoardCursor {
            created_at_ms: card.created_at_ms,
            id: card.id,
        })
    } else {
        None
    };
    BoardCardPage {
        items,
        next_cursor,
        has_more,
    }
}

/// Paginates children in ascending `(created_at_ms, id)` order using a keyset cursor.
///
/// `limit` is treated as at least 1; the wire handler validates `1..=200` before calling.
#[must_use]
pub fn paginate_children(
    children: Vec<BoardChild>,
    cursor: Option<BoardCursor>,
    limit: u32,
) -> BoardChildPage {
    let limit = usize::try_from(limit.max(1)).unwrap_or(usize::MAX);
    let mut filtered = children.into_iter().filter(|child| {
        cursor.is_none_or(|cursor| {
            child.created_at_ms > cursor.created_at_ms
                || (child.created_at_ms == cursor.created_at_ms && child.id > cursor.id)
        })
    });
    let mut items = Vec::new();
    while items.len() < limit {
        let Some(child) = filtered.next() else {
            break;
        };
        items.push(child);
    }
    let has_more = filtered.next().is_some();
    let next_cursor = if has_more {
        items.last().map(|child| BoardCursor {
            created_at_ms: child.created_at_ms,
            id: child.id,
        })
    } else {
        None
    };
    BoardChildPage {
        items,
        next_cursor,
        has_more,
    }
}

fn is_active_status(status: TaskStatus) -> bool {
    matches!(status, TaskStatus::Running | TaskStatus::Review)
}

fn placement(root: &BoardTask, children: &[&BoardTask]) -> (BoardTab, Option<TaskStatus>) {
    if children.is_empty() {
        return (BoardTab::from_status(root.status), None);
    }
    let statuses: Vec<TaskStatus> = children.iter().map(|child| child.status).collect();
    let derived = ParentGoalStatusRule::derive(&statuses).unwrap_or(TaskStatus::Backlog);
    let tab = if statuses.iter().any(|status| is_active_status(*status)) {
        BoardTab::InProgress
    } else if statuses.contains(&TaskStatus::Ready) {
        BoardTab::Queued
    } else if statuses.contains(&TaskStatus::Blocked) {
        BoardTab::Failed
    } else {
        BoardTab::from_status(derived)
    };
    (tab, Some(derived))
}

fn task_matches(task: &BoardTask, lower_term: &str) -> bool {
    task.title.to_lowercase().contains(lower_term)
        || task.description.to_lowercase().contains(lower_term)
}

fn child_view(task: &BoardTask) -> BoardChild {
    BoardChild {
        id: task.id,
        parent_id: task.parent_id,
        title: task.title.clone(),
        kind: task.kind,
        priority: task.priority,
        status: task.status,
        needs_attention: task_needs_attention(task.status, task.needs_attention_reason.as_deref()),
        needs_attention_reason: task.needs_attention_reason.clone(),
        revision: task.revision,
        created_at_ms: task.created_at_ms,
        updated_at_ms: task.updated_at_ms,
    }
}

type TaskTieKey<'a> = (
    TaskId,
    i64,
    &'a str,
    &'a str,
    TaskStatus,
    TaskKind,
    i32,
    Option<TaskId>,
    u64,
    &'a str,
);

fn task_tie_key(task: &BoardTask) -> TaskTieKey<'_> {
    (
        task.id,
        task.created_at_ms,
        task.title.as_str(),
        task.description.as_str(),
        task.status,
        task.kind,
        task.priority,
        task.parent_id,
        task.revision,
        task.needs_attention_reason.as_deref().unwrap_or(""),
    )
}

fn normalize_tasks(tasks: &[BoardTask]) -> BTreeMap<TaskId, &BoardTask> {
    let mut sorted: Vec<&BoardTask> = tasks.iter().collect();
    sorted.sort_by(|left, right| task_tie_key(left).cmp(&task_tie_key(right)));
    let mut map = BTreeMap::new();
    for task in sorted {
        map.entry(task.id).or_insert(task);
    }
    map
}

fn resolve_root(id: TaskId, by_id: &BTreeMap<TaskId, &BoardTask>) -> TaskId {
    let mut path = Vec::new();
    let mut seen = BTreeSet::new();
    let mut current = id;
    loop {
        path.push(current);
        seen.insert(current);
        let Some(task) = by_id.get(&current) else {
            return current;
        };
        match task.parent_id {
            None => return current,
            Some(parent) if parent == current => return current,
            Some(parent) => {
                if !by_id.contains_key(&parent) {
                    return current;
                }
                if seen.contains(&parent) {
                    let Some(start) = path.iter().position(|node| *node == parent) else {
                        return current;
                    };
                    return path[start..].iter().copied().min().unwrap_or(current);
                }
                current = parent;
            }
        }
    }
}

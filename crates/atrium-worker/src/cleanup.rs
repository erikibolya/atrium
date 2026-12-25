//! Bounded, symlink-safe cleanup of stale worker build artifacts (P9-05b hardening).
//!
//! Background: coding agents run `cargo`/`dotnet` etc. inside disposable per-run git worktrees
//! and leave large `target/` directories behind whenever a dirty worktree is preserved or a
//! process dies before cleanup, plus orphaned `tmp/executor/*` run directories. This module
//! strips only those conventional build-output directories:
//!
//! - startup/idle sweep: `<worktree_root>/{project}/task-{task}/run-*|preserved-run-*` -> remove
//!   only the direct `target/` child directory;
//! - idle sweep: `<tmp_root>/executor/*` -> remove orphaned run directories when no commands are
//!   active;
//! - post-command/run sweep: for preserved/orphaned run worktrees reported by worktree cleanup,
//!   remove only `target/`.
//!
//! Safety rules:
//! - every path component traversed is checked with `symlink_metadata`; symlinked roots,
//!   worktrees, targets or nested entries disqualify the candidate;
//! - paths are canonicalized and must stay under the configured root;
//! - paths registered as active run worktrees are skipped;
//! - a `target/` directory containing git-tracked files is skipped when the git check is
//!   available (the worker supplies this via `WorktreeService`);
//! - work is bounded by a maximum entry count per sweep; all failures are best-effort and
//!   reported in [`BuildCleanupReport`] (never abort the worker or a run).
//!
//! Source files, sibling worktree files and dirty worktree contents outside `target/` are
//! never touched.

use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub(crate) mod cargo;

/// Default maximum filesystem entries removed per cleanup sweep.
pub const DEFAULT_CLEANUP_MAX_ENTRIES: u64 = 200_000;
/// Directory prefix of per-run worktrees under `task-{task_id}/`.
const RUN_DIR_PREFIX: &str = "run-";
/// Directory prefix of quarantined dirty worktrees under `task-{task_id}/`.
const PRESERVED_RUN_DIR_PREFIX: &str = "preserved-run-";
/// Directory name of a Rust/Cargo-like build output directory inside a run worktree.
const TARGET_DIR_NAME: &str = "target";
/// Subdirectory of the worker tmp root holding executor run directories.
const EXECUTOR_DIR_NAME: &str = "executor";

/// Best-effort cleanup configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildCleanupConfig {
    /// Task worktree root (`<root>/{project}/task-{task}/run-*`).
    pub worktree_root: PathBuf,
    /// Worker tmp root (`<root>/executor/*`).
    pub tmp_root: PathBuf,
    /// When false, all cleanup helpers return an empty/disabled report.
    pub enabled: bool,
    /// Entry removal budget per sweep (also bounds each single target removal).
    pub max_entries: u64,
}

impl BuildCleanupConfig {
    /// Creates an enabled cleanup config with the default entry budget.
    #[must_use]
    pub fn new(worktree_root: impl Into<PathBuf>, tmp_root: impl Into<PathBuf>) -> Self {
        Self {
            worktree_root: worktree_root.into(),
            tmp_root: tmp_root.into(),
            enabled: true,
            max_entries: DEFAULT_CLEANUP_MAX_ENTRIES,
        }
    }

    /// Enables or disables cleanup.
    #[must_use]
    pub const fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Overrides the entry-removal budget (minimum 1).
    #[must_use]
    pub fn with_max_entries(mut self, max_entries: u64) -> Self {
        self.max_entries = max_entries.max(1);
        self
    }
}

/// Registry of worktree/target paths belonging to currently active commands in this process.
///
/// Startup/idle sweeps consult this registry and skip active paths, so a sweep can never delete
/// the `target/` directory of a running build. Entries are canonicalized when possible.
#[derive(Debug, Default)]
pub struct ActiveWorktrees {
    paths: Mutex<HashSet<PathBuf>>,
}

impl ActiveWorktrees {
    /// Creates an empty registry.
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Registers `path` as active and returns a guard that unregisters it on drop.
    #[must_use]
    pub fn register(self: &Arc<Self>, path: &Path) -> ActiveWorktreeGuard {
        let key = path_key(path);
        if let Ok(mut paths) = self.paths.lock() {
            let _ = paths.insert(key.clone());
        }
        ActiveWorktreeGuard {
            registry: Arc::clone(self),
            path: key,
        }
    }

    /// Registers an executor run directory as active (used by idle tmp sweeps).
    pub fn register_path(self: &Arc<Self>, path: &Path) {
        let key = path_key(path);
        if let Ok(mut paths) = self.paths.lock() {
            let _ = paths.insert(key);
        }
    }

    /// Removes `path` from the active set (idempotent).
    pub fn unregister(&self, path: &Path) {
        let key = path_key(path);
        if let Ok(mut paths) = self.paths.lock() {
            let _ = paths.remove(&key);
        }
    }

    /// True when `path` (canonical or canonicalized) is currently active.
    #[must_use]
    pub fn is_active(&self, path: &Path) -> bool {
        let key = path_key(path);
        self.paths.lock().is_ok_and(|paths| paths.contains(&key))
    }

    /// Snapshot of active path keys (canonical where possible).
    #[must_use]
    pub fn snapshot(&self) -> HashSet<PathBuf> {
        self.paths
            .lock()
            .map_or_else(|_| HashSet::new(), |paths| paths.clone())
    }
}

/// RAII guard returned by [`ActiveWorktrees::register`].
#[derive(Debug)]
pub struct ActiveWorktreeGuard {
    registry: Arc<ActiveWorktrees>,
    path: PathBuf,
}

impl ActiveWorktreeGuard {
    /// Releases the active registration early (for example when a run finishes cleanup).
    pub fn release(&self) {
        if let Ok(mut paths) = self.registry.paths.lock() {
            let _ = paths.remove(&self.path);
        }
    }
}

impl Drop for ActiveWorktreeGuard {
    fn drop(&mut self) {
        self.release();
    }
}

fn path_key(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Target cleanup status for one worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetCleanupStatus {
    /// `target/` was fully removed.
    Removed,
    /// No `target/` entry exists.
    Missing,
    /// The worktree or its `target/` is a symlink (never followed).
    SkippedSymlink,
    /// The worktree is registered as active in this process.
    SkippedActive,
    /// `target/` contains git-tracked files (source safety guard).
    SkippedTracked,
    /// Entry budget was exhausted before the directory could be fully removed.
    Truncated,
    /// Path shape escaped the root or was not a recognized run/preserved-run layout.
    SkippedUnsafe,
    /// Filesystem error (best-effort; logged by caller).
    Failed(String),
}

/// Result of cleaning one worktree `target/` directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetCleanup {
    /// Worktree path examined.
    pub worktree: PathBuf,
    /// `target/` path examined.
    pub target: PathBuf,
    /// Outcome status.
    pub status: TargetCleanupStatus,
    /// Removed filesystem entries counted against the budget.
    pub removed_entries: u64,
    /// Removed file bytes (approximate; excludes file-system metadata).
    pub bytes_freed: u64,
}

/// Aggregated best-effort cleanup report.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BuildCleanupReport {
    /// Validated subdirectories of disposable Cargo caches removed.
    pub removed_cargo_dirs: Vec<PathBuf>,
    /// Worktree targets fully removed.
    pub removed_targets: Vec<PathBuf>,
    /// Orphaned `tmp/executor/*` directories fully removed.
    pub removed_executor_dirs: Vec<PathBuf>,
    /// Active worktrees/executor dirs skipped.
    pub skipped_active: Vec<PathBuf>,
    /// `target/` directories skipped because they contain tracked files.
    pub skipped_tracked: Vec<PathBuf>,
    /// Symlinked or otherwise unsafe paths skipped.
    pub skipped_unsafe: Vec<PathBuf>,
    /// Best-effort failures `(path, error summary)`.
    pub failed: Vec<(PathBuf, String)>,
    /// Entries inspected, including refused candidates.
    pub inspected_entries: u64,
    /// Total filesystem entries removed.
    pub removed_entries: u64,
    /// Total file bytes freed.
    pub bytes_freed: u64,
    /// True when the entry budget stopped the sweep early.
    pub truncated: bool,
}

impl BuildCleanupReport {
    fn merge_target(&mut self, cleanup: TargetCleanup) {
        self.removed_entries = self.removed_entries.saturating_add(cleanup.removed_entries);
        self.bytes_freed = self.bytes_freed.saturating_add(cleanup.bytes_freed);
        match cleanup.status {
            TargetCleanupStatus::Removed => self.removed_targets.push(cleanup.worktree),
            TargetCleanupStatus::Missing => {}
            TargetCleanupStatus::SkippedSymlink | TargetCleanupStatus::SkippedUnsafe => {
                self.skipped_unsafe.push(cleanup.worktree);
            }
            TargetCleanupStatus::SkippedActive => self.skipped_active.push(cleanup.worktree),
            TargetCleanupStatus::SkippedTracked => self.skipped_tracked.push(cleanup.worktree),
            TargetCleanupStatus::Truncated => self.truncated = true,
            TargetCleanupStatus::Failed(message) => {
                self.failed.push((cleanup.worktree, message));
            }
        }
    }

    /// True when the report found nothing to remove and no failures.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.removed_targets.is_empty()
            && self.removed_cargo_dirs.is_empty()
            && self.removed_executor_dirs.is_empty()
            && self.skipped_active.is_empty()
            && self.skipped_tracked.is_empty()
            && self.skipped_unsafe.is_empty()
            && self.failed.is_empty()
    }
}

struct EntryBudget {
    sweep: cargo::Sweep,
    removed_entries: u64,
    bytes_freed: u64,
    exhausted: bool,
}

impl EntryBudget {
    fn new(max_entries: u64) -> Self {
        Self {
            sweep: cargo::Sweep::orphaned(max_entries),
            removed_entries: 0,
            bytes_freed: 0,
            exhausted: false,
        }
    }

    fn visit(&mut self) -> bool {
        if self.sweep.remaining == 0 {
            self.exhausted = true;
            return false;
        }
        self.sweep.remaining -= 1;
        true
    }
}

enum RemoveOutcome {
    Complete,
    Truncated,
    Unsafe,
}

/// Validate the entire candidate before deleting anything. Never charge for
/// files that merely passed inspection or a directory we failed to remove.
fn remove_tree_symlink_safe(
    path: &Path,
    budget: &mut EntryBudget,
) -> Result<RemoveOutcome, std::io::Error> {
    let before = budget.sweep.remaining;
    let bytes = match budget.sweep.scan(path, 0) {
        Ok(bytes) => bytes,
        Err(_) if budget.sweep.remaining == 0 => {
            budget.exhausted = true;
            return Ok(RemoveOutcome::Truncated);
        }
        Err(error) if error.kind() == ErrorKind::InvalidData => return Ok(RemoveOutcome::Unsafe),
        Err(error) => return Err(error),
    };
    if !cargo::directory(path) || path.canonicalize()? != path {
        return Ok(RemoveOutcome::Unsafe);
    }
    fs::remove_dir_all(path)?;
    budget.removed_entries += before - budget.sweep.remaining;
    budget.bytes_freed = budget.bytes_freed.saturating_add(bytes);
    Ok(RemoveOutcome::Complete)
}

/// Removes only the direct `target/` directory of one run/preserved-run worktree.
///
/// `tracked_check` returns `Some(true)` when `target/` contains git-tracked files (skip),
/// `Some(false)` when verified clean, or `None` when no git check is available.
#[must_use]
#[allow(clippy::too_many_lines)]
fn cleanup_worktree_target(
    worktree: &Path,
    active: &ActiveWorktrees,
    tracked_check: Option<bool>,
    budget: &mut EntryBudget,
) -> TargetCleanup {
    let target = worktree.join(TARGET_DIR_NAME);
    let base = TargetCleanup {
        worktree: worktree.to_path_buf(),
        target: target.clone(),
        status: TargetCleanupStatus::Missing,
        removed_entries: 0,
        bytes_freed: 0,
    };
    let worktree_meta = match fs::symlink_metadata(worktree) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return base,
        Err(error) => {
            return TargetCleanup {
                status: TargetCleanupStatus::Failed(error.to_string()),
                ..base
            };
        }
    };
    if cargo::is_link(&worktree_meta) {
        return TargetCleanup {
            status: TargetCleanupStatus::SkippedSymlink,
            ..base
        };
    }
    if !worktree_meta.is_dir() {
        return TargetCleanup {
            status: TargetCleanupStatus::SkippedUnsafe,
            ..base
        };
    }
    let canonical_worktree = match fs::canonicalize(worktree) {
        Ok(path) => path,
        Err(error) => {
            return TargetCleanup {
                status: TargetCleanupStatus::Failed(error.to_string()),
                ..base
            };
        }
    };
    if active.is_active(&canonical_worktree) || active.is_active(&target) {
        return TargetCleanup {
            status: TargetCleanupStatus::SkippedActive,
            ..base
        };
    }
    let target_meta = match fs::symlink_metadata(&target) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return base,
        Err(error) => {
            return TargetCleanup {
                status: TargetCleanupStatus::Failed(error.to_string()),
                ..base
            };
        }
    };
    if cargo::is_link(&target_meta) {
        return TargetCleanup {
            status: TargetCleanupStatus::SkippedSymlink,
            ..base
        };
    }
    if !target_meta.is_dir() {
        return TargetCleanup {
            status: TargetCleanupStatus::SkippedUnsafe,
            ..base
        };
    }
    let canonical_target = match fs::canonicalize(&target) {
        Ok(path) => path,
        Err(error) => {
            return TargetCleanup {
                status: TargetCleanupStatus::Failed(error.to_string()),
                ..base
            };
        }
    };
    if canonical_target == canonical_worktree
        || !canonical_target.starts_with(&canonical_worktree)
        || canonical_target.parent() != Some(canonical_worktree.as_path())
    {
        return TargetCleanup {
            status: TargetCleanupStatus::SkippedUnsafe,
            ..base
        };
    }
    if tracked_check == Some(true) {
        return TargetCleanup {
            status: TargetCleanupStatus::SkippedTracked,
            ..base
        };
    }
    let Ok(_locks) = cargo::lock_profiles(&canonical_target) else {
        return TargetCleanup {
            status: TargetCleanupStatus::SkippedActive,
            ..base
        };
    };
    let before_entries = budget.removed_entries;
    let before_bytes = budget.bytes_freed;
    match remove_tree_symlink_safe(&canonical_target, budget) {
        Ok(RemoveOutcome::Unsafe) => TargetCleanup {
            status: TargetCleanupStatus::SkippedUnsafe,
            ..base
        },
        Ok(RemoveOutcome::Complete) => TargetCleanup {
            status: TargetCleanupStatus::Removed,
            removed_entries: budget.removed_entries.saturating_sub(before_entries),
            bytes_freed: budget.bytes_freed.saturating_sub(before_bytes),
            ..base
        },
        Ok(RemoveOutcome::Truncated) => TargetCleanup {
            status: TargetCleanupStatus::Truncated,
            removed_entries: budget.removed_entries.saturating_sub(before_entries),
            bytes_freed: budget.bytes_freed.saturating_sub(before_bytes),
            ..base
        },
        Err(error) => TargetCleanup {
            status: TargetCleanupStatus::Failed(error.to_string()),
            removed_entries: budget.removed_entries.saturating_sub(before_entries),
            bytes_freed: budget.bytes_freed.saturating_sub(before_bytes),
            ..base
        },
    }
}

fn is_run_worktree_name(name: &str) -> bool {
    name.starts_with(RUN_DIR_PREFIX) || name.starts_with(PRESERVED_RUN_DIR_PREFIX)
}

fn read_real_dir(path: &Path) -> Result<Option<fs::ReadDir>, std::io::Error> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if cargo::is_link(&metadata) || !metadata.is_dir() {
        return Ok(None);
    }
    fs::read_dir(path).map(Some)
}

/// Cleans `target/` directories under all run/preserved-run task worktree trees.
///
/// Traversal is fixed-depth (`worktree_root/{project}/task-*/run-*|preserved-run-*`) and skips
/// symlinked components. `target_tracked` is consulted per worktree; `Some(true)` skips the
/// target to protect tracked source files.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn cleanup_stale_worktree_targets(
    worktree_root: &Path,
    active: &ActiveWorktrees,
    target_tracked: &dyn Fn(&Path) -> Option<bool>,
    max_entries: u64,
) -> BuildCleanupReport {
    let mut report = BuildCleanupReport::default();
    let mut budget = EntryBudget::new(max_entries);
    let Ok(canonical_root) = fs::canonicalize(worktree_root) else {
        return report;
    };
    if !canonical_root.is_dir() {
        return report;
    }
    let Ok(root_meta) = fs::symlink_metadata(worktree_root) else {
        return report;
    };
    if cargo::is_link(&root_meta) {
        report.skipped_unsafe.push(worktree_root.to_path_buf());
        return report;
    }
    let projects = match fs::read_dir(&canonical_root) {
        Ok(entries) => entries,
        Err(error) => {
            report
                .failed
                .push((canonical_root, format!("read worktree root: {error}")));
            return report;
        }
    };
    for project_entry in projects {
        if !budget.visit() {
            report.truncated = true;
            break;
        }
        let Ok(project_entry) = project_entry else {
            continue;
        };
        let project_path = project_entry.path();
        let Ok(Some(task_dirs)) = read_real_dir(&project_path) else {
            continue;
        };
        let Ok(canonical_project) = fs::canonicalize(&project_path) else {
            continue;
        };
        if !canonical_project.starts_with(&canonical_root)
            || canonical_project.parent() != Some(canonical_root.as_path())
        {
            report.skipped_unsafe.push(project_path);
            continue;
        }
        for task_entry in task_dirs {
            if !budget.visit() {
                report.truncated = true;
                break;
            }
            let Ok(task_entry) = task_entry else {
                continue;
            };
            let task_path = task_entry.path();
            let Some(name) = task_path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if !name.starts_with("task-") {
                continue;
            }
            let Ok(Some(worktrees)) = read_real_dir(&task_path) else {
                continue;
            };
            let Ok(canonical_task) = fs::canonicalize(&task_path) else {
                continue;
            };
            if !canonical_task.starts_with(&canonical_project)
                || canonical_task.parent() != Some(canonical_project.as_path())
            {
                report.skipped_unsafe.push(task_path);
                continue;
            }
            for worktree_entry in worktrees {
                if !budget.visit() {
                    report.truncated = true;
                    break;
                }
                let Ok(worktree_entry) = worktree_entry else {
                    continue;
                };
                let worktree_path = worktree_entry.path();
                let Some(name) = worktree_path.file_name().and_then(|name| name.to_str()) else {
                    continue;
                };
                if !is_run_worktree_name(name) {
                    continue;
                }
                let Ok(metadata) = fs::symlink_metadata(&worktree_path) else {
                    continue;
                };
                if cargo::is_link(&metadata) {
                    report.skipped_unsafe.push(worktree_path);
                    continue;
                }
                if !metadata.is_dir() {
                    continue;
                }
                let Ok(canonical_worktree) = fs::canonicalize(&worktree_path) else {
                    continue;
                };
                if !canonical_worktree.starts_with(&canonical_task)
                    || canonical_worktree.parent() != Some(canonical_task.as_path())
                {
                    report.skipped_unsafe.push(worktree_path);
                    continue;
                }
                if !canonical_worktree.join(TARGET_DIR_NAME).exists() {
                    continue;
                }
                let tracked = target_tracked(&canonical_worktree);
                let cleanup =
                    cleanup_worktree_target(&canonical_worktree, active, tracked, &mut budget);
                report.merge_target(cleanup);
                if budget.exhausted {
                    report.truncated = true;
                }
            }
        }
    }
    report.inspected_entries = max_entries - budget.sweep.remaining;
    report
}

/// Cleans orphaned `tmp/executor/*` run directories. Call only when no commands are active
/// (startup or idle between commands); active paths registered in `active` are always skipped.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn cleanup_orphaned_executor_dirs(
    tmp_root: &Path,
    active: &ActiveWorktrees,
    max_entries: u64,
) -> BuildCleanupReport {
    let mut report = BuildCleanupReport::default();
    let mut budget = EntryBudget::new(max_entries);
    let Ok(canonical_tmp) = fs::canonicalize(tmp_root) else {
        return report;
    };
    if !canonical_tmp.is_dir() {
        return report;
    }
    let Ok(tmp_meta) = fs::symlink_metadata(tmp_root) else {
        return report;
    };
    if cargo::is_link(&tmp_meta) {
        report.skipped_unsafe.push(tmp_root.to_path_buf());
        return report;
    }
    let executor_dir = canonical_tmp.join(EXECUTOR_DIR_NAME);
    let executor_meta = match fs::symlink_metadata(&executor_dir) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return report,
        Err(error) => {
            report
                .failed
                .push((executor_dir, format!("inspect executor tmp: {error}")));
            return report;
        }
    };
    if cargo::is_link(&executor_meta) {
        report.skipped_unsafe.push(executor_dir);
        return report;
    }
    if !executor_meta.is_dir() {
        return report;
    }
    let entries = match fs::read_dir(&executor_dir) {
        Ok(entries) => entries,
        Err(error) => {
            report
                .failed
                .push((executor_dir, format!("read executor tmp: {error}")));
            return report;
        }
    };
    for entry in entries {
        if !budget.visit() {
            report.truncated = true;
            break;
        }
        let Ok(entry) = entry else {
            continue;
        };
        if !entry.file_name().to_str().is_some_and(|name| {
            ["agent-", "reviewer-", "review_diagnosis-"]
                .iter()
                .any(|prefix| {
                    name.strip_prefix(prefix).is_some_and(|id| {
                        id.starts_with("run-")
                            || id == "unknown-run"
                            || atrium_contracts::ids::RunId::parse(id).is_ok()
                    })
                })
        }) {
            continue;
        }
        let path = entry.path();
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if cargo::is_link(&metadata) {
            report.skipped_unsafe.push(path);
            continue;
        }
        if !metadata.is_dir() {
            continue;
        }
        let Ok(canonical) = fs::canonicalize(&path) else {
            continue;
        };
        if !canonical.starts_with(&executor_dir)
            || canonical.parent() != Some(executor_dir.as_path())
        {
            report.skipped_unsafe.push(path);
            continue;
        }
        if active.is_active(&canonical) {
            report.skipped_active.push(path);
            continue;
        }
        let before_entries = budget.removed_entries;
        let before_bytes = budget.bytes_freed;
        match remove_tree_symlink_safe(&canonical, &mut budget) {
            Ok(RemoveOutcome::Unsafe) => report.skipped_unsafe.push(path),
            Ok(RemoveOutcome::Complete) => {
                report.removed_executor_dirs.push(path);
                report.removed_entries = report
                    .removed_entries
                    .saturating_add(budget.removed_entries.saturating_sub(before_entries));
                report.bytes_freed = report
                    .bytes_freed
                    .saturating_add(budget.bytes_freed.saturating_sub(before_bytes));
            }
            Ok(RemoveOutcome::Truncated) => {
                report.truncated = true;
                report.removed_entries = report
                    .removed_entries
                    .saturating_add(budget.removed_entries.saturating_sub(before_entries));
                report.bytes_freed = report
                    .bytes_freed
                    .saturating_add(budget.bytes_freed.saturating_sub(before_bytes));
            }
            Err(error) => {
                report.failed.push((path, error.to_string()));
            }
        }
    }
    report.inspected_entries = max_entries - budget.sweep.remaining;
    report
}

/// Runs the startup/idle sweep: stale run/preserved-run `target/` dirs plus orphaned executor
/// tmp dirs. Disabled configs return an empty report.
#[must_use]
pub fn cleanup_stale_build_artifacts(
    config: &BuildCleanupConfig,
    active: &ActiveWorktrees,
    target_tracked: &dyn Fn(&Path) -> Option<bool>,
) -> BuildCleanupReport {
    if !config.enabled {
        return BuildCleanupReport::default();
    }
    let mut report = cleanup_stale_worktree_targets(
        &config.worktree_root,
        active,
        target_tracked,
        config.max_entries,
    );
    let remaining = config.max_entries.saturating_sub(report.inspected_entries);
    if remaining == 0 {
        report.truncated = true;
        return report;
    }
    let tmp_report = cleanup_orphaned_executor_dirs(&config.tmp_root, active, remaining);
    report.inspected_entries += tmp_report.inspected_entries;
    report.removed_executor_dirs = tmp_report.removed_executor_dirs;
    report.skipped_active.extend(tmp_report.skipped_active);
    report.skipped_tracked.extend(tmp_report.skipped_tracked);
    report.skipped_unsafe.extend(tmp_report.skipped_unsafe);
    report.failed.extend(tmp_report.failed);
    report.removed_entries = report
        .removed_entries
        .saturating_add(tmp_report.removed_entries);
    report.bytes_freed = report.bytes_freed.saturating_add(tmp_report.bytes_freed);
    report.truncated |= tmp_report.truncated;
    report
}

/// Cleans the `target/` directory of a preserved/orphaned run worktree after a command finishes.
///
/// Only paths with the exact `<worktree_root>/{project}/task-*/run-*|preserved-run-*` layout
/// under `worktree_root` are accepted; anything else is skipped. `target_tracked` is the same
/// git-tracked safety check used by the sweep.
#[must_use]
pub fn cleanup_preserved_worktree_target(
    worktree_root: &Path,
    worktree: &Path,
    active: &ActiveWorktrees,
    target_tracked: &dyn Fn(&Path) -> Option<bool>,
    max_entries: u64,
) -> TargetCleanup {
    let skipped = TargetCleanup {
        worktree: worktree.to_path_buf(),
        target: worktree.join(TARGET_DIR_NAME),
        status: TargetCleanupStatus::SkippedUnsafe,
        removed_entries: 0,
        bytes_freed: 0,
    };
    let Ok(canonical_root) = fs::canonicalize(worktree_root) else {
        return skipped;
    };
    let Ok(canonical_worktree) = fs::canonicalize(worktree) else {
        return TargetCleanup {
            status: TargetCleanupStatus::Missing,
            ..skipped
        };
    };
    if !canonical_worktree.starts_with(&canonical_root)
        || !cargo::directory(worktree_root)
        || !worktree.ancestors().take(4).all(cargo::directory)
    {
        return skipped;
    }
    let Ok(relative) = canonical_worktree.strip_prefix(&canonical_root) else {
        return skipped;
    };
    let components: Vec<_> = relative.components().collect();
    if components.len() != 3 {
        return skipped;
    }
    let Some(project) = components[0].as_os_str().to_str() else {
        return skipped;
    };
    let Some(task) = components[1].as_os_str().to_str() else {
        return skipped;
    };
    let Some(run) = components[2].as_os_str().to_str() else {
        return skipped;
    };
    if project.is_empty() || !task.starts_with("task-") || !is_run_worktree_name(run) {
        return skipped;
    }
    let tracked = target_tracked(&canonical_worktree);
    let mut budget = EntryBudget::new(max_entries);
    let mut cleanup = cleanup_worktree_target(&canonical_worktree, active, tracked, &mut budget);
    cleanup.worktree = worktree.to_path_buf();
    cleanup
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);

    fn temp_root(label: &str) -> PathBuf {
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let root = std::env::temp_dir().join(format!(
            "atrium-cleanup-{label}-{}-{id}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("create temp root");
        fs::canonicalize(&root).expect("canonical temp root")
    }

    fn make_worktree(root: &Path, relative: &str) -> PathBuf {
        let worktree = root.join(relative);
        fs::create_dir_all(worktree.join("src")).expect("create src");
        fs::write(worktree.join("src/lib.rs"), "pub fn x() {}\n").expect("write source");
        fs::write(worktree.join("dirty.txt"), "keep me\n").expect("write dirty");
        fs::create_dir_all(worktree.join("target/debug/deps")).expect("create target");
        fs::write(worktree.join("target/debug/deps/lib.rlib"), vec![7_u8; 128])
            .expect("write target file");
        worktree
    }

    #[test]
    fn startup_sweep_removes_only_targets_in_run_and_preserved_run_trees() {
        let root = temp_root("sweep");
        let worktrees = root.join("worktrees");
        let tmp = root.join("tmp");
        let run = make_worktree(&worktrees, "project-1/task-T1/run-1");
        let preserved = make_worktree(&worktrees, "project-1/task-T1/preserved-run-run-1");
        let unrelated = make_worktree(&worktrees, "project-1/task-T1/other-1");
        let nested = worktrees.join("project-1/task-T1/run-1/nested-target/target");
        fs::create_dir_all(&nested).expect("nested target");

        let report = cleanup_stale_build_artifacts(
            &BuildCleanupConfig::new(&worktrees, &tmp),
            &ActiveWorktrees::new(),
            &|_| Some(false),
        );
        assert!(!report.truncated, "{report:?}");
        assert!(report.failed.is_empty(), "{report:?}");
        assert_eq!(report.removed_targets.len(), 2);
        assert!(!run.join("target").exists());
        assert!(!preserved.join("target").exists());
        assert!(run.join("src/lib.rs").is_file());
        assert!(run.join("dirty.txt").is_file());
        assert!(preserved.join("dirty.txt").is_file());
        assert!(unrelated.join("target").is_dir(), "non run tree untouched");
        assert!(nested.is_dir(), "only direct target/ is removed");
        assert!(report.bytes_freed >= 256);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn sweep_skips_active_tracked_symlinked_and_outside_paths() {
        let root = temp_root("safety");
        let worktrees = root.join("worktrees");
        let tmp = root.join("tmp");
        let active_wt = make_worktree(&worktrees, "project-1/task-T1/run-active");
        let tracked_wt = make_worktree(&worktrees, "project-1/task-T1/run-tracked");
        let linked_wt = make_worktree(&worktrees, "project-1/task-T1/run-link");
        let outside = root.join("outside");
        fs::create_dir_all(outside.join("target")).expect("outside target");
        fs::write(outside.join("target/keep.bin"), "outside").expect("outside file");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, worktrees.join("project-1/task-T1/run-escape"))
                .expect("symlink worktree");
            std::os::unix::fs::symlink(outside.join("target"), linked_wt.join("target-link"))
                .expect("symlink inside");
        }
        // Replace the real target with a symlink to the outside target.
        fs::remove_dir_all(linked_wt.join("target")).expect("remove local target");
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.join("target"), linked_wt.join("target"))
            .expect("symlink target");

        let active = ActiveWorktrees::new();
        let _guard = active.register(&active_wt);
        let report = cleanup_stale_build_artifacts(
            &BuildCleanupConfig::new(&worktrees, &tmp),
            &active,
            &|path| Some(path == tracked_wt.as_path()),
        );
        assert!(active_wt.join("target").is_dir(), "active target preserved");
        assert!(
            tracked_wt.join("target").is_dir(),
            "tracked target preserved"
        );
        assert!(report.skipped_active.contains(&active_wt));
        assert!(report.skipped_tracked.contains(&tracked_wt));
        #[cfg(unix)]
        {
            assert!(linked_wt.join("target").is_symlink());
            assert!(outside.join("target/keep.bin").is_file());
            assert_ne!(report.skipped_unsafe.len(), 0);
        }
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn executor_tmp_cleanup_removes_only_when_inactive_and_respects_budget() {
        let root = temp_root("executor");
        let tmp = root.join("tmp");
        let executor = tmp.join("executor");
        let stale = executor.join("agent-run-1");
        let another = executor.join("reviewer-run-2");
        let active_dir = executor.join("agent-run-active");
        for dir in [&stale, &another, &active_dir] {
            fs::create_dir_all(dir.join("nested")).expect("mkdir");
            fs::write(dir.join("nested/file.txt"), "data").expect("write");
        }
        let active = ActiveWorktrees::new();
        active.register_path(&active_dir);
        let report = cleanup_orphaned_executor_dirs(&tmp, &active, 100);
        assert!(!stale.exists());
        assert!(!another.exists());
        assert!(active_dir.is_dir());
        assert_eq!(report.removed_executor_dirs.len(), 2);
        assert!(report.skipped_active.contains(&active_dir));

        let bounded = executor.join("agent-run-3");
        fs::create_dir_all(bounded.join("a/b")).expect("mkdir bounded");
        fs::write(bounded.join("a/b/file"), "data").expect("write bounded");
        let report = cleanup_orphaned_executor_dirs(&tmp, &active, 2);
        assert!(report.truncated, "budget must bound the sweep");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn refuses_sensitive_or_linked_content_before_removing_any_part_of_a_target() {
        let root = temp_root("protected");
        let worktrees = root.join("worktrees");
        let tmp = root.join("tmp");
        let outside = root.join("original");
        fs::write(&outside, "keep").unwrap();
        let mut files = vec![];
        for name in [
            "manual.rs",
            ".env.local",
            "auth.json",
            "PG_VERSION",
            "data.db",
            "store.sqlite-wal",
            "credentials.toml",
            "user.pem",
            "notes.ps1",
            "hardlink",
        ] {
            let run = make_worktree(&worktrees, &format!("project/task-one/run-{name}"));
            let path = run.join("target/debug/deps").join(name);
            if name == "hardlink" {
                fs::hard_link(&outside, &path).unwrap();
            } else {
                fs::write(&path, "keep").unwrap();
            }
            files.push(path);
        }
        let manual = tmp.join("executor/manual");
        fs::create_dir_all(&manual).unwrap();
        fs::write(manual.join("output.bin"), "keep").unwrap();
        let report = cleanup_stale_build_artifacts(
            &BuildCleanupConfig::new(&worktrees, &tmp),
            &ActiveWorktrees::new(),
            &|_| Some(false),
        );
        assert_eq!(report.removed_entries, 0, "{report:?}");
        assert_eq!(report.bytes_freed, 0);
        assert!(manual.join("output.bin").is_file());
        for file in files {
            assert_eq!(fs::read(&file).unwrap(), b"keep");
            assert!(file.with_file_name("lib.rlib").is_file());
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn small_budget_and_locked_profiles_leave_the_entire_target_intact() {
        let root = temp_root("budget");
        let run = make_worktree(&root, "project/task-one/run-first");
        let active = ActiveWorktrees::new();
        let cleanup =
            |max| cleanup_preserved_worktree_target(&root, &run, &active, &|_| Some(false), max);
        assert_eq!(cleanup(2).status, TargetCleanupStatus::Truncated);
        assert!(run.join("target/debug/deps/lib.rlib").exists());
        let lock = fs::File::create(run.join("target/debug/.cargo-build-lock")).unwrap();
        lock.lock().unwrap();
        assert_eq!(cleanup(100).status, TargetCleanupStatus::SkippedActive);
        drop(lock);
        assert_eq!(cleanup(100).bytes_freed, 128);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn preserved_single_target_cleanup_requires_run_layout() {
        let root = temp_root("preserved");
        let worktrees = root.join("worktrees");
        let preserved = make_worktree(&worktrees, "project-1/task-T1/preserved-run-run-1");
        let outside = make_worktree(&root, "worktrees-outside/project-1/task-T1/run-1");
        let active = ActiveWorktrees::new();
        let cleanup = cleanup_preserved_worktree_target(
            &worktrees,
            &preserved,
            &active,
            &|_| Some(false),
            100,
        );
        assert_eq!(cleanup.status, TargetCleanupStatus::Removed, "{cleanup:?}");
        assert!(!preserved.join("target").exists());
        assert!(preserved.join("dirty.txt").is_file());

        let skipped =
            cleanup_preserved_worktree_target(&worktrees, &outside, &active, &|_| Some(false), 100);
        assert_eq!(skipped.status, TargetCleanupStatus::SkippedUnsafe);
        assert!(outside.join("target").is_dir());

        let disabled = cleanup_stale_build_artifacts(
            &BuildCleanupConfig::new(&worktrees, root.join("tmp")).with_enabled(false),
            &active,
            &|_| Some(false),
        );
        assert!(disabled.is_empty());
        let _ = fs::remove_dir_all(root);
    }
}

//! Path containment, safe directory creation and Windows-compatible git path arguments.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::worktree::error::WorktreeError;

// Git for Windows 2.37 passes <worktree>/.git to child processes during
// both add and remove. Its GIT_DIR limit applies even with core.longpaths.
const WINDOWS_WORKTREE_BYTES: usize = 215;

/// Select the same leaf for preparation, verification, release and cleanup.
/// The caller has validated the identifiers and the task directory layout.
pub(crate) fn run_path(task: &Path, run_id: &str) -> Result<PathBuf, WorktreeError> {
    let path = task.join(format!("run-{run_id}"));
    if !cfg!(windows) || git_path_arg(&path).len() <= WINDOWS_WORKTREE_BYTES {
        return Ok(path);
    }

    // Keep every UUID bit in a case-insensitive alphabet. An opaque run ID
    // must start with an alphanumeric character, so it cannot alias this form.
    if let Ok(id) = atrium_contracts::ids::RunId::parse(run_id) {
        let mut value = id.as_uuid().as_u128();
        let mut digits = Vec::with_capacity(25);
        while value != 0 {
            let digit = u32::try_from(value % 36).expect("base-36 remainder fits u32");
            digits.push(char::from_digit(digit, 36).expect("base-36 digit"));
            value /= 36;
        }
        let suffix: String = digits.into_iter().rev().collect();
        let compact = task.join(format!("run-_{suffix}"));
        if git_path_arg(&compact).len() <= WINDOWS_WORKTREE_BYTES {
            return Ok(compact);
        }
    }
    Err(WorktreeError::InvalidConfig(format!(
        "Git for Windows needs a shorter worktree root (maximum {WINDOWS_WORKTREE_BYTES} bytes including the run directory)"
    )))
}

/// Canonicalizes an existing absolute root directory.
pub(crate) fn canonical_root(path: &Path, label: &str) -> Result<PathBuf, WorktreeError> {
    if !path.is_absolute() {
        return Err(WorktreeError::InvalidConfig(format!(
            "{label} must be an absolute path: {}",
            path.display()
        )));
    }
    let canonical = fs::canonicalize(path).map_err(|error| {
        WorktreeError::InvalidConfig(format!(
            "{label} is unavailable: {} ({error})",
            path.display()
        ))
    })?;
    if !canonical.is_dir() {
        return Err(WorktreeError::InvalidConfig(format!(
            "{label} is not a directory: {}",
            path.display()
        )));
    }
    Ok(canonical)
}

/// Creates (if needed) and canonicalizes `root/a/b/...`, rejecting symlink components and
/// non-directory components.
pub(crate) fn ensure_safe_dir(root: &Path, components: &[&str]) -> Result<PathBuf, WorktreeError> {
    let mut current = root.to_path_buf();
    for component in components {
        validate_safe_component(component)?;
        let candidate = current.join(component);
        match fs::symlink_metadata(&candidate) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() {
                    return Err(WorktreeError::PathEscape(candidate));
                }
                if !metadata.is_dir() {
                    return Err(WorktreeError::PathOccupied(candidate));
                }
                let canonical =
                    fs::canonicalize(&candidate).map_err(|error| WorktreeError::Io {
                        operation: "canonicalize directory",
                        message: error.to_string(),
                    })?;
                if !canonical.starts_with(root) {
                    return Err(WorktreeError::PathEscape(candidate));
                }
                current = canonical;
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {
                fs::create_dir(&candidate).map_err(|create_error| WorktreeError::Io {
                    operation: "create directory",
                    message: create_error.to_string(),
                })?;
                let canonical =
                    fs::canonicalize(&candidate).map_err(|error| WorktreeError::Io {
                        operation: "canonicalize directory",
                        message: error.to_string(),
                    })?;
                if !canonical.starts_with(root) {
                    return Err(WorktreeError::PathEscape(candidate));
                }
                current = canonical;
            }
            Err(error) => {
                return Err(WorktreeError::Io {
                    operation: "inspect directory",
                    message: error.to_string(),
                });
            }
        }
    }
    Ok(current)
}

fn validate_safe_component(component: &str) -> Result<(), WorktreeError> {
    if component.is_empty()
        || component == "."
        || component == ".."
        || component.contains('/')
        || component.contains('\\')
        || component.contains('\0')
    {
        return Err(WorktreeError::InvalidConfig(format!(
            "unsafe path component: {component:?}"
        )));
    }
    Ok(())
}

/// Canonicalizes an existing directory and requires it to remain inside `root`.
///
/// The final component must not be a symlink. Missing paths yield [`WorktreeError::WorktreeMissing`]
/// and non-directories yield [`WorktreeError::NotWorktree`].
pub(crate) fn canonical_contained_dir(path: &Path, root: &Path) -> Result<PathBuf, WorktreeError> {
    if !path.is_absolute() {
        return Err(WorktreeError::PathEscape(path.to_path_buf()));
    }
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Err(WorktreeError::WorktreeMissing(path.to_path_buf()));
        }
        Err(error) => {
            return Err(WorktreeError::Io {
                operation: "inspect path",
                message: error.to_string(),
            });
        }
    };
    if metadata.file_type().is_symlink() {
        return Err(WorktreeError::PathEscape(path.to_path_buf()));
    }
    if !metadata.is_dir() {
        return Err(WorktreeError::NotWorktree(path.to_path_buf()));
    }
    let canonical = fs::canonicalize(path).map_err(|error| WorktreeError::Io {
        operation: "canonicalize path",
        message: error.to_string(),
    })?;
    if !canonical.starts_with(root) {
        return Err(WorktreeError::PathEscape(path.to_path_buf()));
    }
    Ok(canonical)
}

/// Formats a path for a git argv value, stripping Windows verbatim prefixes that git rejects.
pub(crate) fn git_path_arg(path: &Path) -> String {
    #[cfg(windows)]
    {
        let raw = path.to_string_lossy();
        if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
            format!(r"\\{rest}")
        } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
            rest.to_owned()
        } else {
            raw.into_owned()
        }
    }
    #[cfg(not(windows))]
    {
        path.to_string_lossy().into_owned()
    }
}

/// Returns the creation/modification timestamp of a worktree's `.git` link file (or directory).
pub(crate) fn worktree_timestamp(worktree_path: &Path) -> Option<std::time::SystemTime> {
    let link = worktree_path.join(".git");
    for candidate in [link, worktree_path.to_path_buf()] {
        if let Ok(metadata) = fs::metadata(&candidate)
            && let Ok(modified) = metadata.modified()
        {
            return Some(modified);
        }
    }
    None
}

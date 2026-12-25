//! Fresh per-render sandbox workspace layout and safe cleanup.
//!
//! The workspace root contains three deterministic subdirectories relative to the adapter's
//! working directory:
//!
//! - `source/` — the sanitized, read-only source snapshot (request `project.source_dir` is
//!   interpreted inside this directory);
//! - `out/` — the fresh writable output directory (request `output_dir`, default `"out"`);
//! - isolated `home/`, `tmp/`, `xdg/`, `cache/` scratch directories for child processes.
//!
//! Sandbox bind mounts preserve the same relative layout at `/work` so adapters resolve
//! `source/<source_dir>` and `<output_dir>` identically in bubblewrap, Docker and process modes.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use atrium_contracts::renderer::{DEFAULT_RENDER_OUTPUT_DIR, RENDERER_WORKSPACE_SOURCE_DIR};

static WORKSPACE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// Workspace preparation error (fixed, secret-free messages; never includes host paths).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WorkspaceError {
    /// The configured render root is missing or not a directory.
    #[error("render workspace root is unavailable")]
    RootUnavailable,
    /// Creating the workspace layout failed.
    #[error("failed to create render workspace")]
    CreateFailed,
    /// A workspace path escaped the configured root.
    #[error("render workspace path escaped the configured root")]
    Escape,
}

/// Fresh render workspace owning `source/`, `out/` and isolated scratch directories.
#[derive(Debug)]
pub struct RenderWorkspace {
    root: PathBuf,
    source: PathBuf,
    output: PathBuf,
    cleanup_on_drop: bool,
}

impl RenderWorkspace {
    /// Creates a fresh unique workspace under `root` (which must already exist).
    ///
    /// # Errors
    ///
    /// Returns [`WorkspaceError`] when the root is missing or the layout cannot be created inside
    /// the canonical root.
    pub fn create(root: &Path) -> Result<Self, WorkspaceError> {
        if !root.is_dir() {
            return Err(WorkspaceError::RootUnavailable);
        }
        let canonical_root = fs::canonicalize(root).map_err(|_| WorkspaceError::RootUnavailable)?;
        let sequence = WORKSPACE_SEQUENCE.fetch_add(1, Ordering::SeqCst);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let name = format!("render-{}-{sequence}-{nanos}", std::process::id());
        let dir = canonical_root.join(name);
        fs::create_dir(&dir).map_err(|_| WorkspaceError::CreateFailed)?;
        let canonical_dir = fs::canonicalize(&dir).map_err(|_| WorkspaceError::CreateFailed)?;
        if !canonical_dir.starts_with(&canonical_root) || canonical_dir == canonical_root {
            let _ = remove_dir_force(&dir);
            return Err(WorkspaceError::Escape);
        }
        let layout = Layout::new(&canonical_dir);
        for path in layout.all_dirs() {
            fs::create_dir_all(path).map_err(|_| WorkspaceError::CreateFailed)?;
            let canonical = fs::canonicalize(path).map_err(|_| WorkspaceError::CreateFailed)?;
            if !canonical.starts_with(&canonical_dir) {
                let _ = remove_dir_force(&canonical_dir);
                return Err(WorkspaceError::Escape);
            }
        }
        Ok(Self {
            source: layout.source,
            output: layout.output,
            root: canonical_dir,
            cleanup_on_drop: true,
        })
    }

    /// Workspace root directory (adapter cwd in every sandbox mode).
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Read-only source snapshot directory (`<root>/source`).
    #[must_use]
    pub fn source_dir(&self) -> &Path {
        &self.source
    }

    /// Fresh writable output directory (`<root>/out`).
    #[must_use]
    pub fn output_dir(&self) -> &Path {
        &self.output
    }

    /// Isolated HOME directory.
    #[must_use]
    pub fn home_dir(&self) -> PathBuf {
        self.root.join("home")
    }

    /// Isolated temp directory.
    #[must_use]
    pub fn tmp_dir(&self) -> PathBuf {
        self.root.join("tmp")
    }

    /// Isolated cache scratch directory.
    #[must_use]
    pub fn cache_dir(&self) -> PathBuf {
        self.root.join("cache")
    }

    /// Isolated XDG base directory.
    #[must_use]
    pub fn xdg_dir(&self) -> PathBuf {
        self.root.join("xdg")
    }

    /// Default relative output directory name.
    #[must_use]
    pub const fn default_output_relative() -> &'static str {
        DEFAULT_RENDER_OUTPUT_DIR
    }

    /// Source relative directory name.
    #[must_use]
    pub const fn source_relative() -> &'static str {
        RENDERER_WORKSPACE_SOURCE_DIR
    }

    /// Disables automatic cleanup on drop (callers taking ownership of files).
    pub fn keep(&mut self) {
        self.cleanup_on_drop = false;
    }

    /// Explicitly removes the workspace (clearing read-only snapshot permissions first).
    pub fn cleanup(&mut self) {
        if self.cleanup_on_drop {
            let _ = remove_dir_force(&self.root);
            self.cleanup_on_drop = false;
        }
    }
}

impl Drop for RenderWorkspace {
    fn drop(&mut self) {
        if self.cleanup_on_drop {
            let _ = remove_dir_force(&self.root);
        }
    }
}

struct Layout {
    source: PathBuf,
    output: PathBuf,
    all: Vec<PathBuf>,
}

impl Layout {
    fn new(root: &Path) -> Self {
        let source = root.join("source");
        let output = root.join(DEFAULT_RENDER_OUTPUT_DIR);
        let all = vec![
            source.clone(),
            output.clone(),
            root.join("home"),
            root.join("tmp"),
            root.join("cache"),
            root.join("xdg").join("config"),
            root.join("xdg").join("cache"),
            root.join("xdg").join("data"),
            root.join("xdg").join("runtime"),
        ];
        Self {
            source,
            output,
            all,
        }
    }

    fn all_dirs(&self) -> impl Iterator<Item = &Path> {
        self.all.iter().map(PathBuf::as_path)
    }
}

/// Marks a tree read-only (files 0444, dirs 0555 on Unix; read-only attribute on Windows files).
pub fn make_tree_readonly(root: &Path) {
    let mut stack = vec![root.to_path_buf()];
    let mut dirs = Vec::new();
    while let Some(dir) = stack.pop() {
        dirs.push(dir.clone());
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(metadata) = fs::symlink_metadata(&path) else {
                continue;
            };
            if metadata.file_type().is_symlink() {
                continue;
            }
            if metadata.is_dir() {
                stack.push(path);
            } else if metadata.is_file() {
                set_readonly_file(&path, true);
            }
        }
    }
    // Directory permissions after children so directory traversal still works while marking.
    for dir in dirs.into_iter().rev() {
        set_readonly_dir(&dir, true);
    }
}

fn set_readonly_file(path: &Path, readonly: bool) {
    if let Ok(metadata) = fs::metadata(path) {
        let mut permissions = metadata.permissions();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            permissions.set_mode(if readonly { 0o444 } else { 0o644 });
        }
        #[cfg(not(unix))]
        {
            permissions.set_readonly(readonly);
        }
        let _ = fs::set_permissions(path, permissions);
    }
}

fn set_readonly_dir(path: &Path, readonly: bool) {
    let Ok(metadata) = fs::metadata(path) else {
        return;
    };
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut permissions = metadata.permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        permissions.set_mode(if readonly { 0o555 } else { 0o755 });
    }
    #[cfg(not(unix))]
    {
        let _ = readonly;
    }
    let _ = fs::set_permissions(path, permissions);
}

fn make_writable(path: &Path) {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return;
    };
    if metadata.file_type().is_symlink() {
        return;
    }
    if metadata.is_dir() {
        set_readonly_dir(path, false);
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.flatten() {
                make_writable(&entry.path());
            }
        }
    } else {
        set_readonly_file(path, false);
    }
}

/// Removes a directory tree, clearing read-only bits (needed for read-only snapshots on Windows
/// and Unix top-down traversal).
///
/// # Errors
///
/// Returns the underlying IO error when the directory tree cannot be removed.
pub fn remove_dir_force(root: &Path) -> std::io::Result<()> {
    if !root.exists() {
        return Ok(());
    }
    make_writable(root);
    fs::remove_dir_all(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "atrium-render-ws-{label}-{}-{}",
            std::process::id(),
            WORKSPACE_SEQUENCE.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&dir).expect("create root");
        dir
    }

    #[test]
    fn creates_layout_and_cleans_up_readonly_tree() {
        let root = temp_root("layout");
        let mut workspace = RenderWorkspace::create(&root).expect("workspace");
        assert!(workspace.source_dir().is_dir());
        assert!(workspace.output_dir().is_dir());
        assert!(workspace.home_dir().is_dir());
        assert!(workspace.tmp_dir().is_dir());
        assert_eq!(
            workspace
                .source_dir()
                .file_name()
                .and_then(|name| name.to_str()),
            Some("source")
        );
        fs::write(workspace.source_dir().join("index.html"), "<html></html>").unwrap();
        make_tree_readonly(workspace.source_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(workspace.source_dir().join("index.html"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o222, 0);
        }
        let root_owned = workspace.root().to_path_buf();
        workspace.cleanup();
        assert!(!root_owned.exists());
        let _ = remove_dir_force(&root);
    }

    #[test]
    fn missing_root_is_rejected() {
        let missing = std::env::temp_dir().join("atrium-render-ws-missing-root");
        let _ = remove_dir_force(&missing);
        assert_eq!(
            RenderWorkspace::create(&missing).unwrap_err(),
            WorkspaceError::RootUnavailable
        );
    }
}

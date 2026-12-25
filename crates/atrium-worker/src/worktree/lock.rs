//! Exclusive create-new lock files for repository, task and branch scopes.

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use crate::worktree::error::WorktreeError;

/// Guard for one exclusive lock file; closes the handle and removes the file on drop.
pub(crate) struct FileLock {
    path: PathBuf,
    file: Option<File>,
}

impl Drop for FileLock {
    fn drop(&mut self) {
        let _ = self.file.take();
        let _ = fs::remove_file(&self.path);
    }
}

/// Holds a set of acquired locks and releases them in reverse order on drop.
pub(crate) struct LockSet {
    guards: Vec<FileLock>,
}

impl LockSet {
    pub(crate) fn new(guards: Vec<FileLock>) -> Self {
        Self { guards }
    }
}

impl Drop for LockSet {
    fn drop(&mut self) {
        while let Some(guard) = self.guards.pop() {
            drop(guard);
        }
    }
}

/// Acquires an exclusive lock file, waiting up to `timeout` and reclaiming locks older than
/// `stale_after`.
pub(crate) fn acquire_lock(
    path: &Path,
    timeout: Duration,
    stale_after: Duration,
) -> Result<FileLock, WorktreeError> {
    let started = Instant::now();
    loop {
        match OpenOptions::new().write(true).create_new(true).open(path) {
            Ok(mut file) => {
                let _ = writeln!(
                    file,
                    "pid={} created_nanos={}",
                    std::process::id(),
                    SystemTime::now()
                        .duration_since(SystemTime::UNIX_EPOCH)
                        .map_or(0, |duration| duration.as_nanos())
                );
                let _ = file.flush();
                return Ok(FileLock {
                    path: path.to_path_buf(),
                    file: Some(file),
                });
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                if is_stale(path, stale_after) {
                    match fs::remove_file(path) {
                        Ok(()) => continue,
                        Err(remove_error) if remove_error.kind() == ErrorKind::NotFound => {
                            continue;
                        }
                        Err(_) => {}
                    }
                }
                if started.elapsed() >= timeout {
                    return Err(WorktreeError::WorktreeLocked {
                        resource: lock_resource(path),
                    });
                }
                let remaining = timeout.saturating_sub(started.elapsed());
                std::thread::sleep(remaining.min(Duration::from_millis(10)));
            }
            Err(error) => {
                return Err(WorktreeError::Io {
                    operation: "create lock file",
                    message: error.to_string(),
                });
            }
        }
    }
}

fn is_stale(path: &Path, stale_after: Duration) -> bool {
    let Ok(metadata) = fs::metadata(path) else {
        return true;
    };
    let Ok(modified) = metadata.modified() else {
        return false;
    };
    modified
        .elapsed()
        .is_ok_and(|elapsed| elapsed >= stale_after)
}

fn lock_resource(path: &Path) -> String {
    path.file_name().map_or_else(
        || "lock".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Deterministic FNV-1a 64-bit hash used to map branch names to safe lock file names.
pub(crate) fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

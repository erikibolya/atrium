//! Conservative cleanup for shared directories. Never remove a target, a
//! profile directory, a lock, or a top-level executable in these locations.

use std::fs::{self, File, Metadata};
use std::io::{self, Read};
use std::path::Path;
use std::time::{Duration, SystemTime};

use super::{BuildCleanupConfig, BuildCleanupReport};

const TAG: &[u8] = b"Signature: 8a477f597d28d172789f06886806bc55";
const LOCKS: [&str; 3] = [".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock"];

pub(crate) fn is_link(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // All reparse points, including directory junctions.
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

pub(crate) fn directory(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !is_link(&m))
}

pub(crate) fn regular(path: &Path) -> io::Result<Metadata> {
    let meta = fs::symlink_metadata(path)?;
    if is_link(&meta) || !meta.is_file() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    #[cfg(unix)]
    let links = std::os::unix::fs::MetadataExt::nlink(&meta);
    #[cfg(windows)]
    let links = winapi_util::file::information(&File::open(path)?)?.number_of_links();
    #[cfg(not(any(unix, windows)))]
    let links = 0;
    if links != 1 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(meta)
}

fn lock_profile(path: &Path, required: bool) -> io::Result<Vec<File>> {
    let mut locks = Vec::new();
    for (index, lock) in LOCKS.iter().enumerate() {
        let file = path.join(lock);
        match regular(&file) {
            Err(e) if e.kind() == io::ErrorKind::NotFound && !(required && index == 0) => continue,
            other => {
                other?;
            }
        }
        let handle = File::options().read(true).write(true).open(&file)?;
        handle.try_lock().map_err(io::Error::from)?;
        locks.push(handle);
    }
    Ok(locks)
}

pub(super) fn lock_profiles(target: &Path) -> io::Result<Vec<File>> {
    let mut locks = Vec::new();
    for profile in ["debug", "release"] {
        let path = target.join(profile);
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Ok(meta) if meta.is_dir() && !is_link(&meta) => {
                locks.extend(lock_profile(&path, false)?);
            }
            _ => return Err(io::ErrorKind::InvalidData.into()),
        }
    }
    Ok(locks)
}

fn protected(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    matches!(
        name.as_str(),
        ".git"
            | ".ssh"
            | ".cargo"
            | ".npmrc"
            | ".netrc"
            | ".git-credentials"
            | ".aws"
            | ".gnupg"
            | "worker_key"
            | "worker.token"
            | "secrets"
            | "secrets.json"
            | "pg_version"
            | "postmaster.pid"
            | "cargo.toml"
            | "credentials"
            | "credentials.toml"
            | "auth.json"
            | "config.json"
            | "id_rsa"
            | "id_ed25519"
            | "src"
    ) || name.starts_with(".env")
        || [
            ".db", ".sqlite", ".sqlite3", "-wal", "-shm", "-journal", ".key", ".pem", ".pfx",
            ".token", ".sql", ".dump", ".bak", ".rs", ".cs", ".py", ".sh", ".ps1", ".ts", ".js",
            ".tsx", ".jsx", ".toml", ".yml", ".yaml", ".md", ".go", ".java", ".cpp", ".c", ".h",
            ".env",
        ]
        .iter()
        .any(|suffix| name.ends_with(suffix))
}

/// One inspection budget across all candidates, including refused directories.
pub(crate) struct Sweep {
    pub(super) remaining: u64,
    cutoff: Option<SystemTime>,
}

impl Sweep {
    pub(crate) fn new(max: u64, pressure: bool) -> Self {
        let age = Duration::from_secs(if pressure { 3600 } else { 86400 });
        Self {
            remaining: max,
            cutoff: Some(SystemTime::now() - age),
        }
    }

    pub(super) fn orphaned(max: u64) -> Self {
        Self {
            remaining: max,
            cutoff: None,
        }
    }

    fn old(&self, path: &Path) -> bool {
        regular(path)
            .and_then(|m| m.modified())
            .is_ok_and(|time| self.cutoff.is_none_or(|cutoff| time <= cutoff))
    }

    pub(super) fn scan(&mut self, path: &Path, depth: usize) -> io::Result<u64> {
        if depth > 32 || self.remaining == 0 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        self.remaining -= 1;
        if !directory(path) {
            let file = regular(path)?;
            let modified = file.modified()?;
            return if self.cutoff.is_none_or(|cutoff| modified <= cutoff) {
                Ok(file.len())
            } else {
                Err(io::ErrorKind::WouldBlock.into())
            };
        }
        let mut bytes = 0_u64;
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            if entry.file_name().to_str().is_none_or(|name| {
                protected(name)
                    || (LOCKS.contains(&name)
                        && !(self.cutoff.is_none()
                            && depth == 1
                            && path
                                .file_name()
                                .and_then(|s| s.to_str())
                                .is_some_and(|s| matches!(s, "debug" | "release"))))
            }) {
                return Err(io::ErrorKind::InvalidData.into());
            }
            bytes = bytes.saturating_add(self.scan(&entry.path(), depth + 1)?);
        }
        Ok(bytes)
    }

    pub(crate) fn target(&mut self, root: &Path, scratch: bool, report: &mut BuildCleanupReport) {
        if self.remaining == 0 {
            report.truncated = true;
            return;
        }
        self.remaining -= 1;
        let profile = root.join("debug");
        if !directory(root) || !directory(&profile) || !self.tagged(root) {
            return;
        }
        let Ok(_locks) = lock_profile(&profile, true) else {
            report.skipped_active.push(root.to_owned());
            return;
        };
        if !self.old(&profile.join(".cargo-lock")) {
            return;
        }
        // Only worker-owned throwaway targets may lose their dependency cache.
        // A linked desktop worktree can also contain unrelated local material.
        let mut names = vec!["build", "incremental"];
        if scratch {
            names.extend(["deps", ".fingerprint"]);
        }
        for name in names {
            let path = profile.join(name);
            if !directory(&path) {
                continue;
            }
            if !self.remove_cache(root, &path, report) && name == "build" && self.remaining > 0 {
                // Cargo hard-links top-level binaries to build/<crate>/<hash>/out.
                // Keep those crates intact; independent dependencies can still be reclaimed.
                let Ok(packages) = fs::read_dir(&path) else {
                    continue;
                };
                for entry in packages.flatten() {
                    if self.remaining == 0 {
                        report.truncated = true;
                        break;
                    }
                    self.remaining -= 1;
                    let package = entry.path();
                    if directory(&package)
                        && entry.file_name().to_str().is_some_and(|s| !protected(s))
                        && is_package(&package)
                    {
                        self.remove_cache(root, &package, report);
                    }
                }
            }
        }
    }

    fn remove_cache(&mut self, root: &Path, path: &Path, report: &mut BuildCleanupReport) -> bool {
        let before = self.remaining;
        let Ok(bytes) = self.scan(path, 0) else {
            report.truncated |= self.remaining == 0;
            report.skipped_unsafe.push(path.to_owned());
            return false;
        };
        if !path.ancestors().take_while(|p| *p != root).all(directory) || !directory(root) {
            report.skipped_unsafe.push(path.to_owned());
            return false;
        }
        match fs::remove_dir_all(path) {
            Ok(()) => {
                report.removed_entries += before - self.remaining;
                report.bytes_freed = report.bytes_freed.saturating_add(bytes);
                report.removed_cargo_dirs.push(path.to_owned());
            }
            Err(e) => report.failed.push((path.to_owned(), e.kind().to_string())),
        }
        true
    }

    fn tagged(&self, root: &Path) -> bool {
        if !self.old(&root.join(".rustc_info.json")) {
            return false;
        }
        let tag = root.join("CACHEDIR.TAG");
        // Cargo does not add a tag when the target directory already existed.
        // Require the complete modern lock set in that case, never a malformed tag.
        if matches!(fs::symlink_metadata(&tag), Err(e) if e.kind() == io::ErrorKind::NotFound) {
            return LOCKS
                .iter()
                .all(|lock| self.old(&root.join("debug").join(lock)));
        }
        let mut prefix = [0; TAG.len()];
        regular(&tag).is_ok()
            && File::open(tag)
                .and_then(|mut file| file.read_exact(&mut prefix))
                .is_ok()
            && prefix == TAG
    }
}

fn is_package(path: &Path) -> bool {
    fs::read_dir(path).is_ok_and(|entries| {
        entries.take(64).flatten().any(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|s| s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                && directory(&entry.path())
                && directory(&entry.path().join("fingerprint"))
                && directory(&entry.path().join("out"))
        })
    })
}

pub(crate) fn cargo_scratch(
    config: &BuildCleanupConfig,
    report: &mut BuildCleanupReport,
    pressure: bool,
) {
    let tmp = config.tmp_root.join("tmp");
    let scratch = tmp.join("opencode");
    if !config.enabled || !directory(&config.tmp_root) || !directory(&tmp) || !directory(&scratch) {
        return;
    }
    let Ok(entries) = fs::read_dir(scratch) else {
        return;
    };
    let mut sweep = Sweep::new(
        config.max_entries.saturating_sub(report.inspected_entries),
        pressure,
    );
    for entry in entries.take(4096).flatten() {
        if sweep.remaining == 0 {
            report.truncated = true;
            break;
        }
        sweep.remaining -= 1;
        if entry
            .file_name()
            .to_str()
            .is_some_and(|s| s.ends_with("_target"))
        {
            sweep.target(&entry.path(), true, report);
        }
    }
    report.inspected_entries = config.max_entries - sweep.remaining;
}

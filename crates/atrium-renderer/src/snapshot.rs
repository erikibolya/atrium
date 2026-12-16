//! Sanitized read-only source snapshot preparation (`git archive` of the requested commit).
//!
//! The snapshot is extracted by a small safe tar reader (regular files/directories only; pax
//! extended path headers supported; symlinks/hardlinks/devices rejected), filters `.git`, `.env*`,
//! keys and credentials, enforces file count/byte caps and leaves the tree read-only. Untracked
//! and ignored files are never part of `git archive` output.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use atrium_core::renderer::{is_excluded_snapshot_path, validate_relative_posix_path};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

use crate::workspace::make_tree_readonly;

/// Default maximum extracted snapshot bytes (256 MiB).
pub const DEFAULT_MAX_SNAPSHOT_BYTES: u64 = 256 * 1024 * 1024;
/// Default maximum extracted snapshot file count.
pub const DEFAULT_MAX_SNAPSHOT_FILES: usize = 20_000;

/// Source snapshot preparation options.
#[derive(Debug, Clone)]
pub struct SnapshotOptions {
    /// Git executable (absolute path or allowlisted program name).
    pub git_program: PathBuf,
    /// Maximum extracted bytes.
    pub max_bytes: u64,
    /// Maximum extracted files.
    pub max_files: usize,
    /// Git command timeout.
    pub timeout: Duration,
    /// Host paths scrubbed from diagnostics (workspace root, repo root).
    pub host_paths: Vec<String>,
}

impl SnapshotOptions {
    /// Creates options with a git executable and default caps.
    #[must_use]
    pub fn new(git_program: PathBuf) -> Self {
        Self {
            git_program,
            max_bytes: DEFAULT_MAX_SNAPSHOT_BYTES,
            max_files: DEFAULT_MAX_SNAPSHOT_FILES,
            timeout: Duration::from_secs(120),
            host_paths: Vec::new(),
        }
    }
}

/// Prepared snapshot summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceSnapshot {
    /// Requested commit/ref string from the render request (manifest `source_commit`).
    pub requested_commit: String,
    /// Resolved full commit SHA (hex).
    pub resolved_commit: String,
    /// Number of extracted files.
    pub file_count: usize,
    /// Total extracted bytes.
    pub total_bytes: u64,
}

/// Snapshot preparation error with a stable renderer error code and secret-free message.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SnapshotError {
    /// The requested commit/ref is syntactically unsafe or empty.
    #[error("source commit/ref is invalid")]
    InvalidReference,
    /// Git executable is unavailable.
    #[error("git toolchain is unavailable")]
    GitUnavailable,
    /// Git command failed (never carries raw stderr).
    #[error("git command failed while preparing the source snapshot")]
    GitFailed,
    /// Git command timed out.
    #[error("source snapshot preparation timed out")]
    Timeout,
    /// Archive exceeded configured size/count limits or command output caps.
    #[error("source snapshot exceeded configured limits")]
    LimitExceeded,
    /// Archive structure/entry was unsafe or malformed.
    #[error("source archive is malformed or contains unsafe entries")]
    ArchiveInvalid(&'static str),
    /// Filesystem IO failed.
    #[error("source snapshot IO failed")]
    IoFailed,
}

impl SnapshotError {
    /// Stable renderer error code string.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Timeout => "timeout",
            Self::InvalidReference => "config_invalid",
            Self::GitUnavailable => "toolchain_missing",
            Self::GitFailed | Self::LimitExceeded | Self::ArchiveInvalid(_) | Self::IoFailed => {
                "artifact_io_failed"
            }
        }
    }

    /// True when the error is infrastructure-shaped.
    #[must_use]
    pub const fn is_infrastructure(&self) -> bool {
        !matches!(self, Self::InvalidReference)
    }
}

/// Validates a requested commit/ref token before passing it to git.
///
/// # Errors
///
/// Returns [`SnapshotError::InvalidReference`] for empty/overlong/control/whitespace/option-like
/// values.
pub fn validate_source_reference(reference: &str) -> Result<(), SnapshotError> {
    if reference.is_empty()
        || reference.len() > 256
        || reference.starts_with('-')
        || reference.contains('\0')
        || reference.contains("..")
        || reference.contains("@{")
        || reference
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(SnapshotError::InvalidReference);
    }
    Ok(())
}

/// Resolves a commit/ref to a full commit SHA via a bounded read-only git invocation.
///
/// # Errors
///
/// Returns a typed [`SnapshotError`] (never raw stderr or host paths).
pub async fn resolve_git_commit(
    repo: &Path,
    reference: &str,
    options: &SnapshotOptions,
) -> Result<String, SnapshotError> {
    validate_source_reference(reference)?;
    let repo = fs::canonicalize(repo).map_err(|_| SnapshotError::GitFailed)?;
    if !repo.is_dir() {
        return Err(SnapshotError::GitFailed);
    }
    let scratch = std::env::temp_dir();
    let mut command = tokio::process::Command::new(&options.git_program);
    command
        .arg("-C")
        .arg(&repo)
        .arg("rev-parse")
        .arg("--verify")
        .arg("--end-of-options")
        .arg(format!("{reference}^{{commit}}"))
        .env_clear()
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("HOME", &scratch)
        .env("TMPDIR", &scratch)
        .env("TMP", &scratch)
        .env("TEMP", &scratch)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    if cfg!(windows) {
        command.env("USERPROFILE", &scratch);
    }
    let mut child = command.spawn().map_err(|_| SnapshotError::GitUnavailable)?;
    let stdout = child.stdout.take().ok_or(SnapshotError::GitFailed)?;
    let stderr = child.stderr.take().ok_or(SnapshotError::GitFailed)?;
    let stdout_task = tokio::spawn(read_bounded(stdout, 8 * 1024));
    let stderr_task = tokio::spawn(read_bounded(stderr, 8 * 1024));
    let status = match tokio::time::timeout(options.timeout, child.wait()).await {
        Ok(Ok(status)) => status,
        Ok(Err(_)) => return Err(SnapshotError::GitFailed),
        Err(_) => {
            let _ = child.kill().await;
            return Err(SnapshotError::Timeout);
        }
    };
    let stdout = stdout_task.await.unwrap_or(Err(SnapshotError::GitFailed))?;
    let _stderr = stderr_task.await.unwrap_or(Err(SnapshotError::GitFailed))?;
    if !status.success() {
        return Err(SnapshotError::GitFailed);
    }
    let text = String::from_utf8_lossy(&stdout.bytes);
    let commit = text.trim();
    if commit.len() < 40
        || commit.len() > 64
        || !commit.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(SnapshotError::GitFailed);
    }
    Ok(commit.to_ascii_lowercase())
}

/// Prepares a sanitized read-only source snapshot into `dest_source`.
///
/// `requested` may be a commit SHA or ref; it is resolved to a full commit first and verified
/// against the archive selection. The manifest should still report the requested string to match
/// the render request.
///
/// # Errors
///
/// Returns [`SnapshotError`] for invalid refs, missing git, timeouts, oversized snapshots,
/// unsafe archive entries (symlinks/hardlinks/traversal) or IO failures.
#[allow(clippy::too_many_lines)]
pub async fn prepare_source_snapshot(
    repo: &Path,
    requested: &str,
    dest_source: &Path,
    workspace_root: &Path,
    options: &SnapshotOptions,
) -> Result<SourceSnapshot, SnapshotError> {
    let resolved = resolve_git_commit(repo, requested, options).await?;
    let canonical_repo = fs::canonicalize(repo).map_err(|_| SnapshotError::GitFailed)?;
    fs::create_dir_all(dest_source).map_err(|_| SnapshotError::IoFailed)?;
    let canonical_dest = fs::canonicalize(dest_source).map_err(|_| SnapshotError::IoFailed)?;
    if canonical_dest == canonical_repo {
        return Err(SnapshotError::ArchiveInvalid(
            "source snapshot overlaps repository",
        ));
    }
    let archive_path = workspace_root.join(".source-archive.tar");
    let max_archive_bytes = options.max_bytes.saturating_add(4 * 1024 * 1024);

    let scratch = workspace_root;
    let mut command = tokio::process::Command::new(&options.git_program);
    command
        .arg("-C")
        .arg(&canonical_repo)
        .arg("archive")
        .arg("--format=tar")
        .arg(&resolved)
        .env_clear()
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("HOME", scratch)
        .env("TMPDIR", scratch)
        .env("TMP", scratch)
        .env("TEMP", scratch)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    if cfg!(windows) {
        command.env("USERPROFILE", scratch);
    }
    let mut child = command.spawn().map_err(|_| SnapshotError::GitUnavailable)?;
    let mut stdout = child.stdout.take().ok_or(SnapshotError::GitFailed)?;
    let mut stderr = child.stderr.take().ok_or(SnapshotError::GitFailed)?;
    let stderr_task = tokio::spawn(async move {
        let mut buffer = Vec::new();
        let mut chunk = [0u8; 4096];
        let mut total = 0usize;
        loop {
            match stderr.read(&mut chunk).await {
                Ok(0) | Err(_) => break,
                Ok(read) => {
                    total = total.saturating_add(read);
                    if total <= 64 * 1024 {
                        buffer.extend_from_slice(&chunk[..read]);
                    }
                }
            }
        }
        buffer
    });

    let archive_result = async {
        let mut file = tokio::fs::File::create(&archive_path)
            .await
            .map_err(|_| SnapshotError::IoFailed)?;
        let mut total: u64 = 0;
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            let read = stdout
                .read(&mut buffer)
                .await
                .map_err(|_| SnapshotError::GitFailed)?;
            if read == 0 {
                break;
            }
            total = total.saturating_add(read as u64);
            if total > max_archive_bytes {
                return Err(SnapshotError::LimitExceeded);
            }
            file.write_all(&buffer[..read])
                .await
                .map_err(|_| SnapshotError::IoFailed)?;
        }
        file.flush().await.map_err(|_| SnapshotError::IoFailed)?;
        Ok(())
    };
    let status_result = async {
        let status = tokio::time::timeout(options.timeout, child.wait())
            .await
            .map_err(|_| {
                // `kill_on_drop` handles the child when this future is dropped.
                SnapshotError::Timeout
            })?
            .map_err(|_| SnapshotError::GitFailed)?;
        Ok::<_, SnapshotError>(status)
    };
    let (archive_outcome, status_outcome) = tokio::join!(archive_result, status_result);
    let _stderr = stderr_task.await.unwrap_or_default();
    if let Err(error) = archive_outcome {
        let _ = child.kill().await;
        let _ = fs::remove_file(&archive_path);
        return Err(error);
    }
    let status = match status_outcome {
        Ok(status) => status,
        Err(error) => {
            let _ = child.kill().await;
            let _ = fs::remove_file(&archive_path);
            return Err(error);
        }
    };
    if !status.success() {
        let _ = fs::remove_file(&archive_path);
        return Err(SnapshotError::GitFailed);
    }

    let extract_source = canonical_dest.clone();
    let max_bytes = options.max_bytes;
    let max_files = options.max_files;
    let archive_for_extract = archive_path.clone();
    let extract_result = tokio::task::spawn_blocking(move || {
        extract_tar_safely(&archive_for_extract, &extract_source, max_bytes, max_files)
    })
    .await
    .map_err(|_| SnapshotError::IoFailed)?;
    let _ = fs::remove_file(&archive_path);
    let (file_count, total_bytes) = extract_result?;
    make_tree_readonly(&canonical_dest);
    Ok(SourceSnapshot {
        requested_commit: requested.to_owned(),
        resolved_commit: resolved,
        file_count,
        total_bytes,
    })
}

struct BoundedOutput {
    bytes: Vec<u8>,
}

async fn read_bounded(
    mut reader: impl tokio::io::AsyncRead + Unpin,
    max: usize,
) -> Result<BoundedOutput, SnapshotError> {
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 4096];
    let mut total = 0usize;
    loop {
        let read = reader
            .read(&mut chunk)
            .await
            .map_err(|_| SnapshotError::GitFailed)?;
        if read == 0 {
            break;
        }
        total = total.saturating_add(read);
        if total > max {
            return Err(SnapshotError::LimitExceeded);
        }
        bytes.extend_from_slice(&chunk[..read]);
    }
    Ok(BoundedOutput { bytes })
}

#[allow(clippy::too_many_lines)]
fn extract_tar_safely(
    archive: &Path,
    dest: &Path,
    max_bytes: u64,
    max_files: usize,
) -> Result<(usize, u64), SnapshotError> {
    let mut file = fs::File::open(archive).map_err(|_| SnapshotError::IoFailed)?;
    let dest_canonical = fs::canonicalize(dest).map_err(|_| SnapshotError::IoFailed)?;
    let mut header = [0u8; 512];
    let mut pending_path: Option<String> = None;
    let mut pending_longname: Option<String> = None;
    let mut file_count = 0usize;
    let mut total_bytes = 0u64;

    loop {
        match file.read_exact(&mut header) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(_) => return Err(SnapshotError::ArchiveInvalid("truncated tar header")),
        }
        if header.iter().all(|byte| *byte == 0) {
            // One or two zero blocks terminate the archive.
            break;
        }
        verify_tar_checksum(&header)?;
        let header_name = parse_tar_string(&header[0..100]);
        let prefix = parse_tar_string(&header[345..500]);
        let header_path = if prefix.is_empty() {
            header_name
        } else {
            format!("{prefix}/{header_name}")
        };
        let size = parse_tar_octal(&header[124..136])?;
        let typeflag = header[156];
        let data_blocks = size.div_ceil(512);

        let path = pending_path
            .take()
            .or_else(|| pending_longname.take())
            .unwrap_or(header_path);

        match typeflag {
            b'x' => {
                let content = read_tar_content(&mut file, size)?;
                let records = parse_pax_records(&content)?;
                if let Some(path) = records.get("path") {
                    pending_path = Some(path.clone());
                }
                if records.contains_key("linkpath") {
                    return Err(SnapshotError::ArchiveInvalid(
                        "symlink entries are not allowed in source snapshots",
                    ));
                }
            }
            b'g' | b'K' => {
                skip_tar_content(&mut file, size, data_blocks)?;
            }
            b'L' => {
                let content = read_tar_content(&mut file, size)?;
                let trimmed = content.strip_suffix(&[0]).unwrap_or(&content);
                let name = String::from_utf8(trimmed.to_vec())
                    .map_err(|_| SnapshotError::ArchiveInvalid("non-UTF-8 tar path"))?;
                pending_longname = Some(name);
            }
            b'5' => {
                skip_tar_content(&mut file, size, data_blocks)?;
                let relative = normalize_tar_path(&path);
                if let Some(relative) = relative {
                    if is_excluded_snapshot_path(&relative) {
                        continue;
                    }
                    let target = contained_join(&dest_canonical, &relative)?;
                    fs::create_dir_all(&target).map_err(|_| SnapshotError::IoFailed)?;
                }
            }
            b'0' | 0 | b'7' => {
                let relative = normalize_tar_path(&path);
                let Some(relative) = relative else {
                    skip_tar_content(&mut file, size, data_blocks)?;
                    continue;
                };
                validate_relative_posix_path(&relative, false)
                    .map_err(|_| SnapshotError::ArchiveInvalid("unsafe path in source archive"))?;
                if is_excluded_snapshot_path(&relative) {
                    skip_tar_content(&mut file, size, data_blocks)?;
                    continue;
                }
                let next_total = total_bytes.saturating_add(size);
                if next_total > max_bytes {
                    return Err(SnapshotError::LimitExceeded);
                }
                file_count = file_count.saturating_add(1);
                if file_count > max_files {
                    return Err(SnapshotError::LimitExceeded);
                }
                let target = contained_join(&dest_canonical, &relative)?;
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent).map_err(|_| SnapshotError::IoFailed)?;
                    let canonical_parent =
                        fs::canonicalize(parent).map_err(|_| SnapshotError::IoFailed)?;
                    if !canonical_parent.starts_with(&dest_canonical) {
                        return Err(SnapshotError::ArchiveInvalid(
                            "archive entry escapes the source directory",
                        ));
                    }
                }
                copy_tar_file(&mut file, &target, size)?;
                total_bytes = next_total;
            }
            b'1' => {
                return Err(SnapshotError::ArchiveInvalid(
                    "hardlink entries are not allowed in source snapshots",
                ));
            }
            b'2' => {
                return Err(SnapshotError::ArchiveInvalid(
                    "symlink entries are not allowed in source snapshots",
                ));
            }
            _ => {
                return Err(SnapshotError::ArchiveInvalid(
                    "unsupported tar entry type in source snapshot",
                ));
            }
        }
    }
    Ok((file_count, total_bytes))
}

fn verify_tar_checksum(header: &[u8; 512]) -> Result<(), SnapshotError> {
    let expected = parse_tar_octal(&header[148..156])?;
    let mut sum: u64 = 0;
    for (index, byte) in header.iter().enumerate() {
        let value = if (148..156).contains(&index) {
            b' '
        } else {
            *byte
        };
        sum += u64::from(value);
    }
    if sum != expected {
        return Err(SnapshotError::ArchiveInvalid("invalid tar checksum"));
    }
    Ok(())
}

fn parse_tar_string(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

fn parse_tar_octal(bytes: &[u8]) -> Result<u64, SnapshotError> {
    let text = String::from_utf8_lossy(bytes);
    let trimmed = text.trim_matches(|ch: char| ch == '\0' || ch == ' ');
    if trimmed.is_empty() {
        return Ok(0);
    }
    if !trimmed.bytes().all(|byte| matches!(byte, b'0'..=b'7')) {
        return Err(SnapshotError::ArchiveInvalid("invalid tar size field"));
    }
    u64::from_str_radix(trimmed, 8).map_err(|_| SnapshotError::ArchiveInvalid("tar size overflow"))
}

fn read_tar_content(file: &mut fs::File, size: u64) -> Result<Vec<u8>, SnapshotError> {
    if size > 1024 * 1024 {
        return Err(SnapshotError::ArchiveInvalid(
            "tar metadata header too large",
        ));
    }
    let size_usize = usize::try_from(size).map_err(|_| SnapshotError::LimitExceeded)?;
    let mut buffer = vec![0u8; size_usize];
    file.read_exact(&mut buffer)
        .map_err(|_| SnapshotError::ArchiveInvalid("truncated tar entry"))?;
    let padded = size.div_ceil(512) * 512;
    let padding = usize::try_from(padded - size).map_err(|_| SnapshotError::LimitExceeded)?;
    if padding > 0 {
        let mut scratch = vec![0u8; padding];
        file.read_exact(&mut scratch)
            .map_err(|_| SnapshotError::ArchiveInvalid("truncated tar padding"))?;
    }
    Ok(buffer)
}

fn skip_tar_content(file: &mut fs::File, size: u64, _blocks: u64) -> Result<(), SnapshotError> {
    let padded = size.div_ceil(512) * 512;
    let start = file
        .stream_position()
        .map_err(|_| SnapshotError::IoFailed)?;
    file.seek(SeekFrom::Start(start.saturating_add(padded)))
        .map_err(|_| SnapshotError::IoFailed)?;
    Ok(())
}

fn copy_tar_file(file: &mut fs::File, target: &Path, size: u64) -> Result<(), SnapshotError> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut output = options.open(target).map_err(|_| SnapshotError::IoFailed)?;
    let mut remaining = size;
    let mut buffer = [0u8; 16 * 1024];
    while remaining > 0 {
        let want = usize::try_from(remaining.min(buffer.len() as u64))
            .map_err(|_| SnapshotError::LimitExceeded)?;
        file.read_exact(&mut buffer[..want])
            .map_err(|_| SnapshotError::ArchiveInvalid("truncated tar file"))?;
        output
            .write_all(&buffer[..want])
            .map_err(|_| SnapshotError::IoFailed)?;
        remaining -= want as u64;
    }
    let padding = (512 - (size % 512)) % 512;
    if padding > 0 {
        let skip = usize::try_from(padding).unwrap_or(0);
        let mut scratch = vec![0u8; skip];
        file.read_exact(&mut scratch)
            .map_err(|_| SnapshotError::ArchiveInvalid("truncated tar padding"))?;
    }
    output.sync_all().map_err(|_| SnapshotError::IoFailed)?;
    Ok(())
}

fn parse_pax_records(content: &[u8]) -> Result<BTreeMap<String, String>, SnapshotError> {
    let mut records = BTreeMap::new();
    let mut offset = 0usize;
    while offset < content.len() {
        let rest = &content[offset..];
        let Some(space) = rest.iter().position(|byte| *byte == b' ') else {
            break;
        };
        let length_text = std::str::from_utf8(&rest[..space])
            .map_err(|_| SnapshotError::ArchiveInvalid("invalid pax record"))?;
        let length: usize = length_text
            .parse()
            .map_err(|_| SnapshotError::ArchiveInvalid("invalid pax record length"))?;
        if length == 0 || length > rest.len() || length <= space + 1 {
            return Err(SnapshotError::ArchiveInvalid("invalid pax record"));
        }
        let record = &rest[space + 1..length];
        let record = record.strip_suffix(b"\n").unwrap_or(record);
        if let Some(text) = std::str::from_utf8(record).ok()
            && let Some((key, value)) = text.split_once('=')
        {
            records.insert(key.to_owned(), value.to_owned());
        }
        offset += length;
    }
    Ok(records)
}

fn normalize_tar_path(raw: &str) -> Option<String> {
    let trimmed = raw.trim_end_matches('/');
    let stripped = trimmed.strip_prefix("./").unwrap_or(trimmed);
    if stripped.is_empty() || stripped == "." {
        return None;
    }
    Some(stripped.to_owned())
}

fn contained_join(dest: &Path, relative: &str) -> Result<PathBuf, SnapshotError> {
    validate_relative_posix_path(relative, false)
        .map_err(|_| SnapshotError::ArchiveInvalid("unsafe path in source archive"))?;
    let mut path = dest.to_path_buf();
    for segment in relative.split('/') {
        path.push(segment);
    }
    if !path.starts_with(dest) {
        return Err(SnapshotError::ArchiveInvalid(
            "archive entry escapes the source directory",
        ));
    }
    Ok(path)
}

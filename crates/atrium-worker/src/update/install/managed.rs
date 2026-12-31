//! Linux single-hop handoff. The fixed, owner-installed launcher is always
//! the previous release. Only an acknowledged terminal report commits selection.
use super::{
    UpdateExecutor, UpdateFailure, VerificationStart, VerifiedRelease, conflict, install_io,
    read_pointer, release_dir, replay, write_component_file,
};
use crate::cleanup::cargo::regular;
use crate::config::{build_commit, worker_version};
use crate::update::delivery::{MANIFEST_PIN_ENV, RELEASE_BASE_ENV, RESTART_APPROVAL_ENV};
use crate::update::policy::UPDATE_JOB_ENV;
use atrium_contracts::time::Timestamp;
use atrium_contracts::updates::WorkerUpdateJobDispatch;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File, Permissions};
use std::io::{Read, copy};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const LIMIT: u64 = 1024 * 1024;
type Result<T> = std::result::Result<T, UpdateFailure>;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    previous_version: String,
    previous_commit: String,
    dispatch: WorkerUpdateJobDispatch,
}

pub(in crate::update) fn validate_root(root: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(root).map_err(|_| conflict())?;
    let owner = fs::metadata("/proc/self").map_err(|_| conflict())?.uid();
    if !meta.is_dir()
        || meta.uid() != owner
        || meta.mode() & 0o7777 != 0o700
        || fs::canonicalize(root).map_err(|_| conflict())?.as_os_str() != root.as_os_str()
    {
        return Err(conflict());
    }
    Ok(())
}

fn open(path: &Path) -> Result<File> {
    let meta = regular(path).map_err(|_| conflict())?;
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|_| conflict())?;
    let actual = file.metadata().map_err(|_| conflict())?;
    if actual.dev() != meta.dev()
        || actual.ino() != meta.ino()
        || actual.nlink() != 1
        || !actual.is_file()
        || actual.mode() & 0o7022 != 0
    {
        return Err(conflict());
    }
    Ok(file)
}

fn read(path: &Path) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    open(path)?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| conflict())?;
    if bytes.len() as u64 > LIMIT {
        return Err(conflict());
    }
    Ok(bytes)
}

fn sync(dir: &Path) -> Result<()> {
    File::open(dir)
        .and_then(|f| f.sync_all())
        .map_err(|_| install_io())
}

pub(super) fn stage(dir: &Path, release: &VerifiedRelease) -> Result<()> {
    let worker = open(&dir.join("worker/atrium-worker"))?;
    worker
        .set_permissions(Permissions::from_mode(0o500))
        .and_then(|()| worker.sync_all())
        .map_err(|_| install_io())?;
    sync(&dir.join("worker"))?;
    for group in ["renderers", "dependencies"] {
        let parent = dir.join(group);
        for item in fs::read_dir(&parent).map_err(|_| install_io())? {
            let item = item.map_err(|_| install_io())?;
            if !item.file_type().map_err(|_| conflict())?.is_dir() {
                return Err(conflict());
            }
            sync(&item.path())?;
        }
        sync(&parent)?;
    }
    release.check_time()?;
    sync(dir)
}

// Keep this exact descriptor open through both the identity probe and exec.
// The manifest never provides an executable name, arguments, or environment.
fn executable(root: &Path, release: &VerifiedRelease) -> Result<File> {
    let dir = release_dir(root, &release.pointer.release_id).join("worker");
    // The renderer registry also searches next to current_exe(). Do not let
    // an unlisted sibling become an implicitly discovered executable.
    let mut entries = fs::read_dir(&dir).map_err(|_| conflict())?;
    if entries
        .next()
        .and_then(std::result::Result::ok)
        .is_none_or(|e| e.file_name() != "atrium-worker")
        || entries.next().is_some()
    {
        return Err(conflict());
    }
    let path = dir.join("atrium-worker");
    if fs::canonicalize(&path).map_err(|_| conflict())? != path {
        return Err(conflict());
    }
    let file = open(&path)?;
    let expected = &release.manifest.worker;
    let mut hash = Sha256::new();
    if file.metadata().map_err(|_| conflict())?.mode() & 0o7777 != 0o500
        || copy(&mut (&file).take(expected.size_bytes + 1), &mut hash).map_err(|_| conflict())?
            != expected.size_bytes
        || format!("sha256:{:x}", hash.finalize()) != expected.sha256.as_str()
    {
        return Err(conflict());
    }
    Ok(file)
}

fn command(file: &File) -> Command {
    Command::new(format!("/proc/self/fd/{}", file.as_raw_fd()))
}

fn probe_output(child: &Child, release: &VerifiedRelease, deadline: Instant) -> Result<()> {
    let pipe = child.stdout.as_ref().ok_or_else(conflict)?;
    let mut reader = File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(format!("/proc/self/fd/{}", pipe.as_raw_fd()))
        .map_err(|_| conflict())?;
    let expected = format!(
        "atrium-worker {} ({})\n",
        release.pointer.version, release.pointer.commit
    );
    let mut remaining = expected.as_bytes();
    let mut buffer = [0; 256];
    let stat = format!("/proc/{}/stat", child.id());
    while Instant::now() < deadline {
        release.check_time()?;
        match reader.read(&mut buffer) {
            Ok(0) => {
                if !remaining.is_empty() {
                    return Err(conflict());
                }
                // Observe exit without reaping: the group leader reserves its
                // PID until group cleanup, even when a grandchild held stdout.
                let state = fs::read(&stat).map_err(|_| conflict())?;
                if state
                    .rsplit(|b| *b == b')')
                    .next()
                    .is_some_and(|s| s.starts_with(b" Z "))
                {
                    return Ok(());
                }
            }
            Ok(n) => {
                remaining = remaining.strip_prefix(&buffer[..n]).ok_or_else(conflict)?;
                continue;
            }
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
                ) => {}
            Err(_) => return Err(conflict()),
        }
        std::thread::sleep(
            Duration::from_millis(10).min(deadline.saturating_duration_since(Instant::now())),
        );
    }
    Err(conflict())
}

fn identity(file: &File, release: &VerifiedRelease) -> Result<()> {
    release.check_time()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut child = command(file)
        .env_clear()
        .current_dir("/")
        .arg("--version")
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| conflict())?;
    let output = probe_output(&child, release, deadline);
    // As in the command runner, only the kernel-assigned group ID goes
    // to the fixed shell builtin. Do this before wait() on every path.
    let cleaned = Command::new("/bin/sh")
        .env_clear()
        .args(["-c", "kill -9 \"-$1\"", "sh", &child.id().to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !cleaned {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|_| conflict())?;
    output?;
    if !cleaned || !status.success() || Instant::now() >= deadline {
        return Err(conflict());
    }
    release.check_time()
}

pub(super) fn prepare(root: &Path, release: &VerifiedRelease) -> Result<()> {
    sync(&root.join("releases"))?;
    identity(&executable(root, release)?, release)?;
    let selection = Selection {
        previous_version: worker_version().into(),
        previous_commit: build_commit(),
        dispatch: release.dispatch.clone(),
    };
    let bytes = serde_json::to_vec(&selection).map_err(|_| conflict())?;
    if bytes.len() as u64 > LIMIT || !missing(&root.join("committed"))? {
        return Err(conflict());
    }
    write_component_file(root, "pending", &bytes)?;
    sync(root)
}

fn missing(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(false),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(_) => Err(conflict()),
    }
}

impl UpdateExecutor {
    fn selection(&self, name: &str) -> Result<VerifiedRelease> {
        let root = &self.update_root;
        let record: Selection =
            serde_json::from_slice(&read(&root.join(name))?).map_err(|_| conflict())?;
        if record.previous_version != worker_version() || record.previous_commit != build_commit() {
            return Err(conflict());
        }
        let now = Timestamp::now().map_err(|_| conflict())?;
        let release = self.verify(&record.dispatch, VerificationStart::capture(now))?;
        replay::check_upgrade(&release)?;
        if read_pointer(&root.join("current"))?.as_ref() != Some(&release.pointer)
            || read(&replay::receipt(root, &release))? != release.job_id.as_bytes()
        {
            return Err(conflict());
        }
        replay::same_job(root, &release)?;
        release.verify_files(root, self.max_artifact_bytes)?;
        Ok(release)
    }

    pub(in crate::update) fn commit_managed(
        &self,
        dispatch: &WorkerUpdateJobDispatch,
        started: VerificationStart,
    ) -> Result<()> {
        if self.verifier.managed_job.is_none() {
            return Ok(());
        }
        // A fresh selection revalidates UTC, but a clock rollback must not
        // renew the original claim while waiting on ACKs or a heartbeat.
        let original = started.deadline(dispatch.signed_manifest.manifest.expires_at)?;
        original.check()?;
        let root = &self.update_root;
        validate_root(root)?;
        let _lock = replay::lock(root)?;
        let release = self.selection("pending")?;
        executable(root, &release)?;
        if release.job_id != dispatch.job_id
            || release.dispatch.attempt != dispatch.attempt
            || release.dispatch.signed_manifest != dispatch.signed_manifest
            || !missing(&root.join("committed"))?
        {
            return Err(conflict());
        }
        original.check()?;
        release.check_time()?;
        fs::rename(root.join("pending"), root.join("committed")).map_err(|_| install_io())?;
        sync(root)
    }

    /// Validate the single-hop selection, replacing the process on a committed
    /// launch. A clean root starts the fixed worker. Preflight never runs code.
    ///
    /// # Errors
    /// Rejects inconsistent, incomplete, unapproved or expired selections.
    pub fn launch_managed(&self, check_only: bool) -> Result<()> {
        let root = &self.update_root;
        if self.verifier.managed_job.is_none() {
            return Err(conflict());
        }
        validate_root(root)?;
        let _lock = if check_only {
            None
        } else {
            Some(replay::lock(root)?)
        };
        if !missing(&root.join("pending"))? {
            return Err(conflict());
        }
        if missing(&root.join("committed"))? {
            if !missing(&root.join("current"))? {
                return Err(conflict());
            }
            return Ok(());
        }
        let release = self.selection("committed")?;
        let file = executable(root, &release)?;
        if check_only {
            return release.check_time();
        }
        identity(&file, &release)?;
        let mut cmd = command(&file);
        for key in [
            UPDATE_JOB_ENV,
            MANIFEST_PIN_ENV,
            RELEASE_BASE_ENV,
            RESTART_APPROVAL_ENV,
        ] {
            cmd.env_remove(key);
        }
        release.check_time()?;
        let _error = cmd.exec();
        Err(conflict())
    }
}

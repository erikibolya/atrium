//! A release is usable only while the signed manifest is valid and all files
//! on disk still match it. This includes an existing directory after a crash.

use super::{
    CurrentReleasePointer, Sha256Hash, UpdateFailure, UpdateManifest, UpdateVerificationFailure,
    manifest_hash_prefixed, release_dir, release_id_for, renderer_component_name,
    sanitize_component,
};
use crate::cleanup::cargo::{directory, regular};
use crate::exec::CancelToken;
use atrium_contracts::time::Timestamp;
use atrium_contracts::updates::{UpdateJobStatus, VerifiedUpdate, WorkerUpdateJobDispatch};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
struct ClockSample {
    monotonic: Instant,
    wall: SystemTime,
}

impl ClockSample {
    fn capture() -> Self {
        Self {
            wall: SystemTime::now(),
            monotonic: Instant::now(),
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::update) struct VerificationStart {
    pub(super) now: Timestamp,
    clocks: ClockSample,
}

impl VerificationStart {
    pub(in crate::update) fn capture(now: Timestamp) -> Self {
        Self {
            now,
            clocks: ClockSample::capture(),
        }
    }

    // `now` may be injected. Anchor both deadlines to the original sample,
    // even if the host suspends before the claim response arrives.
    pub(super) fn deadline(self, expires_at: Timestamp) -> Result<Deadline, UpdateFailure> {
        let millis = expires_at
            .unix_millis()
            .saturating_sub(self.now.unix_millis());
        let ttl = Duration::from_millis(u64::try_from(millis).map_err(|_| expired())?);
        Ok(Deadline {
            monotonic: self.clocks.monotonic.checked_add(ttl).ok_or_else(expired)?,
            wall: self.clocks.wall.checked_add(ttl).ok_or_else(expired)?,
        })
    }
}

pub(super) struct Deadline {
    monotonic: Instant,
    wall: SystemTime,
}

impl Deadline {
    pub(super) fn check(&self) -> Result<(), UpdateFailure> {
        self.check_at(ClockSample::capture())
    }

    fn check_at(&self, now: ClockSample) -> Result<(), UpdateFailure> {
        // Linux CLOCK_MONOTONIC pauses during suspend. Keep its original
        // deadline as a ceiling even if UTC is adjusted backwards.
        if now.monotonic >= self.monotonic || now.wall >= self.wall {
            return Err(expired());
        }
        Ok(())
    }
}

pub(in crate::update) struct VerifiedRelease {
    #[cfg(target_os = "linux")]
    pub(super) dispatch: WorkerUpdateJobDispatch,
    pub(super) manifest: UpdateManifest,
    pub(super) pointer: CurrentReleasePointer,
    pub(super) job_id: String,
    pub(super) resume_installed: bool,
    deadline: Deadline,
    shutdown: CancelToken,
}

impl VerifiedRelease {
    pub(super) fn new(
        verified: VerifiedUpdate,
        dispatch: &WorkerUpdateJobDispatch,
        started: VerificationStart,
        shutdown: CancelToken,
    ) -> Result<Self, UpdateFailure> {
        let manifest = verified.manifest;
        let manifest_hash = manifest_hash_prefixed(&manifest)?;
        let pointer = CurrentReleasePointer {
            release_id: release_id_for(&manifest, &manifest_hash),
            version: manifest.target_version.clone(),
            commit: manifest.expected_commit.clone(),
            manifest_hash,
        };
        let deadline = started.deadline(manifest.expires_at)?;
        let release = Self {
            #[cfg(target_os = "linux")]
            dispatch: dispatch.clone(),
            manifest,
            pointer,
            job_id: dispatch.job_id.clone(),
            resume_installed: dispatch.status == UpdateJobStatus::Installed,
            deadline,
            shutdown,
        };
        release.check_time()?;
        Ok(release)
    }

    pub(super) fn check_time(&self) -> Result<(), UpdateFailure> {
        // A dropped spawn_blocking handle does not stop the thread. Check
        // both the signed validity window and the worker's continued consent
        // at every stage, including before publishing either launch pointer.
        if self.shutdown.is_cancelled() {
            return Err(super::cancelled());
        }
        self.deadline.check()
    }

    pub(super) fn verify_files(&self, root: &Path, cap: u64) -> Result<(), UpdateFailure> {
        self.check_time()?;
        let dir = release_dir(root, &self.pointer.release_id);
        if !directory(root)
            || !directory(&root.join("releases"))
            || !directory(&dir)
            || read_pointer(&dir.join("manifest.json"))?.as_ref() != Some(&self.pointer)
        {
            return Err(conflict());
        }
        let manifest = &self.manifest;
        let verify = |relative: &str, size: u64, expected: &Sha256Hash| {
            if size > cap {
                return Err(conflict());
            }
            let path = dir.join(relative);
            if !path.starts_with(&dir)
                || path
                    .ancestors()
                    .skip(1)
                    .take_while(|parent| *parent != dir)
                    .any(|parent| !directory(parent))
                || regular(&path).map_err(|_| conflict())?.len() != size
            {
                return Err(conflict());
            }
            let mut reader = fs::File::open(path)
                .map_err(|_| conflict())?
                .take(size.saturating_add(1));
            let mut hash = Sha256::new();
            if io::copy(&mut reader, &mut hash).map_err(|_| conflict())? != size
                || format!("sha256:{:x}", hash.finalize()) != expected.as_str()
            {
                return Err(conflict());
            }
            self.check_time()
        };
        verify(
            "worker/atrium-worker",
            manifest.worker.size_bytes,
            &manifest.worker.sha256,
        )?;
        for item in &manifest.renderers {
            let name = renderer_component_name(item.name);
            verify(
                &format!("renderers/{name}/adapter"),
                item.size_bytes,
                &item.sha256,
            )?;
        }
        for item in &manifest.dependencies {
            let name = sanitize_component(&item.name)?;
            verify(
                &format!("dependencies/{name}/bundle"),
                item.size_bytes,
                &item.sha256,
            )?;
        }
        Ok(())
    }
}

fn expired() -> UpdateFailure {
    UpdateFailure::from_verification("verified", UpdateVerificationFailure::ExpiredManifest)
}

pub(super) fn conflict() -> UpdateFailure {
    UpdateFailure::new(
        "installed",
        "install_conflict",
        "The local release no longer matches the verified update.",
        false,
    )
}

// Missing is valid on a first install. Unreadable, aliased or malformed
// metadata must never be treated as permission to overwrite an existing file.
pub(super) fn read_pointer(path: &Path) -> Result<Option<CurrentReleasePointer>, UpdateFailure> {
    const LIMIT: u64 = 4096;
    match regular(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Ok(meta) if meta.len() <= LIMIT => {}
        _ => return Err(conflict()),
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|_| conflict())?;
    if bytes.len() as u64 > LIMIT {
        return Err(conflict());
    }
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|_| conflict())
}

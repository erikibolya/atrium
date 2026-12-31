//! Serialize local pointer changes and consume restart permission before handoff.
//! Uncertain handoffs require manual recovery. Never retry a possibly completed exit.

use super::{
    CurrentReleasePointer, UpdateFailure, VerifiedRelease, conflict, install_io, release_dir,
};
use crate::cleanup::cargo::{directory, regular};
use crate::config::worker_version;
use atrium_contracts::updates::SemVer;
use fs2::FileExt;
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

pub(super) fn lock(root: &Path) -> Result<File, UpdateFailure> {
    if !directory(root) {
        return Err(conflict());
    }
    let path = root.join("delivery.lock");
    let file = match File::create_new(&path) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            regular(&path).map_err(|_| conflict())?;
            File::options()
                .write(true)
                .open(path)
                .map_err(|_| conflict())?
        }
        Err(_) => return Err(install_io()),
    };
    file.try_lock_exclusive().map_err(|_| conflict())?;
    Ok(file)
}

pub(super) fn receipt(root: &Path, release: &VerifiedRelease) -> PathBuf {
    root.join(format!("restart-{}", &release.pointer.manifest_hash[7..]))
}

pub(super) fn same_job(root: &Path, release: &VerifiedRelease) -> Result<(), UpdateFailure> {
    let dir = release_dir(root, &release.pointer.release_id);
    let path = dir.join("delivery");
    if !directory(&root.join("releases"))
        || !directory(&dir)
        || regular(&path).map_err(|_| conflict())?.len() != 36
    {
        return Err(conflict());
    }
    let mut id = [0; 36];
    File::open(path)
        .and_then(|mut f| f.read_exact(&mut id))
        .map_err(|_| conflict())?;
    if id != release.job_id.as_bytes() {
        return Err(conflict());
    }
    Ok(())
}

// Require a strictly higher numeric core. This deliberately refuses ambiguous
// same-core prerelease/build changes instead of relying on lexical ordering.
fn core(version: &str) -> Result<(u64, u64, u64), UpdateFailure> {
    let v = SemVer::parse(version).ok_or_else(conflict)?;
    Ok((v.major, v.minor, v.patch))
}

pub(super) fn check_upgrade(release: &VerifiedRelease) -> Result<(), UpdateFailure> {
    if core(&release.pointer.version)? <= core(worker_version())? {
        return Err(conflict());
    }
    Ok(())
}

pub(super) fn check(
    root: &Path,
    release: &VerifiedRelease,
    previous: Option<&CurrentReleasePointer>,
) -> Result<(), UpdateFailure> {
    if !matches!(fs::symlink_metadata(receipt(root, release)), Err(e) if e.kind() == ErrorKind::NotFound)
    {
        return Err(conflict());
    }
    check_upgrade(release)?;
    if let Some(old) = previous {
        if old == &release.pointer {
            return same_job(root, release);
        }
        if core(&release.pointer.version)? <= core(&old.version)? {
            return Err(conflict());
        }
    }
    Ok(())
}

pub(super) fn consume(root: &Path, release: &VerifiedRelease) -> Result<(), UpdateFailure> {
    same_job(root, release)?;
    let mut file = File::create_new(receipt(root, release)).map_err(|_| conflict())?;
    file.write_all(release.job_id.as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|_| install_io())?;
    #[cfg(unix)]
    File::open(root)
        .and_then(|dir| dir.sync_all())
        .map_err(|_| install_io())?;
    Ok(())
}

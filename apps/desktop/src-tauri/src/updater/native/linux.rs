//! Replace only Atrium's per-user ELF. No package manager, shell or elevated helper.
use std::ffi::{CStr, CString};
use std::fs::{self, File, Permissions};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use nix::fcntl::OFlag;
use nix::spawn::{posix_spawn, PosixSpawnAttr, PosixSpawnFileActions};
use nix::sys::signal::{kill, Signal};
use nix::sys::stat::Mode;
use nix::sys::wait::{waitpid, WaitPidFlag, WaitStatus};
use nix::unistd::{execv, pipe2};
use rustix::fs::{flock, renameat_with, FlockOperation, RenameFlags};
use tempfile::{NamedTempFile, TempPath};

use super::{ChannelManifest, DesktopTarget, Reject};
use crate::updater::sha256_hex;
use crate::version::{DesktopVersionView, SERVICE_NAME};

const INSTALL: &str = ".local/opt/atrium/atrium-desktop";

fn private_executable(path: &Path) -> io::Result<fs::Metadata> {
    let meta = path.symlink_metadata()?;
    if !meta.is_file()
        || meta.nlink() != 1
        || meta.uid() != rustix::process::geteuid().as_raw()
        || meta.mode() & 0o7777 != 0o700
    {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(meta)
}

fn validate_install(home: &Path, running: &Path) -> io::Result<PathBuf> {
    let path = home.join(INSTALL);
    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let meta = dir.symlink_metadata()?;
    if !home.is_absolute()
        || !meta.is_dir()
        || meta.uid() == 0
        || meta.uid() != rustix::process::geteuid().as_raw()
        || meta.mode() & 0o7777 != 0o700
        || path.canonicalize()? != path
    {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let installed = private_executable(&path)?;
    let active = running.metadata()?;
    if (installed.dev(), installed.ino()) != (active.dev(), active.ino()) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(path)
}

pub(super) fn installed_path() -> io::Result<PathBuf> {
    let home = std::env::var_os("HOME").ok_or(io::ErrorKind::NotFound)?;
    validate_install(Path::new(&home), Path::new("/proc/self/exe"))
}

fn check_identity(info: &DesktopVersionView, release: &ChannelManifest) -> Result<(), Reject> {
    if info.service != SERVICE_NAME || info.version != release.version {
        return Err(Reject::VersionMismatch);
    }
    if info.build_commit.as_deref() != Some(release.commit.as_str())
        || info.build_commit_label != release.commit
    {
        return Err(Reject::CommitMismatch);
    }
    if info.channel.as_str() != release.channel.as_str() {
        return Err(Reject::ChannelNotAllowed);
    }
    Ok(())
}

// Both calls execute an open, verified inode. No PATH search, shell fallback,
// command line from IPC or forwarded arguments from the previous invocation.
fn executable(file: &File) -> CString {
    CString::new(format!("/proc/self/fd/{}", file.as_raw_fd())).expect("numeric descriptor")
}

fn restart_process(file: &File, path: &Path) -> io::Error {
    let Ok(name) = CString::new(path.as_os_str().as_bytes()) else {
        return io::ErrorKind::InvalidInput.into();
    };
    execv(&executable(file), &[name]).unwrap_err().into()
}

// Probe with an empty environment. The loader must be able to start the signed
// binary before any installed file changes. Cap both output and lifetime.
fn probe(file: &File) -> io::Result<DesktopVersionView> {
    let (reader, writer) = pipe2(OFlag::O_CLOEXEC | OFlag::O_NONBLOCK)?;
    let mut actions = PosixSpawnFileActions::init()?;
    actions.add_open(0, "/dev/null", OFlag::O_RDONLY, Mode::empty())?;
    actions.add_open(2, "/dev/null", OFlag::O_WRONLY, Mode::empty())?;
    actions.add_dup2(writer.as_raw_fd(), 1)?;
    let env: [&CStr; 0] = [];
    let child = posix_spawn(
        executable(file).as_c_str(),
        &actions,
        &PosixSpawnAttr::init()?,
        &[c"atrium-desktop", c"--version"],
        &env,
    )?;
    drop(writer);
    let start = Instant::now();
    loop {
        match waitpid(child, Some(WaitPidFlag::WNOHANG)) {
            Ok(WaitStatus::Exited(_, 0)) => break,
            Ok(WaitStatus::StillAlive) | Err(nix::errno::Errno::EINTR) => {}
            Ok(_) => return Err(io::ErrorKind::InvalidData.into()),
            Err(error) => return Err(error.into()),
        }
        if start.elapsed() >= Duration::from_secs(5) {
            let _ = kill(child, Signal::SIGKILL);
            let _ = waitpid(child, None);
            return Err(io::ErrorKind::TimedOut.into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut bytes = Vec::new();
    File::from(reader).take(4097).read_to_end(&mut bytes)?;
    if bytes.len() > 4096 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    serde_json::from_slice(&bytes).map_err(Into::into)
}

pub(super) struct Staged {
    current: PathBuf,
    candidate: TempPath,
    digest: String,
}

pub(super) fn stage(bytes: &[u8], release: &ChannelManifest) -> Result<Staged, Reject> {
    let current = installed_path().map_err(|_| Reject::InstallFailed)?;
    let platform = release
        .platforms
        .get(DesktopTarget::LinuxElf.key())
        .ok_or(Reject::UnknownPlatform)?;
    DesktopTarget::LinuxElf.check_format(bytes)?;
    let write = || -> io::Result<TempPath> {
        let mut file = NamedTempFile::new_in(current.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
        file.write_all(bytes)?;
        file.as_file()
            .set_permissions(Permissions::from_mode(0o700))?;
        file.as_file().sync_all()?;
        Ok(file.into_temp_path())
    };
    let candidate = write().map_err(|_| Reject::InstallFailed)?;
    let staged = Staged {
        current,
        candidate,
        digest: platform.sha256.clone(),
    };
    let verified = staged.verify().map_err(|_| Reject::HashMismatch)?;
    check_identity(
        &probe(&verified).map_err(|_| Reject::InstallFailed)?,
        release,
    )?;
    Ok(staged)
}

impl Staged {
    fn verify(&self) -> io::Result<File> {
        let meta = private_executable(&self.candidate)?;
        let file = File::options()
            .read(true)
            .custom_flags((OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK).bits())
            .open(&self.candidate)?;
        let opened = file.metadata()?;
        if (opened.dev(), opened.ino()) != (meta.dev(), meta.ino())
            || meta.len() > 128 * 1024 * 1024
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut bytes = Vec::new();
        (&file).take(meta.len() + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 != meta.len() || sha256_hex(&bytes) != self.digest {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(file)
    }

    pub(super) fn restart(self) -> Result<(), Reject> {
        self.replace(installed_path, restart_process)
            .map_err(|_| Reject::InstallFailed)
    }

    fn replace(
        self,
        validate: impl FnOnce() -> io::Result<PathBuf>,
        exec: impl FnOnce(&File, &Path) -> io::Error,
    ) -> io::Result<()> {
        let dir = File::open(self.current.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
        flock(&dir, FlockOperation::NonBlockingLockExclusive)?;
        let verified = self.verify()?;
        let live = validate()?;
        if live != self.current || self.candidate.parent() != live.parent() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let previous = live.with_extension("previous");
        match private_executable(&previous) {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let exchange = |other: &Path| -> io::Result<()> {
            let a = live.file_name().ok_or(io::ErrorKind::InvalidInput)?;
            let b = other.file_name().ok_or(io::ErrorKind::InvalidInput)?;
            Ok(renameat_with(&dir, a, &dir, b, RenameFlags::EXCHANGE)?)
        };
        // The live name always resolves to one complete executable. A successful
        // exec replaces this process (same PID) and leaves one recovery copy.
        // Disarm automatic deletion before the file can hold the running image.
        let candidate = self.candidate.keep().map_err(|err| err.error)?;
        if let Err(error) = exchange(&candidate) {
            fs::remove_file(candidate)?;
            return Err(error);
        }
        if let Err(error) = fs::rename(&candidate, &previous) {
            exchange(&candidate)?;
            fs::remove_file(candidate)?;
            return Err(error);
        }
        let check_live = || -> io::Result<()> {
            let installed = private_executable(&live)?;
            let expected = verified.metadata()?;
            if (installed.dev(), installed.ino()) != (expected.dev(), expected.ino()) {
                return Err(io::ErrorKind::InvalidData.into());
            }
            dir.sync_all()
        };
        let error = match check_live() {
            Ok(()) => exec(&verified, &live),
            Err(error) => error,
        };
        exchange(&previous)?;
        fs::remove_file(previous)?;
        dir.sync_all()?;
        Err(error)
    }
}

#[cfg(test)]
mod tests;

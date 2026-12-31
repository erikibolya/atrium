//! Directory guards. Only the store itself is private; never rewrite a
//! profile, app-data directory, shared temp directory or volume root.
use super::{path_rejected, storage_error, CaptureResult};
use std::fs;
use std::path::{Component, Path, PathBuf};

pub(super) struct Directory {
    pub path: PathBuf,
    #[cfg(target_os = "linux")]
    _fd: fs::File,
    #[cfg(windows)]
    _handles: Vec<fs::File>,
}

#[cfg(windows)]
pub(super) fn create(path: &Path) -> CaptureResult<()> {
    super::privacy::create_directory(path).map_err(|_| storage_error())
}

#[cfg(not(windows))]
pub(super) fn create(path: &Path) -> CaptureResult<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path).map_err(|_| storage_error())
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use rustix::fs::{mkdirat, open, openat, Mode, OFlags};
    use rustix::io::Errno;
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::MetadataExt;

    const FLAGS: OFlags = OFlags::PATH
        .union(OFlags::DIRECTORY)
        .union(OFlags::NOFOLLOW)
        .union(OFlags::CLOEXEC);

    pub(super) fn owner(meta: &fs::Metadata) -> bool {
        meta.uid() == rustix::process::geteuid().as_raw()
    }

    fn validate(meta: &fs::Metadata, user: bool, private: bool) -> CaptureResult<()> {
        // A sticky system temp directory protects an owned next component.
        // No such exception applies at or below the app-data boundary.
        let sticky = !user && meta.uid() == 0 && meta.mode() & 0o1000 != 0;
        if (!owner(meta) && (user || meta.uid() != 0))
            || (!sticky && meta.mode() & 0o022 != 0)
            || (private && meta.mode() & 0o077 != 0)
        {
            return Err(path_rejected());
        }
        Ok(())
    }

    impl Directory {
        // Only this internally constructed procfs link is followed. Every
        // caller-controlled component is a single NOFOLLOW lookup. Keeping
        // the descriptor alive anchors read_dir, rename and unlink as well.
        fn pinned(file: fs::File) -> Self {
            Self {
                path: PathBuf::from(format!("/proc/self/fd/{}", file.as_raw_fd())),
                _fd: file,
            }
        }

        pub(in super::super) fn root(app: &Path, root: &Path) -> CaptureResult<Self> {
            if !app.is_absolute() || app.file_name().is_none() || !root.starts_with(app) {
                return Err(path_rejected());
            }
            let mut parent =
                fs::File::from(open("/", FLAGS, Mode::empty()).map_err(|_| storage_error())?);
            let mut prefix = PathBuf::from("/");
            let drafts = app.join("capture/drafts");
            for component in root.components().skip(1) {
                let Component::Normal(name) = component else {
                    return Err(path_rejected());
                };
                prefix.push(name);
                let user = prefix.starts_with(app);
                let private = prefix == root || prefix.starts_with(&drafts);
                let fd = match openat(&parent, name, FLAGS, Mode::empty()) {
                    Err(Errno::NOENT) => {
                        match mkdirat(&parent, name, Mode::RWXU) {
                            Ok(()) | Err(Errno::EXIST) => {}
                            Err(_) => return Err(storage_error()),
                        }
                        openat(&parent, name, FLAGS, Mode::empty()).map_err(|_| path_rejected())?
                    }
                    result => result.map_err(|_| path_rejected())?,
                };
                parent = fd.into();
                let meta = parent.metadata().map_err(|_| storage_error())?;
                validate(&meta, user, private)?;
            }
            Ok(Self::pinned(parent))
        }

        pub(in super::super) fn child(path: &Path, _protect: bool) -> CaptureResult<Self> {
            let file =
                fs::File::from(open(path, FLAGS, Mode::empty()).map_err(|_| path_rejected())?);
            validate(&file.metadata().map_err(|_| storage_error())?, true, true)?;
            Ok(Self::pinned(file))
        }
    }
}

#[cfg(target_os = "linux")]
pub(super) fn private_file(meta: &fs::Metadata) -> CaptureResult<()> {
    use std::os::unix::fs::MetadataExt;
    if !linux::owner(meta) || meta.mode() & 0o077 != 0 {
        return Err(path_rejected());
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
impl Directory {
    pub(super) fn root(app: &Path, root: &Path) -> CaptureResult<Self> {
        if !app.is_absolute() || app.file_name().is_none() || !root.starts_with(app) {
            return Err(path_rejected());
        }
        let mut path = PathBuf::new();
        #[cfg(windows)]
        let mut handles = Vec::new();
        for component in root.components() {
            path.push(component);
            match component {
                Component::RootDir | Component::Prefix(_) => continue,
                Component::Normal(_) => {}
                _ => return Err(path_rejected()),
            }
            #[cfg(windows)]
            let private = path == root || path.starts_with(app.join("capture/drafts"));
            if let Err(error) = fs::symlink_metadata(&path) {
                if error.kind() != std::io::ErrorKind::NotFound {
                    return Err(storage_error());
                }
                #[cfg(windows)]
                let created = if private {
                    create(&path)
                } else {
                    fs::create_dir(&path).map_err(|_| storage_error())
                };
                #[cfg(not(windows))]
                let created = create(&path);
                if created.is_err() && !super::check_not_symlink(&path)? {
                    return Err(storage_error());
                }
            }
            #[cfg(windows)]
            {
                handles.push(
                    super::privacy::directory_guard(&path, path.starts_with(app), private)
                        .map_err(|_| storage_error())?,
                );
            }
            #[cfg(not(windows))]
            super::check_not_symlink(&path)?;
        }
        Ok(Self {
            path,
            #[cfg(windows)]
            _handles: handles,
        })
    }

    pub(super) fn child(path: &Path, _protect: bool) -> CaptureResult<Self> {
        #[cfg(not(windows))]
        super::check_not_symlink(path)?;
        Ok(Self {
            path: path.to_owned(),
            #[cfg(windows)]
            _handles: vec![super::privacy::directory_guard(path, true, _protect)
                .map_err(|_| storage_error())?],
        })
    }
}

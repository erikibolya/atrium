use super::*;
use crate::version::BuildChannel;
use std::os::unix::fs::symlink;

fn setup() -> (tempfile::TempDir, PathBuf) {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join(INSTALL);
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir).unwrap();
    fs::set_permissions(dir, Permissions::from_mode(0o700)).unwrap();
    fs::write(&path, b"old version").unwrap();
    fs::set_permissions(&path, Permissions::from_mode(0o700)).unwrap();
    (home, path)
}

fn pending(path: &Path) -> Staged {
    let mut file = NamedTempFile::new_in(path.parent().unwrap()).unwrap();
    file.write_all(b"new version").unwrap();
    file.as_file()
        .set_permissions(Permissions::from_mode(0o700))
        .unwrap();
    Staged {
        current: path.to_owned(),
        candidate: file.into_temp_path(),
        digest: sha256_hex(b"new version"),
    }
}

#[test]
fn linux_binds_the_private_install_to_the_running_inode() {
    let (home, path) = setup();
    let running = File::open(&path).unwrap();
    let fd = PathBuf::from(format!(
        "/proc/self/fd/{}",
        std::os::fd::AsRawFd::as_raw_fd(&running)
    ));
    let validate = || validate_install(home.path(), &fd);
    assert_eq!(validate().unwrap(), path);
    fs::set_permissions(path.parent().unwrap(), Permissions::from_mode(0o755)).unwrap();
    assert!(validate().is_err());
    fs::set_permissions(path.parent().unwrap(), Permissions::from_mode(0o700)).unwrap();
    let other = home.path().join("outside");
    fs::hard_link(&path, &other).unwrap();
    assert!(validate().is_err());
    fs::remove_file(&path).unwrap();
    symlink(&other, &path).unwrap();
    assert!(validate().is_err());
    fs::remove_file(&path).unwrap();
    fs::copy(&other, &path).unwrap();
    assert!(
        validate().is_err(),
        "an identical copy is not the running file"
    );
}

#[test]
fn linux_refuses_tampering_unsafe_recovery_paths_lost_ownership_and_contention() {
    let (home, path) = setup();
    let no_exec = |_: &File, _: &Path| panic!("unverified executable was launched");
    let validate = || validate_install(home.path(), &path);
    let staged = pending(&path);
    fs::write(&staged.candidate, b"bad version").unwrap();
    assert!(staged.replace(validate, no_exec).is_err());
    assert!(pending(&path)
        .replace(|| Ok(path.with_extension("other")), no_exec)
        .is_err());
    let previous = path.with_extension("previous");
    symlink(&path, &previous).unwrap();
    assert!(pending(&path).replace(validate, no_exec).is_err());
    assert!(previous.is_symlink());
    fs::remove_file(previous).unwrap();
    let held = File::open(path.parent().unwrap()).unwrap();
    flock(&held, FlockOperation::NonBlockingLockExclusive).unwrap();
    assert!(pending(&path).replace(validate, no_exec).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"old version");
    assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
}

#[test]
fn linux_restores_the_original_inode_when_exec_fails() {
    let (home, path) = setup();
    let original = private_executable(&path).unwrap().ino();
    let previous = path.with_extension("previous");
    fs::write(&previous, b"older version").unwrap();
    fs::set_permissions(&previous, Permissions::from_mode(0o700)).unwrap();
    let error = pending(&path)
        .replace(
            || validate_install(home.path(), &path),
            |file, live| {
                assert_eq!(fs::read(live).unwrap(), b"new version");
                assert_eq!(private_executable(&previous).unwrap().ino(), original);
                fs::set_permissions(live, Permissions::from_mode(0o600)).unwrap();
                restart_process(file, live)
            },
        )
        .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(fs::read(&path).unwrap(), b"old version");
    assert_eq!(private_executable(&path).unwrap().ino(), original);
    assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
}

#[test]
fn linux_requires_the_exact_embedded_identity_before_exchange() {
    let manifest = super::super::tests::manifest();
    let info = DesktopVersionView {
        service: SERVICE_NAME.to_string(),
        version: manifest.version.clone(),
        build_commit: Some(manifest.commit.clone()),
        build_commit_label: manifest.commit.clone(),
        channel: BuildChannel::Stable,
    };
    assert_eq!(check_identity(&info, &manifest), Ok(()));
    for field in ["service", "version", "commit", "label", "channel"] {
        let mut bad = info.clone();
        match field {
            "service" => bad.service = "other".into(),
            "version" => bad.version = "0.2.1".into(),
            "commit" => bad.build_commit = Some(manifest.commit[..7].to_owned()),
            "label" => bad.build_commit_label = "unknown".into(),
            _ => bad.channel = BuildChannel::Dev,
        }
        assert!(check_identity(&bad, &manifest).is_err(), "{field}");
    }
}

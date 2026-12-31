//! Publish complete credentials without ever replacing a destination or following a symlink.
use std::{
    fs::{self, File},
    io::{self, BufRead, Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::PathBuf,
    time::Duration,
};

use serde_json::json;
use tokio::sync::oneshot;
use uuid::Uuid;

pub(super) struct PrivateFile {
    path: PathBuf,
    file: File,
}

impl Drop for PrivateFile {
    fn drop(&mut self) {
        if let (Ok(original), Ok(current)) = (self.file.metadata(), self.path.symlink_metadata())
            && current.dev() == original.dev()
            && current.ino() == original.ino()
        {
            let _ = fs::remove_file(&self.path);
        }
    }
}

pub(super) fn publish(
    path: PathBuf,
    fixture: &super::Fixture,
    tester: Option<&str>,
) -> io::Result<PrivateFile> {
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    if !path.is_absolute()
        || parent.canonicalize()? != parent
        || parent.metadata()?.mode() & 0o077 != 0
    {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let temp = parent.join(format!(".ready-{}", Uuid::now_v7()));
    let file = File::options()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&temp)?;
    let mut staged = PrivateFile { path: temp, file };
    let metadata = staged.file.metadata()?;
    if metadata.mode() & 0o777 != 0o600 || metadata.uid() != parent.metadata()?.uid() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let mut payload = json!({
        "serverUrl": fixture.url, "token": fixture.token, "projectId": fixture.project
    });
    if let Some(tester) = tester {
        payload["testerToken"] = json!(tester);
    }
    staged.file.write_all(&serde_json::to_vec(&payload)?)?;
    staged.file.sync_all()?;
    let file = staged.file.try_clone()?;
    // link(2) fails atomically on EEXIST, including for a dangling symlink.
    fs::hard_link(&staged.path, &path)?;
    Ok(PrivateFile { path, file })
}

pub(super) async fn wait_for_finish() -> bool {
    // A Tokio blocking task reading an open stdin would hold up runtime shutdown on timeout.
    let (send, receive) = oneshot::channel();
    std::thread::spawn(move || {
        let mut line = Vec::new();
        let confirmed = io::stdin()
            .lock()
            .take(8)
            .read_until(b'\n', &mut line)
            .is_ok()
            && matches!(line.as_slice(), b"finish\n" | b"finish");
        let _ = send.send(confirmed);
    });
    matches!(
        tokio::time::timeout(Duration::from_secs(300), receive).await,
        Ok(Ok(true))
    )
}

pub(super) fn check_publication(fixture: &super::Fixture) {
    use std::os::unix::fs::{DirBuilderExt, symlink};

    // TestApp owns this directory and cleans it up on unwind.
    let dir = fixture.app.artifact_root.join("private");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)
        .unwrap();
    let dir = dir.canonicalize().unwrap();
    let path = dir.join("ready.json");
    let guard = publish(path.clone(), fixture, None).unwrap();
    assert_eq!(path.symlink_metadata().unwrap().mode() & 0o777, 0o600);
    assert!(publish(path.clone(), fixture, None).is_err());
    let payload: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    // Keep even disposable credentials out of assertion failure output.
    let token_matches = payload["token"].as_str() == Some(fixture.token.as_str());
    assert!(
        token_matches,
        "credential handoff did not match the fixture"
    );
    assert_eq!(payload["serverUrl"], fixture.url);
    assert_eq!(payload["projectId"], json!(fixture.project));
    assert!(payload.get("testerToken").is_none());
    drop(guard);
    assert!(!path.try_exists().unwrap());
    let target = dir.join("missing");
    symlink(&target, &path).unwrap();
    assert!(publish(path.clone(), fixture, None).is_err());
    assert!(path.is_symlink() && !target.try_exists().unwrap());
    fs::remove_file(path).unwrap();
    assert_eq!(dir.read_dir().unwrap().count(), 0);
    fs::remove_dir(dir).unwrap();
}

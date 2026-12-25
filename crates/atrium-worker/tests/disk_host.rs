//! Exercise the native host companion against disposable Git worktrees.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(root)
        .args([
            "-c",
            "user.email=test@example.test",
            "-c",
            "user.name=Test",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn old(path: &Path, bytes: &[u8]) {
    fs::write(path, bytes).unwrap();
    age_file(path);
}

fn age_file(path: &Path) {
    fs::OpenOptions::new()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_hours(48))
        .unwrap();
}

fn age(path: &Path) {
    for entry in fs::read_dir(path).unwrap() {
        let child = entry.unwrap().path();
        if child.is_dir() {
            age(&child);
        } else {
            age_file(&child);
        }
    }
}

fn target(path: &Path) {
    let profile = path.join("debug");
    fs::create_dir_all(profile.join("build")).unwrap();
    fs::create_dir_all(profile.join("incremental")).unwrap();
    fs::write(
        path.join("CACHEDIR.TAG"),
        "Signature: 8a477f597d28d172789f06886806bc55\n",
    )
    .unwrap();
    old(&path.join(".rustc_info.json"), b"{}");
    old(&profile.join(".cargo-lock"), b"");
    old(&profile.join(".cargo-artifact-lock"), b"");
    old(&profile.join("build/output"), &vec![13; 128 * 1024]);
    old(&profile.join("incremental/cache.bin"), b"temp");
    fs::write(profile.join("desktop.exe"), "keep").unwrap();
    fs::write(path.join("hand-written.ps1"), "keep").unwrap();
}

fn repository_path(now: SystemTime) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    std::env::temp_dir().join(format!(
        "atrium-host-{}-{:x}-{}",
        std::process::id(),
        now.duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
        NEXT.fetch_add(1, Ordering::Relaxed),
    ))
}

#[test]
fn parallel_host_fixtures_are_distinct_within_one_clock_tick() {
    let tick = SystemTime::now();
    assert_ne!(repository_path(tick), repository_path(tick));
}

fn test_repo(names: &[&str]) -> PathBuf {
    let root = repository_path(SystemTime::now());
    let repo = root.join("repo");
    let state = root.join("state");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&repo).unwrap();
    fs::create_dir(&state).unwrap();
    git(&repo, &["init", "-q"]);
    fs::write(repo.join(".gitignore"), ".tools/\ntarget/\n").unwrap();
    git(&repo, &["add", ".gitignore"]);
    git(&repo, &["commit", "-qm", "base"]);
    for name in names {
        git(
            &repo,
            &[
                "worktree",
                "add",
                "-q",
                "--detach",
                &format!(".tools/{name}"),
            ],
        );
    }
    root
}

#[test]
fn host_publishes_actual_space_and_cleans_only_registered_ignored_unlocked_caches() {
    let root = test_repo(&["safe", "busy", "tracked", "linked", "other"]);
    let repo = root.join("repo");
    let state = root.join("state");
    let tools = repo.join(".tools");
    for name in ["safe", "busy", "tracked", "linked", "other", "unregistered"] {
        target(&tools.join(name).join("target"));
    }
    for path in [
        "target/repair",
        "target/desktop",
        "apps/desktop/src-tauri/target",
    ] {
        target(&tools.join("safe").join(path));
    }
    git(
        &tools.join("tracked"),
        &["add", "-f", "target/debug/build/output"],
    );
    let busy = fs::File::options()
        .read(true)
        .write(true)
        .open(tools.join("busy/target/debug/.cargo-artifact-lock"))
        .unwrap();
    busy.lock().unwrap();
    let outside = root.join("keep");
    old(&outside, b"preserve");
    fs::hard_link(&outside, tools.join("linked/target/debug/build/duplicate")).unwrap();
    old(&tools.join("other/target/debug/build/PG_VERSION"), b"17");
    old(
        &tools.join("other/target/debug/incremental/.env"),
        b"preserve",
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink(&root, tools.join("linked/target/debug/incremental/sub")).unwrap();
    let invoke = || {
        Command::new(env!("CARGO_BIN_EXE_atrium-worker"))
            .arg("--disk-host")
            .arg(&state)
            .arg("--repo")
            .arg(&repo)
            .arg("--once")
            .output()
            .unwrap()
    };
    let first = invoke();
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let sample: serde_json::Value =
        serde_json::from_slice(&fs::read(state.join("host-space.json")).unwrap()).unwrap();
    assert_eq!(sample.as_object().unwrap().len(), 2);
    assert!(sample["free_bytes"].as_u64().unwrap() > 0);
    assert!(
        sample["sampled_at"].as_u64().unwrap().abs_diff(
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_secs()
        ) < 120
    );
    for path in [
        "target",
        "target/repair",
        "target/desktop",
        "apps/desktop/src-tauri/target",
    ] {
        let safe = tools.join("safe").join(path);
        assert!(!safe.join("debug/build").exists(), "{}", safe.display());
        assert!(!safe.join("debug/incremental").exists());
        assert!(safe.join("debug/desktop.exe").exists());
        assert!(safe.join("hand-written.ps1").exists());
    }
    for name in ["busy", "tracked", "linked", "other", "unregistered"] {
        assert!(
            tools.join(name).join("target/debug/build/output").is_file(),
            "{name}"
        );
    }
    #[cfg(unix)]
    assert!(
        tools
            .join("linked/target/debug/incremental/sub")
            .is_symlink()
    );
    assert!(tools.join("other/target/debug/incremental/.env").is_file());
    assert_eq!(fs::read(&outside).unwrap(), b"preserve");
    drop(busy);
    assert!(invoke().status.success());
    assert!(!tools.join("busy/target/debug/build").exists());
    assert!(tools.join("tracked/target/debug/build/output").is_file());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn host_rejects_competing_publishers_and_unrelated_files() {
    let root = test_repo(&[]);
    let state = root.join("state");
    let invoke = || {
        Command::new(env!("CARGO_BIN_EXE_atrium-worker"))
            .arg("--disk-host")
            .arg(&state)
            .arg("--once")
            .output()
            .unwrap()
    };
    assert!(invoke().status.success());
    let guard = fs::File::options()
        .read(true)
        .write(true)
        .open(state.join("host-space.lock"))
        .unwrap();
    guard.lock().unwrap();
    assert!(!invoke().status.success());
    drop(guard);
    let dest = state.join("host-space.json");
    fs::hard_link(&dest, root.join("sample-copy")).unwrap();
    assert!(!invoke().status.success(), "refuse a hard-linked sample");
    fs::remove_file(root.join("sample-copy")).unwrap();
    fs::write(&dest, "other file").unwrap();
    assert!(!invoke().status.success());
    assert_eq!(fs::read(&dest).unwrap(), b"other file");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn host_reclaims_real_cargo_dependencies_without_removing_shared_binaries() {
    let root = test_repo(&["build"]);
    let repo = root.join("repo");
    let tree = repo.join(".tools/build");
    let debug = tree.join("target/debug");
    fs::create_dir_all(tree.join("src")).unwrap();
    fs::create_dir_all(tree.join("dep/src")).unwrap();
    fs::create_dir(tree.join("target")).unwrap();
    fs::write(tree.join("Cargo.toml"), "[workspace]\n[package]\nname='sample'\nversion='0.1.0'\nedition='2024'\n[dependencies]\ndep={path='dep'}\n").unwrap();
    fs::write(tree.join("src/main.rs"), "fn main() { dep::run(); }").unwrap();
    fs::write(
        tree.join("dep/Cargo.toml"),
        "[package]\nname='dep'\nversion='0.1.0'\nedition='2024'\n",
    )
    .unwrap();
    fs::write(tree.join("dep/src/lib.rs"), "pub fn run() {}").unwrap();
    let build = || {
        let output = Command::new(env!("CARGO"))
            .current_dir(&tree)
            .env("CARGO_INCREMENTAL", "0")
            .args(["build", "--offline", "--target-dir", "target"])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    build();
    let binary = debug.join(format!("sample{}", std::env::consts::EXE_SUFFIX));
    let original = fs::read(&binary).unwrap();
    let artifact = debug.join("build/dep");
    assert!(artifact.is_dir());
    age(&tree.join("target"));
    let result = Command::new(env!("CARGO_BIN_EXE_atrium-worker"))
        .arg("--disk-host")
        .arg(&root)
        .arg("--repo")
        .arg(&repo)
        .arg("--once")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(
        !artifact.exists(),
        "stale dependency survived: {}",
        String::from_utf8_lossy(&result.stdout)
    );
    assert_eq!(fs::read(&binary).unwrap(), original);
    build();
    assert!(artifact.is_dir());
    fs::remove_dir_all(root).unwrap();
}

//! P3-09 checkout sync worker integration tests against real temporary git repositories and bare
//! origin remotes: fast-forward non-force push, idempotent already-present/up-to-date, diverged
//! remote unchanged, protected branch/unsafe URL/credential rejection, dirty worktree untouched,
//! host git config sentinel untouched and secrets absent from errors.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::unreadable_literal
)]

mod p3_09_support;

use std::collections::BTreeMap;
use std::fs;

use atrium_contracts::updates::{RefSyncDecision, SyncFailureClass};
use atrium_worker::update::policy::WorkerUpdateConfig;
use atrium_worker::update::sync::{
    CheckoutSyncPolicy, CheckoutSyncRequest, CheckoutSyncService, SyncError,
};
use p3_09_support::{PROJECT_ID, TestEnv, WORKER_TOKEN, cli_path, extra_tool_dirs};

fn service(env: &TestEnv, allow_local_remote: bool) -> CheckoutSyncService {
    CheckoutSyncService::new(
        &env.services(),
        CheckoutSyncPolicy {
            allow_local_remote,
            credential_helper: None,
        },
    )
    .expect("sync service")
}

fn request(commit: &str) -> CheckoutSyncRequest {
    CheckoutSyncRequest {
        project_id: PROJECT_ID.to_owned(),
        target_branch: "dev".to_owned(),
        target_commit: commit.to_owned(),
    }
}

#[test]
fn fast_forward_sync_is_idempotent_and_leaves_dirty_worktree_and_sentinels_untouched() {
    let env = TestEnv::new();
    let (origin, base, initial) = env.init_repo_with_origin();
    let sentinel_home = env.fixture_home.join(".gitconfig");
    let sentinel_text = "[user]\n\tname = HOST_SENTINEL_DO_NOT_TOUCH\n";
    fs::write(&sentinel_home, sentinel_text).expect("sentinel");
    let backup_path = env.root.join("host-gitconfig-sentinel");
    fs::write(&backup_path, sentinel_text).expect("backup sentinel");
    let head_before = env
        .fixture_git_ok(&base, &["rev-parse", "HEAD"])
        .trim()
        .to_owned();
    assert_eq!(head_before, initial);

    let reviewed = env.commit_file(&base, "reviewed.txt", "reviewed change\n", "reviewed merge");
    assert_ne!(reviewed, initial);
    // Origin has not been updated by the local merge.
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(initial.as_str())
    );

    // Dirty the base repository working tree; sync must not touch it.
    let tracked = base.join("README.md");
    let untracked = base.join("builder-notes.txt");
    fs::write(&tracked, "dirty local edit\n").expect("dirty tracked");
    fs::write(&untracked, "untracked builder file\n").expect("untracked");
    let status_before = env.fixture_git_ok(
        &base,
        &["status", "--porcelain=v1", "--untracked-files=all"],
    );

    let sync = service(&env, true);
    let outcome = sync
        .sync_reviewed_commit(&request(&reviewed))
        .expect("fast-forward sync");
    assert_eq!(outcome.decision, RefSyncDecision::FastForward);
    assert!(outcome.pushed);
    assert!(!outcome.remote_unchanged);
    assert_eq!(outcome.remote_ref, "refs/heads/dev");
    assert_eq!(outcome.remote_head.as_deref(), Some(reviewed.as_str()));
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(reviewed.as_str())
    );

    // Dirty worktree contents/status and HEAD are untouched.
    assert_eq!(
        env.fixture_git_ok(
            &base,
            &["status", "--porcelain=v1", "--untracked-files=all"]
        ),
        status_before
    );
    assert_eq!(
        fs::read_to_string(&tracked).expect("read tracked"),
        "dirty local edit\n"
    );
    assert_eq!(
        fs::read_to_string(&untracked).expect("read untracked"),
        "untracked builder file\n"
    );
    assert_eq!(
        env.fixture_git_ok(&base, &["rev-parse", "HEAD"]).trim(),
        reviewed
    );

    // Host gitconfig sentinel files untouched (isolated git env, no config writes).
    assert_eq!(
        fs::read_to_string(&sentinel_home).expect("sentinel"),
        sentinel_text
    );
    assert_eq!(
        fs::read_to_string(&backup_path).expect("backup"),
        sentinel_text
    );

    // Repeated sync is idempotent: no push, remote already up to date, remote unchanged.
    let replay = sync
        .sync_reviewed_commit(&request(&reviewed))
        .expect("idempotent sync");
    assert_eq!(replay.decision, RefSyncDecision::UpToDate);
    assert!(!replay.pushed);
    assert!(replay.remote_unchanged);
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(reviewed.as_str())
    );
    assert_eq!(
        fs::read_to_string(&sentinel_home).expect("sentinel"),
        sentinel_text
    );
}

#[test]
fn remote_contains_reviewed_commit_succeeds_idempotently_and_diverged_fails_without_change() {
    let env = TestEnv::new();
    let (origin, base, _initial) = env.init_repo_with_origin();
    let commit_a = env.commit_file(&base, "a.txt", "a\n", "reviewed merge A");
    let sync = service(&env, true);
    let first = sync
        .sync_reviewed_commit(&request(&commit_a))
        .expect("push A");
    assert!(first.pushed);
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(commit_a.as_str())
    );

    // Advance origin/dev from another clone with commit B containing A.
    let clone = env.root.join("clone");
    env.fixture_git_ok(&env.root, &["clone", &cli_path(&origin), &cli_path(&clone)]);
    let commit_b = env.commit_file(&clone, "b.txt", "b\n", "later reviewed merge B");
    env.fixture_git_ok(&clone, &["push", "origin", "dev:refs/heads/dev"]);
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(commit_b.as_str())
    );

    // Syncing A again when remote already contains A is idempotent success (no push, remote stays B).
    let already = sync
        .sync_reviewed_commit(&request(&commit_a))
        .expect("already present");
    assert_eq!(already.decision, RefSyncDecision::AlreadyPresent);
    assert!(!already.pushed);
    assert!(already.remote_unchanged);
    assert_eq!(already.remote_head.as_deref(), Some(commit_b.as_str()));
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(commit_b.as_str())
    );

    // Create diverged commit C on base (both B and C descend from A but from different parents).
    let commit_c = env.commit_file(&base, "c.txt", "c\n", "diverged reviewed merge C");
    let diverged = sync
        .sync_reviewed_commit(&request(&commit_c))
        .expect_err("diverged must fail");
    assert_eq!(diverged.class(), SyncFailureClass::NeedsAttention);
    assert_eq!(diverged.code(), "remote_diverged");
    assert!(!diverged.retryable());
    // Remote is unchanged (no force, no delete, no history rewrite).
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(commit_b.as_str())
    );
    // Errors never include secrets or URLs.
    let rendered = format!("{diverged} {diverged:?}");
    assert!(!rendered.contains(WORKER_TOKEN));
    assert!(!rendered.contains("example.invalid"));
}

#[test]
fn protected_branch_unsafe_remote_and_credentials_are_rejected_without_remote_change() {
    let env = TestEnv::new();
    let (origin, base, initial) = env.init_repo_with_origin();
    let commit = env.commit_file(&base, "x.txt", "x\n", "reviewed merge");
    let sync = service(&env, true);

    // main/master targets are rejected before any push.
    for protected in ["main", "master", "refs/heads/main"] {
        let mut req = request(&commit);
        req.target_branch = protected.to_owned();
        let error = sync.sync_reviewed_commit(&req).expect_err("protected");
        assert_eq!(error.class(), SyncFailureClass::NeedsAttention);
        assert_eq!(error.code(), "protected_branch", "{protected}");
    }
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(initial.as_str())
    );

    // Embedded credential URL rejected without leaking the secret.
    env.fixture_git_ok(
        &base,
        &[
            "remote",
            "set-url",
            "origin",
            "https://user:TEST_P309_CRED_SECRET@example.invalid/org/repo.git",
        ],
    );
    let credential_error = sync
        .sync_reviewed_commit(&request(&commit))
        .expect_err("embedded credentials");
    assert_eq!(credential_error.class(), SyncFailureClass::NeedsAttention);
    assert_eq!(credential_error.code(), "embedded_credentials");
    let rendered = format!("{credential_error} {credential_error:?}");
    assert!(!rendered.contains("TEST_P309_CRED_SECRET"));
    assert!(!rendered.contains("user:"));
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(initial.as_str())
    );

    // Insecure scheme and unsafe ext forms rejected.
    for (url, expected_code) in [
        ("http://example.invalid/org/repo.git", "unsafe_remote_url"),
        ("ext::sh -c echo", "remote_config_error"),
    ] {
        env.fixture_git_ok(&base, &["remote", "set-url", "origin", url]);
        let error = sync
            .sync_reviewed_commit(&request(&commit))
            .expect_err("unsafe URL");
        assert_eq!(error.code(), expected_code, "{url}");
        assert_eq!(error.class(), SyncFailureClass::NeedsAttention);
    }

    // Strict production policy rejects local/file remotes; tests opt in explicitly.
    assert!(
        !WorkerUpdateConfig::from_lookup(&env.data_dir, &env.tmp_root, |name| {
            (name == "ATRIUM_WORKER_GIT_ALLOW_LOCAL_REMOTE").then(|| "0".to_owned())
        })
        .expect("config")
        .allow_local_remote
    );
    let origin_url = cli_path(&origin);
    env.fixture_git_ok(&base, &["remote", "set-url", "origin", &origin_url]);
    let strict = service(&env, false);
    let local_error = strict
        .sync_reviewed_commit(&request(&commit))
        .expect_err("local remote rejected");
    assert_eq!(local_error.code(), "local_remote_not_allowed");
    let file_url = format!("file://{}", origin_url.trim_start_matches('/'));
    env.fixture_git_ok(&base, &["remote", "set-url", "origin", &file_url]);
    let file_error = strict
        .sync_reviewed_commit(&request(&commit))
        .expect_err("file remote rejected");
    assert_eq!(file_error.code(), "local_remote_not_allowed");

    // No remote configured -> skipped/not-applicable.
    let env2 = TestEnv::new();
    let base2 = env2.repo_root.join(PROJECT_ID);
    fs::create_dir_all(&base2).expect("base2");
    env2.fixture_git_ok(&base2, &["init", "--initial-branch=dev"]);
    let commit2 = env2.commit_file(&base2, "only.txt", "only\n", "no remote commit");
    let no_remote = service(&env2, true)
        .sync_reviewed_commit(&request(&commit2))
        .expect_err("skipped");
    assert_eq!(no_remote.class(), SyncFailureClass::Skipped);
    assert_eq!(no_remote.code(), "no_remote_configured");

    // Missing reviewed commit -> needs attention, never pushes.
    let missing_commit = "d".repeat(40);
    env.fixture_git_ok(&base, &["remote", "set-url", "origin", &origin_url]);
    let missing = sync
        .sync_reviewed_commit(&request(&missing_commit))
        .expect_err("missing commit");
    assert_eq!(missing.class(), SyncFailureClass::NeedsAttention);
    assert_eq!(missing.code(), "local_commit_mismatch");
    let _ = extra_tool_dirs();
    let _: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let _: Option<SyncError> = None;
}

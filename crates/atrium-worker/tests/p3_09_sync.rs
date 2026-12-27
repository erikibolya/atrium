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

use atrium_contracts::updates::{
    RefSyncDecision, SyncFailureClass, protected_integration_branch_name,
};
use atrium_worker::update::policy::WorkerUpdateConfig;
use atrium_worker::update::sync::{
    CheckoutSyncPolicy, CheckoutSyncRequest, CheckoutSyncService, ProtectedIntegrationSyncRequest,
    ProtectedIntegrationVerifyRequest, SyncError,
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

fn request(commit: &str, origin: &std::path::Path) -> CheckoutSyncRequest {
    CheckoutSyncRequest {
        project_id: PROJECT_ID.to_owned(),
        target_branch: "dev".to_owned(),
        target_commit: commit.to_owned(),
        authorized_repository_url: cli_path(origin),
    }
}

struct ApprovedMerge {
    base: String,
    head: String,
    merge: String,
}

/// Creates a reviewed task branch commit on top of the current `dev` head and merges it into
/// `dev` with `--no-ff` (matching the worker `merge_to_default` shape).
fn approved_merge(
    env: &TestEnv,
    repo: &std::path::Path,
    branch: &str,
    file: &str,
    content: &str,
    message: &str,
) -> ApprovedMerge {
    let base = env
        .fixture_git_ok(repo, &["rev-parse", "HEAD"])
        .trim()
        .to_owned();
    env.fixture_git_ok(repo, &["checkout", "-b", branch]);
    let head = env.commit_file(repo, file, content, message);
    env.fixture_git_ok(repo, &["checkout", "dev"]);
    env.fixture_git_ok(repo, &["merge", "--no-ff", "--no-edit", branch]);
    let merge = env
        .fixture_git_ok(repo, &["rev-parse", "HEAD"])
        .trim()
        .to_owned();
    ApprovedMerge { base, head, merge }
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
        .sync_reviewed_commit(&request(&reviewed, &origin))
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
        .sync_reviewed_commit(&request(&reviewed, &origin))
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
        .sync_reviewed_commit(&request(&commit_a, &origin))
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
        .sync_reviewed_commit(&request(&commit_a, &origin))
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
        .sync_reviewed_commit(&request(&commit_c, &origin))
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
        let mut req = request(&commit, &origin);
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
        .sync_reviewed_commit(&request(&commit, &origin))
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
            .sync_reviewed_commit(&request(&commit, &origin))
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
        .sync_reviewed_commit(&request(&commit, &origin))
        .expect_err("local remote rejected");
    assert_eq!(local_error.code(), "local_remote_not_allowed");
    let file_url = format!("file://{}", origin_url.trim_start_matches('/'));
    env.fixture_git_ok(&base, &["remote", "set-url", "origin", &file_url]);
    let file_error = strict
        .sync_reviewed_commit(&request(&commit, &origin))
        .expect_err("file remote rejected");
    assert_eq!(file_error.code(), "local_remote_not_allowed");

    // No remote configured -> skipped/not-applicable.
    let env2 = TestEnv::new();
    let base2 = env2.repo_root.join(PROJECT_ID);
    fs::create_dir_all(&base2).expect("base2");
    env2.fixture_git_ok(&base2, &["init", "--initial-branch=dev"]);
    let commit2 = env2.commit_file(&base2, "only.txt", "only\n", "no remote commit");
    let origin_url_path = env2.root.join("origin2.git");
    let no_remote = service(&env2, true)
        .sync_reviewed_commit(&request(&commit2, &origin_url_path))
        .expect_err("skipped");
    assert_eq!(no_remote.class(), SyncFailureClass::Skipped);
    assert_eq!(no_remote.code(), "no_remote_configured");

    // Missing reviewed commit -> needs attention, never pushes.
    let missing_commit = "d".repeat(40);
    env.fixture_git_ok(&base, &["remote", "set-url", "origin", &origin_url]);
    let missing = sync
        .sync_reviewed_commit(&request(&missing_commit, &origin))
        .expect_err("missing commit");
    assert_eq!(missing.class(), SyncFailureClass::NeedsAttention);
    assert_eq!(missing.code(), "local_commit_mismatch");
    let _ = extra_tool_dirs();
    let _: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let _: Option<SyncError> = None;
}

#[test]
fn ssh_origin_login_is_compared_exactly_while_command_output_remains_redacted() {
    let env = TestEnv::new();
    let (origin, base, initial) = env.init_repo_with_origin();
    let sync = service(&env, false);
    let mut job = request(&"d".repeat(40), &origin);
    job.authorized_repository_url = "ssh://git@127.0.0.1:2222/org/repo.git".into();
    env.fixture_git_ok(
        &base,
        &[
            "remote",
            "set-url",
            "origin",
            &job.authorized_repository_url,
        ],
    );
    // Missing local commit stops before any remote connection, after both URL checks.
    let missing = sync.sync_reviewed_commit(&job).expect_err("missing commit");
    assert_eq!(missing.code(), "local_commit_mismatch");
    for login in ["other", "git:TEST_UNDISCLOSED"] {
        let changed = format!("ssh://{login}@127.0.0.1:2222/org/repo.git");
        env.fixture_git_ok(&base, &["remote", "set-url", "--push", "origin", &changed]);
        let error = sync
            .sync_reviewed_commit(&job)
            .expect_err("push URL changed");
        assert_eq!(error.class(), SyncFailureClass::NeedsAttention);
        assert!(matches!(
            error.code(),
            "remote_repository_mismatch" | "embedded_credentials" | "remote_config_error"
        ));
        assert!(!format!("{error:?}").contains(login));
    }
    env.fixture_git_ok(
        &base,
        &[
            "remote",
            "set-url",
            "--push",
            "origin",
            &job.authorized_repository_url,
        ],
    );
    env.fixture_git_ok(
        &base,
        &[
            "remote",
            "set-url",
            "--push",
            "--add",
            "origin",
            &job.authorized_repository_url,
        ],
    );
    let extra = sync
        .sync_reviewed_commit(&job)
        .expect_err("ambiguous multi-URL push");
    assert_eq!(extra.code(), "remote_repository_mismatch");
    assert_eq!(env.remote_head(&origin, "dev"), Some(initial));
}

#[test]
fn protected_integration_pushes_exact_commit_to_deterministic_branch_never_base_and_is_idempotent()
{
    let env = TestEnv::new();
    let (origin, base, initial) = env.init_repo_with_origin();
    let approved = approved_merge(
        &env,
        &base,
        "task-approved",
        "approved.txt",
        "approved change\n",
        "approved task commit",
    );
    let reviewed = approved.merge.clone();
    let branch = protected_integration_branch_name(None, &reviewed).expect("deterministic branch");
    assert_eq!(
        branch,
        format!("atrium/integration/{reviewed}"),
        "deterministic branch name is derived only from the approved commit"
    );
    let sync = service(&env, true);
    let request = ProtectedIntegrationSyncRequest {
        project_id: PROJECT_ID.to_owned(),
        authorized_repository_url: cli_path(&origin),
        base_branch: "dev".to_owned(),
        target_commit: reviewed.clone(),
        integration_branch: branch.clone(),
        reviewed_base_commit: approved.base.clone(),
        reviewed_head_commit: approved.head.clone(),
    };
    let outcome = sync
        .sync_protected_integration_branch(&request)
        .expect("push integration branch");
    assert!(outcome.pushed);
    assert!(!outcome.remote_unchanged);
    assert_eq!(outcome.integration_ref, format!("refs/heads/{branch}"));
    assert_eq!(outcome.integration_head.as_deref(), Some(reviewed.as_str()));
    assert_eq!(outcome.target_commit, reviewed);
    // The protected base branch is untouched: no direct push.
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(initial.as_str())
    );
    assert_eq!(
        env.remote_head(&origin, &branch).as_deref(),
        Some(reviewed.as_str())
    );

    // Retry/restart of the same approved commit is idempotent: no push, same branch head.
    let replay = sync
        .sync_protected_integration_branch(&request)
        .expect("idempotent integration push");
    assert!(!replay.pushed);
    assert!(replay.remote_unchanged);
    assert_eq!(replay.integration_head.as_deref(), Some(reviewed.as_str()));
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(initial.as_str())
    );

    // A deterministic branch that already points at foreign/different work is refused (no force).
    env.fixture_git_ok(&base, &["reset", "--hard", &initial]);
    let other_approved = approved_merge(
        &env,
        &base,
        "task-other",
        "other.txt",
        "other approved change\n",
        "other approved task commit",
    );
    let other = other_approved.merge.clone();
    let conflict_request = ProtectedIntegrationSyncRequest {
        project_id: PROJECT_ID.to_owned(),
        authorized_repository_url: cli_path(&origin),
        base_branch: "dev".to_owned(),
        target_commit: other.clone(),
        integration_branch: format!("atrium/integration/{other}"),
        reviewed_base_commit: other_approved.base.clone(),
        reviewed_head_commit: other_approved.head.clone(),
    };
    // Pre-seed the branch with a different commit to model tampering/concurrency.
    let tampered = env.commit_file(&base, "tampered.txt", "tampered\n", "tampered commit");
    env.fixture_git_ok(
        &base,
        &[
            "push",
            "--force",
            "origin",
            &format!(
                "{tampered}:refs/heads/{}",
                conflict_request.integration_branch
            ),
        ],
    );
    let conflict = sync
        .sync_protected_integration_branch(&conflict_request)
        .expect_err("branch conflict rejected");
    assert_eq!(conflict.class(), SyncFailureClass::NeedsAttention);
    assert_eq!(conflict.code(), "integration_branch_conflict");
    assert!(!conflict.retryable());
    assert_eq!(
        env.remote_head(&origin, &conflict_request.integration_branch)
            .as_deref(),
        Some(tampered.as_str()),
        "force push never rewrites the conflicting integration branch"
    );
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(initial.as_str())
    );

    // Protected/malformed targets never push: base branch == integration branch and main/master.
    for (base_branch, integration_branch, expected_code) in [
        ("dev", "dev", "protected_branch"),
        ("main", "atrium/integration/x", "protected_branch"),
        ("dev", "master", "protected_branch"),
        ("dev", "bad..branch", "invalid_branch"),
    ] {
        let invalid = ProtectedIntegrationSyncRequest {
            project_id: PROJECT_ID.to_owned(),
            authorized_repository_url: cli_path(&origin),
            base_branch: base_branch.to_owned(),
            target_commit: reviewed.clone(),
            integration_branch: integration_branch.to_owned(),
            reviewed_base_commit: approved.base.clone(),
            reviewed_head_commit: approved.head.clone(),
        };
        let error = sync
            .sync_protected_integration_branch(&invalid)
            .expect_err("invalid protected target");
        assert_eq!(error.class(), SyncFailureClass::NeedsAttention);
        assert_eq!(
            error.code(),
            expected_code,
            "{base_branch} -> {integration_branch}"
        );
    }
    let rendered = format!("{conflict} {conflict:?}");
    assert!(!rendered.contains("example.invalid"));
}

#[test]
fn origin_fetch_pushurl_and_redirect_mismatch_fail_before_writing_any_repository() {
    let env = TestEnv::new();
    let (origin, base, initial) = env.init_repo_with_origin();
    let other = env.root.join("unrelated.git");
    fs::create_dir_all(&other).expect("unrelated dir");
    env.fixture_git_ok(&other, &["init", "--bare", "--initial-branch=dev"]);
    let approved = env.commit_file(&base, "approved.txt", "approved\n", "approved merge");
    let branch = protected_integration_branch_name(None, &approved).expect("branch");
    let sync = service(&env, true);
    let protected_request = ProtectedIntegrationSyncRequest {
        project_id: PROJECT_ID.to_owned(),
        base_branch: "dev".to_owned(),
        target_commit: approved.clone(),
        integration_branch: branch.clone(),
        authorized_repository_url: cli_path(&origin),
        reviewed_base_commit: initial.clone(),
        reviewed_head_commit: approved.clone(),
    };
    let direct_request = request(&approved, &origin);

    // A different repository configured as origin fetch target must never receive a push.
    env.fixture_git_ok(&base, &["remote", "set-url", "origin", &cli_path(&other)]);
    for error in [
        sync.sync_protected_integration_branch(&protected_request)
            .expect_err("origin substitution rejected"),
        sync.sync_reviewed_commit(&direct_request)
            .expect_err("direct origin substitution rejected"),
    ] {
        assert_eq!(error.class(), SyncFailureClass::NeedsAttention);
        assert_eq!(error.code(), "remote_repository_mismatch");
        assert!(!error.retryable());
    }
    assert_eq!(
        env.fixture_git_full_refs(&other),
        String::new(),
        "unrelated repository must remain untouched"
    );
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(initial.as_str())
    );
    assert!(env.remote_head(&origin, &branch).is_none());

    // Correct fetch URL but conflicting pushurl must fail before fetch or push.
    env.fixture_git_ok(&base, &["remote", "set-url", "origin", &cli_path(&origin)]);
    env.fixture_git_ok(
        &base,
        &["remote", "set-url", "--push", "origin", &cli_path(&other)],
    );
    for error in [
        sync.sync_protected_integration_branch(&protected_request)
            .expect_err("pushurl mismatch rejected"),
        sync.sync_reviewed_commit(&direct_request)
            .expect_err("direct pushurl mismatch rejected"),
    ] {
        assert_eq!(error.class(), SyncFailureClass::NeedsAttention);
        assert_eq!(error.code(), "remote_repository_mismatch");
    }
    assert_eq!(env.fixture_git_full_refs(&other), String::new());
    assert!(env.remote_head(&origin, &branch).is_none());
    env.fixture_git_ok(&base, &["config", "--unset-all", "remote.origin.pushurl"]);

    // URL rewrite redirect (`insteadOf`) must be detected from the effective fetch destination.
    env.fixture_git_ok(
        &base,
        &[
            "config",
            &format!("url.{}.insteadOf", cli_path(&other)),
            &cli_path(&origin),
        ],
    );
    let redirected = sync
        .sync_protected_integration_branch(&protected_request)
        .expect_err("insteadOf redirect rejected");
    assert_eq!(redirected.code(), "remote_repository_mismatch");
    assert_eq!(env.fixture_git_full_refs(&other), String::new());
    assert!(env.remote_head(&origin, &branch).is_none());
    env.fixture_git_ok(
        &base,
        &[
            "config",
            "--unset-all",
            &format!("url.{}.insteadOf", cli_path(&other)),
        ],
    );

    // URL push rewrite (`pushInsteadOf`) must be detected separately from the fetch URL.
    env.fixture_git_ok(
        &base,
        &[
            "config",
            &format!("url.{}.pushInsteadOf", cli_path(&other)),
            &cli_path(&origin),
        ],
    );
    let push_redirected = sync
        .sync_protected_integration_branch(&protected_request)
        .expect_err("pushInsteadOf redirect rejected");
    assert_eq!(push_redirected.code(), "remote_repository_mismatch");
    assert_eq!(env.fixture_git_full_refs(&other), String::new());
    assert!(env.remote_head(&origin, &branch).is_none());
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(initial.as_str())
    );
}

#[test]
fn protected_integration_verifies_fetched_ancestry_with_different_remote_merge_sha() {
    let env = TestEnv::new();
    let (origin, base, initial) = env.init_repo_with_origin();
    let approved_merge_commit = approved_merge(
        &env,
        &base,
        "task-verify",
        "approved.txt",
        "approved\n",
        "approved task commit",
    );
    let approved = approved_merge_commit.merge.clone();
    let branch = protected_integration_branch_name(None, &approved).expect("branch");
    let sync = service(&env, true);
    sync.sync_protected_integration_branch(&ProtectedIntegrationSyncRequest {
        project_id: PROJECT_ID.to_owned(),
        authorized_repository_url: cli_path(&origin),
        base_branch: "dev".to_owned(),
        target_commit: approved.clone(),
        integration_branch: branch.clone(),
        reviewed_base_commit: approved_merge_commit.base.clone(),
        reviewed_head_commit: approved_merge_commit.head.clone(),
    })
    .expect("push approved branch");

    // Simulate Gitea's server-side merge: a merge commit with a different SHA than the local
    // approved commit (its parent is the integration branch head, not the local dev head).
    let merger = env.root.join("gitea-merger");
    env.fixture_git_ok(
        &env.root,
        &["clone", &cli_path(&origin), &cli_path(&merger)],
    );
    env.fixture_git_ok(
        &merger,
        &[
            "fetch",
            "origin",
            &format!("refs/heads/{branch}:refs/remotes/origin/{branch}"),
        ],
    );
    env.fixture_git_ok(
        &merger,
        &["merge", "--no-ff", "--no-edit", &format!("origin/{branch}")],
    );
    let remote_merge = env
        .fixture_git_ok(&merger, &["rev-parse", "HEAD"])
        .trim()
        .to_owned();
    assert_ne!(
        remote_merge, approved,
        "remote merge SHA differs from local approved SHA"
    );
    assert_ne!(remote_merge, initial);
    env.fixture_git_ok(&merger, &["push", "origin", "dev:refs/heads/dev"]);
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(remote_merge.as_str())
    );
    // Base branch is now a real merge commit whose second parent is the approved commit.
    let parents = env.fixture_git_ok(&merger, &["show", "-s", "--format=%P", &remote_merge]);
    assert!(
        parents.split_whitespace().any(|parent| parent == approved),
        "remote merge commit must contain the approved commit as a parent"
    );

    let verified = sync
        .verify_protected_integration_merge(&ProtectedIntegrationVerifyRequest {
            project_id: PROJECT_ID.to_owned(),
            authorized_repository_url: cli_path(&origin),
            base_branch: "dev".to_owned(),
            target_commit: approved.clone(),
            integration_branch: branch.clone(),
            remote_merge_commit: remote_merge.clone(),
        })
        .expect("fetch + ancestry verification");
    assert_eq!(verified.fetched_base_head, remote_merge);
    assert_eq!(verified.target_commit, approved);
    assert_eq!(verified.remote_merge_commit, remote_merge);
    assert_eq!(verified.integration_head, approved);
    assert_eq!(verified.base_ref, "refs/heads/dev");

    // A wrong/foreign remote merge SHA is never accepted as verified.
    let wrong_merge = env.commit_file(&base, "other.txt", "other\n", "foreign commit");
    let mismatch = sync
        .verify_protected_integration_merge(&ProtectedIntegrationVerifyRequest {
            project_id: PROJECT_ID.to_owned(),
            authorized_repository_url: cli_path(&origin),
            base_branch: "dev".to_owned(),
            target_commit: approved.clone(),
            integration_branch: branch.clone(),
            remote_merge_commit: wrong_merge,
        })
        .expect_err("wrong remote merge rejected");
    assert_eq!(mismatch.class(), SyncFailureClass::NeedsAttention);
    assert_eq!(mismatch.code(), "remote_merge_commit_mismatch");

    // Simulate a squash/rebase-style merge where origin/dev advanced from the original base
    // without containing the approved commit as an ancestor: ancestry verification must fail
    // closed.
    env.fixture_git_ok(&merger, &["checkout", "--detach", &initial]);
    let squashed_remote = env.commit_file(
        &merger,
        "squashed.txt",
        "squashed equivalent\n",
        "squashed merge without approved ancestry",
    );
    env.fixture_git_ok(
        &merger,
        &["push", "--force", "origin", "HEAD:refs/heads/dev"],
    );
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(squashed_remote.as_str())
    );
    let not_ancestor = sync
        .verify_protected_integration_merge(&ProtectedIntegrationVerifyRequest {
            project_id: PROJECT_ID.to_owned(),
            authorized_repository_url: cli_path(&origin),
            base_branch: "dev".to_owned(),
            target_commit: approved.clone(),
            integration_branch: branch.clone(),
            remote_merge_commit: squashed_remote,
        })
        .expect_err("approved commit missing from base ancestry rejected");
    assert_eq!(not_ancestor.class(), SyncFailureClass::NeedsAttention);
    assert_eq!(not_ancestor.code(), "remote_merge_commit_mismatch");

    // If the deterministic integration branch moved away from the approved commit, verification
    // fails closed instead of accepting stale/mismatched origin evidence.
    let moved = env.commit_file(&base, "moved.txt", "moved\n", "moved branch");
    env.fixture_git_ok(
        &base,
        &[
            "push",
            "--force",
            "origin",
            &format!("{moved}:refs/heads/{branch}"),
        ],
    );
    let moved_error = sync
        .verify_protected_integration_merge(&ProtectedIntegrationVerifyRequest {
            project_id: PROJECT_ID.to_owned(),
            authorized_repository_url: cli_path(&origin),
            base_branch: "dev".to_owned(),
            target_commit: approved,
            integration_branch: branch,
            remote_merge_commit: remote_merge,
        })
        .expect_err("moved integration branch rejected");
    assert_eq!(moved_error.class(), SyncFailureClass::NeedsAttention);
    assert_eq!(moved_error.code(), "integration_branch_moved");
}

#[test]
fn protected_integration_rejects_unapproved_ancestor_before_any_remote_write() {
    let env = TestEnv::new();
    let (origin, base, initial) = env.init_repo_with_origin();
    env.fixture_git_ok(&base, &["checkout", "-b", "task-unapproved-ancestor"]);
    let reviewed_head =
        env.commit_file(&base, "task.txt", "reviewed task\n", "reviewed task commit");
    env.fixture_git_ok(&base, &["checkout", "dev"]);
    // X is an unrelated/unpushed commit on local dev before the approved task head is merged.
    let _unrelated = env.commit_file(
        &base,
        "unrelated.txt",
        "unrelated\n",
        "unrelated local dev commit",
    );
    env.fixture_git_ok(
        &base,
        &["merge", "--no-ff", "--no-edit", "task-unapproved-ancestor"],
    );
    let merge = env
        .fixture_git_ok(&base, &["rev-parse", "HEAD"])
        .trim()
        .to_owned();
    let branch = protected_integration_branch_name(None, &merge).expect("branch");
    let refs_before = env.fixture_git_full_refs(&origin);
    let sync = service(&env, true);
    let error = sync
        .sync_protected_integration_branch(&ProtectedIntegrationSyncRequest {
            project_id: PROJECT_ID.to_owned(),
            authorized_repository_url: cli_path(&origin),
            base_branch: "dev".to_owned(),
            target_commit: merge,
            integration_branch: branch,
            reviewed_base_commit: initial.clone(),
            reviewed_head_commit: reviewed_head,
        })
        .expect_err("unapproved ancestor must be rejected before push");
    assert_eq!(error.class(), SyncFailureClass::NeedsAttention);
    assert_eq!(error.code(), "merge_history_mismatch");
    assert!(!error.retryable());
    assert_eq!(
        env.fixture_git_full_refs(&origin),
        refs_before,
        "all remote refs must remain unchanged when an extra ancestor would be published"
    );
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(initial.as_str())
    );
}

#[test]
fn protected_integration_rejects_modified_merge_content_tree() {
    reject_modified_merge(false);
}

#[test]
fn protected_integration_ignores_replacement_objects_during_merge_validation() {
    reject_modified_merge(true);
}

fn reject_modified_merge(replace: bool) {
    let env = TestEnv::new();
    let (origin, base, initial) = env.init_repo_with_origin();
    let approved = approved_merge(
        &env,
        &base,
        "task-tree",
        "approved.txt",
        "approved\n",
        "approved task commit",
    );
    let branch = protected_integration_branch_name(None, &approved.merge).expect("branch");
    // Rewrite the merge commit content while keeping identical parents.
    fs::write(base.join("unapproved.txt"), "unapproved merge content\n").expect("write");
    env.fixture_git_ok(&base, &["add", "-A"]);
    env.fixture_git_ok(&base, &["commit", "--amend", "--no-edit"]);
    let tampered = env
        .fixture_git_ok(&base, &["rev-parse", "HEAD"])
        .trim()
        .to_owned();
    assert_ne!(tampered, approved.merge);
    if replace {
        env.fixture_git_ok(&base, &["replace", &tampered, &approved.merge]);
        let visible = env.fixture_git_ok(&base, &["rev-parse", "HEAD^{tree}"]);
        let real = env.fixture_git_ok(&base, &["--no-replace-objects", "rev-parse", "HEAD^{tree}"]);
        assert_ne!(
            visible, real,
            "fixture replacement must conceal the changed tree"
        );
    }
    let tampered_branch = protected_integration_branch_name(None, &tampered).expect("branch");
    assert_ne!(tampered_branch, branch);
    let refs_before = env.fixture_git_full_refs(&origin);
    let sync = service(&env, true);
    let error = sync
        .sync_protected_integration_branch(&ProtectedIntegrationSyncRequest {
            project_id: PROJECT_ID.to_owned(),
            authorized_repository_url: cli_path(&origin),
            base_branch: "dev".to_owned(),
            target_commit: tampered,
            integration_branch: tampered_branch,
            reviewed_base_commit: approved.base,
            reviewed_head_commit: approved.head,
        })
        .expect_err("changed merge tree must be rejected");
    assert_eq!(error.class(), SyncFailureClass::NeedsAttention);
    assert_eq!(error.code(), "approved_merge_invalid");
    assert_eq!(env.fixture_git_full_refs(&origin), refs_before);
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(initial.as_str())
    );
}

#[test]
fn protected_integration_ignores_recursive_push_configuration() {
    let env = TestEnv::new();
    let (origin, base, initial) = env.init_repo_with_origin();
    let nested = env.root.join("nested.git");
    fs::create_dir_all(&nested).unwrap();
    env.fixture_git_ok(&nested, &["init", "--bare", "--initial-branch=dev"]);
    let sub = base.join("library");
    fs::create_dir_all(&sub).unwrap();
    env.fixture_git_ok(&sub, &["init", "--initial-branch=dev"]);
    env.fixture_git_ok(&sub, &["remote", "add", "origin", &cli_path(&nested)]);
    env.commit_file(&sub, "library.txt", "initial\n", "initial library");
    env.fixture_git_ok(&sub, &["push", "-u", "origin", "dev"]);
    let nested_refs = env.fixture_git_full_refs(&nested);
    env.commit_file(&sub, "library.txt", "local only\n", "unpublished library");
    let module = format!(
        "[submodule \"library\"]\n\tpath = library\n\turl = {}\n",
        cli_path(&nested)
    );
    let approved = approved_merge(
        &env,
        &base,
        "task-sub",
        ".gitmodules",
        &module,
        "reference library",
    );
    let branch = protected_integration_branch_name(None, &approved.merge).unwrap();
    // "only" makes Git skip the approved repository and try a nested push.
    // The operator authorized exactly one ref in the parent repository.
    env.fixture_git_ok(&base, &["config", "push.recurseSubmodules", "only"]);
    env.fixture_git_ok(&base, &["config", "fetch.recurseSubmodules", "true"]);
    env.fixture_git_ok(&base, &["config", "submodule.library.active", "true"]);
    let result =
        service(&env, true).sync_protected_integration_branch(&ProtectedIntegrationSyncRequest {
            project_id: PROJECT_ID.to_owned(),
            authorized_repository_url: cli_path(&origin),
            base_branch: "dev".to_owned(),
            target_commit: approved.merge.clone(),
            integration_branch: branch.clone(),
            reviewed_base_commit: approved.base,
            reviewed_head_commit: approved.head,
        });
    assert_eq!(env.fixture_git_full_refs(&nested), nested_refs);
    assert!(result.expect("push only the approved parent branch").pushed);
    assert_eq!(env.remote_head(&origin, &branch), Some(approved.merge));
    assert_eq!(env.remote_head(&origin, "dev"), Some(initial));
    assert_eq!(env.fixture_git_full_refs(&origin).lines().count(), 2);
}

#[test]
fn protected_integration_push_suppresses_follow_tags_configuration() {
    let env = TestEnv::new();
    let (origin, base, initial) = env.init_repo_with_origin();
    let approved = approved_merge(
        &env,
        &base,
        "task-tag",
        "approved.txt",
        "approved\n",
        "approved task commit",
    );
    env.fixture_git_ok(
        &base,
        &[
            "tag",
            "-a",
            "unpublished-follow-tag",
            "-m",
            "must not be pushed",
            &approved.merge,
        ],
    );
    env.fixture_git_ok(&base, &["config", "push.followTags", "true"]);
    let branch = protected_integration_branch_name(None, &approved.merge).expect("branch");
    let sync = service(&env, true);
    let outcome = sync
        .sync_protected_integration_branch(&ProtectedIntegrationSyncRequest {
            project_id: PROJECT_ID.to_owned(),
            authorized_repository_url: cli_path(&origin),
            base_branch: "dev".to_owned(),
            target_commit: approved.merge.clone(),
            integration_branch: branch.clone(),
            reviewed_base_commit: approved.base,
            reviewed_head_commit: approved.head,
        })
        .expect("protected push");
    assert!(outcome.pushed);
    let refs = env.fixture_git_full_refs(&origin);
    assert!(
        !refs.contains("refs/tags/"),
        "followTags must not publish tags: {refs}"
    );
    assert_eq!(
        refs.lines().count(),
        2,
        "only deterministic branch may be added: {refs}"
    );
    assert_eq!(
        env.remote_head(&origin, "dev").as_deref(),
        Some(initial.as_str())
    );
    assert_eq!(
        env.remote_head(&origin, &branch).as_deref(),
        Some(approved.merge.as_str())
    );
}

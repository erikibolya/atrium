//! P2-03 real-git worktree service tests (Windows-compatible; Linux CI authoritative).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Barrier};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use atrium_core::{FailureClass, FailureReason, RunFailureClassifier, classify_failure};
use atrium_worker::exec::{CommandRunner, ExecPolicy, OutputCaps};
use atrium_worker::worktree::{
    CleanupRequest, GitIdentity, MergeToDefaultRequest, PrepareRequest, StaleCleanupRequest,
    WorktreeConfig, WorktreeError, WorktreeService, is_protected_branch, task_branch_name,
    validate_branch_name,
};

static TEST_SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn unique_name(label: &str) -> String {
    let id = TEST_SEQUENCE.fetch_add(1, Ordering::SeqCst);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    format!("atrium-p2-03-{label}-{}-{id}-{nanos}", std::process::id())
}

fn find_git_executable() -> PathBuf {
    let mut names: Vec<&str> = vec!["git"];
    if cfg!(windows) {
        names = vec!["git.exe", "git"];
    }
    let mut fallback: Option<PathBuf> = None;
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in &names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    let canonical = fs::canonicalize(&candidate).unwrap_or(candidate);
                    let parent_name = canonical
                        .parent()
                        .and_then(Path::file_name)
                        .map(|value| value.to_string_lossy().to_ascii_lowercase());
                    if cfg!(windows) && parent_name.as_deref() == Some("cmd") {
                        fallback.get_or_insert(canonical);
                        continue;
                    }
                    return canonical;
                }
            }
        }
    }
    if let Some(candidate) = fallback {
        return candidate;
    }
    if cfg!(windows) {
        for root in [
            "C:\\Program Files\\Git\\mingw64\\bin\\git.exe",
            "C:\\Program Files\\Git\\cmd\\git.exe",
        ] {
            let candidate = PathBuf::from(root);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    panic!("git executable not found in PATH");
}

fn system_tool_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("SystemRoot")
            .map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from)
            .join("System32")
            .into()
    } else {
        None
    }
}

fn extra_tool_dirs() -> Vec<PathBuf> {
    if cfg!(windows) {
        system_tool_dir().into_iter().collect()
    } else {
        ["/bin", "/usr/bin"]
            .into_iter()
            .map(PathBuf::from)
            .filter(|path| path.is_dir())
            .collect()
    }
}

fn cli_path(path: &Path) -> String {
    #[cfg(windows)]
    {
        let raw = path.to_string_lossy();
        let cleaned = if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
            format!(r"\\{rest}")
        } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
            rest.to_owned()
        } else {
            raw.into_owned()
        };
        cleaned.replace('\\', "/")
    }
    #[cfg(not(windows))]
    {
        path.to_string_lossy().into_owned()
    }
}

struct TestEnv {
    root: PathBuf,
    repo_root: PathBuf,
    worktree_root: PathBuf,
    run_root: PathBuf,
    outside: PathBuf,
    fixture_home: PathBuf,
    fixture_tmp: PathBuf,
    fixture_hooks: PathBuf,
    git_exe: PathBuf,
    git_dir: PathBuf,
}

impl TestEnv {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(unique_name(label));
        let repo_root = root.join("repo-cache");
        let worktree_root = root.join("worktrees");
        let run_root = root.join("run");
        let outside = root.join("outside");
        let fixture_home = root.join("fixture-home");
        let fixture_tmp = root.join("fixture-tmp");
        let fixture_hooks = root.join("fixture-hooks");
        for dir in [
            &repo_root,
            &worktree_root,
            &run_root,
            &outside,
            &fixture_home,
            &fixture_tmp,
            &fixture_hooks,
        ] {
            fs::create_dir_all(dir).expect("create test dir");
        }
        let root = fs::canonicalize(&root).expect("canonical root");
        let repo_root = fs::canonicalize(&repo_root).expect("canonical repo root");
        let worktree_root = fs::canonicalize(&worktree_root).expect("canonical worktree root");
        let run_root = fs::canonicalize(&run_root).expect("canonical run root");
        let outside = fs::canonicalize(&outside).expect("canonical outside");
        let fixture_home = fs::canonicalize(&fixture_home).expect("canonical fixture home");
        let fixture_tmp = fs::canonicalize(&fixture_tmp).expect("canonical fixture tmp");
        let fixture_hooks = fs::canonicalize(&fixture_hooks).expect("canonical fixture hooks");
        let git_exe = find_git_executable();
        let git_dir =
            fs::canonicalize(git_exe.parent().expect("git parent")).expect("canonical git dir");
        Self {
            root,
            repo_root,
            worktree_root,
            run_root,
            outside,
            fixture_home,
            fixture_tmp,
            fixture_hooks,
            git_exe,
            git_dir,
        }
    }

    fn policy(&self) -> ExecPolicy {
        let mut builder = ExecPolicy::builder()
            .allowed_root(&self.root)
            .run_root(&self.run_root)
            .path_dir(&self.git_dir);
        for dir in extra_tool_dirs() {
            builder = builder.path_dir(dir);
        }
        builder.build().expect("exec policy")
    }

    fn runner(&self) -> CommandRunner {
        CommandRunner::with_direct_sandbox(self.policy())
    }

    fn service(&self) -> WorktreeService {
        self.service_with_config(WorktreeConfig::new(&self.worktree_root, &self.repo_root))
    }

    fn long_path_service(&self) -> WorktreeService {
        // Exceed Git for Windows' worktree limit even under a short TEMP.
        // core.longpaths only protects source files within the checkout.
        let padding = 97_usize.saturating_sub(cli_path(&self.root).len()).max(1);
        let root = self.root.join("w".repeat(padding));
        fs::create_dir(&root).unwrap();
        self.service_with_config(WorktreeConfig::new(&root, &self.repo_root))
    }

    fn service_with_config(&self, config: WorktreeConfig) -> WorktreeService {
        WorktreeService::new(config, self.runner()).expect("worktree service")
    }

    fn fixture_command(&self, cwd: &Path, args: &[&str]) -> Command {
        let mut command = Command::new(&self.git_exe);
        let hooks = format!("core.hooksPath={}", cli_path(&self.fixture_hooks));
        for (key, value) in [
            ("core.autocrlf", "false"),
            ("core.safecrlf", "false"),
            ("core.fsmonitor", "false"),
            ("core.pager", "cat"),
            ("commit.gpgsign", "false"),
            ("tag.gpgsign", "false"),
            ("gc.auto", "0"),
            ("color.ui", "false"),
            ("user.name", "Atrium Fixture"),
            ("user.email", "fixture@atrium.invalid"),
        ] {
            command.arg("-c").arg(format!("{key}={value}"));
        }
        command.arg("-c").arg(hooks);
        command.args(args);
        command.current_dir(cwd);
        command.env_clear();
        let mut path_parts = vec![cli_path(&self.git_dir)];
        for dir in extra_tool_dirs() {
            path_parts.push(cli_path(&dir));
        }
        let path_value = path_parts.join(if cfg!(windows) { ";" } else { ":" });
        command.env("PATH", path_value);
        command.env("HOME", &self.fixture_home);
        if cfg!(windows) {
            command.env("USERPROFILE", &self.fixture_home);
            if let Some(system_root) = std::env::var_os("SystemRoot") {
                command.env("SystemRoot", system_root);
            }
        }
        command.env("TMPDIR", &self.fixture_tmp);
        command.env("TMP", &self.fixture_tmp);
        command.env("TEMP", &self.fixture_tmp);
        command.env("LC_ALL", "C");
        command.env("GIT_CONFIG_NOSYSTEM", "1");
        command.env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        );
        command.env("GIT_TERMINAL_PROMPT", "0");
        command.stdin(Stdio::null());
        command
    }

    fn fixture_git(&self, cwd: &Path, args: &[&str]) -> (bool, String, String) {
        let output = self
            .fixture_command(cwd, args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .expect("run fixture git");
        (
            output.status.success(),
            String::from_utf8_lossy(&output.stdout).into_owned(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    }

    fn fixture_git_ok(&self, cwd: &Path, args: &[&str]) -> String {
        let (success, stdout, stderr) = self.fixture_git(cwd, args);
        assert!(
            success,
            "fixture git {:?} failed in {}: {}",
            args,
            cwd.display(),
            stderr
        );
        stdout
    }

    fn repo_path(&self, project_id: &str) -> PathBuf {
        self.repo_root.join(project_id)
    }

    fn init_repo(&self, project_id: &str, branch: &str) -> PathBuf {
        let repo = self.repo_path(project_id);
        fs::create_dir_all(&repo).expect("create repo dir");
        self.fixture_git_ok(&repo, &["init", "-b", branch]);
        fs::write(repo.join("README.md"), "initial\n").expect("write readme");
        self.fixture_git_ok(&repo, &["add", "README.md"]);
        self.fixture_git_ok(&repo, &["commit", "-m", "initial commit"]);
        repo
    }

    fn init_bare_repo_from_source(&self, project_id: &str, branch: &str) -> PathBuf {
        let source = self.root.join(format!("source-{project_id}"));
        fs::create_dir_all(&source).expect("create source");
        self.fixture_git_ok(&source, &["init", "-b", branch]);
        fs::write(source.join("README.md"), "initial\n").expect("write readme");
        self.fixture_git_ok(&source, &["add", "README.md"]);
        self.fixture_git_ok(&source, &["commit", "-m", "initial commit"]);
        let repo = self.repo_path(project_id);
        self.fixture_git_ok(
            &self.root,
            &["clone", "--bare", &cli_path(&source), &cli_path(&repo)],
        );
        repo
    }

    fn commit_file(&self, repo: &Path, relative: &str, content: &str, message: &str) -> String {
        let path = repo.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(&path, content).expect("write file");
        self.fixture_git_ok(repo, &["add", relative]);
        self.fixture_git_ok(repo, &["commit", "-m", message]);
        self.head_of(repo, "HEAD")
    }

    fn head_of(&self, repo: &Path, reference: &str) -> String {
        self.fixture_git_ok(repo, &["rev-parse", &format!("{reference}^{{commit}}")])
            .trim()
            .to_owned()
    }

    fn branch_exists(&self, repo: &Path, branch: &str) -> bool {
        self.fixture_git(
            repo,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("refs/heads/{branch}"),
            ],
        )
        .0
    }

    fn worktree_list(&self, repo: &Path) -> String {
        self.fixture_git_ok(repo, &["worktree", "list", "--porcelain"])
    }

    fn status_porcelain(&self, repo_or_worktree: &Path) -> String {
        self.fixture_git_ok(repo_or_worktree, &["status", "--porcelain"])
    }

    fn git_dir_of(&self, worktree: &Path) -> PathBuf {
        PathBuf::from(
            self.fixture_git_ok(worktree, &["rev-parse", "--absolute-git-dir"])
                .trim(),
        )
    }

    fn commit_parents(&self, repo: &Path, commit: &str) -> Vec<String> {
        self.fixture_git_ok(repo, &["rev-list", "--parents", "-n", "1", commit])
            .split_whitespace()
            .map(ToOwned::to_owned)
            .collect()
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn host_git_config_snapshot() -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let mut homes: Vec<PathBuf> = Vec::new();
    for key in ["HOME", "USERPROFILE"] {
        if let Some(value) = std::env::var_os(key) {
            let path = PathBuf::from(value);
            if !homes.contains(&path) {
                homes.push(path);
            }
        }
    }
    let mut snapshot = Vec::new();
    for home in homes {
        for relative in [".gitconfig", ".config/git/config"] {
            let path = home.join(relative);
            let content = fs::read(&path).ok();
            snapshot.push((path, content));
        }
    }
    snapshot
}

fn create_dir_link(link: &Path, target: &Path) -> bool {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link).is_ok()
    }
    #[cfg(windows)]
    {
        if std::os::windows::fs::symlink_dir(target, link).is_ok() {
            return true;
        }
        let link_text = link.to_string_lossy().into_owned();
        let target_text = target.to_string_lossy().into_owned();
        let output = Command::new("cmd")
            .args(["/C", "mklink", "/J", &link_text, &target_text])
            .stdin(Stdio::null())
            .output();
        output.is_ok_and(|result| result.status.success()) && link.exists()
    }
}

#[cfg(unix)]
fn require_dir_link(link: &Path, target: &Path) -> bool {
    assert!(
        create_dir_link(link, target),
        "symlink creation must work on Unix CI"
    );
    true
}

#[cfg(not(unix))]
fn require_dir_link(link: &Path, target: &Path) -> bool {
    create_dir_link(link, target)
}

fn assert_infra(error: &WorktreeError) {
    assert_eq!(error.failure_reason(), FailureReason::WorktreeFailed);
    assert!(error.failure_reason().is_infrastructure());
    assert_eq!(error.failure_class(), FailureClass::Infrastructure);
    assert!(error.is_infrastructure());
    assert_eq!(
        classify_failure(error.failure_reason(), None),
        FailureClass::Infrastructure
    );
    assert!(RunFailureClassifier::is_infrastructure(
        error.failure_reason(),
        None
    ));
    assert!(!RunFailureClassifier::is_task_attributable(
        error.failure_reason(),
        None
    ));
}

fn commit_nested_fixture(env: &TestEnv, repo: &Path) -> String {
    let relative = format!("{}view.txt", "nested-project-folder/".repeat(7));
    let file = repo.join(&relative);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "original\n").unwrap();
    // Prepare the base independently of the worker and any machine-wide Git settings.
    env.fixture_git_ok(repo, &["-c", "core.longpaths=true", "add", &relative]);
    env.fixture_git_ok(
        repo,
        &[
            "-c",
            "core.longpaths=true",
            "commit",
            "-m",
            "Nested fixture",
        ],
    );
    relative
}

#[test]
fn nested_project_files_survive_checkout_status_and_commit_in_a_long_run_path() {
    let env = TestEnv::new("long");
    let project = "01900000-0001-7000-8000-000000000001";
    let task = "01900000-0002-7000-8000-000000000002";
    let run = "01900000-0003-7000-8000-000000000003";
    let retry = "01900000-0003-7000-8000-000000000004";
    let repo = env.init_repo(project, "dev");
    let relative = commit_nested_fixture(&env, &repo);
    let config = fs::read(repo.join(".git/config")).unwrap();
    let service = env.long_path_service();
    let task_dir = service
        .worktree_root()
        .join(project)
        .join(format!("task-{task}"));
    let full = task_dir.join(format!("run-{run}"));
    assert!(cli_path(&full).len() > 215);
    let checkout = service
        .prepare(&PrepareRequest::new(project, task, run))
        .expect("prepare nested project");
    assert_eq!(
        checkout.path,
        service.run_worktree_path(project, task, run).unwrap()
    );
    assert_eq!(checkout.path.parent(), Some(task_dir.as_path()));
    if cfg!(windows) {
        assert!(cli_path(&checkout.path).len() <= 215);
    } else {
        assert_eq!(checkout.path, full);
    }
    let retry_path = service.run_worktree_path(project, task, retry).unwrap();
    assert_ne!(checkout.path, retry_path);
    let other = "01910000-0003-7000-8000-000000000003";
    assert_ne!(
        checkout.path,
        service.run_worktree_path(project, task, other).unwrap()
    );
    let nested = checkout.path.join(&relative);
    assert!(cli_path(&nested).len() > 260);
    assert_eq!(fs::read_to_string(&nested).unwrap(), "original\n");
    assert!(!service.is_dirty(&checkout.path).unwrap());
    fs::write(&nested, "changed\n").unwrap();
    assert!(service.is_dirty(&checkout.path).unwrap());
    let request = PrepareRequest::new(project, task, retry);
    assert!(matches!(
        service.prepare(&request),
        Err(WorktreeError::WorktreeDirty { .. })
    ));
    assert!(!retry_path.exists());
    assert_eq!(fs::read_to_string(&nested).unwrap(), "changed\n");
    let commit = service
        .commit_all(&checkout.path, "Change nested file")
        .unwrap()
        .unwrap();
    assert_eq!(
        env.fixture_git_ok(
            &repo,
            &["cat-file", "blob", &format!("{commit}:{relative}")]
        ),
        "changed\n"
    );
    assert!(!service.is_dirty(&checkout.path).unwrap());
    fs::write(repo.join("README.md"), "new base\n").unwrap();
    env.fixture_git_ok(
        &repo,
        &["-c", "core.longpaths=true", "commit", "-am", "Advance dev"],
    );
    let next = service.prepare(&request).expect("sync long paths");
    assert!(next.reused && next.synced);
    assert_eq!(next.path, retry_path);
    assert!(!checkout.path.exists());
    assert_eq!(
        fs::read_to_string(next.path.join(&relative)).unwrap(),
        "changed\n"
    );
    assert_eq!(
        fs::read_to_string(next.path.join("README.md")).unwrap(),
        "new base\n"
    );
    let removed = service
        .cleanup(&CleanupRequest::for_run(project, task, retry))
        .unwrap();
    assert_eq!(removed.removed_worktrees, std::slice::from_ref(&retry_path));
    assert!(!retry_path.exists());
    let pinned = service
        .prepare_existing(&request, &next.head_commit)
        .unwrap();
    assert_eq!(pinned.path, retry_path);
    service.release_verification(&request, &pinned).unwrap();
    assert!(!retry_path.exists());
    assert_eq!(fs::read(repo.join(".git/config")).unwrap(), config);
}

#[cfg(windows)]
#[test]
fn windows_run_paths_respect_the_git_byte_limit_and_preserve_distinct_ids() {
    let env = TestEnv::new("bytes");
    let project = "01900000-0001-7000-8000-000000000001";
    let task = "01900000-0002-7000-8000-000000000002";
    let run = "01900000-0003-7000-8000-000000000003";
    let repo = env.init_repo(project, "dev");
    let padding = 110_usize.saturating_sub(cli_path(&env.root).len()).max(2);
    let root = env.root.join(format!("ž{}", "w".repeat(padding - 2)));
    fs::create_dir(&root).unwrap();
    let service = env.service_with_config(WorktreeConfig::new(&root, &env.repo_root));
    let parent = root.join(project).join(format!("task-{task}"));
    let available = 215 - cli_path(&parent).len() - "/run-".len();
    let fitting = "a".repeat(available);
    let boundary = parent.join(format!("run-{fitting}"));
    assert_eq!(cli_path(&boundary).len(), 215);
    assert_eq!(
        service.run_worktree_path(project, task, &fitting).unwrap(),
        boundary
    );
    let too_long = PrepareRequest::new(project, task, format!("{fitting}a"));
    let error = service.prepare(&too_long).unwrap_err();
    assert!(matches!(error, WorktreeError::InvalidConfig(_)));
    assert_infra(&error);
    assert!(!parent.exists());
    assert!(!env.branch_exists(&repo, &task_branch_name(task).unwrap()));
    assert!(service.run_worktree_path(project, task, run).is_err());
    let prepared = service
        .prepare(&PrepareRequest::new(project, task, &fitting))
        .unwrap();
    assert_eq!(prepared.path, boundary);
    let result = service
        .cleanup(&CleanupRequest::for_run(project, task, &fitting))
        .unwrap();
    assert_eq!(result.removed_worktrees, [boundary]);
}

#[test]
fn long_generation_checkout_discards_only_its_own_attempt() {
    let env = TestEnv::new("gen");
    let project = "01900000-0001-7000-8000-000000000001";
    let task = "design-01900000-0002-7000-8000-000000000002";
    let run = "01900000-0003-7000-8000-000000000003";
    let retry = "01900000-0003-7000-8000-000000000004";
    let repo = env.init_repo(project, "dev");
    let service = env.long_path_service();
    let prepared = service
        .prepare(&PrepareRequest::new(project, task, run))
        .unwrap();
    assert_eq!(
        prepared.path,
        service.run_worktree_path(project, task, run).unwrap()
    );
    let partial = prepared.path.join("partial.txt");
    fs::write(&partial, "in progress").unwrap();
    let other = service
        .discard_generation_attempt(project, task, retry)
        .unwrap();
    assert!(other.removed_worktrees.is_empty() && other.branch_present);
    assert_eq!(fs::read_to_string(partial).unwrap(), "in progress");
    let removed = service
        .discard_generation_attempt(project, task, run)
        .unwrap();
    assert_eq!(removed.removed_worktrees, [prepared.path]);
    assert!(removed.removed_branch && !removed.branch_present);
    assert!(!env.branch_exists(&repo, &prepared.branch));
    assert_eq!(env.worktree_list(&repo).matches("worktree ").count(), 1);
}

#[test]
fn fresh_prepare_resolves_base_and_creates_unique_run_worktree() {
    let env = TestEnv::new("fresh");
    let repo = env.init_repo("project-1", "dev");
    let service = env.service();
    let base_head = env.head_of(&repo, "dev");

    let resolved = service
        .resolve_base("project-1", None)
        .expect("resolve base");
    assert_eq!(resolved.branch, "dev");
    assert_eq!(resolved.commit, base_head);
    assert_eq!(
        service
            .resolve_base("project-1", Some("dev"))
            .expect("explicit dev"),
        resolved
    );
    assert_eq!(resolved.commit, base_head);

    let handle = service
        .prepare(&PrepareRequest::new("project-1", "P2-03", "run-1"))
        .expect("prepare fresh");
    let expected_path = service
        .run_worktree_path("project-1", "P2-03", "run-1")
        .expect("path");
    assert_eq!(
        handle.path,
        fs::canonicalize(&expected_path).expect("canonical run")
    );
    assert_eq!(handle.branch, "atrium/task-P2-03");
    assert_eq!(handle.base_branch, "dev");
    assert_eq!(handle.base_commit, base_head);
    assert_eq!(handle.head_commit, base_head);
    assert!(!handle.reused);
    assert!(!handle.synced);

    assert_eq!(
        service.current_branch(&handle.path).expect("branch"),
        Some(handle.branch.clone())
    );
    assert!(!service.is_dirty(&handle.path).expect("dirty check"));
    assert_eq!(service.head_commit(&handle.path).expect("head"), base_head);
    assert_eq!(
        service
            .verify_branch(&handle.path, &handle.branch)
            .expect("verify branch"),
        base_head
    );
    let mismatch = service
        .verify_branch(&handle.path, "dev")
        .expect_err("wrong branch");
    assert!(matches!(mismatch, WorktreeError::BranchMismatch { .. }));
    assert_infra(&mismatch);
    assert!(env.branch_exists(&repo, &handle.branch));
    assert_eq!(env.head_of(&repo, &handle.branch), base_head);
    assert_eq!(env.status_porcelain(&handle.path).trim(), "");
    assert_eq!(
        env.fixture_git_ok(&repo, &["rev-parse", "--abbrev-ref", "HEAD"])
            .trim(),
        "dev"
    );

    // A second task gets a distinct task branch and path.
    let other = service
        .prepare(&PrepareRequest::new("project-1", "P2-04", "run-1"))
        .expect("prepare second task");
    assert_ne!(handle.path, other.path);
    assert_ne!(handle.branch, other.branch);
    assert!(handle.path.is_dir());
    assert!(other.path.is_dir());
    assert_eq!(
        task_branch_name("P2-03").expect("branch"),
        "atrium/task-P2-03"
    );
}

#[test]
fn base_resolution_is_deterministic_and_handles_custom_branch_and_missing_refs() {
    let env = TestEnv::new("base");
    let repo = env.init_repo("project-1", "dev");
    let service = env.service();
    let first = service
        .resolve_base("project-1", None)
        .expect("first resolve");
    assert_eq!(first.branch, "dev");
    assert_eq!(
        service.resolve_base("project-1", None).expect("second"),
        first
    );
    let new_head = env.commit_file(&repo, "dev.txt", "dev change\n", "dev change");
    let second = service
        .resolve_base("project-1", None)
        .expect("updated resolve");
    assert_eq!(second.commit, new_head);
    assert_ne!(second.commit, first.commit);

    let trunk_repo = env.init_repo("project-trunk", "trunk");
    let trunk_head = env.head_of(&trunk_repo, "trunk");
    let missing = service
        .resolve_base("project-trunk", None)
        .expect_err("dev missing");
    assert!(matches!(missing, WorktreeError::BaseRefMissing { ref branch } if branch == "dev"));
    assert_infra(&missing);
    let config =
        WorktreeConfig::new(&env.worktree_root, &env.repo_root).with_default_branch("trunk");
    let trunk_service = env.service_with_config(config);
    let resolved = trunk_service
        .resolve_base("project-trunk", None)
        .expect("trunk default");
    assert_eq!(resolved.branch, "trunk");
    assert_eq!(resolved.commit, trunk_head);
    let prepared = trunk_service
        .prepare(&PrepareRequest::new("project-trunk", "T-1", "run-1"))
        .expect("prepare on trunk");
    assert_eq!(prepared.base_branch, "trunk");
    assert_eq!(prepared.base_commit, trunk_head);

    // Project default branch from the prepare request overrides the configured default.
    let override_repo = env.init_repo("project-override", "dev");
    let release_head = env.head_of(&override_repo, "dev");
    env.fixture_git_ok(&override_repo, &["branch", "release"]);
    let _new_dev = env.commit_file(&override_repo, "dev2.txt", "dev2\n", "dev advance");
    let overridden = service
        .prepare(
            &PrepareRequest::new("project-override", "T-1", "run-1").with_default_branch("release"),
        )
        .expect("prepare with payload default branch");
    assert_eq!(overridden.base_branch, "release");
    assert_eq!(overridden.base_commit, release_head);
    assert_eq!(overridden.head_commit, release_head);
    assert_ne!(env.head_of(&override_repo, "dev"), release_head);

    for protected in ["main", "master", "MAIN", "refs/heads/main"] {
        let error = service
            .resolve_base("project-1", Some(protected))
            .expect_err("protected base");
        assert!(
            matches!(error, WorktreeError::ProtectedBranch(ref branch) if branch.eq_ignore_ascii_case(protected)),
            "{protected}: {error:?}"
        );
        assert_infra(&error);
    }
    let invalid = service
        .resolve_base("project-1", Some("bad branch"))
        .expect_err("invalid branch");
    assert!(matches!(invalid, WorktreeError::InvalidBranchName(_)));
    assert_infra(&invalid);
    let config_main =
        WorktreeConfig::new(&env.worktree_root, &env.repo_root).with_default_branch("main");
    let error = WorktreeService::new(config_main, env.runner())
        .err()
        .expect("protected config");
    assert!(matches!(error, WorktreeError::ProtectedBranch(ref branch) if branch == "main"));
    assert_infra(&error);
    assert!(validate_branch_name("dev").is_ok());
    assert!(is_protected_branch("refs/heads/master"));
}

#[test]
fn empty_project_directory_cannot_inherit_another_projects_repository() {
    let env = TestEnv::new("root");
    let parent = env.init_repo("outer", "dev");
    let empty = parent.join("empty");
    fs::create_dir(&empty).unwrap();
    let service = env.service_with_config(
        WorktreeConfig::new(&env.worktree_root, &env.repo_root).with_project_repo("other", &empty),
    );
    let head = env.head_of(&parent, "dev");
    let result = service.resolve_base("other", None);
    assert!(
        matches!(result, Err(WorktreeError::NotGitRepository(_))),
        "{result:?}"
    );
    assert_eq!(env.head_of(&parent, "dev"), head);
    assert_eq!(service.resolve_base("outer", None).unwrap().commit, head);
    let linked = env.repo_path("linked");
    env.fixture_git_ok(
        &parent,
        &["worktree", "add", "--detach", &cli_path(&linked), "dev"],
    );
    assert_eq!(service.resolve_base("linked", None).unwrap().commit, head);
    let bare = env.init_bare_repo_from_source("bare", "dev");
    let nested = bare.join("empty");
    fs::create_dir(&nested).unwrap();
    let service = env.service_with_config(
        WorktreeConfig::new(&env.worktree_root, &env.repo_root).with_project_repo("other", &nested),
    );
    assert!(matches!(
        service.resolve_base("other", None),
        Err(WorktreeError::NotGitRepository(_))
    ));
    assert_eq!(
        service.resolve_base("bare", None).unwrap().commit,
        env.head_of(&bare, "dev")
    );
}

#[test]
fn missing_repo_not_git_and_missing_git_program_are_typed_infrastructure_errors() {
    let env = TestEnv::new("missing");
    let service = env.service();
    let missing_repo = service
        .resolve_base("no-such-project", None)
        .expect_err("missing repo");
    assert!(matches!(missing_repo, WorktreeError::RepoMissing { .. }));
    assert_infra(&missing_repo);

    let not_git = env.repo_path("not-git");
    fs::create_dir_all(&not_git).expect("create not git dir");
    let error = service.resolve_base("not-git", None).expect_err("not git");
    assert!(matches!(error, WorktreeError::NotGitRepository(_)));
    assert_infra(&error);

    let file_repo = env.repo_path("file-repo");
    fs::write(&file_repo, "not a directory").expect("write file repo");
    let error = service
        .resolve_base("file-repo", None)
        .expect_err("file repo");
    assert!(matches!(error, WorktreeError::NotGitRepository(_)));
    assert_infra(&error);

    let repo = env.init_repo("project-1", "dev");
    let missing_ref = service
        .prepare(&PrepareRequest::new("project-1", "T-1", "run-1").with_default_branch("missing"))
        .expect_err("missing base ref");
    assert!(
        matches!(missing_ref, WorktreeError::BaseRefMissing { ref branch } if branch == "missing")
    );
    assert_infra(&missing_ref);
    assert!(!env.worktree_list(&repo).contains("run-1"));

    let missing_git = WorktreeConfig::new(&env.worktree_root, &env.repo_root)
        .with_git_program("atrium-missing-git-program");
    let missing_git_service = env.service_with_config(missing_git);
    let error = missing_git_service
        .resolve_base("project-1", None)
        .expect_err("missing git program");
    assert!(matches!(error, WorktreeError::Exec(_)), "{error:?}");
    assert_infra(&error);
}

#[test]
#[allow(clippy::too_many_lines)]
fn commit_helpers_detect_dirty_and_untracked_commit_with_isolated_identity() {
    let env = TestEnv::new("commit");
    let repo = env.init_repo("project-1", "dev");
    let identity = GitIdentity {
        name: "Atrium Test Worker".to_owned(),
        email: "worker-test@atrium.invalid".to_owned(),
    };
    let config =
        WorktreeConfig::new(&env.worktree_root, &env.repo_root).with_identity(identity.clone());
    let service = env.service_with_config(config);
    let handle = service
        .prepare(&PrepareRequest::new("project-1", "T-1", "run-1"))
        .expect("prepare");
    let base = handle.base_commit.clone();

    let status = service.inspect(&handle.path).expect("inspect clean");
    assert_eq!(status.branch, Some(handle.branch.clone()));
    assert_eq!(status.head_commit, base);
    assert!(!status.dirty);
    assert!(status.dirty_reason.is_none());
    assert!(!service.is_dirty(&handle.path).expect("clean"));

    fs::write(handle.path.join("untracked.txt"), "new\n").expect("write untracked");
    assert!(service.is_dirty(&handle.path).expect("untracked dirty"));
    let status = service.inspect(&handle.path).expect("inspect untracked");
    assert!(status.dirty);
    assert!(status.dirty_reason.is_some());
    let empty_message = service
        .commit_all(&handle.path, "   ")
        .expect_err("empty message");
    assert!(matches!(empty_message, WorktreeError::InvalidMessage(_)));
    assert!(matches!(
        service.commit_all(&handle.path, "bad\0message"),
        Err(WorktreeError::InvalidMessage(_))
    ));

    fs::create_dir_all(handle.path.join("src")).expect("create src");
    fs::write(handle.path.join("src/lib.txt"), "library\n").expect("write tracked");
    fs::write(handle.path.join("README.md"), "initial changed\n").expect("modify readme");
    let head = service
        .commit_all(&handle.path, "task: change files")
        .expect("commit")
        .expect("new commit");
    assert_ne!(head, base);
    assert_eq!(service.head_commit(&handle.path).expect("head"), head);
    assert!(!service.is_dirty(&handle.path).expect("clean after commit"));
    assert_eq!(env.status_porcelain(&handle.path).trim(), "");
    assert!(env.worktree_list(&repo).contains("atrium/task-T-1"));

    let stat = service.diff_stat(&handle.path, &base).expect("diff stat");
    assert!(stat.contains("README.md"), "{stat}");
    assert!(stat.contains("src/lib.txt"), "{stat}");
    assert!(stat.contains("untracked.txt"), "{stat}");
    let commits = service
        .commit_list(&handle.path, &base)
        .expect("commit list");
    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0].commit, head);
    assert_eq!(commits[0].subject, "task: change files");
    assert_eq!(
        service
            .commit_list(&handle.path, &head)
            .expect("empty commit list")
            .len(),
        0
    );
    assert_eq!(
        service
            .commit_all(&handle.path, "nothing")
            .expect("no changes"),
        None
    );
    assert_eq!(
        service
            .verify_branch(&handle.path, &handle.branch)
            .expect("verify"),
        head
    );
    assert_eq!(service.head_commit(&handle.path).expect("head again"), head);

    let author = env
        .fixture_git_ok(
            &handle.path,
            &["log", "-1", "--format=%an%x1f%ae%x1f%cn%x1f%ce"],
        )
        .trim()
        .to_owned();
    assert_eq!(
        author,
        format!(
            "{}\u{1f}{}\u{1f}{}\u{1f}{}",
            identity.name, identity.email, identity.name, identity.email
        )
    );
    assert!(env.branch_exists(&repo, &handle.branch));

    // Commit messages are passed as direct argv (no shell interpolation).
    fs::write(handle.path.join("injection.txt"), "safe\n").expect("write injection file");
    let injection_marker = env.root.join("shell-injection-marker.txt");
    let injection_message = format!(
        "task: echo x > \"{}\" & echo literal",
        injection_marker.display()
    );
    let injected_head = service
        .commit_all(&handle.path, &injection_message)
        .expect("commit literal message")
        .expect("injected commit");
    assert_ne!(injected_head, head);
    assert!(
        !injection_marker.exists(),
        "commit message must not run in a shell"
    );
    let commits = service
        .commit_list(&handle.path, &head)
        .expect("injected commit list");
    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0].subject, injection_message);
}

#[test]
fn reuse_clean_branch_syncs_new_default_commits_and_removes_stale_clean_worktree() {
    let env = TestEnv::new("reuse");
    let repo = env.init_repo("project-1", "dev");
    let service = env.service();
    let base = env.head_of(&repo, "dev");
    let first = service
        .prepare(&PrepareRequest::new("project-1", "T-1", "run-1"))
        .expect("first prepare");
    assert!(!first.reused);
    assert!(!first.synced);

    fs::write(first.path.join("task.txt"), "task work\n").expect("write task file");
    let task_head = service
        .commit_all(&first.path, "task: first work")
        .expect("commit task")
        .expect("task commit");
    assert_ne!(task_head, base);

    // Advance dev while the task branch exists; run 2 must reuse and sync the branch.
    let new_dev = env.commit_file(&repo, "dev.txt", "dev work\n", "dev: advance");
    let second = service
        .prepare(&PrepareRequest::new("project-1", "T-1", "run-2"))
        .expect("reuse prepare");
    assert!(second.reused);
    assert!(second.synced);
    assert_eq!(second.branch, first.branch);
    assert_eq!(second.base_commit, new_dev);
    assert_ne!(second.head_commit, task_head);
    assert_ne!(second.path, first.path);
    assert!(!first.path.exists(), "stale clean worktree must be removed");
    assert!(second.path.is_dir());
    assert_eq!(
        service.current_branch(&second.path).expect("branch"),
        Some("atrium/task-T-1".to_owned())
    );
    assert_eq!(
        service.head_commit(&second.path).expect("head"),
        second.head_commit
    );
    assert_eq!(
        service.head_commit(&second.path).expect("head"),
        env.head_of(&repo, "atrium/task-T-1")
    );
    assert!(
        !service
            .is_dirty(&second.path)
            .expect("clean synced worktree")
    );
    assert!(second.path.join("task.txt").is_file());
    assert!(second.path.join("dev.txt").is_file());
    assert_eq!(
        fs::read_to_string(second.path.join("task.txt")).expect("task file"),
        "task work\n"
    );
    assert_eq!(
        fs::read_to_string(second.path.join("dev.txt")).expect("dev file"),
        "dev work\n"
    );

    let parents = env.commit_parents(&repo, &second.head_commit);
    assert_eq!(
        parents.len(),
        3,
        "sync merge commit must have two parents: {parents:?}"
    );
    assert!(parents.iter().skip(1).any(|parent| parent == &task_head));
    assert!(parents.iter().skip(1).any(|parent| parent == &new_dev));

    // A third run with no new default commit reuses the branch without a new sync merge.
    let third = service
        .prepare(&PrepareRequest::new("project-1", "T-1", "run-3"))
        .expect("reuse up to date");
    assert!(third.reused);
    assert!(!third.synced);
    assert_eq!(third.head_commit, second.head_commit);
    assert_eq!(third.base_commit, new_dev);
    assert!(!second.path.exists());
    assert!(third.path.is_dir());
    assert!(!service.is_dirty(&third.path).expect("clean"));
}

#[test]
fn sync_conflict_stays_resolvable_in_new_run_worktree() {
    let env = TestEnv::new("sync-conflict");
    let repo = env.init_repo("project-1", "dev");
    let service = env.service();
    let first = service
        .prepare(&PrepareRequest::new("project-1", "T-1", "run-1"))
        .expect("first prepare");
    fs::write(first.path.join("shared.txt"), "task version\n").expect("write shared");
    let task_head = service
        .commit_all(&first.path, "task: shared change")
        .expect("commit task")
        .expect("task commit");

    let dev_head = env.commit_file(
        &repo,
        "shared.txt",
        "dev version\n",
        "dev: conflicting change",
    );
    let second = service
        .prepare(&PrepareRequest::new("project-1", "T-1", "run-2"))
        .expect("sync conflict stays agent-resolvable");
    assert_eq!(
        second
            .sync_conflict
            .as_deref()
            .map(|text| text.contains("CONFLICT")),
        Some(true),
        "{second:?}"
    );
    assert!(!second.synced);
    assert_eq!(second.branch, "atrium/task-T-1");
    assert_eq!(second.head_commit, task_head);
    assert_eq!(env.head_of(&repo, "atrium/task-T-1"), task_head);
    assert_eq!(env.head_of(&repo, "dev"), dev_head);
    let conflicted = fs::read_to_string(second.path.join("shared.txt")).expect("shared file");
    assert!(conflicted.contains("<<<<<<<"), "{conflicted}");
    assert!(conflicted.contains("task version"));
    assert!(conflicted.contains("dev version"));
    assert!(service.is_dirty(&second.path).expect("conflict dirty"));
    assert_eq!(env.status_porcelain(&repo).trim(), "");
    let conflicted_status = env.status_porcelain(&second.path);
    assert!(
        conflicted_status
            .lines()
            .any(|line| line.ends_with("shared.txt")),
        "{conflicted_status}"
    );

    fs::write(second.path.join("shared.txt"), "resolved version\n").expect("resolve conflict");
    let resolved_head = service
        .commit_all(&second.path, "task: resolve dev sync conflict")
        .expect("commit resolution")
        .expect("resolution commit");
    assert_ne!(resolved_head, task_head);
    assert_eq!(env.head_of(&repo, "atrium/task-T-1"), resolved_head);
    assert_eq!(env.head_of(&repo, "dev"), dev_head);
    assert!(!service.is_dirty(&second.path).expect("resolved clean"));
    assert_eq!(
        fs::read_to_string(second.path.join("shared.txt")).expect("resolved file"),
        "resolved version\n"
    );
}

#[test]
fn dirty_recovery_quarantines_previous_worktree_and_prepares_clean_run() {
    let env = TestEnv::new("dirty-recovery");
    let repo = env.init_repo("project-1", "dev");
    let service = env.service();
    let first = service
        .prepare(&PrepareRequest::new("project-1", "T-recover", "run-1"))
        .expect("prepare first run");
    fs::write(first.path.join("README.md"), "partial timed-out work\n").expect("dirty");
    fs::write(first.path.join("untracked.txt"), "preserved untracked\n").expect("untracked");

    // Default strict preparation still preserves and rejects dirty worktrees.
    let strict = service
        .prepare(&PrepareRequest::new("project-1", "T-recover", "run-strict"))
        .expect_err("strict prepare rejects dirty");
    assert!(matches!(strict, WorktreeError::WorktreeDirty { .. }));
    assert!(first.path.is_dir());

    let recovered = service
        .prepare(&PrepareRequest::new("project-1", "T-recover", "run-2").with_dirty_recovery(true))
        .expect("recovery prepare");
    assert!(!recovered.path.exists() || recovered.path != first.path);
    assert!(!service.is_dirty(&recovered.path).expect("recovered clean"));
    assert_eq!(
        service.head_commit(&recovered.path).expect("head"),
        env.head_of(&repo, "dev")
    );
    let preserved = first
        .path
        .parent()
        .expect("task dir")
        .join("preserved-run-run-1");
    assert!(
        preserved.is_dir(),
        "dirty worktree quarantined at {preserved:?}"
    );
    assert_eq!(
        fs::read_to_string(preserved.join("README.md")).expect("preserved tracked"),
        "partial timed-out work\n"
    );
    assert_eq!(
        fs::read_to_string(preserved.join("untracked.txt")).expect("preserved untracked"),
        "preserved untracked\n"
    );
    assert_eq!(env.status_porcelain(&repo).trim(), "");
}

#[test]
#[allow(clippy::too_many_lines)]
fn dirty_and_untracked_and_interrupted_merge_worktrees_are_rejected_and_preserved() {
    let env = TestEnv::new("dirty");
    let repo = env.init_repo("project-1", "dev");
    let service = env.service();

    // Modified tracked file.
    let modified = service
        .prepare(&PrepareRequest::new("project-1", "T-mod", "run-1"))
        .expect("prepare modified");
    let original_head = service.head_commit(&modified.path).expect("head");
    fs::write(modified.path.join("README.md"), "dirty content\n").expect("modify");
    let error = service
        .prepare(&PrepareRequest::new("project-1", "T-mod", "run-2"))
        .expect_err("dirty modified");
    match &error {
        WorktreeError::WorktreeDirty { path, .. } => assert_eq!(path, &modified.path),
        other => panic!("expected dirty, got {other:?}"),
    }
    assert_infra(&error);
    assert!(modified.path.is_dir());
    assert_eq!(
        service.head_commit(&modified.path).expect("head"),
        original_head
    );
    assert_eq!(env.status_porcelain(&modified.path).trim(), "M README.md");
    assert!(
        !service
            .run_worktree_path("project-1", "T-mod", "run-2")
            .expect("run2")
            .exists()
    );
    let cleanup = service
        .cleanup(&CleanupRequest::for_run("project-1", "T-mod", "run-1").with_delete_branch(true))
        .expect("cleanup dirty");
    assert_eq!(cleanup.removed_worktrees.len(), 0);
    assert!(
        cleanup.preserved_dirty.contains(&modified.path),
        "{cleanup:?}"
    );
    assert!(cleanup.branch_present);
    assert!(modified.path.is_dir());
    assert_eq!(
        fs::read_to_string(modified.path.join("README.md")).expect("content"),
        "dirty content\n"
    );

    // Untracked file only.
    let untracked = service
        .prepare(&PrepareRequest::new("project-1", "T-untracked", "run-1"))
        .expect("prepare untracked");
    fs::write(untracked.path.join("new-untracked.txt"), "keep me\n").expect("untracked");
    assert!(service.is_dirty(&untracked.path).expect("untracked dirty"));
    let error = service
        .prepare(&PrepareRequest::new("project-1", "T-untracked", "run-2"))
        .expect_err("dirty untracked");
    assert!(matches!(error, WorktreeError::WorktreeDirty { .. }));
    assert_infra(&error);
    assert_eq!(
        fs::read_to_string(untracked.path.join("new-untracked.txt")).expect("untracked"),
        "keep me\n"
    );
    assert!(
        !service
            .run_worktree_path("project-1", "T-untracked", "run-2")
            .expect("run2")
            .exists()
    );

    // Interrupted merge marker with an otherwise clean status.
    let interrupted = service
        .prepare(&PrepareRequest::new("project-1", "T-merge", "run-1"))
        .expect("prepare interrupted");
    let git_dir = env.git_dir_of(&interrupted.path);
    let base = service.head_commit(&interrupted.path).expect("head");
    fs::write(git_dir.join("MERGE_HEAD"), format!("{base}\n")).expect("write MERGE_HEAD");
    assert!(
        service
            .is_dirty(&interrupted.path)
            .expect("merge marker dirty")
    );
    let status = service
        .inspect(&interrupted.path)
        .expect("inspect merge marker");
    assert!(status.dirty);
    assert!(
        status
            .dirty_reason
            .as_deref()
            .is_some_and(|reason| reason.contains("merge in progress")),
        "{status:?}"
    );
    let error = service
        .prepare(&PrepareRequest::new("project-1", "T-merge", "run-2"))
        .expect_err("dirty interrupted merge");
    assert!(matches!(error, WorktreeError::WorktreeDirty { .. }));
    assert_infra(&error);
    assert!(git_dir.join("MERGE_HEAD").exists());
    assert!(interrupted.path.is_dir());
    let cleanup = service
        .cleanup(&CleanupRequest::new("project-1", "T-merge").with_delete_branch(true))
        .expect("cleanup interrupted");
    assert!(cleanup.preserved_dirty.contains(&interrupted.path));
    assert!(env.branch_exists(&repo, "atrium/task-T-merge"));
    assert!(git_dir.join("MERGE_HEAD").exists());
}

#[test]
#[allow(clippy::too_many_lines)]
fn path_traversal_symlink_escapes_and_outside_paths_are_rejected() {
    let env = TestEnv::new("paths");
    let repo = env.init_repo("project-1", "dev");
    let service = env.service();

    for bad in [
        "../escape",
        "a/b",
        "a\\b",
        ".",
        "..",
        "",
        "CON",
        "bad id",
        "x;y",
    ] {
        let error = service
            .prepare(&PrepareRequest::new(bad, "T-1", "run-1"))
            .expect_err("bad project id");
        assert!(
            matches!(error, WorktreeError::InvalidIdentifier { .. }),
            "{bad:?}: {error:?}"
        );
        assert_infra(&error);
        let error = service
            .prepare(&PrepareRequest::new("project-1", bad, "run-1"))
            .expect_err("bad task id");
        assert!(
            matches!(error, WorktreeError::InvalidIdentifier { .. }),
            "{bad:?}: {error:?}"
        );
        let error = service
            .prepare(&PrepareRequest::new("project-1", "T-1", bad))
            .expect_err("bad run id");
        assert!(
            matches!(error, WorktreeError::InvalidIdentifier { .. }),
            "{bad:?}: {error:?}"
        );
    }
    assert!(service.run_worktree_path("../escape", "T", "R").is_err());
    assert!(task_branch_name("../escape").is_err());
    assert!(validate_branch_name("dev;rm -rf /").is_err());
    assert!(validate_branch_name("-option").is_err());
    assert!(!env.outside.join("escape").exists());

    // Public worktree helpers reject paths outside the worktree root and missing paths.
    let outside_file = env.outside.join("sentinel.txt");
    fs::write(&outside_file, "outside\n").expect("write outside");
    for error in [
        service.is_dirty(&env.outside).expect_err("outside dirty"),
        service.head_commit(&env.outside).expect_err("outside head"),
        service
            .commit_all(&env.outside, "nope")
            .expect_err("outside commit"),
    ] {
        assert!(matches!(error, WorktreeError::PathEscape(_)), "{error:?}");
        assert_infra(&error);
    }
    let missing = service
        .is_dirty(&env.worktree_root.join("project-1").join("missing"))
        .expect_err("missing worktree");
    assert!(matches!(missing, WorktreeError::WorktreeMissing(_)));
    assert_infra(&missing);

    // Symlinked project directory escaping the worktree root is rejected before creating anything.
    env.init_repo("project-link", "dev");
    let linked_project = env.worktree_root.join("project-link");
    if require_dir_link(&linked_project, &env.outside) {
        let error = service
            .prepare(&PrepareRequest::new("project-link", "T-1", "run-1"))
            .expect_err("symlink project escape");
        assert!(matches!(error, WorktreeError::PathEscape(_)), "{error:?}");
        assert_infra(&error);
        assert!(!env.outside.join("task-T-1").exists());
        assert!(!env.outside.join("task-T-1").join("run-run-1").exists());
    }

    // Symlinked base repository escaping repo_root is rejected.
    let outside_repo = env.outside.join("git-repo");
    fs::create_dir_all(&outside_repo).expect("create outside repo");
    env.fixture_git_ok(&outside_repo, &["init", "-b", "dev"]);
    fs::write(outside_repo.join("README.md"), "outside\n").expect("write");
    env.fixture_git_ok(&outside_repo, &["add", "README.md"]);
    env.fixture_git_ok(&outside_repo, &["commit", "-m", "outside"]);
    let linked_repo = env.repo_root.join("linked-project");
    if require_dir_link(&linked_repo, &outside_repo) {
        let error = service
            .resolve_base("linked-project", None)
            .expect_err("symlink repo escape");
        assert!(matches!(error, WorktreeError::PathEscape(_)), "{error:?}");
        assert_infra(&error);
    }

    // A symlinked run path is never followed or removed by cleanup.
    let task_dir = env.worktree_root.join("project-1").join("task-T-link");
    fs::create_dir_all(&task_dir).expect("create task dir");
    let outside_run = env.outside.join("linked-run-target");
    fs::create_dir_all(&outside_run).expect("create outside run target");
    fs::write(outside_run.join("keep.txt"), "keep\n").expect("write keep");
    let run_link = task_dir.join("run-run-1");
    if require_dir_link(&run_link, &outside_run) {
        let outcome = service
            .cleanup(&CleanupRequest::for_run("project-1", "T-link", "run-1"))
            .expect("cleanup symlink");
        assert_eq!(outcome.removed_worktrees.len(), 0);
        assert!(outside_run.join("keep.txt").is_file());
        assert!(fs::symlink_metadata(&run_link).is_ok());
    }

    // The repository and base branch remain intact.
    assert!(repo.is_dir());
    assert!(env.branch_exists(&repo, "dev"));
    assert_eq!(
        fs::read_to_string(&outside_file).expect("outside intact"),
        "outside\n"
    );
}

#[test]
fn pinned_release_respects_worker_locks_and_rejects_a_redirected_run_path() {
    let env = TestEnv::new("pinned-links");
    let repo = env.init_repo("source", "dev");
    let branch = task_branch_name("T-1").unwrap();
    env.fixture_git_ok(&repo, &["checkout", "-b", &branch]);
    let head = env.commit_file(&repo, "ready.txt", "implementation\n", "prepared");
    env.fixture_git_ok(&repo, &["checkout", "dev"]);
    // The configured project repository can itself be a linked checkout of the cache.
    let project = env.repo_path("project-1");
    env.fixture_git_ok(
        &repo,
        &["worktree", "add", "--detach", &cli_path(&project), "dev"],
    );
    let service = env.service_with_config(
        WorktreeConfig::new(&env.worktree_root, &env.repo_root).with_lock_timeout(Duration::ZERO),
    );
    let request = PrepareRequest::new("project-1", "T-1", "first");
    let prepared = service.prepare_existing(&request, &head).unwrap();
    let paths = service.lock_paths("project-1", "T-1", &branch).unwrap();
    for lock in [paths.repo_lock, paths.task_lock, paths.branch_lock] {
        fs::write(&lock, "busy").unwrap();
        let error = service
            .release_verification(&request, &prepared)
            .expect_err("held lock");
        assert!(matches!(error, WorktreeError::WorktreeLocked { .. }));
        assert_eq!(fs::read(&lock).unwrap(), b"busy");
        fs::remove_file(lock).unwrap();
    }

    let listing = env.worktree_list(&repo);
    let policy = ExecPolicy::builder()
        .allowed_root(&env.root)
        .run_root(&env.run_root)
        .path_dirs(env.policy().path_dirs().iter().cloned())
        .default_output_caps(OutputCaps::per_stream(listing.len() - 12))
        .build()
        .unwrap();
    let bounded = WorktreeService::new(
        service.config().clone(),
        CommandRunner::with_direct_sandbox(policy),
    )
    .unwrap();
    assert!(matches!(
        bounded.release_verification(&request, &prepared),
        Err(WorktreeError::GitFailed {
            operation: "worktree list",
            ..
        })
    ));
    assert_eq!(env.worktree_list(&repo), listing);

    let moved = env.outside.join("moved");
    fs::rename(&prepared.path, &moved).unwrap();
    assert!(create_dir_link(&prepared.path, &moved));
    let error = service
        .release_verification(&request, &prepared)
        .expect_err("redirected run");
    assert!(matches!(error, WorktreeError::PathEscape(_)));
    assert!(fs::symlink_metadata(&prepared.path).is_ok());
    assert_eq!(
        fs::read(moved.join("ready.txt")).unwrap(),
        b"implementation\n"
    );
    assert_eq!(env.head_of(&repo, &branch), head);
}

#[test]
#[allow(clippy::too_many_lines)]
fn cleanup_is_clean_only_idempotent_and_preserves_dirty_outside_and_repo() {
    let env = TestEnv::new("cleanup");
    let repo = env.init_repo("project-1", "dev");
    let service = env.service();
    let base = env.head_of(&repo, "dev");

    let clean = service
        .prepare(&PrepareRequest::new("project-1", "T-clean", "run-1"))
        .expect("prepare clean");
    let first = service
        .cleanup(&CleanupRequest::for_run("project-1", "T-clean", "run-1").with_delete_branch(true))
        .expect("cleanup clean");
    assert_eq!(first.removed_worktrees, vec![clean.path.clone()]);
    assert_eq!(first.preserved_dirty.len(), 0);
    assert!(first.removed_branch);
    assert!(!first.branch_present);
    assert!(!clean.path.exists());
    assert!(!env.branch_exists(&repo, "atrium/task-T-clean"));
    let again = service
        .cleanup(&CleanupRequest::for_run("project-1", "T-clean", "run-1").with_delete_branch(true))
        .expect("idempotent cleanup");
    assert_eq!(again.removed_worktrees.len(), 0);
    assert!(!again.removed_branch);
    assert!(!again.branch_present);
    assert!(repo.is_dir());
    assert!(env.worktree_root.is_dir());

    // Unmerged committed task branch is preserved by safe `git branch -d` after worktree removal.
    let unmerged = service
        .prepare(&PrepareRequest::new("project-1", "T-unmerged", "run-1"))
        .expect("prepare unmerged");
    fs::write(unmerged.path.join("work.txt"), "work\n").expect("write");
    let task_head = service
        .commit_all(&unmerged.path, "task: unmerged work")
        .expect("commit")
        .expect("head");
    let outcome = service
        .cleanup(
            &CleanupRequest::for_run("project-1", "T-unmerged", "run-1").with_delete_branch(true),
        )
        .expect("cleanup unmerged");
    assert_eq!(outcome.removed_worktrees, vec![unmerged.path.clone()]);
    assert!(!unmerged.path.exists());
    assert!(!outcome.removed_branch);
    assert!(outcome.branch_present);
    assert!(env.branch_exists(&repo, "atrium/task-T-unmerged"));
    assert_eq!(env.head_of(&repo, "atrium/task-T-unmerged"), task_head);
    assert_eq!(env.head_of(&repo, "dev"), base);

    // delete_branch=false keeps the branch even when it is merged.
    let keep = service
        .prepare(&PrepareRequest::new("project-1", "T-keep", "run-1"))
        .expect("prepare keep");
    let outcome = service
        .cleanup(&CleanupRequest::for_run("project-1", "T-keep", "run-1"))
        .expect("cleanup keep");
    assert_eq!(outcome.removed_worktrees, vec![keep.path.clone()]);
    assert!(outcome.branch_present);
    assert!(!outcome.removed_branch);
    assert!(env.branch_exists(&repo, "atrium/task-T-keep"));

    // A registered worktree outside the configured worktree root is preserved untouched.
    let outside_wt = env.outside.join("outside-wt-clean");
    env.fixture_git_ok(
        &repo,
        &[
            "worktree",
            "add",
            "-b",
            "atrium/task-T-outside",
            &cli_path(&outside_wt),
            &base,
        ],
    );
    fs::write(outside_wt.join("outside.txt"), "outside worktree\n").expect("write outside wt");
    let outcome = service
        .cleanup(&CleanupRequest::new("project-1", "T-outside").with_delete_branch(true))
        .expect("cleanup outside");
    assert_eq!(outcome.removed_worktrees.len(), 0);
    assert!(
        outcome
            .preserved_outside_root
            .iter()
            .any(|path| path == &fs::canonicalize(&outside_wt).expect("canonical outside wt")),
        "{outcome:?}"
    );
    assert!(outside_wt.is_dir());
    assert_eq!(
        fs::read_to_string(outside_wt.join("outside.txt")).expect("outside file"),
        "outside worktree\n"
    );
    assert!(env.branch_exists(&repo, "atrium/task-T-outside"));
    assert!(repo.is_dir());
    assert!(env.worktree_root.is_dir());
}

#[test]
#[allow(clippy::too_many_lines)]
fn stale_cleanup_removes_only_clean_old_task_worktrees_under_root() {
    let env = TestEnv::new("stale");
    let repo = env.init_repo("project-1", "dev");
    let service = env.service();
    let base = env.head_of(&repo, "dev");
    let clean_a = service
        .prepare(&PrepareRequest::new("project-1", "T-a", "run-1"))
        .expect("prepare a");
    let clean_b = service
        .prepare(&PrepareRequest::new("project-1", "T-b", "run-1"))
        .expect("prepare b");
    let dirty = service
        .prepare(&PrepareRequest::new("project-1", "T-dirty", "run-1"))
        .expect("prepare dirty");
    fs::write(dirty.path.join("dirty.txt"), "dirty\n").expect("write dirty");

    // Outside-root task worktree must be preserved.
    let outside_wt = env.outside.join("outside-wt-stale");
    env.fixture_git_ok(
        &repo,
        &[
            "worktree",
            "add",
            "-b",
            "atrium/task-T-outside",
            &cli_path(&outside_wt),
            &base,
        ],
    );
    fs::write(outside_wt.join("outside.txt"), "outside\n").expect("write outside");
    fs::write(
        env.repo_root.join("not-a-repo-marker"),
        "ignored by unfiltered scan\n",
    )
    .expect("write marker");

    // Non-zero age threshold preserves fresh worktrees.
    let recent = service
        .cleanup_stale(
            &StaleCleanupRequest::for_project("project-1")
                .with_older_than(Duration::from_secs(3600)),
        )
        .expect("recent stale cleanup");
    assert_eq!(recent.removed_worktrees.len(), 0);
    assert!(clean_a.path.is_dir());
    assert!(clean_b.path.is_dir());

    let outcome = service
        .cleanup_stale(&StaleCleanupRequest::for_project("project-1"))
        .expect("stale cleanup");
    assert!(
        outcome.removed_worktrees.contains(&clean_a.path),
        "{outcome:?}"
    );
    assert!(
        outcome.removed_worktrees.contains(&clean_b.path),
        "{outcome:?}"
    );
    assert!(outcome.preserved_dirty.contains(&dirty.path), "{outcome:?}");
    assert!(
        outcome
            .preserved_other
            .iter()
            .any(|path| path == &fs::canonicalize(&outside_wt).expect("canonical outside")),
        "{outcome:?}"
    );
    assert!(!clean_a.path.exists());
    assert!(!clean_b.path.exists());
    assert!(dirty.path.is_dir());
    assert_eq!(
        fs::read_to_string(dirty.path.join("dirty.txt")).expect("dirty preserved"),
        "dirty\n"
    );
    assert!(outside_wt.is_dir());
    assert_eq!(
        fs::read_to_string(outside_wt.join("outside.txt")).expect("outside preserved"),
        "outside\n"
    );
    // Stale cleanup preserves task branches for reuse.
    assert!(env.branch_exists(&repo, "atrium/task-T-a"));
    assert!(env.branch_exists(&repo, "atrium/task-T-b"));
    assert!(env.branch_exists(&repo, "atrium/task-T-outside"));
    let listing = env.worktree_list(&repo);
    assert!(!listing.contains("task-T-a"));
    assert!(!listing.contains("task-T-b"));
    assert!(listing.contains("task-T-dirty"));
    assert!(listing.contains("outside-wt-stale"));

    // Unfiltered sweep tolerates non-repository entries under repo_root.
    let all = service
        .cleanup_stale(&StaleCleanupRequest::new())
        .expect("unfiltered stale cleanup");
    assert_eq!(all.removed_worktrees.len(), 0);
    assert!(dirty.path.is_dir());
    let filtered_missing = service
        .cleanup_stale(&StaleCleanupRequest::for_project("missing-project"))
        .expect_err("missing filtered repo");
    assert!(matches!(
        filtered_missing,
        WorktreeError::RepoMissing { .. }
    ));
    assert_infra(&filtered_missing);
}

#[test]
fn merge_to_default_success_advances_dev_with_no_ff_merge_commit_and_can_cleanup() {
    let env = TestEnv::new("merge-success");
    let repo = env.init_repo("project-1", "dev");
    let service = env.service();
    let base = env.head_of(&repo, "dev");
    let handle = service
        .prepare(&PrepareRequest::new("project-1", "T-merge", "run-1"))
        .expect("prepare");
    fs::write(handle.path.join("feature.txt"), "feature work\n").expect("write feature");
    let task_head = service
        .commit_all(&handle.path, "task: feature work")
        .expect("commit")
        .expect("task head");

    let request = MergeToDefaultRequest::new("project-1", "T-merge", &task_head, "dev")
        .with_expected_target_head(&base);
    let outcome = service.merge_to_default(&request).expect("merge success");
    assert!(!outcome.already_merged);
    assert_eq!(outcome.task_branch, "atrium/task-T-merge");
    assert_eq!(outcome.task_head, task_head);
    assert_eq!(outcome.target_branch, "dev");
    assert_eq!(outcome.merge_commit, outcome.target_head);
    assert_ne!(outcome.target_head, base);
    assert_eq!(env.head_of(&repo, "dev"), outcome.target_head);
    assert_eq!(env.head_of(&repo, "atrium/task-T-merge"), task_head);
    let parents = env.commit_parents(&repo, &outcome.merge_commit);
    assert_eq!(
        parents.len(),
        3,
        "expected --no-ff merge commit: {parents:?}"
    );
    assert!(parents.iter().skip(1).any(|parent| parent == &base));
    assert!(parents.iter().skip(1).any(|parent| parent == &task_head));
    assert_eq!(
        fs::read_to_string(repo.join("feature.txt")).expect("merged file"),
        "feature work\n"
    );
    assert_eq!(env.status_porcelain(&repo).trim(), "");
    assert!(handle.path.is_dir());
    assert_eq!(
        service.head_commit(&handle.path).expect("task untouched"),
        task_head
    );
    assert!(!service.is_dirty(&handle.path).expect("task worktree clean"));
    assert_eq!(
        fs::read_to_string(handle.path.join("feature.txt")).expect("task file"),
        "feature work\n"
    );

    // Repeating the same merge is an idempotent no-op (task head already reachable).
    let repeat = service.merge_to_default(&request).expect("repeat merge");
    assert!(repeat.already_merged);
    assert_eq!(repeat.target_head, outcome.target_head);
    assert_eq!(repeat.merge_commit, outcome.target_head);
    assert_eq!(env.head_of(&repo, "dev"), outcome.target_head);

    // Merged branch is now safely deletable after worktree cleanup.
    let cleanup = service
        .cleanup(&CleanupRequest::for_run("project-1", "T-merge", "run-1").with_delete_branch(true))
        .expect("cleanup merged");
    assert_eq!(cleanup.removed_worktrees, vec![handle.path.clone()]);
    assert!(cleanup.removed_branch);
    assert!(!cleanup.branch_present);
    assert!(!env.branch_exists(&repo, "atrium/task-T-merge"));
}

#[test]
fn merge_to_default_recovery_accepts_deleted_merged_branch_but_rejects_missing_unmerged_branch() {
    let env = TestEnv::new("merge-deleted-branch");
    let repo = env.init_repo("project-1", "dev");
    let service = env.service();
    let base = env.head_of(&repo, "dev");
    let handle = service
        .prepare(&PrepareRequest::new("project-1", "T-merged", "run-1"))
        .expect("prepare");
    fs::write(handle.path.join("feature.txt"), "merged work\n").expect("write feature");
    let task_head = service
        .commit_all(&handle.path, "task: merged work")
        .expect("commit")
        .expect("task head");
    let request = MergeToDefaultRequest::new("project-1", "T-merged", &task_head, "dev")
        .with_expected_target_head(&base);
    let first = service.merge_to_default(&request).expect("initial merge");
    assert!(!first.already_merged);
    let cleanup = service
        .cleanup(&CleanupRequest::new("project-1", "T-merged").with_delete_branch(true))
        .expect("cleanup merged branch");
    assert!(cleanup.removed_branch);
    assert!(!env.branch_exists(&repo, "atrium/task-T-merged"));

    // A retry after cleanup deleted the merged task branch must be an idempotent no-op
    // because the expected task head is already reachable from dev.
    let retry = service
        .merge_to_default(&request)
        .expect("retry after cleanup deleted merged branch");
    assert!(retry.already_merged);
    assert_eq!(retry.task_head, task_head);
    assert_eq!(retry.target_head, first.target_head);
    assert_eq!(retry.merge_commit, first.target_head);
    assert_eq!(env.head_of(&repo, "dev"), first.target_head);
    assert!(
        !env.worktree_list(&repo).contains("atrium/task-T-merged"),
        "retry must not create a worktree for the deleted branch"
    );

    // A missing branch whose expected head was never merged must still fail loudly.
    let unmerged = service
        .prepare(&PrepareRequest::new("project-1", "T-unmerged", "run-1"))
        .expect("prepare unmerged");
    fs::write(unmerged.path.join("unmerged.txt"), "not merged\n").expect("write unmerged");
    let unmerged_head = service
        .commit_all(&unmerged.path, "task: unmerged work")
        .expect("commit unmerged")
        .expect("unmerged head");
    let unmerged_cleanup = service
        .cleanup(&CleanupRequest::new("project-1", "T-unmerged").with_delete_branch(true))
        .expect("cleanup unmerged worktree");
    assert!(
        !unmerged_cleanup.removed_branch,
        "unmerged branch is preserved"
    );
    env.fixture_git_ok(&repo, &["branch", "-D", "atrium/task-T-unmerged"]);
    assert!(!env.branch_exists(&repo, "atrium/task-T-unmerged"));
    let error = service
        .merge_to_default(&MergeToDefaultRequest::new(
            "project-1",
            "T-unmerged",
            &unmerged_head,
            "dev",
        ))
        .expect_err("missing unmerged branch must fail");
    assert!(matches!(error, WorktreeError::TaskBranchMissing { .. }));
    assert_infra(&error);
    assert_eq!(env.head_of(&repo, "dev"), first.target_head);
}

#[test]
fn merge_to_default_works_from_bare_repo_with_integration_worktree_under_worker_root() {
    let env = TestEnv::new("merge-bare");
    let repo = env.init_bare_repo_from_source("bare-project", "dev");
    let service = env.service();
    let base = env.head_of(&repo, "dev");
    let handle = service
        .prepare(&PrepareRequest::new("bare-project", "T-bare", "run-1"))
        .expect("prepare bare");
    fs::write(handle.path.join("bare-feature.txt"), "bare feature\n").expect("write");
    let task_head = service
        .commit_all(&handle.path, "task: bare feature")
        .expect("commit")
        .expect("head");
    let outcome = service
        .merge_to_default(&MergeToDefaultRequest::new(
            "bare-project",
            "T-bare",
            &task_head,
            "dev",
        ))
        .expect("merge bare success");
    assert!(!outcome.already_merged);
    assert_eq!(env.head_of(&repo, "dev"), outcome.target_head);
    assert_eq!(
        env.fixture_git_ok(&repo, &["rev-parse", "dev^{tree}"])
            .trim()
            .len(),
        40
    );
    let listing = env.worktree_list(&repo);
    assert!(
        !listing.contains(".atrium-integration"),
        "integration worktree cleaned: {listing}"
    );
    let integrations = env.worktree_root.join(".atrium-integration");
    if integrations.is_dir() {
        assert!(
            fs::read_dir(&integrations)
                .expect("read integration dir")
                .next()
                .is_none(),
            "integration directory should be empty"
        );
    }
    let show = env.fixture_git_ok(&repo, &["show", "dev:bare-feature.txt"]);
    assert_eq!(show, "bare feature\n");
    assert_eq!(env.head_of(&repo, "atrium/task-T-bare"), task_head);
    assert!(handle.path.is_dir());
    let parents = env.commit_parents(&repo, &outcome.merge_commit);
    assert_eq!(parents.len(), 3);
    assert!(parents.iter().skip(1).any(|parent| parent == &base));
    assert!(parents.iter().skip(1).any(|parent| parent == &task_head));
}

#[test]
fn merge_conflict_aborts_leaving_default_branch_and_task_untouched() {
    let env = TestEnv::new("merge-conflict");
    let repo = env.init_repo("project-1", "dev");
    let service = env.service();
    let handle = service
        .prepare(&PrepareRequest::new("project-1", "T-conflict", "run-1"))
        .expect("prepare");
    fs::write(handle.path.join("shared.txt"), "task branch change\n").expect("write task");
    let task_head = service
        .commit_all(&handle.path, "task: conflicting change")
        .expect("commit")
        .expect("task head");
    let dev_head = env.commit_file(
        &repo,
        "shared.txt",
        "dev branch change\n",
        "dev: conflicting change",
    );

    let error = service
        .merge_to_default(&MergeToDefaultRequest::new(
            "project-1",
            "T-conflict",
            &task_head,
            "dev",
        ))
        .expect_err("merge conflict");
    match &error {
        WorktreeError::WorktreeConflict { operation, .. } => assert_eq!(*operation, "merge"),
        other => panic!("expected merge conflict, got {other:?}"),
    }
    assert_infra(&error);
    assert_eq!(env.head_of(&repo, "dev"), dev_head);
    assert_eq!(env.head_of(&repo, "atrium/task-T-conflict"), task_head);
    assert!(
        env.status_porcelain(&repo).trim().is_empty(),
        "base checkout clean after abort"
    );
    assert_eq!(
        fs::read_to_string(repo.join("shared.txt")).expect("dev file"),
        "dev branch change\n"
    );
    assert!(!env.git_dir_of(&repo).join("MERGE_HEAD").exists());
    assert!(handle.path.is_dir());
    assert_eq!(
        service.head_commit(&handle.path).expect("task head"),
        task_head
    );
    assert!(!service.is_dirty(&handle.path).expect("task clean"));
    assert_eq!(
        fs::read_to_string(handle.path.join("shared.txt")).expect("task file"),
        "task branch change\n"
    );
    assert!(env.worktree_list(&repo).contains("atrium/task-T-conflict"));

    // The conflict remains reproducible but never mutates dev.
    let again = service
        .merge_to_default(&MergeToDefaultRequest::new(
            "project-1",
            "T-conflict",
            &task_head,
            "dev",
        ))
        .expect_err("second merge conflict");
    assert!(matches!(again, WorktreeError::WorktreeConflict { .. }));
    assert_eq!(env.head_of(&repo, "dev"), dev_head);
    assert_eq!(env.status_porcelain(&repo).trim(), "");
}

#[test]
#[allow(clippy::too_many_lines)]
fn merge_refuses_main_master_force_wrong_target_and_head_mismatches() {
    let env = TestEnv::new("merge-refuse");
    let repo = env.init_repo("project-1", "dev");
    let service = env.service();
    let base = env.head_of(&repo, "dev");
    let handle = service
        .prepare(&PrepareRequest::new("project-1", "T-merge", "run-1"))
        .expect("prepare");
    fs::write(handle.path.join("feature.txt"), "feature\n").expect("write");
    let task_head = service
        .commit_all(&handle.path, "task: feature")
        .expect("commit")
        .expect("task head");
    let task_worktree_list = env.worktree_list(&repo);

    for protected in ["main", "master", "MAIN", "refs/heads/master"] {
        let error = service
            .merge_to_default(&MergeToDefaultRequest::new(
                "project-1",
                "T-merge",
                &task_head,
                protected,
            ))
            .expect_err("protected target");
        assert!(
            matches!(error, WorktreeError::ProtectedBranch(_)),
            "{protected}: {error:?}"
        );
        assert_infra(&error);
    }
    let mut forced = MergeToDefaultRequest::new("project-1", "T-merge", &task_head, "dev");
    forced.force = true;
    let error = service
        .merge_to_default(&forced)
        .expect_err("force rejected");
    assert!(matches!(error, WorktreeError::ForceNotAllowed));
    assert_infra(&error);

    let error = service
        .merge_to_default(&MergeToDefaultRequest::new(
            "project-1",
            "T-merge",
            &task_head,
            "release",
        ))
        .expect_err("wrong target");
    assert!(matches!(
        error,
        WorktreeError::TargetBranchMismatch { ref expected, ref actual }
            if expected == "dev" && actual == "release"
    ));
    assert_infra(&error);

    let error = service
        .merge_to_default(&MergeToDefaultRequest::new(
            "project-1",
            "T-merge",
            &base,
            "dev",
        ))
        .expect_err("wrong task head");
    assert!(matches!(
        error,
        WorktreeError::BranchHeadMismatch { ref branch, ref expected, ref actual }
            if branch == "atrium/task-T-merge" && expected == &base && actual == &task_head
    ));
    assert_infra(&error);

    let error = service
        .merge_to_default(
            &MergeToDefaultRequest::new("project-1", "T-merge", &task_head, "dev")
                .with_expected_target_head(&task_head),
        )
        .expect_err("wrong target head");
    assert!(matches!(
        error,
        WorktreeError::TargetHeadMismatch { ref expected, ref actual }
            if expected == &task_head && actual == &base
    ));
    assert_infra(&error);

    let error = service
        .merge_to_default(&MergeToDefaultRequest::new(
            "project-1",
            "T-missing",
            &task_head,
            "dev",
        ))
        .expect_err("missing task branch");
    assert!(matches!(error, WorktreeError::TaskBranchMissing { .. }));
    assert_infra(&error);

    let error = service
        .merge_to_default(&MergeToDefaultRequest::new(
            "project-1",
            "T-merge",
            "not-an-oid",
            "dev",
        ))
        .expect_err("invalid oid");
    assert!(matches!(error, WorktreeError::InvalidCommit(_)));
    assert_infra(&error);

    let error = service
        .merge_to_default(&MergeToDefaultRequest::new(
            "project-1",
            "T-merge",
            &task_head,
            "bad branch",
        ))
        .expect_err("invalid target branch");
    assert!(matches!(error, WorktreeError::InvalidBranchName(_)));
    assert_infra(&error);

    let error = service
        .merge_to_default(&MergeToDefaultRequest::new(
            "../escape",
            "T-merge",
            &task_head,
            "dev",
        ))
        .expect_err("invalid project id");
    assert!(matches!(error, WorktreeError::InvalidIdentifier { .. }));
    assert_infra(&error);

    assert_eq!(env.head_of(&repo, "dev"), base);
    assert_eq!(env.head_of(&repo, "atrium/task-T-merge"), task_head);
    assert_eq!(env.worktree_list(&repo), task_worktree_list);
    assert_eq!(
        fs::read_to_string(handle.path.join("feature.txt")).expect("feature"),
        "feature\n"
    );
    assert!(!env.branch_exists(&repo, "main"));
    assert!(!env.branch_exists(&repo, "master"));
}

#[test]
#[allow(clippy::too_many_lines)]
fn lock_files_prevent_races_and_return_typed_lock_errors_and_concurrent_prepare_is_unique() {
    let env = TestEnv::new("locks");
    let repo = env.init_repo("project-1", "dev");
    let base = env.head_of(&repo, "dev");

    let blocked_config = WorktreeConfig::new(&env.worktree_root, &env.repo_root)
        .with_lock_timeout(Duration::from_millis(80));
    let blocked_service = env.service_with_config(blocked_config);
    let paths = blocked_service
        .lock_paths("project-1", "T-lock", "atrium/task-T-lock")
        .expect("lock paths");
    assert!(
        paths
            .repo_lock
            .starts_with(env.repo_root.join(".atrium-locks"))
    );
    assert!(
        paths
            .task_lock
            .starts_with(env.worktree_root.join(".atrium-locks"))
    );
    assert!(
        paths
            .branch_lock
            .starts_with(env.worktree_root.join(".atrium-locks"))
    );
    assert_ne!(paths.repo_lock, paths.task_lock);
    assert_ne!(paths.task_lock, paths.branch_lock);
    fs::write(&paths.repo_lock, "held by test\n").expect("hold lock");
    let error = blocked_service
        .prepare(&PrepareRequest::new("project-1", "T-lock", "run-1"))
        .expect_err("lock timeout");
    assert!(
        matches!(error, WorktreeError::WorktreeLocked { .. }),
        "{error:?}"
    );
    assert_infra(&error);
    assert!(
        !blocked_service
            .run_worktree_path("project-1", "T-lock", "run-1")
            .expect("path")
            .exists()
    );
    fs::remove_file(&paths.repo_lock).expect("release lock");
    let prepared = blocked_service
        .prepare(&PrepareRequest::new("project-1", "T-lock", "run-1"))
        .expect("prepare after lock released");
    assert!(prepared.path.is_dir());

    let config = WorktreeConfig::new(&env.worktree_root, &env.repo_root)
        .with_lock_timeout(Duration::from_secs(60));
    let service = Arc::new(env.service_with_config(config));
    let barrier = Arc::new(Barrier::new(4));
    let mut threads = Vec::new();
    for index in 0..4 {
        let service = Arc::clone(&service);
        let barrier = Arc::clone(&barrier);
        threads.push(std::thread::spawn(move || {
            barrier.wait();
            service.prepare(&PrepareRequest::new(
                "project-1",
                "T-concurrent",
                format!("run-{index}"),
            ))
        }));
    }
    let results: Vec<_> = threads
        .into_iter()
        .map(|thread| thread.join().expect("join prepare thread"))
        .collect();
    let mut seen_paths = BTreeSet::new();
    for result in results {
        let handle = result.expect("concurrent prepare should serialize cleanly");
        assert_eq!(handle.branch, "atrium/task-T-concurrent");
        assert_eq!(handle.base_commit, base);
        assert_eq!(handle.head_commit, base);
        seen_paths.insert(handle.path);
    }
    let task_dir = env
        .worktree_root
        .join("project-1")
        .join("task-T-concurrent");
    let existing: Vec<PathBuf> = fs::read_dir(&task_dir)
        .expect("read task dir")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    assert_eq!(
        existing.len(),
        1,
        "exactly one run worktree may remain: {existing:?}"
    );
    assert_eq!(
        existing[0],
        fs::canonicalize(existing[0].clone()).expect("canonical")
    );
    assert!(seen_paths.iter().any(|path| path == &existing[0]));
    assert_eq!(service.head_commit(&existing[0]).expect("head"), base);
    assert!(!service.is_dirty(&existing[0]).expect("clean"));
    assert_eq!(
        env.worktree_list(&repo)
            .matches("branch refs/heads/atrium/task-T-concurrent")
            .count(),
        1
    );

    // Lock files are cleaned up after successful operations.
    assert!(!paths.repo_lock.exists());
    assert!(!paths.task_lock.exists());
    assert!(!paths.branch_lock.exists());
}

#[test]
fn no_host_git_config_is_read_or_written_and_isolated_home_is_ignored() {
    let env = TestEnv::new("config-isolation");
    let before = host_git_config_snapshot();

    // Prepare the runner (which prepares isolated HOME/TMP under the run root) and plant a
    // sentinel global config in the isolated HOME. Git must ignore it and never write it.
    let runner = env.runner();
    let isolated_home = env.run_root.join("home");
    fs::create_dir_all(&isolated_home).expect("isolated home");
    let isolated_config = isolated_home.join(".gitconfig");
    let sentinel = "[user]\n\tname = Isolated Sentinel\n\temail = sentinel@atrium.invalid\n";
    fs::write(&isolated_config, sentinel).expect("write isolated sentinel");

    let repo = env.init_repo("project-1", "dev");
    let identity = GitIdentity {
        name: "Atrium Isolated Worker".to_owned(),
        email: "isolated@atrium.invalid".to_owned(),
    };
    let config =
        WorktreeConfig::new(&env.worktree_root, &env.repo_root).with_identity(identity.clone());
    let service = WorktreeService::new(config, runner).expect("service");
    let handle = service
        .prepare(&PrepareRequest::new("project-1", "T-config", "run-1"))
        .expect("prepare");
    fs::write(handle.path.join("config-test.txt"), "data\n").expect("write");
    let task_head = service
        .commit_all(&handle.path, "task: config isolation")
        .expect("commit")
        .expect("head");
    let merge = service
        .merge_to_default(&MergeToDefaultRequest::new(
            "project-1",
            "T-config",
            &task_head,
            "dev",
        ))
        .expect("merge");
    service
        .cleanup(&CleanupRequest::for_run("project-1", "T-config", "run-1"))
        .expect("cleanup");

    for commit in [&task_head, &merge.merge_commit] {
        let author = env
            .fixture_git_ok(&repo, &["show", "-s", "--format=%an%x1f%ae", commit])
            .trim()
            .to_owned();
        assert_eq!(author, format!("{}\u{1f}{}", identity.name, identity.email));
        assert!(!author.contains("Sentinel"));
    }
    assert_eq!(
        fs::read_to_string(&isolated_config).expect("isolated config intact"),
        sentinel
    );
    assert_eq!(host_git_config_snapshot(), before);
    assert!(!env.fixture_home.join(".gitconfig").exists());
}

#[test]
fn config_root_containment_is_enforced() {
    let env = TestEnv::new("config");
    let relative = WorktreeConfig::new("relative/worktrees", &env.repo_root);
    let error = WorktreeService::new(relative, env.runner())
        .err()
        .expect("relative root");
    assert!(
        matches!(error, WorktreeError::InvalidConfig(_)),
        "{error:?}"
    );
    assert_infra(&error);

    let missing = WorktreeConfig::new(env.worktree_root.join("missing"), &env.repo_root);
    let error = WorktreeService::new(missing, env.runner())
        .err()
        .expect("missing root");
    assert!(
        matches!(error, WorktreeError::InvalidConfig(_)),
        "{error:?}"
    );
    assert_infra(&error);

    let sibling = std::env::temp_dir().join(unique_name("outside-root"));
    fs::create_dir_all(&sibling).expect("create sibling");
    let outside = WorktreeConfig::new(&sibling, &env.repo_root);
    let error = WorktreeService::new(outside, env.runner())
        .err()
        .expect("outside allowed root");
    assert!(matches!(error, WorktreeError::PathEscape(_)), "{error:?}");
    assert_infra(&error);
    let _ = fs::remove_dir_all(&sibling);

    let service = env.service();
    let base_repo = env.init_repo("project-1", "dev");
    let mapped = env.outside.join("mapped-repo");
    fs::create_dir_all(&mapped).expect("mapped dir");
    let config = WorktreeConfig::new(&env.worktree_root, &env.repo_root)
        .with_project_repo("project-mapped", &mapped);
    let error = WorktreeService::new(config, env.runner())
        .err()
        .expect("mapped repo outside repo root");
    assert!(matches!(error, WorktreeError::PathEscape(_)), "{error:?}");
    assert_infra(&error);
    assert!(base_repo.is_dir());
    let handle = service
        .prepare(&PrepareRequest::new("project-1", "T-1", "run-1"))
        .expect("prepare");
    assert!(handle.path.starts_with(&env.worktree_root));

    // A mapped base repository inside repo_root is accepted.
    let inside_mapped = env.init_repo("custom-dir", "dev");
    let mapped_service = env.service_with_config(
        WorktreeConfig::new(&env.worktree_root, &env.repo_root)
            .with_project_repo("project-mapped-ok", &inside_mapped),
    );
    let mapped_base = mapped_service
        .resolve_base("project-mapped-ok", None)
        .expect("mapped base resolution");
    assert_eq!(mapped_base.commit, env.head_of(&inside_mapped, "dev"));
    let mapped_handle = mapped_service
        .prepare(&PrepareRequest::new("project-mapped-ok", "T-1", "run-1"))
        .expect("mapped prepare");
    assert!(mapped_handle.path.starts_with(&env.worktree_root));
}

#[test]
fn error_helpers_and_path_helpers_map_through_core_failure_classification() {
    let env = TestEnv::new("mapping");
    let repo = env.init_repo("project-1", "dev");
    let service = env.service();

    // Invalid identifier via operation.
    let error = service
        .prepare(&PrepareRequest::new("../escape", "T", "run"))
        .expect_err("bad id");
    assert_infra(&error);

    // Missing repo.
    let error = service
        .resolve_base("missing", None)
        .expect_err("missing repo");
    assert_infra(&error);

    // Dirty error.
    let handle = service
        .prepare(&PrepareRequest::new("project-1", "T-dirty", "run-1"))
        .expect("prepare");
    fs::write(handle.path.join("dirty.txt"), "x").expect("write");
    let dirty_error = service
        .prepare(&PrepareRequest::new("project-1", "T-dirty", "run-2"))
        .expect_err("dirty");
    assert_infra(&dirty_error);

    // Merge conflict error.
    fs::write(handle.path.join("README.md"), "task change\n").expect("modify");
    let task_head = service
        .commit_all(&handle.path, "task: conflict")
        .expect("commit")
        .expect("head");
    let _dev_head = env.commit_file(&repo, "README.md", "dev change\n", "dev: conflict");
    let conflict_error = service
        .merge_to_default(&MergeToDefaultRequest::new(
            "project-1",
            "T-dirty",
            &task_head,
            "dev",
        ))
        .expect_err("merge conflict");
    assert_infra(&conflict_error);

    // Git failure error through a command the service rejects (invalid object id is typed too).
    let invalid_commit = service
        .diff_stat(&handle.path, "not-an-oid")
        .expect_err("invalid commit");
    assert_infra(&invalid_commit);

    // Lock error.
    let paths = service
        .lock_paths("project-1", "T-lock", "atrium/task-T-lock")
        .expect("lock paths");
    fs::write(&paths.repo_lock, "held\n").expect("hold");
    let short_service = env.service_with_config(
        WorktreeConfig::new(&env.worktree_root, &env.repo_root)
            .with_lock_timeout(Duration::from_millis(30)),
    );
    let lock_error = short_service
        .prepare(&PrepareRequest::new("project-1", "T-lock", "run-1"))
        .expect_err("lock");
    assert_infra(&lock_error);
    fs::remove_file(&paths.repo_lock).expect("remove lock");

    for error in [
        error,
        dirty_error,
        conflict_error,
        lock_error,
        invalid_commit,
        worktree_git_failed(),
    ] {
        assert_infra(&error);
    }
    assert_eq!(
        atrium_core::FailureReason::WorktreeFailed.class(),
        FailureClass::Infrastructure
    );
}

fn worktree_git_failed() -> WorktreeError {
    WorktreeError::GitFailed {
        operation: "test",
        exit_code: Some(1),
        summary: "failed".to_owned(),
    }
}

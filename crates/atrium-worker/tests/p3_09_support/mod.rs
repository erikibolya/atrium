//! Shared helpers for P3-09 worker tests (real git temp repos/bare origin, fixture manifests).

#![allow(dead_code, clippy::too_many_lines, clippy::similar_names)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use atrium_contracts::ids::Sha256Hash;
use atrium_contracts::renderer::{RendererAdapter, RendererRegistration};
use atrium_contracts::time::Timestamp;
use atrium_contracts::updates::{
    SignedUpdateManifest, TrustedUpdateKey, TrustedUpdateKeys, UpdateDependencyArtifact,
    UpdateManifest, UpdateRendererArtifact, UpdateWorkerArtifact, WorkerUpdateJobDispatch,
    fixture_sign_manifest,
};
use atrium_contracts::worker::WorkerRestartPolicy;
use atrium_worker::config::{
    DATA_DIR_ENV, OPENCODE_BIN_ENV, REPO_ROOT_ENV, RUNTIME_ENV, SERVER_URL_ENV, TMP_ROOT_ENV,
    TOKEN_FILE_ENV, TOOLCHAIN_PATH_ENV, WORKTREE_ROOT_ENV, WorkerConfig,
};
use atrium_worker::runtime::WorkerServices;
use atrium_worker::update::drain::{DrainGate, DrainGateError, DrainReport};
use atrium_worker::update::install::{
    RestartOutcome, RestartPlan, RestartRequester, UpdateArtifactFetcher, UpdateFailure,
};

pub const WORKER_TOKEN: &str = "atr_agt_TEST_p309_worker_token_0123456789abcdefghij";
pub const PROJECT_ID: &str = "p309proj1";
pub const FIXTURE_KEY_ID: &str = "fixture-key-p309";
pub const FIXTURE_PUBLIC_KEY: &str = "TEST_FIXTURE_P309_PUBLIC_KEY_NOT_SECRET";
pub const TARGET_VERSION: &str = "0.2.0";
pub const EXPECTED_COMMIT: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub const MERGE_COMMIT: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

static TEST_SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn unique_name() -> String {
    let id = TEST_SEQUENCE.fetch_add(1, Ordering::SeqCst);
    format!("q{:x}{:x}", std::process::id() & 0xfff, id)
}

pub fn find_git_executable() -> PathBuf {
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
    panic!("git executable not found in PATH");
}

pub fn extra_tool_dirs() -> Vec<PathBuf> {
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot")
            .map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from);
        vec![root.join("System32")]
    } else {
        ["/bin", "/usr/bin"]
            .into_iter()
            .map(PathBuf::from)
            .filter(|path| path.is_dir())
            .collect()
    }
}

pub fn cli_path(path: &Path) -> String {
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

pub struct TestEnv {
    pub root: PathBuf,
    pub data_dir: PathBuf,
    pub repo_root: PathBuf,
    pub worktree_root: PathBuf,
    pub tmp_root: PathBuf,
    pub toolchain_dir: PathBuf,
    pub token_file: PathBuf,
    pub fixture_home: PathBuf,
    pub fixture_tmp: PathBuf,
    pub fixture_hooks: PathBuf,
    pub git_exe: PathBuf,
    pub git_dir: PathBuf,
}

impl TestEnv {
    pub fn new() -> Self {
        let root = std::env::temp_dir().join(unique_name());
        let data_dir = root.join("d");
        let repo_root = root.join("r");
        let worktree_root = root.join("w");
        let tmp_root = root.join("t");
        let toolchain_dir = root.join("b");
        let fixture_home = root.join("h");
        let fixture_tmp = root.join("p");
        let fixture_hooks = root.join("k");
        for dir in [
            &data_dir,
            &repo_root,
            &worktree_root,
            &tmp_root,
            &toolchain_dir,
            &fixture_home,
            &fixture_tmp,
            &fixture_hooks,
        ] {
            fs::create_dir_all(dir).expect("create test dir");
        }
        let token_file = root.join("worker.token");
        fs::write(&token_file, format!("{WORKER_TOKEN}\n")).expect("write token file");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&token_file, fs::Permissions::from_mode(0o600))
                .expect("chmod token file");
        }
        let git_exe = find_git_executable();
        let git_dir =
            fs::canonicalize(git_exe.parent().expect("git parent")).expect("canonical git dir");
        let root = fs::canonicalize(&root).expect("canonical root");
        let canonical = |dir: PathBuf| fs::canonicalize(dir).expect("canonical dir");
        Self {
            data_dir: canonical(data_dir),
            repo_root: canonical(repo_root),
            worktree_root: canonical(worktree_root),
            tmp_root: canonical(tmp_root),
            toolchain_dir: canonical(toolchain_dir),
            fixture_home: canonical(fixture_home),
            fixture_tmp: canonical(fixture_tmp),
            fixture_hooks: canonical(fixture_hooks),
            token_file,
            git_exe,
            git_dir,
            root,
        }
    }

    pub fn toolchain_path_string(&self) -> String {
        let mut parts = vec![cli_path(&self.toolchain_dir), cli_path(&self.git_dir)];
        for dir in extra_tool_dirs() {
            parts.push(cli_path(&dir));
        }
        parts.join(if cfg!(windows) { ";" } else { ":" })
    }

    pub fn config(&self) -> WorkerConfig {
        self.config_at("http://127.0.0.1:9", "opencode")
    }

    pub fn config_at(&self, server: &str, runtime: &str) -> WorkerConfig {
        let env = BTreeMap::from([
            (SERVER_URL_ENV.to_owned(), server.to_owned()),
            (
                TOKEN_FILE_ENV.to_owned(),
                self.token_file.to_string_lossy().into_owned(),
            ),
            (
                DATA_DIR_ENV.to_owned(),
                self.data_dir.to_string_lossy().into_owned(),
            ),
            (
                REPO_ROOT_ENV.to_owned(),
                self.repo_root.to_string_lossy().into_owned(),
            ),
            (
                WORKTREE_ROOT_ENV.to_owned(),
                self.worktree_root.to_string_lossy().into_owned(),
            ),
            (
                TMP_ROOT_ENV.to_owned(),
                self.tmp_root.to_string_lossy().into_owned(),
            ),
            (TOOLCHAIN_PATH_ENV.to_owned(), self.toolchain_path_string()),
            (OPENCODE_BIN_ENV.to_owned(), "missing-opencode".to_owned()),
            (RUNTIME_ENV.to_owned(), runtime.to_owned()),
        ]);
        WorkerConfig::from_lookup(|name| env.get(name).cloned()).expect("worker config")
    }

    pub fn services(&self) -> Arc<WorkerServices> {
        Arc::new(WorkerServices::build(Arc::new(self.config())).expect("worker services"))
    }

    pub fn fixture_command(&self, cwd: &Path, args: &[&str]) -> Command {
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
        command.env(
            "PATH",
            path_parts.join(if cfg!(windows) { ";" } else { ":" }),
        );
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

    pub fn fixture_git(&self, cwd: &Path, args: &[&str]) -> (bool, String, String) {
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

    pub fn fixture_git_ok(&self, cwd: &Path, args: &[&str]) -> String {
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

    pub fn commit_file(&self, repo: &Path, name: &str, content: &str, message: &str) -> String {
        fs::write(repo.join(name), content).expect("write repo file");
        self.fixture_git_ok(repo, &["add", "-A"]);
        self.fixture_git_ok(repo, &["commit", "--no-verify", "-m", message]);
        self.fixture_git_ok(repo, &["rev-parse", "HEAD"])
            .trim()
            .to_owned()
    }

    /// Creates a bare origin and a base repository at `<repo_root>/<project_id>` with an initial
    /// `dev` commit pushed to origin/dev.
    pub fn init_repo_with_origin(&self) -> (PathBuf, PathBuf, String) {
        self.init_repo_with_origin_for(PROJECT_ID)
    }

    /// Creates a bare origin and a base repository at `<repo_root>/<project_id>` with an initial
    /// `dev` commit pushed to origin/dev for an explicit project identifier.
    pub fn init_repo_with_origin_for(&self, project_id: &str) -> (PathBuf, PathBuf, String) {
        let origin = self.root.join(format!("origin-{project_id}.git"));
        fs::create_dir_all(&origin).expect("origin dir");
        self.fixture_git_ok(&origin, &["init", "--bare", "--initial-branch=dev"]);
        let base = self.repo_root.join(project_id);
        fs::create_dir_all(&base).expect("base dir");
        self.fixture_git_ok(&base, &["init", "--initial-branch=dev"]);
        let initial = self.commit_file(&base, "README.md", "initial\n", "initial commit");
        let origin_url = cli_path(&origin);
        self.fixture_git_ok(&base, &["remote", "add", "origin", &origin_url]);
        self.fixture_git_ok(&base, &["push", "origin", "dev:refs/heads/dev"]);
        (origin, base, initial)
    }

    pub fn remote_head(&self, origin: &Path, branch: &str) -> Option<String> {
        let (success, stdout, _) = self.fixture_git(
            origin,
            &["rev-parse", "--verify", &format!("refs/heads/{branch}")],
        );
        if !success {
            return None;
        }
        Some(stdout.trim().to_owned())
    }

    pub fn fixture_git_full_refs(&self, git_dir: &Path) -> String {
        let (success, stdout, _) = self.fixture_git(git_dir, &["show-ref"]);
        if success { stdout } else { String::new() }
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

pub fn sha256_prefixed(bytes: &[u8]) -> Sha256Hash {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(7 + 64);
    output.push_str("sha256:");
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(output, "{byte:02x}");
    }
    Sha256Hash::parse(&output).expect("sha256")
}

pub fn wire_ts(unix_seconds: i64) -> Timestamp {
    Timestamp::from_unix_millis(unix_seconds * 1000).expect("timestamp")
}

pub fn now_ts() -> Timestamp {
    Timestamp::now().expect("now")
}

pub fn fixture_key() -> TrustedUpdateKey {
    TrustedUpdateKey {
        key_id: FIXTURE_KEY_ID.to_owned(),
        public_key: FIXTURE_PUBLIC_KEY.to_owned(),
    }
}

pub fn fixture_trusted_keys() -> TrustedUpdateKeys {
    TrustedUpdateKeys::new(vec![fixture_key()])
}

pub struct FixtureBundle {
    pub manifest: UpdateManifest,
    pub signed: SignedUpdateManifest,
    pub dispatch: WorkerUpdateJobDispatch,
    pub artifacts: BTreeMap<String, Vec<u8>>,
}

/// Builds a complete fixture update bundle with hashes computed from real bytes.
#[allow(clippy::needless_pass_by_value)]
pub fn fixture_bundle(
    target_version: &str,
    commit: &str,
    issued_at: Timestamp,
    expires_at: Timestamp,
    overrides: BTreeMap<String, Vec<u8>>,
) -> FixtureBundle {
    let worker_bytes = overrides
        .get("worker")
        .cloned()
        .unwrap_or_else(|| b"fixture-worker-binary".to_vec());
    let static_bytes = overrides
        .get("static-html")
        .cloned()
        .unwrap_or_else(|| b"fixture-static-html-adapter".to_vec());
    let playwright_bytes = overrides
        .get("playwright-web")
        .cloned()
        .unwrap_or_else(|| b"fixture-playwright-web-adapter".to_vec());
    let blazor_bytes = overrides
        .get("blazor-static")
        .cloned()
        .unwrap_or_else(|| b"fixture-blazor-static-adapter".to_vec());
    let deps_bytes = overrides
        .get("runtime-deps")
        .cloned()
        .unwrap_or_else(|| b"fixture-runtime-deps".to_vec());
    let mut artifacts = BTreeMap::new();
    artifacts.insert("worker".to_owned(), worker_bytes.clone());
    artifacts.insert("static-html".to_owned(), static_bytes.clone());
    artifacts.insert("playwright-web".to_owned(), playwright_bytes.clone());
    artifacts.insert("blazor-static".to_owned(), blazor_bytes.clone());
    artifacts.insert("runtime-deps".to_owned(), deps_bytes.clone());
    let manifest = UpdateManifest {
        manifest_version: 1,
        update_id: format!("upd-{target_version}-{}", &commit[..8]),
        target_version: target_version.to_owned(),
        expected_commit: commit.to_owned(),
        issued_at,
        expires_at,
        worker: UpdateWorkerArtifact {
            version: target_version.to_owned(),
            commit: commit.to_owned(),
            artifact_url: "https://updates.atrium.invalid/worker.bin".to_owned(),
            sha256: sha256_prefixed(&worker_bytes),
            size_bytes: u64::try_from(worker_bytes.len()).expect("len"),
        },
        renderers: vec![
            UpdateRendererArtifact {
                name: RendererAdapter::StaticHtml,
                adapter_version: target_version.to_owned(),
                protocol_versions: vec![1],
                artifact_url: "https://updates.atrium.invalid/static-html.bin".to_owned(),
                sha256: sha256_prefixed(&static_bytes),
                size_bytes: u64::try_from(static_bytes.len()).expect("len"),
            },
            UpdateRendererArtifact {
                name: RendererAdapter::PlaywrightWeb,
                adapter_version: target_version.to_owned(),
                protocol_versions: vec![1],
                artifact_url: "https://updates.atrium.invalid/playwright-web.bin".to_owned(),
                sha256: sha256_prefixed(&playwright_bytes),
                size_bytes: u64::try_from(playwright_bytes.len()).expect("len"),
            },
            UpdateRendererArtifact {
                name: RendererAdapter::BlazorStatic,
                adapter_version: target_version.to_owned(),
                protocol_versions: vec![1],
                artifact_url: "https://updates.atrium.invalid/blazor-static.bin".to_owned(),
                sha256: sha256_prefixed(&blazor_bytes),
                size_bytes: u64::try_from(blazor_bytes.len()).expect("len"),
            },
        ],
        dependencies: vec![UpdateDependencyArtifact {
            name: "runtime-deps".to_owned(),
            version: "2026.12".to_owned(),
            artifact_url: "https://updates.atrium.invalid/runtime-deps.bin".to_owned(),
            sha256: sha256_prefixed(&deps_bytes),
            size_bytes: u64::try_from(deps_bytes.len()).expect("len"),
        }],
        restart_policy: WorkerRestartPolicy::DrainThenRestart,
        drain_timeout_ms: 60_000,
    };
    let signature = fixture_sign_manifest(&fixture_key(), &manifest).expect("fixture sign");
    let signed = SignedUpdateManifest {
        signing_key_id: FIXTURE_KEY_ID.to_owned(),
        signature,
        manifest,
    };
    let payload = signed
        .manifest
        .to_update_command_payload(&signed.signature)
        .expect("payload");
    let dispatch = WorkerUpdateJobDispatch {
        job_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99".to_owned(),
        status: atrium_contracts::updates::UpdateJobStatus::Requested,
        attempt: 1,
        payload,
        signed_manifest: signed.clone(),
    };
    FixtureBundle {
        manifest: signed.manifest.clone(),
        signed,
        dispatch,
        artifacts,
    }
}

pub fn fixture_renderers(version: &str) -> Vec<RendererRegistration> {
    atrium_contracts::updates::FIRST_PARTY_RENDERERS
        .iter()
        .map(|name| RendererRegistration {
            name: *name,
            adapter_version: version.to_owned(),
            protocol_versions: vec![1],
        })
        .collect()
}

#[derive(Default)]
pub struct FixtureFetcher {
    pub artifacts: Mutex<BTreeMap<String, Vec<u8>>>,
    pub calls: Mutex<Vec<String>>,
}

impl FixtureFetcher {
    pub fn new(artifacts: &BTreeMap<String, Vec<u8>>) -> Self {
        let urls = url_map(artifacts);
        Self {
            artifacts: Mutex::new(urls),
            calls: Mutex::new(Vec::new()),
        }
    }

    pub fn with_url(self, url: &str, bytes: Vec<u8>) -> Self {
        self.artifacts
            .lock()
            .expect("lock")
            .insert(url.to_owned(), bytes);
        self
    }

    pub fn calls(&self) -> usize {
        self.calls.lock().expect("lock").len()
    }
}

impl UpdateArtifactFetcher for FixtureFetcher {
    fn fetch(&self, artifact_url: &str, max_bytes: u64) -> Result<Vec<u8>, UpdateFailure> {
        self.calls
            .lock()
            .expect("lock")
            .push(artifact_url.to_owned());
        let guard = self.artifacts.lock().expect("lock");
        let Some(bytes) = guard.get(artifact_url) else {
            return Err(UpdateFailure::new(
                "verified",
                "artifact_fetch_failed",
                "Fixture artifact URL is missing.",
                false,
            ));
        };
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > max_bytes {
            return Err(UpdateFailure::new(
                "verified",
                "artifact_too_large",
                "Fixture artifact exceeds size cap.",
                false,
            ));
        }
        Ok(bytes.clone())
    }
}

pub fn url_map(artifacts: &BTreeMap<String, Vec<u8>>) -> BTreeMap<String, Vec<u8>> {
    let mut map = BTreeMap::new();
    for (name, bytes) in artifacts {
        let url = match name.as_str() {
            "worker" => "https://updates.atrium.invalid/worker.bin".to_owned(),
            "static-html" => "https://updates.atrium.invalid/static-html.bin".to_owned(),
            "playwright-web" => "https://updates.atrium.invalid/playwright-web.bin".to_owned(),
            "blazor-static" => "https://updates.atrium.invalid/blazor-static.bin".to_owned(),
            "runtime-deps" => "https://updates.atrium.invalid/runtime-deps.bin".to_owned(),
            other => format!("https://updates.atrium.invalid/{other}.bin"),
        };
        map.insert(url, bytes.clone());
    }
    map
}

pub struct RecordingDrainGate {
    pub report: Mutex<Result<DrainReport, DrainGateError>>,
    pub calls: Mutex<u32>,
}

impl RecordingDrainGate {
    pub fn drained(active_at_start: u32) -> Self {
        Self {
            report: Mutex::new(Ok(DrainReport {
                drained: true,
                active_at_start,
                active_at_end: 0,
                waited_ms: 10,
                timed_out: false,
                cancelled: false,
            })),
            calls: Mutex::new(0),
        }
    }

    pub fn timed_out(active: u32) -> Self {
        Self {
            report: Mutex::new(Ok(DrainReport {
                drained: false,
                active_at_start: active,
                active_at_end: active,
                waited_ms: 500,
                timed_out: true,
                cancelled: false,
            })),
            calls: Mutex::new(0),
        }
    }

    pub fn failing(error: DrainGateError) -> Self {
        Self {
            report: Mutex::new(Err(error)),
            calls: Mutex::new(0),
        }
    }

    pub fn calls(&self) -> u32 {
        *self.calls.lock().expect("lock")
    }
}

impl DrainGate for RecordingDrainGate {
    fn drain(&self, _timeout_ms: u64) -> Result<DrainReport, DrainGateError> {
        *self.calls.lock().expect("lock") += 1;
        *self.report.lock().expect("lock")
    }
}

pub struct RecordingRestartRequester {
    pub plans: Mutex<Vec<RestartPlan>>,
    pub outcome: RestartOutcome,
}

impl RecordingRestartRequester {
    pub fn handed_off() -> Self {
        Self {
            plans: Mutex::new(Vec::new()),
            outcome: RestartOutcome::HandedOff,
        }
    }

    pub fn exit_for_restart() -> Self {
        Self {
            plans: Mutex::new(Vec::new()),
            outcome: RestartOutcome::ExitForRestart { exit_code: 75 },
        }
    }
}

impl RestartRequester for RecordingRestartRequester {
    fn request_restart(&self, plan: &RestartPlan) -> Result<RestartOutcome, UpdateFailure> {
        self.plans.lock().expect("lock").push(plan.clone());
        Ok(self.outcome.clone())
    }
}

/// Seeds an old release + current pointer under `update_root` to verify failed updates leave it
/// intact.
pub fn seed_old_release(update_root: &Path) -> (String, String) {
    let old_release = "0.1.0-old".to_owned();
    let release_dir = update_root.join("releases").join(&old_release);
    fs::create_dir_all(&release_dir).expect("old release dir");
    fs::write(release_dir.join("old-binary"), b"old-worker-binary").expect("old binary");
    let pointer = serde_json::json!({
        "release_id": old_release,
        "version": "0.1.0",
        "commit": "1".repeat(40),
        "manifest_hash": format!("sha256:{}", "f".repeat(64)),
    });
    fs::create_dir_all(update_root).expect("update root");
    fs::write(
        update_root.join("current"),
        serde_json::to_vec(&pointer).expect("pointer"),
    )
    .expect("current");
    (
        old_release,
        release_dir
            .join("old-binary")
            .to_string_lossy()
            .into_owned(),
    )
}

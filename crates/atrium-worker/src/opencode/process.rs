//! Worker-managed `OpenCode` process launch through the P2-04 bounded command runner.
//!
//! The process receives:
//! - a direct executable + argument vector (no shell),
//! - the prepared worktree as working directory,
//! - the P2-04 allowlisted environment plus isolated `OpenCode` config/data/cache directories under
//!   the run root,
//! - provider credentials only through [`crate::exec::CommandSpec::secret_env`] (registered with
//!   the runner's output redactor and never printed),
//! - process-group termination on cancellation/stop/timeout via the runner's `CancelToken`.

use std::fs;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::sync::{Mutex, watch};
use tokio::task::JoinHandle;

use crate::exec::{CancelToken, CommandRunner, CommandSpec, RunOptions};

use super::config::{OpenCodeConfig, OpenCodeProcessConfig};
use super::error::{OpenCodeError, OpenCodeResult};
use super::runtime::RuntimeScope;

const STOP_GRACE: Duration = Duration::from_secs(3);
const MAX_OWNER_FILES: usize = 2000;
const MAX_OWNER_FILE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_OWNER_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
const MAX_OWNER_DEPTH: usize = 8;

/// Running managed `OpenCode` process tracked by a client.
pub(crate) struct ManagedProcess {
    pub(crate) access_updates: Option<JoinHandle<()>>,
    cancel: CancelToken,
    task: JoinHandle<bool>,
    reaped: Option<bool>,
    exit: watch::Receiver<Option<String>>,
    pub(crate) modulator_location: Option<String>,
}

/// Bound to a single launch. A dropped startup future must cancel its own process even
/// when another caller already replaced the process in the shared slot.
pub(crate) struct PendingStartup {
    cancel: Option<CancelToken>,
    exit: watch::Receiver<Option<String>>,
}

impl Drop for PendingStartup {
    fn drop(&mut self) {
        if let Some(cancel) = &self.cancel {
            cancel.cancel();
        }
    }
}

impl PendingStartup {
    pub(crate) async fn exited(&mut self) -> String {
        let _ = self.exit.changed().await;
        self.exit
            .borrow()
            .clone()
            .unwrap_or_else(|| "OpenCode process task failed".to_owned())
    }

    pub(crate) fn ready(&mut self) {
        self.cancel = None;
    }
}

impl ManagedProcess {
    pub(crate) fn starting(&self) -> PendingStartup {
        PendingStartup {
            cancel: Some(self.cancel.clone()),
            exit: self.exit.clone(),
        }
    }

    pub(crate) fn owns(&self, startup: &PendingStartup) -> bool {
        self.exit.same_channel(&startup.exit)
    }

    /// Cancels the process group and waits briefly for the runner task to reap it.
    pub(crate) async fn stop(&mut self) -> bool {
        if let Some(task) = self.access_updates.take() {
            task.abort();
            let _ = task.await;
        }
        if let Some(reaped) = self.reaped {
            return reaped;
        }
        self.cancel.cancel();
        // A failed startup may have already joined this exact launch. Keep
        // confirmation with its handle until the executor consumes the slot.
        // A timeout leaves the handle pending, never proof of termination.
        let Ok(result) = tokio::time::timeout(STOP_GRACE, &mut self.task).await else {
            return false;
        };
        let reaped = result.unwrap_or(false);
        self.reaped = Some(reaped);
        reaped
    }
}

impl Drop for ManagedProcess {
    fn drop(&mut self) {
        if let Some(task) = self.access_updates.take() {
            task.abort();
        }
        self.cancel.cancel();
    }
}

/// Shared handle used by [`super::OpenCodeClient`] for process start/stop.
#[derive(Default)]
pub(crate) struct ProcessSlot {
    inner: Mutex<Option<ManagedProcess>>,
}

impl ProcessSlot {
    /// Returns a reference to the inner mutex for locking in the client.
    pub(crate) fn mutex(&self) -> &Mutex<Option<ManagedProcess>> {
        &self.inner
    }
}

/// Launches `opencode serve` with isolated run-scoped directories and secret env.
pub(crate) fn spawn_managed_process(
    runner: &CommandRunner,
    config: &OpenCodeConfig,
    process: &OpenCodeProcessConfig,
    scope: &RuntimeScope,
    plugin_config: Option<String>,
) -> OpenCodeResult<ManagedProcess> {
    let working_directory = scope.working_directory.as_ref().ok_or_else(|| {
        OpenCodeError::config("process launch requires a prepared working directory")
    })?;
    if !working_directory.is_dir() {
        return Err(OpenCodeError::config(
            "process working directory does not exist or is not a directory",
        ));
    }
    let run_root = scope.run_root.as_ref().ok_or_else(|| {
        OpenCodeError::config("process launch requires a run-scoped root directory")
    })?;
    let directories = prepare_isolated_directories(
        run_root,
        config.owner_config_dir.as_deref(),
        config.openai_login.is_some(),
    )?;

    let args: Vec<String> = process
        .args
        .iter()
        .map(|argument| {
            argument
                .replace("{hostname}", &process.hostname)
                .replace("{port}", &process.port.to_string())
        })
        .collect();
    let config_dir = path_to_utf8(&directories.config)?;
    let data_dir = path_to_utf8(&directories.data)?;
    let cache_dir = path_to_utf8(&directories.cache)?;
    let database_path = path_to_utf8(&directories.data.join("opencode.db"))?;
    let mut spec = CommandSpec::direct(process.program.clone(), args)
        .build_environment()
        .cwd(working_directory)
        .env("OPENCODE_CONFIG_DIR", config_dir)
        .env("OPENCODE_DATA_DIR", data_dir)
        .env("OPENCODE_CACHE_DIR", cache_dir)
        .env("OPENCODE_DB", database_path)
        .env("OPENCODE_DISABLE_AUTOUPDATE", "1")
        .env(
            "XDG_CONFIG_HOME",
            path_to_utf8(&directories.xdg_config_home)?,
        )
        .env("XDG_DATA_HOME", path_to_utf8(&directories.xdg_data_home)?)
        .env("XDG_CACHE_HOME", path_to_utf8(&directories.xdg_cache_home)?)
        .env("XDG_STATE_HOME", path_to_utf8(&directories.xdg_state_home)?)
        .timeout(process.process_timeout);
    // The runner clears the environment. Winsock needs the system directory even for
    // a loopback-only child. Never pass through provider or user environment variables.
    #[cfg(windows)]
    if let Ok(root) = std::env::var("SystemRoot")
        && Path::new(&root).is_absolute()
        && Path::new(&root).join("System32").is_dir()
    {
        spec = spec.env("SYSTEMROOT", root);
    }
    // Recheck after preflight/staging, immediately before spawn. Never disable
    // project configuration: permissions must apply even if a file just appeared.
    let plugin_config = plugin_config
        .filter(|_| !super::modulator::configuration_conflict(config, working_directory));
    let modulator_location = plugin_config
        .as_ref()
        .and_then(|_| working_directory.to_str().map(str::to_owned));
    if let Some(content) = plugin_config {
        spec = spec.env("OPENCODE_CONFIG_CONTENT", content);
    }
    for (key, secret) in &config.process_secret_env {
        spec = spec.secret_env(key.clone(), secret.expose_secret());
    }

    let cancel = CancelToken::new();
    let run_cancel = cancel.clone();
    let runner = runner.clone();
    let (notify, exit) = watch::channel(None);
    let task = tokio::spawn(async move {
        let options = RunOptions::new().with_cancel(run_cancel);
        let result = runner.run(&spec, options).await;
        let reaped = result.is_ok();
        let diagnostic = match result {
            Ok(result) => {
                let code = result
                    .exit
                    .code
                    .map_or_else(|| "signal".to_owned(), |code| code.to_string());
                // A managed server can print newly generated credentials at startup. They
                // are unknown to the redactor, so never forward child stdout or stderr.
                format!("OpenCode process exited before becoming healthy (exit {code})")
            }
            Err(error) => format!("OpenCode process could not run: {}", error.failure_reason()),
        };
        let _ = notify.send(Some(diagnostic));
        reaped
    });
    Ok(ManagedProcess {
        access_updates: None,
        cancel,
        task,
        reaped: None,
        exit,
        modulator_location,
    })
}

#[derive(Debug)]
struct IsolatedDirectories {
    xdg_config_home: PathBuf,
    xdg_data_home: PathBuf,
    xdg_cache_home: PathBuf,
    xdg_state_home: PathBuf,
    config: PathBuf,
    data: PathBuf,
    cache: PathBuf,
}

fn prepare_isolated_directories(
    run_root: &Path,
    owner_config_dir: Option<&Path>,
    managed_login: bool,
) -> OpenCodeResult<IsolatedDirectories> {
    if !run_root.is_absolute() || !run_root.is_dir() {
        return Err(OpenCodeError::config(
            "run root must be an existing absolute directory",
        ));
    }
    let root = fs::canonicalize(run_root)
        .map_err(|_| OpenCodeError::config("run root could not be canonicalized"))?;
    // A prior crash (or a new launch after a failed preflight) may have left an old
    // store in this run directory. Managed jobs always start with an empty store.
    let base = if managed_login {
        let mut nonce = [0; 16];
        getrandom::fill(&mut nonce)
            .map_err(|_| OpenCodeError::config("Cannot allocate job profile"))?;
        let path = root.join(format!("opencode-{:032x}", u128::from_le_bytes(nonce)));
        fs::create_dir(&path).map_err(|_| OpenCodeError::config("Cannot create job profile"))?;
        path
    } else {
        root.join("opencode")
    };
    let xdg_config_home = ensure_contained_dir(&root, &base.join("config"))?;
    let xdg_data_home = ensure_contained_dir(&root, &base.join("data"))?;
    let xdg_cache_home = ensure_contained_dir(&root, &base.join("cache"))?;
    let xdg_state_home = ensure_contained_dir(&root, &base.join("state"))?;
    let config = ensure_contained_dir(&root, &xdg_config_home.join("opencode"))?;
    let data = ensure_contained_dir(&root, &xdg_data_home.join("opencode"))?;
    let cache = ensure_contained_dir(&root, &xdg_cache_home.join("opencode"))?;
    let _state = ensure_contained_dir(&root, &xdg_state_home.join("opencode"))?;
    let directories = IsolatedDirectories {
        xdg_config_home,
        xdg_data_home,
        xdg_cache_home,
        xdg_state_home,
        config,
        data,
        cache,
    };
    if let Some(owner) = owner_config_dir {
        copy_owner_config(owner, &directories, managed_login)?;
    }
    Ok(directories)
}

fn ensure_contained_dir(root: &Path, candidate: &Path) -> OpenCodeResult<PathBuf> {
    fs::create_dir_all(candidate).map_err(|error| {
        OpenCodeError::config(format!("failed to create isolated directory: {error}"))
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = fs::set_permissions(candidate, fs::Permissions::from_mode(0o700));
    }
    let canonical = fs::canonicalize(candidate).map_err(|error| {
        OpenCodeError::config(format!(
            "failed to canonicalize isolated directory: {error}"
        ))
    })?;
    if !canonical.starts_with(root) || !canonical.is_dir() {
        return Err(OpenCodeError::config(
            "isolated OpenCode directory escaped the run root",
        ));
    }
    Ok(canonical)
}

struct CopyBudget {
    files: usize,
    total_bytes: u64,
}

fn copy_owner_config(
    owner: &Path,
    directories: &IsolatedDirectories,
    managed_login: bool,
) -> OpenCodeResult<()> {
    let metadata = fs::symlink_metadata(owner)
        .map_err(|_| OpenCodeError::config("OpenCode owner config directory is unavailable"))?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(OpenCodeError::config(
            "OpenCode owner config directory must be a regular directory",
        ));
    }
    let mut budget = CopyBudget {
        files: 0,
        total_bytes: 0,
    };
    let xdg_layout_config = owner.join("config").join("opencode");
    let xdg_layout_data = owner.join("data").join("opencode");
    if managed_login {
        let root = owner
            .canonicalize()
            .map_err(|_| OpenCodeError::config("Invalid owner configuration path"))?;
        let source = if xdg_layout_config.is_dir() {
            root.join("config/opencode")
        } else {
            root
        };
        if !source.canonicalize().is_ok_and(|path| path == source) {
            return Err(OpenCodeError::config("Invalid owner configuration path"));
        }
        return copy_tree(
            &source,
            &directories.config,
            OwnerTreeKind::Settings,
            0,
            &mut budget,
        );
    }
    if xdg_layout_config.is_dir() {
        copy_tree(
            &xdg_layout_config,
            &directories.config,
            OwnerTreeKind::Config,
            0,
            &mut budget,
        )?;
        if xdg_layout_data.is_dir() {
            copy_tree(
                &xdg_layout_data,
                &directories.data,
                OwnerTreeKind::Data,
                0,
                &mut budget,
            )?;
        }
        return Ok(());
    }
    // Flat owner config directory: config files are copied into the isolated config dir; known
    // data/auth files (v1 auth.json and v2 opencode.db*) are copied into the isolated data dir.
    copy_tree(
        owner,
        &directories.config,
        OwnerTreeKind::Config,
        0,
        &mut budget,
    )?;
    let auth = owner.join("auth.json");
    if is_regular_file(&auth) {
        copy_file_secure(&auth, &directories.data.join("auth.json"), &mut budget)?;
    }
    for name in [
        "auth.json",
        "credentials.json",
        "opencode.db",
        "opencode.db-wal",
        "opencode.db-shm",
    ] {
        let source = owner.join(name);
        if is_regular_file(&source) && name != "auth.json" {
            copy_file_secure(&source, &directories.data.join(name), &mut budget)?;
        }
    }
    Ok(())
}

fn is_regular_file(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .is_ok_and(|metadata| !metadata.file_type().is_symlink() && metadata.is_file())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OwnerTreeKind {
    Settings,
    Config,
    Data,
}

fn should_skip_owner_entry(name: &str, kind: OwnerTreeKind) -> bool {
    if name == "service.json" {
        return true;
    }
    if kind == OwnerTreeKind::Settings
        && (name.eq_ignore_ascii_case("auth.json")
            || name.eq_ignore_ascii_case("credentials.json")
            || name.to_ascii_lowercase().starts_with("opencode.db"))
    {
        return true;
    }
    if kind == OwnerTreeKind::Config && name.starts_with("opencode.db") {
        return true;
    }
    matches!(
        name,
        "log" | "repos" | "bin" | "tmp" | "config" | "data" | "cache" | "state"
    )
}

fn copy_tree(
    source: &Path,
    destination: &Path,
    kind: OwnerTreeKind,
    depth: usize,
    budget: &mut CopyBudget,
) -> OpenCodeResult<()> {
    if depth > MAX_OWNER_DEPTH {
        return Err(OpenCodeError::config(
            "OpenCode owner config directory exceeds the depth limit",
        ));
    }
    let entries = fs::read_dir(source)
        .map_err(|_| OpenCodeError::config("OpenCode owner config directory could not be read"))?;
    for entry in entries {
        let entry = entry.map_err(|_| {
            OpenCodeError::config("OpenCode owner config directory could not be read")
        })?;
        let name = entry.file_name();
        let Some(name_text) = name.to_str() else {
            continue;
        };
        if should_skip_owner_entry(name_text, kind) {
            continue;
        }
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path).map_err(|_| {
            OpenCodeError::config("OpenCode owner config entry could not be inspected")
        })?;
        if metadata.file_type().is_symlink() {
            continue;
        }
        if metadata.is_dir() {
            let target = destination.join(&name);
            if !target.starts_with(destination) {
                return Err(OpenCodeError::config(
                    "OpenCode owner config copy escaped the isolated directory",
                ));
            }
            fs::create_dir_all(&target).map_err(|_| {
                OpenCodeError::config("failed to create isolated OpenCode config directory")
            })?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                let _ = fs::set_permissions(&target, fs::Permissions::from_mode(0o700));
            }
            copy_tree(&path, &target, kind, depth + 1, budget)?;
        } else if metadata.is_file() {
            copy_file_secure(&path, &destination.join(&name), budget)?;
        }
    }
    Ok(())
}

fn copy_file_secure(
    source: &Path,
    destination: &Path,
    budget: &mut CopyBudget,
) -> OpenCodeResult<()> {
    budget.files = budget.files.saturating_add(1);
    if budget.files > MAX_OWNER_FILES {
        return Err(OpenCodeError::config(
            "OpenCode owner config directory contains too many files",
        ));
    }
    let metadata = fs::symlink_metadata(source)
        .map_err(|_| OpenCodeError::config("OpenCode owner config file is unavailable"))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(OpenCodeError::config(
            "OpenCode owner config file must be a regular file",
        ));
    }
    let size = metadata.len();
    if size > MAX_OWNER_FILE_BYTES
        || budget.total_bytes.saturating_add(size) > MAX_OWNER_TOTAL_BYTES
    {
        return Err(OpenCodeError::config(
            "OpenCode owner config files exceed the size limit",
        ));
    }
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)
            .map_err(|_| OpenCodeError::config("failed to create isolated OpenCode directory"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
        }
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut target = options
        .open(destination)
        .map_err(|_| OpenCodeError::config("failed to create isolated OpenCode config file"))?;
    let mut source_file = fs::File::open(source)
        .map_err(|_| OpenCodeError::config("failed to read OpenCode owner config file"))?;
    let mut buffer = vec![0u8; 64 * 1024];
    let mut copied = 0u64;
    loop {
        let read = source_file
            .read(&mut buffer)
            .map_err(|_| OpenCodeError::config("failed to read OpenCode owner config file"))?;
        if read == 0 {
            break;
        }
        copied = copied.saturating_add(u64::try_from(read).unwrap_or(u64::MAX));
        if copied > MAX_OWNER_FILE_BYTES {
            return Err(OpenCodeError::config(
                "OpenCode owner config file changed while copying",
            ));
        }
        target
            .write_all(&buffer[..read])
            .map_err(|_| OpenCodeError::config("failed to write isolated OpenCode config file"))?;
    }
    target
        .sync_all()
        .map_err(|_| OpenCodeError::config("failed to persist isolated OpenCode config file"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = fs::set_permissions(destination, fs::Permissions::from_mode(0o600));
    }
    budget.total_bytes = budget.total_bytes.saturating_add(copied);
    Ok(())
}

fn path_to_utf8(path: &Path) -> OpenCodeResult<String> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| OpenCodeError::config("isolated OpenCode directory path is not valid UTF-8"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);

    fn temp_root(label: &str) -> PathBuf {
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!(
            "atrium-opencode-process-{label}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("temp root");
        fs::canonicalize(&root).expect("canonical temp root")
    }

    #[test]
    fn managed_login_does_not_copy_the_mixed_owner_store_to_jobs() {
        let root = temp_root("login-legacy");
        for layout in ["flat", "xdg"] {
            let owner = root.join(layout);
            let run = root.join(format!("run-{layout}"));
            let (cfg, data) = if layout == "flat" {
                (owner.clone(), owner.clone())
            } else {
                (owner.join("config/opencode"), owner.join("data/opencode"))
            };
            fs::create_dir_all(&run).unwrap();
            fs::create_dir_all(&cfg).unwrap();
            fs::create_dir_all(&data).unwrap();
            fs::write(cfg.join("opencode.json"), b"{}").unwrap();
            fs::write(cfg.join("auth.json"), b"fixture").unwrap();
            for name in [
                "opencode.db",
                "opencode.db-wal",
                "opencode.db-shm",
                "auth.json",
                "credentials.json",
            ] {
                fs::write(data.join(name), b"fixture").unwrap();
            }
            let dirs = prepare_isolated_directories(&run, Some(&owner), true).unwrap();
            assert!(dirs.config.join("opencode.json").is_file());
            assert_eq!(fs::read_dir(dirs.config).unwrap().count(), 1);
            assert_eq!(fs::read_dir(&dirs.data).unwrap().count(), 0);
            fs::write(dirs.data.join("opencode.db"), b"stale").unwrap();
            let again = prepare_isolated_directories(&run, Some(&owner), true).unwrap();
            assert_ne!(again.data, dirs.data);
            assert_eq!(fs::read_dir(again.data).unwrap().count(), 0);
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn owner_config_auth_and_database_are_copied_privately_into_isolated_layout() {
        let root = temp_root("owner-flat");
        let run_root = root.join("run");
        fs::create_dir_all(&run_root).expect("run root");
        let owner = root.join("owner");
        fs::create_dir_all(owner.join("agents")).expect("owner dirs");
        fs::write(owner.join("opencode.json"), b"{\"model\":\"test\"}").expect("config");
        fs::write(owner.join("agents").join("build.md"), b"agent config").expect("agent");
        fs::write(owner.join("auth.json"), b"TEST_AUTH_JSON_VALUE").expect("auth");
        fs::write(owner.join("opencode.db"), b"db-bytes").expect("db");
        fs::write(owner.join("opencode.db-wal"), b"wal-bytes").expect("wal");
        fs::write(owner.join("service.json"), b"live-service-secret").expect("service");
        fs::write(owner.join("log"), b"log file").expect("log");
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let _ = symlink(owner.join("auth.json"), owner.join("linked-auth.json"));
        }
        let directories = prepare_isolated_directories(&run_root, Some(&owner), false)
            .expect("isolated directories");
        assert!(directories.xdg_config_home.join("opencode").is_dir());
        assert!(directories.config.join("opencode.json").is_file());
        assert!(directories.config.join("agents").join("build.md").is_file());
        assert_eq!(
            fs::read(directories.config.join("auth.json")).expect("config auth"),
            b"TEST_AUTH_JSON_VALUE"
        );
        assert_eq!(
            fs::read(directories.data.join("auth.json")).expect("data auth"),
            b"TEST_AUTH_JSON_VALUE"
        );
        assert_eq!(
            fs::read(directories.data.join("opencode.db")).expect("db"),
            b"db-bytes"
        );
        assert_eq!(
            fs::read(directories.data.join("opencode.db-wal")).expect("wal"),
            b"wal-bytes"
        );
        assert!(!directories.config.join("service.json").exists());
        assert!(!directories.config.join("opencode.db").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            for path in [
                directories.config.join("opencode.json"),
                directories.config.join("auth.json"),
                directories.data.join("auth.json"),
                directories.data.join("opencode.db"),
            ] {
                let mode = fs::metadata(&path).expect("metadata").permissions().mode() & 0o777;
                assert_eq!(mode & 0o077, 0, "mode for {path:?}");
            }
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn owner_xdg_layout_root_is_supported_and_rejects_symlink_owner() {
        let root = temp_root("owner-xdg");
        let run_root = root.join("run");
        fs::create_dir_all(&run_root).expect("run root");
        let owner = root.join("owner");
        fs::create_dir_all(owner.join("config").join("opencode")).expect("xdg config");
        fs::create_dir_all(owner.join("data").join("opencode")).expect("xdg data");
        fs::write(
            owner.join("config").join("opencode").join("opencode.json"),
            b"{}",
        )
        .expect("config");
        fs::write(
            owner.join("data").join("opencode").join("opencode.db"),
            b"db",
        )
        .expect("db");
        let directories = prepare_isolated_directories(&run_root, Some(&owner), false)
            .expect("xdg layout directories");
        assert!(directories.config.join("opencode.json").is_file());
        assert!(directories.data.join("opencode.db").is_file());
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let link_owner = root.join("owner-link");
            symlink(&owner, &link_owner).expect("symlink");
            let error = prepare_isolated_directories(&run_root, Some(&link_owner), false)
                .expect_err("symlink owner rejected");
            assert!(matches!(error, OpenCodeError::Config { .. }));
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_or_non_directory_owner_config_fails_closed() {
        let root = temp_root("owner-missing");
        let run_root = root.join("run");
        fs::create_dir_all(&run_root).expect("run root");
        let missing = root.join("missing");
        let error = prepare_isolated_directories(&run_root, Some(&missing), false)
            .expect_err("missing owner fails");
        assert!(matches!(error, OpenCodeError::Config { .. }));
        let file = root.join("file");
        fs::write(&file, b"x").expect("file");
        let error = prepare_isolated_directories(&run_root, Some(&file), false)
            .expect_err("file owner fails");
        assert!(matches!(error, OpenCodeError::Config { .. }));
        let _ = fs::remove_dir_all(&root);
    }
}

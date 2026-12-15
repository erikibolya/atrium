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
use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::sync::Mutex;
use tokio::task::JoinHandle;

use crate::exec::{CancelToken, CommandResult, CommandRunner, CommandSpec, ExecError, RunOptions};

use super::config::{OpenCodeConfig, OpenCodeProcessConfig};
use super::error::{OpenCodeError, OpenCodeResult};
use super::runtime::RuntimeScope;

const STOP_GRACE: Duration = Duration::from_secs(3);

/// Running managed `OpenCode` process tracked by a client.
pub(crate) struct ManagedProcess {
    cancel: CancelToken,
    task: JoinHandle<Result<CommandResult, ExecError>>,
}

impl ManagedProcess {
    /// Cancels the process group and waits briefly for the runner task to reap it.
    pub(crate) async fn stop(self) {
        self.cancel.cancel();
        // If the grace timeout elapses, the runner's drop guard cancels the blocking process and
        // reaps the process group.
        let _ = tokio::time::timeout(STOP_GRACE, self.task).await;
    }

    /// True when the process task already exited.
    pub(crate) fn has_exited(&self) -> bool {
        self.task.is_finished()
    }

    /// Awaits an early process exit and formats a bounded, secret-free diagnostic.
    pub(crate) async fn early_exit_diagnostic(self) -> String {
        match self.task.await {
            Ok(Ok(result)) => {
                let exit = result
                    .exit
                    .code
                    .map_or_else(|| "signal".to_owned(), |code| code.to_string());
                let stderr = crate::opencode::redact::cap_utf8(result.stderr.text.trim(), 512);
                if stderr.is_empty() {
                    format!("OpenCode process exited before becoming healthy (exit {exit})")
                } else {
                    format!(
                        "OpenCode process exited before becoming healthy (exit {exit}): {stderr}"
                    )
                }
            }
            Ok(Err(error)) => format!("OpenCode process could not run: {}", error.failure_reason()),
            Err(error) => format!("OpenCode process task failed: {error}"),
        }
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
    let directories = prepare_isolated_directories(run_root)?;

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
    let mut spec = CommandSpec::direct(process.program.clone(), args)
        .cwd(working_directory)
        .env("OPENCODE_CONFIG_DIR", config_dir)
        .env("OPENCODE_DATA_DIR", data_dir)
        .env("OPENCODE_CACHE_DIR", cache_dir)
        .timeout(process.process_timeout);
    for (key, secret) in &config.process_secret_env {
        spec = spec.secret_env(key.clone(), secret.expose_secret());
    }

    let cancel = CancelToken::new();
    let run_cancel = cancel.clone();
    let runner = runner.clone();
    let task = tokio::spawn(async move {
        let options = RunOptions::new().with_cancel(run_cancel);
        runner.run(&spec, options).await
    });
    Ok(ManagedProcess { cancel, task })
}

struct IsolatedDirectories {
    config: PathBuf,
    data: PathBuf,
    cache: PathBuf,
}

fn prepare_isolated_directories(run_root: &Path) -> OpenCodeResult<IsolatedDirectories> {
    if !run_root.is_absolute() || !run_root.is_dir() {
        return Err(OpenCodeError::config(
            "run root must be an existing absolute directory",
        ));
    }
    let root = fs::canonicalize(run_root)
        .map_err(|_| OpenCodeError::config("run root could not be canonicalized"))?;
    let base = root.join("opencode");
    let config = ensure_contained_dir(&root, &base.join("config"))?;
    let data = ensure_contained_dir(&root, &base.join("data"))?;
    let cache = ensure_contained_dir(&root, &base.join("cache"))?;
    Ok(IsolatedDirectories {
        config,
        data,
        cache,
    })
}

fn ensure_contained_dir(root: &Path, candidate: &Path) -> OpenCodeResult<PathBuf> {
    fs::create_dir_all(candidate).map_err(|error| {
        OpenCodeError::config(format!("failed to create isolated directory: {error}"))
    })?;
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

fn path_to_utf8(path: &Path) -> OpenCodeResult<String> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| OpenCodeError::config("isolated OpenCode directory path is not valid UTF-8"))
}

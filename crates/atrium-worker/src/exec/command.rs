//! Bounded command runner: direct/shell specs, cancellation, streaming, timeouts and
//! process-group cleanup.

use std::fmt;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::exec::error::ExecError;
use crate::exec::output::{
    BoundedOutput, OutputCaps, OutputRedactor, OutputStream, RedactionPipeline, StreamCallback,
    StreamCapture, StreamShared,
};
use crate::exec::path::{resolve_executable, resolve_working_directory};
use crate::exec::policy::ExecPolicy;
use crate::exec::sandbox::{
    DirectProcessSandbox, LaunchSpec, SandboxCapabilityReport, SandboxLauncher, SandboxPlan,
    SandboxProfile,
};

const POLL_INTERVAL: Duration = Duration::from_millis(5);
const DRAIN_TIMEOUT: Duration = Duration::from_secs(2);
const JOIN_TIMEOUT: Duration = Duration::from_secs(1);
const READER_BUFFER_BYTES: usize = 8192;
const READER_CHANNEL_CAPACITY: usize = 16;

/// Cooperative cancellation token shared with a running command.
#[derive(Debug, Clone, Default)]
pub struct CancelToken {
    inner: Arc<CancelState>,
}

#[derive(Debug, Default)]
struct CancelState {
    cancelled: AtomicBool,
    notify: tokio::sync::Notify,
}

impl CancelToken {
    /// Creates a new, not-yet-cancelled token.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Requests cancellation; idempotent and safe to call from any thread/callback.
    pub fn cancel(&self) {
        if !self.inner.cancelled.swap(true, Ordering::SeqCst) {
            self.inner.notify.notify_waiters();
        }
    }

    /// Returns true once cancellation has been requested.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.inner.cancelled.load(Ordering::SeqCst)
    }

    /// Waits for cancellation, including cancellation from blocking Git code.
    pub(crate) async fn cancelled(&self) {
        // Create the waiter before checking the flag: notify_waiters also
        // wakes Notified futures that have been created but not yet polled.
        let notified = self.inner.notify.notified();
        if !self.is_cancelled() {
            notified.await;
        }
    }
}

/// Program invocation mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandProgram {
    /// Direct executable plus argument vector; arguments are never interpreted by a shell.
    Direct {
        /// Executable name or path.
        program: String,
        /// Explicit argument vector.
        args: Vec<String>,
    },
    /// Explicit shell-script mode (`/bin/sh -c` on Unix, `cmd.exe /C` on Windows fallback).
    Shell {
        /// Script body passed to the shell.
        script: String,
    },
}

#[derive(Clone, PartialEq, Eq)]
struct SecretEnvVar {
    key: String,
    value: String,
}

impl fmt::Debug for SecretEnvVar {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SecretEnvVar")
            .field("key", &self.key)
            .field("value", &"[REDACTED]")
            .finish()
    }
}

/// Command specification bound to a working directory, explicit environment and limits.
#[derive(Clone)]
pub struct CommandSpec {
    program: CommandProgram,
    build_environment: bool,
    cwd: Option<PathBuf>,
    env: Vec<(String, String)>,
    secret_env: Vec<SecretEnvVar>,
    timeout: Option<Duration>,
    output_caps: Option<OutputCaps>,
    sandbox_profile: SandboxProfile,
}

impl CommandSpec {
    /// Creates a direct-executable specification (no implicit shell).
    #[must_use]
    pub fn direct<P, I, A>(program: P, args: I) -> Self
    where
        P: Into<String>,
        I: IntoIterator<Item = A>,
        A: Into<String>,
    {
        Self {
            program: CommandProgram::Direct {
                program: program.into(),
                args: args.into_iter().map(Into::into).collect(),
            },
            build_environment: false,
            cwd: None,
            env: Vec::new(),
            secret_env: Vec::new(),
            timeout: None,
            output_caps: None,
            sandbox_profile: SandboxProfile::Process,
        }
    }

    /// Creates an explicit shell-script specification.
    #[must_use]
    pub fn shell(script: impl Into<String>) -> Self {
        Self {
            program: CommandProgram::Shell {
                script: script.into(),
            },
            build_environment: false,
            cwd: None,
            env: Vec::new(),
            secret_env: Vec::new(),
            timeout: None,
            output_caps: None,
            sandbox_profile: SandboxProfile::Process,
        }
    }

    /// Sets the working directory (canonicalized and checked against allowed roots at run time).
    #[must_use]
    pub fn cwd(mut self, path: impl Into<PathBuf>) -> Self {
        self.cwd = Some(path.into());
        self
    }

    pub(crate) fn build_environment(mut self) -> Self {
        self.build_environment = true;
        self
    }

    /// Adds one explicit secret-free environment variable.
    #[must_use]
    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }

    /// Adds one explicit runtime secret environment variable.
    ///
    /// The value is passed only to the child environment and registered with the output
    /// redactor; it is never printed by `Debug` or error messages. Platform secret names
    /// (`ATRIUM_*`, `DATABASE_*`) and guard variables remain rejected.
    #[must_use]
    pub fn secret_env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.secret_env.push(SecretEnvVar {
            key: key.into(),
            value: value.into(),
        });
        self
    }

    /// Sets the wall-clock timeout for this command.
    #[must_use]
    pub const fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// Sets per-stream/total output caps and streaming chunk size for this command.
    #[must_use]
    pub fn output_caps(mut self, caps: OutputCaps) -> Self {
        self.output_caps = Some(caps);
        self
    }

    /// Requests a sandbox profile (P2 direct launcher supports only [`SandboxProfile::Process`]).
    #[must_use]
    pub const fn sandbox_profile(mut self, profile: SandboxProfile) -> Self {
        self.sandbox_profile = profile;
        self
    }

    /// Returns the command invocation mode.
    #[must_use]
    pub fn program(&self) -> &CommandProgram {
        &self.program
    }
}

impl fmt::Debug for CommandSpec {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CommandSpec")
            .field("build_environment", &self.build_environment)
            .field("program", &self.program)
            .field("cwd", &self.cwd)
            .field(
                "env_keys",
                &self
                    .env
                    .iter()
                    .map(|(key, _)| key.as_str())
                    .collect::<Vec<_>>(),
            )
            .field("secret_env", &self.secret_env)
            .field("timeout", &self.timeout)
            .field("output_caps", &self.output_caps)
            .field("sandbox_profile", &self.sandbox_profile)
            .finish()
    }
}

/// Per-run options: optional cancellation token and bounded streaming callback.
#[derive(Clone, Default)]
pub struct RunOptions {
    cancel: Option<CancelToken>,
    stream: Option<StreamCallback>,
    expected_stdout_line: Option<String>,
}

impl fmt::Debug for RunOptions {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RunOptions")
            .field("cancel", &self.cancel)
            .field("stream", &self.stream.is_some())
            .field("expected_stdout_line", &self.expected_stdout_line.is_some())
            .finish()
    }
}

impl RunOptions {
    /// Creates empty options.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Attaches a cancellation token.
    #[must_use]
    pub fn with_cancel(mut self, token: CancelToken) -> Self {
        self.cancel = Some(token);
        self
    }

    /// Attaches a bounded streaming callback.
    #[must_use]
    pub fn with_stream(mut self, callback: StreamCallback) -> Self {
        self.stream = Some(callback);
        self
    }

    pub(crate) fn expect_stdout_line(mut self, expected: &str) -> Self {
        self.expected_stdout_line = Some(expected.to_owned());
        self
    }
}

/// Exit code/signal information for a completed process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExitStatusInfo {
    /// Normal exit code when the process exited normally.
    pub code: Option<i32>,
    /// Unix terminating signal number when the process was killed by a signal.
    pub signal: Option<i32>,
    /// True only for a normal zero exit code.
    pub success: bool,
}

impl ExitStatusInfo {
    fn from_status(status: ExitStatus) -> Self {
        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt;
            Self {
                code: status.code(),
                signal: status.signal(),
                success: status.success(),
            }
        }
        #[cfg(not(unix))]
        {
            Self {
                code: status.code(),
                signal: None,
                success: status.success(),
            }
        }
    }

    const fn cancelled_before_start() -> Self {
        Self {
            code: None,
            signal: None,
            success: false,
        }
    }
}

/// Result of one bounded command execution.
#[derive(Debug, Clone)]
pub struct CommandResult {
    /// Exit status or Unix signal.
    pub exit: ExitStatusInfo,
    /// True when the wall timeout triggered termination.
    pub timed_out: bool,
    /// True when the cancellation token triggered termination (or was already cancelled).
    pub cancelled: bool,
    /// Wall-clock duration from launch attempt to cleanup completion.
    pub duration: Duration,
    /// Bounded, redacted stdout.
    pub stdout: BoundedOutput,
    /// An exact comparison result only. Never return unredacted stdout.
    pub(crate) stdout_matches: bool,
    /// Bounded, redacted stderr.
    pub stderr: BoundedOutput,
}

impl CommandResult {
    /// True when the command exited normally with code 0 and was neither timed out nor cancelled.
    #[must_use]
    pub const fn success(&self) -> bool {
        self.exit.success && !self.timed_out && !self.cancelled
    }
}

/// Bounded process runner with injected sandbox launcher and redaction hook.
#[derive(Clone)]
pub struct CommandRunner {
    policy: Arc<ExecPolicy>,
    cache: Option<Arc<CompilerCache>>,
    sandbox: Arc<dyn SandboxLauncher>,
    redactor: Option<Arc<dyn OutputRedactor>>,
}

struct CompilerCache {
    wrapper: String,
    directory: PathBuf,
    gib: u64,
    endpoint: (&'static str, String),
}

impl CompilerCache {
    fn detect(config: &crate::config::WorkerConfig, policy: &ExecPolicy) -> Option<Self> {
        let gib = config.disk.cache_gib;
        if gib == 0 {
            return None;
        }
        // Only use a trusted toolchain executable. Do not look in a checkout, the
        // job's PATH additions, or beside an owner-supplied OpenCode binary.
        let dirs: Vec<_> = config
            .toolchain_path()
            .iter()
            .filter_map(|p| p.canonicalize().ok())
            .collect();
        let root = policy.environment.run_root();
        let wrapper = resolve_executable("sccache", root, &dirs, &[]).ok()?;
        if policy
            .allowed_roots
            .iter()
            .any(|dir| std::path::Path::new(&wrapper).starts_with(dir))
        {
            return None;
        }
        let directory = root.join("atrium-sccache");
        let endpoint = if cfg!(unix) {
            let socket = root.join("sccache.sock");
            let socket = socket.to_str()?;
            if socket.len() >= 104 {
                return None;
            }
            ("SCCACHE_SERVER_UDS", socket.to_owned())
        } else {
            // Windows sccache ignores UDS; never reuse the user's default daemon.
            ("SCCACHE_SERVER_PORT", config.disk.cache_port?.to_string())
        };
        if let Err(err) = std::fs::create_dir(&directory)
            && err.kind() != std::io::ErrorKind::AlreadyExists
        {
            return None;
        }
        if !directory.is_dir() || directory.canonicalize().ok()? != directory {
            return None;
        }
        Some(Self {
            wrapper,
            directory,
            gib,
            endpoint,
        })
    }

    fn apply(&self, env: &mut std::collections::BTreeMap<String, String>) {
        if self.directory.canonicalize().as_ref().ok() != Some(&self.directory) {
            return;
        }
        env.insert("RUSTC_WRAPPER".into(), self.wrapper.clone());
        env.insert(
            "SCCACHE_DIR".into(),
            self.directory.to_string_lossy().into_owned(),
        );
        env.insert("SCCACHE_CACHE_SIZE".into(), format!("{}G", self.gib));
        env.insert(self.endpoint.0.into(), self.endpoint.1.clone());
        env.insert("SCCACHE_IGNORE_SERVER_IO_ERROR".into(), "1".into());
    }
}

impl CommandRunner {
    pub(crate) fn with_build_settings(mut self, config: &crate::config::WorkerConfig) -> Self {
        self.cache = CompilerCache::detect(config, &self.policy).map(Arc::new);
        self
    }

    pub(crate) fn cache_gib(&self) -> u64 {
        self.cache.as_ref().map_or(0, |cache| cache.gib)
    }

    /// Creates a runner with an explicit policy and sandbox launcher.
    #[must_use]
    pub fn new(policy: ExecPolicy, sandbox: Arc<dyn SandboxLauncher>) -> Self {
        Self {
            policy: Arc::new(policy),
            cache: None,
            sandbox,
            redactor: None,
        }
    }

    /// Creates a runner with the P2 [`DirectProcessSandbox`] launcher.
    #[must_use]
    pub fn with_direct_sandbox(policy: ExecPolicy) -> Self {
        Self::new(policy, Arc::new(DirectProcessSandbox::new()))
    }

    /// Installs a custom redaction hook applied after built-in pattern/known-secret redaction.
    #[must_use]
    pub fn with_redactor(mut self, redactor: Arc<dyn OutputRedactor>) -> Self {
        self.redactor = Some(redactor);
        self
    }

    /// Returns the runner's validated execution policy.
    #[must_use]
    pub fn policy(&self) -> &ExecPolicy {
        &self.policy
    }

    /// Returns the active sandbox launcher capability report.
    #[must_use]
    pub fn capabilities(&self) -> SandboxCapabilityReport {
        self.sandbox.capabilities()
    }

    /// Runs a command synchronously (blocking the calling thread).
    ///
    /// # Errors
    ///
    /// Returns a typed [`ExecError`] for policy/environment/path/executable/sandbox/spawn/IO
    /// failures. Non-zero exits, timeouts and cancellations return `Ok(CommandResult)` with the
    /// corresponding flags.
    pub fn run_blocking(
        &self,
        spec: &CommandSpec,
        options: &RunOptions,
    ) -> Result<CommandResult, ExecError> {
        self.run_inner(spec, options, None)
    }

    /// Runs a command asynchronously on Tokio's blocking pool.
    ///
    /// Dropping the future cancels the command cooperatively and still kills/reaps the process
    /// group before the blocking worker finishes.
    ///
    /// # Errors
    ///
    /// Returns a typed [`ExecError`] for policy/environment/path/executable/sandbox/spawn/IO
    /// failures or if the blocking runtime is unavailable.
    pub async fn run(
        &self,
        spec: &CommandSpec,
        options: RunOptions,
    ) -> Result<CommandResult, ExecError> {
        let runner = self.clone();
        let owned_spec = spec.clone();
        let drop_guard = CancelOnDrop::new();
        let drop_token = drop_guard.token();
        let join = tokio::task::spawn_blocking(move || {
            runner.run_inner(&owned_spec, &options, Some(&drop_token))
        });
        match join.await {
            Ok(result) => result,
            Err(error) => Err(ExecError::RuntimeUnavailable(error.to_string())),
        }
    }

    fn run_inner(
        &self,
        spec: &CommandSpec,
        options: &RunOptions,
        drop_cancel: Option<&CancelToken>,
    ) -> Result<CommandResult, ExecError> {
        let started = Instant::now();
        let timeout = spec.timeout.unwrap_or(self.policy.default_timeout);
        let caps = spec
            .output_caps
            .clone()
            .unwrap_or_else(|| self.policy.default_output_caps.clone());
        caps.validate()
            .map_err(|reason| ExecError::InvalidPolicy(reason.to_owned()))?;
        let (stdout_budget, stderr_budget) = caps.effective_budgets();
        let cwd_input = spec.cwd.as_deref().ok_or_else(|| {
            ExecError::InvalidWorkingDirectory("working directory is required".to_owned())
        })?;
        let cwd = resolve_working_directory(cwd_input, &self.policy.allowed_roots)?;

        let (program, args) = match &spec.program {
            CommandProgram::Direct { program, args } => {
                validate_args(args)?;
                (program.clone(), args.clone())
            }
            CommandProgram::Shell { script } => {
                if script.contains('\0') {
                    return Err(ExecError::InvalidArgument(
                        "shell script contains NUL".to_owned(),
                    ));
                }
                shell_invocation(script)
            }
        };
        let secret_pairs: Vec<(String, String)> = spec
            .secret_env
            .iter()
            .map(|entry| (entry.key.clone(), entry.value.clone()))
            .collect();
        let mut env = self
            .policy
            .environment
            .build_env(&spec.env, &secret_pairs)?;
        if spec.build_environment {
            env.insert("CARGO_INCREMENTAL".into(), "0".into());
            if let Some(cache) = &self.cache {
                cache.apply(&mut env);
            }
        }
        let resolved_program = resolve_executable(
            &program,
            &cwd,
            &self.policy.path_dirs,
            &self.policy.allowed_roots,
        )?;
        let secret_env_keys: Vec<String> = spec
            .secret_env
            .iter()
            .map(|entry| entry.key.clone())
            .collect();
        let plan = SandboxPlan {
            profile: spec.sandbox_profile,
            program: resolved_program,
            args,
            cwd: cwd.clone(),
            env,
            timeout,
            output_caps: caps.clone(),
            process_group: cfg!(unix),
            secret_env_keys,
        };
        let launch = self.sandbox.prepare(&plan)?;
        validate_launch_spec(&launch)?;

        let mut known_secrets = self.policy.known_secrets.clone();
        known_secrets.extend(spec.secret_env.iter().map(|entry| entry.value.clone()));
        let redaction = RedactionPipeline::new(&known_secrets, self.redactor.clone());

        if is_cancelled(options, drop_cancel) {
            return Ok(CommandResult {
                exit: ExitStatusInfo::cancelled_before_start(),
                timed_out: false,
                cancelled: true,
                duration: started.elapsed(),
                stdout: BoundedOutput::default(),
                stdout_matches: false,
                stderr: BoundedOutput::default(),
            });
        }

        spawn_and_wait(
            &launch,
            options,
            drop_cancel,
            redaction,
            timeout,
            self.policy.termination_grace,
            stdout_budget,
            stderr_budget,
            caps.stream_chunk_bytes,
            started,
        )
    }
}

struct CancelOnDrop {
    token: CancelToken,
}

impl CancelOnDrop {
    fn new() -> Self {
        Self {
            token: CancelToken::new(),
        }
    }

    fn token(&self) -> CancelToken {
        self.token.clone()
    }
}

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.token.cancel();
    }
}

fn validate_args(args: &[String]) -> Result<(), ExecError> {
    for arg in args {
        if arg.contains('\0') {
            return Err(ExecError::InvalidArgument(
                "argument contains NUL".to_owned(),
            ));
        }
    }
    Ok(())
}

fn validate_launch_spec(launch: &LaunchSpec) -> Result<(), ExecError> {
    if launch.program.is_empty() || launch.program.contains('\0') {
        return Err(ExecError::InvalidArgument(
            "launch program is invalid".to_owned(),
        ));
    }
    validate_args(&launch.args)?;
    for (key, value) in &launch.env {
        if key.is_empty() || key.contains('\0') || key.contains('=') || value.contains('\0') {
            return Err(ExecError::InvalidArgument(
                "launch environment is invalid".to_owned(),
            ));
        }
    }
    if launch.cwd.as_os_str().is_empty() {
        return Err(ExecError::InvalidWorkingDirectory(
            "launch working directory is empty".to_owned(),
        ));
    }
    Ok(())
}

fn shell_invocation(script: &str) -> (String, Vec<String>) {
    #[cfg(windows)]
    {
        (
            "cmd.exe".to_owned(),
            vec!["/C".to_owned(), script.to_owned()],
        )
    }
    #[cfg(not(windows))]
    {
        (
            "/bin/sh".to_owned(),
            vec!["-c".to_owned(), script.to_owned()],
        )
    }
}

fn is_cancelled(options: &RunOptions, drop_cancel: Option<&CancelToken>) -> bool {
    options
        .cancel
        .as_ref()
        .is_some_and(CancelToken::is_cancelled)
        || drop_cancel.is_some_and(CancelToken::is_cancelled)
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn spawn_and_wait(
    launch: &LaunchSpec,
    options: &RunOptions,
    drop_cancel: Option<&CancelToken>,
    redaction: RedactionPipeline,
    timeout: Duration,
    termination_grace: Duration,
    stdout_budget: usize,
    stderr_budget: usize,
    chunk_bytes: usize,
    started: Instant,
) -> Result<CommandResult, ExecError> {
    let mut command = Command::new(&launch.program);
    command.args(&launch.args);
    command.current_dir(&launch.cwd);
    command.env_clear();
    for (key, value) in &launch.env {
        command.env(key, value);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        if launch.process_group {
            command.process_group(0);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    let child = command
        .spawn()
        .map_err(|error| map_spawn_error(&launch.program, &error))?;
    let mut guard = ChildGuard::new(child, launch.process_group);
    let stdout_pipe = guard.take_stdout();
    let stderr_pipe = guard.take_stderr();

    let (mut stdout_capture, stdout_shared) = StreamCapture::new(
        OutputStream::Stdout,
        stdout_budget,
        chunk_bytes,
        redaction.clone(),
        options.stream.clone(),
    );
    let (mut stderr_capture, stderr_shared) = StreamCapture::new(
        OutputStream::Stderr,
        stderr_budget,
        chunk_bytes,
        redaction,
        options.stream.clone(),
    );
    let (sender, receiver) = mpsc::sync_channel::<ReaderEvent>(READER_CHANNEL_CAPACITY);
    let mut eof = [false, false];
    let stdout_thread = if let Some(pipe) = stdout_pipe {
        Some(spawn_reader(
            pipe,
            OutputStream::Stdout,
            sender.clone(),
            stdout_shared,
        )?)
    } else {
        eof[0] = true;
        None
    };
    let stderr_thread = if let Some(pipe) = stderr_pipe {
        Some(spawn_reader(
            pipe,
            OutputStream::Stderr,
            sender.clone(),
            stderr_shared,
        )?)
    } else {
        eof[1] = true;
        None
    };
    drop(sender);

    let mut termination: Option<TerminationState> = None;

    let exit_status = loop {
        while let Ok(event) = receiver.try_recv() {
            handle_reader_event(event, &mut stdout_capture, &mut stderr_capture, &mut eof);
        }
        match guard.try_wait() {
            Ok(Some(exit_status)) => break exit_status,
            Ok(None) => {}
            Err(error) => return Err(error),
        }
        let now = Instant::now();
        if termination.is_none() {
            if is_cancelled(options, drop_cancel) {
                let kill_sent = begin_termination(&mut guard);
                termination = Some(TerminationState {
                    reason: TerminationReason::Cancelled,
                    kill_sent,
                    started: now,
                });
            } else if now.duration_since(started) >= timeout {
                let kill_sent = begin_termination(&mut guard);
                termination = Some(TerminationState {
                    reason: TerminationReason::TimedOut,
                    kill_sent,
                    started: now,
                });
            }
        }
        let mut wait = POLL_INTERVAL;
        if let Some(state) = termination.as_mut()
            && !state.kill_sent
        {
            let elapsed = state.started.elapsed();
            if elapsed >= termination_grace {
                kill_tree(&mut guard);
                state.kill_sent = true;
            } else {
                let remaining = termination_grace.saturating_sub(elapsed);
                wait = wait.min(remaining.max(Duration::from_millis(1)));
            }
        }
        if termination.is_none() {
            let elapsed = started.elapsed();
            if elapsed < timeout {
                wait = wait.min(
                    timeout
                        .saturating_sub(elapsed)
                        .max(Duration::from_millis(1)),
                );
            }
        }
        match receiver.recv_timeout(wait) {
            Ok(event) => {
                handle_reader_event(event, &mut stdout_capture, &mut stderr_capture, &mut eof);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                thread::sleep(wait.min(POLL_INTERVAL));
            }
        }
    };

    let timed_out = matches!(
        termination.as_ref().map(|state| state.reason),
        Some(TerminationReason::TimedOut)
    );
    let cancelled = matches!(
        termination.as_ref().map(|state| state.reason),
        Some(TerminationReason::Cancelled)
    );

    // Kill any remaining process-group members (background grandchildren or a group that outlived
    // a graceful leader exit) and disarm the drop guard's duplicate cleanup.
    kill_group(guard.pgid);
    guard.disarm_group();

    let drain_deadline = Instant::now()
        .checked_add(DRAIN_TIMEOUT)
        .unwrap_or_else(Instant::now);
    while !(eof[0] && eof[1]) {
        let now = Instant::now();
        if now >= drain_deadline {
            break;
        }
        let wait = drain_deadline
            .saturating_duration_since(now)
            .min(Duration::from_millis(50));
        match receiver.recv_timeout(wait) {
            Ok(event) => {
                handle_reader_event(event, &mut stdout_capture, &mut stderr_capture, &mut eof);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let join_deadline = Instant::now()
        .checked_add(JOIN_TIMEOUT)
        .unwrap_or_else(Instant::now);
    join_reader(stdout_thread, join_deadline);
    join_reader(stderr_thread, join_deadline);

    let stdout_matches = eof[0]
        && options
            .expected_stdout_line
            .as_deref()
            .is_some_and(|expected| stdout_capture.matches_line(expected));
    let stdout = stdout_capture.finish();
    let stderr = stderr_capture.finish();
    Ok(CommandResult {
        exit: ExitStatusInfo::from_status(exit_status),
        timed_out,
        cancelled,
        duration: started.elapsed(),
        stdout,
        stdout_matches,
        stderr,
    })
}

fn map_spawn_error(program: &str, error: &std::io::Error) -> ExecError {
    if error.kind() == std::io::ErrorKind::NotFound {
        ExecError::ExecutableNotFound(program.to_owned())
    } else {
        ExecError::SpawnFailed {
            program: program.to_owned(),
            message: error.to_string(),
        }
    }
}

fn handle_reader_event(
    event: ReaderEvent,
    stdout: &mut StreamCapture,
    stderr: &mut StreamCapture,
    eof: &mut [bool; 2],
) {
    match event {
        ReaderEvent::Data(OutputStream::Stdout, bytes) => stdout.feed(&bytes),
        ReaderEvent::Data(OutputStream::Stderr, bytes) => stderr.feed(&bytes),
        ReaderEvent::Eof(OutputStream::Stdout) => eof[0] = true,
        ReaderEvent::Eof(OutputStream::Stderr) => eof[1] = true,
    }
}

fn spawn_reader<R: Read + Send + 'static>(
    mut reader: R,
    stream: OutputStream,
    sender: mpsc::SyncSender<ReaderEvent>,
    shared: Arc<StreamShared>,
) -> Result<JoinHandle<()>, ExecError> {
    thread::Builder::new()
        .name(format!("atrium-exec-{stream}"))
        .spawn(move || {
            let mut buffer = [0u8; READER_BUFFER_BYTES];
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(count) => {
                        shared.record_bytes(count);
                        if shared.should_send() {
                            let chunk = buffer[..count].to_vec();
                            if sender.send(ReaderEvent::Data(stream, chunk)).is_err() {
                                break;
                            }
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                    // A read error is not positive evidence of a complete line.
                    Err(_) => return,
                }
            }
            let _ = sender.send(ReaderEvent::Eof(stream));
        })
        .map_err(|error| ExecError::Io(error.to_string()))
}

fn join_reader(handle: Option<JoinHandle<()>>, deadline: Instant) {
    let Some(handle) = handle else {
        return;
    };
    while !handle.is_finished() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(1));
    }
    if handle.is_finished() {
        let _ = handle.join();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TerminationReason {
    TimedOut,
    Cancelled,
}

struct TerminationState {
    reason: TerminationReason,
    kill_sent: bool,
    started: Instant,
}

enum ReaderEvent {
    Data(OutputStream, Vec<u8>),
    Eof(OutputStream),
}

#[cfg(unix)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GroupSignal {
    Term,
    Kill,
}

struct ChildGuard {
    child: Option<Child>,
    pgid: Option<u32>,
}

impl ChildGuard {
    #[cfg(unix)]
    fn new(child: Child, process_group: bool) -> Self {
        let pgid = if process_group {
            Some(child.id())
        } else {
            None
        };
        Self {
            child: Some(child),
            pgid,
        }
    }

    #[cfg(not(unix))]
    fn new(child: Child, process_group: bool) -> Self {
        let _ = process_group;
        Self {
            child: Some(child),
            pgid: None,
        }
    }

    fn take_stdout(&mut self) -> Option<std::process::ChildStdout> {
        self.child.as_mut().and_then(|child| child.stdout.take())
    }

    fn take_stderr(&mut self) -> Option<std::process::ChildStderr> {
        self.child.as_mut().and_then(|child| child.stderr.take())
    }

    fn try_wait(&mut self) -> Result<Option<ExitStatus>, ExecError> {
        let Some(child) = self.child.as_mut() else {
            return Ok(None);
        };
        match child.try_wait() {
            Ok(Some(status)) => {
                self.child = None;
                Ok(Some(status))
            }
            Ok(None) => Ok(None),
            Err(error) => Err(ExecError::WaitFailed(error.to_string())),
        }
    }

    fn start_kill(&mut self) {
        if let Some(child) = self.child.as_mut() {
            let _ = child.kill();
        }
    }

    fn disarm_group(&mut self) {
        self.pgid = None;
    }
}

fn kill_group(pgid: Option<u32>) {
    #[cfg(unix)]
    if let Some(pgid) = pgid {
        let _ = signal_process_group(pgid, GroupSignal::Kill);
    }
    #[cfg(not(unix))]
    let _ = pgid;
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(pgid) = self.pgid.take() {
            #[cfg(unix)]
            let _ = signal_process_group(pgid, GroupSignal::Kill);
            #[cfg(not(unix))]
            let _ = pgid;
        }
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn begin_termination(guard: &mut ChildGuard) -> bool {
    #[cfg(unix)]
    {
        if let Some(pgid) = guard.pgid
            && signal_process_group(pgid, GroupSignal::Term)
        {
            return false;
        }
        guard.start_kill();
        true
    }
    #[cfg(not(unix))]
    {
        guard.start_kill();
        true
    }
}

fn kill_tree(guard: &mut ChildGuard) {
    kill_group(guard.pgid);
    guard.start_kill();
}

#[cfg(unix)]
fn signal_process_group(pgid: u32, signal: GroupSignal) -> bool {
    let signal_name = match signal {
        GroupSignal::Term => "TERM",
        GroupSignal::Kill => "KILL",
    };
    let group = format!("-{pgid}");
    // Use /bin/sh's POSIX kill builtin so no external kill binary or unsafe syscall wrapper is
    // required. The shell receives only numeric/constant arguments after clearing its env.
    std::process::Command::new("/bin/sh")
        .args(["-c", "kill -s \"$1\" -- \"$2\"", "sh", signal_name, &group])
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

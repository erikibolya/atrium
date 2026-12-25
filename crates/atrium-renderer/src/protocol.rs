//! Bounded renderer adapter protocol v1 client (NDJSON over child stdin/stdout).
//!
//! One JSON request line is written to the adapter's stdin; the adapter emits NDJSON `log`,
//! `progress` and exactly one terminal `result`/`error` message on stdout. This module enforces:
//!
//! - wall-clock timeout, cancellation and bounded stdout/stderr byte caps;
//! - one terminal message and exit-code semantics (`protocol_error` / `renderer_crash`);
//! - redacted, bounded log/progress forwarding events;
//! - process-group/process-tree kill on timeout, cancellation, output cap or protocol failure.

use std::process::ExitStatus;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::Instant;

use atrium_contracts::renderer::{
    AdapterMessage, LogLevel, RenderPhase, RendererError, RendererErrorCode, parse_ndjson_line,
    validate_renderer_error,
};
use atrium_core::redaction::bound_text;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::process::Command;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::redact::DiagnosticsRedactor;
use crate::sandbox::SandboxLaunch;

const READ_CHUNK_BYTES: usize = 4096;
const TERMINATE_GRACE: Duration = Duration::from_millis(750);
const KILL_WAIT: Duration = Duration::from_secs(2);

/// Cooperative cancellation flag usable from sync code and async select loops.
#[derive(Debug, Clone)]
pub struct RenderCancelFlag {
    sender: Arc<watch::Sender<bool>>,
}

impl Default for RenderCancelFlag {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderCancelFlag {
    /// Creates a fresh, not-yet-cancelled flag.
    #[must_use]
    pub fn new() -> Self {
        let (sender, _receiver) = watch::channel(false);
        Self {
            sender: Arc::new(sender),
        }
    }

    /// Requests cancellation (idempotent, callable from any thread).
    pub fn cancel(&self) {
        let _ = self.sender.send_replace(true);
    }

    /// Returns true once cancellation was requested.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        *self.sender.borrow()
    }

    /// Waits until cancellation is requested.
    pub async fn cancelled(&self) {
        let mut receiver = self.sender.subscribe();
        let _ = receiver.wait_for(|value| *value).await;
    }
}

/// Events forwarded from adapter stdout while the protocol runs.
#[derive(Debug, Clone, PartialEq)]
pub enum AdapterStreamEvent {
    /// Bounded, redacted log message.
    Log {
        /// Severity.
        level: LogLevel,
        /// Redacted message.
        message: String,
    },
    /// Validated progress update.
    Progress {
        /// Phase.
        phase: RenderPhase,
        /// Percent 0..=100.
        percent: f64,
    },
}

/// Terminal protocol outcome before manifest/error semantic validation.
#[derive(Debug, Clone, PartialEq)]
pub struct ProtocolRunResult {
    /// Terminal message (`AdapterMessage::Result` or `AdapterMessage::Error`).
    pub terminal: AdapterMessage,
    /// Redacted, bounded stderr diagnostics.
    pub stderr: String,
    /// True when stderr was capped/truncated.
    pub stderr_truncated: bool,
    /// Total stdout bytes read.
    pub stdout_bytes: u64,
    /// Total stderr bytes read.
    pub stderr_bytes: u64,
    /// Adapter exit code when available.
    pub exit_code: Option<i32>,
    /// Wall-clock duration in milliseconds.
    pub duration_ms: u64,
}

/// Protocol execution error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtocolError {
    /// Typed renderer error (`protocol_error`, `timeout`, `output_limit`, `renderer_crash`,
    /// `sandbox_start_failed`, ...).
    Renderer(RendererError),
    /// Cancellation was requested; the process tree was killed.
    Cancelled,
}

impl From<RendererError> for ProtocolError {
    fn from(value: RendererError) -> Self {
        Self::Renderer(value)
    }
}

enum StdoutEvent {
    Message(AdapterMessage),
    ProtocolError(RendererError),
    Closed { total_bytes: u64 },
}

enum StderrEvent {
    Complete {
        bytes: Vec<u8>,
        total: u64,
        truncated: bool,
    },
    Overflow,
}

/// Runs one adapter process with the renderer protocol v1 and returns its terminal message.
///
/// # Errors
///
/// Returns [`ProtocolError::Cancelled`] when cancellation was requested (after killing the
/// process tree), or [`ProtocolError::Renderer`] with an infrastructure error otherwise.
#[allow(clippy::too_many_lines)]
pub async fn run_adapter_protocol(
    launch: &SandboxLaunch,
    request_line: &str,
    timeout: Duration,
    max_output_bytes: u64,
    cancel: &RenderCancelFlag,
    redactor: &DiagnosticsRedactor,
    events: Option<&mpsc::UnboundedSender<AdapterStreamEvent>>,
) -> Result<ProtocolRunResult, ProtocolError> {
    let started = Instant::now();
    let deadline = started + timeout;
    let max_output = usize::try_from(max_output_bytes).unwrap_or(usize::MAX);
    if max_output == 0 || request_line.len() > 512 * 1024 {
        return Err(ProtocolError::Renderer(RendererError::new(
            RendererErrorCode::ProtocolError,
            false,
            "Renderer request/limits are invalid.",
        )));
    }
    if cancel.is_cancelled() {
        return Err(ProtocolError::Cancelled);
    }

    let mut command = Command::new(&launch.program);
    command
        .args(&launch.args)
        .current_dir(&launch.cwd)
        .env_clear()
        .envs(&launch.env)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    #[cfg(unix)]
    {
        command.process_group(0);
    }
    let mut child = command.spawn().map_err(|_| {
        ProtocolError::Renderer(RendererError::new(
            if launch.security_boundary {
                RendererErrorCode::SandboxStartFailed
            } else {
                RendererErrorCode::RendererCrash
            },
            false,
            "Failed to start the renderer adapter process.",
        ))
    })?;
    let pid = child.id();
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    if let Some(mut stdin_pipe) = stdin {
        let line = format!("{request_line}\n");
        tokio::spawn(async move {
            let _ = stdin_pipe.write_all(line.as_bytes()).await;
            let _ = stdin_pipe.shutdown().await;
        });
    }

    let (stdout_tx, mut stdout_rx) = mpsc::unbounded_channel::<StdoutEvent>();
    let stdout_task = stdout.map(|pipe| {
        tokio::spawn(async move {
            read_stdout(pipe, max_output, stdout_tx).await;
        })
    });
    let (stderr_tx, mut stderr_rx) = mpsc::unbounded_channel::<StderrEvent>();
    let stderr_task = stderr.map(|pipe| {
        tokio::spawn(async move {
            read_stderr(pipe, max_output, stderr_tx).await;
        })
    });
    let mut wait_task: Option<JoinHandle<std::io::Result<ExitStatus>>> =
        Some(tokio::spawn(async move { child.wait().await }));

    let mut terminal: Option<AdapterMessage> = None;
    let mut stdout_closed = stdout_task.is_none();
    let mut stderr_bytes = Vec::new();
    let mut stderr_total: u64 = 0;
    let mut stderr_truncated = false;
    let mut stderr_done = stderr_task.is_none();
    let mut stdout_total: u64 = 0;
    let mut exit_status: Option<ExitStatus> = None;
    let mut protocol_failure: Option<RendererError> = None;

    let outcome: Result<ProtocolRunResult, ProtocolError> = loop {
        if cancel.is_cancelled() {
            terminate_process(pid, &mut wait_task, false).await;
            break Err(ProtocolError::Cancelled);
        }
        if let Some(error) = protocol_failure.take() {
            terminate_process(pid, &mut wait_task, false).await;
            break Err(ProtocolError::Renderer(error));
        }
        let now = tokio::time::Instant::now();
        if now >= deadline {
            terminate_process(pid, &mut wait_task, false).await;
            break Err(ProtocolError::Renderer(RendererError::new(
                RendererErrorCode::Timeout,
                false,
                "Renderer adapter exceeded the wall-clock timeout.",
            )));
        }
        if exit_status.is_some() && stdout_closed && stderr_done {
            break finish_without_terminal(
                terminal,
                exit_status,
                stdout_total,
                &stderr_bytes,
                stderr_total,
                stderr_truncated,
                started,
                redactor,
            );
        }
        tokio::select! {
            biased;
            () = cancel.cancelled() => {
                terminate_process(pid, &mut wait_task, false).await;
                break Err(ProtocolError::Cancelled);
            }
            () = tokio::time::sleep_until(deadline) => {
                terminate_process(pid, &mut wait_task, false).await;
                break Err(ProtocolError::Renderer(RendererError::new(
                    RendererErrorCode::Timeout,
                    false,
                    "Renderer adapter exceeded the wall-clock timeout.",
                )));
            }
            event = stdout_rx.recv(), if !stdout_closed => {
                match event {
                    Some(StdoutEvent::Message(message)) => {
                        if terminal.is_some() {
                            protocol_failure = Some(RendererError::new(
                                RendererErrorCode::ProtocolError,
                                false,
                                "Adapter emitted more than one terminal message or output after terminal.",
                            ));
                        } else if let AdapterMessage::Log { level, message } = message {
                            let message = redactor.redact(&message, Some(1000));
                            if let Some(sender) = events {
                                let _ = sender.send(AdapterStreamEvent::Log { level, message });
                            }
                        } else if let AdapterMessage::Progress { phase, percent } = message {
                            if !percent.is_finite() || !(0.0..=100.0).contains(&percent) {
                                protocol_failure = Some(RendererError::new(
                                    RendererErrorCode::ProtocolError,
                                    false,
                                    "Adapter progress percent is out of range.",
                                ));
                            } else if let Some(sender) = events {
                                let _ = sender.send(AdapterStreamEvent::Progress { phase, percent });
                            }
                        } else if let AdapterMessage::Error { error } = &message {
                            if let Err(converted) = validate_renderer_error(error) {
                                protocol_failure = Some(converted);
                            } else {
                                terminal = Some(message);
                            }
                        } else if message.is_terminal() {
                            terminal = Some(message);
                        }
                    }
                    Some(StdoutEvent::ProtocolError(error)) => {
                        protocol_failure = Some(error);
                    }
                    Some(StdoutEvent::Closed { total_bytes }) => {
                        stdout_total = total_bytes;
                        stdout_closed = true;
                    }
                    None => {
                        stdout_closed = true;
                    }
                }
            }
            event = async {
                if let Some(handle) = wait_task.as_mut() {
                    handle.await
                } else {
                    std::future::pending().await
                }
            }, if wait_task.is_some() && exit_status.is_none() => {
                wait_task = None;
                match event {
                    Ok(Ok(status)) => exit_status = Some(status),
                    Ok(Err(_)) | Err(_) => {
                        protocol_failure = Some(RendererError::new(
                            RendererErrorCode::RendererCrash,
                            false,
                            "Renderer adapter process wait failed.",
                        ));
                    }
                }
            }
            event = stderr_rx.recv(), if !stderr_done => {
                match event {
                    Some(StderrEvent::Complete { bytes, total, truncated }) => {
                        stderr_bytes = bytes;
                        stderr_total = total;
                        stderr_truncated = truncated;
                        stderr_done = true;
                    }
                    Some(StderrEvent::Overflow) => {
                        protocol_failure = Some(RendererError::new(
                            RendererErrorCode::OutputLimit,
                            false,
                            "Renderer adapter stderr exceeded max_output_bytes.",
                        ));
                    }
                    None => {
                        stderr_done = true;
                    }
                }
            }
        }
    };

    if let Some(task) = stdout_task {
        task.abort();
    }
    if let Some(task) = stderr_task {
        task.abort();
    }
    outcome
}

#[allow(clippy::too_many_arguments)]
fn finish_from_terminal(
    terminal: Option<AdapterMessage>,
    exit_status: Option<ExitStatus>,
    stdout_bytes: u64,
    stderr_bytes: &[u8],
    stderr_total: u64,
    stderr_truncated: bool,
    started: Instant,
    redactor: &DiagnosticsRedactor,
) -> Result<ProtocolRunResult, ProtocolError> {
    let Some(terminal) = terminal else {
        return Err(ProtocolError::Renderer(RendererError::new(
            RendererErrorCode::ProtocolError,
            false,
            "Adapter exited without a terminal result or error message.",
        )));
    };
    let status = exit_status.ok_or_else(|| {
        ProtocolError::Renderer(RendererError::new(
            RendererErrorCode::RendererCrash,
            false,
            "Renderer adapter process did not exit.",
        ))
    })?;
    if !status.success() {
        return Err(ProtocolError::Renderer(RendererError::new(
            RendererErrorCode::ProtocolError,
            false,
            "Adapter must exit 0 after a terminal result or error message.",
        )));
    }
    Ok(ProtocolRunResult {
        terminal,
        stderr: redact_stderr(stderr_bytes, redactor, 8192),
        stderr_truncated,
        stdout_bytes,
        stderr_bytes: stderr_total,
        exit_code: status.code(),
        duration_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
    })
}

#[allow(clippy::too_many_arguments)]
fn finish_without_terminal(
    terminal: Option<AdapterMessage>,
    exit_status: Option<ExitStatus>,
    stdout_bytes: u64,
    stderr_bytes: &[u8],
    stderr_total: u64,
    stderr_truncated: bool,
    started: Instant,
    redactor: &DiagnosticsRedactor,
) -> Result<ProtocolRunResult, ProtocolError> {
    if terminal.is_some() {
        return finish_from_terminal(
            terminal,
            exit_status,
            stdout_bytes,
            stderr_bytes,
            stderr_total,
            stderr_truncated,
            started,
            redactor,
        );
    }
    let status = exit_status.ok_or_else(|| {
        ProtocolError::Renderer(RendererError::new(
            RendererErrorCode::RendererCrash,
            false,
            "Renderer adapter process did not exit.",
        ))
    })?;
    if !status.success() {
        return Err(ProtocolError::Renderer(RendererError::new(
            RendererErrorCode::RendererCrash,
            false,
            "Renderer adapter process crashed or exited non-zero.",
        )));
    }
    Err(ProtocolError::Renderer(RendererError::new(
        RendererErrorCode::ProtocolError,
        false,
        "Adapter exited without a terminal result or error message.",
    )))
}

async fn read_stdout(
    mut pipe: tokio::process::ChildStdout,
    max_output: usize,
    sender: mpsc::UnboundedSender<StdoutEvent>,
) {
    let mut buffer: Vec<u8> = Vec::new();
    let mut chunk = [0u8; READ_CHUNK_BYTES];
    let mut total = 0usize;
    loop {
        match pipe.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(read) => {
                total = total.saturating_add(read);
                if total > max_output {
                    let _ = sender.send(StdoutEvent::ProtocolError(RendererError::new(
                        RendererErrorCode::OutputLimit,
                        false,
                        "Renderer adapter stdout exceeded max_output_bytes.",
                    )));
                    return;
                }
                buffer.extend_from_slice(&chunk[..read]);
                loop {
                    let Some(newline) = buffer.iter().position(|byte| *byte == b'\n') else {
                        if buffer.len() > max_output {
                            let _ = sender.send(StdoutEvent::ProtocolError(RendererError::new(
                                RendererErrorCode::OutputLimit,
                                false,
                                "Renderer adapter stdout line exceeded max_output_bytes.",
                            )));
                            return;
                        }
                        break;
                    };
                    let line_bytes: Vec<u8> = buffer.drain(..=newline).collect();
                    let Ok(line) = std::str::from_utf8(&line_bytes) else {
                        let _ = sender.send(StdoutEvent::ProtocolError(RendererError::new(
                            RendererErrorCode::ProtocolError,
                            false,
                            "Malformed adapter NDJSON message.",
                        )));
                        return;
                    };
                    match parse_ndjson_line(line) {
                        Ok(None) => {}
                        Ok(Some(message)) => {
                            let _ = sender.send(StdoutEvent::Message(message));
                        }
                        Err(error) => {
                            let _ = sender.send(StdoutEvent::ProtocolError(error));
                            return;
                        }
                    }
                }
            }
        }
    }
    if !buffer.is_empty() {
        let Ok(line) = std::str::from_utf8(&buffer) else {
            let _ = sender.send(StdoutEvent::ProtocolError(RendererError::new(
                RendererErrorCode::ProtocolError,
                false,
                "Malformed adapter NDJSON message.",
            )));
            return;
        };
        match parse_ndjson_line(line) {
            Ok(None) => {}
            Ok(Some(message)) => {
                let _ = sender.send(StdoutEvent::Message(message));
            }
            Err(error) => {
                let _ = sender.send(StdoutEvent::ProtocolError(error));
                return;
            }
        }
    }
    let _ = sender.send(StdoutEvent::Closed {
        total_bytes: total as u64,
    });
}

async fn read_stderr(
    mut pipe: tokio::process::ChildStderr,
    max_output: usize,
    sender: mpsc::UnboundedSender<StderrEvent>,
) {
    let mut bytes = Vec::new();
    let mut chunk = [0u8; READ_CHUNK_BYTES];
    let mut total = 0usize;
    loop {
        match pipe.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(read) => {
                total = total.saturating_add(read);
                if total > max_output {
                    let _ = sender.send(StderrEvent::Overflow);
                    return;
                }
                bytes.extend_from_slice(&chunk[..read]);
            }
        }
    }
    let _ = sender.send(StderrEvent::Complete {
        bytes,
        total: total as u64,
        truncated: false,
    });
}

/// Kills a process group/tree synchronously (Unix: negative process-group signal; Windows:
/// `taskkill /T /F`). Returns true when a kill command was issued.
#[must_use]
pub fn supervisor_kill_process_tree(pid: u32, force: bool) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(unix)]
    {
        let signal = if force { "KILL" } else { "TERM" };
        let program = if std::path::Path::new("/bin/kill").exists() {
            "/bin/kill"
        } else {
            "kill"
        };
        std::process::Command::new(program)
            .args(["-s", signal, "--", &format!("-{pid}")])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok()
    }
    #[cfg(not(unix))]
    {
        let mut command = std::process::Command::new("taskkill");
        command.args(["/PID", &pid.to_string(), "/T"]);
        if force {
            command.arg("/F");
        }
        command
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok()
    }
}

async fn terminate_process(
    pid: Option<u32>,
    wait_task: &mut Option<JoinHandle<std::io::Result<ExitStatus>>>,
    force_only: bool,
) {
    if let Some(pid) = pid {
        if !force_only {
            let _ = supervisor_kill_process_tree(pid, false);
            if wait_for_exit(wait_task, TERMINATE_GRACE).await {
                return;
            }
        }
        let _ = supervisor_kill_process_tree(pid, true);
    }
    let _ = wait_for_exit(wait_task, KILL_WAIT).await;
    if let Some(handle) = wait_task.take()
        && !handle.is_finished()
    {
        handle.abort();
    }
}

/// Polls the process wait handle at most once and consumes it on completion.
async fn wait_for_exit(
    wait_task: &mut Option<JoinHandle<std::io::Result<ExitStatus>>>,
    grace: Duration,
) -> bool {
    let Some(handle) = wait_task.as_mut() else {
        return true;
    };
    if tokio::time::timeout(grace, handle).await.is_ok() {
        *wait_task = None;
        true
    } else {
        false
    }
}

/// Redacts and bounds raw stderr bytes for diagnostics (never returns raw secrets/paths).
#[must_use]
pub fn redact_stderr(bytes: &[u8], redactor: &DiagnosticsRedactor, max_chars: usize) -> String {
    let lossy = String::from_utf8_lossy(bytes);
    bound_text(&redactor.redact(&lossy, None), max_chars)
}

//! Bounded process execution, environment policy and containment primitives (P2-04).
//!
//! P2-04 owns this module; P2-03 (git), P2-05 (`OpenCode`) and P2-06 (verify) build on its command
//! runner API.
//!
//! # What P2-04 enforces
//!
//! - **Bounded runner API** ([`CommandRunner`], [`CommandSpec`], [`RunOptions`],
//!   [`CommandResult`]): direct executable+args or explicit shell script mode, contained working
//!   directory, explicit environment additions, wall timeout, optional cancellation token,
//!   optional bounded/redacted streaming callback, exit code/signal, duration and per-stream
//!   bounded stdout/stderr with raw byte counts, truncation flags and the deterministic
//!   [`TRUNCATION_MARKER`].
//! - **Bounded output** ([`OutputCaps`], [`BoundedOutput`]): defaults are 1 MiB per stream and
//!   2 MiB combined; streaming chunks default to 4096 bytes and never exceed the caps. Output is
//!   decoded lossily from UTF-8 safely across chunk boundaries; truncation keeps the head and
//!   never splits a UTF-8 character. The final captured text (including marker) never exceeds
//!   the byte cap. Streaming callbacks receive redacted chunks buffered per complete line/PEM
//!   block so secrets split across read chunks are still redacted.
//! - **Unix/Linux process containment**: children spawn in their own process group
//!   (`process_group(0)`). On timeout/cancellation the runner sends `SIGTERM` to the group, waits
//!   the configured grace period ([`ExecPolicy::termination_grace`], default 2 s), then sends
//!   `SIGKILL` to the group and reaps the child. On normal leader exit any remaining group members
//!   are also killed. Spawn failures are typed [`ExecError`] values carrying an infrastructure
//!   classification via [`ExecError::failure_reason`].
//! - **Environment policy** ([`EnvironmentPolicy`]): children never inherit the host
//!   environment. `PATH` contains only configured allowlisted tool directories; `HOME`, `TMPDIR`/
//!   `TMP`/`TEMP`, `XDG_*`, `DOTNET_CLI_HOME` and the `NuGet` cache live under the configured run
//!   root (created and checked for symlink escapes); required guards include
//!   `DOTNET_ADD_GLOBAL_TOOLS_TO_PATH=false`, `GIT_CONFIG_NOSYSTEM=1` and an isolated
//!   `GIT_CONFIG_GLOBAL`. `ATRIUM_*`, `DATABASE_*`, tokens, cloud/provider credentials and unknown
//!   host env are stripped; explicit additions are key/value validated. Explicit runtime
//!   credentials for P2-05 use the dedicated [`CommandSpec::secret_env`] channel and are
//!   automatically registered with the output redactor.
//! - **Path containment** ([`ExecPolicy`], [`path`]): working directories are canonicalized and
//!   must stay under configured allowed roots; traversal and symlink escapes are rejected.
//!   Executables resolve only from allowlisted PATH directories or contained paths.
//! - **Sandbox abstraction** ([`SandboxPlan`], [`SandboxLauncher`], [`DirectProcessSandbox`]):
//!   the runner builds a sanitized plan and asks the injected launcher for a [`LaunchSpec`].
//!   P2's [`DirectProcessSandbox`] implements process/env/path/output/time containment only and
//!   reports `security_boundary = false` with no filesystem/network isolation. P4-02
//!   bubblewrap/Docker launchers implement [`SandboxLauncher`] without changing callers; see
//!   [`sandbox`] for the extension point. [`CommandRunner::capabilities`] exposes the report for
//!   worker registration.
//! - **Windows fallback**: Windows compiles and supports direct-child execution/timeout/
//!   cancellation for local development; Unix process-group containment tests are gated
//!   `#[cfg(unix)]` and Linux CI is authoritative. Windows is not a worker target.
//!
//! # Deliberately not provided in P2
//!
//! Full filesystem/network isolation, mounts, cgroups/RLIMITs and container/bubblewrap wrapping
//! belong to P4-02. P2 does not claim to be a security boundary against untrusted project code.

mod command;
mod env;
mod error;
mod output;
mod path;
mod policy;
mod sandbox;

pub use command::{
    CancelToken, CommandProgram, CommandResult, CommandRunner, CommandSpec, ExitStatusInfo,
    RunOptions,
};
pub use env::{
    DOTNET_ADD_GLOBAL_TOOLS_TO_PATH, DOTNET_CLI_HOME, EnvironmentPolicy, GIT_CONFIG_GLOBAL,
    GIT_CONFIG_NOSYSTEM, IsolatedPaths, validate_env_key, validate_explicit_env,
    validate_secret_env,
};
pub use error::{EnvPolicyError, ExecError};
pub use output::{
    BoundedOutput, DEFAULT_STREAM_BYTES, DEFAULT_STREAM_CHUNK_BYTES, OutputCaps, OutputRedactor,
    OutputStream, StreamCallback, StreamChunk, TRUNCATION_MARKER,
};
pub use policy::{
    DEFAULT_COMMAND_TIMEOUT, DEFAULT_TERMINATION_GRACE, ExecPolicy, ExecPolicyBuilder,
};
pub use sandbox::{
    DirectProcessSandbox, LaunchSpec, SandboxCapabilityReport, SandboxLauncher, SandboxPlan,
    SandboxProfile,
};

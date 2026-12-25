//! `OpenCode` runtime adapter for the worker (P2-05).
//!
//! Owned by P2-05: session create/prompt/event streaming/abort/stats through HTTP against a
//! configured `OpenCode` server, with redaction and bounded diagnostics.
//!
//! # Handoff API for P2-02 worker shell / P2-06 executor
//!
//! - [`OpenCodeConfig`] configures the loopback HTTP base URL, optional basic auth (inline,
//!   secret env or process secret env for provider credentials), pinned version, timeouts, event
//!   stream/poll settings and byte caps. `Debug` never prints secrets.
//! - [`OpenCodeRuntime`] is the object-safe runtime trait (`start`, `create_session`, `prompt`,
//!   `stream`, `abort`, `transcript`, `stats`, `stop`) implemented by [`OpenCodeClient`] (real
//!   HTTP+SSE adapter) and [`FakeRuntime`] (deterministic CI fake with scripted events, outcomes,
//!   reviewer verdict summaries and relative file edits).
//! - [`run_agent_prompt`] / [`OpenCodeClient::run_prompt`] orchestrate one full prompt run
//!   (health/start -> create session -> prompt -> stream -> transcript outcome -> stats) and abort
//!   best-effort on timeout/cancellation/transport failure.
//! - Low-level methods on [`OpenCodeClient`] (`health`, `create_session`, `send_prompt`,
//!   `stream_until_complete`, `abort_session`, `fetch_transcript`, `get_stats`,
//!   `start_runtime`, `stop_runtime`) remain available when P2-06 needs finer control.
//! - [`OpenCodeError`] carries a stable `code()` and maps to the shared `atrium-core`
//!   [`atrium_core::FailureReason`]/[`atrium_core::failure::FailureClass`] via
//!   `failure_reason()`, `failure_class()`, `is_infrastructure()` and `is_task_attributable()`.
//! - [`FakeOpenCodeServer`] is a local `tokio::net::TcpListener` fake server for adapter tests and
//!   CI without network access; it records requests and supports scripted success/error/malformed/
//!   slow/version-mismatch/stats/auth scenarios.

mod client;
mod config;
mod error;
mod events;
mod fake;
mod fake_server;
mod http;
pub(crate) mod modulator;
pub use modulator::Activation;
mod process;
pub(crate) mod quota;
mod redact;
mod runtime;
mod sse;

pub use client::OpenCodeClient;
pub use client::openai::OpenAiLogin;
pub(crate) use config::model_identity_mismatch;
pub(crate) use config::normalize_model_ref;
pub use config::{
    DEFAULT_BASE_URL, DEFAULT_BASIC_AUTH_USERNAME, DEFAULT_CONNECT_TIMEOUT, DEFAULT_EVENT_PATH,
    DEFAULT_HEALTH_PATH, DEFAULT_HEALTH_TIMEOUT, DEFAULT_MAX_DIAGNOSTIC_BYTES,
    DEFAULT_MAX_EVENT_BYTES, DEFAULT_MAX_EVENT_TEXT_BYTES, DEFAULT_MAX_EVENTS,
    DEFAULT_MAX_HEADER_BYTES, DEFAULT_MAX_RESPONSE_BYTES, DEFAULT_POLL_INTERVAL,
    DEFAULT_PROMPT_TIMEOUT, DEFAULT_REQUEST_TIMEOUT, DEFAULT_STREAM_IDLE_TIMEOUT,
    DEFAULT_STREAM_MAX_RECONNECTS, DEFAULT_STREAM_RECONNECT_DELAY, EventMode, LEGACY_EVENT_PATH,
    LEGACY_HEALTH_PATH, OpenCodeConfig, OpenCodeProcessConfig, PINNED_OPENCODE_VERSION,
    SecretValue, validate_model_ref,
};
pub(crate) use config::{is_credential_model_validation_error, validate_and_normalize_model_ref};
pub use error::{OpenCodeError, OpenCodeResult};
pub use events::{OpenCodeEvent, OpenCodeEventKind};
pub use fake::{FakeFileEdit, FakeRecorded, FakeRuntime, FakeScript};
pub use fake_server::{
    FakeOpenCodeServer, FakeServerConfig, FakeServerScenario, FakeUsageEvent, FakeUsageEventFormat,
    RecordedHttpRequest, ReportedModelShape,
};
pub(crate) use runtime::model_identity_mismatch_error;
pub(crate) use runtime::validate_and_sanitize_session_stats;
pub use runtime::{
    BoxFuture, CompletionSignal, CreateSessionRequest, EventCallback, OpenCodeRuntime,
    PromptRunRequest, PromptRunResult, RuntimeHealth, RuntimeScope, SessionError, SessionInfo,
    SessionOutcome, SessionStats, StreamOptions, StreamOutcome, StreamUsage, TranscriptSummary,
    UsageInfo, run_agent_prompt,
};
pub use sse::{SseEvent, SseItem, SseParser};

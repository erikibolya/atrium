//! Server observability backend: redacted bounded logs, snapshots and alerts (P7-01).
//!
//! - [`logging`] implements the bounded, redacted in-process log ring plus the `tracing` capture
//!   layer / redacting stdout writer;
//! - [`alerts`] implements deterministic alert thresholds, the pure evaluator and transition
//!   tracking;
//! - [`version`] reports honest build/version/uptime information;
//! - [`snapshot`] implements consistent read-only overview/runs/storage/worker-detail snapshots
//!   reusing P3-08 metrics and P4-01 artifact services.

pub mod alerts;
pub mod logging;
pub mod snapshot;
pub mod version;

pub use alerts::{
    AlertConfigError, AlertMeasurements, AlertThresholds, AlertTracker, evaluate_alerts,
    global_alert_tracker, state_for, summarize_alerts,
};
pub use logging::{
    DEFAULT_LOG_RING_CAPACITY, DEFAULT_LOG_RING_MAX_BYTES, DEFAULT_LOG_RING_RETENTION_MS,
    LOG_RING_CAPACITY_ENV, LOG_RING_MAX_BYTES_ENV, LOG_RING_RETENTION_MS_ENV, LogCaptureLayer,
    LogConfigError, LogQueryResult, LogStore, LogStoreConfig, RedactingStdout,
    configure_global_log_store, current_timestamp, global_log_store, init_tracing,
    redact_output_line, reset_global_log_store,
};
pub use snapshot::ObservabilityService;
pub use version::{
    BUILD_COMMIT_ENV, SERVER_VERSION, SERVICE_NAME, build_commit, config_summary,
    format_build_commit, mark_process_started, mark_process_started_at, process_started_at,
    process_started_at_or, runtime_view, uptime_ms, version_view,
};

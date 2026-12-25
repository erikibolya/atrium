//! Bounded, redacted structured logging capture and the in-process log ring (P7-01).
//!
//! The server keeps its existing stdout `tracing` output and layers two additions on top:
//!
//! - [`LogCaptureLayer`] extracts structured `tracing` fields (including active span fields such
//!   as `request_id`) and pushes redacted entries into a bounded, in-process [`LogStore`];
//! - a line-redacting stdout writer applies the shared P1-08 redaction rules to formatted stdout
//!   lines before emission.
//!
//! The ring is intentionally single-process memory: entries are bounded by configurable entry
//! capacity, serialized byte size and retention age, and are lost on restart. No unbounded
//! database log table is written. Overflow evicts the oldest entries first and increments the
//! dropped counter.
//!
//! Configuration environment variables:
//! - `ATRIUM_LOG_RING_CAPACITY` (default [`DEFAULT_LOG_RING_CAPACITY`], 1..=100000)
//! - `ATRIUM_LOG_RING_MAX_BYTES` (default [`DEFAULT_LOG_RING_MAX_BYTES`], 256..=67108864)
//! - `ATRIUM_LOG_RING_RETENTION_MS` (default [`DEFAULT_LOG_RING_RETENTION_MS`], 1..=604800000)

use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::io::{self, Write};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use atrium_contracts::common::Metadata;
use atrium_contracts::ids::ProjectId;
use atrium_contracts::ops::{
    OPS_LOG_MAX_FIELDS, OPS_LOG_MAX_MESSAGE_CHARS, OpsLogEntry, OpsLogLevel, OpsLogListQuery,
    OpsLogRetentionView,
};
use atrium_contracts::time::Timestamp;
use atrium_core::redaction::{REDACTED, RedactionConfig, bound_text, is_sensitive_field_name};
use serde_json::Value;
use thiserror::Error;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::util::SubscriberInitExt;

use crate::audit::{redact_log_field, redact_log_message};

/// Environment variable configuring the log ring capacity in entries.
pub const LOG_RING_CAPACITY_ENV: &str = "ATRIUM_LOG_RING_CAPACITY";
/// Environment variable configuring the log ring maximum serialized bytes.
pub const LOG_RING_MAX_BYTES_ENV: &str = "ATRIUM_LOG_RING_MAX_BYTES";
/// Environment variable configuring the log ring retention in milliseconds.
pub const LOG_RING_RETENTION_MS_ENV: &str = "ATRIUM_LOG_RING_RETENTION_MS";

/// Default log ring capacity in entries.
pub const DEFAULT_LOG_RING_CAPACITY: usize = 2_000;
/// Default log ring maximum serialized bytes (1 MiB).
pub const DEFAULT_LOG_RING_MAX_BYTES: usize = 1024 * 1024;
/// Default log ring retention (1 hour).
pub const DEFAULT_LOG_RING_RETENTION_MS: u64 = 3_600_000;

/// Maximum accepted log ring capacity in entries.
pub const MAX_LOG_RING_CAPACITY: usize = 100_000;
/// Minimum accepted log ring maximum bytes.
pub const MIN_LOG_RING_MAX_BYTES: usize = 256;
/// Maximum accepted log ring maximum bytes (64 MiB).
pub const MAX_LOG_RING_MAX_BYTES: usize = 64 * 1024 * 1024;
/// Maximum accepted log ring retention in milliseconds (7 days).
pub const MAX_LOG_RING_RETENTION_MS: u64 = 7 * 24 * 60 * 60 * 1000;

/// Maximum characters retained for one structured string field in a captured entry.
const MAX_CAPTURED_FIELD_CHARS: usize = 512;
/// Maximum characters retained for an extra field map serialized size.
const MAX_EXTRA_FIELDS_BYTES: usize = 4_096;

/// Validated in-process log ring configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogStoreConfig {
    /// Maximum retained entries.
    pub capacity_entries: usize,
    /// Maximum retained serialized bytes.
    pub max_bytes: usize,
    /// Maximum retained age in milliseconds.
    pub retention_ms: u64,
}

impl Default for LogStoreConfig {
    fn default() -> Self {
        Self {
            capacity_entries: DEFAULT_LOG_RING_CAPACITY,
            max_bytes: DEFAULT_LOG_RING_MAX_BYTES,
            retention_ms: DEFAULT_LOG_RING_RETENTION_MS,
        }
    }
}

/// Configuration error with fixed messages (invalid values are never echoed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum LogConfigError {
    /// A numeric environment variable was not a positive integer.
    #[error("{0} must be a positive integer")]
    InvalidInteger(&'static str),
    /// A numeric environment variable was outside its accepted range.
    #[error("{0} is out of range")]
    OutOfRange(&'static str),
}

impl LogStoreConfig {
    /// Builds a configuration clamped to the accepted bounds.
    #[must_use]
    pub fn new(capacity_entries: usize, max_bytes: usize, retention_ms: u64) -> Self {
        Self {
            capacity_entries: capacity_entries.clamp(1, MAX_LOG_RING_CAPACITY),
            max_bytes: max_bytes.clamp(MIN_LOG_RING_MAX_BYTES, MAX_LOG_RING_MAX_BYTES),
            retention_ms: retention_ms.clamp(1, MAX_LOG_RING_RETENTION_MS),
        }
    }

    /// Loads and validates configuration from a caller-provided lookup function.
    ///
    /// # Errors
    ///
    /// Returns [`LogConfigError`] for non-numeric, zero or out-of-range values.
    pub fn from_lookup<F>(lookup: F) -> Result<Self, LogConfigError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let get = |name: &str| {
            lookup(name)
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
        };
        let parse = |name: &'static str, default: u64| -> Result<u64, LogConfigError> {
            match get(name) {
                None => Ok(default),
                Some(raw) => raw
                    .parse::<u64>()
                    .ok()
                    .filter(|value| *value > 0)
                    .ok_or(LogConfigError::InvalidInteger(name)),
            }
        };
        let capacity = parse(
            LOG_RING_CAPACITY_ENV,
            u64::try_from(DEFAULT_LOG_RING_CAPACITY).unwrap_or(2_000),
        )?;
        if capacity > u64::try_from(MAX_LOG_RING_CAPACITY).unwrap_or(u64::MAX) {
            return Err(LogConfigError::OutOfRange(LOG_RING_CAPACITY_ENV));
        }
        let max_bytes = parse(
            LOG_RING_MAX_BYTES_ENV,
            u64::try_from(DEFAULT_LOG_RING_MAX_BYTES).unwrap_or(1_048_576),
        )?;
        if max_bytes < u64::try_from(MIN_LOG_RING_MAX_BYTES).unwrap_or(256)
            || max_bytes > u64::try_from(MAX_LOG_RING_MAX_BYTES).unwrap_or(u64::MAX)
        {
            return Err(LogConfigError::OutOfRange(LOG_RING_MAX_BYTES_ENV));
        }
        let retention_ms = parse(LOG_RING_RETENTION_MS_ENV, DEFAULT_LOG_RING_RETENTION_MS)?;
        if retention_ms > MAX_LOG_RING_RETENTION_MS {
            return Err(LogConfigError::OutOfRange(LOG_RING_RETENTION_MS_ENV));
        }
        Ok(Self::new(
            usize::try_from(capacity).unwrap_or(DEFAULT_LOG_RING_CAPACITY),
            usize::try_from(max_bytes).unwrap_or(DEFAULT_LOG_RING_MAX_BYTES),
            retention_ms,
        ))
    }

    /// Loads configuration from the process environment, falling back to defaults on errors.
    #[must_use]
    pub fn from_env() -> Self {
        Self::from_lookup(|name| std::env::var(name).ok()).unwrap_or_default()
    }
}

struct StoredEntry {
    entry: OpsLogEntry,
    bytes: usize,
}

/// Result of an in-process log ring query (before cursor encoding/response wrapping).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogQueryResult {
    /// Matching entries newest-first.
    pub items: Vec<OpsLogEntry>,
    /// True when more matching entries exist beyond this page.
    pub has_more: bool,
    /// Sequence of the last returned entry when `has_more` is true (next page cursor key).
    pub next_seq: Option<u64>,
    /// Current retention/capacity metadata.
    pub retention: OpsLogRetentionView,
}

struct RingState {
    config: LogStoreConfig,
    entries: VecDeque<StoredEntry>,
    next_seq: u64,
    bytes: usize,
    dropped: u64,
}

/// Cloneable handle to the bounded in-process log ring buffer.
#[derive(Clone)]
pub struct LogStore {
    inner: Arc<Mutex<RingState>>,
}

impl fmt::Debug for LogStore {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        formatter
            .debug_struct("LogStore")
            .field("config", &state.config)
            .field("entries", &state.entries.len())
            .field("bytes", &state.bytes)
            .finish()
    }
}

impl LogStore {
    /// Creates a bounded store with the given configuration.
    #[must_use]
    pub fn new(config: LogStoreConfig) -> Self {
        Self {
            inner: Arc::new(Mutex::new(RingState {
                config,
                entries: VecDeque::new(),
                next_seq: 0,
                bytes: 0,
                dropped: 0,
            })),
        }
    }

    /// Returns the current store configuration.
    #[must_use]
    pub fn config(&self) -> LogStoreConfig {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .config
    }

    /// Updates the configuration and enforces the new bounds without clearing entries.
    pub fn configure(&self, config: LogStoreConfig) {
        let mut state = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        state.config = config;
        let now_ms = current_timestamp().unix_millis();
        prune_retention(&mut state, now_ms);
        enforce_limits(&mut state);
    }

    /// Clears all entries and resets counters/configuration (startup or test harness helper).
    pub fn reset(&self, config: LogStoreConfig) {
        let mut state = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        state.config = config;
        state.entries.clear();
        state.next_seq = 0;
        state.bytes = 0;
        state.dropped = 0;
    }

    /// Redacts, bounds, assigns a sequence and stores one entry.
    ///
    /// Returns the stored (redacted, sequenced) entry. Oversized entries that cannot fit the byte
    /// cap are dropped and counted in `dropped_entries`.
    pub fn push(&self, entry: OpsLogEntry, now: Timestamp) -> OpsLogEntry {
        let mut state = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        let seq = state.next_seq.saturating_add(1);
        state.next_seq = seq;
        let entry = sanitize_entry(entry, seq);
        let bytes = serialized_len(&entry);
        prune_retention(&mut state, now.unix_millis());
        let retention_cutoff = retention_cutoff_ms(now.unix_millis(), state.config.retention_ms);
        if entry.timestamp.unix_millis() < retention_cutoff {
            state.dropped = state.dropped.saturating_add(1);
            return entry;
        }
        if bytes > state.config.max_bytes {
            state.dropped = state.dropped.saturating_add(1);
            return entry;
        }
        while state.bytes.saturating_add(bytes) > state.config.max_bytes
            || state.entries.len() >= state.config.capacity_entries
        {
            let Some(oldest) = state.entries.pop_front() else {
                break;
            };
            state.bytes = state.bytes.saturating_sub(oldest.bytes);
            state.dropped = state.dropped.saturating_add(1);
        }
        state.bytes = state.bytes.saturating_add(bytes);
        state.entries.push_back(StoredEntry {
            entry: entry.clone(),
            bytes,
        });
        entry
    }

    /// Returns a bounded newest-first page for the strict filter query.
    ///
    /// `before_seq` is the decoded keyset cursor (entries with `seq < before_seq` are returned).
    /// Retention pruning is applied against explicit `now`.
    #[allow(clippy::too_many_lines)]
    pub fn query(
        &self,
        filter: &OpsLogListQuery,
        before_seq: Option<u64>,
        limit: u32,
        now: Timestamp,
    ) -> LogQueryResult {
        let limit = usize::try_from(limit.max(1)).unwrap_or(1);
        let mut state = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        prune_retention(&mut state, now.unix_millis());
        let needle = filter
            .q
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_lowercase);
        let mut items: Vec<OpsLogEntry> = Vec::new();
        let mut has_more = false;
        for stored in state.entries.iter().rev() {
            let entry = &stored.entry;
            if before_seq.is_some_and(|before| entry.seq >= before) {
                continue;
            }
            if !matches_filter(entry, filter, needle.as_deref()) {
                continue;
            }
            if items.len() >= limit {
                has_more = true;
                break;
            }
            items.push(entry.clone());
        }
        let next_seq = if has_more {
            items.last().map(|entry| entry.seq)
        } else {
            None
        };
        LogQueryResult {
            items,
            has_more,
            next_seq,
            retention: retention_view(&state),
        }
    }

    /// Returns retention/capacity metadata after pruning against explicit `now`.
    #[must_use]
    pub fn retention_at(&self, now: Timestamp) -> OpsLogRetentionView {
        let mut state = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        prune_retention(&mut state, now.unix_millis());
        retention_view(&state)
    }
}

fn retention_cutoff_ms(now_ms: i64, retention_ms: u64) -> i64 {
    let retention = i64::try_from(retention_ms).unwrap_or(i64::MAX);
    let cutoff = i128::from(now_ms) - i128::from(retention);
    i64::try_from(cutoff).unwrap_or(i64::MIN)
}

fn prune_retention(state: &mut RingState, now_ms: i64) {
    let cutoff = retention_cutoff_ms(now_ms, state.config.retention_ms);
    while let Some(front) = state.entries.front() {
        if front.entry.timestamp.unix_millis() < cutoff {
            let removed = state
                .entries
                .pop_front()
                .expect("front entry exists while checking retention");
            state.bytes = state.bytes.saturating_sub(removed.bytes);
            state.dropped = state.dropped.saturating_add(1);
        } else {
            break;
        }
    }
}

fn enforce_limits(state: &mut RingState) {
    while state.bytes > state.config.max_bytes
        || state.entries.len() > state.config.capacity_entries
    {
        let Some(oldest) = state.entries.pop_front() else {
            break;
        };
        state.bytes = state.bytes.saturating_sub(oldest.bytes);
        state.dropped = state.dropped.saturating_add(1);
    }
}

fn retention_view(state: &RingState) -> OpsLogRetentionView {
    let mut oldest: Option<Timestamp> = None;
    let mut newest: Option<Timestamp> = None;
    for stored in &state.entries {
        let timestamp = stored.entry.timestamp;
        oldest = Some(oldest.map_or(timestamp, |current| current.min(timestamp)));
        newest = Some(newest.map_or(timestamp, |current| current.max(timestamp)));
    }
    OpsLogRetentionView {
        capacity_entries: u64::try_from(state.config.capacity_entries).unwrap_or(u64::MAX),
        max_bytes: u64::try_from(state.config.max_bytes).unwrap_or(u64::MAX),
        retention_ms: state.config.retention_ms,
        stored_entries: u64::try_from(state.entries.len()).unwrap_or(u64::MAX),
        stored_bytes: u64::try_from(state.bytes).unwrap_or(u64::MAX),
        dropped_entries: state.dropped,
        oldest_timestamp: oldest,
        newest_timestamp: newest,
        persistent: false,
        single_process: true,
    }
}

fn matches_filter(entry: &OpsLogEntry, filter: &OpsLogListQuery, needle: Option<&str>) -> bool {
    if filter.level.is_some_and(|level| entry.level != level) {
        return false;
    }
    if let Some(target) = filter.target.as_deref() {
        let target = target.trim();
        if !target.is_empty()
            && entry.target != target
            && !entry
                .target
                .strip_prefix(target)
                .is_some_and(|rest| rest.starts_with("::"))
        {
            return false;
        }
    }
    if let Some(request_id) = filter.request_id.as_deref()
        && entry.request_id.as_deref() != Some(request_id.trim())
    {
        return false;
    }
    if let Some(project_id) = filter.project_id
        && entry.project_id != Some(project_id)
    {
        return false;
    }
    if let Some(worker_id) = filter.worker_id.as_deref()
        && entry.worker_id.as_deref() != Some(worker_id.trim())
    {
        return false;
    }
    if let Some(actor_id) = filter.actor_id.as_deref()
        && entry.actor_id.as_deref() != Some(actor_id.trim())
    {
        return false;
    }
    if let Some(since) = filter.since
        && entry.timestamp < since
    {
        return false;
    }
    if let Some(needle) = needle {
        let searchable = format!(
            "{} {} {} {} {} {} {} {}",
            entry.message,
            entry.target,
            entry.action.as_deref().unwrap_or_default(),
            entry.status.as_deref().unwrap_or_default(),
            entry.request_id.as_deref().unwrap_or_default(),
            entry.actor_id.as_deref().unwrap_or_default(),
            entry.worker_id.as_deref().unwrap_or_default(),
            Value::Object(entry.fields.clone())
        )
        .to_lowercase();
        if !searchable.contains(needle) {
            return false;
        }
    }
    true
}

fn sanitize_entry(entry: OpsLogEntry, seq: u64) -> OpsLogEntry {
    let redaction = RedactionConfig::new().with_max_chars(MAX_CAPTURED_FIELD_CHARS);
    let message = bound_text(
        &redact_log_message(&entry.message),
        OPS_LOG_MAX_MESSAGE_CHARS,
    );
    let mut fields = Metadata::new();
    let mut keys: Vec<String> = entry.fields.keys().cloned().collect();
    keys.sort();
    for key in keys.into_iter().take(OPS_LOG_MAX_FIELDS) {
        let Some(value) = entry.fields.get(&key) else {
            continue;
        };
        let safe_key = bound_text(&redaction.redact_text(&key), 100);
        if safe_key.is_empty() {
            continue;
        }
        let safe_value = if is_sensitive_field_name(&key) {
            Value::String(REDACTED.to_owned())
        } else {
            bound_json_value(&redaction.redact_json_value(value), 4)
        };
        fields.insert(safe_key, safe_value);
        let serialized =
            serde_json::to_vec(&Value::Object(fields.clone())).map_or(0, |encoded| encoded.len());
        if serialized > MAX_EXTRA_FIELDS_BYTES {
            fields.remove(&key);
            break;
        }
    }
    OpsLogEntry {
        seq,
        timestamp: entry.timestamp,
        level: entry.level,
        target: bound_text(&redact_log_field("target", &entry.target), 200),
        message,
        request_id: sanitize_optional(&redaction, "request_id", entry.request_id, 128),
        project_id: entry.project_id,
        actor_id: sanitize_optional(&redaction, "actor_id", entry.actor_id, 200),
        worker_id: sanitize_optional(&redaction, "worker_id", entry.worker_id, 200),
        action: sanitize_optional(&redaction, "action", entry.action, 128),
        status: sanitize_optional(&redaction, "status", entry.status, 128),
        latency_ms: entry.latency_ms,
        fields,
    }
}

fn sanitize_optional(
    redaction: &RedactionConfig,
    name: &str,
    value: Option<String>,
    max_chars: usize,
) -> Option<String> {
    let value = value?;
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    let redacted = if is_sensitive_field_name(name) {
        REDACTED.to_owned()
    } else {
        redaction.redact_text(trimmed)
    };
    Some(bound_text(&redacted, max_chars))
}

fn bound_json_value(value: &Value, depth: usize) -> Value {
    if depth == 0 {
        return Value::String(REDACTED.to_owned());
    }
    match value {
        Value::String(text) => Value::String(bound_text(text, MAX_CAPTURED_FIELD_CHARS)),
        Value::Array(items) => Value::Array(
            items
                .iter()
                .take(16)
                .map(|item| bound_json_value(item, depth - 1))
                .collect(),
        ),
        Value::Object(map) => {
            let mut bounded = serde_json::Map::new();
            for (key, item) in map.iter().take(16) {
                bounded.insert(bound_text(key, 100), bound_json_value(item, depth - 1));
            }
            Value::Object(bounded)
        }
        other => other.clone(),
    }
}

fn serialized_len(entry: &OpsLogEntry) -> usize {
    serde_json::to_vec(entry).map_or(usize::MAX / 4, |encoded| encoded.len())
}

/// Returns the current wall-clock timestamp truncated to milliseconds.
///
/// # Panics
///
/// Panics only if the Unix epoch itself is not representable (never in practice).
#[must_use]
pub fn current_timestamp() -> Timestamp {
    Timestamp::now().unwrap_or_else(|_| {
        Timestamp::from_unix_millis(0)
            .expect("unix epoch timestamp is always representable in years 0000..=9999")
    })
}

#[derive(Default)]
struct FieldVisitor {
    fields: BTreeMap<String, String>,
}

impl FieldVisitor {
    fn insert(&mut self, field: &Field, value: String) {
        self.fields.insert(field.name().to_owned(), value);
    }
}

impl Visit for FieldVisitor {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.insert(field, format!("{value:?}"));
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.insert(field, value.to_owned());
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.insert(field, value.to_string());
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.insert(field, value.to_string());
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.insert(field, value.to_string());
    }

    fn record_f64(&mut self, field: &Field, value: f64) {
        self.insert(field, value.to_string());
    }

    fn record_error(&mut self, field: &Field, value: &(dyn std::error::Error + 'static)) {
        self.insert(field, value.to_string());
    }
}

#[derive(Clone, Default)]
struct SpanFields {
    fields: BTreeMap<String, String>,
}

/// `tracing` layer that captures redacted structured entries into a [`LogStore`].
#[derive(Clone)]
pub struct LogCaptureLayer {
    store: LogStore,
}

impl LogCaptureLayer {
    /// Creates a capture layer writing into `store`.
    #[must_use]
    pub const fn new(store: LogStore) -> Self {
        Self { store }
    }
}

impl<S> Layer<S> for LogCaptureLayer
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, ctx: Context<'_, S>) {
        let mut visitor = FieldVisitor::default();
        attrs.record(&mut visitor);
        if let Some(span) = ctx.span(id) {
            span.extensions_mut().insert(SpanFields {
                fields: visitor.fields,
            });
        }
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, ctx: Context<'_, S>) {
        let mut visitor = FieldVisitor::default();
        values.record(&mut visitor);
        if let Some(span) = ctx.span(id)
            && let Some(fields) = span.extensions_mut().get_mut::<SpanFields>()
        {
            fields.fields.extend(visitor.fields);
        }
    }

    #[allow(clippy::too_many_lines)]
    fn on_event(&self, event: &Event<'_>, ctx: Context<'_, S>) {
        let mut fields: BTreeMap<String, String> = BTreeMap::new();
        if let Some(scope) = ctx.event_scope(event) {
            for span in scope.from_root() {
                if let Some(span_fields) = span.extensions().get::<SpanFields>() {
                    for (key, value) in &span_fields.fields {
                        fields.insert(key.clone(), value.clone());
                    }
                }
            }
        }
        let mut visitor = FieldVisitor::default();
        event.record(&mut visitor);
        fields.extend(visitor.fields);

        let timestamp = fields
            .remove("timestamp")
            .and_then(|raw| Timestamp::parse(unquote(&raw)).ok())
            .unwrap_or_else(current_timestamp);
        let message = fields.remove("message").unwrap_or_default();
        let request_id = fields
            .remove("request_id")
            .or_else(|| fields.remove("requestId"));
        let project_id = fields
            .remove("project_id")
            .or_else(|| fields.remove("projectId"))
            .and_then(|raw| ProjectId::parse(unquote(&raw)).ok());
        let actor_id = fields
            .remove("actor_id")
            .or_else(|| fields.remove("actorId"))
            .or_else(|| fields.remove("actor"));
        let worker_id = fields
            .remove("worker_id")
            .or_else(|| fields.remove("workerId"))
            .or_else(|| fields.remove("worker"));
        let action = fields.remove("action");
        let status = fields.remove("status");
        let latency_ms = fields
            .remove("latency_ms")
            .or_else(|| fields.remove("latencyMs"))
            .or_else(|| fields.remove("latency"))
            .and_then(|raw| unquote(&raw).parse::<u64>().ok());
        // Span/event context fields are kept as bounded extra fields when not promoted.
        let entry = OpsLogEntry {
            seq: 0,
            timestamp,
            level: map_level(*event.metadata().level()),
            target: event.metadata().target().to_owned(),
            message,
            request_id,
            project_id,
            actor_id,
            worker_id,
            action,
            status,
            latency_ms,
            fields: fields
                .into_iter()
                .take(OPS_LOG_MAX_FIELDS)
                .map(|(key, value)| (key, Value::String(value)))
                .collect(),
        };
        let now = current_timestamp();
        self.store.push(entry, now);
    }
}

fn unquote(value: &str) -> &str {
    let trimmed = value.trim();
    trimmed
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .unwrap_or(trimmed)
}

fn map_level(level: Level) -> OpsLogLevel {
    match level {
        Level::TRACE => OpsLogLevel::Trace,
        Level::DEBUG => OpsLogLevel::Debug,
        Level::WARN => OpsLogLevel::Warn,
        Level::ERROR => OpsLogLevel::Error,
        Level::INFO => OpsLogLevel::Info,
    }
}

/// Applies the shared redaction rules to one formatted stdout log line.
#[must_use]
pub fn redact_output_line(line: &str) -> String {
    RedactionConfig::default().redact_text(line)
}

/// Writer returned by [`RedactingStdout`] that redacts complete lines before writing.
pub struct RedactingStdoutWriter {
    buffer: Vec<u8>,
}

impl Write for RedactingStdoutWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.buffer.extend_from_slice(bytes);
        self.flush_complete_lines()?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flush_complete_lines()?;
        if !self.buffer.is_empty() {
            let text = String::from_utf8_lossy(&self.buffer);
            let redacted = redact_output_line(&text);
            let mut stdout = io::stdout().lock();
            stdout.write_all(redacted.as_bytes())?;
            stdout.flush()?;
            self.buffer.clear();
        }
        Ok(())
    }
}

impl RedactingStdoutWriter {
    fn flush_complete_lines(&mut self) -> io::Result<()> {
        while let Some(position) = self.buffer.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = self.buffer.drain(..=position).collect();
            let text = String::from_utf8_lossy(&line);
            let redacted = redact_output_line(&text);
            let mut stdout = io::stdout().lock();
            stdout.write_all(redacted.as_bytes())?;
            stdout.flush()?;
        }
        Ok(())
    }
}

impl Drop for RedactingStdoutWriter {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

/// `MakeWriter` producing line-redacting stdout writers for the default `fmt` layer.
#[derive(Debug, Clone, Copy, Default)]
pub struct RedactingStdout;

impl<'a> MakeWriter<'a> for RedactingStdout {
    type Writer = RedactingStdoutWriter;

    fn make_writer(&'a self) -> Self::Writer {
        RedactingStdoutWriter { buffer: Vec::new() }
    }
}

static GLOBAL_LOG_STORE: OnceLock<LogStore> = OnceLock::new();

/// Returns the process-wide in-process log ring store.
#[must_use]
pub fn global_log_store() -> &'static LogStore {
    GLOBAL_LOG_STORE.get_or_init(|| LogStore::new(LogStoreConfig::default()))
}

/// Configures the process-wide log store (startup wiring).
#[must_use]
pub fn configure_global_log_store(config: LogStoreConfig) -> &'static LogStore {
    let store = global_log_store();
    store.configure(config);
    store
}

/// Resets the process-wide log store (startup/test harness helper).
#[must_use]
pub fn reset_global_log_store(config: LogStoreConfig) -> &'static LogStore {
    let store = global_log_store();
    store.reset(config);
    store
}

/// Installs the structured tracing subscriber with stdout formatting, redacting stdout writer and
/// in-process capture layer.
///
/// Existing stdout formatting is preserved. Returns `false` when a global subscriber is already
/// installed (initialization errors are ignored, matching the pre-P7 behavior).
#[must_use]
pub fn init_tracing(log_filter: &str, config: LogStoreConfig) -> bool {
    let store = configure_global_log_store(config);
    let filter = EnvFilter::try_new(log_filter).unwrap_or_else(|_| EnvFilter::new("info"));
    let subscriber = tracing_subscriber::registry()
        .with(filter)
        .with(LogCaptureLayer::new(store.clone()))
        .with(
            tracing_subscriber::fmt::layer()
                .with_writer(RedactingStdout)
                .with_ansi(false),
        );
    subscriber.try_init().is_ok()
}
